// What shiny metal mirrors: the picture its shader looks into, made of what is really about a place. The shader takes the
// mirrored way of the eye, adds up to it, and has the place in the picture from the x and z of what that makes, turned; here
// it is read backwards. Where a ray meets nothing, the game's own picture stays.
@group(1) @binding(0) var fixed_picture: texture_2d<f32>;
@group(1) @binding(6) var picture_out: texture_storage_2d<rgba16float, write>;
// The place in the world.
var<immediate> round_of: vec4<f32>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(picture_out);
    if (any(id.xy >= size)) {
        return;
    }
    let at = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    let fixed = textureSampleLevel(fixed_picture, smooth_sampler, at, 0.0);
    let c = at * 2.0 - 1.0;
    let high = max(1.0 - dot(c, c), 0.0);
    let half = vec3<f32>(c.x, sqrt(high), c.y);
    let way = normalize(half * (2.0 * half.y) - vec3<f32>(0.0, 1.0, 0.0) + vec3<f32>(0.0, 1.0e-4, 0.0));
    let m = meet(round_of.xyz, way, 600.0, CHARACTER | SCENERY, -2.0);
    var colour = fixed.rgb;
    // How bright it is all about the place, against how bright the game's picture is.
    var about = 0.0;
    var met = 0.0;
    for (var k = 0; k < 16; k++) {
        let y = (f32(k) + 0.5) / 8.0 - 1.0;
        let turn = f32(k) * 2.399963;
        let w = vec3<f32>(cos(turn) * sqrt(1.0 - y * y), y, sin(turn) * sqrt(1.0 - y * y));
        let o = meet(round_of.xyz, w, 600.0, SCENERY, 3.0);
        if (o.far >= 0.0) {
            about += brightness(o.colour);
            met += 1.0;
        }
    }
    if (m.far >= 0.0 && met > 0.0) {
        // (The sheen the game's picture gives stays; the room shapes and tints it.)
        let shape = clamp(m.colour / max(about / met, 0.02), vec3<f32>(0.55), vec3<f32>(2.2));
        colour = min(fixed.rgb * mix(shape, vec3<f32>(1.0), 0.2 + 0.6 * smoothstep(200.0, 600.0, m.far)), vec3<f32>(1.0));
    }
    textureStore(picture_out, vec2<i32>(id.xy), vec4<f32>(colour, fixed.a));
}
