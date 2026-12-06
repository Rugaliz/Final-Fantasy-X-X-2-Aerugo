//! The Esc menu's movie (flash/escmenu.swf), its ActionScript hand-ported: Main (the pop-ups), EscPage (the pages and
//! their navigation), Button, the pages' frame scripts. What it asks of the game (ExternalInterface.call) comes out
//! as [`Call`]s. Trace: re/spec/escmenu.md.
//!
//! Ported so far: the home page, the system setting page, the key bindings page, the control bar, the sub-title,
//! the help line and the pop-ups. The pages built on lists (special features, change parameters, audio, video,
//! keyboard, controller) show their frame only: their lists are not ported yet (logged).

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::text::{Align, TextField, set_text};
use super::{FrameAction, Movie, Node};
use crate::ui2d::Canvas;

/// The movie's path in the game data (all languages).
pub const PATH: &str = "ffx_data/gamedata/ps3data/flash/escmenu.swf";

/// EscPage's pages (its states; a button's selection is its page · 10 + its place).
pub mod page {
    pub const NONE: u32 = 0;
    pub const HOME: u32 = 1;
    pub const RESUME: u32 = 10;
    pub const SYSTEM_SETTING: u32 = 11;
    pub const SPECIAL_FEATURE: u32 = 12;
    pub const CHANGE_PARAMETER: u32 = 13;
    pub const QUIT: u32 = 14;
    pub const AUDIO: u32 = 110;
    pub const VIDEO: u32 = 111;
    pub const KEY_BINDINGS: u32 = 112;
    pub const KEYBOARD: u32 = 1120;
    pub const CONTROLLER: u32 = 1121;
}

/// The control bar's items in the help texts' terms.
const ITEM_DEFAULT: i32 = 100;
const ITEM_CONFIRM: i32 = 101;
const ITEM_CANCEL: i32 = 102;
/// BitmapTextField's size in this movie (SpecialText…19: fontSize = 19.5, an int).
const FONT_SIZE: f32 = 19.0;
/// updateUpDownKey: the first repeat after 500 ms, then every 70 ms.
const REPEAT_DELAY_MS: f64 = 500.0;
const REPEAT_EVERY_MS: f64 = 70.0;

/// What the movie asks of the game.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Resume,
    Quit,
    /// EscMenuHelpTextRefresh([page, item]).
    HelpTextRefresh(u32, i32),
    /// playEscSound(name): "change", "click", "cancel", "error".
    Sound(&'static str),
    /// EscMenuPopUpConfirmed(yes).
    PopUpConfirmed(bool),
    /// EscMenuOnDefaultKey.
    DefaultKey,
}

/// The buttons EscPage keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Btn {
    Resume,
    SystemSetting,
    SpecialFeature,
    ChangeParameter,
    Quit,
    Audio,
    Video,
    KeyBinding,
    Keyboard,
    Controller,
    DefaultSetting,
    Confirm,
    Cancel,
    Yes,
    No,
}

const BUTTONS: [Btn; 15] = [
    Btn::Resume,
    Btn::SystemSetting,
    Btn::SpecialFeature,
    Btn::ChangeParameter,
    Btn::Quit,
    Btn::Audio,
    Btn::Video,
    Btn::KeyBinding,
    Btn::Keyboard,
    Btn::Controller,
    Btn::DefaultSetting,
    Btn::Confirm,
    Btn::Cancel,
    Btn::Yes,
    Btn::No,
];

