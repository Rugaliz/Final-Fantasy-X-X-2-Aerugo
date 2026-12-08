// Scratch (never commit): a mesh's vertices by bands of game z.
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap();
    let names: Vec<String> = a.collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    println!(
        "instances {} meshes {} nodes {}",
        c.objects("PMeshInstance").len(),
        c.objects("PMesh").len(),
        c.objects("PNode").len()
    );
    let m = aerugo_formats::mesh::read_model(&c).unwrap();
    let vb = c.vertex_buffer();
    for mesh in m.meshes.iter().filter(|m| names.contains(&m.name)) {
        println!("{} obj {} world {:?}", mesh.name, mesh.object, mesh.world);
        for (i, s) in mesh.segments.iter().enumerate() {
            let Some(v) = s.positions() else { continue };
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for k in 0..v.count as usize {
                let at = v.data.start + k * v.stride as usize;
                let p: [f32; 3] = std::array::from_fn(|i| {
                    f32::from_le_bytes(vb[at + i * 4..at + i * 4 + 4].try_into().unwrap())
                });
                let g = [-p[0] * 10.0, -p[1] * 10.0, p[2] * 10.0];
                for j in 0..3 {
                    lo[j] = lo[j].min(g[j]);
                    hi[j] = hi[j].max(g[j]);
                }
            }
            println!(
                "  seg {i} tex {:?} n {} game {:.0?}..{:.0?}",
                mesh.materials.get(s.material as usize).and_then(|m| m.base_texture()),
                v.count,
                lo,
                hi
            );
        }
    }
}
