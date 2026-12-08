// Scratch (never commit): every native the FFX event scripts call, with the scripts using it, against the field
// registry: id, status (ported / stub / NONE), calls, events.
use aerugo_formats::script::{Operand, Script};
use std::collections::BTreeMap;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let mut n: aerugo_script::natives::Natives<aerugo_sim::field::FieldState> =
        aerugo_script::natives::Natives::new(aerugo_formats::Game::Ffx);
    aerugo_sim::field::register(&mut n);
    let paths: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| p.starts_with("ffx_ps2/ffx/master/jppc/event/") && p.ends_with(".ebp"))
        .collect();
    let mut calls: BTreeMap<u16, (u64, Vec<String>)> = BTreeMap::new();
    for p in &paths {
        let Ok(d) = vfs.read(p) else { continue };
        let Ok(s) = Script::parse(&d) else { continue };
        let name = p.rsplit('/').next().unwrap().trim_end_matches(".ebp").to_owned();
        for w in 0..s.workers.len() {
            for insn in s.walk(w) {
                if insn.info().operand == Operand::Native {
                    let e = calls.entry(insn.operand.unwrap() as u16).or_default();
                    e.0 += 1;
                    if !e.1.contains(&name) {
                        e.1.push(name.clone());
                    }
                }
            }
        }
    }
    for (id, (c, evs)) in calls {
        let st = if !n.implemented(id) {
            "NONE"
        } else if n.is_stub(id) {
            "stub"
        } else {
            "ported"
        };
        println!(
            "{id:04x}\t{st}\t{c}\t{}\t{}",
            evs.len(),
            evs.iter().take(6).cloned().collect::<Vec<_>>().join(",")
        );
    }
}
