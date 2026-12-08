use aerugo_formats::phyre::Cluster;
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let find: Vec<usize> = (0..d.len() - 4).filter(|&i| &d[i..i + 4] == b"DXBC").collect();
    let c = Cluster::parse(d.clone()).unwrap();
    let e = aerugo_formats::effect::read_effect(&c).unwrap();
    for sp in &e.scene_passes {
        for (i, s) in sp.shaders.iter().enumerate() {
            for (j, p) in s.iter().enumerate() {
                let at = |b: &Option<Vec<u8>>| {
                    b.as_ref().and_then(|b| find.iter().position(|&o| d[o..].starts_with(b)))
                };
                println!(
                    "{} shader {i} pass {j} vs {:?} ps {:?} raster {:?} depth {:?} blend {:?} {:?}",
                    sp.kind,
                    at(&p.vertex),
                    at(&p.fragment),
                    p.state.raster,
                    p.state.depth,
                    p.state.blend,
                    p.state.targets[0]
                );
            }
        }
    }
    println!("{:?}", aerugo_formats::mesh::first_material(&c).map(|m| (m.values, m.samplers)));
}
