fn main() {
    let inst = aerugo_vfs::Install::inspect(std::env::var("AERUGO_GAME_DIR").unwrap());
    let mut v = aerugo_vfs::Vfs::new();
    v.mount_install(&inst).unwrap();
    use std::io::Write;
    std::io::stdout().write_all(&v.read(&std::env::args().nth(1).unwrap()).unwrap()).unwrap();
}
