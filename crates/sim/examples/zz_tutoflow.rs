// Scratch (never commit): the tutorial sphere's talk flow in bsvr0200 (worker 13, entry 2).
use aerugo_sim::field::{Event, Input};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let game = aerugo_formats::Game::Ffx;
    let save = aerugo_sim::save::SaveGame::import_steam(
        game,
        &std::fs::read("/home/rugaliz91/git/FF X project/work/saves/ffx_912").unwrap(),
    )
    .unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/bs/bsvr0200/bsvr0200.ebp";
    let mut ev = Event::load(&vfs, game, path, aerugo_vfs::Language::English).unwrap();
    let mut sv = ev.save();
    let n = sv.image.len().min(save.image.len());
    sv.image[..n].copy_from_slice(&save.image[..n]);
    ev.restore(&sv);
    for _ in 0..120 {
        ev.load_motion_frames(&vfs);
        ev.step(Input::default());
    }
    println!("request {}", ev.request(13, 2, 2));
    let mut last = None;
    // Presses: confirm on the tutorial menu's first row, confirm on the lesson's page, then confirms through the
    // lesson; then cancel in the tutorial menu.
    for f in 0..4000 {
        let mut i = Input::default();
        let m = ev.state.menu.map(|m| m.mode);
        let lessons_done = f > 2880;
        i.confirm = f % 40 == 39 && !lessons_done;
        i.cancel = lessons_done && f % 40 == 39;
        ev.load_motion_frames(&vfs);
        ev.step(i);
        if m != last {
            println!(
                "f{f} menu {:x?} 01fb {} 01fa {} lesson {:?}",
                m,
                ev.state.menu_exit_value,
                ev.state.globals.menu_value_fa,
                ev.state.lesson.as_ref().map(|l| l.number)
            );
            last = m;
        }
    }
}
