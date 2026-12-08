// Scratch (never commit): a character's cloth groups and colliders.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let d = vfs.read(&std::env::args().nth(1).unwrap()).unwrap();
    let m = aerugo_sim::chr::cloth::ClothModel::from_chr(&d).unwrap();
    for (k, p) in m.parts.iter().enumerate() {
        for (g, gr) in p.groups.iter().enumerate() {
            println!(
                "part {k} bone {} group {g}: pinned {} weight {} vertices {} damping {} tail {} colliders {:?} extras {:?} program {:?}",
                p.bone,
                gr.pinned,
                gr.weight,
                gr.vertices.len(),
                gr.damping,
                gr.tail,
                gr.colliders,
                gr.extras.iter().map(|e| (e.element, e.place)).collect::<Vec<_>>(),
                gr.program.iter().map(|r| (r.kind, r.links.len())).collect::<Vec<_>>()
            );
            if k == 0 && g == 0 {
                for r in &gr.program {
                    println!(
                        "   kind {}: {:?}",
                        r.kind,
                        r.links.iter().map(|l| (l.a, l.b, l.length.round())).collect::<Vec<_>>()
                    );
                }
            }
            let b: Vec<_> = gr.vertices.iter().map(|&v| p.bind[v as usize]).collect();
            println!("   bind {:?}", &b[..b.len().min(80)]);
        }
    }
    for (i, c) in m.colliders.iter().enumerate() {
        println!("collider {i}: {c:?}");
    }
}
