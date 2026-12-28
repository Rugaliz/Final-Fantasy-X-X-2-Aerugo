enable wgpu_ray_query;
enable wgpu_binding_array;

// What every step of the rays has in common (see rays.rs).

// A part of a model: where its indices and its texture's places begin in the room, its texture, who it is.
struct Part {
    index_at: u32,
    uv_at: u32,
    texture_at: u32,
    who: u32,
    colour: vec4<f32>,
}

struct Glow {
    // Its place in the world, and how far its light goes.
    place: vec4<f32>,
    colour: vec4<f32>,
}

struct Scene {
    // From the camera's space into the world.
    world: mat4x4<f32>,
    // The projection: x and y scale, x and y shift.
    lens: vec4<f32>,
    // Near and far plane; the depths between which it all fades out (the fog's).
    range: vec4<f32>,
    // Towards the light in the world and how dark its shadow is: on characters, on the scenery.
    on_characters: vec4<f32>,
    on_scenery: vec4<f32>,
    // How far occlusion reaches and how strong it is; how far the surroundings' colour does and how strong it is.
    reach: vec4<f32>,
    // How far a shadow reaches; how many magic lights there are; how strong they are; 1: show the light alone.
    more: vec4<f32>,
    // Up in the world, and how dark it is right under a character.
    up: vec4<f32>,
    glows: array<Glow, 16>,
}

const CHARACTER: u32 = 1u;
const SCENERY: u32 = 2u;
const NO_TEXTURE: u32 = 0xffffffffu;
const PI: f32 = 3.14159265;

@group(0) @binding(0) var things: acceleration_structure;
// The characters alone.
@group(0) @binding(6) var bodies: acceleration_structure;
@group(0) @binding(1) var<storage, read> scene: Scene;
@group(0) @binding(2) var<storage, read> parts: array<Part>;
@group(0) @binding(3) var<storage, read> room: array<u32>;
@group(0) @binding(4) var smooth_sampler: sampler;
@group(0) @binding(5) var textures: binding_array<texture_2d<f32>, 1024>;

struct Met {
    // How far away (less than 0: nothing there), who it is, the colour painted there.
    far: f32,
    who: u32,
    colour: vec3<f32>,
}

fn uv_word(at: u32) -> vec2<f32> {
    return vec2<f32>(bitcast<f32>(room[at]), bitcast<f32>(room[at + 1u]));
}

// The texture's colour where a ray meets a triangle, `blur` levels short of its smallest picture (less than 0: that many
// levels from its largest, −1 the largest itself).
fn painted(part: Part, triangle: u32, b: vec2<f32>, blur: f32) -> vec4<f32> {
    if (part.texture_at == NO_TEXTURE) {
        return part.colour;
    }
    let i = part.index_at + triangle * 3u;
    let uv = uv_word(part.uv_at + room[i] * 2u) * (1.0 - b.x - b.y) + uv_word(part.uv_at + room[i + 1u] * 2u) * b.x
        + uv_word(part.uv_at + room[i + 2u] * 2u) * b.y;
    var level = -1.0 - blur;
    if (blur >= 0.0) {
        level = max(f32(textureNumLevels(textures[part.texture_at])) - 1.0 - blur, 0.0);
    }
    return textureSampleLevel(textures[part.texture_at], smooth_sampler, uv, level) * part.colour;
}

fn is_there(c: RayIntersection) -> bool {
    let part = parts[c.instance_custom_data + c.geometry_index];
    return painted(part, c.primitive_index, c.barycentrics, -1.0).a > 0.4;
}

// Whether one of `who` is in the way.
fn blocked(origin: vec3<f32>, way: vec3<f32>, far: f32, who: u32) -> bool {
    var q: ray_query;
    if (who == CHARACTER) {
        rayQueryInitialize(&q, bodies, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, who, 0.0, far, origin, way));
    } else {
        rayQueryInitialize(&q, things, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, who, 0.0, far, origin, way));
    }
    while (rayQueryProceed(&q)) {
        if (is_there(rayQueryGetCandidateIntersection(&q))) {
            rayQueryConfirmIntersection(&q);
        }
    }
    return rayQueryGetCommittedIntersection(&q).kind != RAY_QUERY_INTERSECTION_NONE;
}

// What is met first.
fn meet(origin: vec3<f32>, way: vec3<f32>, far: f32, who: u32, blur: f32) -> Met {
    var q: ray_query;
    if (who == CHARACTER) {
        rayQueryInitialize(&q, bodies, RayDesc(RAY_FLAG_NONE, who, 0.0, far, origin, way));
    } else {
        rayQueryInitialize(&q, things, RayDesc(RAY_FLAG_NONE, who, 0.0, far, origin, way));
    }
    while (rayQueryProceed(&q)) {
        if (is_there(rayQueryGetCandidateIntersection(&q))) {
            rayQueryConfirmIntersection(&q);
        }
    }
    let c = rayQueryGetCommittedIntersection(&q);
    if (c.kind == RAY_QUERY_INTERSECTION_NONE) {
        return Met(-1.0, 0u, vec3<f32>(0.0));
    }
    let part = parts[c.instance_custom_data + c.geometry_index];
    return Met(c.t, part.who, painted(part, c.primitive_index, c.barycentrics, blur).rgb);
}

fn away(d: f32) -> f32 {
    return scene.range.x * scene.range.y / (scene.range.y - d * (scene.range.y - scene.range.x));
}

// The point of the camera's space seen at a place of the screen (0 to 1), `z` away.
fn seen_at(at: vec2<f32>, z: f32) -> vec3<f32> {
    let ndc = vec2<f32>(2.0 * at.x - 1.0, 1.0 - 2.0 * at.y);
    return vec3<f32>(z * (ndc.x + scene.lens.z) / scene.lens.x, z * (ndc.y + scene.lens.w) / scene.lens.y, -z);
}

fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

fn brightness(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}

// Two directions across `n`.
fn across(n: vec3<f32>) -> mat2x3<f32> {
    let other = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.x) > 0.7);
    let a = normalize(cross(n, other));
    return mat2x3<f32>(a, cross(n, a));
}
