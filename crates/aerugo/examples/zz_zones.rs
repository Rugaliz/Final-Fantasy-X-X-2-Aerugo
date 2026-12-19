// Scratch (never commit): saves at the game's save spheres, and a headless load of each.
//
//   zz_zones make <plan.tsv> <base image dir> <out dir>
//     plan.tsv (re/tools/save_spheres.py plan): number, event, name, sphere, story, party. For each line a
//     remaster save file ffx_NNN: a real save image (the base with the highest story value not above the
//     line's, from <base image dir>/save_*.img) with the event, the sphere's return place, the story value and
//     the party set (through the game's own party natives).
//   zz_zones sweep <saves dir> <frames> [name filter]
//     loads each ffx_NNN as the Load screen does, runs <frames> steps (confirm pressed now and then, menus
//     closed, movies given their length, map changes followed, a battle ends the run) and lists the errors
//     and gaps each logs, then a tally over all.
use aerugo_script::vm::{Host, NativeCall, Stack, Value};
use aerugo_sim::field::{Event, FileTable, Input};
use aerugo_sim::save::SaveGame;
use std::collections::BTreeMap;
use std::sync::Mutex;

struct L(Mutex<Vec<String>>);
impl log::Log for L {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        let s = format!("[{}] {}", r.level(), r.args());
        let mut v = self.0.lock().unwrap();
        if !v.contains(&s) {
            v.push(s);
        }
    }
    fn flush(&self) {}
}
static LOG: std::sync::OnceLock<L> = std::sync::OnceLock::new();

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}
fn set_u16(d: &mut [u8], at: usize, v: u16) {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

/// A native called as a script calls it (its arguments pushed in order).
fn call_native(ev: &mut Event, id: u16, args: &[i32]) {
    let mut stack = Stack::default();
    for &a in args {
        stack.push(Value::Int(a));
    }
    let mut scratch = [0i32; 4];
    let mut effects = Vec::new();
    let requests = vec![0u16; ev.vm.workers.len()];
    let mut call = NativeCall {
        worker: 0,
        kind: 0,
        level: 0,
        scratch: &mut scratch,
        stack: &mut stack,
        memory: &mut ev.vm.memory,
        frame: 0,
        effects: &mut effects,
        requests: &requests,
    };
    let mut host = ev.natives.host(&mut ev.state);
    host.native_init(id, &mut call);
    host.native_result(id, &mut call);
}

fn make(vfs: &aerugo_vfs::Vfs, table: &FileTable, plan: &str, bases: &str, out: &str) {
    let game = aerugo_formats::Game::Ffx;
    let lang = aerugo_vfs::Language::English;
    let mut base_images: Vec<(u16, Vec<u8>)> = std::fs::read_dir(bases)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".img"))
        .filter_map(|e| std::fs::read(e.path()).ok())
        .map(|d| (u16_at(&d, 0xbec), d))
        .collect();
    base_images.sort_by_key(|(s, _)| *s);
    let top_story = base_images.last().map_or(0, |(s, _)| *s);
    std::fs::create_dir_all(out).unwrap();
    let mut manifest = String::from(
        "Synthetic saves, one a save sphere (re/tools/save_spheres.py + zz_zones make).\n\
         The event, the sphere and the story value come from the scripts; the party from the scripts' joins;\n\
         every other flag, the inventory and the characters' growth are a real early save's.\n\n\
         file\tevent\tname\tsphere\tstory\tparty\n",
    );
    for line in std::fs::read_to_string(plan).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (k, n, name, sphere, story): (u32, usize, &str, u16, u16) = (
            f[0].parse().unwrap(),
            f[1].parse().unwrap(),
            f[2],
            f[3].parse().unwrap(),
            f[4].parse().unwrap(),
        );
        let party: Vec<i32> = f[5].split(',').filter_map(|v| v.parse().ok()).collect();
        let Some(path) = table.event_script(n) else {
            println!("{name}: event {n} has no script in the file table");
            continue;
        };
        let base = base_images
            .iter()
            .rev()
            .find(|(s, _)| *s <= story)
            .or(base_images.first())
            .map(|(_, d)| d.clone())
            .unwrap();
        let mut ev = match Event::load(vfs, game, &path, lang) {
            Ok(ev) => ev,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        let header_number = ev.map_number().unwrap_or(0) as u16;
        ev.restore(&SaveGame { game, event: None, position: None, ticks: 0, image: base });
        // Past the real saves' story values the party is the scripts': everyone but Tidus leaves, then the
        // joins in their order.
        if story > top_story {
            for c in 1..8 {
                call_native(&mut ev, 0x00CB, &[c]);
            }
            for &c in &party {
                call_native(&mut ev, 0x00CA, &[c]);
            }
        }
        let mut image = ev.vm.memory.global[0].clone();
        let previous = u16_at(&image, 0);
        let previous_header = u16_at(&image, 4);
        set_u16(&mut image, 2, previous);
        set_u16(&mut image, 0, n as u16);
        set_u16(&mut image, 6, previous_header);
        set_u16(&mut image, 4, header_number);
        image[0xd] = image[0xc];
        image[0xc] = 0;
        set_u16(&mut image, 0xbec, story);
        // 016f(sphere): the return place (the sphere's number, the event), the place words copied.
        set_u16(&mut image, 0xb8, sphere);
        set_u16(&mut image, 0xba, n as u16);
        let head: [u8; 12] = image[..12].try_into().unwrap();
        image[0xc0..0xcc].copy_from_slice(&head);
        let (b12, b13) = (image[0xc], image[0xd]);
        set_u16(&mut image, 0xcc, u16::from(b12));
        set_u16(&mut image, 0xce, u16::from(b13));
        let save = SaveGame { game, event: None, position: None, ticks: 0, image };
        let file = save.export_steam(k + 1, 0, &ev.state.globals.menu_party);
        std::fs::write(format!("{out}/ffx_{k:03}"), file).unwrap();
        manifest += &format!("ffx_{k:03}\t{n}\t{name}\t{sphere}\t{story}\t{}\n", f[5]);
    }
    std::fs::write(format!("{out}/README.txt"), manifest).unwrap();
    println!("saves written to {out}");
}

