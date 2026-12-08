// Scratch (never commit): a map package's display objects.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for p in std::env::args().skip(1) {
        let d = vfs.read(&p).unwrap();
        let m = aerugo_sim::field::map_objects::MapObjects::from_map_package(&d).unwrap();
        for (i, o) in m.objects.iter().enumerate() {
            println!("{i}: {o:?}");
        }
        println!(
            "pages {:?}",
            (0..8)
                .map(|k| u32::from_le_bytes(d[0x18 + 4 * k..0x1c + 4 * k].try_into().unwrap()))
                .collect::<Vec<_>>()
        );
    }
}
