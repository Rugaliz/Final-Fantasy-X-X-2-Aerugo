//! Field events of a real installation load with their map and text, initialize, and run (needs `AERUGO_GAME_DIR`).

use aerugo_formats::Game;
use aerugo_formats::script;
use aerugo_sim::field::{Event, Input, model_path};
use aerugo_vfs::{ArchiveId, GAME_DIR_ENV, Language, Vfs, install_from_env};

#[test]
fn ffx_events_load_and_run() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let paths: Vec<String> = vfs
        .archives()
        .filter(|(id, _)| *id == Some(ArchiveId::Ffx))
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| p.ends_with(".ebp") && script::is_script_path(p))
        .collect();
    let (mut events, mut with_map, mut initialized, mut with_text, mut bound, mut models_found, mut opened) =
        (0, 0, 0, 0, 0, 0, 0);
    let mut missing_models = std::collections::BTreeSet::new();
    for path in &paths {
        let mut ev =
            Event::load(&vfs, Game::Ffx, path, Language::English).unwrap_or_else(|e| panic!("{path}: {e}"));
        events += 1;
        with_map += usize::from(ev.map_model.is_some());
        with_text += usize::from(!ev.state.messages.is_empty());
        let mut window_opened = false;
        for _ in 0..300 {
            ev.step(Input { confirm: true, ..Input::default() });
            window_opened |= ev.state.windows.iter().any(|w| w.to.open);
        }
        initialized += usize::from(ev.initialized());
        opened += usize::from(window_opened);
        for a in &ev.state.actors {
            if let Some(id) = a.model {
                bound += 1;
                match model_path(Game::Ffx, id) {
                    Some(p) if vfs.size(&p).is_some() => models_found += 1,
                    _ => {
                        missing_models.insert(id);
                    }
                }
            }
        }
    }
    eprintln!(
        "{events} events: {with_map} with a map, {with_text} with English text, {initialized} initialized in 10 s, \
         {opened} opened a message window; {bound} actors bound a model, {models_found} of those models found \
         (missing ids: {:x?})",
        missing_models.iter().take(20).collect::<Vec<_>>()
    );
    assert!(events > 300);
    assert!(initialized * 10 >= events * 9, "{initialized} of {events} initialized");
    assert!(with_text * 2 >= events, "{with_text} of {events} have text");
    assert!(models_found * 10 >= bound * 9, "{models_found} of {bound} models found");
}

#[test]
fn save_round_trips_through_an_event() {
    use aerugo_sim::save::{FFX_IMAGE_SIZE, SaveGame};
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/bs/bsyt0000/bsyt0000.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    for _ in 0..90 {
        ev.step(Input::default());
    }
    let save = ev.save();
    assert_eq!(save.image.len(), FFX_IMAGE_SIZE);
    let back = SaveGame::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(back, save);
    let mut fresh = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    fresh.restore(&back);
    assert_eq!(&fresh.vm.memory.global[0][..FFX_IMAGE_SIZE], &save.image[..]);
    assert_eq!(fresh.tick, save.ticks);
}

/// A tutorial sphere's lesson (menu 0x4080_0002: the second Sphere Grid lesson) plays its script over the grid
/// with the lesson's save in place, runs to its end on confirms and puts the player's save back.
#[test]
fn a_lesson_runs_and_gives_the_save_back() {
    use aerugo_sim::field::MenuRequest;
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/bs/bsvr0200/bsvr0200.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    for _ in 0..60 {
        ev.step(Input::default());
    }
    if let Some(t) = ev.state.stat_tables.clone() {
        aerugo_sim::stats::recompute(&t, &mut ev.vm.memory.global[0], &mut ev.state.stats);
    }
    let before = ev.vm.memory.global[0][..0x68c0].to_vec();
    ev.state.menu = Some(MenuRequest { mode: 0x4080_0002, open: false });
    let mut texts = std::collections::BTreeSet::new();
    let mut steps = 0;
    while ev.state.menu.is_some() && steps < 3000 {
        let mut i = Input::default();
        i.confirm = steps % 40 == 39;
        ev.step(i);
        for w in ev.state.windows.iter().filter(|w| w.to.text.on) {
            texts.extend(w.message);
        }
        steps += 1;
    }
    assert!(ev.state.menu.is_none(), "the lesson did not end");
    assert!(texts.len() > 5, "the lesson showed {} texts", texts.len());
    assert_eq!(&ev.vm.memory.global[0][..0x68c0], &before[..]);
    assert!(ev.state.lesson.is_none() && ev.menu_machine.is_none());
}

