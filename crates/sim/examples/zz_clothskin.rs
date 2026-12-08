//! Scratch (not committed): which skin records write a cloth group's vertices.
use aerugo_sim::chr::cloth::{ClothModel, ClothTriangles};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = ClothModel::from_chr(&std::fs::read(&a[1]).unwrap()).unwrap();
    let t = ClothTriangles::from_cdf(&std::fs::read(&a[2]).unwrap()).unwrap();
    let g: usize = a[3].parse().unwrap();
    let part = &m.parts[0];
    let gr = &part.groups[g];
    println!(
        "group {g} vertices {:?} pinned {} extras {:?} colliders {:?}",
        gr.vertices, gr.pinned, gr.extras, gr.colliders
    );
    let tri: std::collections::BTreeSet<usize> = t
        .groups
        .iter()
        .find(|x| x.1 as usize == g)
        .unwrap()
        .2
        .iter()
        .flat_map(|t| t.vertices)
        .map(|v| v as usize)
        .collect();
    println!("triangle vertices {tri:?}");
    for (i, v) in gr.vertices.iter().enumerate() {
        println!(
            "{} v{v} bind {:?}",
            if i < usize::from(gr.pinned as u16) { "PIN " } else { "free" },
            part.bind.get(usize::from(*v))
        );
    }
    for c in &gr.program {
        println!(
            "program kind {} {:?}",
            c.kind,
            c.links.iter().map(|l| (l.a, l.b, l.length)).collect::<Vec<_>>()
        );
    }
    println!("damping {} weight {} tail {}", gr.damping, gr.weight, gr.tail);
    for v in &tri {
        let mut s = String::new();
        for (i, r) in m.skin.iter().enumerate() {
            for x in &r.whole {
                if usize::from(x.vertex) == *v {
                    s += &format!(" whole(rec {i} bone {} base {} {:?})", r.bone, r.base, x.place);
                }
            }
            for x in &r.first {
                if usize::from(x.vertex) == *v {
                    s += &format!(" first(rec {i} bone {} w {:.3} {:?})", r.bone, x.weight, x.place);
                }
            }
            for x in &r.added {
                if usize::from(x.vertex) == *v {
                    s += &format!(" add(rec {i} bone {} w {:.3} {:?})", r.bone, x.weight, x.place);
                }
            }
        }
        println!("v{v} in group {:?}:{s}", gr.vertices.iter().position(|x| usize::from(*x) == *v));
    }
}
