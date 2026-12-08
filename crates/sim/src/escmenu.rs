//! The Esc menu's game side (FFEscMenu): its texts from the LocKit, opening and closing it with the keyboard's Esc,
//! the keys and stick while it is up, and what its movie asks for (help texts, sounds, the pop-ups' answers, Resume
//! and Quit). The movie itself is [`crate::flash::escmenu`]. Trace: re/spec/escmenu.md.

use std::sync::Arc;

use crate::flash::Movie;
use crate::flash::escmenu::{Call, EscView};
use crate::traced_tables::{
    ESC_AUDIO, ESC_CONTROLLER, ESC_HELP, ESC_HELP_KEY_PAGES, ESC_KEYBOARD, ESC_KEYS, ESC_SPECIAL_FEATURES,
    ESC_STICK, KEY_BINDINGS, KEY_NAME_LINES, KEY_NAMES, PAD_NAME_LINES, PAD_NAMES,
};

/// The settings object's words the menu reads and writes ([22fb504]: word n at +4n): 4 the mute, 5 the master
/// volume, 6 the voices', 7 the music's, 8 the sound effects' (0–100).
pub mod setting {
    pub const MUTE: usize = 4;
    pub const MASTER: usize = 5;
    pub const VOICE: usize = 6;
    pub const MUSIC: usize = 7;
    pub const SFX: usize = 8;
    /// The video words: the resolution (width << 16 | height), the screen mode (0 windowed, 1 full screen, 2
    /// borderless), brightness 0–100, vsync, anisotropic filtering (0–4: 1x–16x), shadows (0 off, 1 4096, 2 2048,
    /// 3 1024), texture quality (0 high, 1 medium, 2 low), MSAA samples (0, 2, 4, 8), colour correction, the post
    /// filter (0 off, 1 FXAA, 2–5 SMAA low–ultra), unsharp mask, HDAO (0–3).
    pub const RESOLUTION: usize = 1;
    pub const SCREEN_MODE: usize = 2;
    pub const BRIGHTNESS: usize = 9;
    pub const VSYNC: usize = 10;
    pub const ANISOTROPY: usize = 11;
    pub const SHADOW: usize = 12;
    pub const TEXTURE_QUALITY: usize = 13;
    pub const MSAA: usize = 14;
    pub const COLOR_CORRECTION: usize = 15;
    pub const POST_AA: usize = 16;
    pub const UNSHARP: usize = 17;
    pub const HDAO: usize = 18;
    /// The key and pad bindings (+0x60: one word a slot, the slot's key number).
    pub const BINDINGS: usize = 0x18;
    pub const BINDING_SLOTS: usize = 81;
    /// The words kept.
    pub const COUNT: usize = BINDINGS + BINDING_SLOTS;
}

/// The help texts' wait (68e560: the text is set five updates later).
const HELP_DELAY: i32 = 5;
/// The menu's sounds (SndForcePlayClick): opening, closing; playEscSound's "change" / "click", "cancel", "error".
const CLICK_OPEN: u32 = 1;
const CLICK_CLOSE: u32 = 4;
/// The first event of the Eternal Calm scenes (isEternalCalmScene: this and the six after).
pub const ETERNAL_CALM_FIRST: i32 = 393;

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
#[derive(Debug, Clone, Default)]
pub struct EscInput {
    /// The Esc key went down.
    pub esc_pressed: bool,
    /// The input bits held now and the frame before (the remaster's own word: 0x1000 up, 0x4000 down, 0x8000 left,
    /// 0x2000 right, 0x20 confirm, 0x40 cancel).
    pub held: u32,
    pub held_before: u32,
    /// The left stick: x right, y down (−1..1).
    pub stick: [f32; 2],
    /// The pad buttons held now (their numbers: [`crate::traced_tables::PAD_NAMES`]).
    pub pad_down: Vec<u8>,
    /// The key numbers held now (0–0x7f, the remaster's: [`crate::traced_tables::KEY_NAMES`]).
    pub keys_down: Vec<u8>,
    /// The mouse on the HD screen (1920 × 1080; none off the picture), its button held, the wheel's notches
    /// turned since (each > 0 away from the user).
    pub mouse: Option<[f32; 2]>,
    pub mouse_down: bool,
    pub wheel: Vec<f32>,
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
    /// The video page's "apply?" (6ff490: yes → the movie's onConfirmKey).
    VideoApply,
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
    /// The key numbers held last frame (for the key hook's start).
    held_keys: Vec<u8>,
    /// The display modes (6fedf0: sorted, no two alike; +0xdc), the one in use (+0xd8), the video rows' values as
    /// last kept (+0xa4..).
    modes: Vec<(u32, u32)>,
    mode: usize,
    video_kept: [i32; 12],
    /// The key numbers' names as the menu has them (405af0's table with 6ffc80's LocKit names), the pad buttons'
    /// (405b10's with 702250's).
    key_names: Vec<String>,
    pad_names: Vec<String>,
    /// A key being taken for the keyboard page (7013e0's hook: 701190 each frame).
    key_edit: Option<KeyEdit>,
}

