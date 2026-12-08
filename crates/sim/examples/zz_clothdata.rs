//! Scratch (not committed to Aerugo): a PS2 model's cloth data and a .cdf as Aerugo reads them.
//! zz_clothdata <model.chr> [<model.cdf>]
use aerugo_sim::chr::cloth::{ClothModel, ClothTriangles};

fn main() {
    let chr = std::fs::read(std::env::args().nth(1).expect("a .chr file")).expect("read");
    let Some(m) = ClothModel::from_chr(&chr) else {
        println!("no cloth");
        return;
    };
    for (k, p) in m.parts.iter().enumerate() {
        println!(
            "part {k}: bone {} vertices {} bind {} groups {}",
            p.bone,
            p.vertex_count,
            p.bind.len(),
            p.groups.len()
        );
        for (g, c) in p.groups.iter().enumerate() {
            let prog: Vec<String> =
                c.program.iter().map(|r| format!("{}x{}", r.kind, r.links.len())).collect();
            println!(
                "  group {g}: pinned {} weight {} vertices {} tail {} damping {} colliders {:?} extras {} program {}",
                c.pinned,
                c.weight,
                c.vertices.len(),
                c.tail,
                c.damping,
                c.colliders,
                c.extras.len(),
                prog.join(" ")
            );
            let max = c.vertices.iter().max().copied().unwrap_or(0);
            let links_max =
                c.program.iter().flat_map(|r| r.links.iter()).map(|l| l.a.max(l.b)).max().unwrap_or(0);
            println!(
                "    highest vertex {max}, highest point in the program {links_max}, extras {:?}",
                c.extras.iter().map(|e| e.element).collect::<Vec<_>>()
            );
        }
    }
    println!("colliders {:?}", m.colliders);
    println!("skin records {}", m.skin.len());
    if let Some(p) = std::env::args().nth(2) {
        let t = ClothTriangles::from_cdf(&std::fs::read(p).expect("read")).expect("a cdf");
        println!("box {:?} .. {:?}", t.min, t.max);
        for (part, group, tris) in &t.groups {
            let max = tris.iter().flat_map(|t| t.vertices).max().unwrap_or(0);
            let ids: std::collections::BTreeSet<u16> = tris.iter().map(|t| t.id).collect();
            println!(
                "  part {part} group {group}: {} triangles, highest vertex {max}, ids {ids:?}",
                tris.len()
            );
        }
    }
}
