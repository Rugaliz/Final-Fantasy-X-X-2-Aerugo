//! Scratch (not committed): print or save a file from the game archives.
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = std::env::args().nth(1).unwrap();
    let d = vfs.read(&path).unwrap();
    match std::env::args().nth(2) {
        Some(out) => std::fs::write(out, &d[..]).unwrap(),
        None => print!("{}", String::from_utf8_lossy(&d)),
    }
}
