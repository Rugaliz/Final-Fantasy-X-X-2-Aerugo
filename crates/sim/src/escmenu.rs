//! The Esc menu's game side (FFEscMenu): its texts from the LocKit, opening and closing it with the keyboard's Esc,
//! the keys and stick while it is up, and what its movie asks for (help texts, sounds, the pop-ups' answers, Resume
//! and Quit). The movie itself is [`crate::flash::escmenu`]. Trace: re/spec/escmenu.md.

use std::sync::Arc;

use crate::flash::Movie;
use crate::flash::escmenu::{Call, EscView};
use crate::traced_tables::{
    ESC_AUDIO, ESC_HELP, ESC_HELP_KEY_PAGES, ESC_KEYS, ESC_SPECIAL_FEATURES, ESC_STICK, KEY_BINDINGS,
    KEY_NAMES,
};

/// The settings object's words the menu reads and writes ([22fb504]: word n at +4n): 4 the mute, 5 the master
/// volume, 6 the voices', 7 the music's, 8 the sound effects' (0–100).
pub mod setting {
    pub const MUTE: usize = 4;
    pub const MASTER: usize = 5;
    pub const VOICE: usize = 6;
    pub const MUSIC: usize = 7;
    pub const SFX: usize = 8;
    /// The words kept (up to the key bindings at +0x60).
    pub const COUNT: usize = 0x18;
}

/// The help texts' wait (68e560: the text is set five updates later).
const HELP_DELAY: i32 = 5;
/// The menu's sounds (SndForcePlayClick): opening, closing; playEscSound's "change" / "click", "cancel", "error".
const CLICK_OPEN: u32 = 1;
const CLICK_CLOSE: u32 = 4;
/// The first event of the Eternal Calm scenes (isEternalCalmScene: this and the six after).
const ETERNAL_CALM_FIRST: i32 = 393;

/// LocKit lines (initializeMainSettingPage 68e6f0; Quit's pop-up 68fb20).
mod line {
    pub const DEFAULT: usize = 0x20e;
    pub const OK: usize = 0x213;
    pub const CANCEL: usize = 0x215;
    pub const RESUME: usize = 0x217;
    pub const SYSTEM_SETTING: usize = 0x219;
    pub const SPECIAL_FEATURES: usize = 0x21b;
    pub const CHANGE_PARAMETERS: usize = 0x21d;
    pub const QUIT: usize = 0x21f;
    pub const AUDIO: usize = 0x221;
    pub const VIDEO: usize = 0x223;
    pub const KEY_BINDINGS: usize = 0x225;
    pub const KEYBOARD: usize = 0x26e;
    pub const CONTROLLER: usize = 0x270;
    pub const QUIT_TITLE: usize = 0x307;
    pub const QUIT_YES: usize = 0x308;
    pub const QUIT_NO: usize = 0x309;
}

/// The keyboard and pad as the menu reads them this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct EscInput {
    /// The Esc key went down.
    pub esc_pressed: bool,
    /// The input bits held now and the frame before (the remaster's own word: 0x1000 up, 0x4000 down, 0x8000 left,
    /// 0x2000 right, 0x20 confirm, 0x40 cancel).
    pub held: u32,
    pub held_before: u32,
    /// The left stick: x right, y down (−1..1).
    pub stick: [f32; 2],
}

/// What the menu reads of the game.
#[derive(Debug, Clone, Copy, Default)]
pub struct EscGame {
    /// The story progress (getScenerioFlag: save image +0xbec).
    pub story: u16,
    /// A menu (TkMenu) runs.
    pub menu_running: bool,
    /// The event number (isEternalCalmScene).
    pub event: i32,
    /// The sound effects or the voice are paused already, a movie plays.
    pub sound_effects_paused: bool,
    pub voice_paused: bool,
    pub movie_playing: bool,
}