/// With `AERUGO_RECORD_OUT` set, writes Aerugo's own run of an event as a recording (for checking the comparison
/// tool: comparing it must report no difference).
#[test]
fn record_own_run() {
    use aerugo_script::recording::{Record, encode};
    let (Some(inst), Some(out)) = (install_from_env(), std::env::var_os("AERUGO_RECORD_OUT")) else {
        eprintln!("skipped: needs {GAME_DIR_ENV} and AERUGO_RECORD_OUT");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/bs/bsyt0000/bsyt0000.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    ev.vm.trace = Some(Vec::new());
    let mut recs = vec![Record::Event {
        index: 1,
        path: "host0:/ffx/master/jppc/event/obj/bs/bsyt0000/bsyt0000.ebp".to_owned(),
    }];
    for f in 0..120u32 {
        recs.push(Record::Frame(f + 1));
        ev.step(Input::default());
        for t in ev.vm.trace.as_mut().unwrap().drain(..) {
            recs.push(Record::Instruction {
                worker: t.worker,
                level: t.level,
                pc: t.pc,
                op: t.op,
                operand: t.operand,
                depth: None,
            });
        }
    }
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("trace.bin"), encode(&recs)).unwrap();
}

/// The boot: the title is the system event, so nothing before a game's second scene writes the autosave (the attract
/// demo's bodies would, over the player's own); and a save made at a sphere names the music playing then, not the one the
/// scene began with.
#[test]
fn the_attract_demo_leaves_the_autosave_and_a_save_names_its_music() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let load = |name: &str| {
        let path = format!("ffx_ps2/ffx/master/jppc/event/obj/{}/{name}/{name}.ebp", &name[..2]);
        Event::load(&vfs, Game::Ffx, &path, Language::English).unwrap()
    };
    let mut ev = load("test20");
    ev.boot();
    assert_eq!(ev.vm.memory.global[0][..2], [0x17, 0]);
    let mut seen = Vec::new();
    for next in ["memochek", "loopdemo"] {
        for _ in 0..2000 {
            ev.load_motion_frames(&vfs);
            ev.step(Input::default());
            assert!(ev.state.autosave_file.is_none(), "{} writes an autosave", ev.name);
            if ev.state.jump.is_some() {
                break;
            }
        }
        assert!(ev.state.jump.is_some(), "{} goes on to {next}", ev.name);
        let (save, kept) = (ev.save(), ev.hand_over());
        let mut new = load(next);
        new.take_over(kept);
        new.restore(&save);
        ev = new;
        seen.push(ev.state.scene);
    }
    assert_eq!(seen, [Some(0x15c), Some(0x15d)]);
    for _ in 0..600 {
        ev.load_motion_frames(&vfs);
        ev.step(Input::default());
        assert!(ev.state.autosave_file.is_none(), "the demo writes an autosave");
    }
    // Kilika's dock after the landing: the scene began with the ship's music and has faded it.
    let word = |ev: &Event| u16::from_le_bytes([ev.vm.memory.global[0][0xa8], ev.vm.memory.global[0][0xa9]]);
    let mut dock = load("ptkl0100");
    dock.vm.memory.global[0][0xa8..0xaa].copy_from_slice(&0x7f0fu16.to_le_bytes());
    dock.state.sound.music = -1;
    dock.saves_music();
    assert_eq!(word(&dock), 0xffff);
    dock.state.sound.music = 0x16;
    dock.state.sound.music_volume[0x16] = 0x30;
    dock.saves_music();
    assert_eq!(word(&dock), 0x3016);
}

