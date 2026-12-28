//! The launcher's page of saved games: what is in the save folder, copies, backups, and saves put aside. Nothing is ever
//! deleted or written over: what the player removes goes into a folder of Aerugo's, from where it can be brought back.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use aerugo_debug_ui::egui::{self, RichText, vec2};
use aerugo_formats::text::{Charset, Token, decode};
use aerugo_vfs::{Language, Vfs};

use crate::savedir::{self, AUTOSAVE, FILES, name};
use crate::settings_ui::colours;

/// Where removed saves and backups go, in Aerugo's own folder.
const REMOVED: &str = "removed saves";
const BACKUPS: &str = "save backups";

/// What a save's place is called (the game's own words, read with the launcher's picture).
#[derive(Debug, Default)]
pub struct Places {
    dictionary: Vec<u8>,
    letters: Option<Charset>,
}

impl Places {
    pub fn read(vfs: &Vfs) -> Places {
        let dictionary = "ffx_ps2/ffx/master/jppc/menu/macrodic.dcp";
        let letters = aerugo_formats::text::charset_path(aerugo_formats::Game::Ffx, Language::English);
        Places {
            dictionary: vfs.read_localized(dictionary, Language::English).unwrap_or_default(),
            letters: vfs.read(&letters).ok().and_then(|d| Charset::parse(&d).ok()),
        }
    }

    fn text(&self, bytes: &[u8]) -> String {
        let Some(letters) = &self.letters else { return String::new() };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let letter = |t: &Token| if let Token::Char(c) = t { Some(*c) } else { None };
        decode(&bytes[..end], letters).iter().filter_map(letter).collect()
    }
}

/// A saved game as the list shows it.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    file: PathBuf,
    /// Its number in the save folder.
    number: Option<usize>,
    place: String,
    party: Vec<&'static str>,
    seconds: u32,
    gil: u32,
    written: Option<SystemTime>,
    /// The game would load it (its checksum is right).
    whole: bool,
}

const CHARACTERS: [&str; 8] = ["Tidus", "Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour"];

impl Entry {
    fn read(file: PathBuf, places: &Places) -> Option<Entry> {
        let d = std::fs::read(&file).ok()?;
        let word = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let number = file.file_name()?.to_str()?.rsplit("ffx_").next()?.parse().ok();
        let whole = aerugo_sim::save::SaveGame::import_steam(aerugo_formats::Game::Ffx, &d).is_ok();
        let place = d.get(0x18..0x1a).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let image = d.get(0x40..).filter(|_| whole).unwrap_or_default();
        let place = match image.is_empty() {
            true => String::new(),
            false => places.text(&aerugo_sim::main_menu::place_name(&places.dictionary, place, image)),
        };
        let party = d.get(5..8).unwrap_or_default();
        Some(Entry {
            number,
            place,
            party: party.iter().filter_map(|&c| CHARACTERS.get(usize::from(c)).copied()).collect(),
            seconds: word(0x10).unwrap_or(0),
            gil: word(0x14).unwrap_or(0),
            written: std::fs::metadata(&file).and_then(|m| m.modified()).ok(),
            whole,
            file,
        })
    }

    fn title(&self) -> String {
        match self.number {
            Some(AUTOSAVE) => "Autosave".into(),
            Some(n) => format!("{n}"),
            None => "?".into(),
        }
    }

    fn details(&self) -> String {
        let (h, m) = (self.seconds / 3600, self.seconds / 60 % 60);
        let when = self.written.map_or(String::new(), |t| format!("{} · ", date(t, "/", ":")));
        format!("{when}played {h}:{m:02} · {} gil · {}", self.gil, self.party.join(", "))
    }
}

/// A time as text, with what stands between the parts of the date and of the hour.
fn date(t: SystemTime, day: &str, hour: &str) -> String {
    aerugo_platform::local_time(t).map_or(String::new(), |l| {
        format!(
            "{}{day}{:02}{day}{:02} {:02}{hour}{:02}{hour}{:02}",
            l.year, l.month, l.day, l.hour, l.minute, l.second
        )
    })
}

/// The saves of a folder, the newest first.
fn entries(dir: &Path, places: &Places) -> Vec<Entry> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
    let is_save = |f: &PathBuf| {
        let own = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.rsplit_once("ffx_"));
        f.is_file() && own.is_some_and(|(_, n)| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut all: Vec<Entry> = files.filter(is_save).filter_map(|f| Entry::read(f, places)).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.written));
    all
}