/// What the menu asks of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscAsk {
    /// SndForcePlayClick(n).
    Click(u32),
    /// iMusicTempoDirect 0x3a (sound effects) / 8 (voice), graphicVideoPause.
    SoundEffectsPaused(bool),
    VoicePaused(bool),
    MoviePaused(bool),
    /// Quit confirmed (the app ends; Aerugo goes back to its launcher).
    Quit,
    /// A change parameter confirmed (6fc970): 0 every item, 99 of each (7849d0); 1 achievements 0x19 and 0x18,
    /// every command learned (MsDebugFullCommand); 2 the most gil (MsDebugFullGill).
    ChangeParameter(i32),
    /// A settings word changed (402a00) and, for a volume, heard at once (the preview's iMusicTempoDirect 0x42
    /// master, 0x43 music, 0x44 voice, 0x45 sound effects).
    Setting(usize, i32),
}

/// The pop-up waiting for an answer and what its yes does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Quit,
    /// A change parameters row's button (6fc970 with the row).
    Parameter(i32),
    /// Default's question (68f6b0: yes → the movie's onDefaultKey).
    Default,
}

#[derive(Debug)]
pub struct EscMenu {
    pub view: EscView,
    lockit: Vec<String>,
    /// Visible (+0x70), the open countdown (+0x40: −1 none).
    shown: bool,
    opening: i32,
    /// What opening paused, to undo on closing (+0x116 sound effects, +0x115 voice, +0x114 the movie).
    paused: [bool; 3],
    /// The help line waiting (+0x131) and its countdown (+0x234).
    help: String,
    help_wait: i32,
    /// A click played this update (+0x117).
    clicked: bool,
    pending: Option<Pending>,
    /// The stick's direction last sent (+0x88: 0 none).
    stick: u32,
    pub asks: Vec<EscAsk>,
    /// The game as the last update read it (what the movie's calls, answered in the update, read).
    game: EscGame,
    /// The settings object's words ([`setting`]).
    settings: Vec<i32>,
}

impl EscMenu {
    /// FFEscMenu::FFEscMenu: the movie, its pages' texts (`lockit`: the LocKit's lines as read).
    pub fn new(
        movie: Arc<Movie>,
        language_type: u32,
        lockit: Vec<String>,
        settings: Vec<i32>,
    ) -> Option<EscMenu> {
        let view = EscView::new(movie, language_type)?;
        let mut m = EscMenu {
            view,
            lockit,
            shown: false,
            opening: -1,
            paused: [false; 3],
            help: String::new(),
            help_wait: -1,
            clicked: false,
            pending: None,
            stick: 0,
            asks: Vec::new(),
            game: EscGame::default(),
            settings,
        };
        m.initialize_main_setting_page();
        m.initialize_audio_setting_page();
        m.update_special_feature_page();
        m.initialize_parameter_change_page();
        Some(m)
    }

    /// A LocKit line as it is (TODrawCrossBoxXYWHC2FW alone, without 6e9700's line breaks).
    fn raw_text(&self, n: usize) -> String {
        match self.lockit.get(n) {
            Some(l) => l.clone(),
            None => {
                log::error!("GAP: LocKit line {n:#x} (the Esc menu's) is missing");
                String::new()
            }
        }
    }

    /// updateSpecialFeaturePage (702660): for each special feature, its title (the line as it is), how to switch
    /// it on (the line with its line breaks, "$key$" the name of the key bound to its slot: 405af0 of the
    /// binding, [22fb504]+0x60 + slot·4), its tip cut at "@el@" into two lines (nothing without one).
    fn update_special_feature_page(&mut self) {
        for (k, f) in ESC_SPECIAL_FEATURES.iter().enumerate() {
            let [slot, title, active, tip, ..] = f.map(usize::from);
            let title = if title != 0 { self.raw_text(title) } else { String::new() };
            let active = if active != 0 { self.text(active) } else { String::new() };
            let tip = if tip != 0 { self.raw_text(tip) } else { String::new() };
            let (tip1, tip2) =
                tip.split_once("@el@").map_or((tip.clone(), String::new()), |(a, b)| (a.into(), b.into()));
            let key = KEY_BINDINGS
                .get(slot)
                .and_then(|&n| usize::try_from(n).ok())
                .and_then(|n| KEY_NAMES.get(n))
                .copied()
                .unwrap_or("");
            let active = active.replacen("$key$", key, 1);
            self.view.add_special_feature_page_item(k as i32, &title, &active, &tip1, &tip2);
        }
    }

    /// A LocKit line as the menu shows it (6e9700: "@el@" a line break).
    fn text(&self, n: usize) -> String {
        match self.lockit.get(n) {
            Some(l) => crate::flash::line_breaks(l),
            None => {
                log::error!("GAP: LocKit line {n:#x} (the Esc menu's) is missing");
                String::new()
            }
        }
    }

