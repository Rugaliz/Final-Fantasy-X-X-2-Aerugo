//! The viewer: the game's models with their motions, its textures, sounds and music, movies, maps and tables, to look at and
//! to export; and the mods found. (The scripts and the field runner are for work on Aerugo itself: `--viewer`.)

mod exports;
mod features;
pub(crate) mod field;
mod filelist;
mod maps;
mod models;
mod mods;
pub(crate) mod movies;
mod opening;
mod photo;
mod save_screen;
mod scripts;
mod sounds;
mod tables;
mod textures;

use std::sync::Arc;

use aerugo_debug_ui::egui;
use aerugo_gfx::Renderer;
use aerugo_vfs::{Install, Language, Vfs};

use field::FieldView;
use maps::MapBrowser;
use models::ModelBrowser;
use movies::MoviePlayer;
use scripts::ScriptBrowser;
use sounds::SoundBrowser;
use tables::TableBrowser;
use textures::TextureBrowser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Models,
    Textures,
    Sounds,
    Movies,
    Maps,
    Tables,
    Mods,
    Scripts,
    Field,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::Models,
        Tab::Textures,
        Tab::Sounds,
        Tab::Movies,
        Tab::Maps,
        Tab::Tables,
        Tab::Mods,
        Tab::Scripts,
        Tab::Field,
    ];

    fn name(self) -> &'static str {
        match self {
            Tab::Models => "models",
            Tab::Textures => "textures",
            Tab::Sounds => "sounds",
            Tab::Movies => "movies",
            Tab::Maps => "maps",
            Tab::Tables => "tables",
            Tab::Mods => "mods",
            Tab::Scripts => "scripts",
            Tab::Field => "field",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tab::Models => "Models",
            Tab::Textures => "Textures",
            Tab::Sounds => "Music & sounds",
            Tab::Movies => "Movies",
            Tab::Maps => "Maps",
            Tab::Tables => "Tables",
            Tab::Mods => "Mods",
            Tab::Scripts => "Scripts",
            Tab::Field => "Field",
        }
    }

    /// For work on Aerugo itself.
    fn for_developers(self) -> bool {
        matches!(self, Tab::Scripts | Tab::Field)
    }
}

#[derive(Debug)]
pub struct Viewer {
    vfs: Option<Arc<Vfs>>,
    error: Option<String>,
    tab: Tab,
    tables: TableBrowser,
    textures: TextureBrowser,
    models: ModelBrowser,
    maps: MapBrowser,
    sounds: SoundBrowser,
    movies: MoviePlayer,
    scripts: ScriptBrowser,
    field: FieldView,
    mods: mods::ModList,
    exports: Option<exports::Exports>,
    /// The developers' tabs show too.
    pub developer: bool,
    audio: Option<aerugo_audio::AudioOutput>,
    /// The volumes the output has.
    volumes: Option<aerugo_audio::Volumes>,
    /// The game screen: only the field, without the viewer's tabs.
    game: bool,
}

/// What the viewer asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerAction {
    Back,
    /// The game screen's pause menu asks for the settings.
    Settings,
}

/// The player's mods over the game's files: those in the game's folder, then those in Aerugo's own. None with
/// `AERUGO_NO_MODS`.
fn lay_mods(vfs: &mut Vfs, install: &Install) {
    if std::env::var_os("AERUGO_NO_MODS").is_some() {
        return;
    }
    let mut folders = aerugo_vfs::mods::folders_in(&install.root);
    folders.extend(aerugo_vfs::mods::folders_in(&aerugo_platform::user_dir()));
    vfs.mount_mods(&folders, Arc::new(aerugo_formats::change::Converter));
}

impl Viewer {
    /// Mounts the archives of `install`. Errors are shown in the viewer instead of failing.
    pub fn open(
        install: Option<&Install>,
        text_language: Language,
        sdl: &aerugo_platform::sdl3::Sdl,
        japanese_voices: bool,
        original_music: bool,
        tab: &str,
    ) -> Viewer {
        let audio = match aerugo_audio::AudioOutput::open(sdl) {
            Ok(a) => Some(a),
            Err(e) => {
                log::warn!("{e:#}");
                None
            }
        };
        // The files as they are, for the exports.
        let mut plain = None;
        let (vfs, error) = match install {
            None => (None, Some("No game installation selected.".to_owned())),
            Some(install) => {
                let mut vfs = Vfs::new();
                match vfs.mount_install(install) {
                    Ok(()) => {
                        plain = Some(Arc::new(vfs.clone()));
                        lay_mods(&mut vfs, install);
                        (Some(Arc::new(vfs)), None)
                    }
                    Err(e) => (None, Some(format!("Could not open the archives: {e}"))),
                }
            }
        };
        let mut tables = TableBrowser::new(text_language);
        if let Some(vfs) = &vfs {
            tables.refresh(vfs);
        }
        Viewer {
            vfs,
            error,
            tab: Tab::ALL.into_iter().find(|t| t.name() == tab).unwrap_or(Tab::Models),
            tables,
            textures: TextureBrowser::new(),
            models: ModelBrowser::new(),
            maps: MapBrowser::new(),
            sounds: SoundBrowser::with_languages(japanese_voices, original_music),
            movies: MoviePlayer::new(),
            scripts: ScriptBrowser::new(),
            field: FieldView::new(text_language),
            mods: mods::ModList::new(install.map(|i| i.root.as_path())),
            exports: plain.map(|v| exports::Exports::new(v, text_language)),
            developer: false,
            audio,
            volumes: None,
            game: false,
        }
    }

