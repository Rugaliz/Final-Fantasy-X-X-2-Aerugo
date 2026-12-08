// Scratch (never commit): a lesson's menu stepped in the sim.
use aerugo_sim::field::{Event, Input, MenuRequest};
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
    if let Some(t) = ev.state.stat_tables.clone() {
        aerugo_sim::stats::recompute(&t, &mut ev.vm.memory.global[0], &mut ev.state.stats);
    }
    let before = ev.vm.memory.global[0][..0x68c0].to_vec();
    let lesson: u32 = std::env::args().nth(1).map_or(1, |a| a.parse().unwrap());
    ev.state.menu = Some(MenuRequest { mode: 0x4080_0000 | lesson, open: false });
    for f in 0..4000 {
        let mut i = Input::default();
        i.confirm = f % 40 == 39;
        ev.step(i);
        let st = &ev.state;
        if std::env::var("AEONS").is_ok() && f % 50 == 0 {
            if let Some(m) = st.main_menu.as_ref() {
                println!(
                    "f{f} list {:?} aeons {:?} learn {:?}",
                    m.aeon_list,
                    m.aeons.as_ref().map(|a| (
                        a.pick.is_some(),
                        a.learn.as_ref().map(|w| (w.rows, w.cursor, w.result)),
                        a.learnable.len()
                    )),
                    0
                );
            }
        }
        if std::env::var("TRACE").is_ok() && f < 200 {
            println!(
                "f{f} lesson {:?} aeons {:?} pick {:?} dummy {:?} wins {}",
                st.lesson.as_ref().map(|l| l.state),
                st.main_menu.as_ref().map(|m| m.aeons.is_some()),
                st.main_menu
                    .as_ref()
                    .and_then(|m| m.aeons.as_ref())
                    .map(|a| (a.pick.clone(), a.bar.as_ref().map(|b| (b.state, b.result)))),
                st.menu_dummy,
                st.windows.iter().filter(|w| w.to.text.on).count()
            );
        }
        if f % 100 == 0 || st.menu.is_none() {
            let wins: Vec<String> = st
                .windows
                .iter()
                .enumerate()
                .filter(|(_, w)| w.to.frame.on || w.to.text.on)
                .map(|(k, w)| {
                    format!(
                        "w{k} msg {:?} '{}'",
                        w.message,
                        w.message
                            .and_then(|m| st.messages.get(m))
                            .map(|m| m.text.chars().take(40).collect::<String>())
                            .unwrap_or_default()
                    )
                })
                .collect();
            println!(
                "f{f} lesson {:?} dummy {:?} grid {} machine {:?} wins {:?}",
                st.lesson.as_ref().map(|l| l.state),
                st.menu_dummy,
                st.grid_running,
                ev.menu_machine
                    .as_ref()
                    .map(|m| (m.vm.phase, m.vm.workers.iter().map(|w| w.contexts.len()).collect::<Vec<_>>())),
                wins
            );
        }
        if st.menu.is_none() {
            println!("closed at {f}");
            break;
        }
    }
    let after = &ev.vm.memory.global[0][..0x68c0];
    let diff: Vec<usize> = (0..0x68c0).filter(|&k| before[k] != after[k]).collect();
    println!("save differs at {} bytes: {:x?}", diff.len(), &diff[..diff.len().min(12)]);
}
