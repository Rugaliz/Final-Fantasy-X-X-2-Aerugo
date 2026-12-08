// Scratch (never commit): the meshes no instance points at, with what points at them; the class counts.
use aerugo_formats::phyre::{Cluster, Pointer};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    let used: Vec<_> = c.objects("PMeshInstance").into_iter().filter_map(|i| c.target(i, "m_mesh")).collect();
    for cl in [
        "PMeshInstance",
        "PMesh",
        "PMeshSegment",
        "PMeshInstanceBounds",
        "PNode",
        "PSkinnedMesh",
        "PMaterial",
        "PWorldMatrix",
        "PMeshInstanceList",
        "PInstanceListInstance",
        "PLocator",
        "PMorphMesh",
    ] {
        println!("{cl}: {}", c.objects(cl).len());
    }
    for m in c.objects("PMesh") {
        if used.contains(&m) {
            continue;
        }
        let segs = c.array_targets(m, "m_meshSegments");
        println!("unused mesh {m:?}: {} segments", segs.len());
        for s in segs {
            let idx: Vec<String> = c
                .describe(s)
                .iter()
                .map(|f| format!("{f:?}"))
                .filter(|s| s.contains("ount") || s.contains("Max"))
                .take(4)
                .collect();
            println!("   {idx:?}");
        }
        for cls in ["PMeshInstance", "PNode", "PAssetReference", "PMorphMesh"] {
            for o in c.objects(cls) {
                for (a, b, p) in c.pointers_of(o) {
                    if let Pointer::Object { target, .. } = p
                        && target == m
                    {
                        println!("   pointed at by {cls} {o:?} {a} {b}");
                    }
                }
            }
        }
    }
}
