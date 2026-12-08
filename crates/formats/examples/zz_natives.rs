// Scratch (never commit): every native the game's scripts reach, with call counts and script counts.
use aerugo_formats::Game;
use aerugo_formats::script::{Operand, Script, is_script_path};
use aerugo_vfs::{ArchiveId, Vfs, install_from_env};
use std::collections::BTreeMap;
fn main() {
    let game = match std::env::args().nth(1).as_deref() {
        Some("ffx2") => Game::Ffx2,
        _ => Game::Ffx,
    };
    let arch = if game == Game::Ffx { ArchiveId::Ffx } else { ArchiveId::Ffx2 };
    let mut vfs = Vfs::new();
    vfs.mount_install(&install_from_env().unwrap()).unwrap();
    let paths: Vec<String> = vfs
        .archives()
        .filter(|(id, _)| *id == Some(arch))
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| is_script_path(p))
        .collect();
    let mut calls: BTreeMap<u16, (usize, usize, String)> = BTreeMap::new();
    let only = std::env::args().nth(2).unwrap_or_default();
    let mut n = 0;
    for p in &paths {
        let ev = p.ends_with(".ebp");
        if (only == "event" && !ev) || (only == "battle" && ev) {
            continue;
        }
        let Ok(d) = vfs.read(p) else { continue };
        let Ok(s) = Script::parse(&d) else { continue };
        n += 1;
        let mut seen = std::collections::BTreeSet::new();
        for w in 0..s.workers.len() {
            for insn in s.walk(w) {
                if insn.info().operand == Operand::Native {
                    let id = insn.operand.unwrap();
                    let e = calls.entry(id).or_insert((0, 0, p.clone()));
                    e.0 += 1;
                    if seen.insert(id) {
                        e.1 += 1;
                    }
                }
            }
        }
    }
    eprintln!("{n} scripts, {} natives", calls.len());
    for (id, (c, s, ex)) in calls {
        println!("{id:04x}\t{c}\t{s}\t{ex}");
    }
}
