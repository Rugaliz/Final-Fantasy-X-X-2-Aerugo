// Scratch (never commit): how a map's walk mesh fits its model, under the four sign choices.
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for path in std::env::args().skip(1) {
        let Some(wp) = aerugo_sim::field::walk_mesh_path(&path) else {
            println!("{path}: no walk mesh path");
            continue;
        };
        let Ok(d) = vfs.read(&wp) else {
            println!("{path}: {wp} missing");
            continue;
        };
        let Some(w) = aerugo_sim::field::walk_mesh::WalkMesh::from_map_package(&d, 0) else {
            println!("{wp}: no walk mesh");
            continue;
        };
        let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
        let m = aerugo_formats::mesh::read_model(&c).unwrap();
        let vb = c.vertex_buffer();
        let mut vs: Vec<[f32; 3]> = Vec::new();
        for mesh in m.meshes.iter().filter(|m| m.kind == 0) {
            for s in &mesh.segments {
                let Some(v) = s.positions() else { continue };
                for k in 0..v.count as usize {
                    let at = v.data.start + k * v.stride as usize;
                    let p: [f32; 3] = std::array::from_fn(|i| {
                        f32::from_le_bytes(vb[at + i * 4..at + i * 4 + 4].try_into().unwrap())
                    });
                    let wm = mesh.world;
                    vs.push(std::array::from_fn(|r| {
                        (wm[r] * p[0] + wm[4 + r] * p[1] + wm[8 + r] * p[2] + wm[12 + r]) * 10.0
                    }));
                }
            }
        }
        let pts: Vec<[f32; 3]> = w.verts.iter().map(|v| v.map(|x| f32::from(x) / w.scale)).collect();
        let pts: Vec<[f32; 3]> = pts.iter().map(|p| *p).collect();
        let b = |k: usize| {
            (
                pts.iter().map(|p| p[k]).fold(f32::MAX, f32::min),
                pts.iter().map(|p| p[k]).fold(f32::MIN, f32::max),
            )
        };
        print!("{path}: scale {} x {:?} y {:?} z {:?} |", w.scale, b(0), b(1), b(2));
        for (sx, sz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let n = pts
                .iter()
                .step_by((pts.len() / 200).max(1))
                .filter(|p| {
                    vs.iter().any(|v| {
                        ((v[0] * sx - p[0]).powi(2) + (v[2] * sz - p[2]).powi(2) + (-v[1] - p[1]).powi(2))
                            .sqrt()
                            < 8.0
                    })
                })
                .count();
            print!(" ({sx},{sz}) {n}");
        }
        println!();
        // By band of z: fits per sign choice.
        for band in -12..12 {
            let (lo, hi) = (band as f32 * 100.0, band as f32 * 100.0 + 100.0);
            let sel: Vec<&[f32; 3]> = pts.iter().filter(|p| p[2] >= lo && p[2] < hi).collect();
            if sel.is_empty() {
                continue;
            }
            print!(
                "  z {lo}..{hi}: {} verts, y {:.0}..{:.0}, x {:.0}..{:.0}:",
                sel.len(),
                sel.iter().map(|p| p[1]).fold(f32::MAX, f32::min),
                sel.iter().map(|p| p[1]).fold(f32::MIN, f32::max),
                sel.iter().map(|p| p[0]).fold(f32::MAX, f32::min),
                sel.iter().map(|p| p[0]).fold(f32::MIN, f32::max)
            );
            for (sx, sz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let n = sel
                    .iter()
                    .filter(|p| {
                        vs.iter().any(|v| {
                            ((v[0] * sx - p[0]).powi(2) + (v[2] * sz - p[2]).powi(2) + (-v[1] - p[1]).powi(2))
                                .sqrt()
                                < 10.0
                        })
                    })
                    .count();
                print!(" ({sx},{sz}) {n}");
            }
            println!();
        }
    }
}