/// The next free number after the last save, else the first free one.
fn free_number(dir: &Path) -> Option<usize> {
    let free = |n: &usize| !dir.join(name(*n)).exists();
    let after = (1..FILES).rev().find(|n| !free(n)).map_or(1, |n| n + 1);
    (after..FILES).chain(1..after).find(free)
}

/// A save copied into the folder under a free number.
fn copy_in(file: &Path, dir: &Path) -> Result<usize, String> {
    let n = free_number(dir).ok_or("there is no free place: the game knows 199 saves")?;
    savedir::copy(file, &dir.join(name(n))).map_err(|e| e.to_string())?;
    Ok(n)
}

/// A save moved out of the folder into the one of removed saves (copied there first: it is gone from the one only when it
/// is in the other).
fn put_aside(file: &Path, removed: &Path, now: SystemTime) -> Result<(), String> {
    let own = file.file_name().and_then(|n| n.to_str()).ok_or("no name")?;
    std::fs::create_dir_all(removed).map_err(|e| e.to_string())?;
    let stamp = date(now, "-", ".");
    let to = (0..1000)
        .map(|k| removed.join(if k == 0 { format!("{stamp} {own}") } else { format!("{stamp} ({k}) {own}") }))
        .find(|p| !p.exists())
        .ok_or("no free name")?;
    savedir::copy(file, &to).map_err(|e| e.to_string())?;
    if std::fs::read(file).ok() != std::fs::read(&to).ok() {
        return Err("the copy is not the same: nothing was removed".into());
    }
    std::fs::remove_file(file).map_err(|e| e.to_string())
}

/// Every save copied into a new folder with the time as its name.
fn back_up(dir: &Path, backups: &Path, now: SystemTime) -> Result<usize, String> {
    savedir::copy_all(dir, &backups.join(date(now, "-", "."))).map_err(|e| e.to_string())
}

/// Which saves the page lists.
#[derive(Debug, Clone, PartialEq, Default)]
enum Shown {
    #[default]
    Current,
    Removed,
    Backup(PathBuf),
}

/// The page.
#[derive(Debug, Default)]
pub struct SaveManager {
    shown: Shown,
    /// What the folder held when it was last looked at, and the backups there are.
    list: Option<Vec<Entry>>,
    backups: Vec<PathBuf>,
    /// What came of the last thing asked for.
    said: Option<String>,
}

enum Asked {
    Copy(PathBuf),
    Remove(PathBuf),
    BackUp,
}

impl SaveManager {
    /// The folder is read again (the game saved, or another folder is used).
    pub fn changed(&mut self) {
        self.list = None;
    }

