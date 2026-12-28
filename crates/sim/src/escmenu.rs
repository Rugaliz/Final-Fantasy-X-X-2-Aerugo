//! The Esc menu's game side (FFEscMenu): its texts from the LocKit, opening and closing it with the keyboard's Esc,
//! the keys and stick while it is up, and what its movie asks for (help texts, sounds, the pop-ups' answers, Resume
//! and Quit). The movie itself is [`crate::flash::escmenu`]. Trace: re/spec/escmenu.md.

use std::sync::Arc;

use crate::flash::Movie;
use crate::flash::escmenu::{Call, EscView};
use crate::traced_tables::{
    ESC_CONTROLLER, ESC_HELP, ESC_HELP_KEY_PAGES, ESC_KEYBOARD, ESC_KEYS, ESC_SPECIAL_FEATURES, ESC_STICK,
    KEY_BINDINGS, KEY_NAME_LINES, KEY_NAMES, PAD_NAME_LINES, PAD_NAMES,
};

/// The key and pad bindings: how many slots (a key number each).
pub const BINDING_SLOTS: usize = 81;

/// A text of the settings pages: a LocKit line, or the host's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Words {
    Line(u16),
    Own(String),
}

/// How a setting is changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscKind {
    /// A bar from 0 to 100.
    Bar,
    /// One of these after the other, or from a list that drops down.
    Spinner(Vec<Words>),
    List(Vec<Words>),
}

/// A row of a settings page: the host's name for it, its value (a bar's, else the place among its words) and the one
/// Default gives back (none: Default leaves it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscRow {
    pub id: u16,
    pub label: Words,
    pub help: Words,
    pub kind: EscKind,
    pub value: i32,
    pub default: Option<i32>,
}

/// What the settings pages show. The remaster fills its two from its own tables (6ff770: four volumes; 6fcca0: twelve
/// video rows); Aerugo has more settings and one list of them for its launcher and this menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EscPages {
    pub audio: Vec<EscRow>,
    pub video: Vec<EscRow>,
    /// Aerugo's own page: its button's text and help, its rows.
    pub game_title: String,
    pub game_help: String,
    pub game: Vec<EscRow>,
    pub presets: Option<crate::flash::escmenu::Presets>,
}

