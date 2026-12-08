//! Scratch (not committed): the size of a game file in the VFS (zz_vfs <path>...).
fn main() {
    let dir = std::env::var("AERUGO_GAME_DIR").unwrap();
    let inst = aerugo_vfs::Install::inspect(dir);
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for p in std::env::args().skip(1) {
        println!("{p}: {:?}", vfs.size(&p));
    }
}
