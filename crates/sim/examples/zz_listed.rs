//! The models event headers list: zz_listed EVENT…
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for e in std::env::args().skip(1) {
        let path = format!("ffx_ps2/ffx/master/jppc/event/obj/{}/{e}/{e}.ebp", &e[..2]);
        let ev = aerugo_sim::field::Event::load(
            &vfs,
            aerugo_formats::Game::Ffx,
            &path,
            aerugo_vfs::Language::English,
        )
        .unwrap();
        let l = ev.listed_models();
        println!(
            "{e}: {} {:?}",
            l.len(),
            l.iter().map(|p| p.rsplit('/').next().unwrap()).collect::<Vec<_>>()
        );
    }
}
