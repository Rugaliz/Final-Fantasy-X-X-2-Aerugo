// The picture in the light that `light.wgsl` found: each point takes it from those of the nine nearest that lie on its surface.
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var light_in: texture_2d<f32>;
@group(1) @binding(2) var place_in: texture_2d<f32>;
@group(1) @binding(3) var depth_picture: texture_2d<f32>;
@group(1) @binding(4) var normal_picture: texture_2d<f32>;
@group(1) @binding(6) var picture_out: texture_storage_2d<rgba16float, write>;

fn away_at(p: vec2<i32>, size: vec2<i32>) -> f32 {
    return away(textureLoad(depth_picture, clamp(p, vec2<i32>(0), size - 1), 0).r);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(picture));
    let to = vec2<i32>(id.xy);
    if (any(to >= size)) {
        return;
    }
    let own = textureLoad(picture, to, 0);
    let mark = textureLoad(normal_picture, to, 0).a;
    if (mark < 0.25) {
        textureStore(picture_out, to, own);
        return;
    }
    let who = select(0.5, 1.0, mark < 0.55);
    let half = vec2<i32>(textureDimensions(light_in));
    var about: array<vec4<f32>, 9>;
    var plain = scene.more.w <= 0.5;
    for (var k = 0; k < 9; k++) {
        about[k] = textureLoad(light_in, clamp(to / 2 + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), half - 1), 0);
        plain = plain && all(abs(about[k].rgb - 1.0) < vec3<f32>(0.002));
    }
    if (plain) {
        textureStore(picture_out, to, own);
        return;
    }
    let z = away_at(to, size);
    let l = away_at(to - vec2<i32>(1, 0), size) - z;
    let r = away_at(to + vec2<i32>(1, 0), size) - z;
    let u = away_at(to - vec2<i32>(0, 1), size) - z;
    let d = away_at(to + vec2<i32>(0, 1), size) - z;
    let slope = vec2<f32>(select(r, -l, abs(l) < abs(r)), select(d, -u, abs(u) < abs(d)));
    var sum = vec3<f32>(0.0);
    var all = 0.0;
    var nearest = vec3<f32>(1.0);
    var off_by = 1.0e9;
    for (var k = 0; k < 9; k++) {
        let q = clamp(to / 2 + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), half - 1);
        let s = about[k];
        let p = textureLoad(place_in, q, 0);
        let off = vec2<f32>(q * 2 - to) + 0.5;
        let miss = abs(p.w - (z + dot(slope, off))) + select(1.0e6, 0.0, abs(s.a - who) < 0.25);
        if (miss < off_by) {
            off_by = miss;
            nearest = s.rgb;
        }
        let w = max(1.0 - miss / (z * 0.012 + 0.08), 0.0) * exp(-dot(off, off) * 0.22);
        sum += s.rgb * w;
        all += w;
    }
    let light = mix(nearest, sum / max(all, 1.0e-5), smoothstep(0.0, 0.02, all));
    var shown = own.rgb * light;
    if (scene.more.w > 0.5) {
        shown = light * 0.5;
    }
    textureStore(picture_out, to, vec4<f32>(shown, own.a));
}
