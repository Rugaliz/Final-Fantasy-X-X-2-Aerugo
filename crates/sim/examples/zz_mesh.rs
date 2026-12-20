//! Private scratch: zz_mesh MAP x z: a map's walk mesh: its joined pieces (size, bounds, kinds at their rims) and the triangles near (x, z).
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let d = vfs.read(&a[1]).unwrap();
    let m = aerugo_sim::field::walk_mesh::WalkMesh::from_map_package(&d, 0).unwrap();
    println!("{} triangles, {} corners, scale {}", m.tris.len(), m.verts.len(), m.scale);
    let v = |i: i16| {
        let p = m.verts[i as usize];
        [f32::from(p[0]) / m.scale, f32::from(p[1]) / m.scale, f32::from(p[2]) / m.scale]
    };
    let mut piece = vec![usize::MAX; m.tris.len()];
    let mut n = 0;
    for s in 0..m.tris.len() {
        if piece[s] != usize::MAX {
            continue;
        }
        let mut todo = vec![s];
        piece[s] = n;
        while let Some(t) = todo.pop() {
            for k in m.tris[t].next {
                if k >= 0 && piece[k as usize] == usize::MAX {
                    piece[k as usize] = n;
                    todo.push(k as usize);
                }
            }
        }
        n += 1;
    }
    for p in 0..n {
        let ts: Vec<usize> = (0..m.tris.len()).filter(|&t| piece[t] == p).collect();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut kinds: BTreeMap<u32, usize> = BTreeMap::new();
        for &t in &ts {
            *kinds.entry(m.tris[t].attr & 0x7f).or_default() += 1;
            for c in m.tris[t].v {
                let q = v(c);
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
        }
        println!("piece {p}: {} triangles {lo:.0?} .. {hi:.0?} kinds {kinds:x?}", ts.len());
    }
    let (x, z): (f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mid = |t: usize| {
        let c = m.tris[t].v.map(v);
        [0, 1, 2].map(|k| (c[0][k] + c[1][k] + c[2][k]) / 3.0)
    };
    let mut near: Vec<usize> = (0..m.tris.len()).collect();
    near.sort_by(|&p, &q| {
        let d = |t: usize| (mid(t)[0] - x).hypot(mid(t)[2] - z);
        d(p).total_cmp(&d(q))
    });
    for &t in near.iter().take(24) {
        println!(
            "tri {t} at {:.0?} kind {:x} attr {:x} next {:?} corners {:.0?}",
            mid(t),
            m.tris[t].attr & 0x7f,
            m.tris[t].attr,
            m.tris[t].next,
            m.tris[t].v.map(v)
        );
    }
}
