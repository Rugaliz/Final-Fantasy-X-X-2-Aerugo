// Scratch (never commit): every PMaterial's effect variant import, and which mesh segments use the material.
use aerugo_formats::phyre::{Cluster, Pointer};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    for m in c.objects("PMaterial") {
        let fx = c.pointers_of(m).into_iter().find_map(|(off, _, p)| match (off, p) {
            (0, Pointer::User(u)) => c.import(u).map(|(id, _)| id),
            _ => None,
        });
        let mut users = Vec::new();
        for cls in ["PMeshSegment", "PMeshInstanceSegmentContext", "PMeshInstance", "PMesh"] {
            for o in c.objects(cls) {
                for (off, _, p) in c.pointers_of(o) {
                    if let Pointer::Object { target, .. } = p
                        && target == m
                    {
                        users.push(format!("{cls}+{off}"));
                    }
                }
            }
        }
        println!("{m:?} {} <- {}", fx.unwrap_or_default().rsplit('/').next().unwrap_or(""), users.join(","));
    }
}
