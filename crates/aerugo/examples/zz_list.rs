// Scratch (never commit): archive paths containing a text, with sizes.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let pat = std::env::args().nth(1).unwrap();
    for (_, a) in vfs.archives() {
        for e in a.entries() {
            if e.path.contains(&pat) {
                println!("{} {}", e.path, e.size);
            }
        }
    }
}