impl Btn {
    fn path(self) -> &'static str {
        match self {
            Btn::Resume => "escScreen.homePage.body.resume",
            Btn::SystemSetting => "escScreen.homePage.body.systemSetting",
            Btn::SpecialFeature => "escScreen.homePage.body.specialFeature",
            Btn::ChangeParameter => "escScreen.homePage.body.changeParameter",
            Btn::Quit => "escScreen.homePage.body.quit",
            Btn::Audio => "escScreen.sysSettingPage.body.audio",
            Btn::Video => "escScreen.sysSettingPage.body.video",
            Btn::KeyBinding => "escScreen.sysSettingPage.body.keyBinding",
            Btn::Keyboard => "escScreen.keyBindingPage.body.keyboard",
            Btn::Controller => "escScreen.keyBindingPage.body.controller",
            Btn::DefaultSetting => "escScreen.controlBar.body.defaultSetting",
            Btn::Confirm => "escScreen.controlBar.body.confirm",
            Btn::Cancel => "escScreen.controlBar.body.cancel",
            Btn::Yes => "popupbig.yesBtn",
            Btn::No => "popupbig.noBtn",
        }
    }

    /// The text field's alignment (escButton's SpecialTextLeft19, escButtonShort's SpecialTextCenter19).
    fn align(self) -> Align {
        match self {
            Btn::DefaultSetting | Btn::Confirm | Btn::Cancel | Btn::Yes | Btn::No => Align::Center,
            _ => Align::Left,
        }
    }

    /// The button a selection names (focusCurrentSelection's cases).
    fn of_selection(s: i32) -> Option<Btn> {
        Some(match s as u32 {
            page::RESUME => Btn::Resume,
            page::SYSTEM_SETTING => Btn::SystemSetting,
            page::SPECIAL_FEATURE => Btn::SpecialFeature,
            page::CHANGE_PARAMETER => Btn::ChangeParameter,
            page::QUIT => Btn::Quit,
            page::AUDIO => Btn::Audio,
            page::VIDEO => Btn::Video,
            page::KEY_BINDINGS => Btn::KeyBinding,
            page::KEYBOARD => Btn::Keyboard,
            page::CONTROLLER => Btn::Controller,
            _ => return None,
        })
    }
}

/// Button's state (its clip's label: "_" + state + phase).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ButtonState {
    focused: bool,
    disabled: bool,
    selected: bool,
}

impl ButtonState {
    fn label(self) -> &'static str {
        match (self.selected, self.disabled) {
            (false, false) => "_Up",
            (true, false) => "_SelectedUp",
            // (A disabled selection shows "Over": getPhaseLabel.)
            (true, true) => "_DisabledOver",
            (false, true) => "_DisabledUp",
        }
    }
}

/// The list pages, not ported yet.
fn has_list(p: u32) -> bool {
    matches!(
        p,
        page::SPECIAL_FEATURE
            | page::CHANGE_PARAMETER
            | page::AUDIO
            | page::VIDEO
            | page::KEYBOARD
            | page::CONTROLLER
    )
}

/// A page's clip.
fn page_clip(p: u32) -> Option<&'static str> {
    Some(match p {
        page::HOME => "escScreen.homePage",
        page::SYSTEM_SETTING => "escScreen.sysSettingPage",
        page::SPECIAL_FEATURE => "escScreen.specialFeaturePage",
        page::CHANGE_PARAMETER => "escScreen.changeParaPage",
        page::AUDIO => "escScreen.audioPage",
        page::VIDEO => "escScreen.videoPage",
        page::KEY_BINDINGS => "escScreen.keyBindingPage",
        page::KEYBOARD => "escScreen.keyboardPage",
        page::CONTROLLER => "escScreen.controllerPage",
        _ => return None,
    })
}

const CONTROL_BAR: &str = "escScreen.controlBar";
const SUB_TITLE: &str = "escScreen.subTitleMC";

/// The frame scripts of the movie's timeline classes (Menus_X_fla.*).
fn scripts(movie: &Movie, n: &mut Node) {
    let is = |class: &str| movie.class(class).is_some() && n.character == movie.class(class);
    let twelve = [
        "Menus_X_fla.homePage_42",
        "Menus_X_fla.sysSettingPage_37",
        "Menus_X_fla.keyBindingPage_23",
        "Menus_X_fla.controlBar_9",
        "Menus_X_fla.subTitleMC_39",
    ];
    if twelve.iter().any(|c| is(c)) {
        // Shown at frame 7 (stop), hidden at 12 (stop, invisible).
        n.actions = vec![(6, FrameAction::Stop), (11, FrameAction::StopHidden)];
    } else if is("Menus_X_fla.escButtonMC_26") || is("Menus_X_fla.escButtonShortMC_12") {
        n.actions = super::button_actions();
    }
    if n.frame == 0 && n.actions.iter().any(|(f, _)| *f == 0) {
        n.goto(movie, 0, n.playing);
    }
    for c in &mut n.children {
        scripts(movie, c);
    }
}