    /// The game screen: a new game of FFX from its title script, the field filling the window.
    pub fn open_game(
        install: Option<&Install>,
        text_language: Language,
        sdl: &aerugo_platform::sdl3::Sdl,
        japanese_voices: bool,
        original_music: bool,
        skip_intro: bool,
    ) -> Viewer {
        let mut v = Viewer::open(install, text_language, sdl, japanese_voices, original_music, "field");
        v.tab = Tab::Field;
        v.field = FieldView::game(text_language);
        if skip_intro {
            v.field.go_to_title_menu();
        }
        v.game = true;
        v
    }

    /// The language the game runs in.
    pub fn language(&self) -> Language {
        self.field.language()
    }

    /// The bindings and settings the Esc menu shows (not while it is up).
    pub fn set_esc_settings(&mut self, bindings: &[i32], pages: aerugo_sim::escmenu::EscPages) {
        self.field.set_esc_settings(bindings, pages);
    }

    pub fn esc_menu_up(&self) -> bool {
        self.field.esc_menu_up()
    }

    /// What the Esc menu changed since the last call: settings (the option's number, its value) and bindings (slot, key).
    pub fn take_setting_changes(&mut self) -> (Vec<(u16, i32)>, Vec<(usize, i32)>) {
        self.field.take_setting_changes()
    }

    /// The soundtrack the game itself chose since the last call (true: the original one).
    pub fn take_music_choice(&mut self) -> Option<bool> {
        self.field.take_music_choice()
    }

    /// The size of the message windows in percent.
    pub fn set_text_size(&mut self, percent: u32) {
        self.field.text_size = percent.clamp(50, 200);
    }

    pub fn set_skip_scenes(&mut self, how: crate::settings::SkipScenes) {
        self.field.skip_scenes = how;
    }

    /// The sound options.
    pub fn set_audio(&mut self, volumes: aerugo_audio::Volumes, japanese_voices: bool, original_music: bool) {
        // (Nothing is heard of a scene that is being skipped.)
        let volumes = match self.field.skipping() {
            true => aerugo_audio::Volumes { master: 0.0, ..volumes },
            false => volumes,
        };
        if self.volumes != Some(volumes) {
            self.volumes = Some(volumes);
            if let Some(a) = &self.audio {
                a.set_volumes(volumes);
            }
        }
        self.field.japanese_voices = japanese_voices;
        self.field.original_music = original_music;
    }

    /// On the game screen, continue from a save file of the original release instead of the title.
    pub fn continue_from_steam(&mut self, data: &[u8]) -> Result<(), String> {
        self.field = FieldView::game_from_steam(self.field.language(), data)?;
        Ok(())
    }

    /// FFX-2's game screen at an event instead of FFX's title.
    pub fn open_ffx2(&mut self, place: &str) -> Result<(), String> {
        let Some(vfs) = &self.vfs else { return Err("no game files".into()) };
        self.field = FieldView::game_ffx2(self.field.language(), vfs, place)?;
        Ok(())
    }

    /// Show the field runner on an event.
    pub fn open_field(&mut self, event: String) {
        self.developer = true;
        self.tab = Tab::Field;
        self.field.open_later(event);
    }