/// The help texts' wait (68e560: the text is set five updates later).
const HELP_DELAY: i32 = 5;
/// The frames a closed menu's pages take to be gone at most (their clips end within 12 of the movie's 30 a second, here at
/// the display's rate).
const REST_AFTER: u32 = 600;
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
    /// A setting has a new value (402a00; the row's `id`). A volume is heard at once (the preview's iMusicTempoDirect
    /// 0x42 master, 0x43 music, 0x44 voice, 0x45 sound effects).
    Setting(u16, i32),
    /// A binding slot has a new key.
    Binding(usize, i32),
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
    /// The frames gone by since it closed.
    rest: u32,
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
    /// The bindings (the settings object's words from +0x60 on).
    bindings: Vec<i32>,
    pages: EscPages,
    /// The video rows' values as last kept (+0xa4..).
    video_kept: Vec<i32>,
    /// The key numbers held last frame (for the key hook's start).
    held_keys: Vec<u8>,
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
    /// FFEscMenu::FFEscMenu: the movie, its pages' texts (`lockit`: the LocKit's lines as read), the bindings, the
    /// settings' rows.
    pub fn new(
        movie: Arc<Movie>,
        language_type: u32,
        lockit: Vec<String>,
        bindings: Vec<i32>,
        pages: EscPages,
    ) -> Option<EscMenu> {
        let view = EscView::new(movie, language_type)?;
        let mut m = EscMenu {
            view,
            lockit,
            rest: 0,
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
            bindings,
            pages,
            video_kept: Vec::new(),
            held_keys: Vec::new(),
            key_names: Vec::new(),
            pad_names: Vec::new(),
            key_edit: None,
        };
        m.key_names = KEY_NAMES.iter().map(|s| (*s).to_owned()).collect();
        m.pad_names = PAD_NAMES.iter().map(|s| (*s).to_owned()).collect();
        m.initialize_main_setting_page();
        m.initialize_setting_pages();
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
        self.bindings.get(slot).copied().or_else(|| KEY_BINDINGS.get(slot).copied()).unwrap_or(0)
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
        let system = [t(line::AUDIO), t(line::VIDEO), t(line::KEY_BINDINGS), self.pages.game_title.clone()];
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
        v.set_sys_setting_page([&system[0], &system[1], &system[2], &system[3]]);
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
        // (Closed and come to rest it has nothing to do: its movie's frame is a good part of a weak processor's time.)
        if self.is_up() || input.esc_pressed || !self.asks.is_empty() {
            self.rest = 0;
        } else if self.rest >= REST_AFTER {
            self.held_keys = input.keys_down;
            return;
        } else {
            self.rest += 1;
        }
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
            // The rows that apply at once: the audio page's (its previews 6ff5b0 / 6ff4f0 / 6ff530 / 6ff570: the
            // settings word and the volume now) and Aerugo's own page's.
            Call::Row(p, row, v) => {
                let id = self.rows(p).get(row).map(|r| r.id);
                match id {
                    Some(id) => self.asks.push(EscAsk::Setting(id, v)),
                    None => log::error!("GAP: the Esc menu's page {p} has no row {row}"),
                }
            }
            // 6ff5f0: leaving the audio page (not after a confirm) sets every volume from the settings again
            // (67a600: all 0 when muted); the host hears its settings' volumes every frame already.
            Call::ExitAudioMenu(_) => {}
            // EscMenuOnConfirmKey (6ff1e0): changed values ask first (0x377, yes 0x378, no 0x379; the click), else
            // the movie's onCancelKey (6ff060(0)).
            Call::VideoConfirm(values) => {
                if values != self.video_kept {
                    let (title, yes, no) = (self.text(0x377), self.text(0x378), self.text(0x379));
                    self.view.show_popup_with_btn(&title, &yes, &no, false);
                    self.pending = Some(Pending::VideoApply);
                    self.click(1);
                } else {
                    self.view.on_cancel_key();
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
                    self.set_binding(usize::from(a), fa);
                    self.set_binding(usize::from(b), fb);
                }
                self.update_special_feature_page();
            }
            // EscMenuControllerSettingRefresh (701e60): each row's button by name into its slot (0x80 none).
            Call::KeyRefresh(_, values) => {
                for (&(slot, _), v) in ESC_CONTROLLER.iter().zip(&values) {
                    let n = (0..0x80)
                        .find(|&n| self.pad_valid(n) && self.pad_names[n] == *v)
                        .map_or(0x80, |n| n as i32);
                    self.set_binding(usize::from(slot), n);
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

    /// 402a00: a binding, told to the host.
    fn set_binding(&mut self, slot: usize, key: i32) {
        if self.bindings.len() <= slot {
            self.bindings.resize(slot + 1, 0);
        }
        self.bindings[slot] = key;
        self.asks.push(EscAsk::Binding(slot, key));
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

    /// A settings page's rows.
    fn rows(&self, p: u32) -> &[EscRow] {
        use crate::flash::escmenu::page;
        match p {
            page::AUDIO => &self.pages.audio,
            page::VIDEO => &self.pages.video,
            page::GAME => &self.pages.game,
            _ => &[],
        }
    }

    fn words(&self, w: &Words) -> String {
        match w {
            Words::Line(n) => self.text(usize::from(*n)),
            Words::Own(s) => s.clone(),
        }
    }

    /// The settings as they are now, when they changed outside the menu (the launcher, the game's Config, F11): shown from
    /// the next time it opens.
    pub fn set_settings(&mut self, bindings: &[i32], pages: &EscPages) {
        if self.is_up() {
            return;
        }
        if self.pages != *pages {
            self.pages = pages.clone();
            self.initialize_setting_pages();
        }
        if self.bindings != bindings {
            self.bindings = bindings.to_vec();
            self.initialize_controller_setting_page();
            self.initialize_keyboard_setting_page();
            self.update_special_feature_page();
        }
    }

    /// initializeAudioSettingPage (6ff770) and 6ff020 → 6fcca0: the pages' rows, the video page's values kept.
    fn initialize_setting_pages(&mut self) {
        use crate::flash::escmenu::page;
        for p in [page::AUDIO, page::VIDEO, page::GAME] {
            self.view.clear_page(p);
            for (k, row) in self.rows(p).to_vec().iter().enumerate() {
                let label = self.words(&row.label);
                let default = row.default.unwrap_or(-1);
                let (class, data) = match &row.kind {
                    EscKind::Bar => ("spinnerWithBar", &[][..]),
                    EscKind::Spinner(d) => ("spinner", &d[..]),
                    EscKind::List(d) => ("spinnerWithList", &d[..]),
                };
                let data: Vec<String> = data.iter().map(|w| self.words(w)).collect();
                let value = match &row.kind {
                    EscKind::Bar => row.value.to_string(),
                    _ => {
                        let at = usize::try_from(row.value).unwrap_or(usize::MAX);
                        data.get(at).cloned().unwrap_or_default()
                    }
                };
                self.view.add_setting_row(p, k as i32, class, &label, &value, &data, default);
            }
        }
        self.view.set_presets(self.pages.presets.clone());
        self.video_kept = self.pages.video.iter().map(|r| r.value).collect();
    }

    /// EscMenuVideoSettingRefresh → 6ff290: the video rows' new values told to the host, then kept.
    fn video_setting_refresh(&mut self, values: &[i32]) {
        for (k, &v) in values.iter().enumerate() {
            if self.video_kept.get(k) != Some(&v)
                && let Some(r) = self.pages.video.get(k)
            {
                self.asks.push(EscAsk::Setting(r.id, v));
            }
        }
        self.video_kept = values.to_vec();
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
        // (The settings' rows bring their own; the page below stands for Aerugo's own page's Cancel.)
        use crate::flash::escmenu::page as pages;
        let own = match usize::try_from(item) {
            Ok(k) if item < 100 && page == pages::SYSTEM_SETTING && k == 3 => {
                Some(self.pages.game_help.clone())
            }
            Ok(k) if item < 100 => self.rows(page).get(k).map(|r| self.words(&r.help)),
            _ => None,
        };
        if let Some(help) = own {
            self.help = help;
            self.help_wait = HELP_DELAY;
            return;
        }
        let mut page = if page == pages::GAME { pages::AUDIO as i32 } else { page as i32 };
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

    const MASTER: u16 = 1;

    /// Rows as a host gives them: four volumes (ids 1 to 4), twelve video rows (ids from 10; the first a list of sizes, the
    /// last three under the row of presets, the fourth last), two of the host's own (ids 30 and 31).
    fn pages(master: i32) -> EscPages {
        let row = |id: u16, kind: EscKind, value: i32| EscRow {
            id,
            label: Words::Own(format!("row {id}")),
            help: Words::Own(format!("help {id}")),
            kind,
            value,
            default: Some(0),
        };
        let own = |t: &[&str]| t.iter().map(|s| Words::Own((*s).to_owned())).collect::<Vec<_>>();
        let on_off = || EscKind::Spinner(own(&["Off", "On"]));
        let mut video = vec![
            row(10, EscKind::List(own(&["1280x720", "1920x1080", "2560x1440"])), 0),
            row(11, on_off(), 0),
        ];
        video.extend((12..18).map(|id| row(id, on_off(), 0)));
        video.push(row(18, EscKind::Spinner(own(&["Low", "High", "Custom"])), 0));
        video.extend((19..22).map(|id| row(id, on_off(), 0)));
        EscPages {
            audio: (1..=4).map(|id| row(id, EscKind::Bar, if id == MASTER { master } else { 100 })).collect(),
            video,
            game_title: "Game".into(),
            game_help: "The game".into(),
            game: vec![row(30, on_off(), 0), row(31, EscKind::Spinner(own(&["a", "b", "c"])), 2)],
            presets: Some(crate::flash::escmenu::Presets {
                row: 8,
                sets: vec![(9..12).map(|r| (r, 0)).collect(), (9..12).map(|r| (r, 1)).collect()],
            }),
        }
    }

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
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(100)).unwrap();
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

    /// The rows past the list's edges are not drawn, though rows have clips of their own (the resolution's list).
    #[test]
    fn a_long_list_stays_in_its_box() {
        use crate::flash::escmenu::page;
        let Some((mut m, game)) = open_menu() else { return };
        m.view.show_page(page::VIDEO);
        for _ in 0..20 {
            m.frame(EscInput::default(), &game, 33.0);
        }
        let mut c = crate::ui2d::Canvas::new();
        m.view.draw(&mut c);
        // The control bar (its rule at 948 of 1080) is under the list's box, whose last row ends before 910: between the two no
        // row's text or arrow reaches in from above.
        let low = |v: &crate::ui2d::Vertex| v.pos[1] + 540.0;
        let mut rows = 0;
        for q in c.draws.iter().flat_map(|d| &d.quads) {
            let (top, bottom) =
                q.iter().map(low).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
            let small = bottom - top < 60.0;
            rows += usize::from(small && top > 250.0 && bottom < 920.0);
            assert!(!(small && top < 920.0 && bottom > 920.0), "a piece from {top} to {bottom}");
        }
        assert!(rows > 100, "{rows}");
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
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(100)).unwrap();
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
            EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(100)).unwrap();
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
            EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(100)).unwrap();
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
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(80)).unwrap();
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
        assert!(m.asks.contains(&EscAsk::Setting(MASTER, 79)), "{:?}", m.asks);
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
        let steps = m.asks.iter().filter(|a| matches!(a, EscAsk::Setting(MASTER, _))).count();
        assert!((14..=17).contains(&steps), "{steps} steps: {:?}", m.asks);
        m.frame(EscInput { held: 0, held_before: LEFT, ..EscInput::default() }, &game, 33.0);
        press(&mut m, &game, CANCEL);
        assert_eq!(m.view.focus_state().0, crate::flash::escmenu::page::SYSTEM_SETTING);
    }

    /// The host's own page opens from the system setting's fourth button and applies at once.
    #[test]
    fn the_hosts_own_page_applies_at_once() {
        use crate::flash::escmenu::page;
        let Some((mut m, game)) = open_menu() else { return };
        for _ in 0..3 {
            press(&mut m, &game, DOWN);
            if m.view.focus_state().1 == page::SYSTEM_SETTING as i32 {
                break;
            }
        }
        press(&mut m, &game, CONFIRM);
        for _ in 0..3 {
            press(&mut m, &game, DOWN);
        }
        assert_eq!(m.view.focus_state(), (page::SYSTEM_SETTING, page::GAME as i32, false));
        press(&mut m, &game, CONFIRM);
        assert_eq!(m.view.focus_state().0, page::GAME);
        assert_eq!(m.view.list_state(page::GAME).unwrap().0, ["0", "1"]);
        m.asks.clear();
        press(&mut m, &game, RIGHT);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, RIGHT);
        let set: Vec<_> = m.asks.iter().filter(|a| matches!(a, EscAsk::Setting(..))).collect();
        assert_eq!(set, [&EscAsk::Setting(30, 1), &EscAsk::Setting(31, 0)]);
        press(&mut m, &game, CANCEL);
        assert_eq!(m.view.focus_state().0, page::SYSTEM_SETTING);
        // The control bar's Cancel is past the fourth button.
        for _ in 0..4 {
            press(&mut m, &game, DOWN);
        }
        assert!(m.view.focus_state().2);
    }

    /// The row of presets sets its rows, and shows "none of them" when one is changed.
    #[test]
    fn a_preset_sets_its_rows() {
        use crate::flash::escmenu::page;
        let Some((mut m, game)) = open_menu() else { return };
        m.view.show_page(page::VIDEO);
        for _ in 0..8 {
            press(&mut m, &game, DOWN);
        }
        let values = |m: &EscMenu| m.view.row_values(page::VIDEO)[8..].to_vec();
        press(&mut m, &game, RIGHT);
        assert_eq!(values(&m), [1, 1, 1, 1]);
        // (Past the last preset comes the first, not "none of them".)
        press(&mut m, &game, RIGHT);
        assert_eq!(values(&m), [0, 0, 0, 0]);
        press(&mut m, &game, DOWN);
        press(&mut m, &game, RIGHT);
        assert_eq!(values(&m), [2, 1, 0, 0]);
    }

    /// Settings changed outside the menu show the next time it opens.
    #[test]
    fn settings_changed_elsewhere_are_taken() {
        use crate::flash::escmenu::page;
        let Some((mut m, game)) = open_menu() else { return };
        let mut now = pages(100);
        now.game[1].value = 1;
        m.set_settings(&KEY_BINDINGS, &now);
        assert_eq!(m.view.row_values(page::GAME), [0, 2], "not while it is up");
        m.frame(EscInput { esc_pressed: true, ..EscInput::default() }, &game, 33.0);
        m.set_settings(&KEY_BINDINGS, &now);
        assert_eq!(m.view.row_values(page::GAME), [0, 1]);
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
        let mut m =
            EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(100)).unwrap();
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
        assert!(m.asks.contains(&EscAsk::Setting(10, 2)), "{:?}", m.asks);
        assert!(m.asks.contains(&EscAsk::Setting(11, 1)), "{:?}", m.asks);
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
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(80)).unwrap();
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
        assert!(m.asks.contains(&EscAsk::Binding(0x31, 0x22)), "{:?}", m.asks);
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
        let mut m = EscMenu::new(Movie::new(path, swf), 1, lockit, KEY_BINDINGS.to_vec(), pages(80)).unwrap();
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
        assert!(m.asks.contains(&EscAsk::Binding(0xe, 21)), "{:?}", m.asks);
    }
}
