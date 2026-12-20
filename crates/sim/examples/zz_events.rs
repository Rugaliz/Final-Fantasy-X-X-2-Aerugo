//! Event numbers' files: zz_events FROM TO
fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|x| usize::from_str_radix(&x, 16).unwrap()).collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = aerugo_sim::field::FileTable::load(&vfs).unwrap();
    for n in a[0]..=a[1] {
        println!("{n:#x}: {:?}", t.path(0xc, n * 0x12));
    }
}