    /// 68e6f0 (the pages built on lists take their texts with their lists).
    fn initialize_main_setting_page(&mut self) {
        let t = |n| self.text(n);
        let home =
            [t(line::RESUME), t(line::SYSTEM_SETTING), t(line::SPECIAL_FEATURES), t(line::CHANGE_PARAMETERS)];
        let quit = t(line::QUIT);
        let system = [t(line::AUDIO), t(line::VIDEO), t(line::KEY_BINDINGS)];
        let (keyboard, controller) = (t(line::KEYBOARD), t(line::CONTROLLER));
        let bar = [t(line::DEFAULT), t(line::OK), t(line::CANCEL)];
        let titles = [
            t(line::SYSTEM_SETTING),
            t(line::SPECIAL_FEATURES),
            t(line::CHANGE_PARAMETERS),
            t(line::KEY_BINDINGS),
        ];
        let v = &mut self.view;
        v.set_home_page([&home[0], &home[1], &home[2], &home[3], &quit]);
        v.set_sys_setting_page([&system[0], &system[1], &system[2]]);
        v.set_key_binding_page(&keyboard, &controller);
        v.set_control_bar(&bar[0], &bar[1], &bar[2]);
        v.set_sub_title([&titles[0], &titles[1], &titles[2], &titles[3]]);
        log::error!(
            "GAP: the Esc menu's mouse (setMouseVisible, its cursor clip and mouse input) is not ported; the \
             video, keyboard and controller pages' lists are not ported yet"
        );
    }

    /// Whether the menu is up (63da80: shown, or opening): the game is frozen meanwhile.
    pub fn is_up(&self) -> bool {
        self.shown || self.opening >= 0
    }

    fn click(&mut self, n: u32) {
        if !self.clicked {
            self.asks.push(EscAsk::Click(n));
            self.clicked = true;
        }
    }

    /// refreshParameterAndSpecialPageEnableState (6fc9b0).
    fn refresh_enable_state(&mut self, game: &EscGame) {
        let eternal_calm = (0..=6).contains(&(game.event - ETERNAL_CALM_FIRST));
        let on = game.story != 0 && !game.menu_running && !eternal_calm;
        self.view.set_enable_change_para(on);
        self.view.set_enable_special_feature(on);
        self.view.set_enable_key_bindings(!eternal_calm);
    }

    /// 68f940: what plays pauses (and is remembered).
    fn pause_all(&mut self, game: &EscGame) {
        self.paused = [!game.sound_effects_paused, !game.voice_paused, game.movie_playing];
        if self.paused[0] {
            self.asks.push(EscAsk::SoundEffectsPaused(true));
        }
        if self.paused[1] {
            self.asks.push(EscAsk::VoicePaused(true));
        }
        if self.paused[2] {
            self.asks.push(EscAsk::MoviePaused(true));
        }
    }

    /// 68ff60 / EscMenuResume: what opening paused goes on.
    fn resume_all(&mut self) {
        let [sfx, voice, movie] = std::mem::take(&mut self.paused);
        if sfx {
            self.asks.push(EscAsk::SoundEffectsPaused(false));
        }
        if voice {
            self.asks.push(EscAsk::VoicePaused(false));
        }
        if movie {
            self.asks.push(EscAsk::MoviePaused(false));
        }
    }

    /// A call of the movie by name.
    fn call(&mut self, name: &str) {
        match name {
            "prevItem" => self.view.prev_item(),
            "nextItem" => self.view.next_item(),
            "leftItem" => self.view.left_item(),
            "rightItem" => self.view.right_item(),
            "onCancelKey" => self.view.on_cancel_key(),
            "confirmSelect" => self.view.confirm_select(),
            other => log::error!("GAP: the Esc menu's call {other} is not ported"),
        }
    }