    /// The shown tab's settings name.
    pub fn tab_name(&self) -> &'static str {
        self.tab.name()
    }

    /// Release GPU resources before the viewer is dropped.
    pub fn close(&mut self, renderer: &mut Renderer) {
        self.textures.close(renderer);
        self.models.close(renderer);
        self.maps.close(renderer);
        self.sounds.close(self.audio.as_ref());
        self.movies.close(renderer, self.audio.as_ref());
        self.field.close(renderer, self.audio.as_ref());
    }

    /// It is the game screen.
    pub fn is_game(&self) -> bool {
        self.game
    }

    /// The gamepad's state and the buttons pressed on it since the last frame; `covered`: a window is open over the
    /// game screen.
    pub fn set_pad(&mut self, pad: aerugo_platform::pads::PadState, pressed: u32, covered: bool) {
        self.field.set_pad(pad, pressed, covered);
    }

    /// The keyboard's keys held, and the pad's confirm button (`swap`: its right face button).
    pub fn set_keys(&mut self, keys: &std::collections::HashSet<aerugo_platform::sdl3::keyboard::Scancode>) {
        self.field.set_keys(keys);
    }

    /// Read the loaded textures again: the texture quality changed.
    pub fn reload_textures(&self, renderer: &mut Renderer) {
        if let Some(vfs) = &self.vfs {
            crate::assets::reload_textures(vfs, renderer);
        }
    }

    /// The directions go to a menu now.
    pub fn takes_directions(&self) -> bool {
        self.field.takes_directions()
    }

    /// The pad's Start is the game's (its pause), not the app's Escape.
    pub fn takes_start(&self) -> bool {
        self.game && self.field.takes_start()
    }

    /// The levels the game drives the pad's motors at.
    pub fn vibration(&self) -> [u8; 2] {
        self.field.vibration
    }

    /// This frame's Escape was the settings window's.
    pub fn ignore_escape(&mut self) {
        self.field.ignore_escape = true;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, renderer: &mut Renderer) -> Option<ViewerAction> {
        if self.game {
            match &self.vfs {
                Some(vfs) => self.field.ui(ui, vfs, renderer, self.audio.as_ref()),
                None => {
                    egui::CentralPanel::default_margins().show(ui, |ui| {
                        ui.label(self.error.as_deref().unwrap_or("No data."));
                    });
                }
            }
            if self.field.take_settings() {
                return Some(ViewerAction::Settings);
            }
            return self.field.take_quit().then_some(ViewerAction::Back);
        }
        let mut action = None;
        egui::Panel::top("viewer-bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("< Launcher").clicked() {
                    action = Some(ViewerAction::Back);
                }
                ui.separator();
                if !self.developer && self.tab.for_developers() {
                    self.tab = Tab::Models;
                }
                // Ctrl+1 … Ctrl+9 switch tabs.
                let keys = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ];
                let shown = Tab::ALL.into_iter().filter(|t| self.developer || !t.for_developers());
                for ((i, tab), key) in shown.enumerate().zip(keys) {
                    ui.selectable_value(&mut self.tab, tab, tab.label())
                        .on_hover_text(format!("Ctrl+{}", i + 1));
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                        self.tab = tab;
                    }
                }
                if let Some(vfs) = &self.vfs {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let files: usize = vfs.archives().map(|(_, a)| a.entries().len()).sum();
                        ui.weak(format!("{} archives · {files} files", vfs.archives().count()));
                    });
                }
            });
        });
        let choices = match self.tab {
            Tab::Models => self.models.exports(),
            Tab::Textures => self.textures.exports(),
            Tab::Sounds => self.sounds.exports(),
            Tab::Movies => self.movies.exports(),
            Tab::Maps => self.maps.exports(),
            Tab::Tables => self.tables.exports(),
            Tab::Mods | Tab::Scripts | Tab::Field => Vec::new(),
        };
        if let Some(e) =
            self.exports.as_mut().filter(|_| !matches!(self.tab, Tab::Mods | Tab::Scripts | Tab::Field))
        {
            egui::Panel::bottom("viewer-exports").show(ui, |ui| e.ui(ui, choices));
        }
        match (&self.vfs, &self.error) {
            (Some(vfs), _) => match self.tab {
                Tab::Tables => self.tables.ui(ui, vfs),
                Tab::Textures => self.textures.ui(ui, vfs, renderer),
                Tab::Models => self.models.ui(ui, vfs, renderer),
                Tab::Maps => self.maps.ui(ui, vfs, renderer),
                Tab::Sounds => self.sounds.ui(ui, vfs, self.audio.as_ref()),
                Tab::Movies => self.movies.ui(ui, vfs, renderer, self.audio.as_ref()),
                Tab::Mods => self.mods.ui(ui, vfs),
                Tab::Scripts => self.scripts.ui(ui, vfs),
                Tab::Field => self.field.ui(ui, vfs, renderer, self.audio.as_ref()),
            },
            (None, error) => {
                egui::CentralPanel::default_margins().show(ui, |ui| {
                    ui.label(error.as_deref().unwrap_or("No data."));
                });
            }
        }
        action
    }
}
