//! Game discovery and the launcher screen: the games on the left, the original launcher's picture beside them (from the
//! player's own files), and the settings, which open over the picture.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use aerugo_debug_ui::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use aerugo_vfs::{ArchiveId, ArchiveStatus, GameId, Install, Language};

use crate::options::Facts;
use crate::save_manager::{Places, SaveManager};
use crate::settings::Settings;
use crate::settings_ui::{Held, Names, Panel, Tab, colours, style};

/// Where the install in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallSource {
    CommandLine,
    Environment,
    /// The folder the executable sits in (it was placed in the game folder).
    ExecutableFolder,
    Settings,
    Steam,
    Manual,
}

impl InstallSource {
    fn label(self) -> &'static str {
        match self {
            InstallSource::CommandLine => "from --game-dir",
            InstallSource::Environment => "from AERUGO_GAME_DIR",
            InstallSource::ExecutableFolder => "the folder Aerugo is in",
            InstallSource::Settings => "from settings",
            InstallSource::Steam => "found in a Steam library",
            InstallSource::Manual => "chosen manually",
        }
    }
}

/// Why a launcher entry can or cannot start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryStatus {
    Ready,
    NotImplemented,
    NoInstall,
    MissingData(Vec<ArchiveId>),
}

impl EntryStatus {
    pub fn describe(&self) -> String {
        match self {
            EntryStatus::Ready => "ready".into(),
            EntryStatus::NotImplemented => "game data found; not implemented yet".into(),
            EntryStatus::NoInstall => "no game folder selected".into(),
            EntryStatus::MissingData(list) => {
                let names: Vec<&str> = list.iter().map(|a| archive_file_name(*a)).collect();
                format!("missing or invalid: {}", names.join(", "))
            }
        }
    }
}

fn archive_file_name(id: ArchiveId) -> &'static str {
    let p = id.relative_path();
    p.rsplit('/').next().unwrap_or(p)
}

/// Entries whose game module exists: FFX.
fn implemented(game: GameId) -> bool {
    game == GameId::Ffx
}

pub fn entry_status(install: Option<&Install>, game: GameId) -> EntryStatus {
    let Some(install) = install else { return EntryStatus::NoInstall };
    let missing: Vec<ArchiveId> = game
        .required_archives()
        .iter()
        .copied()
        .filter(|&a| !matches!(install.archive_status(a), ArchiveStatus::Ok { .. }))
        .collect();
    if !missing.is_empty() {
        EntryStatus::MissingData(missing)
    } else if implemented(game) {
        EntryStatus::Ready
    } else {
        EntryStatus::NotImplemented
    }
}

/// Pick the install to use, in priority order: command line, environment, settings, Steam libraries.
pub fn choose_install(
    cli_dir: Option<PathBuf>,
    settings_dir: Option<PathBuf>,
    steam: impl FnOnce() -> Vec<Install>,
) -> Option<(Install, InstallSource)> {
    if let Some(dir) = cli_dir {
        return Some((Install::inspect(dir), InstallSource::CommandLine));
    }
    if let Some(dir) = std::env::var_os(aerugo_vfs::GAME_DIR_ENV) {
        return Some((Install::inspect(PathBuf::from(dir)), InstallSource::Environment));
    }
    if let Some(install) = executable_folder_install() {
        return Some((install, InstallSource::ExecutableFolder));
    }
    if let Some(dir) = settings_dir {
        let install = Install::inspect(dir);
        if install.is_usable() {
            return Some((install, InstallSource::Settings));
        }
        log::warn!("game folder from settings is not usable: {}", install.root.display());
    }
    let found = steam();
    let best = found.iter().position(Install::is_usable).or(if found.is_empty() { None } else { Some(0) });
    best.map(|i| (found.into_iter().nth(i).expect("index in range"), InstallSource::Steam))
}

/// The game install Aerugo's own folder is, when the executable was placed in the game folder.
fn executable_folder_install() -> Option<Install> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.canonicalize().unwrap_or(exe).parent()?.to_path_buf();
    let install = Install::inspect(dir);
    install.is_usable().then_some(install)
}

