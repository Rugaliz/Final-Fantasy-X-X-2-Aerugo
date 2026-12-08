//! Scratch (never commit): a class's members with their offsets in a cluster.
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let a: Vec<String> = std::env::args().collect();
    let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&a[1]).unwrap()).unwrap();
    let k = c.namespace.class_index(&a[2]).unwrap();
    for m in c.namespace.all_members(k) {
        println!("{m:?}");
    }
}