fn movie_ticks(vfs: &aerugo_vfs::Vfs, path: &str) -> Option<u32> {
    let len = vfs.size(path)?;
    let read = |at, n: usize| vfs.read_range(path, at, n as u64).map_err(|e| e.to_string());
    let demux = aerugo_video::Demuxer::open(aerugo_video::Chunked::new(len, 1 << 20, read)).ok()?;
    Some((demux.duration_s * 30.0).round() as u32)
}

/// One save's run; what happened (map changes, a battle, a panic).
fn run(vfs: &aerugo_vfs::Vfs, table: &FileTable, save: &SaveGame, frames: u32) -> Vec<String> {
    let game = aerugo_formats::Game::Ffx;
    let lang = aerugo_vfs::Language::English;
    let mut notes = Vec::new();
    let n = usize::from(u16_at(&save.image, 0));
    let Some(mut path) = table.event_script(n) else {
        return vec![format!("event {n} has no script")];
    };
    let mut ev = match Event::load(vfs, game, &path, lang) {
        Ok(ev) => ev,
        Err(e) => return vec![format!("load: {e}")],
    };
    ev.restore(save);
    ev.sets_up_battles = true;
    let mut jumps = 0;
    for f in 0..frames {
        if ev.state.player.is_none() && ev.initialized() {
            ev.state.player = ev.state.actors.iter().position(|a| a.model.is_some_and(|m| m >> 12 == 0));
        }
        ev.load_motion_frames(vfs);
        if let Some(p) = ev.movie_needing_length().map(str::to_owned) {
            let ticks = movie_ticks(vfs, &p).unwrap_or(0);
            ev.set_movie_frames(ticks.min(60));
        }
        let mut input = Input::default();
        input.confirm = f % 40 == 39;
        ev.step(input);
        if let Some(m) = ev.open_menu() {
            notes.push(format!("{f}: menu {m:#x}"));
            ev.close_menu();
        }
        if let Some(b) = ev.running_battle() {
            notes.push(format!("{f}: battle {}", ev.battle_name(&b)));
            break;
        }
        if let Some((target, entrance)) = ev.state.jump.take() {
            let Some(next) = usize::try_from(target).ok().and_then(|n| table.event_script(n)) else {
                notes.push(format!("{f}: jump to {target} (no event)"));
                break;
            };
            notes.push(format!("{f}: jump to {target}/{entrance} {}", next.rsplit('/').next().unwrap_or("")));
            jumps += 1;
            if jumps > 3 {
                break;
            }
            let mut s = ev.save();
            s.position = None;
            path = next;
            let kept = ev.hand_over();
            ev = match Event::load(vfs, game, &path, lang) {
                Ok(ev) => ev,
                Err(e) => {
                    notes.push(format!("load {path}: {e}"));
                    break;
                }
            };
            ev.restore(&s);
            ev.take_over(kept);
            ev.sets_up_battles = true;
        }
    }
    let st = &ev.state;
    notes.push(format!(
        "end: control {} player {:?} story {}",
        st.user_control,
        st.player.and_then(|p| st.workers.list.get(p)).map(|w| w.position()),
        u16_at(&ev.vm.memory.global[0], 0xbec)
    ));
    notes
}