/// The Esc menu's movie and what its scripts keep.
#[derive(Debug, Clone)]
pub struct EscView {
    movie: Arc<Movie>,
    /// Main (theScreen).
    pub root: Node,
    suffix: &'static str,
    state: u32,
    current_selection: i32,
    control_bar_selected: bool,
    buttons: Vec<ButtonState>,
    /// setSubTitle: the system setting's, special features', change parameters' and key bindings' titles.
    titles: [String; 4],
    sub_title: String,
    last_call: i32,
    need_band_sound: bool,
    /// The held direction (updateUpDownKey: "prev" / "next") and its clocks (ms).
    pressed: Option<bool>,
    clock_ms: f64,
    delay_from: f64,
    updated_at: f64,
    /// The list pages' gaps said once.
    gaps: Vec<u32>,
    /// What the movie asked of the game since last taken.
    pub calls: Vec<Call>,
}

impl EscView {
    /// Main() and EscPage.onLoaded; `language_type` picks the glyphs (Environment.SetLanguage).
    pub fn new(movie: Arc<Movie>, language_type: u32) -> Option<EscView> {
        let mut screen = None;
        for f in &movie.swf.root.frames {
            for op in f {
                if let aerugo_formats::swf::DisplayOp::Place(p) = op
                    && let Some(id) = p.character
                {
                    let mut n = Node::new(&movie, id);
                    n.matrix = p.matrix.unwrap_or(Matrix::IDENTITY);
                    n.name = p.name.clone().unwrap_or_default();
                    screen = Some(n);
                }
            }
        }
        let mut root = screen?;
        scripts(&movie, &mut root);
        let mut v = EscView {
            movie,
            root,
            suffix: super::opening::font_suffix(language_type),
            state: page::HOME,
            current_selection: 0,
            control_bar_selected: false,
            buttons: vec![ButtonState::default(); BUTTONS.len()],
            titles: Default::default(),
            sub_title: String::new(),
            last_call: 0,
            need_band_sound: false,
            pressed: None,
            clock_ms: 0.0,
            delay_from: 0.0,
            updated_at: 0.0,
            gaps: Vec::new(),
            calls: Vec::new(),
        };
        // Main(): the mouse, the screen and the pop-ups hidden.
        for name in ["mouse", "escScreen", "popupsmall", "popupbig"] {
            if let Some(n) = v.root.child_mut(name) {
                n.visible = false;
            }
        }
        // EscPage.onLoaded: every page, the sub-title and the control bar hidden.
        for p in [
            page::HOME,
            page::SYSTEM_SETTING,
            page::SPECIAL_FEATURE,
            page::CHANGE_PARAMETER,
            page::AUDIO,
            page::VIDEO,
            page::KEY_BINDINGS,
            page::KEYBOARD,
            page::CONTROLLER,
        ] {
            if let Some(n) = page_clip(p).and_then(|c| v.root.path_mut(c)) {
                n.visible = false;
            }
        }
        for c in [SUB_TITLE, CONTROL_BAR] {
            if let Some(n) = v.root.path_mut(c) {
                n.visible = false;
            }
        }
        v.set_field(&format!("{SUB_TITLE}.body.title.textField"), Align::Left, 560.0, false, "");
        Some(v)
    }

    fn movie(&self) -> Arc<Movie> {
        self.movie.clone()
    }

    fn field(&self, align: Align, width: f32, need_scroll: bool) -> TextField {
        TextField {
            align,
            font_size: FONT_SIZE,
            width,
            need_scroll,
            suffix: self.suffix,
            lone_glyph_centred: true,
            whole_measures: false,
        }
    }

    /// A BitmapTextField's text (its frame's width unless given).
    fn set_field(&mut self, path: &str, align: Align, width: f32, need_scroll: bool, text: &str) {
        let m = self.movie();
        let f = self.field(align, width, need_scroll);
        match self.root.path_mut(path) {
            Some(n) => set_text(&m, n, &f, text),
            None => log::error!("GAP: the Esc menu has no text field {path}"),
        }
    }

