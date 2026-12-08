// Scratch (never commit; the audit's, kept in re/tools/aerugo-examples).
// scope PREFIX,…: the natives of every event and battle script whose name starts with a prefix, the monsters of
//   their formations, and both registries with their registration sites.
// formations PREFIX,…: the encounter areas' formations (area name, formation, map).
// sweep NAME:STORY[:AREA_NN][,…] FRAMES [SAVE]: run events at story values with a wandering, confirming player; what they report.
use aerugo_formats::script::{Operand, Script};
use aerugo_sim::field::{Event, FileTable, Input};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

struct L(Mutex<BTreeMap<String, u64>>);
impl log::Log for L {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn || m.target().starts_with("aerugo_sim")
    }
    fn log(&self, r: &log::Record) {
        let s = format!("{}", r.args());
        // Warnings, and the quieter reports that something is not done.
        let l = s.to_lowercase();
        let quiet = r.level() > log::Level::Warn;
        if quiet
            && ![
                "not ported",
                "not modelled",
                "not traced",
                "not done",
                "unported",
                "stand-in",
                "missing",
                "not drawn",
                "not played",
                "the renderer's",
            ]
            .iter()
            .any(|w| l.contains(w))
        {
            return;
        }
        let key = format!(
            "{}\t{}:{}\t{}",
            r.level(),
            r.file().unwrap_or(""),
            r.line().unwrap_or(0),
            s.replace(['\n', '\t'], " ")
        );
        *self.0.lock().unwrap().entry(key).or_default() += 1;
    }
    fn flush(&self) {}
}
static LOG: std::sync::OnceLock<L> = std::sync::OnceLock::new();

fn natives_of(d: &[u8]) -> BTreeMap<u16, usize> {
    let mut calls = BTreeMap::new();
    let Ok(s) = Script::parse(d) else { return calls };
    for w in 0..s.workers.len() {
        for insn in s.walk(w) {
            if insn.info().operand == Operand::Native {
                *calls.entry(insn.operand.unwrap() as u16).or_default() += 1;
            }
        }
    }
    calls
}