/// Things the launcher asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum LauncherAction {
    StartGame(GameId),
    OpenTestScene,
    OpenViewer,
    UseFolder(PathBuf),
    Rescan,
    /// Copy the saves of Aerugo's own folder into the original game's.
    BringSaves,
    Quit,
}

/// The size in points the launcher is laid out for, wide and tall: a larger or smaller window has it all larger or smaller.
const WIDE: egui::Vec2 = vec2(1120.0, 630.0);
const TALL: egui::Vec2 = vec2(480.0, 800.0);
/// From this shape on (width over height) the picture stands beside the games, else over them.
const WIDE_FROM: f32 = 1.15;

/// How much larger than laid out everything is in a window of this size (in the system's own units).
pub fn scale_for(width: u32, height: u32) -> f32 {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let base = if w / h >= WIDE_FROM { WIDE } else { TALL };
    (w / base.x).min(h / base.y).clamp(0.6, 6.0)
}

/// The window's size on a display with this much room: 16:9, a good half of its height, and never past its edges.
pub fn window_size(room: (u32, u32)) -> (u32, u32) {
    let (w, h) = (room.0.max(320) as f32, room.1.max(320) as f32);
    let height = (h * 0.62).min(w * 0.8 * 9.0 / 16.0);
    // (A display that stands upright: a window that does too.)
    if w < h {
        let width = (w * 0.8).min(h * 0.62 * TALL.x / TALL.y);
        return (width as u32, (width * TALL.y / TALL.x) as u32);
    }
    ((height * 16.0 / 9.0) as u32, height as u32)
}

/// The original launcher's picture without its own panel (the whole is 1280 × 720), and the part a flat strip shows.
const PICTURE: &str = "metamenu/ps3data/menumetamenu/us/titlemenu.png";
const PICTURE_SIZE: [f32; 2] = [1280.0, 720.0];
const PICTURE_PART: Rect = Rect { min: pos2(457.0, 0.0), max: pos2(1280.0, 720.0) };
const PICTURE_STRIP: Rect = Rect { min: pos2(457.0, 24.0), max: pos2(1280.0, 330.0) };

/// What the launcher shows from the game's files, read on a thread of its own.
#[derive(Debug, Default)]
pub struct Found {
    pub picture: Option<(u32, u32, Vec<u8>)>,
    names: Names,
    places: Places,
}

fn read_found(install: &Install) -> Found {
    let mut vfs = aerugo_vfs::Vfs::new();
    if let Err(e) = vfs.mount_install(install) {
        log::warn!("the launcher's picture: {e}");
        return Found::default();
    }
    let picture = vfs.read(PICTURE).map_err(|e| e.to_string()).and_then(|d| rgba(&d));
    let lines = aerugo_sim::main_menu::tables::lockit(&vfs, Language::English);
    let places = Places::read(&vfs);
    Found {
        places,
        picture: picture.map_err(|e| log::warn!("{PICTURE}: {e}")).ok(),
        names: Names::new(lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect()),
    }
}

/// A PNG file's picture, four bytes a point.
fn rgba(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut d = png::Decoder::new(data);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let out = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        other => return Err(format!("unexpected colours: {other:?}")),
    };
    Ok((info.width, info.height, out))
}

#[derive(Debug, Default)]
pub struct Launcher {
    /// A gamepad is there (the first game takes the focus).
    pub pad: bool,
    pub install: Option<(Install, InstallSource)>,
    /// One-line message shown at the top (errors, CLI notes).
    pub notice: Option<String>,
    manual_path: String,
    /// The settings are open.
    pub settings_open: bool,
    panel: Panel,
    names: Names,
    places: Places,
    save_manager: SaveManager,
    reading: Option<Receiver<Found>>,
    picture: Option<egui::TextureId>,
    /// How many saves are in Aerugo's own folder only.
    left_saves: usize,
}

/// What the launcher draws with.
#[derive(Debug)]
pub struct Shown<'a> {
    pub settings: &'a mut Settings,
    pub facts: &'a Facts,
    pub held: &'a Held,
    /// The graphics card in use.
    pub device: &'a str,
}

impl Launcher {
    pub fn new(install: Option<(Install, InstallSource)>) -> Self {
        let mut l = Self::default();
        match install {
            Some((install, source)) => l.set_install(install, source),
            // Without the game there is one thing to do: say where it is.
            None => l.show_launcher_page(),
        }
        l
    }