    /// FFEscMenu::update (68ffb0) and the movie's frame, `ms` milliseconds on.
    pub fn frame(&mut self, input: EscInput, game: &EscGame, ms: f64) {
        self.game = *game;
        if input.esc_pressed {
            if !self.shown {
                self.opening = 0;
            } else {
                // Closing: what it paused goes on, the movie's onEscClose, hidden.
                self.resume_all();
                self.view.on_esc_close();
                self.shown = false;
                self.click(CLICK_CLOSE);
            }
        }
        if self.opening >= 0 {
            self.opening += 1;
            if self.opening > 1 {
                self.opening = -1;
                self.pause_all(game);
                self.refresh_enable_state(game);
                self.view.show_esc_menu();
                self.shown = true;
                self.click(CLICK_OPEN);
            }
        }
        if self.shown {
            let pressed = input.held & !input.held_before;
            let released = input.held_before & !input.held;
            for &(on_release, bit, name) in &ESC_KEYS {
                let fires = if on_release { released & bit != 0 } else { pressed & bit != 0 };
                if fires {
                    self.view.key_up();
                    self.call(name);
                    break;
                }
                if released & bit != 0 {
                    self.view.key_up();
                }
            }
            // The stick: the direction pushed furthest past half way, once per change.
            let mut best = (0.0f32, None);
            for &(id, axis, sign, name) in &ESC_STICK {
                let v = input.stick[axis as usize] * sign;
                if v > best.0 {
                    best = (v, Some((id, name)));
                }
            }
            match best {
                (v, Some((id, name))) if v > 0.5 => {
                    if self.stick != id {
                        self.view.key_up();
                        self.call(name);
                        self.stick = id;
                    }
                }
                _ => {
                    if self.stick != 0 {
                        self.view.key_up();
                        self.stick = 0;
                    }
                }
            }
        }
        self.clicked = false;
        if self.help_wait >= 0 {
            self.help_wait -= 1;
            if self.help_wait == 0 {
                let text = self.help.clone();
                self.view.set_help_text(&text);
            }
        }
        self.view.advance(ms);
        for c in std::mem::take(&mut self.view.calls) {
            self.answer(c);
        }
    }

    /// The natives the movie called (deferred to the menu's update, as Iggy runs them).
    fn answer(&mut self, c: Call) {
        match c {
            Call::Resume => {
                self.shown = false;
                self.resume_all();
            }
            Call::Quit => {
                let (title, yes, no) =
                    (self.text(line::QUIT_TITLE), self.text(line::QUIT_YES), self.text(line::QUIT_NO));
                self.view.show_popup_with_btn(&title, &yes, &no, false);
                self.pending = Some(Pending::Quit);
            }
            Call::HelpTextRefresh(page, item) => self.help_text_refresh(page, item),
            Call::Sound(name) => match name {
                "change" | "click" => self.click(1),
                "cancel" => self.click(4),
                "error" => self.click(3),
                other => log::error!("GAP: the Esc menu's sound {other} is not one of the game's"),
            },
            Call::PopUpConfirmed(yes) => match self.pending.take() {
                Some(Pending::Quit) if yes => {
                    self.shown = false;
                    self.asks.push(EscAsk::Quit);
                }
                Some(Pending::Parameter(k)) if yes && (0..=2).contains(&k) => {
                    self.asks.push(EscAsk::ChangeParameter(k));
                }
                Some(Pending::Default) if yes => self.view.on_default_key(),
                _ => {}
            },
            // 68f610: page 13's buttons → onParameterButtonClicked (6fc7b0).
            Call::ButtonClick(page, item) => {
                if page == 13 {
                    self.on_parameter_button_clicked(item);
                }
            }
            // 68f710: Default asks first (0x210, yes 0x211, no 0x212); yes → onDefaultKey (68f6b0 → 68f6d0).
            Call::DefaultKey => {
                let (title, yes, no) = (self.text(0x210), self.text(0x211), self.text(0x212));
                self.view.show_popup_with_btn(&title, &yes, &no, false);
                self.pending = Some(Pending::Default);
            }
            // The audio rows' previews (6ff5b0 / 6ff4f0 / 6ff530 / 6ff570): the settings word and the volume now.
            Call::External(name, v) => match ESC_AUDIO.iter().find(|a| a.4 == name) {
                Some(&(_, _, _, slot, _)) => self.set_setting(slot as usize, v),
                None => log::error!("GAP: the Esc menu's call {name}({v}) is not one of the game's"),
            },
            // 6ff5f0: leaving the audio page (not after a confirm) sets every volume from the settings again
            // (67a600: all 0 when muted); the host hears its settings' volumes every frame already.
            Call::ExitAudioMenu(_) => {}
        }
    }