    fn button(&self, b: Btn) -> ButtonState {
        self.buttons[b as usize]
    }

    fn button_visible(&self, b: Btn) -> bool {
        self.root.path(b.path()).is_some_and(|n| n.visible)
    }

    fn set_button_visible(&mut self, b: Btn, on: bool) {
        if let Some(n) = self.root.path_mut(b.path()) {
            n.visible = on;
        }
    }

    /// Button.realize: its clip to the state's label.
    fn realize(&mut self, b: Btn) {
        let m = self.movie();
        let label = self.button(b).label();
        if let Some(clip) = self.root.path_mut(b.path()).and_then(|n| n.child_mut("theButton")) {
            clip.goto_label(&m, label, true);
        }
    }

    /// Button.setText.
    fn set_button_text(&mut self, b: Btn, text: &str) {
        let path = format!("{}.textfield.textField", b.path());
        self.set_field(&path, b.align(), 560.0, false, text);
        self.realize(b);
    }

    fn focus(&mut self, b: Btn) {
        let s = &mut self.buttons[b as usize];
        s.focused = true;
        s.selected = true;
        self.realize(b);
    }

    fn unfocus(&mut self, b: Btn) {
        let s = &mut self.buttons[b as usize];
        s.focused = false;
        s.selected = false;
        self.realize(b);
    }

    fn set_disabled(&mut self, b: Btn, disabled: bool) {
        let s = &mut self.buttons[b as usize];
        s.disabled = disabled;
        s.selected = false;
        self.realize(b);
    }

    fn play(&mut self, path: &str, label: &str) {
        let m = self.movie();
        if let Some(n) = self.root.path_mut(path) {
            n.goto_label(&m, label, true);
        }
    }

    fn show_clip(&mut self, path: &str) {
        if let Some(n) = self.root.path_mut(path) {
            n.visible = true;
        }
        self.play(path, "_show");
    }

    // ---- What the game calls (ExternalInterface.addCallback). ----

    pub fn set_help_text(&mut self, text: &str) {
        self.set_field("escScreen.textInform.textField", Align::Left, 1045.0, true, text);
    }

    pub fn set_home_page(&mut self, texts: [&str; 5]) {
        for (b, t) in [Btn::Resume, Btn::SystemSetting, Btn::SpecialFeature, Btn::ChangeParameter, Btn::Quit]
            .into_iter()
            .zip(texts)
        {
            self.set_button_text(b, t);
        }
    }

    pub fn set_sys_setting_page(&mut self, texts: [&str; 3]) {
        for (b, t) in [Btn::Audio, Btn::Video, Btn::KeyBinding].into_iter().zip(texts) {
            self.set_button_text(b, t);
        }
    }

    pub fn set_key_binding_page(&mut self, keyboard: &str, controller: &str) {
        self.set_button_text(Btn::Keyboard, keyboard);
        self.set_button_text(Btn::Controller, controller);
    }

    pub fn set_control_bar(&mut self, default: &str, confirm: &str, cancel: &str) {
        self.set_button_text(Btn::DefaultSetting, default);
        self.set_button_text(Btn::Confirm, confirm);
        self.set_button_text(Btn::Cancel, cancel);
    }

    pub fn set_sub_title(&mut self, titles: [&str; 4]) {
        self.titles = titles.map(str::to_owned);
    }

    pub fn set_enable_change_para(&mut self, on: bool) {
        self.set_disabled(Btn::ChangeParameter, !on);
    }

    pub fn set_enable_special_feature(&mut self, on: bool) {
        self.set_disabled(Btn::SpecialFeature, !on);
    }

    pub fn set_enable_key_bindings(&mut self, on: bool) {
        self.set_disabled(Btn::KeyBinding, !on);
    }

    /// Main.showEscMenu.
    pub fn show_esc_menu(&mut self) {
        if let Some(n) = self.root.child_mut("escScreen") {
            n.visible = true;
        }
        self.show_page(page::HOME);
    }

