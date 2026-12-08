//! Scratch (never commit): a map model's meshes: display object, group, bounds.
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for p in std::env::args().skip(1) {
        let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&p).unwrap()).unwrap();
        let m = aerugo_formats::mesh::read_model(&c).unwrap();
        for x in &m.meshes {
            println!(
                "obj {:3} grp {:2} kind {} min {:?} size {:?} {}",
                x.object,
                x.group,
                x.kind,
                x.bounds_min.map(|v| v.round()),
                x.bounds_size.map(|v| v.round()),
                x.name
            );
        }
    }
}
