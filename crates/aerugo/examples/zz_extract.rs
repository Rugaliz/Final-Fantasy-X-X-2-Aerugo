// Scratch (never commit): copy a game file out of the archives.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let a: Vec<String> = std::env::args().collect();
    std::fs::write(&a[2], vfs.read(&a[1]).unwrap()).unwrap();
}