fn sweep(vfs: &aerugo_vfs::Vfs, table: &FileTable, dir: &str, frames: u32, filter: Option<&str>) {
    let names: BTreeMap<String, String> = std::fs::read_to_string(format!("{dir}/README.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 5 && f[0].starts_with("ffx_"))
                .then(|| (f[0].to_owned(), format!("{} sphere {} story {}", f[2], f[3], f[4])))
        })
        .collect();
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("ffx_"))
        .collect();
    files.sort();
    let mut tally: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let label = names.get(&file).cloned().unwrap_or_default();
        if filter.is_some_and(|f| !label.contains(f)) {
            continue;
        }
        let data = std::fs::read(format!("{dir}/{file}")).unwrap();
        let save = match SaveGame::import_steam(aerugo_formats::Game::Ffx, &data) {
            Ok(s) => s,
            Err(e) => {
                println!("== {file} {label}: {e}");
                continue;
            }
        };
        LOG.get().unwrap().0.lock().unwrap().clear();
        println!("== {file} {label}");
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(vfs, table, &save, frames)));
        let logged = std::mem::take(&mut *LOG.get().unwrap().0.lock().unwrap());
        match result {
            Ok(notes) => {
                for n in notes {
                    println!("   {n}");
                }
            }
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                println!("   PANIC {msg}");
                tally.entry(format!("PANIC {msg}")).or_default().push(label.clone());
            }
        }
        for l in logged {
            println!("   {l}");
            tally.entry(l).or_default().push(label.clone());
        }
    }
    println!("\n==== tally ({} kinds) ====", tally.len());
    let mut kinds: Vec<_> = tally.into_iter().collect();
    kinds.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (k, v) in kinds {
        let first: Vec<&str> = v.iter().take(4).map(|s| s.split(' ').next().unwrap_or("")).collect();
        println!("{:4} {k}   ({})", v.len(), first.join(", "));
    }
}