    /// The save folder was chosen, or saves were copied.
    pub fn saves_changed(&mut self) {
        self.left_saves = crate::savedir::left_behind().len();
        self.save_manager.changed();
    }

    fn show_launcher_page(&mut self) {
        self.settings_open = true;
        self.panel.tab = Tab::Launcher;
    }

    pub fn set_install(&mut self, install: Install, source: InstallSource) {
        self.manual_path = install.root.display().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        let read = install.clone();
        std::thread::spawn(move || tx.send(read_found(&read)).ok());
        self.reading = Some(rx);
        if !install.is_usable() {
            self.show_launcher_page();
        }
        self.install = Some((install, source));
    }

    pub fn current(&self) -> Option<&Install> {
        self.install.as_ref().map(|(i, _)| i)
    }

    /// The picture read since the last call, to be made a texture ([`Launcher::set_picture`]).
    pub fn take_picture(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let found = self.reading.as_ref()?.try_recv().ok()?;
        self.reading = None;
        self.names = found.names;
        self.places = found.places;
        self.save_manager.changed();
        found.picture
    }

    pub fn set_picture(&mut self, picture: egui::TextureId) {
        self.picture = Some(picture);
    }

    /// A binding is being taken: keys and pad buttons are its own.
    pub fn takes_keys(&self) -> bool {
        self.settings_open && self.panel.takes_keys()
    }

