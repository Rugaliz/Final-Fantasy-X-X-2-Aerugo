//! Scratch (not committed): a game file's bytes from the VFS to a work file (zz_dump <path> <out>).
fn main() {
    let dir = std::env::var("AERUGO_GAME_DIR").unwrap();
    let inst = aerugo_vfs::Install::inspect(dir);
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let a: Vec<String> = std::env::args().collect();
    let d = vfs.read(&a[1]).unwrap();
    std::fs::write(&a[2], d).unwrap();
}