    /// EscPage.onEscClose (the game closes the menu).
    pub fn on_esc_close(&mut self) {
        self.key_up();
        self.hide_popup_with_btn();
        self.on_cancel_key();
        self.show_page(page::NONE);
        if let Some(n) = self.root.path_mut(CONTROL_BAR) {
            n.visible = false;
        }
        for b in [Btn::DefaultSetting, Btn::Confirm, Btn::Cancel] {
            self.set_button_visible(b, false);
        }
    }

    /// The page, the selection and whether the control bar has the focus (for tests and logs).
    pub fn focus_state(&self) -> (u32, i32, bool) {
        (self.state, self.current_selection, self.control_bar_selected)
    }

    /// Whether the screen shows (Main's escScreen).
    pub fn shown(&self) -> bool {
        self.root.child("escScreen").is_some_and(|n| n.visible)
    }

    // ---- EscPage. ----

    fn play_sound(&mut self, name: &'static str) {
        if std::mem::take(&mut self.need_band_sound) {
            return;
        }
        self.calls.push(Call::Sound(name));
    }

    fn call_text_refresh(&mut self, page: u32, item: i32) {
        let key = page as i32 * 10 + item;
        if self.last_call != key {
            self.calls.push(Call::HelpTextRefresh(page, item));
            self.last_call = key;
            self.play_sound("change");
        }
    }

    fn list_gap(&mut self, p: u32) {
        if !self.gaps.contains(&p) {
            self.gaps.push(p);
            log::error!(
                "GAP: the Esc menu's page {p} shows without its list (List / Spinner not ported yet)"
            );
        }
    }

    /// The page's list, while it has one (currentList).
    fn current_list(&self) -> Option<u32> {
        has_list(self.state).then_some(self.state)
    }

    pub fn show_page(&mut self, to: u32) {
        if to != page::HOME && to > self.state {
            self.play_sound("click");
        }
        self.need_band_sound = true;
        match self.state {
            page::HOME => {
                if to != page::QUIT {
                    self.play("escScreen.homePage", "_hide");
                }
            }
            s => {
                if let Some(c) = page_clip(s) {
                    self.play(c, "_hide");
                    self.play(CONTROL_BAR, "_hide");
                }
            }
        }
        match to {
            page::NONE | page::RESUME => {
                self.play("escScreen.homePage", "_hide");
                self.calls.push(Call::Resume);
                return;
            }
            page::QUIT => {
                self.calls.push(Call::Quit);
                return;
            }
            page::HOME => self.show_clip("escScreen.homePage"),
            p => {
                if let Some(c) = page_clip(p) {
                    self.show_clip(c);
                    if let Some(n) = self.root.path_mut(CONTROL_BAR) {
                        n.visible = true;
                    }
                    self.play(CONTROL_BAR, "_show");
                    let (default, confirm) = match p {
                        page::AUDIO => (true, false),
                        page::VIDEO | page::KEYBOARD | page::CONTROLLER => (true, true),
                        _ => (false, false),
                    };
                    self.set_button_visible(Btn::DefaultSetting, default);
                    self.set_button_visible(Btn::Confirm, confirm);
                    self.set_button_visible(Btn::Cancel, true);
                }
            }
        }
        for b in [Btn::DefaultSetting, Btn::Confirm, Btn::Cancel] {
            self.unfocus(b);
        }
        self.control_bar_selected = false;
        self.current_selection = to as i32 * 10;
        self.realize_sub_title(to);
        self.state = to;
        self.focus_current_selection();
    }

    fn realize_sub_title(&mut self, to: u32) {
        let before = self.sub_title.clone();
        let title = match to {
            page::HOME => String::new(),
            page::SYSTEM_SETTING | page::AUDIO | page::VIDEO => self.titles[0].clone(),
            page::SPECIAL_FEATURE => self.titles[1].clone(),
            page::CHANGE_PARAMETER => self.titles[2].clone(),
            page::KEY_BINDINGS | page::KEYBOARD | page::CONTROLLER => self.titles[3].clone(),
            _ => before.clone(),
        };
        if title != before {
            self.set_field(&format!("{SUB_TITLE}.body.title.textField"), Align::Left, 560.0, false, &title);
            self.sub_title = title.clone();
        }
        if has_list(to) {
            // (currentList.onReceiveFocus, setFocus("0"), each item's onRefresh.)
            self.list_gap(to);
        }
        if to != page::HOME && before != title {
            if let Some(n) = self.root.path_mut(SUB_TITLE) {
                n.visible = true;
            }
            self.play(SUB_TITLE, "_show");
        } else if to == page::HOME && !before.is_empty() {
            self.play(SUB_TITLE, "_hide");
        }
    }