    /// 402a00: a settings word, told to the host.
    fn set_setting(&mut self, n: usize, v: i32) {
        if self.settings.len() <= n {
            self.settings.resize(n + 1, 0);
        }
        self.settings[n] = v;
        self.asks.push(EscAsk::Setting(n, v));
    }

    /// The change parameters' gate (6fc9b0 / 6fc7b0): a story begun, no menu running, not an Eternal Calm scene.
    fn parameters_allowed(&self) -> bool {
        let eternal_calm = (0..=6).contains(&(self.game.event - ETERNAL_CALM_FIRST));
        self.game.story != 0 && !self.game.menu_running && !eternal_calm
    }

    /// onParameterButtonClicked (6fc7b0): allowed, the yes / no pop-up (0x2c9, its yes 0x2ca, no 0x2cb) waiting
    /// with the row; else the plain pop-up (a literal English line).
    fn on_parameter_button_clicked(&mut self, item: i32) {
        if self.parameters_allowed() {
            let (title, yes, no) = (self.text(0x2c9), self.text(0x2ca), self.text(0x2cb));
            self.view.show_popup_with_btn(&title, &yes, &no, false);
            self.pending = Some(Pending::Parameter(item));
        } else {
            self.view.show_popup_std("Function not Available now!");
        }
    }

    /// A settings word (0 past the ones kept).
    fn setting(&self, n: usize) -> i32 {
        self.settings.get(n).copied().unwrap_or(0)
    }

    /// initializeAudioSettingPage (6ff770): the four volumes, "spinnerWithBar" rows of their settings words
    /// ("%d"), their defaults and preview calls (c39628).
    fn initialize_audio_setting_page(&mut self) {
        for &(index, label, default, slot, call) in &ESC_AUDIO {
            let label = self.text(usize::from(label));
            let value = self.setting(slot as usize).to_string();
            self.view.add_audio_page_item(index as i32, "spinnerWithBar", &label, &value, default, call);
        }
    }

    /// initializeParameterChangePage (6fc3f0): three "spinnerButton" rows, each button "Get" (0x2c8): every item
    /// (0x2b6), every skill (0x2bd), the most gil (0x2c4).
    fn initialize_parameter_change_page(&mut self) {
        let get = self.text(0x2c8);
        for (k, label) in [0x2b6, 0x2bd, 0x2c4].into_iter().enumerate() {
            let label = self.text(label);
            self.view.add_change_para_page_item(k as i32, "spinnerButton", &label, &get);
        }
    }

    /// EscMenuHelpTextRefresh (68e5b0).
    fn help_text_refresh(&mut self, page: u32, item: i32) {
        let mut page = page as i32;
        if (100..=102).contains(&item) && !(item == 102 && page == 110) {
            page = 0;
        } else if page == 12 {
            let line = usize::try_from(item).ok().and_then(|i| ESC_SPECIAL_FEATURES.get(i)).map(|f| f[5]);
            self.set_help(line);
            return;
        }
        let line = if (page == 1120 || page == 1121) && item < 100 {
            Some(ESC_HELP_KEY_PAGES)
        } else {
            ESC_HELP.iter().find(|&&(_, p, i)| i32::from(p) == page && i32::from(i) == item).map(|&(l, ..)| l)
        };
        self.set_help(line);
    }