    /// Whether Escape (or the pad's cancel) closed something.
    pub fn escape(&mut self) -> bool {
        self.takes_keys() || std::mem::take(&mut self.settings_open)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, mut shown: Shown<'_>) -> Option<LauncherAction> {
        style(ui);
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, colours::PANEL);
        let open =
            ui.ctx().animate_bool_with_time(egui::Id::new("launcher-settings"), self.settings_open, 0.18);
        let mut action = None;
        if all.width() / all.height() >= WIDE_FROM {
            let left =
                Rect::from_min_max(all.min, pos2(all.min.x + 350.0_f32.min(all.width() * 0.42), all.max.y));
            let right = Rect::from_min_max(pos2(left.max.x, all.min.y), all.max);
            self.draw_picture(ui, right, PICTURE_PART);
            shade_edge(ui, left);
            within(ui, left.shrink2(vec2(24.0, 18.0)), "games", |ui| self.games(ui, &mut action));
            if open > 0.0 {
                let whole = right.shrink(18.0);
                let at = whole.translate(vec2((1.0 - open) * (whole.width() + 40.0), 0.0));
                ui.painter().with_clip_rect(right).rect_filled(
                    right,
                    0.0,
                    Color32::from_black_alpha((open * 90.0) as u8),
                );
                sheet(ui, at);
                let inside = at.shrink2(vec2(18.0, 12.0));
                within(ui, inside, "settings", |ui| {
                    ui.set_clip_rect(right.intersect(at));
                    self.settings(ui, &mut shown, &mut action);
                });
            }
        } else {
            let strip = Rect::from_min_size(
                all.min,
                vec2(all.width(), (all.width() * 0.372).min(all.height() * 0.34)),
            );
            self.draw_picture(ui, strip, PICTURE_STRIP);
            let body = Rect::from_min_max(pos2(all.min.x, strip.max.y), all.max).shrink2(vec2(20.0, 10.0));
            if self.settings_open {
                within(ui, body, "settings", |ui| self.settings(ui, &mut shown, &mut action));
            } else {
                within(ui, body, "games", |ui| self.games(ui, &mut action));
            }
        }
        self.pad = false;
        action
    }

    /// The part of the picture that fills `to`, cut at the sides or above and below, never stretched.
    fn draw_picture(&self, ui: &egui::Ui, to: Rect, part: Rect) {
        let Some(id) = self.picture else { return };
        let (w, h) = (part.width(), part.height());
        let k = (w / to.width()).min(h / to.height());
        let cut = vec2(to.width() * k, to.height() * k);
        // (The faces and the logo are at the top.)
        let min = part.min + vec2((w - cut.x) * 0.5, (h - cut.y) * 0.08);
        let uv = |p: egui::Pos2| pos2(p.x / PICTURE_SIZE[0], p.y / PICTURE_SIZE[1]);
        ui.painter().image(id, to, Rect::from_min_max(uv(min), uv(min + cut)), Color32::WHITE);
    }

    /// The games, one under the other, and what is under them.
    fn games(&mut self, ui: &mut egui::Ui, action: &mut Option<LauncherAction>) {
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("AERUGO").size(30.0).extra_letter_spacing(6.0).strong());
            ui.label(RichText::new("A source port of Final Fantasy X | X-2").size(13.0).color(colours::WEAK));
            ui.add_space(8.0);
        });
        ornament(ui);
        ui.add_space(12.0);
        egui::Panel::bottom("launcher-foot")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin { bottom: 4, ..Default::default() }))
            .show_separator_line(false)
            .show(ui, |ui| {
                ornament(ui);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let text = if self.settings_open { "Close settings" } else { "Settings" };
                    if ui.add(egui::Button::new(RichText::new(text).size(16.0))).clicked() {
                        self.settings_open = !self.settings_open;
                        // (The game may have saved since.)
                        self.save_manager.changed();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Quit").size(16.0))).clicked() {
                            *action = Some(LauncherAction::Quit);
                        }
                    });
                });
            });
        if self.left_saves > 0 && self.notice.is_none() {
            let text = format!(
                "{} saves are still in Aerugo's own folder. Settings > Launcher copies them to the game's.",
                self.left_saves
            );
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(colours::ORANGE)).wrap());
            ui.add_space(6.0);
        }
        if let Some(notice) = &self.notice {
            ui.add(egui::Label::new(RichText::new(notice).size(13.0).color(colours::ORANGE)).wrap());
            ui.add_space(6.0);
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for game in GameId::ALL {
                let status = entry_status(self.current(), game);
                let ready = status == EntryStatus::Ready;
                let r = game_button(ui, game, &status);
                if ready {
                    crate::app::take_focus(ui, &r, std::mem::take(&mut self.pad) && !self.settings_open);
                }
                if r.clicked() {
                    *action = Some(LauncherAction::StartGame(game));
                }
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            let ready = self.current().is_some_and(Install::is_usable);
            let lines = vec![
                ("VIEWER & MODS".into(), 16.0),
                ("models, textures, music, movies, export".into(), 12.0),
            ];
            if glass_button(ui, "Viewer and mods", 44.0, ready, &lines).clicked() {
                *action = Some(LauncherAction::OpenViewer);
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, shown: &mut Shown<'_>, action: &mut Option<LauncherAction>) {
        let pad = std::mem::take(&mut self.pad) && self.settings_open;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.add(egui::Button::new(RichText::new("×").size(18.0)).frame(false)).clicked() {
                    self.settings_open = false;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.vertical(|ui| self.panel.tabs(ui, &Tab::ALL, pad));
                });
            });
            ui.add_space(2.0);
        });
        match self.panel.tab {
            Tab::Options(section) => self.panel.options(ui, section, shown.settings, shown.facts),
            Tab::Controls => self.panel.bindings(ui, shown.settings, &self.names, shown.held),
            Tab::Saves => {
                self.saves(ui, shown.settings, action);
                ui.add_space(6.0);
                self.save_manager.ui(ui, &self.places);
            }
            Tab::Launcher => {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    self.own_page(ui, shown, action);
                });
            }
        }
    }

    /// The launcher's own page: the game's folder, its text size, the graphics card, the tools.
    fn own_page(&mut self, ui: &mut egui::Ui, shown: &mut Shown<'_>, action: &mut Option<LauncherAction>) {
        let weak = |t: String| RichText::new(t).size(13.0).color(colours::WEAK);
        ui.label(RichText::new("Game folder").size(16.0).strong());
        match &self.install {
            Some((install, source)) => {
                ui.add(
                    egui::Label::new(weak(format!("{} ({})", install.root.display(), source.label()))).wrap(),
                );
                let archives: Vec<String> =
                    install.archives.iter().map(|(id, s)| archive_text(*id, s)).collect();
                ui.add(egui::Label::new(weak(archives.join("   "))).wrap());
            }
            None => {
                let text = "No install found. Enter the folder that contains data/FFX_Data.vbf.";
                ui.colored_label(colours::ORANGE, text);
            }
        }
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 180.0).max(160.0);
            let edit = egui::TextEdit::singleline(&mut self.manual_path)
                .hint_text("path to FINAL FANTASY FFX&FFX-2 HD Remaster")
                .desired_width(width);
            let response = ui.add(edit);
            let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Use folder").clicked() || submitted {
                *action = Some(LauncherAction::UseFolder(PathBuf::from(self.manual_path.trim())));
            }
            if ui.button("Search").on_hover_text("Look through the Steam libraries again").clicked() {
                *action = Some(LauncherAction::Rescan);
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new("This window").size(16.0).strong());
        crate::settings_ui::row(ui, 0, "Text size", true, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(40.0);
            // (Taken when the slider is let go: it would run from under the pointer.)
            let id = ui.id().with("text-size");
            let mut size = ui.data(|d| d.get_temp(id)).unwrap_or(shown.settings.ui.scale);
            let slider = egui::Slider::new(&mut size, 0.7..=1.6).step_by(0.05).fixed_decimals(2);
            let r = ui.add(slider);
            if r.dragged() {
                ui.data_mut(|d| d.insert_temp(id, size));
            } else {
                ui.data_mut(|d| d.remove::<f32>(id));
                shown.settings.ui.scale = size;
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new("Graphics card").size(16.0).strong());
        advanced(ui, shown.settings, shown.device);
        ui.add_space(10.0);
        ui.label(RichText::new("Tools").size(16.0).strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button("Timing test scene").clicked() {
                *action = Some(LauncherAction::OpenTestScene);
            }
        });
        ui.add_space(6.0);
        ui.label(weak(format!("Settings: {}", aerugo_platform::user_dir().display())));
        ui.label(weak(
            "In the game: Esc for the menu, F11 or Alt+Enter for full screen, F3 for frame times.".into(),
        ));
    }
}