    pub fn key_up(&mut self) {
        self.pressed = None;
    }

    /// prevItem / nextItem: the direction held, its first step at once, then updateUpDownKey each frame.
    pub fn prev_item(&mut self) {
        self.hold(false);
    }

    pub fn next_item(&mut self) {
        self.hold(true);
    }

    fn hold(&mut self, next: bool) {
        if self.pressed.is_none() {
            self.pressed = Some(next);
            self.delay_from = self.clock_ms;
            // (_upDownUpdateTimer = 0: getTimer() counts from the app's start, so the first step is never held
            // back.)
            self.updated_at = f64::NEG_INFINITY;
            self.update_up_down(false);
        }
    }

    fn update_up_down(&mut self, repeat: bool) {
        if repeat && self.clock_ms - self.delay_from < REPEAT_DELAY_MS {
            return;
        }
        if self.clock_ms - self.updated_at < REPEAT_EVERY_MS {
            return;
        }
        match self.pressed {
            Some(false) => self.on_prev_item(),
            Some(true) => self.on_next_item(),
            None => {}
        }
        self.updated_at = self.clock_ms;
    }

    fn on_next_item(&mut self) {
        if self.check_popup_show() {
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            self.list_gap(p);
        } else if !self.control_bar_selected {
            self.current_selection += 1;
            if self.current_selection == page::SPECIAL_FEATURE as i32
                && self.button(Btn::SpecialFeature).disabled
            {
                self.current_selection += 1;
            }
            if self.current_selection == page::CHANGE_PARAMETER as i32
                && self.button(Btn::ChangeParameter).disabled
            {
                self.current_selection += 1;
            }
            if self.current_selection == page::KEY_BINDINGS as i32 && self.button(Btn::KeyBinding).disabled {
                self.current_selection += 1;
            }
            self.focus_current_selection();
        }
    }

    fn on_prev_item(&mut self) {
        if self.check_popup_show() {
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            self.list_gap(p);
        } else if self.control_bar_selected {
            self.control_bar_selected = false;
            for b in [Btn::Confirm, Btn::Cancel, Btn::DefaultSetting] {
                self.unfocus(b);
            }
            match self.current_list() {
                Some(p) => self.list_gap(p),
                None => {
                    self.current_selection -= 1;
                    if self.current_selection == page::KEY_BINDINGS as i32
                        && self.button(Btn::KeyBinding).disabled
                    {
                        self.current_selection -= 1;
                    }
                    self.focus_current_selection();
                }
            }
        } else {
            self.current_selection -= 1;
            if self.current_selection == page::CHANGE_PARAMETER as i32
                && self.button(Btn::ChangeParameter).disabled
            {
                self.current_selection -= 1;
            }
            if self.current_selection == page::SPECIAL_FEATURE as i32
                && self.button(Btn::SpecialFeature).disabled
            {
                self.current_selection -= 1;
            }
            self.focus_current_selection();
        }
    }

    /// leftItem / rightItem: the control bar's buttons left and right (a list's spinners are not ported).
    pub fn left_item(&mut self) {
        self.side_item(false);
    }

    pub fn right_item(&mut self) {
        self.side_item(true);
    }