/// The Magus Sisters join (lmyt0100, worker 19): one name entry asks for the three names in turn, and the scene's own calls
/// for the second and third do not ask again.
#[test]
fn the_magus_sisters_are_named_in_turn() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/lm/lmyt0100/lmyt0100.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    // The temple's marks (the script's variables 3 and 5: Belgemine beaten and sent, one of the two seals open) and both keys.
    let vars = ev.vm.script.workers[19].vars.clone();
    let at = |v: usize| aerugo_script::memory::AREA0_OFFSET + vars[v].offset as usize;
    let mut save = ev.save();
    // (A name each: an empty one is refused.)
    for sister in 0xf..=0x11 {
        save.image[0x634c + sister * 0x14] = 0x50;
    }
    save.image[at(3)] |= 3;
    save.image[at(5)] |= 0x20;
    for key in [41010u16, 41011] {
        let k = usize::from(key & 0xfff);
        save.image[aerugo_sim::items::offset::KEY_ITEMS + k / 8] |= 1 << (k % 8);
        assert!(aerugo_sim::items::has_key_item(&save.image, key));
    }
    ev.restore(&save);
    for _ in 0..60 {
        ev.step(Input::default());
    }
    assert!(ev.request(19, 1, 2));
    let mut asked = Vec::new();
    let mut quiet = 0;
    for step in 0..12_000u32 {
        ev.load_motion_frames(&vfs);
        // (The scene's questions by confirm; a name by Start, then up to "Yes".)
        let window = ev.state.main_menu.as_ref().and_then(|m| m.name_entry.as_ref());
        let pad = match (window.map(|w| w.message.is_some()), step % 24) {
            (None | Some(true), 12) => 0x20,
            (Some(true), 0) => 0x1000,
            (Some(false), 12) => 0x800,
            _ => 0,
        };
        ev.step(Input { pad, confirm: pad == 0x20, ..Input::default() });
        let naming = ev.state.main_menu.as_ref().and_then(|m| m.name_entry.as_ref()).map(|n| n.n);
        if let Some(n) = naming {
            if asked.last() != Some(&n) {
                asked.push(n);
            }
            quiet = 0;
        } else if !asked.is_empty() {
            quiet += 1;
            if quiet > 300 {
                break;
            }
        }
    }
    assert_eq!(asked, [0xf, 0x10, 0x11]);
}

/// Before a match the players are chosen from a list the script builds of its own variables (0140), and Tidus' name in the
/// match's dictionary is the save's: a text within a text.
#[test]
fn a_match_lists_its_players() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    const STORY: usize = 0xbec;
    const NAMES: usize = 0x634c;
    let text = |s: &str| -> Vec<u8> {
        s.bytes().map(|b| if b.is_ascii_uppercase() { b - b'A' + 0x50 } else { b - b'a' + 0x70 }).collect()
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/bl/bltz0200/bltz0200.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    let mut save = ev.save();
    save.image[STORY..STORY + 2].copy_from_slice(&580u16.to_le_bytes());
    // (The team's players, by the match's dictionary, and how many they are.)
    save.image[0x162e..0x1634].copy_from_slice(&[0, 2, 3, 4, 5, 6]);
    save.image[0xc79] = 6;
    save.image[NAMES..NAMES + 6].copy_from_slice(&[text("Meena"), vec![0]].concat());
    ev.restore(&save);
    let mut listed = None;
    for step in 0..260 {
        ev.step(Input { confirm: step % 30 == 29, ..Input::default() });
        let image = &ev.vm.memory.global[0];
        listed = (0..8)
            .map(|w| aerugo_sim::field::msg_to::page_bytes(&ev.state, image, w))
            // (The one with a choice marker, and a player's name.)
            .find(|page| {
                page.windows(2).any(|b| b == [0x10, 0x30]) && page.windows(5).any(|b| b == text("Datto"))
            })
            .or(listed);
    }
    let listed = listed.expect("the list of the players");
    for name in ["Meena", "Datto", "Letty", "Jassu", "Botta", "Keepa"] {
        let name = text(name);
        assert_eq!(listed.windows(name.len()).filter(|w| *w == name).count(), 1, "{listed:02x?}");
    }
}

