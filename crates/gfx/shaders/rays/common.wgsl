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

// The surface's direction: the game keeps its normals as numbers from 0 to 1, what is below 0 is lost (as in occlude.comp).
fn faces(kept: vec3<f32>, rough: vec3<f32>) -> vec3<f32> {
    let known = dot(kept, kept);
    if (known < 0.0004) {
        return rough;
    }
    let trusted = smoothstep(0.02, 0.2, kept.z);
    let gone = select(vec3<f32>(0.0), vec3<f32>(1.0), kept < vec3<f32>(0.004));
    var n = kept;
    if (any(gone > vec3<f32>(0.5))) {
        let seen = max(-rough, vec3<f32>(0.0)) * gone;
        let left = sqrt(max(1.0 - known, 0.0));
        let share = max(seen, 0.02 * gone);
        n = kept - mix(seen, share * (left / length(share)), smoothstep(0.45, 0.75, left));
    }
    n = normalize(n);
    return normalize(mix(rough, n, trusted * smoothstep(0.7, 0.92, dot(rough, n))));
}

// How far off a character is in the way (less than 0: none).
fn meet_character(origin: vec3<f32>, way: vec3<f32>, far: f32) -> f32 {
    var q: ray_query;
    rayQueryInitialize(&q, bodies, RayDesc(RAY_FLAG_NONE, CHARACTER, 0.0, far, origin, way));
    while (rayQueryProceed(&q)) {
        if (is_there(rayQueryGetCandidateIntersection(&q))) {
            rayQueryConfirmIntersection(&q);
        }
    }
    let c = rayQueryGetCommittedIntersection(&q);
    return select(c.t, -1.0, c.kind == RAY_QUERY_INTERSECTION_NONE);
}

// How wide the light is (the tangent of half its angle), on characters and on the ground.
const WIDE: f32 = 0.09;
const WIDE_ON_GROUND: f32 = 0.03;

// A place of a surface as the light finds it: a little off it, the way it faces, the way its triangle lies.
struct Spot {
    place: vec3<f32>,
    faced: vec3<f32>,
    lies: vec3<f32>,
    character: bool,
}

// A point of the picture in the world: from a little off the surface, by what a point covers there and what the models' flat
// triangles stand off from their round look.
fn spot_of(here: vec3<f32>, n: vec3<f32>, rough: vec3<f32>, grain: f32, character: bool) -> Spot {
    let to_world = mat3x3<f32>(scene.world[0].xyz, scene.world[1].xyz, scene.world[2].xyz);
    let lies = to_world * rough;
    let off = lies * (grain * 1.5 + select(0.03, 0.2, character));
    return Spot((scene.world * vec4<f32>(here, 1.0)).xyz + off, to_world * n, lies, character);
}

// One of `rays` ways towards a light, spread over how wide it is.
fn way_to(light: vec3<f32>, width: f32, r: i32, rays: i32, turn: f32, start: f32) -> vec3<f32> {
    let phi = (f32(r) * 0.618034 + turn) * 2.0 * PI;
    let wide = width * sqrt((f32(r) + start) / f32(rays));
    return normalize(light + across(light) * vec2<f32>(cos(phi), sin(phi)) * wide);
}

// How much characters keep of a light that shines from `light`, 0 to 1.
fn shade(s: Spot, light: vec4<f32>, width: f32, rays: i32, turn: f32, start: f32) -> f32 {
    let facing = dot(s.faced, light.xyz);
    if (light.w <= 0.0 || facing <= 0.02 || dot(s.lies, light.xyz) <= 0.0) {
        return 0.0;
    }
    var dark = 0.0;
    for (var r = 0; r < rays; r++) {
        let m = meet_character(s.place, way_to(light.xyz, width, r, rays, turn, start), scene.more.x);
        if (m >= 0.0) {
            // (The higher over it, the fainter. And what a body wears right on itself, a net on a sleeve, a strap, a buckle, throws
            // no shadow there: too fine to be anything but specks, and the occlusion has it.)
            let worn = select(1.0, smoothstep(0.2, 0.9, m), s.character);
            dark += (1.0 - smoothstep(0.35, 1.0, m / scene.more.x)) * worn;
        }
    }
    return dark / f32(rays) * smoothstep(0.02, 0.3, facing);
}

// How much of the light comes to a place past the characters. (That the scenery keeps it from a character is left alone: how
// people are lit, in the shade too, is the artists' own.)
fn lit_at(s: Spot, rays: i32, turn: f32, start: f32) -> f32 {
    if (s.character) {
        let dark = shade(s, scene.on_characters, WIDE, rays, turn, start) * scene.on_characters.w;
        return 1.0 - dark;
    }
    if (scene.on_scenery.w <= 0.0) {
        return 1.0;
    }
    // Where the scenery itself is in the light's way the shade is painted already (or there is a roof): there only what stands
    // right over the ground darkens it, as in the game. (Most ground has no character in its light at all: so that is asked
    // first, the far longer way through the scenery only where it matters.)
    let thrown = shade(s, scene.on_scenery, WIDE_ON_GROUND, rays, turn, start);
    let over = shade(s, scene.up, WIDE_ON_GROUND, rays, turn, start);
    if (thrown <= 0.0 && over <= 0.0) {
        return 1.0;
    }
    if (blocked(s.place + s.lies * 0.3, scene.on_scenery.xyz, 400.0, SCENERY)) {
        return 1.0 - over * scene.up.w;
    }
    return 1.0 - thrown * scene.on_scenery.w;
}

// The same where it is known that a shadow's edge is there: only the light that counts is asked.
fn lit_at_edge(s: Spot, rays: i32, turn: f32, start: f32) -> f32 {
    if (s.character) {
        return 1.0 - shade(s, scene.on_characters, WIDE, rays, turn, start) * scene.on_characters.w;
    }
    if (blocked(s.place + s.lies * 0.3, scene.on_scenery.xyz, 400.0, SCENERY)) {
        return 1.0 - shade(s, scene.up, WIDE_ON_GROUND, rays, turn, start) * scene.up.w;
    }
    return 1.0 - shade(s, scene.on_scenery, WIDE_ON_GROUND, rays, turn, start) * scene.on_scenery.w;
}

// What `light.wgsl` leaves in the fourth number: who it is (0 nothing, 1 the scenery, 2 a character) and how much of the light
// comes there past what is in its way.
fn told_of(who: f32, lit: f32) -> f32 {
    return who * 2.0 + clamp(lit, 0.0, 1.0);
}

fn who_of(told: f32) -> f32 {
    return floor((told + 0.01) * 0.5);
}

fn lit_of(told: f32) -> f32 {
    // (Where nothing was asked, nothing is in the way.)
    return select(clamp(told - 2.0 * who_of(told), 0.0, 1.0), 1.0, told < 0.5);
}
