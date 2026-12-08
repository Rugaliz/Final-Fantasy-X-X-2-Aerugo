// Scratch (never commit): which meshes have vertices near a game-space place (x, z), and their heights.
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap();
    let v: Vec<f32> = a.map(|s| s.parse().unwrap()).collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    let m = aerugo_formats::mesh::read_model(&c).unwrap();
    for (sx, sz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        for mesh in &m.meshes {
            let vb = c.vertex_buffer();
            let mut n: Vec<[f32; 3]> = Vec::new();
            for s in &mesh.segments {
                let Some(v) = s.positions() else { continue };
                for k in 0..v.count as usize {
                    let at = v.data.start + k * v.stride as usize;
                    n.push(std::array::from_fn(|i| {
                        f32::from_le_bytes(vb[at + i * 4..at + i * 4 + 4].try_into().unwrap())
                    }));
                }
            }
            n.retain(|p| (p[0] * 10.0 * sx - v[0]).hypot(p[2] * 10.0 * sz - v[1]) < v[2]);
            if !n.is_empty() {
                let lo = n.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                let hi = n.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
                println!("sign ({sx},{sz}) {} obj {} verts {} y {lo}..{hi}", mesh.name, mesh.object, n.len());
            }
        }
    }
}
