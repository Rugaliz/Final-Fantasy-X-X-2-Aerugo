// Scratch (never commit): event numbers to scripts.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = aerugo_sim::field::FileTable::load(&vfs).unwrap();
    for a in std::env::args().skip(1) {
        let n: usize = a.parse().unwrap();
        println!("{n} {:?}", t.event_script(n));
    }
}
