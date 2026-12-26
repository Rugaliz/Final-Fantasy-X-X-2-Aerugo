//! FINAL FANTASY X-2's side of the shared runtime.
//!
//! The two games run the same script machine and largely the same natives, but an id shared by both is no proof: FFX's
//! implementation serves FFX-2 only where the original's code was compared and found equal ([`same_natives`]), or was
//! read and differs in nothing but a rule of certain scenes ([`natives`]). Every other native is missing here, and
//! says so when a script calls it. Values the runtime needs from the game are [`crate::rules::Rules`].

pub mod body;
pub mod kernel;
pub mod natives;
mod same_natives;
pub mod start;
pub mod window;

#[cfg(test)]
mod tests {
    use aerugo_formats::Game;

    use super::start;
    use crate::field::{Event, FileTable, Input};

    /// Runs an event of FFX-2 for some steps (nothing without the game's files).
    fn run(place: &str, steps: u32) -> Option<Event> {
        let install = aerugo_vfs::install_from_env()?;
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).ok()?;
        let table = FileTable::of(&vfs, Game::Ffx2)?;
        let path = |n: &str| format!("ffx_ps2/ffx2/master/jppc/event/obj/{}/{n}/{n}.ebp", &n[..2]);
        let at = start::parse(place, |n| table.event_number(&path(n))).expect("an event");
        let script = table.event_script(usize::from(at.event)).expect("its script");
        let mut event =
            Event::load(&vfs, Game::Ffx2, &script, aerugo_vfs::Language::English).expect("it opens");
        event.restore(&start::new_game(at, &vfs, aerugo_vfs::Language::English));
        for _ in 0..steps {
            event.step(Input::default());
        }
        Some(event)
    }

    /// The first field the player walks: Luca's stadium steps, Rikku (model 0x1a) in the lead, on FFX-2's own mesh.
    #[test]
    fn the_first_field_opens() {
        let Some(e) = run("open0100", 60) else { return };
        assert!(
            e.map_model
                .as_deref()
                .is_some_and(|m| m.starts_with("ffx-2_data/") && m.ends_with("lchb01.dae.phyre"))
        );
        assert!(e.state.walk_mesh.is_some() && e.state.user_control);
        let player = e.state.player.expect("a player");
        assert_eq!(e.state.actors[player].model, Some(0x1a));
        assert_eq!(e.vm.faults, vec![]);
        assert_eq!((e.state.scene, e.state.event_number), (None, Some(0xb9)), "FFX's scene rules stay off");
    }

    /// A map only FFX-2 has (its package is not looked for among FFX's), and Yuna (model 1) on Kilika's path.
    #[test]
    fn maps_are_the_games_own() {
        let Some(e) = run("openbtl", 2) else { return };
        assert!(
            e.map_model.as_deref().is_some_and(|m| m.ends_with("lchb19.dae.phyre"))
                && e.state.walk_mesh.is_some()
        );
        let Some(e) = run("kino0000@0,1200", 30) else { return };
        let player = e.state.player.expect("a player");
        assert_eq!((e.state.actors[player].model, e.state.user_control), (Some(1), true));
        assert_eq!(e.vm.faults, vec![]);
    }

    /// Luca's first scene: its line in a window, for as long as its voice lasts, then the jump to the stadium's steps.
    #[test]
    fn the_first_scene_speaks_and_goes_on() {
        let Some(mut e) = run("open0000", 0) else { return };
        let mut shown = Vec::new();
        for _ in 0..400 {
            e.step(Input::default());
            let r = &e.state.ffx2_windows.records[0];
            if r.on && r.count > 0 && r.shown == r.count {
                shown.push((r.count, r.at.map(f32::round), r.size.map(f32::round)));
            }
            if e.state.jump.is_some() {
                break;
            }
        }
        assert_eq!(e.state.jump, Some((0xb9, 0)));
        // ("Rikku" and the separator, then "Hold still!"; the original's own code gives the same place and size.)
        assert!(shown.len() > 30 && shown.iter().all(|s| *s == shown[0]), "{shown:?}");
        assert_eq!(e.vm.faults, vec![]);
    }

    /// The clerk at the desk of Luca's square is talked to: she asks, the second answer is picked, and what she says
    /// to it stands at her head.
    #[test]
    fn a_person_of_luca_asks_and_is_answered() {
        use super::window::choice::Stage;
        const CLERK: usize = 4;
        let Some(mut e) = run("lchb0000@0,1200", 60) else { return };
        let player = e.state.player.expect("a player");
        let to = e.state.workers.list[CLERK].position();
        // (From the entrance up to the desk.)
        for _ in 0..400 {
            let at = e.state.workers.list[player].position();
            if at[0] > -293.0 {
                break;
            }
            let turn = e.state.cam.heading() - (to[2] - at[2]).atan2(to[0] - at[0]);
            e.step(Input { stick: [turn.sin(), turn.cos()], ..Input::default() });
        }
        let press = |pad: u32| Input { confirm: pad == 0x20, pad, held: pad, ..Input::default() };
        // (The body's own turn takes a while; then the talk button.)
        for _ in 0..30 {
            e.step(Input::default());
        }
        e.step(press(0x20));
        let wait = |e: &mut Event, what: &dyn Fn(&Event) -> bool| {
            (0..200).any(|_| {
                e.step(Input::default());
                what(e)
            })
        };
        let asked = |e: &Event| e.state.ffx2_windows.records[2].choice;
        assert!(wait(&mut e, &|e| asked(e).stage == Stage::Asking), "she asks");
        assert!(!e.state.user_control, "the player stands while asked");
        assert_eq!(e.state.windows[2].message, Some(2));
        // (She looks at the player: 507a.)
        let clerk = e.state.chrs[CLERK].as_ref().expect("her body");
        assert_eq!((clerk.u8(0x40d), clerk.u32(0x4c0)), (2, player as u32 + 1));
        assert!(clerk.f32(0x418) > 0.5, "her head has gone over to them");
        e.step(press(0x4000));
        e.step(Input::default());
        assert_eq!(asked(&e).at, 1);
        e.step(press(0x20));
        let reply = |e: &Event| e.state.windows[0].text_state() == 3;
        assert!(wait(&mut e, &reply), "she answers");
        assert_eq!((asked(&e).picked, e.state.windows[0].message), (Some(1), Some(4)));
        let r = &e.state.ffx2_windows.records[0];
        let corner = [r.at[0] + r.size[0], r.at[1] + r.size[1]];
        assert!((corner[0] - 246.0).abs() < 12.0 && (corner[1] - 238.0).abs() < 12.0, "{corner:?}");
        assert_eq!(e.vm.faults, vec![]);
    }

    /// A woman walking about Luca's square (worker 6), talked to: her body turns to Yuna by itself, with its own
    /// turning motion, and back once she has spoken.
    #[test]
    fn a_walker_of_luca_turns_to_the_player() {
        use crate::chr::{FACING, MOTION};
        const WALKER: usize = 6;
        let Some(mut e) = run("lchb0000@0,1200", 60) else { return };
        let player = e.state.player.expect("a player");
        // How far she is and how far she faces off the player.
        let between = |e: &Event| {
            let [a, b] = [WALKER, player].map(|w| e.state.workers.list[w].position());
            let facing = e.state.chrs[WALKER].as_ref().expect("her body").f32(FACING);
            let off = crate::chr::wrap(facing - (b[2] - a[2]).atan2(b[0] - a[0]));
            ((b[0] - a[0]).hypot(b[2] - a[2]), off, (a[2] - b[2]).atan2(a[0] - b[0]))
        };
        for _ in 0..400 {
            let (far, _, way) = between(&e);
            if far < 14.0 {
                break;
            }
            let turn = e.state.cam.heading() - way;
            e.step(Input { stick: [turn.sin(), turn.cos()], ..Input::default() });
        }
        assert!(between(&e).1.abs() > 0.5, "she walks past");
        e.step(Input::default());
        e.step(Input { confirm: true, pad: 0x20, held: 0x20, ..Input::default() });
        let mut motions = Vec::new();
        for _ in 0..30 {
            e.step(Input::default());
            motions.push(e.state.chrs[WALKER].as_ref().expect("her body").u32(MOTION));
        }
        assert!(motions.contains(&0x600e_1004), "{motions:x?}");
        assert!(between(&e).1.abs() < 0.01, "she faces the player: {}", between(&e).1);
        assert_eq!(e.vm.faults, vec![]);
    }

    /// Windows as the original's own code opens them, run offline (re/tools/emu/x2_window.py).
    #[test]
    fn windows_go_where_the_originals_do() {
        use super::window;
        let Some(mut e) = run("open0000", 0) else { return };
        // Message, x, y, align, frame type, flags: the corner, the centre and the size.
        type Case = ([i32; 6], [f32; 2], [f32; 2], [f32; 2]);
        const CASES: [Case; 5] = [
            ([1, 256, 448, 4, 1, 0x401], [148.081, 352.474], [256.0, 367.174], [215.838, 29.4]),
            ([1, 20, 20, 0, 0, 0], [41.4, 33.2], [149.194, 57.74], [215.587, 49.08]),
            ([1, 500, 400, 3, 0, 0], [253.413, 332.794], [361.206, 357.334], [215.587, 49.08]),
            ([9, 100, 300, 1, 0, 0], [100.0, 267.96], [185.241, 283.98], [170.482, 32.04]),
            ([1, 100, 300, 0, 1, 0x401], [100.0, 300.0], [207.794, 325.54], [215.587, 51.08]),
        ];
        let image = e.vm.memory.global[0].clone();
        let g = &mut e.state;
        for ([message, x, y, align, style, flags], at, centre, size) in CASES {
            g.ffx2_windows.records = Default::default();
            let win = &mut g.windows[0];
            (win.message, win.x, win.y, win.align) = (Some(message as usize), x, y, align);
            (win.style, win.flags) = (Some(style as u8), flags as u32);
            window::open(g, 0, &image, 0);
            let r = &g.ffx2_windows.records[0];
            let near = |a: [f32; 2], b: [f32; 2]| (0..2).all(|k| (a[k] - b[k]).abs() < 1e-3);
            assert!(near(r.at, at) && near(r.centre, centre) && near(r.size, size), "{message} {r:?}");
        }
    }
}