impl Launcher {
    /// Where the saves are, and those left in Aerugo's own folder.
    fn saves(&self, ui: &mut egui::Ui, settings: &mut Settings, action: &mut Option<LauncherAction>) {
        let weak = |t: String| RichText::new(t).size(13.0).color(colours::WEAK);
        ui.label(RichText::new("Saves of FINAL FANTASY X").size(16.0).strong());
        let dir = aerugo_platform::saves_dir();
        let whose = if dir == aerugo_platform::own_saves_dir() {
            "Aerugo's own folder"
        } else {
            "the original game's folder, shared with it"
        };
        ui.add(egui::Label::new(weak(format!("{} ({whose})", dir.display()))).wrap());
        crate::settings_ui::row(ui, 0, "Keep Aerugo's saves apart from the original's", true, |ui| {
            ui.checkbox(&mut settings.game.own_saves, "");
        });
        if self.left_saves > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(weak(format!("{} more in Aerugo's own folder.", self.left_saves)));
                let hint = "Each gets its number or the next free one: nothing is written over";
                if ui.button("Copy them here").on_hover_text(hint).clicked() {
                    *action = Some(LauncherAction::BringSaves);
                }
            });
        }
    }
}

/// The graphics card to use and Vulkan's checks (from the next start).
pub fn advanced(ui: &mut egui::Ui, settings: &mut Settings, device: &str) {
    crate::settings_ui::row(ui, 0, "Preferred card (from the next start)", true, |ui| {
        let width = ui.available_width();
        ui.add(egui::TextEdit::singleline(&mut settings.graphics.gpu).hint_text(device).desired_width(width));
    });
    crate::settings_ui::row(ui, 1, "Vulkan validation layer (from the next start)", true, |ui| {
        ui.checkbox(&mut settings.graphics.validation, "");
    });
}

fn archive_text(id: ArchiveId, status: &ArchiveStatus) -> String {
    let name = archive_file_name(id);
    match status {
        ArchiveStatus::Ok { size } if *size < 1 << 30 => format!("{name}: {} MiB", size >> 20),
        ArchiveStatus::Ok { size } => format!("{name}: {:.1} GiB", *size as f64 / 1_073_741_824.0),
        ArchiveStatus::Missing => format!("{name}: missing"),
        ArchiveStatus::Invalid(why) => format!("{name}: invalid ({why})"),
    }
}

