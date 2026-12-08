//! Scratch (never commit): a map scene's GlobalCamera object bytes as floats, with the class's data shifts.
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for p in std::env::args().skip(1) {
        let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&p).unwrap()).unwrap();
        let cam = c
            .objects("PCameraPerspective")
            .into_iter()
            .find(|&o| c.string(o, "m_name").as_deref() == Some("GlobalCamera"))
            .unwrap();
        let k = c.namespace.class_index("PCameraPerspective").unwrap();
        for d in c.namespace.lineage(k) {
            println!("shift of class {d}: {}", c.namespace.data_shift(k, d));
        }
        let b = c.object_bytes(cam);
        println!("{p}: {} bytes", b.len());
        for (i, ch) in b.chunks(4).enumerate() {
            if ch.len() == 4 {
                let v = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                if i * 4 >= 0xb0 {
                    println!("{:#05x} {v}", i * 4);
                }
            }
        }
    }
}
