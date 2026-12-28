// A part of a character's vertices bent by its bones, into the world, as its own shader does it.
struct Job {
    // Where the vertices are (five words each), where they go, how many; the first of the bones' matrices.
    from_at: u32,
    to_at: u32,
    count: u32,
    bones: u32,
    // 1: not to be met. Its places on the cloth (words; none: all ones) and the cloth's matrix; how many bones.
    hidden: u32,
    cloth_at: u32,
    cloth_matrix: u32,
    bone_count: u32,
}

@group(0) @binding(0) var<storage, read> vertices: array<u32>;
@group(0) @binding(1) var<storage, read> numbers: array<f32>;
@group(0) @binding(2) var<storage, read_write> bent: array<f32>;
var<immediate> job: Job;

fn matrix(k: u32) -> mat4x4<f32> {
    let i = k * 16u;
    return mat4x4<f32>(
        vec4<f32>(numbers[i], numbers[i + 1u], numbers[i + 2u], numbers[i + 3u]),
        vec4<f32>(numbers[i + 4u], numbers[i + 5u], numbers[i + 6u], numbers[i + 7u]),
        vec4<f32>(numbers[i + 8u], numbers[i + 9u], numbers[i + 10u], numbers[i + 11u]),
        vec4<f32>(numbers[i + 12u], numbers[i + 13u], numbers[i + 14u], numbers[i + 15u]),
    );
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x;
    if (k >= job.count) {
        return;
    }
    let i = job.from_at + k * 5u;
    let to = job.to_at + k * 3u;
    var out = vec3<f32>(0.0);
    if (job.hidden != 0u) {
        // (Nowhere: a triangle of no size, which no ray meets.)
        bent[to] = 0.0;
        bent[to + 1u] = -1.0e6;
        bent[to + 2u] = 0.0;
        return;
    }
    let place = vec4<f32>(bitcast<f32>(vertices[i]), bitcast<f32>(vertices[i + 1u]), bitcast<f32>(vertices[i + 2u]), 1.0);
    let bones = vertices[i + 3u];
    let weights = vertices[i + 4u];
    var all = 0.0;
    for (var b = 0u; b < 4u; b++) {
        let w = f32((weights >> (b * 8u)) & 255u) / 255.0;
        if (w > 0.0) {
            let bone = min((bones >> (b * 8u)) & 255u, job.bone_count - 1u);
            out += (matrix(job.bones + bone) * place).xyz * w;
            all += w;
        }
    }
    out = out / max(all, 0.001);
    if (job.cloth_at != 0xffffffffu) {
        let c = job.cloth_at + k * 3u;
        let on = vec3<f32>(numbers[c], numbers[c + 1u], numbers[c + 2u]);
        if (any(on != vec3<f32>(0.0))) {
            out = (matrix(job.cloth_matrix) * vec4<f32>(on, 1.0)).xyz;
        }
    }
    bent[to] = out.x;
    bent[to + 1u] = out.y;
    bent[to + 2u] = out.z;
}
