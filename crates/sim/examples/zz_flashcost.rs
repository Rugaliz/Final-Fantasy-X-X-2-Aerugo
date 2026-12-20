//! What the field's always-loaded movies cost a frame: zz_flashcost
use aerugo_sim::flash::{Movie, autosave};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let swf = aerugo_formats::swf::Swf::parse(&vfs.read(autosave::PATH).unwrap()).unwrap();
    let mut v = autosave::AutoSavingView::new(Movie::placed(autosave::PATH, swf, autosave::SCREEN_SHARE));
    for f in 0..400 {
        v.advance();
        if f % 20 == 0 {
            let mut c = aerugo_sim::ui2d::Canvas::new();
            let t = std::time::Instant::now();
            v.draw(&mut c);
            println!("{f}: {} draws in {:?}", c.draws.len(), t.elapsed());
        }
    }
}
