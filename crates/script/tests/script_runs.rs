//! Every event and battle script of a real installation runs its init phase and a few seconds of frames without
//! machine faults (runs only when `AERUGO_GAME_DIR` is set). Natives without game state answer neutrally.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use aerugo_formats::Game;
use aerugo_formats::script::{self, Script};
use aerugo_script::{Coverage, Fault, Natives, Phase, Vm};
use aerugo_vfs::{ArchiveId, GAME_DIR_ENV, Vfs, install_from_env};

const FRAMES: u64 = 120;

/// What the scripts did: how many there are and got through their init phase, their instructions, their faults (the first
/// file with each) and the natives they called.
#[derive(Default)]
struct Runs {
    scripts: usize,
    started: usize,
    instructions: usize,
    faults: BTreeMap<String, usize>,
    examples: BTreeMap<String, usize>,
    coverage: Coverage,
}

impl Runs {
    fn add(&mut self, other: Runs) {
        self.scripts += other.scripts;
        self.started += other.started;
        self.instructions += other.instructions;
        for (k, n) in other.faults {
            *self.faults.entry(k).or_default() += n;
        }
        for (k, i) in other.examples {
            self.examples.entry(k).and_modify(|e| *e = i.min(*e)).or_insert(i);
        }
        for (id, n) in other.coverage.calls {
            *self.coverage.calls.entry(id).or_default() += n;
        }
        self.coverage.missing.extend(other.coverage.missing);
        self.coverage.stand_ins.extend(other.coverage.stand_ins);
    }
}

/// Runs the files `next` hands out until none is left.
fn run_scripts(game: Game, files: &[(String, Vec<u8>)], next: &AtomicUsize) -> Runs {
    let mut natives = Natives::<()>::new(game);
    let mut runs = Runs::default();
    loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some((_, data)) = files.get(i) else { break };
        let Ok(s) = Script::parse(data) else { continue };
        runs.scripts += 1;
        let mut vm = Vm::new(Arc::new(s));
        vm.trace = Some(Vec::new());
        // (The natives answer neutrally here, so scripts that wait on them loop without yielding: the old guard of
        // 0x10000 keeps each such frame short.)
        vm.run_limit = 0x1_0000;
        for _ in 0..FRAMES {
            vm.frame(&mut natives.host(&mut ()));
            runs.instructions += vm.trace.as_mut().map_or(0, |t| std::mem::take(t).len());
        }
        if vm.phase == Phase::Running {
            runs.started += 1;
        }
        for (_, _, f) in &vm.faults {
            let key = match f {
                Fault::InvalidOpcode(_) => "invalid opcode".to_owned(),
                other => format!("{other:?}"),
            };
            *runs.faults.entry(key.clone()).or_default() += 1;
            runs.examples.entry(key).and_modify(|e| *e = i.min(*e)).or_insert(i);
        }
    }
    runs.coverage = natives.coverage;
    runs
}

#[test]
fn every_script_runs() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut vfs = Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for (archive, game) in [(ArchiveId::Ffx, Game::Ffx), (ArchiveId::Ffx2, Game::Ffx2)] {
        let paths: Vec<String> = vfs
            .archives()
            .filter(|(id, _)| *id == Some(archive))
            .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
            .filter(|p| script::is_script_path(p))
            .collect();
        let files: Vec<(String, Vec<u8>)> =
            paths.into_iter().map(|p| (p.clone(), vfs.read(&p).unwrap().to_vec())).collect();
        // Every script on its own; several threads take the next one each.
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let runs: Vec<Runs> = std::thread::scope(|s| {
            let workers: Vec<_> =
                (0..threads).map(|_| s.spawn(|| run_scripts(game, &files, &next))).collect();
            workers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        let mut all = Runs::default();
        for r in runs {
            all.add(r);
        }
        let Runs { scripts, started, instructions, faults, examples, coverage } = all;
        eprintln!(
            "{}: {scripts} scripts, {started} finished their init phase within {FRAMES} frames, {instructions} \
             instructions; faults {faults:?}\n{}",
            game.name(),
            coverage.report(game)
        );
        for (k, i) in &examples {
            eprintln!("  first {k}: {}", files[*i].0);
        }
        assert!(!faults.contains_key("invalid opcode") && !faults.contains_key("PcOutOfRange"), "{faults:?}");
        assert!(started * 10 >= scripts * 9, "{started} of {scripts} scripts started");
    }
}