/// A part of the window with a layout of its own.
fn within(ui: &mut egui::Ui, rect: Rect, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    let builder = egui::UiBuilder::new().id_salt(name).max_rect(rect);
    let mut child = ui.new_child(builder.layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rect.expand(4.0).intersect(ui.clip_rect()));
    add(&mut child);
}

/// A rule with a small ornament in its middle, as the original's panel has.
fn ornament(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let (p, c) = (ui.painter(), rect.center());
    let line = Stroke::new(1.0, colours::LINE);
    p.hline(rect.left()..=c.x - 12.0, c.y, line);
    p.hline(c.x + 12.0..=rect.right(), c.y, line);
    for (dx, r) in [(-7.0, 2.0), (0.0, 3.5), (7.0, 2.0)] {
        let d = |x: f32, y: f32| pos2(c.x + dx + x * r, c.y + y * r);
        let corners = vec![d(0.0, -1.0), d(1.0, 0.0), d(0.0, 1.0), d(-1.0, 0.0)];
        p.add(egui::Shape::convex_polygon(corners, colours::LINE, Stroke::NONE));
    }
}

/// Four corners' colours over a rectangle.
fn shaded(ui: &egui::Ui, rect: Rect, [tl, tr, br, bl]: [Color32; 4]) {
    let mut m = egui::Mesh::default();
    for (p, c) in
        [(rect.left_top(), tl), (rect.right_top(), tr), (rect.right_bottom(), br), (rect.left_bottom(), bl)]
    {
        m.colored_vertex(p, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    ui.painter().add(m);
}

/// The games' panel: dark, a little lighter in its middle, its shadow on the picture.
fn shade_edge(ui: &egui::Ui, panel: Rect) {
    let (edge, middle) = (Color32::from_rgb(20, 21, 24), Color32::from_rgb(32, 34, 39));
    let c = panel.center().x;
    let (l, r) = (Rect { max: pos2(c, panel.max.y), ..panel }, Rect { min: pos2(c, panel.min.y), ..panel });
    shaded(ui, l, [edge, middle, middle, edge]);
    shaded(ui, r, [middle, edge, edge, middle]);
    let shadow = Rect::from_min_max(panel.right_top(), pos2(panel.max.x + 14.0, panel.max.y));
    let (dark, none) = (Color32::from_black_alpha(150), Color32::TRANSPARENT);
    shaded(ui, shadow, [dark, none, none, dark]);
    ui.painter().vline(panel.max.x, panel.y_range(), Stroke::new(1.0, colours::LINE));
}

/// The settings' ground.
fn sheet(ui: &egui::Ui, rect: Rect) {
    let fill = Color32::from_rgba_unmultiplied(16, 18, 23, 240);
    ui.painter().rect(rect, 4.0, fill, Stroke::new(1.0, colours::LINE), egui::StrokeKind::Inside);
}

/// A button in the original's manner: black glass with a light rim, lit blue from its edges, orange under the pointer. Its
/// lines: each with its size, those of 12 points and less in a weaker colour.
fn glass_button(
    ui: &mut egui::Ui,
    title: &str,
    height: f32,
    ready: bool,
    lines: &[(String, f32)],
) -> egui::Response {
    let size = vec2(ui.available_width(), height);
    let sense = if ready { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ready, title));
    let lit = ready && (r.hovered() || r.has_focus());
    let glow = match (ready, lit) {
        (false, _) => Color32::from_rgb(34, 36, 40),
        (_, false) => Color32::from_rgb(26, 52, 122),
        (_, true) => Color32::from_rgb(142, 78, 14),
    };
    let dark = Color32::from_rgb(9, 10, 12);
    let (top, bottom) = rect.split_top_bottom_at_fraction(0.5);
    shaded(ui, top, [glow, glow, dark, dark]);
    shaded(ui, bottom, [dark, dark, glow, glow]);
    let rim = if lit {
        colours::ORANGE
    } else if ready {
        Color32::from_gray(170)
    } else {
        colours::LINE
    };
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(if lit { 1.5 } else { 1.0 }, rim),
        egui::StrokeKind::Inside,
    );
    let colour = if ready { colours::TEXT } else { Color32::from_gray(120) };
    let height: f32 = lines.iter().map(|l| l.1 * 1.12).sum();
    let mut y = rect.center().y - height / 2.0;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for (text, size) in lines {
        let at = pos2(rect.center().x, y + size * 0.56);
        let colour = if *size > 12.0 { colour } else { colours::WEAK };
        painter.text(at, Align2::CENTER_CENTER, text, FontId::proportional(*size), colour);
        y += size * 1.12;
    }
    if ready { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r }
}

