// Scratch (never commit): an event from a save, the stick held one way, the actors and map changes printed.
use aerugo_sim::field::{Event, Input};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let game = aerugo_formats::Game::Ffx;
    let save = aerugo_sim::save::SaveGame::import_steam(game, &std::fs::read(&a[1]).unwrap()).unwrap();
    let name = &a[2];
    let path = format!("ffx_ps2/ffx/master/jppc/event/obj/{}/{name}/{name}.ebp", &name[..2]);
    let mut ev = Event::load(&vfs, game, &path, aerugo_vfs::Language::English).unwrap();
    let mut sv = ev.save();
    let n = sv.image.len().min(save.image.len());
    sv.image[..n].copy_from_slice(&save.image[..n]);
    sv.position = None;
    if let Some(st) = std::env::var("STORY").ok().and_then(|v| v.parse::<u16>().ok()) {
        sv.image[0xbec..0xbee].copy_from_slice(&st.to_le_bytes());
    }
    if std::env::var_os("AURON").is_some() {
        sv.image[0x3d58..0x3d5b].copy_from_slice(&[0, 2, 0xff]);
        sv.image[0x55f8 + 2 * 0x94] |= 0x10;
    }
    println!(
        "party {:02x?} joined auron {}",
        &sv.image[0x3d58..0x3d5b],
        sv.image[0x55f8 + 2 * 0x94] >> 4 & 1
    );
    ev.restore(&sv);
    let frames: u32 = a[3].parse().unwrap();
    let sx: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let sy: f32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    for f in 0..frames {
        let mut input = Input::default();
        input.stick = [sx, sy];
        input.confirm = f % 30 == 29;
        ev.load_motion_frames(&vfs);
        if ev.movie_needing_length().is_some() {
            ev.set_movie_frames(30);
        }
        ev.step(input);
        if let Some(j) = ev.state.jump {
            println!("frame {f}: jump {j:?}");
            break;
        }
        if f % 60 == 0 {
            let acts: Vec<String> = ev
                .state
                .actors
                .iter()
                .enumerate()
                .filter(|(_, a)| a.model.is_some_and(|m| m >> 12 == 0))
                .map(|(i, a)| {
                    format!("{i}:{:#x}@({:.0},{:.0},{:.0})", a.model.unwrap(), a.pos[0], a.pos[1], a.pos[2])
                })
                .collect();
            println!(
                "frame {f}: player {:?} control {} battle {} {}",
                ev.state.player,
                ev.state.user_control,
                ev.state.battle.is_some(),
                acts.join(" ")
            );
        }
    }
}