    fn folder(&self) -> PathBuf {
        match &self.shown {
            Shown::Current => aerugo_platform::saves_dir(),
            Shown::Removed => aerugo_platform::user_dir().join(REMOVED),
            Shown::Backup(p) => p.clone(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, places: &Places) {
        let weak = |t: String| RichText::new(t).size(13.0).color(colours::WEAK);
        let folder = self.folder();
        let list = self.list.take().unwrap_or_else(|| {
            let all = std::fs::read_dir(aerugo_platform::user_dir().join(BACKUPS));
            self.backups =
                all.into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_dir()).collect();
            self.backups.sort_unstable_by(|a, b| b.cmp(a));
            entries(&folder, places)
        });
        let mut asked = None;
        let mut shown = self.shown.clone();
        ui.horizontal_wrapped(|ui| {
            let label = |s: &Shown| match s {
                Shown::Current => "In the game".to_owned(),
                Shown::Removed => "Removed".to_owned(),
                Shown::Backup(p) => {
                    format!("Backup of {}", p.file_name().unwrap_or_default().to_string_lossy())
                }
            };
            egui::ComboBox::from_id_salt("which-saves").selected_text(label(&shown)).width(230.0).show_ui(
                ui,
                |ui| {
                    let backups = self.backups.iter().cloned().map(Shown::Backup);
                    for s in [Shown::Current, Shown::Removed].into_iter().chain(backups) {
                        let text = label(&s);
                        ui.selectable_value(&mut shown, s, text);
                    }
                },
            );
            if ui
                .button("Back up all")
                .on_hover_text("A copy of every save, in a folder of its own")
                .clicked()
            {
                asked = Some(Asked::BackUp);
            }
            if ui.button("Open folder").clicked()
                && let Err(e) = aerugo_platform::open_folder(&folder)
            {
                self.said = Some(format!("The folder does not open: {e}"));
            }
            if ui.button("Refresh").clicked() {
                shown = Shown::Current;
                self.said = None;
            }
        });
        match &self.said {
            Some(said) => ui.label(RichText::new(said).size(13.0).color(colours::ORANGE)),
            None => ui.label(weak(match list.len() {
                1 => "1 save. Nothing here is ever deleted or written over.".into(),
                n => format!("{n} saves. Nothing here is ever deleted or written over."),
            })),
        };
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, e) in list.iter().enumerate() {
                let fill =
                    if i % 2 == 0 { egui::Color32::from_white_alpha(8) } else { egui::Color32::TRANSPARENT };
                egui::Frame::NONE.fill(fill).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(72.0, 20.0), egui::Label::new(RichText::new(e.title()).strong()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.shown == Shown::Current {
                                let hint = "Moved into Aerugo's folder of removed saves; it can be put back";
                                if ui.button("Remove").on_hover_text(hint).clicked() {
                                    asked = Some(Asked::Remove(e.file.clone()));
                                }
                                if ui.button("Copy").on_hover_text("Under the next free number").clicked() {
                                    asked = Some(Asked::Copy(e.file.clone()));
                                }
                            } else if ui
                                .button("Put back")
                                .on_hover_text("Under the next free number")
                                .clicked()
                            {
                                asked = Some(Asked::Copy(e.file.clone()));
                            }
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                let place = match (e.whole, e.place.is_empty()) {
                                    (false, _) => "Damaged: the game will not load it",
                                    (true, true) => "Unknown place",
                                    (true, false) => &e.place,
                                };
                                ui.add(egui::Label::new(RichText::new(place).size(15.0)).truncate());
                                ui.add(egui::Label::new(weak(e.details())).truncate());
                            });
                        });
                    });
                });
            }
        });
        self.list = Some(list);
        if shown != self.shown {
            (self.shown, self.said) = (shown, None);
            self.changed();
        }
        if let Some(asked) = asked {
            self.said = Some(self.carry_out(&asked).unwrap_or_else(|e| format!("That did not work: {e}")));
            self.changed();
        }
    }

    fn carry_out(&self, asked: &Asked) -> Result<String, String> {
        let (dir, own) = (aerugo_platform::saves_dir(), aerugo_platform::user_dir());
        // (The first time, the original's saves are copied whole, as before the game's own first write.)
        savedir::before_write();
        match asked {
            Asked::Copy(f) => copy_in(f, &dir).map(|n| format!("It is number {n} now.")),
            Asked::Remove(f) => put_aside(f, &own.join(REMOVED), SystemTime::now())
                .map(|()| "It was moved to the removed saves, from where it can be put back.".into()),
            Asked::BackUp => {
                back_up(&dir, &own.join(BACKUPS), SystemTime::now()).map(|n| format!("{n} saves backed up."))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_saves_can_be_put_back_and_nothing_is_written_over() {
        let root = std::env::temp_dir().join(format!("aerugo-saves-{}", std::process::id()));
        let (dir, removed) = (root.join("saves"), root.join("removed"));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, text) in [(0, "auto"), (1, "one"), (3, "three")] {
            std::fs::write(dir.join(name(n)), text).unwrap();
        }
        let read = |n: usize| std::fs::read_to_string(dir.join(name(n))).ok();
        assert_eq!(copy_in(&dir.join(name(1)), &dir), Ok(4));
        assert_eq!((read(1), read(4)), (Some("one".into()), Some("one".into())));
        // Twice in the same second: two files.
        let now = SystemTime::now();
        put_aside(&dir.join(name(3)), &removed, now).unwrap();
        std::fs::write(dir.join(name(3)), "another").unwrap();
        put_aside(&dir.join(name(3)), &removed, now).unwrap();
        let there = entries(&removed, &Places::default());
        assert_eq!((there.len(), read(3)), (2, None));
        assert!(there.iter().all(|e| e.number == Some(3) && !e.whole));
        let texts: Vec<String> = there.iter().map(|e| std::fs::read_to_string(&e.file).unwrap()).collect();
        assert!(texts.contains(&"three".into()) && texts.contains(&"another".into()));
        assert_eq!(copy_in(&there[0].file, &dir), Ok(5));
        assert_eq!(back_up(&dir, &root.join("backups"), now).unwrap(), 4);
        std::fs::remove_dir_all(root).ok();
    }
}