    /// 68e560: the help line (none: empty), set after the wait.
    fn set_help(&mut self, line: Option<u16>) {
        self.help =
            line.map_or_else(String::new, |l| self.lockit.get(usize::from(l)).cloned().unwrap_or_default());
        self.help_wait = HELP_DELAY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: u32 = 0x4000;
    const LEFT: u32 = 0x8000;
    const CONFIRM: u32 = 0x20;
    const CANCEL: u32 = 0x40;

    fn press(m: &mut EscMenu, game: &EscGame, bit: u32) {
        let frame = |m: &mut EscMenu, held, held_before| {
            m.frame(EscInput { held, held_before, ..EscInput::default() }, game, 1000.0 / 30.0);
        };
        frame(m, bit, 0);
        frame(m, 0, bit);
    }

    #[test]
    fn esc_opens_the_home_page_and_quit_asks_first() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, vec![0, 0, 0, 0, 0, 100, 100, 100, 100]).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        assert!(m.is_up() && !m.view.shown());
        m.frame(EscInput::default(), &game, 33.0);
        assert!(m.view.shown());
        assert_eq!(
            m.asks[..3],
            [EscAsk::SoundEffectsPaused(true), EscAsk::VoicePaused(true), EscAsk::Click(CLICK_OPEN)]
        );
        // Down to System setting, in, and back out.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, CANCEL);
        // Back on the home page the focus is Resume again: four down to Quit, confirm: the pop-up, No focused.
        for _ in 0..4 {
            press(&mut m, &game, DOWN);
        }
        m.asks.clear();
        press(&mut m, &game, CONFIRM);
        assert!(m.view.root.child("popupbig").is_some_and(|p| p.visible));
        press(&mut m, &game, LEFT);
        press(&mut m, &game, CONFIRM);
        assert!(m.asks.contains(&EscAsk::Quit), "{:?}", m.asks);
    }

    #[test]
    fn the_special_features_list_steps_through_its_rows() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, vec![0, 0, 0, 0, 0, 100, 100, 100, 100]).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        // Resume → System setting → Special features, in: row 0 focused.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::SPECIAL_FEATURE;
        assert_eq!(m.view.focus_state().0, page);
        let (rows, focus) = m.view.list_state(page).unwrap();
        assert_eq!(rows, ["0", "1", "2", "3", "4"]);
        assert_eq!(focus.as_deref(), Some("0"));
        // Down to the last row, then past it to the control bar's Cancel.
        for k in 1..5 {
            press(&mut m, &game, DOWN);
            assert_eq!(m.view.list_state(page).unwrap().1.as_deref(), Some(k.to_string().as_str()));
        }
        press(&mut m, &game, DOWN);
        assert!(m.view.focus_state().2, "the control bar has the focus");
        press(&mut m, &game, 0x1000);
        assert!(!m.view.focus_state().2);
        assert_eq!(m.view.list_state(page).unwrap().1.as_deref(), Some("4"));
    }

    #[test]
    fn a_change_parameter_asks_first_then_changes() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, vec![0, 0, 0, 0, 0, 100, 100, 100, 100]).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        for _ in 0..3 {
            press(&mut m, &game, DOWN);
        }
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::CHANGE_PARAMETER;
        assert_eq!(m.view.focus_state().0, page);
        assert_eq!(m.view.list_state(page).unwrap().0, ["0", "1", "2"]);
        // The third row (the most gil): its button, the pop-up (No focused), Yes.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        assert!(m.view.root.child("popupbig").is_some_and(|p| p.visible));
        m.asks.clear();
        press(&mut m, &game, LEFT);
        press(&mut m, &game, CONFIRM);
        assert!(m.asks.contains(&EscAsk::ChangeParameter(2)), "{:?}", m.asks);
    }

    #[test]
    fn an_audio_bar_steps_and_says_its_volume() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let settings = vec![0, 0, 0, 0, 0, 80, 100, 100, 100];
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, settings).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        // System setting, then Audio.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::AUDIO;
        assert_eq!(m.view.focus_state().0, page);
        assert_eq!(m.view.list_state(page).unwrap().0, ["0", "1", "2", "3"]);
        m.asks.clear();
        press(&mut m, &game, LEFT);
        assert!(m.asks.contains(&EscAsk::Setting(setting::MASTER, 79)), "{:?}", m.asks);
        // Held: one step at once, then a step every frame once half a second has gone.
        m.asks.clear();
        for f in 0..30 {
            let before = if f == 0 { 0 } else { LEFT };
            m.frame(
                EscInput { held: LEFT, held_before: before, ..EscInput::default() },
                &game,
                1000.0 / 30.0,
            );
        }
        let steps = m.asks.iter().filter(|a| matches!(a, EscAsk::Setting(setting::MASTER, _))).count();
        assert!((14..=17).contains(&steps), "{steps} steps: {:?}", m.asks);
        m.frame(EscInput { held: 0, held_before: LEFT, ..EscInput::default() }, &game, 33.0);
        press(&mut m, &game, CANCEL);
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::SYSTEM_SETTING);
    }
}
