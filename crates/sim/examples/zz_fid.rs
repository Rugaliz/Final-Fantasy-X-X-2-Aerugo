// Scratch (never commit): file table paths of a set.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = aerugo_sim::field::FileTable::load(&vfs).unwrap();
    let set: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    for i in 0..0x20 {
        println!("{i}: {:?}", t.path(set, i));
    }
}
