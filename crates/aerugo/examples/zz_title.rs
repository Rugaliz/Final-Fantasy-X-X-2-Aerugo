// Scratch (never commit): run the FFX game flow headless from test20, following map changes; log windows,
// map changes and GAP errors. Input: none, or `--press N` confirms at the title choice after N frames there.
use aerugo_sim::field::{Event, FileTable, Input};
use std::collections::BTreeSet;
use std::sync::Mutex;

struct L(Mutex<BTreeSet<String>>);
impl log::Log for L {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
            || (std::env::var_os("AERUGO_TRACE_BATTLE").is_some()
                && m.target().starts_with("aerugo_sim::battle"))
    }
    fn log(&self, r: &log::Record) {
        let s = format!("{}", r.args());
        if std::env::var_os("AERUGO_NODEDUP").is_some() || self.0.lock().unwrap().insert(s.clone()) {
            println!("[{}] {s}", r.level());
        }
    }
    fn flush(&self) {}
}
static LOG: std::sync::OnceLock<L> = std::sync::OnceLock::new();

fn main() {
    log::set_logger(LOG.get_or_init(|| L(Mutex::new(BTreeSet::new())))).unwrap();
    log::set_max_level(if std::env::var_os("AERUGO_TRACE_BATTLE").is_some() {
        log::LevelFilter::Trace
    } else {
        log::LevelFilter::Warn
    });
    let args: Vec<String> = std::env::args().collect();
    let frames: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3000);
    let press: Option<u32> =
        args.iter().position(|a| a == "--press").and_then(|i| args.get(i + 1)?.parse().ok());
    let down = args.iter().any(|a| a == "--down");
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let table = FileTable::load(&vfs).unwrap();
    let lang = aerugo_vfs::Language::English;
    let game = aerugo_formats::Game::Ffx;
    let mut path = "ffx_ps2/ffx/master/jppc/event/obj/te/test20/test20.ebp".to_owned();
    let mut ev = Event::load(&vfs, game, &path, lang).unwrap();
    let mut last = String::new();
    let mut battle_frames = 0u32;
    let mut last_vfx = String::new();
    let mut last_geometry = String::new();
    let mut at_title = 0u32;
    let mut walk_i = 0usize;
    let mut hold = 0u32;
    let walk_map: String = args
        .iter()
        .position(|a| a == "--walk-map")
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_default();
    for f in 0..frames {
        let title_up = ev.state.windows.get(2).is_some_and(|w| w.atel_state == 2 && w.message == Some(0));
        at_title = if title_up { at_title + 1 } else { 0 };
        let mut input = Input::default();
        if let Some(n) = press {
            if title_up && at_title == n && down {
                input.stick = [0.0, -1.0];
                input.stick_pressed = true;
            }
            if title_up && at_title == n + if down { 10 } else { 0 } {
                input.confirm = true;
            }
        }
        if args.iter().any(|a| a == "--auto") && !title_up && f % 40 == 39 {
            input.confirm = true;
        }
        // --walk "x,z;x,z": with control, the stick points at the next waypoint (heading = camera − stick angle).
        // One route per map: --walk-map "a,b" with --walk "route_a|route_b".
        let route = args.iter().position(|a| a == "--walk").and_then(|i| args.get(i + 1)).and_then(|all| {
            let k = walk_map.split(',').position(|m| !m.is_empty() && path.contains(m))?;
            all.split('|').nth(k).map(str::to_owned)
        });
        if let Some(spec) = route.as_ref() {
            // "x,z" or "x,z,frames[,fx,fz]": a waypoint, held for `frames` (confirming every 40) once reached,
            // turning toward (fx, fz) with a short push before each confirm.
            let pts: Vec<[f32; 5]> = spec
                .split(';')
                .filter_map(|p| {
                    let v: Vec<f32> = p.split(',').filter_map(|x| x.parse().ok()).collect();
                    (v.len() >= 2).then(|| {
                        [
                            v[0],
                            v[1],
                            v.get(2).copied().unwrap_or(0.0),
                            v.get(3).copied().unwrap_or(f32::NAN),
                            v.get(4).copied().unwrap_or(f32::NAN),
                        ]
                    })
                })
                .collect();
            let st = &ev.state;
            if st.user_control
                && let Some(pos) = st.player.and_then(|p| st.workers.list.get(p)).map(|w| w.position())
            {
                if hold > 0 {
                    hold -= 1;
                    input.confirm = hold % 40 == 39;
                    let t = pts[walk_i];
                    if !t[3].is_nan() && (34..=35).contains(&(hold % 40)) {
                        let h = (t[4] - pos[2]).atan2(t[3] - pos[0]);
                        let a = st.cam.heading() - h;
                        input.stick = [a.sin(), a.cos()];
                    }
                    if hold == 0 {
                        walk_i += 1;
                    }
                } else if walk_i < pts.len() && (pts[walk_i][0] - pos[0]).hypot(pts[walk_i][1] - pos[2]) < 2.5
                {
                    println!("{f}: waypoint {walk_i} reached at {pos:?}");
                    hold = pts[walk_i][2] as u32;
                    if hold == 0 {
                        walk_i += 1;
                    }
                }
                if hold > 0 {
                } else if let Some(t) = pts.get(walk_i) {
                    let h = (t[1] - pos[2]).atan2(t[0] - pos[0]);
                    let a = st.cam.heading() - h;
                    input.stick = [a.sin(), a.cos()];
                    // --walk-talk: confirm every 20 frames while walking (talking to who is in reach).
                    input.confirm = args.iter().any(|a| a == "--walk-talk") && f % 20 == 0;
                }
                if f % 300 == 0 {
                    let p = st.player.unwrap();
                    let wk = &st.workers.list[p];
                    let m = wk.move_of(i32::from(wk.level()));
                    println!(
                        "  mesh {} tri {:?} move mode {:#x} level {} chr {:?} speed {}",
                        st.walk_mesh.is_some(),
                        st.chrs.get(p).and_then(Option::as_ref).map(|c| (
                            c.u16(0x824),
                            c.u32(0x828),
                            c.u8(0x185)
                        )),
                        wk.u16(m + aerugo_sim::workers::mv::MODE),
                        wk.level(),
                        st.chrs
                            .get(p)
                            .and_then(Option::as_ref)
                            .map(|c| (c.u32(aerugo_sim::chr::FLAGS), c.pos())),
                        st.actors[p].engine_speed
                    );
                    println!(
                        "{f}: walking at {pos:?} actor {:?} step {:?} vec {:?} stick {:?} toward {:?}",
                        st.actors.get(p).map(|a| a.pos),
                        st.sg.camera,
                        st.control.vector,
                        input.stick,
                        pts.get(walk_i)
                    );
                }
            }
        }
        // --overdrive plays an open overdrive window through the pad: confirm with Tidus's cursor in the zone,
        // Auron's next button, left and right in turn for Lulu.
        if args.iter().any(|a| a == "--overdrive")
            && let Some(w) = ev.battle_limit_window()
        {
            use aerugo_sim::battle::limit_windows::Kind;
            input.pad = match w.kind {
                Kind::Tidus => {
                    if w.state == 4 && w.zone.0 <= w.cursor && w.cursor <= w.zone.1 {
                        0x20
                    } else {
                        0
                    }
                }
                Kind::Auron => u32::from(w.sequence.get(w.entered).copied().unwrap_or(0)),
                Kind::Lulu => {
                    if f % 2 == 0 {
                        0x8000
                    } else {
                        0x2000
                    }
                }
            };
        }
        ev.step(input);
        if args.iter().any(|a| a == "--geometry") {
            use aerugo_sim::ppp::RenderCall;
            let mut calls: Vec<&RenderCall> = Vec::new();
            if let Some(rt) = &ev.state.map_runtime {
                calls.extend(rt.render.iter());
            }
            if let Some(e) = &ev.state.effects.effect {
                calls.extend(e.render.iter());
            }
            let mut names: Vec<String> = calls
                .iter()
                .filter_map(|c| match c {
                    RenderCall::ShapeField(_) => Some("shape field".to_string()),
                    RenderCall::Distort(_) => Some("pppKeMdlDtt".to_string()),
                    _ => None,
                })
                .collect();
            names.sort();
            names.dedup();
            let line = names.join(" ");
            if !line.is_empty() && line != last_geometry {
                println!("{f}: geometry {line}");
                last_geometry = line;
            }
        }
        if args.iter().any(|a| a == "--vfx") && !ev.state.vfx.is_empty() {
            let sig: Vec<String> = ev
                .state
                .vfx
                .iter()
                .map(|m| {
                    let tex = m.segments.iter().find_map(|s| s.file.clone());
                    let found = tex.as_ref().is_some_and(|t| vfs.size(t).is_some());
                    format!(
                        "{:#x}:{}:{}",
                        m.properties,
                        tex.as_deref().unwrap_or_default().rsplit('/').next().unwrap_or(""),
                        found
                    )
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let line = format!("{} meshes {}", ev.state.vfx.len(), sig.join(" "));
            if line != last_vfx {
                println!("{f}: vfx {line}");
                last_vfx = line;
            }
        }
        if args.iter().any(|a| a == "--auto") {
            if let Some(b) = ev.running_battle() {
                if ev.battle_state().is_none() {
                    battle_frames = 0;
                    match ev.set_up_battle(&vfs) {
                        Ok(()) => {
                            println!("{f}: battle {} set up", ev.battle_name(&b));
                            for c in ev.battle_roster() {
                                println!(
                                    "{f}:   {:#04x} {}: HP {}/{} MP {}/{} wait {}",
                                    c.slot, c.name, c.hp, c.max_hp, c.mp, c.max_mp, c.wait
                                );
                                for (group, entries) in ev.battle_menus(c.slot) {
                                    let shown: Vec<String> = entries
                                        .iter()
                                        .map(|e| {
                                            let list: Vec<&str> =
                                                e.list.iter().map(|(_, n)| n.as_str()).collect();
                                            match e.window {
                                                Some(w) => {
                                                    format!("{} [w{w:#x}: {}]", e.name, list.join(", "))
                                                }
                                                None => e.name.clone(),
                                            }
                                        })
                                        .collect();
                                    if !shown.is_empty() {
                                        println!("{f}:     {group}: {}", shown.join(" | "));
                                    }
                                }
                            }
                        }
                        Err(e) => println!("{f}: GAP: battle set-up failed: {e}"),
                    }
                }
                // An overdrive's input window (played through the pad above).
                if let Some(w) = ev.battle_limit_window()
                    && w.state == 1
                {
                    println!("{f}:   player: overdrive window {:?} opens ({:.1} s)", w.kind, w.timer.total);
                }
                // The driver plays: every character attacks the first monster on the field.
                if let Some(slot) = ev.battle_awaits_command() {
                    let first = ev
                        .battle_roster()
                        .into_iter()
                        .find(|c| c.slot >= 0x14 && c.hp > 0)
                        .map_or(0x14, |c| c.slot);
                    let me = ev.battle_roster().into_iter().find(|c| c.slot == usize::from(slot));
                    let low = me.as_ref().is_some_and(|c| c.hp * 5 < c.max_hp * 2);
                    // A character under 40% HP drinks the first item its Item window offers.
                    let item = ev
                        .battle_menus(usize::from(slot))
                        .into_iter()
                        .flat_map(|(_, entries)| entries)
                        .find(|e| e.window == Some(6))
                        .and_then(|e| e.list.first().map(|(id, name)| (e.id, *id, name.clone())));
                    // With --escape, a character tries the side menu's Escape first.
                    let escape = args.iter().any(|a| a == "--escape")
                        && ev
                            .battle_menus(usize::from(slot))
                            .into_iter()
                            .flat_map(|(_, entries)| entries)
                            .any(|e| e.id == 0x3003);
                    // With --overdrive, a full gauge uses the overdrive menu's first technique.
                    let technique = args
                        .iter()
                        .any(|a| a == "--overdrive")
                        .then(|| {
                            ev.battle_menus(usize::from(slot))
                                .into_iter()
                                .filter(|(g, _)| *g == "Overdrive")
                                .flat_map(|(_, entries)| entries)
                                .find_map(|e| e.list.first().map(|(id, n)| (e.id, *id, n.clone())))
                        })
                        .flatten()
                        .filter(|_| ev.battle_overdrive_full(usize::from(slot)));
                    // --command SLOT:ID (hex) forces a kernel command for a character on the first target.
                    let forced =
                        args.iter().position(|a| a == "--command").and_then(|i| args.get(i + 1)).and_then(
                            |t| {
                                t.split(',').find_map(|pair| {
                                    let (s, v) = pair.split_once(':')?;
                                    (u8::from_str_radix(s, 16).ok()? == slot)
                                        .then(|| u16::from_str_radix(v, 16).ok())?
                                })
                            },
                        );
                    match item {
                        _ if forced.is_some() => {
                            let id = forced.unwrap_or_default();
                            println!(
                                "{f}:   player: slot {slot:#04x} uses command {id:#x} on slot {first:#04x}"
                            );
                            ev.battle_command([id, 0xff], 1 << first);
                        }
                        _ if technique.is_some() => {
                            let (entry, mut id, mut name) = technique.clone().unwrap_or_default();
                            // --technique SLOT:ID (hex) forces a technique for a character (testing the programs).
                            if let Some(t) =
                                args.iter().position(|a| a == "--technique").and_then(|i| args.get(i + 1))
                            {
                                for pair in t.split(',') {
                                    if let Some((s, v)) = pair.split_once(':')
                                        && u8::from_str_radix(s, 16).ok() == Some(slot)
                                        && let Ok(v) = u16::from_str_radix(v, 16)
                                    {
                                        id = v;
                                        name = format!("technique {v:#x}");
                                    }
                                }
                            }
                            println!(
                                "{f}:   player: slot {slot:#04x} uses {name} ({id:#x}) on slot {first:#04x}"
                            );
                            ev.battle_command([entry, id], 1 << first);
                        }
                        _ if escape => {
                            println!("{f}:   player: slot {slot:#04x} tries to escape");
                            ev.battle_command([0x3003, 0xff], 1 << slot);
                        }
                        Some((entry, id, name)) if low => {
                            println!("{f}:   player: slot {slot:#04x} uses {name} on itself");
                            ev.battle_command([entry, id], 1 << slot);
                        }
                        _ => {
                            println!("{f}:   player: slot {slot:#04x} attacks slot {first:#04x}");
                            ev.battle_command([0x3000, 0xff], 1 << first);
                        }
                    }
                }
                battle_frames += 1;
                let finished = ev.battle_finished();
                if let (Some(outcome), Some(bs)) = (finished, ev.battle_state()) {
                    let sp = &bs.spoils;
                    println!(
                        "{f}:   battle over: outcome {outcome}, gil {}, AP {:?}, items {:?}",
                        sp.gil,
                        &sp.ap[..8],
                        sp.items
                    );
                    let hits: Vec<String> =
                        bs.hit_log.iter().take(24).map(|(a, t, d)| format!("{a:#x}>{t:#x}:{d}")).collect();
                    println!("{f}:   hits {}", hits.join(" "));
                }
                if battle_frames >= 8000 || finished.is_some() || ev.battle_state().is_none() {
                    if let Some(bs) = ev.battle_state() {
                        let order: Vec<String> =
                            bs.turns.history.iter().map(|s| format!("{s:#04x}")).collect();
                        let waits: Vec<String> = ev
                            .battle_roster()
                            .iter()
                            .map(|c| format!("{:#04x}:{}", c.slot, c.wait))
                            .collect();
                        println!("{f}:   turns {} | waits {}", order.join(" "), waits.join(" "));
                        for c in ev.battle_roster() {
                            println!("{f}:   end {:#04x} {}: HP {}/{}", c.slot, c.name, c.hp, c.max_hp);
                        }
                    }
                    for (id, n) in ev.battle_missing_natives() {
                        println!("{f}:   battle native {id:04x} missing ({n} calls)");
                    }
                    for x in ev
                        .battle_faults()
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .take(40)
                    {
                        println!("{f}:   battle fault {x}");
                    }
                    println!("{f}: battle finished (host)");
                    ev.finish_battle();
                }
            }
            if let Some(m) = ev.open_menu() {
                println!("{f}: menu {m:#x} closed (host)");
                ev.close_menu();
            }
            // The movie's length from its file, as the viewer reads it; it then plays out at a frame a tick.
            if let Some(path) = ev.movie_needing_length().map(str::to_owned) {
                let ticks = movie_ticks(&vfs, &path).unwrap_or(0);
                println!("{f}: movie {path}: {ticks} frames");
                ev.set_movie_frames(ticks);
            }
        }
        let wins: Vec<String> = ev
            .state
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.atel_state != 0)
            .map(|(i, w)| {
                format!(
                    "w{i}:s{} m{:?} t{} shown {}/{} hl {} picks {:?}",
                    w.atel_state,
                    w.message,
                    w.to.text.state,
                    w.to.text.shown,
                    w.to.text.count,
                    w.to.choice.highlighted,
                    w.to.choice.picks
                )
            })
            .collect();
        let vis: Vec<usize> = ev
            .state
            .pre_bg
            .remaster
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.hidden && l.material_visible)
            .map(|(i, _)| i)
            .collect();
        let line = format!(
            "{} layers {:?} of {} scene {} map {:?}",
            wins.join(" | "),
            vis,
            ev.state.pre_bg.remaster.len(),
            ev.state.pre_bg.current,
            ev.map_layers
        );
        if line != last && !args.iter().any(|a| a == "--quiet") {
            println!("{f} {}: {line}", path.rsplit('/').next().unwrap());
            last = line;
        }
        if let Some(at) =
            args.iter().position(|a| a == "--probe").and_then(|i| args.get(i + 1)?.parse::<u32>().ok())
            && f == at
        {
            let st = &ev.state;
            println!(
                "probe {f}: control {} controlled {:?} player {:?}",
                st.user_control, st.controlled, st.player
            );
            println!(
                "  talk mode {} target {} dist {} reach {}",
                st.workers.sys.talk_mode,
                st.workers.sys.talk_target,
                st.workers.sys.talk_dist,
                st.workers.sys.talk_reach
            );
            println!(
                "  battle {:?} menu {:?} movie {:?} fade {:?} active {:#x}",
                st.battle.as_ref().map(|b| b.1),
                st.menu.as_ref().map(|m| (m.mode, m.open)),
                st.movie.as_ref().map(|m| (m.playing, m.elapsed, m.frames)),
                st.globals.screen.channels[4].count,
                st.globals.screen.active
            );
            let img = &ev.vm.memory.global[0];
            println!(
                "  story {:#x} flags 0x3ec {:#x}",
                u16::from_le_bytes([img[0xbec], img[0xbed]]),
                img[0x3ec]
            );
            if let Some(p) = st.player.and_then(|p| st.workers.list.get(p)) {
                println!("  player pos {:?}", p.position());
            }
            for (i, w) in ev.vm.workers.iter().enumerate() {
                let c = w.context();
                if w.active && w.level > 0 {
                    println!(
                        "  vm w{i} level {} entry {} pc {:#x} wait {:?}",
                        w.level, w.entry, c.pc, c.wait
                    );
                }
            }
            for (i, w) in st.workers.list.iter().enumerate() {
                if w.kind == 1 {
                    println!(
                        "  w{i} kind 1 pos {:?} bind {} model {:?}",
                        w.position(),
                        w.bind(),
                        st.actors.get(i).and_then(|a| a.model)
                    );
                }
                if matches!(w.kind, 2 | 3 | 5 | 6) {
                    use aerugo_sim::workers::p;
                    println!(
                        "  w{i} mask {:#x} talk r {} angle {} yaw(player) {}",
                        w.u8(aerugo_sim::workers::SIGNAL_MASK),
                        w.pf(p::TALK_RADIUS),
                        w.pf(p::TALK_ANGLE),
                        st.player.and_then(|q| st.workers.list.get(q)).map_or(0.0, |q| q.pf(p::YAW))
                    );
                    println!(
                        "  w{i} kind {} pos {:?} b [{:.1} {:.1} {:.1}] flags {:#x} f2 {:#x} r {:.2} tgt {}",
                        w.kind,
                        w.position(),
                        w.pf(p::PITCH),
                        w.pf(p::YAW),
                        w.pf(p::ROLL),
                        w.flags(),
                        w.flags2(),
                        w.pf(p::RADIUS),
                        w.u16(w.pb() + p::TARGET)
                    );
                }
            }
        }
        if let Some((target, entrance)) = ev.state.jump.take() {
            let Some(next) = usize::try_from(target).ok().and_then(|n| table.event_script(n)) else {
                println!("{f}: jump to {target} (no event)");
                break;
            };
            println!("{f}: jump to {target} entrance {entrance} -> {next}");
            let mut save = ev.save();
            save.position = None;
            path = next;
            walk_i = 0;
            hold = 0;
            let globals = ev.state.globals.clone();
            let driver = ev.end_sounds();
            ev = Event::load(&vfs, game, &path, lang).unwrap();
            ev.restore(&save);
            ev.state.globals = globals;
            ev.follow(driver);
        }
    }
}

fn movie_ticks(vfs: &aerugo_vfs::Vfs, path: &str) -> Option<u32> {
    let len = vfs.size(path)?;
    let read = |at, n: usize| vfs.read_range(path, at, n as u64).map_err(|e| e.to_string());
    let demux = aerugo_video::Demuxer::open(aerugo_video::Chunked::new(len, 1 << 20, read)).ok()?;
    Some((demux.duration_s * 30.0).round() as u32)
}
