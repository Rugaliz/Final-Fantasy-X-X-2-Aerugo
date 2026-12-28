//! The mods found: where they are looked for, which there are and what became of their files.

use std::path::PathBuf;

use aerugo_debug_ui::egui::{self, RichText};
use aerugo_vfs::Vfs;

#[derive(Debug)]
pub struct ModList {
    /// Where the player's mods go: the game's folder, or Aerugo's own when that cannot be written.
    folder: PathBuf,
    error: Option<String>,
}

impl ModList {
    pub fn new(game: Option<&std::path::Path>) -> ModList {
        let own = aerugo_platform::user_dir();
        let there = |dir: &std::path::Path| aerugo_vfs::mods::folders_in(dir).pop();
        let folder = game
            .and_then(there)
            .or_else(|| there(&own))
            .or_else(|| game.filter(|g| aerugo_platform::writable(g).is_ok()).map(|g| g.join("mods")))
            .unwrap_or_else(|| own.join("mods"));
        ModList { folder, error: None }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, vfs: &Vfs) {
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.label(RichText::new("Mods").size(20.0).strong());
            ui.label(
                "Each folder and each .zip file in the mods folder is a mod. They apply in the order of their names, a later \
                 one wins; a name that starts with _ switches a mod off. Changes show the next time a game or this viewer \
                 is started. How to make one: docs/MODDING.md.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.monospace(self.folder.display().to_string());
                let there = self.folder.is_dir();
                if ui.button(if there { "Open folder" } else { "Make and open folder" }).clicked() {
                    self.error = aerugo_platform::open_folder(&self.folder).err();
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            ui.separator();
            let mods = &vfs.mods().list;
            if mods.is_empty() {
                ui.label("No mods found.");
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for m in mods {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&m.name).strong());
                        ui.weak(format!("{} files used", m.used));
                    });
                    if !m.unused.is_empty() {
                        egui::CollapsingHeader::new(format!("{} files that fit nothing in the game", m.unused.len()))
                            .id_salt(&m.path)
                            .show(ui, |ui| {
                                for u in &m.unused {
                                    ui.weak(u);
                                }
                            });
                    }
                }
            });
        });
    }
}
