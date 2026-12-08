// Scratch (never commit): map packages by number (file set 0x13).
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = aerugo_sim::field::FieldState::file_table(&vfs).unwrap();
    let mut n = 0;
    for m in 0..4096usize {
        if let Some(p) = t.path(0x13, m * 2 + 1) {
            if std::env::args().skip(1).any(|a| p.contains(&a)) || (m >= 1000 && n < 6) {
                println!("{m:#x} {m}: {p}");
                n += 1;
            }
        }
    }
    println!("{:?}", t.path(0x13, 1029 * 2 + 1));
}