    fn side_item(&mut self, right: bool) {
        if self.change_selected_btn() {
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            self.list_gap(p);
            return;
        }
        if !self.control_bar_selected {
            return;
        }
        let (d, c, x) = (
            self.button_visible(Btn::DefaultSetting),
            self.button_visible(Btn::Confirm),
            self.button_visible(Btn::Cancel),
        );
        let focused = |v: &EscView, b: Btn| v.button(b).focused;
        // The bar's order left to right: Default, OK, Cancel; it wraps.
        let order: Vec<(Btn, i32)> =
            [(Btn::DefaultSetting, ITEM_DEFAULT, d), (Btn::Confirm, ITEM_CONFIRM, c)]
                .into_iter()
                .chain([(Btn::Cancel, ITEM_CANCEL, x)])
                .filter(|e| e.2)
                .map(|(b, i, _)| (b, i))
                .collect();
        // (None focused: the help for item 0.)
        let Some(at) = order.iter().position(|&(b, _)| focused(self, b)) else {
            self.call_text_refresh(self.state, 0);
            return;
        };
        let to = if right { (at + 1) % order.len() } else { (at + order.len() - 1) % order.len() };
        let index = if to == at {
            order[at].1
        } else {
            self.unfocus(order[at].0);
            self.focus(order[to].0);
            order[to].1
        };
        self.call_text_refresh(self.state, index);
    }

    pub fn on_cancel_key(&mut self) {
        if self.cancel_popup_show() {
            return;
        }
        self.play_sound("cancel");
        self.on_return();
    }

    fn on_return(&mut self) {
        if self.state == page::AUDIO {
            self.list_gap(page::AUDIO);
        }
        self.show_page(self.state / 10);
    }

    pub fn confirm_select(&mut self) {
        if self.confirm_popup_select() {
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            self.list_gap(p);
        } else if self.control_bar_selected {
            if self.button_visible(Btn::Confirm) && self.button(Btn::Confirm).focused {
                self.unfocus(Btn::Confirm);
                self.list_gap(self.state);
            } else if self.button_visible(Btn::Cancel) && self.button(Btn::Cancel).focused {
                self.unfocus(Btn::Cancel);
                self.on_cancel_key();
            } else if self.button_visible(Btn::DefaultSetting) && self.button(Btn::DefaultSetting).focused {
                self.play_sound("click");
                self.calls.push(Call::DefaultKey);
            }
        } else if BUTTONS[..10].iter().any(|&b| self.button(b).focused) {
            self.show_page(self.current_selection as u32);
        }
    }

    fn focus_current_selection(&mut self) {
        for b in &BUTTONS[..10] {
            self.unfocus(*b);
        }
        self.unfocus(Btn::Cancel);
        match self.state {
            page::HOME => {
                if self.current_selection < 10 {
                    self.current_selection = 14;
                } else if self.current_selection > 14 {
                    self.current_selection = 10;
                }
            }
            page::SYSTEM_SETTING => self.current_selection = self.current_selection.clamp(110, 113),
            page::KEY_BINDINGS => self.current_selection = self.current_selection.clamp(1120, 1122),
            _ => {}
        }
        match Btn::of_selection(self.current_selection) {
            Some(b) => self.focus(b),
            None if matches!(self.current_selection, 113 | 1122) => {
                self.control_bar_selected = true;
                self.focus(Btn::Cancel);
            }
            None => {}
        }
        let item = if matches!(self.current_selection, 113 | 1122) {
            ITEM_CANCEL
        } else {
            self.current_selection - self.state as i32 * 10
        };
        self.call_text_refresh(self.state, item);
    }

    // ---- Main's pop-ups. ----

    fn popup_shown(&self, name: &str) -> bool {
        self.root.child(name).is_some_and(|n| n.visible)
    }

    fn set_popup_visible(&mut self, name: &str, on: bool) {
        if let Some(n) = self.root.child_mut(name) {
            n.visible = on;
        }
    }

    pub fn hide_popup_with_btn(&mut self) {
        self.set_popup_visible("popupbig", false);
    }

    pub fn hide_popup_std(&mut self) {
        self.set_popup_visible("popupsmall", false);
    }