/// `zz_zones battle <save file>`: load the save, wait for control, start a battle no script asked for in the
/// event's own encounter area (its first formation), let the host end it after 150 frames (the stand-in
/// window's skip), close the results screen 90 frames later, and print every sound command with its frame:
/// the music around a battle.
fn battle(vfs: &aerugo_vfs::Vfs, table: &FileTable, file: &str) {
    let game = aerugo_formats::Game::Ffx;
    let data = std::fs::read(file).unwrap();
    let save = SaveGame::import_steam(game, &data).unwrap();
    let n = usize::from(u16_at(&save.image, 0));
    let path = table.event_script(n).unwrap();
    let name = path.rsplit('/').next().unwrap_or("").to_owned();
    let mut ev = Event::load(vfs, game, &path, aerugo_vfs::Language::English).unwrap();
    ev.restore(&save);
    ev.sets_up_battles = true;
    let mut asked = None;
    let mut over = None;
    let mut menu_at = None;
    for f in 0..1500u32 {
        if ev.state.player.is_none() && ev.initialized() {
            ev.state.player = ev.state.actors.iter().position(|a| a.model.is_some_and(|m| m >> 12 == 0));
        }
        ev.load_motion_frames(vfs);
        ev.step(Input::default());
        for c in ev.state.sound.cmds.drain(..) {
            println!(
                "{f}: sound command {:#04x} {:?} (event music {}, current {})",
                c.id, c.args, ev.state.sound.music, ev.state.sound.music_slot
            );
        }
        if asked.is_none() && f > 60 && ev.state.user_control && ev.running_battle().is_none() {
            let area = ev.state.encounters.as_ref().and_then(|t| {
                t.areas
                    .iter()
                    .find(|a| name.starts_with(&a.name))
                    .or_else(|| {
                        t.areas.iter().find(|a| a.name.get(..4) == name.get(..4) && !a.groups.is_empty())
                    })
                    .cloned()
            });
            let Some(area) = area else {
                println!("no encounter area named like {name}");
                return;
            };
            let formation = area.groups.first().and_then(|g| g.formations.first()).map_or(0, |f| f.0);
            let label = u32::from(area.id) << 16 | u32::from(formation);
            let Some(mut b) = ev.state.encounters.as_ref().and_then(|t| t.label(label)) else {
                println!("label {label:#x} is not a battle");
                return;
            };
            b.scripted = false;
            println!("{f}: battle {} asked (label {label:#x}, not scripted)", ev.battle_name(&b));
            ev.state.battle = Some((b, false));
            asked = Some(f);
        }
        if let (Some(at), None) = (asked, over) {
            if f == at + 150 {
                println!("{f}: the host ends the battle (finished: {:?})", ev.battle_finished());
                ev.finish_battle();
                over = Some(f);
            }
        }
        if let Some(m) = ev.open_menu() {
            let at = *menu_at.get_or_insert(f);
            if f == at {
                println!("{f}: menu {m:#x} open");
            }
            if f == at + 90 {
                println!("{f}: menu closed");
                ev.close_menu();
                menu_at = None;
            }
        }
        if over.is_some_and(|o| f > o + 300) {
            break;
        }
    }
    for l in LOG.get().unwrap().0.lock().unwrap().iter() {
        println!("{l}");
    }
}

fn main() {
    log::set_logger(LOG.get_or_init(|| L(Mutex::new(Vec::new())))).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("status") {
        return status(&args[2]);
    }
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let table = FileTable::load(&vfs).unwrap();
    match args.get(1).map(String::as_str) {
        Some("make") => make(&vfs, &table, &args[2], &args[3], &args[4]),
        Some("battle") => battle(&vfs, &table, &args[2]),
        Some("sweep") => sweep(
            &vfs,
            &table,
            &args[2],
            args.get(3).and_then(|s| s.parse().ok()).unwrap_or(600),
            args.get(4).map(String::as_str),
        ),
        _ => println!(
            "zz_zones make <plan.tsv> <base image dir> <out dir> | sweep <saves dir> <frames> [filter]"
        ),
    }
}

/// `zz_zones status <natives.tsv>`: each listed native's state in the field registry.
fn status(path: &str) {
    let mut n: aerugo_script::natives::Natives<aerugo_sim::field::FieldState> =
        aerugo_script::natives::Natives::new(aerugo_formats::Game::Ffx);
    aerugo_sim::field::register(&mut n);
    for l in std::fs::read_to_string(path).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let Ok(id) = u16::from_str_radix(f[0], 16) else { continue };
        let state = if !n.implemented(id) {
            "missing"
        } else if n.is_stub(id) {
            "stub"
        } else {
            "ported"
        };
        if state != "ported" {
            println!("{}\t{state}\t{}\t{}", f[0], f.get(1).unwrap_or(&""), f.get(2).unwrap_or(&""));
        }
    }
}
