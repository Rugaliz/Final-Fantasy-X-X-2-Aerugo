//! Scratch (never commit): the union of a phyre model's mesh bounds.
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for path in std::env::args().skip(1) {
        let d = vfs.read(&path).unwrap();
        let c = aerugo_formats::phyre::Cluster::parse(d).unwrap();
        let m = aerugo_formats::mesh::read_model(&c).unwrap();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for mesh in &m.meshes {
            for k in 0..3 {
                lo[k] = lo[k].min(mesh.bounds_min[k]);
                hi[k] = hi[k].max(mesh.bounds_min[k] + mesh.bounds_size[k]);
            }
        }
        println!("{path}: min {lo:?} max {hi:?} size {:?}", [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]);
    }
}
