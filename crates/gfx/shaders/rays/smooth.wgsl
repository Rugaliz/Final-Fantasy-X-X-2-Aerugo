// The grain taken out of what `light.wgsl` made: the mean of the points around that lie on the same surface, a few rounds with
// the points further apart each time.
@group(1) @binding(0) var light_in: texture_2d<f32>;
@group(1) @binding(1) var place_in: texture_2d<f32>;
@group(1) @binding(6) var light_out: texture_storage_2d<rgba16float, write>;
// How far apart the points are.
var<immediate> round_of: vec4<f32>;
// How far light is spread, in the world's measure (a shoe is about 3 long).
// The wide shade and the colours are broad and soft, a shadow has an edge.
const WIDEST: f32 = 0.9;
const WIDEST_SHADOW: f32 = 0.2;

fn is_plain(light: vec4<f32>) -> bool {
    return all(abs(light.rgb - 1.0) < vec3<f32>(0.003)) && lit_of(light.a) > 0.997;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(light_in));
    let to = vec2<i32>(id.xy);
    if (any(to >= size)) {
        return;
    }
    let own = textureLoad(light_in, to, 0);
    let last = size - 1;
    let apart = i32(round_of.x);
    // (Nothing here nor about it: nothing to do.)
    var plain = who_of(own.a) < 0.5 || is_plain(own);
    for (var k = 0; k < 8 && plain && who_of(own.a) > 0.5; k++) {
        let way = vec2<i32>(select(-1, 1, (k & 1) == 1), select(-1, 1, (k & 2) == 2)) * select(1, 2, k > 3) * apart;
        plain = is_plain(textureLoad(light_in, clamp(to + way, vec2<i32>(0), last), 0));
    }
    if (plain) {
        textureStore(light_out, to, own);
        return;
    }
    let here = textureLoad(place_in, to, 0);
    // (How the distance changes across the surface itself: a floor seen flat is no edge.)
    let l = textureLoad(place_in, max(to - vec2<i32>(1, 0), vec2<i32>(0)), 0).w - here.w;
    let r = textureLoad(place_in, min(to + vec2<i32>(1, 0), last), 0).w - here.w;
    let u = textureLoad(place_in, max(to - vec2<i32>(0, 1), vec2<i32>(0)), 0).w - here.w;
    let d = textureLoad(place_in, min(to + vec2<i32>(0, 1), last), 0).w - here.w;
    let slope = vec2<f32>(select(r, -l, abs(l) < abs(r)), select(d, -u, abs(u) < abs(d)));
    // How much of the place a step covers: a small figure's shadow is not to be spread thin.
    let step = here.w * 2.0 / (scene.lens.y * f32(size.y)) * round_of.x;
    let spread = max(vec2<f32>(0.18), select(step * step / vec2<f32>(WIDEST * WIDEST, WIDEST_SHADOW * WIDEST_SHADOW), vec2<f32>(0.0), apart == 1));
    let own_who = who_of(own.a);
    var sum = vec4<f32>(0.0);
    var all = vec2<f32>(0.0);
    // The same without asking how the surface lies.
    var loose = vec4<f32>(0.0);
    var others = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let off = vec2<i32>(x, y) * apart;
            let q = clamp(to + off, vec2<i32>(0), last);
            let s = textureLoad(light_in, q, 0);
            let p = textureLoad(place_in, q, 0);
            let expected = here.w + dot(slope, vec2<f32>(off));
            let near = max(1.0 - abs(p.w - expected) / (here.w * 0.008 * f32(apart) + 0.06), 0.0);
            let alike = pow(max(dot(p.xyz, here.xyz), 0.0), 12.0);
            let same = select(0.0, 1.0, who_of(s.a) == own_who);
            let light = vec4<f32>(s.rgb, lit_of(s.a));
            let w = near * alike * same * exp(-spread * f32(x * x + y * y)) + 1.0e-5 * same;
            sum += light * vec4<f32>(w.xxx, w.y);
            all += w;
            if (x != 0 || y != 0) {
                let v = max(1.0 - abs(p.w - here.w) / (here.w * 0.02 + 0.3), 0.0) * same;
                loose += light * v;
                others += v;
            }
        }
    }
    // A point at an edge whose surface was misjudged is like none of its neighbours: it takes theirs.
    let alone = (1.0 - smoothstep(1.3, 2.5, all.x)) * select(0.0, 1.0, others > 0.5 && apart == 1);
    let found = mix(sum / vec4<f32>(all.xxx, all.y), loose / max(others, 1.0e-3), alone);
    textureStore(light_out, to, vec4<f32>(found.rgb, told_of(own_who, found.a)));
}