/// The key hook's state: the key pressed (+0xf8: −1 none), the help line said (+0xfc), the keys held when it
/// began (setKeyDown cleared them: they count once let go).
#[derive(Debug, Clone, PartialEq)]
struct KeyEdit {
    page: u32,
    key: i32,
    said: bool,
    cleared: Vec<u8>,
}

/// The key number of Esc.
const ESC_KEY: i32 = 0x40;

impl EscMenu {
    /// FFEscMenu::FFEscMenu: the movie, its pages' texts (`lockit`: the LocKit's lines as read), the settings
    /// words ([`setting`]), the display's modes (width, height) as the system lists them.
    pub fn new(
        movie: Arc<Movie>,
        language_type: u32,
        lockit: Vec<String>,
        settings: Vec<i32>,
        modes: Vec<(u32, u32)>,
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
            held_keys: Vec::new(),
            modes,
            mode: 0,
            video_kept: [0; 12],
            key_names: Vec::new(),
            pad_names: Vec::new(),
            key_edit: None,
        };
        m.key_names = KEY_NAMES.iter().map(|s| (*s).to_owned()).collect();
        m.pad_names = PAD_NAMES.iter().map(|s| (*s).to_owned()).collect();
        m.initialize_main_setting_page();
        m.initialize_video_setting_page();
        m.initialize_audio_setting_page();
        m.initialize_controller_setting_page();
        m.initialize_keyboard_setting_page();
        m.update_special_feature_page();
        m.initialize_parameter_change_page();
        Some(m)
    }

    /// A LocKit line as it is (TODrawCrossBoxXYWHC2FW alone, without 6e9700's line breaks).
    pub fn raw_text(&self, n: usize) -> String {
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
            let key = self.key_name(self.binding(slot));
            let active = active.replacen("$key$", &key, 1);
            self.view.add_special_feature_page_item(k as i32, &title, &active, &tip1, &tip2);
        }
    }

    /// A slot's key number (the settings' bindings; the defaults when the host gave none).
    fn binding(&self, slot: usize) -> i32 {
        self.settings
            .get(setting::BINDINGS + slot)
            .copied()
            .or_else(|| KEY_BINDINGS.get(slot).copied())
            .unwrap_or(0)
    }

    /// 405af0: a key number's name ("" none).
    fn key_name(&self, n: i32) -> String {
        usize::try_from(n).ok().and_then(|n| self.key_names.get(n)).cloned().unwrap_or_default()
    }

    /// 405a90: a key number with a name.
    fn key_valid(&self, n: usize) -> bool {
        self.key_names.get(n).is_some_and(|s| !s.is_empty())
    }

    /// 405b10 / 405ac0: a pad button's name ("" none); a button with a name.
    fn pad_name(&self, n: i32) -> String {
        usize::try_from(n).ok().and_then(|n| self.pad_names.get(n)).cloned().unwrap_or_default()
    }

    fn pad_valid(&self, n: usize) -> bool {
        self.pad_names.get(n).is_some_and(|s| !s.is_empty())
    }

    /// initializeControllerSettingPage (701fa0): first the pad buttons' names from the LocKit (702250), then a
    /// "controllerBindingItem" row a pad slot (c39ebc): its label, the button bound now and the default by name,
    /// the editing text "[ ]".
    fn initialize_controller_setting_page(&mut self) {
        for &(button, line) in &PAD_NAME_LINES {
            let name = self.raw_text(usize::from(line));
            if let Some(slot) = self.pad_names.get_mut(usize::from(button)) {
                *slot = name;
            }
        }
        for (k, &(slot, label)) in ESC_CONTROLLER.iter().enumerate() {
            let label = self.text(usize::from(label));
            let now = self.pad_name(self.binding(slot.into()));
            let default = self.pad_name(KEY_BINDINGS.get(usize::from(slot)).copied().unwrap_or(0));
            self.view.add_controller_page_item(
                crate::flash::escmenu::page::CONTROLLER,
                k as i32,
                "controllerBindingItem",
                &label,
                &now,
                "[ ]",
                &default,
            );
        }
    }

    /// The key number of a name (701680: the first named key equal to it; 0x80 none).
    fn key_of_name(&self, name: &str) -> i32 {
        (0..0x80).find(|&n| self.key_valid(n) && self.key_names[n] == name).map_or(0x80, |n| n as i32)
    }

    /// initializeKeyboardSettingPage (700da0): first the key names from the LocKit (6ffc80), then a
    /// "keyboardBindingItem" row a slot pair (c399ec): its label, the keys bound now and the defaults by name, the
    /// editing text "[ ]".
    fn initialize_keyboard_setting_page(&mut self) {
        for &(key, line) in &KEY_NAME_LINES {
            let name = self.raw_text(usize::from(line));
            if let Some(slot) = self.key_names.get_mut(usize::from(key)) {
                *slot = name;
            }
        }
        for (k, &(a, b, label)) in ESC_KEYBOARD.iter().enumerate() {
            let label = self.text(usize::from(label));
            let now = [self.key_name(self.binding(a.into())), self.key_name(self.binding(b.into()))];
            let default = |s: u8| KEY_BINDINGS.get(usize::from(s)).copied().unwrap_or(0);
            let defaults = [self.key_name(default(a)), self.key_name(default(b))];
            self.view.add_keyboard_page_item(
                crate::flash::escmenu::page::KEYBOARD,
                k as i32,
                "keyboardBindingItem",
                &label,
                [&now[0], &now[1]],
                "[ ]",
                [&defaults[0], &defaults[1]],
            );
        }
    }

    /// 701190, each frame while a key is being taken: the help line (0x277) once; Esc held then let go cancels
    /// (the movie's onCancelKey); another key let go is the one (setKeyBinding with its name, the help line
    /// 0x276, the hook off); else the first named key held is noted.
    /// (On the controller page, 7019b0: the same with the pad's buttons; Esc still the keyboard's.)
    fn key_hook(&mut self, keys_down: &[u8], pad_down: &[u8]) {
        let Some(mut e) = self.key_edit.take() else { return };
        let pad = e.page == crate::flash::escmenu::page::CONTROLLER;
        e.cleared.retain(|k| keys_down.contains(k));
        let esc_down = keys_down.contains(&(ESC_KEY as u8)) && !e.cleared.contains(&(ESC_KEY as u8));
        let down = |n: i32| {
            u8::try_from(n).is_ok_and(|n| {
                if pad { pad_down.contains(&n) } else { keys_down.contains(&n) && !e.cleared.contains(&n) }
            })
        };
        if !e.said {
            let help = self.text(0x277);
            self.view.set_help_text(&help);
            e.said = true;
        }
        if esc_down {
            e.key = ESC_KEY;
        }
        if e.key == ESC_KEY {
            if !esc_down {
                self.view.on_cancel_key();
                return;
            }
        } else {
            if e.key != -1 && !down(e.key) {
                let name = if pad { self.pad_name(e.key) } else { self.key_name(e.key) };
                self.view.set_key_binding(&name);
                let help = self.text(0x276);
                self.view.set_help_text(&help);
                return;
            }
            let valid = |n: usize| if pad { self.pad_valid(n) } else { self.key_valid(n) };
            if let Some(n) = (0..0x80).find(|&n| valid(n) && down(n as i32)) {
                e.key = n as i32;
            }
        }
        self.key_edit = Some(e);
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
        // (The texts' set-up ends with setMouseVisible(1): the movie's cursor, the system's hidden.)
        v.set_mouse_visible(true);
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
        // While a key is being taken the hook has the input (Esc and the menu's keys included).
        let hooked = self.key_edit.is_some();
        if hooked {
            self.key_hook(&input.keys_down, &input.pad_down);
        }
        self.held_keys = input.keys_down.clone();
        if input.esc_pressed && !hooked {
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
        if self.shown && !hooked {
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
        // The mouse, while the movie shows (Iggy's mouse events, before its frame).
        if self.shown {
            if let Some([x, y]) = input.mouse {
                self.view.mouse_move(x, y);
            }
            self.view.mouse_button(input.mouse_down);
            for &d in &input.wheel {
                self.view.mouse_wheel(d);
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
                Some(Pending::VideoApply) if yes => self.view.on_confirm_key(),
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
            // EscMenuOnConfirmKey (6ff1e0): changed values ask first (0x377, yes 0x378, no 0x379; the click), else
            // the movie's onCancelKey (6ff060(0)).
            Call::VideoConfirm(values) => {
                let changed = values.len() != 12 || values.iter().zip(self.video_kept).any(|(a, b)| *a != b);
                if changed {
                    let (title, yes, no) = (self.text(0x377), self.text(0x378), self.text(0x379));
                    self.view.show_popup_with_btn(&title, &yes, &no, false);
                    self.pending = Some(Pending::VideoApply);
                    self.click(1);
                } else {
                    self.view.on_cancel_key();
                }
            }
            // EscMenuAudioSettingRefresh (6ff660): the volumes into their words (then 67a600, the host's).
            Call::SettingRefresh(p, values) if p == crate::flash::escmenu::page::AUDIO => {
                for &(index, _, _, slot, _) in &ESC_AUDIO {
                    if let Some(&v) = values.get(index as usize) {
                        self.set_setting(slot as usize, v);
                    }
                }
            }
            Call::SettingRefresh(_, values) => self.video_setting_refresh(&values),
            // EscMenuStartKeyEditing (7013e0): the key hook on, nothing pressed yet, the keys held forgotten.
            Call::StartKeyEditing(page) => {
                self.key_edit = Some(KeyEdit { page, key: -1, said: false, cleared: self.held_keys.clone() });
            }
            // EscMenuKeyboardSettingRefresh (701680): each row's keys by name into its slots (the second none
            // when empty; a name not found 0x80), then the special features again (their keys' names).
            Call::KeyRefresh(page, values) if page == crate::flash::escmenu::page::KEYBOARD => {
                for (&(a, b, _), v) in ESC_KEYBOARD.iter().zip(&values) {
                    let (first, second) = v.split_once('\n').unwrap_or((v.as_str(), ""));
                    let fa = self.key_of_name(first);
                    let fb = if second.is_empty() { 0 } else { self.key_of_name(second) };
                    self.set_setting(setting::BINDINGS + usize::from(a), fa);
                    self.set_setting(setting::BINDINGS + usize::from(b), fb);
                }
                self.update_special_feature_page();
            }
            // EscMenuControllerSettingRefresh (701e60): each row's button by name into its slot (0x80 none).
            Call::KeyRefresh(_, values) => {
                for (&(slot, _), v) in ESC_CONTROLLER.iter().zip(&values) {
                    let n = (0..0x80)
                        .find(|&n| self.pad_valid(n) && self.pad_names[n] == *v)
                        .map_or(0x80, |n| n as i32);
                    self.set_setting(setting::BINDINGS + usize::from(slot), n);
                }
            }
            // 701470 / 701c50: a row without its key: the one-button pop-up (keyboard 0x301 / 0x302, controller
            // 0x37a / 0x37b).
            Call::KeyIncomplete(page) => {
                let (title, ok) = if page == crate::flash::escmenu::page::CONTROLLER {
                    (self.text(0x37a), self.text(0x37b))
                } else {
                    (self.text(0x301), self.text(0x302))
                };
                self.view.show_popup_with_btn(&title, &ok, "", true);
            }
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

    /// 6ff020: the display modes (6fedf0: sorted by width then height, no two alike; the one in use the
    /// resolution word's) and the video rows (6fcca0), their values kept.
    fn initialize_video_setting_page(&mut self) {
        let mut modes = std::mem::take(&mut self.modes);
        modes.sort();
        modes.dedup();
        let word = self.setting(setting::RESOLUTION);
        if let Some(i) =
            modes.iter().position(|&(w, h)| (word >> 16) as u32 == w && (word as i16) as u32 == h)
        {
            self.mode = i;
        }
        self.modes = modes;
        let t = |m: &EscMenu, n: usize| m.text(n);
        let texts = |m: &EscMenu, lines: &[usize]| lines.iter().map(|&n| t(m, n)).collect::<Vec<_>>();
        let at = |data: &[String], i: i32| {
            data.get(usize::try_from(i).unwrap_or(usize::MAX)).cloned().unwrap_or_default()
        };
        let mut kept = [0; 12];
        // 0: the resolution (a list of "%dx%d").
        if !self.modes.is_empty() {
            let data: Vec<String> = self.modes.iter().map(|(w, h)| format!("{w}x{h}")).collect();
            let value = at(&data, self.mode as i32);
            let label = t(self, 0x231);
            self.view.add_video_page_item(0, "spinnerWithList", &label, &value, &data, -1);
            kept[0] = self.mode as i32;
        }
        // 1: the screen mode.
        let data = texts(self, &[0x235, 0x236, 0x237]);
        let w = self.setting(setting::SCREEN_MODE);
        self.view.add_video_page_item(1, "spinner", &t(self, 0x233), &at(&data, w), &data, -1);
        kept[1] = w;
        // 2: brightness (a bar, default 50).
        let w = self.setting(setting::BRIGHTNESS);
        self.view.add_video_page_item(2, "spinnerWithBar", &t(self, 0x238), &w.to_string(), &[], 0x32);
        kept[2] = w;
        // 3: vsync (off, on).
        let data = texts(self, &[0x23d, 0x23c]);
        let w = self.setting(setting::VSYNC);
        self.view.add_video_page_item(3, "spinner", &t(self, 0x23a), &at(&data, w), &data, -1);
        kept[3] = w;
        // 4: texture quality (low, medium, high: the word's 2, 1, 0).
        let data = texts(self, &[0x24b, 0x24c, 0x24d]);
        let i = [2, 1, 0].get(self.setting(setting::TEXTURE_QUALITY) as usize).copied().unwrap_or(0);
        self.view.add_video_page_item(4, "spinner", &t(self, 0x249), &at(&data, i), &data, 1);
        kept[4] = i;
        // 5: anisotropic filtering (the literal "1x" … "16x").
        let data: Vec<String> = ["1x", "2x", "4x", "8x", "16x"].map(String::from).to_vec();
        let w = self.setting(setting::ANISOTROPY);
        self.view.add_video_page_item(5, "spinner", &t(self, 0x23e), &at(&data, w), &data, 2);
        kept[5] = w;
        // 6: shadows (off, low, medium, high: the word's 0, 3, 2, 1).
        let data = texts(self, &[0x243, 0x246, 0x247, 0x248]);
        let i = [0, 3, 2, 1].get(self.setting(setting::SHADOW) as usize).copied().unwrap_or(0);
        self.view.add_video_page_item(6, "spinner", &t(self, 0x244), &at(&data, i), &data, 1);
        kept[6] = i;
        // 7: MSAA (off, 2x, 4x, 8x: the word's 0, 2, 4, 8).
        let data = texts(self, &[0x250, 0x251, 0x252, 0x253]);
        let w = self.setting(setting::MSAA);
        let i = [0, 2, 4, 8].iter().position(|&s| s == w).map_or(-1, |i| i as i32);
        self.view.add_video_page_item(7, "spinner", &t(self, 0x24e), &at(&data, i), &data, 1);
        kept[7] = i;
        // 8: colour correction (off, on).
        let data = texts(self, &[0x257, 0x256]);
        let w = self.setting(setting::COLOR_CORRECTION);
        self.view.add_video_page_item(8, "spinner", &t(self, 0x254), &at(&data, w), &data, -1);
        kept[8] = w;
        // 9: the post filter (off, FXAA, SMAA low … ultra); its value is not kept (+0xc8 stays as made: 0).
        let data = texts(self, &[0x25a, 0x25b, 0x25c, 0x25d, 0x25e, 0x25f]);
        let w = self.setting(setting::POST_AA);
        self.view.add_video_page_item(9, "spinner", &t(self, 0x258), &at(&data, w), &data, 1);
        // 10: the unsharp mask (off, on).
        let data = texts(self, &[0x263, 0x262]);
        let w = self.setting(setting::UNSHARP);
        self.view.add_video_page_item(10, "spinner", &t(self, 0x260), &at(&data, w), &data, 1);
        kept[10] = w;
        // 11: HDAO (off, low, medium, high).
        let data = texts(self, &[0x266, 0x267, 0x268, 0x269]);
        let w = self.setting(setting::HDAO);
        self.view.add_video_page_item(11, "spinner", &t(self, 0x264), &at(&data, w), &data, 1);
        kept[11] = w;
        self.video_kept = kept;
        // The MSAA / HDAO messages (shown only on Direct3D 10 hardware: feature level below 10.1; Aerugo's
        // Vulkan device takes both together).
        let (msaa, hdao) = (self.text(0x390), self.text(0x38f));
        self.view.video_setting_msaa_hdao_popup_message_init(false, &msaa, &hdao);
    }

    /// EscMenuVideoSettingRefresh → 6ff290: the video rows' values into the settings words (the resolution only
    /// when another mode was chosen; the window set again by the host when its size or mode changes), then
    /// kept.
    fn video_setting_refresh(&mut self, v: &[i32]) {
        let v = |i: usize| v.get(i).copied().unwrap_or(0);
        self.set_setting(setting::SCREEN_MODE, v(1));
        if v(0) != self.mode as i32
            && let Some(&(w, h)) = self.modes.get(v(0) as usize)
        {
            self.set_setting(setting::RESOLUTION, ((w as i32) << 16) | (h as i32 & 0xffff));
            self.mode = v(0) as usize;
        }
        self.set_setting(setting::BRIGHTNESS, v(2));
        self.set_setting(setting::VSYNC, v(3));
        self.set_setting(setting::TEXTURE_QUALITY, [2, 1, 0].get(v(4) as usize).copied().unwrap_or(0));
        self.set_setting(setting::ANISOTROPY, v(5));
        self.set_setting(setting::SHADOW, [0, 3, 2, 1].get(v(6) as usize).copied().unwrap_or(0));
        self.set_setting(setting::MSAA, [0, 2, 4, 8].get(v(7) as usize).copied().unwrap_or(0));
        self.set_setting(setting::COLOR_CORRECTION, v(8));
        self.set_setting(setting::POST_AA, v(9));
        self.set_setting(setting::UNSHARP, v(10));
        self.set_setting(setting::HDAO, v(11));
        for (k, slot) in self.video_kept.iter_mut().enumerate() {
            *slot = v(k);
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
    const RIGHT: u32 = 0x2000;
    const CONFIRM: u32 = 0x20;
    const CANCEL: u32 = 0x40;

    fn press(m: &mut EscMenu, game: &EscGame, bit: u32) {
        let frame = |m: &mut EscMenu, held, held_before| {
            m.frame(EscInput { held, held_before, ..EscInput::default() }, game, 1000.0 / 30.0);
        };
        frame(m, bit, 0);
        frame(m, 0, bit);
    }

    fn open_menu() -> Option<(EscMenu, EscGame)> {
        let inst = aerugo_vfs::install_from_env()?;
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut m = EscMenu::new(
            Movie::new(path, swf),
            1,
            lockit,
            vec![0, 0, 0, 0, 0, 100, 100, 100, 100],
            Vec::new(),
        )
        .unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        for _ in 0..20 {
            m.frame(EscInput::default(), &game, 33.0);
        }
        Some((m, game))
    }

    /// Frames with the mouse at the middle of `path` (its button down or not).
    fn mouse_at(m: &mut EscMenu, game: &EscGame, path: &str, down: bool) {
        let at = m.view.hd_middle(path).unwrap_or_else(|| panic!("no clip {path}"));
        m.frame(EscInput { mouse: Some(at), mouse_down: down, ..EscInput::default() }, game, 33.0);
    }

    fn click_at(m: &mut EscMenu, game: &EscGame, path: &str) {
        mouse_at(m, game, path, false);
        mouse_at(m, game, path, true);
        mouse_at(m, game, path, false);
        for _ in 0..15 {
            mouse_at(m, game, path, false);
        }
    }

    #[test]
    fn the_mouse_moves_the_focus_and_clicks_open_pages() {
        let Some((mut m, game)) = open_menu() else { return };
        assert!(m.view.hides_system_cursor());
        mouse_at(&mut m, &game, "escScreen.homePage.body.systemSetting", false);
        assert_eq!(m.view.focus_state(), (crate::flash::escmenu::page::HOME, 11, false));
        click_at(&mut m, &game, "escScreen.homePage.body.systemSetting");
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::SYSTEM_SETTING);
        click_at(&mut m, &game, "escScreen.sysSettingPage.body.audio");
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::AUDIO);
        // Over a row: the list's focus; a press on its left arrow lowers the bar (its setting's call).
        let rows = "escScreen.audioPage.body.itemList.theitems";
        let ids = m.view.list_state(crate::flash::escmenu::page::AUDIO).unwrap().0;
        let id = ids.get(1).unwrap_or_else(|| panic!("audio rows {ids:?}")).clone();
        mouse_at(&mut m, &game, &format!("{rows}.item_{id}"), false);
        assert_eq!(m.view.list_state(crate::flash::escmenu::page::AUDIO).unwrap().1, Some(id.clone()));
        m.asks.clear();
        click_at(&mut m, &game, &format!("{rows}.item_{id}.leftArrow"));
        assert!(m.asks.iter().any(|a| matches!(a, EscAsk::Setting(..))), "{:?}", m.asks);
        // Over the control bar's Cancel: the bar has the focus; a click goes back.
        mouse_at(&mut m, &game, "escScreen.controlBar.body.cancel", false);
        assert!(m.view.focus_state().2);
        click_at(&mut m, &game, "escScreen.controlBar.body.cancel");
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::SYSTEM_SETTING);
    }

    #[test]
    fn the_focused_button_glows() {
        let Some((m, _)) = open_menu() else { return };
        let mut c = crate::ui2d::Canvas::new();
        m.view.draw(&mut c);
        assert!(!c.pixels.is_empty(), "no filter pictures");
        if let Ok(dir) = std::env::var("AERUGO_FILTER_DUMP") {
            for (k, px) in &c.pixels {
                let mut out = format!(
                    "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                    px.width, px.height
                )
                .into_bytes();
                out.extend_from_slice(&px.rgba);
                std::fs::write(format!("{dir}/{k}.pam"), out).unwrap();
            }
        }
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
        let mut m = EscMenu::new(
            Movie::new(path, swf),
            1,
            lockit,
            vec![0, 0, 0, 0, 0, 100, 100, 100, 100],
            Vec::new(),
        )
        .unwrap();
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
        let mut m = EscMenu::new(
            Movie::new(path, swf),
            1,
            lockit,
            vec![0, 0, 0, 0, 0, 100, 100, 100, 100],
            Vec::new(),
        )
        .unwrap();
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
        let mut m = EscMenu::new(
            Movie::new(path, swf),
            1,
            lockit,
            vec![0, 0, 0, 0, 0, 100, 100, 100, 100],
            Vec::new(),
        )
        .unwrap();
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
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, settings, Vec::new()).unwrap();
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

    #[test]
    fn the_video_page_asks_then_applies() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut settings = vec![0; setting::COUNT];
        settings[setting::RESOLUTION] = 1280 << 16 | 720;
        settings[setting::BRIGHTNESS] = 50;
        let modes = vec![(1920, 1080), (1280, 720), (1280, 720), (2560, 1440)];
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, settings, modes).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        // System setting → Video.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::VIDEO;
        assert_eq!(m.view.focus_state().0, page);
        assert_eq!(m.view.list_state(page).unwrap().0.len(), 12);
        // The resolution: right to 1920x1080; its drop-down: open, down to 2560x1440, confirm closes on it.
        press(&mut m, &game, RIGHT);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        // The screen mode: right (full screen).
        press(&mut m, &game, DOWN);
        press(&mut m, &game, RIGHT);
        // Down past the last row to OK, confirm: the question, Yes.
        for _ in 0..11 {
            press(&mut m, &game, DOWN);
        }
        assert!(m.view.focus_state().2, "the control bar has the focus");
        press(&mut m, &game, CONFIRM);
        m.frame(EscInput::default(), &game, 33.0);
        assert!(m.view.root.child("popupbig").is_some_and(|p| p.visible), "the question shows");
        m.asks.clear();
        press(&mut m, &game, LEFT);
        press(&mut m, &game, CONFIRM);
        m.frame(EscInput::default(), &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        assert!(m.asks.contains(&EscAsk::Setting(setting::RESOLUTION, 2560 << 16 | 1440)), "{:?}", m.asks);
        assert!(m.asks.contains(&EscAsk::Setting(setting::SCREEN_MODE, 1)), "{:?}", m.asks);
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::SYSTEM_SETTING);
    }

    #[test]
    fn a_key_is_taken_and_bound() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut settings = vec![0; setting::COUNT];
        settings[setting::BINDINGS..].copy_from_slice(&KEY_BINDINGS);
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, settings, Vec::new()).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        // System setting → Key bindings → Keyboard.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::KEYBOARD;
        assert_eq!(m.view.focus_state().0, page);
        assert_eq!(m.view.list_state(page).unwrap().0.len(), 22);
        // The first row's second key: editing, Esc cancels it.
        press(&mut m, &game, RIGHT);
        press(&mut m, &game, CONFIRM);
        let keys = |m: &mut EscMenu, k: &[u8]| {
            m.frame(EscInput { keys_down: k.to_vec(), ..EscInput::default() }, &game, 33.0)
        };
        keys(&mut m, &[0x40]);
        keys(&mut m, &[]);
        assert!(!m.view.key_editing_now(page), "Esc stops the editing");
        // Again: G (key 0x22, bound to no row) pressed and let go is taken.
        press(&mut m, &game, CONFIRM);
        keys(&mut m, &[]);
        keys(&mut m, &[0x22]);
        keys(&mut m, &[]);
        assert!(!m.view.key_editing_now(page));
        // Down past the last row to OK: the bindings written.
        for _ in 0..22 {
            press(&mut m, &game, DOWN);
        }
        m.asks.clear();
        press(&mut m, &game, CONFIRM);
        m.frame(EscInput::default(), &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        assert!(m.asks.contains(&EscAsk::Setting(setting::BINDINGS + 0x31, 0x22)), "{:?}", m.asks);
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::KEY_BINDINGS);
    }

    #[test]
    fn a_pad_button_is_taken_and_bound() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = crate::flash::escmenu::PATH;
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
        let lockit: Vec<String> = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English)
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect();
        let mut settings = vec![0; setting::COUNT];
        settings[setting::BINDINGS..].copy_from_slice(&KEY_BINDINGS);
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, settings, Vec::new()).unwrap();
        let game = EscGame { story: 100, event: 0x42, ..EscGame::default() };
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        // System setting → Key bindings → Controller.
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, CONFIRM);
        let page = crate::flash::escmenu::page::CONTROLLER;
        assert_eq!(m.view.focus_state().0, page);
        assert_eq!(m.view.list_state(page).unwrap().0.len(), 14);
        // The first row: editing; LS (button 21, bound to no row) pressed and let go is taken.
        press(&mut m, &game, CONFIRM);
        assert!(m.view.key_editing_now(page));
        let pad = |m: &mut EscMenu, b: &[u8]| {
            m.frame(EscInput { pad_down: b.to_vec(), ..EscInput::default() }, &game, 33.0)
        };
        pad(&mut m, &[21]);
        pad(&mut m, &[]);
        assert!(!m.view.key_editing_now(page));
        for _ in 0..14 {
            press(&mut m, &game, DOWN);
        }
        m.asks.clear();
        press(&mut m, &game, CONFIRM);
        m.frame(EscInput::default(), &game, 33.0);
        m.frame(EscInput::default(), &game, 33.0);
        assert!(m.asks.contains(&EscAsk::Setting(setting::BINDINGS + 0xe, 21)), "{:?}", m.asks);
    }
}