/// The Ochu of Kilika's woods (klyt0000): its script asks how the battle ended (7035). Beaten, it is gone and stays gone;
/// fled from, it is still there.
#[test]
fn a_beaten_ochu_leaves_the_woods() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    // The story in the save, the woods' own flags and the one for the Ochu; its worker, and the one that starts the battle.
    const STORY: usize = 0xbec;
    const FLAGS: usize = 0x3ac;
    const BEATEN: u8 = 4;
    const OCHU: usize = 14;
    const MEETING: usize = 33;
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/kl/klyt0000/klyt0000.ebp";
    for (result, beaten) in [(2u8, true), (3, false)] {
        let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
        let mut save = ev.save();
        save.image[STORY..STORY + 2].copy_from_slice(&360u16.to_le_bytes());
        ev.restore(&save);
        for _ in 0..120 {
            ev.step(Input::default());
        }
        assert!(ev.state.chrs[OCHU].is_some(), "the Ochu stands there");
        assert!(ev.request(MEETING, 1, 4));
        let mut fought = false;
        for step in 0..3000 {
            ev.step(Input { confirm: step % 12 == 11, ..Input::default() });
            if matches!(ev.state.battle, Some((_, true))) {
                ev.set_up_battle(&vfs).unwrap();
                ev.state.battle_state.as_deref_mut().unwrap().globals.end_result = result;
                ev.finish_battle();
                fought = true;
            }
        }
        assert!(fought, "the battle started");
        assert_eq!(ev.state.workers.sys.battle_result, result);
        let save = ev.save();
        assert_eq!(save.image[FLAGS] & BEATEN != 0, beaten, "ended with {result}");
        let mut again = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
        again.restore(&save);
        for _ in 0..120 {
            again.step(Input::default());
        }
        assert_eq!(again.state.chrs[OCHU].is_none(), beaten, "back in the woods after {result}");
    }
}

/// A weapon in a hand (0006) is a body like all others: the Brotherhood's tassels are cloth in scenes as in battle. A body
/// bound anew (0001) lets go of what its worker held: Lulu's doll after the fight on the Al Bhed's ship.
#[test]
fn held_weapons_have_their_cloth_and_go_with_the_body() {
    use aerugo_script::{NativeCall, Stack, Value};
    const BROTHERHOOD: u16 = 0x4001;
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = "ffx_ps2/ffx/master/jppc/event/obj/cd/cdsp0200/cdsp0200.ebp";
    let mut ev = Event::load(&vfs, Game::Ffx, path, Language::English).unwrap();
    for _ in 0..60 {
        ev.step(Input::default());
    }
    let w = ev.state.actors.iter().position(|a| a.model == Some(1)).expect("Tidus");
    let call = |ev: &mut Event, native: u16, arguments: &[i32]| {
        let mut stack = Stack::default();
        arguments.iter().for_each(|&v| stack.push(Value::Int(v)));
        let f = ev.natives.get(native).and_then(|n| n.result).expect("the native");
        let mut call = NativeCall {
            worker: w,
            kind: 1,
            level: 0,
            scratch: &mut [0; 4],
            stack: &mut stack,
            memory: &mut ev.vm.memory,
            frame: 0,
            effects: &mut Vec::new(),
            requests: &[],
            script: 0,
            areas: [0; 3],
            shared: 0,
        };
        f(&mut ev.state, &mut call);
    };
    call(&mut ev, 0x0006, &[0, i32::from(BROTHERHOOD), 14]);
    for _ in 0..30 {
        ev.step(Input::default());
    }
    let sword = ev.state.attachments[w][0].as_ref().expect("the sword in the hand");
    assert!(sword.cloth_draw.as_ref().is_some_and(|c| !c.segments.is_empty()));
    call(&mut ev, 0x0001, &[1]);
    assert!(ev.state.attachments[w].iter().all(Option::is_none));
    assert_eq!(ev.state.actors[w].model, Some(1));
}
