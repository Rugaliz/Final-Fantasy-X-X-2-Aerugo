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

const EDGE_RAYS: i32 = 6;

fn point_at(p: vec2<i32>, z: f32, size: vec2<i32>) -> vec3<f32> {
    return seen_at((vec2<f32>(p) + 0.5) / vec2<f32>(size), z);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(picture));
    let to = vec2<i32>(id.xy);
    if (any(to >= size)) {
        return;
    }
    let own = textureLoad(picture, to, 0);
    let kept = textureLoad(normal_picture, to, 0);
    let mark = kept.a;
    if (mark < 0.25) {
        textureStore(picture_out, to, own);
        return;
    }
    let who = select(1.0, 2.0, mark < 0.55);
    let half = vec2<i32>(textureDimensions(light_in));
    var about: array<vec4<f32>, 9>;
    var plain = scene.more.w <= 0.5;
    var least = 1.0;
    var most = 0.0;
    for (var k = 0; k < 9; k++) {
        about[k] = textureLoad(light_in, clamp(to / 2 + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), half - 1), 0);
        plain = plain && all(abs(about[k].rgb - 1.0) < vec3<f32>(0.002)) && lit_of(about[k].a) > 0.998;
        if (who_of(about[k].a) == who) {
            least = min(least, lit_of(about[k].a));
            most = max(most, lit_of(about[k].a));
        }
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
    var sum = vec4<f32>(0.0);
    var all = 0.0;
    var nearest = vec4<f32>(1.0);
    var off_by = 1.0e9;
    // What lies beside it, on another surface.
    var beside = vec4<f32>(0.0);
    var others = 0.0;
    for (var k = 0; k < 9; k++) {
        let q = clamp(to / 2 + vec2<i32>(k % 3 - 1, k / 3 - 1), vec2<i32>(0), half - 1);
        let s = about[k];
        let p = textureLoad(place_in, q, 0);
        let off = vec2<f32>(q * 2 - to) + 0.5;
        let miss = abs(p.w - (z + dot(slope, off))) + select(1.0e6, 0.0, who_of(s.a) == who);
        if (miss < off_by) {
            off_by = miss;
            nearest = vec4<f32>(s.rgb, lit_of(s.a));
        }
        let w = max(1.0 - miss / (z * 0.012 + 0.08), 0.0) * exp(-dot(off, off) * 0.22);
        if (miss > z * 0.0015 + 0.02 && who_of(s.a) > 0.5) {
            let v = exp(-dot(off, off) * 0.22);
            beside += vec4<f32>(s.rgb, lit_of(s.a)) * v;
            others += v;
        }
        sum += vec4<f32>(s.rgb, lit_of(s.a)) * w;
        all += w;
    }
    let light = mix(nearest, sum / max(all, 1.0e-5), smoothstep(0.0, 0.02, all));
    var lit = light.a;
    // A shadow's edge, half as fine so far, is looked at again point by point.
    if (most - least > 0.06) {
        let here = point_at(to, z, size);
        let rough = normalize(cross(
            select(point_at(to + vec2<i32>(0, 1), z + d, size) - here, here - point_at(to - vec2<i32>(0, 1), z + u, size), abs(u) < abs(d)),
            select(point_at(to + vec2<i32>(1, 0), z + r, size) - here, here - point_at(to - vec2<i32>(1, 0), z + l, size), abs(l) < abs(r)),
        ));
        let to_eye = normalize(-here);
        var n = faces(kept.rgb, rough);
        n = normalize(n + to_eye * max(0.02 - dot(n, to_eye), 0.0));
        let grain = z * 2.0 / (scene.lens.y * f32(size.y));
        let spot = spot_of(here, n, rough, grain, who > 1.5);
        let at = vec2<f32>(to);
        // (On a body the ways are always the same: grain is worse there than a faint step.)
        let own_lit = lit_at_edge(spot, EDGE_RAYS, select(noise(at), 0.25, who > 1.5), select(noise(at.yx + vec2<f32>(31.0, 17.0)), 0.5, who > 1.5));
        let fade = clamp((scene.range.w - z) / max(scene.range.w - scene.range.z, 0.01), 0.0, 1.0);
        let missing = (1.0 - own_lit) * fade / max(brightness(light.rgb), 1.0);
        // (Where the edge is broad, far from the body, the smooth one is as good and has no grain.)
        let sharp = smoothstep(0.12, 0.45, most - least);
        lit = mix(lit, clamp(1.0 - missing, least, most), 0.35 + 0.5 * sharp);
    }
    var whole = light.rgb * lit;
    // At an outline the point's colour is of both sides, and so is its light, or the smooth edge gets steps. How much is of the
    // other side its colour tells, between those of the points before and behind the edge.
    if (others > 0.0) {
        let sideways = max(abs(l), abs(r)) - 2.0 * abs(slope.x) > max(abs(u), abs(d)) - 2.0 * abs(slope.y);
        let ends = select(vec2<f32>(u, d), vec2<f32>(l, r), sideways);
        let jump = max(abs(ends.x), abs(ends.y)) - 2.0 * min(abs(ends.x), abs(ends.y));
        if (jump > z * 0.0015 + 0.02) {
            let way = select(vec2<i32>(0, 1), vec2<i32>(1, 0), sideways) * select(1, -1, abs(ends.x) > abs(ends.y));
            let across_it = textureLoad(picture, clamp(to + way * 2, vec2<i32>(0), size - 1), 0).rgb;
            let within = textureLoad(picture, clamp(to - way, vec2<i32>(0), size - 1), 0).rgb;
            let apart = across_it - within;
            let share = clamp(dot(own.rgb - within, apart) / max(dot(apart, apart), 0.002), 0.0, 1.0);
            let other = beside / others;
            whole = mix(whole, other.rgb * other.a, share);
        }
    }
    var shown = own.rgb * whole;
    if (scene.more.w > 0.5) {
        shown = whole * 0.5;
    }
    textureStore(picture_out, to, vec4<f32>(shown, own.a));
}
