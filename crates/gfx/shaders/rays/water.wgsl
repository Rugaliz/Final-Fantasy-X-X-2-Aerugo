// The scene mirrored in its water, as reflect.comp does it from the screen, here asked of rays: what is not on the screen is
// mirrored too, in its painted colours; what is on it, as it is seen there.
@group(1) @binding(0) var scene_depth: texture_2d<f32>;
@group(1) @binding(1) var water_depth: texture_2d<f32>;
@group(1) @binding(2) var water_mask: texture_2d<f32>;
@group(1) @binding(3) var without_water: texture_2d<f32>;
@group(1) @binding(4) var with_water: texture_2d<f32>;
@group(1) @binding(6) var picture_out: texture_storage_2d<rgba16float, write>;
// How far off things are mirrored, how strong it all is.
var<immediate> round_of: vec4<f32>;

var<private> size: vec2<i32>;

fn inside(p: vec2<i32>) -> vec2<i32> {
    return clamp(p, vec2<i32>(0), size - 1);
}

fn water_at(p: vec2<i32>) -> f32 {
    return away(textureLoad(water_depth, inside(p), 0).r);
}

fn point_at(p: vec2<i32>, z: f32) -> vec3<f32> {
    return seen_at((vec2<f32>(p) + 0.5) / vec2<f32>(size), z);
}

fn light_at(p: vec2<i32>) -> f32 {
    return brightness(textureLoad(with_water, inside(p), 0).rgb);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    size = vec2<i32>(textureDimensions(scene_depth));
    let to = vec2<i32>(id.xy);
    if (any(to >= size)) {
        return;
    }
    let own = textureLoad(with_water, to, 0);
    let wet = textureLoad(water_mask, to, 0).a;
    let z = water_at(to);
    if (wet < 0.02 || z > scene.range.y * 0.5) {
        textureStore(picture_out, to, own);
        return;
    }
    let p = point_at(to, z);
    let x = point_at(to + vec2<i32>(2, 0), water_at(to + vec2<i32>(2, 0))) - point_at(to - vec2<i32>(2, 0), water_at(to - vec2<i32>(2, 0)));
    let y = point_at(to + vec2<i32>(0, 2), water_at(to + vec2<i32>(0, 2))) - point_at(to - vec2<i32>(0, 2), water_at(to - vec2<i32>(0, 2)));
    let to_world = mat3x3<f32>(scene.world[0].xyz, scene.world[1].xyz, scene.world[2].xyz);
    let up = normalize(transpose(to_world) * scene.up.xyz);
    // (A waterfall mirrors nothing.)
    let lies = smoothstep(0.6, 0.85, dot(normalize(cross(y, x)), up));
    if (lies <= 0.0) {
        textureStore(picture_out, to, own);
        return;
    }
    // Level water, tilted by the ripples the game draws on it: where its picture gets lighter.
    let v = normalize(-p);
    let ahead = normalize(-v + up * dot(v, up));
    let right = cross(ahead, up);
    var slope = vec2<f32>(0.0);
    for (var k = 1; k <= 3; k++) {
        let a = vec2<i32>(k * 2, k - 2);
        let b = vec2<i32>(k - 2, k * 2);
        slope += vec2<f32>(light_at(to + a) - light_at(to - a), light_at(to - b) - light_at(to + b)) / 3.0;
    }
    slope = clamp(slope * 0.35, vec2<f32>(-0.05), vec2<f32>(0.05));
    let n = normalize(up - right * slope.x - ahead * slope.y);
    var way = reflect(-v, n);
    way = normalize(way + up * max(0.02 - dot(way, up), 0.0));
    let from_here = (scene.world * vec4<f32>(p + up * (0.02 + z * 0.001), 1.0)).xyz;
    let reach = round_of.x;
    let m = meet(from_here, normalize(to_world * way), reach, CHARACTER | SCENERY, -2.0);
    if (m.far < 0.0) {
        textureStore(picture_out, to, own);
        return;
    }
    // (The painted colour of what is not seen has no light of the scene in it: it never outshines the water.)
    var mirrored = min(m.colour, own.rgb * 1.2 + 0.04);
    // Where the place it meets is on the screen, and not behind something: as it is there.
    let q = p + way * m.far;
    if (q.z < -scene.range.x) {
        let ndc = vec2<f32>(scene.lens.x * q.x + scene.lens.z * q.z, scene.lens.y * q.y + scene.lens.w * q.z) / -q.z;
        let at = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let rim = min(at, 1.0 - at);
        if (min(rim.x, rim.y) > 0.0) {
            let there = vec2<i32>(at * vec2<f32>(size));
            let off = abs(-q.z - away(textureLoad(scene_depth, inside(there), 0).r));
            let same = smoothstep(0.0, 0.05, min(rim.x, rim.y)) * (1.0 - smoothstep(0.5, 1.5, off / (0.01 * -q.z + 0.4)));
            mirrored = mix(mirrored, textureSampleLevel(without_water, smooth_sampler, at, 0.0).rgb, same);
        }
    }
    let share = m.far / reach;
    let flat_look = 1.0 - clamp(dot(v, n), 0.0, 1.0);
    let strong = 0.1 + 0.85 * flat_look * flat_look * flat_look;
    let k = clamp((1.0 - share * share) * strong * lies * wet * round_of.y, 0.0, 1.0);
    textureStore(picture_out, to, vec4<f32>(mix(own.rgb, mirrored, k), own.a));
}
