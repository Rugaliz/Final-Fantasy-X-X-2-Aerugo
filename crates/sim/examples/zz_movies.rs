// Scratch (never commit): the real lists through MovieLists::path for English text with Japanese audio: files that
// are not _jp / shared, and the text movies.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let m = aerugo_sim::field::MovieLists::load(&vfs);
    let mut n: Vec<_> = m.jp.keys().copied().collect();
    n.sort();
    for k in n {
        let p = m.path(k, true, 1).unwrap();
        if p.contains("_us") || m.jp.get(&k) != m.asia.get(&k) {
            println!("{k}: {p}");
        }
    }
    println!(
        "{} movies; all exist: {}",
        m.jp.len(),
        m.jp.keys().all(|k| vfs.size(m.path(*k, true, 1).unwrap()).is_some()
            && vfs.size(m.path(*k, false, 1).unwrap()).is_some())
    );
}