fn main() {
    log::set_logger(LOG.get_or_init(|| L(Mutex::new(BTreeMap::new())))).unwrap();
    let args: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    if args[1] == "scope" {
        let prefixes: Vec<&str> = args[2].split(',').collect();
        let mut paths: Vec<String> = vfs
            .archives()
            .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
            .filter(|p| {
                let n = p.rsplit('/').next().unwrap();
                prefixes.iter().any(|x| n.starts_with(x))
                    && (p.starts_with("ffx_ps2/ffx/master/jppc/event/") && p.ends_with(".ebp")
                        || p.starts_with("ffx_ps2/ffx/master/jppc/battle/btl/") && p.ends_with(".bin"))
            })
            .collect();
        paths.sort();
        let mut monsters: BTreeMap<u16, BTreeSet<String>> = BTreeMap::new();
        for p in &paths {
            let d = vfs.read(p).unwrap();
            let name = p.rsplit('/').next().unwrap().split('.').next().unwrap().to_owned();
            let kind = if p.contains("/event/") { "event" } else { "battle" };
            let bytes = if kind == "battle" {
                let Some(f) = aerugo_sim::battle::ChunkFile::parse(d.clone()) else { continue };
                let c = f.chunk(2);
                for k in 0..8 {
                    if let Some(b) = c.get(0xc + 2 * k..0xe + 2 * k) {
                        let m = u16::from_le_bytes([b[0], b[1]]);
                        if m != 0xffff {
                            monsters.entry(m & 0xfff).or_default().insert(name.clone());
                        }
                    }
                }
                d.clone()
            } else {
                d
            };
            let n = natives_of(&bytes);
            println!("script\t{kind}\t{name}\t{}", n.len());
            for (id, c) in n {
                println!("native\t{kind}\t{name}\t{id:04x}\t{c}");
            }
        }
        for (m, at) in &monsters {
            let p = format!("ffx_ps2/ffx/master/jppc/battle/mon/_m{m:03}/m{m:03}.bin");
            println!("monster\t{m:03}\t{}", at.iter().cloned().collect::<Vec<_>>().join(" "));
            let Some(f) = vfs.read(&p).ok().and_then(aerugo_sim::battle::ChunkFile::parse) else {
                println!("nofile\t{p}");
                continue;
            };
            for (id, c) in natives_of(&f.bytes) {
                println!("native\tmonster\tm{m:03}\t{id:04x}\t{c}");
            }
        }
        let mut n =
            aerugo_script::natives::Natives::<aerugo_sim::field::FieldState>::new(aerugo_formats::Game::Ffx);
        aerugo_sim::field::register(&mut n);
        let mut by: BTreeMap<u16, Vec<String>> = BTreeMap::new();
        for (id, l) in n.registration_sites() {
            by.entry(id).or_default().push(format!("{}:{}", l.file(), l.line()));
        }
        for (id, v) in by {
            let s = if n.is_stub(id) {
                "stub"
            } else if n.implemented(id) {
                "ported"
            } else {
                "none"
            };
            println!("reg\tfield\t{id:04x}\t{s}\t{}", v.last().unwrap());
        }
        let b = aerugo_sim::battle::scripts::natives();
        let mut by: BTreeMap<u16, Vec<String>> = BTreeMap::new();
        for (id, l) in b.registration_sites() {
            by.entry(id).or_default().push(format!("{}:{}", l.file(), l.line()));
        }
        for (id, v) in by {
            let s = if b.is_stub(id) {
                "stub"
            } else if b.implemented(id) {
                "ported"
            } else {
                "none"
            };
            println!("reg\tbattle\t{id:04x}\t{s}\t{}", v.last().unwrap());
        }
        return;
    }
    log::set_max_level(log::LevelFilter::Trace);
    let frames: u32 = args.get(3).map_or(0, |a| a.parse().unwrap());
    let table = FileTable::load(&vfs).unwrap();
    let lang = aerugo_vfs::Language::English;
    let game = aerugo_formats::Game::Ffx;
    if args[1] == "formations" {
        let ev = Event::load(&vfs, game, "ffx_ps2/ffx/master/jppc/event/obj/bs/bsil0100/bsil0100.ebp", lang)
            .unwrap();
        let t = ev.state.encounters.clone().unwrap();
        for a in &t.areas {
            if args[2].split(',').any(|x| a.name.starts_with(x)) {
                for g in &a.groups {
                    for f in &g.formations {
                        println!("{}_{:02}\t{}", a.name, f.0, g.map);
                    }
                }
            }
        }
        return;
    }
    let save = args
        .get(4)
        .map(|p| aerugo_sim::save::SaveGame::import_steam(game, &std::fs::read(p).unwrap()).unwrap());
    let _ = std::panic::take_hook();
    static PANIC: Mutex<String> = Mutex::new(String::new());
    std::panic::set_hook(Box::new(|i| *PANIC.lock().unwrap() = i.to_string()));
    for spec in args[2].split(',') {
        let mut it = spec.split(':');
        let (name, story) = (it.next().unwrap(), it.next().unwrap_or("0").parse::<u16>().unwrap());
        let formation = it.next();
        LOG.get().unwrap().0.lock().unwrap().clear();
        let path = format!("ffx_ps2/ffx/master/jppc/event/obj/{}/{name}/{name}.ebp", &name[..2]);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut ev = match Event::load(&vfs, game, &path, lang) {
                Ok(e) => e,
                Err(e) => return vec![format!("load: {e}")],
            };
            let mut sv = ev.save();
            if let Some(s) = &save {
                let n = sv.image.len().min(s.image.len());
                sv.image[..n].copy_from_slice(&s.image[..n]);
            }
            sv.position = None;
            sv.image[0xbec..0xbee].copy_from_slice(&story.to_le_bytes());
            ev.restore(&sv);
            let mut notes = Vec::new();
            let (mut battles, mut battle_frames, mut commands) = (0, 0u32, 0usize);
            // A battle counts as not ending when no command has been asked for 2000 frames (a long battle is not a
            // stalled one), or past AUDIT_BATTLE_FRAMES (20000) in all.
            let battle_limit: u32 =
                std::env::var("AUDIT_BATTLE_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(20000);
            const STALL_FRAMES: u32 = 2000;
            let mut last_command = (0u32, [0u16; 2], 0u32);
            let fx_probe = std::env::var_os("AUDIT_FX").is_some();
            let mut fx_last = (u8::MAX, 0i32, u32::MAX, false);
            for f in 0..frames {
                if fx_probe {
                    let e = &ev.state.effects;
                    let now = (e.state, e.id, ev.state.engine.event_bits, ev.running_battle().is_some());
                    if now != fx_last {
                        notes.push(format!(
                            "fx {f}: state {} id {} bits {:#x} battle {}",
                            now.0, now.1, now.2, now.3
                        ));
                        fx_last = now;
                    }
                }
                let mut input = Input::default();
                input.confirm = f % 30 == 29;
                let a = (f / 45) as f32 * 2.4;
                input.stick = [a.sin(), a.cos()];
                if f == 120
                    && let Some(x) = formation
                    && let Some(t) = ev.state.encounters.clone()
                {
                    let (area, n) = x.split_once('_').unwrap();
                    let n: u8 = n.parse().unwrap();
                    for (ai, a) in t.areas.iter().enumerate().filter(|(_, a)| a.name == area) {
                        for (gi, g) in a.groups.iter().enumerate() {
                            if let Some(k) = g.formations.iter().position(|f| f.0 == n)
                                && ev.state.battle.is_none()
                            {
                                let b = aerugo_sim::encounter::Battle {
                                    area: ai,
                                    group: gi,
                                    formation: k,
                                    formation_id: n,
                                    scripted: false,
                                };
                                ev.state.battle = Some((b, false));
                            }
                        }
                    }
                }
                ev.load_motion_frames(&vfs);
                if ev.movie_needing_length().is_some() {
                    ev.set_movie_frames(30);
                }
                ev.step(input);
                if std::env::var("AUDIT_GROUND").as_deref() == Ok("2") && f % 100 == 0 {
                    notes.push(format!(
                        "mesh {f}: {}",
                        ev.state.walk_mesh.as_ref().map_or(0, |m| m.tris.len())
                    ));
                    for (w, ch) in ev.state.chrs.iter().enumerate() {
                        let Some(ch) = ch else { continue };
                        if ch.u8(2) == 0 {
                            continue;
                        }
                        notes.push(format!("body {f}: worker {w} model {:#x} mode {} engine {} flags {:#x} tri {:#x} pos {:.1} {:.1} {:.1} ground {:.2} held {} {}",
                            ch.u16(0), ch.u8(0x182), ch.u8(0x186), ch.u32(0x194), ch.u16(0x824), ch.f32(0xc), ch.f32(0x10), ch.f32(0x14), ch.f32(0x16c), ch.u8(0x180), ch.u8(0x181)));
                    }
                }
                if std::env::var_os("AUDIT_GROUND").is_some() && ev.running_battle().is_none() {
                    for (w, ch) in ev.state.chrs.iter().enumerate() {
                        let Some(ch) = ch else { continue };
                        let mode = ch.u8(0x182);
                        if ch.u8(2) == 0 || mode > 1 || ch.u32(0x194) & 0x80 != 0 {
                            continue;
                        }
                        let gap = ch.f32(0x16c) - ch.f32(0x10);
                        if gap.abs() > 0.5 && f % 15 == 0 {
                            notes.push(format!("ground {f}: worker {w} model {:#x} mode {mode} y {:.2} ground {:.2} gap {gap:.2}", ch.u16(0), ch.f32(0x10), ch.f32(0x16c)));
                        }
                    }
                }
                if ev.running_battle().is_some() {
                    if ev.battle_state().is_none() {
                        battle_frames = 0;
                        match ev.set_up_battle(&vfs) {
                            Ok(()) => {
                                battles += 1;
                                last_command = (0, [0; 2], 0);
                            }
                            Err(e) => notes.push(format!("battle set-up: {e}")),
                        }
                    }
                    if let Some(slot) = ev.battle_awaits_command() {
                        let first = ev
                            .battle_roster()
                            .into_iter()
                            .find(|c| c.slot >= 0x14 && c.hp > 0)
                            .map_or(0x14, |c| c.slot);
                        // Each command the menus offer in turn (a formation's run), or Attack.
                        let mut all: Vec<[u16; 2]> = Vec::new();
                        if formation.is_some() {
                            for (_, entries) in ev.battle_menus(usize::from(slot)) {
                                for e in entries {
                                    if e.list.is_empty() {
                                        all.push([e.id, 0xff]);
                                    } else {
                                        all.extend(e.list.iter().map(|(id, _)| [e.id, *id]));
                                    }
                                }
                            }
                        }
                        // (Not escape, and an attack every third turn so that the battle ends.)
                        all.retain(|c| c[0] != 0x3003);
                        commands += 1;
                        let c = if all.is_empty() || commands % 3 == 0 {
                            [0x3000, 0xff]
                        } else {
                            all[commands * 7 % all.len()]
                        };
                        ev.battle_command(c, 1 << first);
                        last_command = (u32::from(slot), c, battle_frames);
                    }
                    battle_frames += 1;
                    if battle_frames >= battle_limit
                        || battle_frames.saturating_sub(last_command.2.max(1)) >= STALL_FRAMES
                        || ev.battle_finished().is_some()
                        || ev.battle_state().is_none()
                    {
                        for (id, n) in ev.battle_missing_natives() {
                            notes.push(format!("battle native {id:04x} missing ({n})"));
                        }
                        for x in ev.battle_faults().iter().collect::<BTreeSet<_>>().into_iter().take(10) {
                            notes.push(format!("battle fault {x}"));
                        }
                        if battle_frames >= battle_limit
                            || battle_frames.saturating_sub(last_command.2.max(1)) >= STALL_FRAMES
                        {
                            let hp: Vec<String> = ev
                                .battle_roster()
                                .iter()
                                .map(|c| format!("{:#x}:{}", c.slot, c.hp))
                                .collect();
                            notes.push(format!(
                                "battle stalled: {commands} commands issued, the last {:x?} by {:#x} at frame {}, waiting {:?}, \
                                 roster {}",
                                last_command.1,
                                last_command.0,
                                last_command.2,
                                ev.battle_awaits_command(),
                                hp.join(" ")
                            ));
                            if let Some(b) = ev.battle_state() {
                                let c = &b.commands;
                                notes.push(format!(
                                    "battle at the stall: cue {} (head {:?}), action kind {:?}, effect {:?}, effect id {:#x}, \
                                     held {:?}, end state {}, event effect {}, outcome {}",
                                    c.cue.len(),
                                    c.cue.first().map(|r| format!("{:02x?}", &r[..16])),
                                    c.action_kind,
                                    c.effect.as_ref().map(|(r, h)| (format!("{:02x?}", &r[..16]), *h)),
                                    c.effect_id,
                                    c.held,
                                    b.globals.end_state,
                                    b.globals.event_effect_state,
                                    c.outcome,
                                ));
                                if let Some(m) =
                                    ev.state.battle_scripts.as_ref().and_then(|s| s.machine.as_ref())
                                {
                                    for (i, w) in m
                                        .workers
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, w)| w.active && w.entry != 0xffff)
                                    {
                                        let c = w.context();
                                        if !matches!(c.wait, aerugo_script::vm::Wait::None)
                                            || w.active_request().is_some()
                                        {
                                            notes.push(format!(
                                                "worker {i} at the stall: script {} entry {:#x} level {} pc {:#x} wait {:?} scratch {:?}",
                                                w.script, w.entry, w.level, c.pc, c.wait, c.scratch
                                            ));
                                        }
                                    }
                                }
                                notes.push(format!(
                                    "messages at the stall: states {:?}, confirm {}, voice stream {}, voice playing {}",
                                    b.message_states,
                                    b.message_confirm,
                                    b.globals.voice_stream,
                                    ev.state.voice.playing
                                ));
                                {
                                    let w = &ev.state.windows[0].to;
                                    notes.push(format!(
                                        "window 0 at the stall: open {} active {} frame on {} state {} step {:?}; text on {} state {} phase {} step {:?} shown {}/{} wait {} rate {} acc {} speed {:?}",
                                        w.open, w.active, w.frame.on, w.frame.state, w.frame.step, w.text.on, w.text.state,
                                        w.text.phase, w.text.step, w.text.shown, w.text.count, w.text.wait, w.text.rate, w.text.acc,
                                        ev.state.globals.reveal_speed
                                    ));
                                }
                                {
                                    let g = &b.globals;
                                    notes.push(format!(
                                        "end check at the stall: free {}, settle {}, regen hold {}, poisoned {:#x}, event {}, learned {}, notices {}, stones {} / {}",
                                        aerugo_sim::battle::end_flow::frame_free(b), g.settle_frames, g.regen_hold, g.poisoned,
                                        g.event_running, g.mode_learned, b.notices.any(), g.stone_queue.len(), g.stone_moves
                                    ));
                                }
                                notes.push(format!(
                                    "turns at the stall: input cue {:?}, held {}, event running {}, last turns {:?}",
                                    b.turns.input_cue,
                                    b.turns.held,
                                    b.globals.event_running,
                                    &b.turns.history[b.turns.history.len().saturating_sub(6)..],
                                ));
                            }
                        }
                        notes.push(format!("battle over {:?} after {battle_frames}", ev.battle_finished()));
                        ev.finish_battle();
                    }
                }
                if ev.open_menu().is_some() {
                    ev.close_menu();
                }
                if let Some((to, at)) = ev.state.jump.take() {
                    notes.push(format!("end: jump to {to}/{at} at {f}"));
                    break;
                }
            }
            for f in ev
                .vm
                .faults
                .iter()
                .map(|f| format!("fault {f:?}"))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .take(10)
            {
                notes.push(f);
            }
            if battles > 0 {
                notes.push(format!("battles {battles}"));
            }
            notes
        }));
        println!("run\t{name}\t{story}");
        match out {
            Ok(v) => v.iter().for_each(|n| println!("note\t{name}\t{story}\t{n}")),
            Err(_) => println!("panic\t{name}\t{story}\t{}", PANIC.lock().unwrap().replace('\n', " ")),
        }
        for (k, n) in LOG.get().unwrap().0.lock().unwrap().iter() {
            println!("log\t{name}\t{story}\t{n}\t{k}");
        }
    }
    let _ = table;
}