/// A game's button.
fn game_button(ui: &mut egui::Ui, game: GameId, status: &EntryStatus) -> egui::Response {
    let (name, part) = match game {
        GameId::Ffx => ("FINAL FANTASY X", None),
        GameId::FfxEternalCalm => ("FINAL FANTASY X", Some("ETERNAL CALM")),
        GameId::Ffx2 => ("FINAL FANTASY X-2", None),
        GameId::Ffx2LastMission => ("FINAL FANTASY X-2", Some("LAST MISSION")),
        GameId::CreditsBonusAudio => ("CREDITS & BONUS AUDIO", None),
    };
    let note = match status {
        EntryStatus::Ready => None,
        EntryStatus::NotImplemented => Some("not playable yet".to_owned()),
        other => Some(other.describe()),
    };
    let mut lines: Vec<(String, f32)> = vec![(name.to_owned(), if part.is_some() { 17.0 } else { 20.0 })];
    lines.extend(part.map(|p| (p.to_owned(), 14.0)));
    lines.extend(note.map(|n| (n, 12.0)));
    glass_button(ui, game.title(), 53.0, *status == EntryStatus::Ready, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_install(ok: &[ArchiveId]) -> Install {
        Install {
            root: PathBuf::from("/fake"),
            archives: ArchiveId::ALL
                .iter()
                .map(|&a| {
                    (a, if ok.contains(&a) { ArchiveStatus::Ok { size: 1 } } else { ArchiveStatus::Missing })
                })
                .collect(),
        }
    }

    #[test]
    fn entry_status_reports_missing_archives() {
        let install = fake_install(&[ArchiveId::Ffx, ArchiveId::MetaMenu]);
        assert_eq!(entry_status(Some(&install), GameId::Ffx), EntryStatus::Ready);
        assert_eq!(entry_status(Some(&install), GameId::FfxEternalCalm), EntryStatus::NotImplemented);
        assert_eq!(
            entry_status(Some(&install), GameId::Ffx2),
            EntryStatus::MissingData(vec![ArchiveId::Ffx2])
        );
        assert_eq!(entry_status(None, GameId::Ffx), EntryStatus::NoInstall);
        assert!(EntryStatus::MissingData(vec![ArchiveId::Ffx2]).describe().contains(".vbf"));
    }

    /// The window fits its display, and what is in it fits the window, whatever their shapes.
    #[test]
    fn the_launcher_fits_the_display() {
        for (w, h) in [
            (1280, 800),
            (1366, 768),
            (1920, 1080),
            (2560, 1440),
            (3440, 1440),
            (3840, 2160),
            (5120, 1440),
            (1080, 1920),
        ] {
            let (a, b) = window_size((w, h));
            assert!(a <= w * 9 / 10 && b <= h * 9 / 10, "{a}x{b} on {w}x{h}");
            assert!(a * b * 100 >= w * h * 15, "{a}x{b} on {w}x{h} is small");
            let k = scale_for(a, b);
            let laid = (a as f32 / k, b as f32 / k);
            let base = if a > b { WIDE } else { TALL };
            assert!(laid.0 >= base.x - 1.0 && laid.1 >= base.y - 1.0, "{laid:?}");
        }
        assert!((scale_for(1120, 630) - 1.0).abs() < 1e-3);
        assert!((scale_for(2240, 1260) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn command_line_wins_over_discovery() {
        let chosen = choose_install(Some(PathBuf::from("/nowhere")), None, || panic!("must not scan"));
        let (install, source) = chosen.unwrap();
        assert_eq!(source, InstallSource::CommandLine);
        assert!(!install.is_usable());
    }
}
