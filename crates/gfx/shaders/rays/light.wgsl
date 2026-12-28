// The light each point takes, asked from what is really there: whether a character stands in the light's way, how much is
// close about it, what colour the surroundings have, and which magic shines on it. One of four points is looked at, by turns
// the nearest and the farthest; `smooth.wgsl` takes the grain out, `apply.wgsl` gives every point its own.
@group(1) @binding(0) var depth_picture: texture_2d<f32>;
@group(1) @binding(1) var normal_picture: texture_2d<f32>;
@group(1) @binding(6) var light_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(7) var place_out: texture_storage_2d<rgba16float, write>;

const SHADOWS: i32 = 3;
const LOOKS: i32 = 6;
// How wide the light is (the tangent of half its angle), on characters and on the ground.
const WIDE: f32 = 0.11;
const WIDE_ON_GROUND: f32 = 0.03;

var<private> size: vec2<i32>;

fn away_at(p: vec2<i32>) -> f32 {
    return away(textureLoad(depth_picture, clamp(p, vec2<i32>(0), size - 1), 0).r);
}

fn point_at(p: vec2<i32>, z: f32) -> vec3<f32> {
    return seen_at((vec2<f32>(p) + 0.5) / vec2<f32>(size), z);
}

// How the surface lies, from the depth about it.
fn lies(p: vec2<i32>, here: vec3<f32>) -> vec3<f32> {
    let l = here - point_at(p - vec2<i32>(1, 0), away_at(p - vec2<i32>(1, 0)));
    let r = point_at(p + vec2<i32>(1, 0), away_at(p + vec2<i32>(1, 0))) - here;
    let u = here - point_at(p - vec2<i32>(0, 1), away_at(p - vec2<i32>(0, 1)));
    let d = point_at(p + vec2<i32>(0, 1), away_at(p + vec2<i32>(0, 1))) - here;
    let x = select(r, l, abs(l.z) < abs(r.z));
    let y = select(d, u, abs(u.z) < abs(d.z));
    return normalize(cross(y, x));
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

fn half_put(to: vec2<i32>, light: vec4<f32>, place: vec4<f32>) {
    textureStore(light_out, to, light);
    textureStore(place_out, to, place);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    size = vec2<i32>(textureDimensions(depth_picture));
    let to = vec2<i32>(id.xy);
    if (any(to >= (size + 1) / 2)) {
        return;
    }
    let nearest = ((to.x + to.y) & 1) == 0;
    var p = to * 2;
    var z = away_at(p);
    for (var k = 1; k < 4; k++) {
        let q = min(to * 2 + vec2<i32>(k & 1, k >> 1u), size - 1);
        let d = away_at(q);
        if (select(d > z, d < z, nearest)) {
            z = d;
            p = q;
        }
    }
    let mark = textureLoad(normal_picture, p, 0);
    let fade = clamp((scene.range.w - z) / max(scene.range.w - scene.range.z, 0.01), 0.0, 1.0);
    let here = point_at(p, z);
    let rough = lies(p, here);
    if (mark.a < 0.25 || fade <= 0.0) {
        half_put(to, vec4<f32>(1.0, 1.0, 1.0, 0.0), vec4<f32>(rough, z));
        return;
    }
    let character = mark.a < 0.55;
    let to_eye = normalize(-here);
    var n = faces(mark.rgb, rough);
    n = normalize(n + to_eye * max(0.02 - dot(n, to_eye), 0.0));
    half_put(to, vec4<f32>(1.0), vec4<f32>(n, z));

    // Into the world: from a little off the surface, by what a point covers there and what the models' flat triangles stand
    // off from their round look.
    let to_world = mat3x3<f32>(scene.world[0].xyz, scene.world[1].xyz, scene.world[2].xyz);
    let faced = to_world * n;
    let flat_faced = to_world * rough;
    let grain = z * 2.0 / (scene.lens.y * f32(size.y));
    let from_here = (scene.world * vec4<f32>(here, 1.0)).xyz + flat_faced * (grain * 1.5 + select(0.03, 0.2, character));
    let at = vec2<f32>(to);
    let turn = noise(at);
    let start = noise(at.yx + vec2<f32>(31.0, 17.0));

    // The light's way.
    var lit = 1.0;
    if (character) {
        lit = 1.0 - shade(from_here, faced, flat_faced, scene.on_characters, WIDE, turn, start) * scene.on_characters.w;
    } else if (scene.on_scenery.w > 0.0) {
        // Where the scenery itself is in the light's way the shade is painted already (or there is a roof): there only what stands
        // right over the ground darkens it, as in the game. (Most ground has no character in its light at all: so that is asked
        // first, the far longer way through the scenery only where it matters.)
        let thrown = shade(from_here, faced, flat_faced, scene.on_scenery, WIDE_ON_GROUND, turn, start);
        let over = shade(from_here, faced, flat_faced, scene.up, WIDE_ON_GROUND, turn, start);
        if (thrown > 0.0 || over > 0.0) {
            if (blocked(from_here + flat_faced * 0.3, scene.on_scenery.xyz, 400.0, SCENERY)) {
                lit = 1.0 - over * scene.up.w;
            } else {
                lit = 1.0 - thrown * scene.on_scenery.w;
            }
        }
    }

    // About it: how near things are, and what colour the painted ones have.
    var open = 1.0;
    var tint = vec3<f32>(1.0);
    let coloured = character && scene.reach.w > 0.0;
    if (scene.reach.y > 0.0 && (character || scene.on_scenery.w > 0.0) || coloured) {
        let sides = across(faced);
        let looks = select(LOOKS / 2, LOOKS, character);
        let far = select(select(scene.reach.x * 0.35, scene.reach.x, character), scene.reach.z, coloured);
        // (To the ground only characters matter.)
        let whom = select(CHARACTER, CHARACTER | SCENERY, character);
        var near = 0.0;
        var colour = vec3<f32>(0.0);
        var seen = 0.0;
        for (var r = 0; r < looks; r++) {
            let u = (f32(r) + start) / f32(looks);
            let phi = (f32(r) * 0.618034 + turn) * 2.0 * PI;
            let way = normalize(faced * sqrt(1.0 - u) + sides * vec2<f32>(cos(phi), sin(phi)) * sqrt(u));
            if (dot(way, flat_faced) <= 0.0) {
                continue;
            }
            let m = meet(from_here, way, far, whom, 4.0);
            if (m.far < 0.0) {
                continue;
            }
            // The wide shade only: what is close by, folds and corners, `occlude.comp` sees far better. On the ground just what a
            // character takes, the rest is painted.
            let wide = m.far / scene.reach.x;
            if (character) {
                near += smoothstep(0.06, 0.25, wide) * (1.0 - smoothstep(0.35, 1.0, wide)) * select(0.5, 1.0, m.who == CHARACTER);
            } else {
                near += 1.0 - smoothstep(0.0, 0.35, wide);
            }
            if (coloured && m.who == SCENERY) {
                // (What is far off gives less.)
                let w = 1.0 - smoothstep(0.3, 1.0, m.far / far);
                colour += m.colour * w;
                seen += w;
            }
        }
        open = 1.0 - near / f32(looks) * scene.reach.y;
        if (seen > 0.0) {
            // Only the hue is taken, not how light or dark it is.
            let c = colour / seen;
            let hue = c / max(brightness(c), 0.04);
            let strong = scene.reach.w * seen / f32(looks) * smoothstep(0.02, 0.12, brightness(c));
            tint = max(mix(vec3<f32>(1.0), clamp(hue, vec3<f32>(0.0), vec3<f32>(2.5)), strong), vec3<f32>(0.0));
            tint = tint / max(brightness(tint), 0.1);
        }
    }

    // Magic: each shines as far as it goes; one, picked by how much it gives here, is asked for its way.
    var magic = vec3<f32>(0.0);
    let glows = i32(scene.more.y);
    if (glows > 0) {
        var all = 0.0;
        for (var g = 0; g < glows; g++) {
            all += given(g, from_here, faced);
        }
        if (all > 0.002) {
            var pick = noise(at + vec2<f32>(7.0, 59.0)) * all;
            var chosen = 0;
            for (var g = 0; g < glows; g++) {
                chosen = g;
                pick -= given(g, from_here, faced);
                if (pick <= 0.0) {
                    break;
                }
            }
            var kept = 1.0;
            let glow = scene.glows[chosen].place.xyz - from_here;
            let far = length(glow);
            if (blocked(from_here, glow / max(far, 0.001), max(far - 1.0, 0.0), CHARACTER)) {
                kept = 0.15;
            }
            for (var g = 0; g < glows; g++) {
                magic += scene.glows[g].colour.rgb * given(g, from_here, faced) * select(1.0, kept, g == chosen);
            }
            magic = magic * scene.more.z;
        }
    }
    let whole = tint * (open * lit) + magic;
    textureStore(light_out, to, vec4<f32>(mix(vec3<f32>(1.0), whole, fade), select(0.5, 1.0, character)));
}

fn given(g: i32, here: vec3<f32>, faced: vec3<f32>) -> f32 {
    let glow = scene.glows[g];
    let way = glow.place.xyz - here;
    let far = length(way);
    let k = clamp(1.0 - far / glow.place.w, 0.0, 1.0);
    // (A little also on what is turned away: such light is large and near.)
    return k * k * clamp(dot(way / max(far, 0.001), faced) * 0.8 + 0.2, 0.0, 1.0) * glow.colour.a;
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

// How much characters keep of a light that shines from `light`, 0 to 1.
fn shade(
    here: vec3<f32>,
    faced: vec3<f32>,
    flat_faced: vec3<f32>,
    light: vec4<f32>,
    width: f32,
    turn: f32,
    start: f32,
) -> f32 {
    let facing = dot(faced, light.xyz);
    if (light.w <= 0.0 || facing <= 0.02 || dot(flat_faced, light.xyz) <= 0.0) {
        return 0.0;
    }
    let sides = across(light.xyz);
    var dark = 0.0;
    for (var r = 0; r < SHADOWS; r++) {
        let phi = (f32(r) + turn) * 2.0 * PI / f32(SHADOWS);
        let wide = width * sqrt((f32(r) + start) / f32(SHADOWS));
        let way = normalize(light.xyz + sides * vec2<f32>(cos(phi), sin(phi)) * wide);
        let m = meet_character(here, way, scene.more.x);
        if (m >= 0.0) {
            // (The higher over it, the fainter.)
            dark += 1.0 - smoothstep(0.35, 1.0, m / scene.more.x);
        }
    }
    return dark / f32(SHADOWS) * smoothstep(0.02, 0.3, facing);
}
