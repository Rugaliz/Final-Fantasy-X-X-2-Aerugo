// Scratch (never commit): a model's skeleton and the bone index range / weights of each segment.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for p in std::env::args().skip(1) {
        let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&p).unwrap().to_vec()).unwrap();
        let m = aerugo_formats::mesh::read_model(&c).unwrap();
        for mesh in &m.meshes {
            println!("{p} {} segments {}", mesh.name, mesh.segments.len());
            for (i, s) in mesh.segments.iter().enumerate() {
                let mat = mesh.materials.get(s.material as usize).map(|x| x.effect.clone());
                let f = |n: &str| s.stream(n).map(|st| aerugo_formats::mesh::stream_floats(&c, st));
                let pos =
                    s.positions().map(|st| aerugo_formats::mesh::stream_floats(&c, st)).unwrap_or_default();
                let lim = pos.iter().fold(0f32, |a, b| a.max(b.abs()));
                let names: Vec<String> = s.streams.iter().map(|x| format!("{:?}", x.semantic)).collect();
                println!(
                    "  seg {i} part {} verts {} max {lim} {:?} {}",
                    s.part,
                    pos.len() / 3,
                    mat,
                    names.join(",")
                );
                if let (Some(w), Some(ix)) = (f("SkinWeights"), f("SkinIndices")) {
                    let sums: Vec<f32> = w.chunks(4).map(|c| c.iter().sum()).collect();
                    let bad = sums.iter().filter(|x| (**x - 1.0).abs() > 0.02).count();
                    println!(
                        "    weight sums min {:?} max {:?} bad {bad} bones {:?} palette {}",
                        sums.iter().cloned().fold(9f32, f32::min),
                        sums.iter().cloned().fold(0f32, f32::max),
                        ix.iter().cloned().fold(0f32, f32::max),
                        s.skin_bones.len()
                    );
                }
                for n in ["SkinIndices", "SkinWeights", "BLENDINDICES", "BLENDWEIGHT"] {
                    if let Some(v) = f(n) {
                        println!("    {n}: max {:?} n {}", v.iter().cloned().fold(0f32, f32::max), v.len());
                    }
                }
            }
        }
    }
}