    /// Main.showPopUpWithBtn(title, yes, no, mouse off, one button).
    pub fn show_popup_with_btn(&mut self, title: &str, yes: &str, no: &str, one_button: bool) {
        let m = self.movie();
        self.set_popup_visible("popupbig", true);
        self.set_field("popupbig.title.textField", Align::Center, 460.0, false, title);
        self.set_button_text(Btn::Yes, yes);
        self.set_button_text(Btn::No, no);
        if let Some(n) = self.root.path_mut("popupbig.mouseEnable") {
            n.visible = false;
        }
        if !one_button {
            if let Some(n) = self.root.path_mut(Btn::Yes.path()) {
                n.set_x(-210.0);
            }
            if let Some(n) = self.root.path_mut(Btn::No.path()) {
                n.set_x(20.0);
                n.visible = true;
            }
            self.unfocus(Btn::Yes);
            self.focus(Btn::No);
        } else {
            if let Some(n) = self.root.path_mut(Btn::Yes.path()) {
                n.set_x(-110.0);
            }
            self.focus(Btn::Yes);
            self.unfocus(Btn::No);
            self.set_button_visible(Btn::No, false);
        }
        let Some(p) = self.root.child_mut("popupbig") else { return };
        let title_h = p.child("title").map_or(0.0, |t| t.height(&m));
        let h = title_h.max(50.0);
        let bg_h = (h + 90.0) * 1.15;
        if let Some(bg) = p.child_mut("bg") {
            bg.set_height(&m, bg_h);
            bg.set_y(-bg_h / 2.0 / 1.15);
        }
        let button_y = bg_h / 2.0 / 1.15 - 60.0;
        for name in ["yesBtn", "noBtn"] {
            if let Some(b) = p.child_mut(name) {
                b.set_y(button_y);
            }
        }
        if let Some(t) = p.child_mut("title") {
            t.set_y(-title_h / 2.0 / 1.15 - 32.0);
        }
    }

    /// Main.showPopUpStd(text).
    pub fn show_popup_std(&mut self, text: &str) {
        let m = self.movie();
        self.set_popup_visible("popupsmall", true);
        self.set_field("popupsmall.title.textField", Align::Center, 800.0, false, text);
        let Some(p) = self.root.child_mut("popupsmall") else { return };
        let text_w = p.path("title.textField.textRoot").map_or(0.0, |r| r.width(&m));
        let title_h = p.child("title").map_or(0.0, |t| t.height(&m));
        let h = title_h.max(50.0);
        if let Some(bg) = p.child_mut("bg") {
            bg.set_height(&m, h + 50.0);
            bg.set_y(-(h + 50.0) / 2.0);
            bg.set_width(&m, text_w + 50.0);
            bg.set_x(-(text_w + 50.0) / 2.0);
        }
        if let Some(t) = p.child_mut("title") {
            t.set_y(-title_h / 2.0 - 15.0);
        }
    }

    fn change_selected_btn(&mut self) -> bool {
        if self.popup_shown("popupsmall") {
            self.hide_popup_std();
            return true;
        }
        if self.popup_shown("popupbig") {
            self.calls.push(Call::Sound("change"));
            if self.button(Btn::No).focused {
                self.unfocus(Btn::No);
                self.focus(Btn::Yes);
            } else {
                self.focus(Btn::No);
                self.unfocus(Btn::Yes);
            }
            return true;
        }
        false
    }

    fn confirm_popup_select(&mut self) -> bool {
        if self.popup_shown("popupsmall") {
            self.hide_popup_std();
            return true;
        }
        if self.popup_shown("popupbig") {
            let yes = !self.button(Btn::No).focused;
            self.hide_popup_with_btn();
            self.calls.push(Call::Sound(if yes { "click" } else { "cancel" }));
            self.calls.push(Call::PopUpConfirmed(yes));
            return true;
        }
        false
    }

    fn check_popup_show(&mut self) -> bool {
        if self.popup_shown("popupsmall") {
            self.hide_popup_std();
            return true;
        }
        self.popup_shown("popupbig")
    }

    fn cancel_popup_show(&mut self) -> bool {
        if self.popup_shown("popupsmall") {
            self.hide_popup_std();
            return true;
        }
        if self.popup_shown("popupbig") {
            self.hide_popup_with_btn();
            self.calls.push(Call::Sound("cancel"));
            self.calls.push(Call::PopUpConfirmed(false));
            return true;
        }
        false
    }

    /// A frame of the movie, `ms` milliseconds on (its clips, and the held direction's repeats).
    pub fn advance(&mut self, ms: f64) {
        self.clock_ms += ms;
        if self.pressed.is_some() {
            self.update_up_down(true);
        }
        let m = self.movie();
        self.root.advance(&m);
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.root.draw(&self.movie, canvas, &Matrix::IDENTITY, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}
