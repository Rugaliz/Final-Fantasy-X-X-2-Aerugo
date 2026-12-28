//! Writing what the viewer shows into files other programs open, on a thread of its own (a bank of sounds or a movie takes
//! its time).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use aerugo_debug_ui::egui;
use aerugo_formats::fsb::Bank;
use aerugo_vfs::{Language, Vfs};

use crate::export::{Exporter, motion_files};

/// What can be written of the thing shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// A file of the game.
    File(String),
    /// One sample of a bank.
    Sample { bank: String, name: String },
    /// The files with a model's motions.
    Motions(String),
    /// Every monster's numbers.
    Monsters,
}

impl Wanted {
    fn write(&self, e: &Exporter<'_>) -> Result<Vec<PathBuf>, String> {
        match self {
            Wanted::File(path) => e.file(path),
            Wanted::Sample { bank, name } => {
                let b = Bank::open(e.vfs, bank)?;
                let s = b.samples.iter().find(|s| s.name == *name).ok_or("no such sample")?;
                e.sample(bank, &b, s).map(|p| vec![p])
            }
            Wanted::Motions(model) => {
                let files = motion_files(e.vfs, model);
                if files.is_empty() {
                    return Err("this model has no motions of its own".into());
                }
                let made: Result<Vec<_>, String> = files.iter().map(|f| e.file(f)).collect();
                made.map(|m| m.concat())
            }
            Wanted::Monsters => e.monsters().map(|p| vec![p]),
        }
    }
}

type Done = Result<Vec<PathBuf>, String>;

#[derive(Debug)]
pub struct Exports {
    /// The game's files as they are, without the mods.
    vfs: Arc<Vfs>,
    language: Language,
    to: PathBuf,
    running: Option<Receiver<Done>>,
    last: Option<Result<String, String>>,
}

impl Exports {
    pub fn new(vfs: Arc<Vfs>, language: Language) -> Exports {
        let to = aerugo_platform::user_dir().join("exported");
        Exports { vfs, language, to, running: None, last: None }
    }

    fn start(&mut self, wanted: Wanted) {
        let (tx, rx) = channel();
        let (vfs, language, to) = (self.vfs.clone(), self.language, self.to.clone());
        self.running = Some(rx);
        self.last = None;
        std::thread::spawn(move || {
            let done = wanted.write(&Exporter { vfs: &vfs, language, to: &to });
            if let Err(e) = &done {
                log::error!("export of {wanted:?}: {e}");
            }
            let _ = tx.send(done);
        });
    }

    /// The bar at the foot: a button for each thing that can be written, and what became of the last.
    pub fn ui(&mut self, ui: &mut egui::Ui, choices: Vec<(&'static str, Wanted)>) {
        if let Some(rx) = &self.running {
            match rx.try_recv() {
                Ok(done) => {
                    self.running = None;
                    self.last = Some(done.map(|files| match &files[..] {
                        [one] => format!("Written: {}", one.display()),
                        all => format!("{} files written to {}", all.len(), self.to.display()),
                    }));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.running = None;
                    self.last = Some(Err("it was broken off".into()));
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            let free = self.running.is_none();
            if choices.is_empty() {
                ui.weak("Pick something to look at: it can be exported from here.");
            }
            for (label, wanted) in choices {
                if ui.add_enabled(free, egui::Button::new(label)).clicked() {
                    self.start(wanted);
                }
            }
            if ui.button("Open export folder").on_hover_text(self.to.display().to_string()).clicked()
                && let Err(e) = aerugo_platform::open_folder(&self.to)
            {
                self.last = Some(Err(e));
            }
            match (&self.running, &self.last) {
                (Some(_), _) => {
                    ui.spinner();
                    ui.label("Writing…");
                }
                (None, Some(Ok(s))) => {
                    ui.label(s);
                }
                (None, Some(Err(e))) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
                (None, None) => {}
            }
        });
    }
}
