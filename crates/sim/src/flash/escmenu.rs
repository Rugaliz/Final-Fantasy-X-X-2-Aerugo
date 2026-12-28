//! The Esc menu's movie (flash/escmenu.swf), its ActionScript hand-ported: Main (the pop-ups), EscPage (the pages and
//! their navigation), Button, the pages' frame scripts. What it asks of the game (ExternalInterface.call) comes out
//! as [`Call`]s. Trace: re/spec/escmenu.md.
//!
//! Ported so far: the home page, the system setting page, the key bindings page, the control bar, the sub-title,
//! the help line, the pop-ups, the special features' and the change parameters' lists (components.List:
//! [`super::list`]). The other list pages (audio, video, keyboard, controller) show their frame only (logged).

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::list::{ListBox, Paddings, Parts};

mod keys;
mod mouse;
mod spin;
use super::text::{Align, TextField, set_text};
use super::{ButtonVars, FrameAction, Movie, Node, Phase};
use crate::ui2d::Canvas;
use keys::KeyRow;
pub use spin::Presets;
use spin::{SpinRow, video_looks};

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
    /// Aerugo's own page of the settings that are neither sound nor picture.
    pub const GAME: u32 = 113;
    pub const KEYBOARD: u32 = 1120;
    pub const CONTROLLER: u32 = 1121;
}

/// The control bar's Cancel as the selection past a page's last button.
const PAST_SYSTEM_SETTING: i32 = 114;
const PAST_KEY_BINDINGS: i32 = 1122;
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
    /// EscMenuButtonClick([page, row]): a list row's button clicked.
    ButtonClick(u32, i32),
    /// A row of a page that applies at once has a new value (SpinnerWithBar's callBackFunc, and Aerugo's spinner rows
    /// there): the page, the row, the value.
    Row(u32, usize, i32),
    /// ExitAudioMenu(how): 1 after a confirm, else 0.
    ExitAudioMenu(i32),
    /// EscMenuOnConfirmKey(the video rows' values): OK on the video page.
    VideoConfirm(Vec<i32>),
    /// EscMenuAudioSettingRefresh / EscMenuVideoSettingRefresh(the rows' values) after onConfirmKey.
    SettingRefresh(u32, Vec<i32>),
    /// EscMenuStartKeyEditing (the keyboard page) / EscMenuStartControllerEditing.
    StartKeyEditing(u32),
    /// EscMenuKeyboardSettingRefresh / EscMenuControllerSettingRefresh(the rows' "first\nsecond").
    KeyRefresh(u32, Vec<String>),
    /// EscMenuKeyboardSettingIncomplete / EscMenuControllerSettingIncomplete: a row without its first key.
    KeyIncomplete(u32),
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
    Game,
    Keyboard,
    Controller,
    DefaultSetting,
    Confirm,
    Cancel,
    Yes,
    No,
}

/// How many of [`BUTTONS`] open pages, and with the control bar's.
const PAGE_BUTTONS: usize = 11;
const SCREEN_BUTTONS: usize = 14;
const BUTTONS: [Btn; 16] = [
    Btn::Resume,
    Btn::SystemSetting,
    Btn::SpecialFeature,
    Btn::ChangeParameter,
    Btn::Quit,
    Btn::Audio,
    Btn::Video,
    Btn::KeyBinding,
    Btn::Game,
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
            Btn::Game => "escScreen.sysSettingPage.body.game",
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
            page::GAME => Btn::Game,
            page::KEYBOARD => Btn::Keyboard,
            page::CONTROLLER => Btn::Controller,
            _ => return None,
        })
    }
}

/// Button.realize: its clip to its state's label ("_" + state + phase).
fn realize_button(m: &Movie, b: &mut Node) {
    let label = b.button.label();
    if let Some(clip) = b.child_mut("theButton") {
        clip.goto_label(m, &label, true);
    }
}

/// Button.onReceiveFocus (select: the phase kept) / onLoseFocus (deselect: the phase back to up).
fn focus_button(m: &Movie, b: &mut Node, on: bool) {
    b.button.focused = on;
    b.button.selected = on;
    if !on {
        b.button.phase = Phase::Up;
    }
    realize_button(m, b);
}

/// The pages built on lists (realizeSubTitle's currentList).
fn has_list(p: u32) -> bool {
    matches!(
        p,
        page::SPECIAL_FEATURE
            | page::CHANGE_PARAMETER
            | page::AUDIO
            | page::VIDEO
            | page::GAME
            | page::KEYBOARD
            | page::CONTROLLER
    )
}

/// The lists ported (EscPage.onLoaded: their boxes' heights; List's mask height padding 0 in this movie).
const LISTS: [(u32, &str, f32, Parts); 7] = [
    (page::SPECIAL_FEATURE, "escScreen.specialFeaturePage.body.itemList", 400.0, Parts::LIST),
    (page::CHANGE_PARAMETER, "escScreen.changeParaPage.body.itemList", 400.0, Parts::LIST),
    (page::AUDIO, "escScreen.audioPage.body.itemList", 360.0, Parts::LIST),
    (page::VIDEO, "escScreen.videoPage.body.itemList", 360.0, Parts::LIST),
    (page::GAME, "escScreen.gamePage.body.itemList", 360.0, Parts::LIST),
    (page::KEYBOARD, "escScreen.keyboardPage.body.keylist", 302.0, KEY_LIST),
    (page::CONTROLLER, "escScreen.controllerPage.body.keylist", 302.0, KEY_LIST),
];
/// KeyBindingList's parts.
const KEY_LIST: Parts = Parts { items: "thelistitems", mask: "thelistmask", list_box: "thelistframe" };

/// The pages of key binding rows (their focus is the rows' own: [`keys`]).
fn key_page(p: u32) -> bool {
    matches!(p, page::KEYBOARD | page::CONTROLLER)
}

/// The pages whose rows apply as they change (the video page's wait for its OK).
fn live_page(p: u32) -> bool {
    matches!(p, page::AUDIO | page::GAME)
}

/// SpinnerWithBar: its range, the hold's first repeat.
const BAR_MAX: i32 = 100;
const BAR_REPEAT_AFTER_MS: f64 = 500.0;

/// A SpinnerWithBar row (initValue, the value shown, initDefault).
#[derive(Debug, Clone, PartialEq)]
struct BarRow {
    page: u32,
    id: String,
    init_value: i32,
    value: i32,
    default: i32,
}

/// A bar's arrow held (SpinnerWithBar._currentTarget with its delay timer): the row, up or down, since (ms).
#[derive(Debug, Clone, PartialEq)]
struct BarHold {
    page: u32,
    id: String,
    increase: bool,
    since: f64,
}
const LIST_PADDINGS: Paddings = Paddings::with_mask_height(0.0);

/// SpecialFeatureItem: its tips' width and size, its background with no tip, its height past its click area.
const FEATURE_TIP_WIDTH: f32 = 570.0;
const FEATURE_TIP_SIZE: f32 = 16.0;
const FEATURE_BG_ONE_LINE: f32 = 32.0;
const FEATURE_EXTRA_HEIGHT: f32 = 32.0;

/// SpinnerButton.getHeight.
const SPINNER_BUTTON_HEIGHT: f32 = 40.0;

/// A list row's focus as it shows: SpecialFeatureItem's background; SpinnerButton's highlight and its button
/// (Button.onReceiveFocus: focused and selected, "_SelectedUp"; onLoseFocus: "_Up").
fn row_looks(p: u32) -> fn(&Movie, &mut Node, bool) {
    match p {
        page::SPECIAL_FEATURE => |_, n, on| {
            if let Some(bg) = n.child_mut("bg") {
                bg.visible = on;
            }
        },
        page::AUDIO | page::VIDEO | page::GAME => video_looks,
        page::CHANGE_PARAMETER => |m, n, on| {
            if let Some(h) = n.child_mut("selectionHighlightMC") {
                h.visible = on;
            }
            if let Some(b) = n.child_mut("displayButton") {
                focus_button(m, b, on);
            }
        },
        _ => |_, _, _| {},
    }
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
        page::GAME => "escScreen.gamePage",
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
    let lists = [
        "Menus_X_fla.specialFeaturePage_35",
        "Menus_X_fla.changeParaPage_33",
        "Menus_X_fla.audioPage_31",
        "Menus_X_fla.videoPage_28",
        "Menus_X_fla.keyboardPage_21",
        "Menus_X_fla.controllerPage_15",
    ];
    if twelve.iter().any(|c| is(c)) {
        // Shown at frame 7 (stop), hidden at 12 (stop, invisible); the mouse on it only while it stands.
        n.actions = vec![
            (0, FrameAction::MouseEnabled(false)),
            (6, FrameAction::Stop),
            (6, FrameAction::MouseEnabled(true)),
            (7, FrameAction::MouseEnabled(false)),
            (11, FrameAction::StopHidden),
        ];
    } else if lists.iter().any(|c| is(c)) {
        // The list pages: shown at frame 5 (stop), hidden at 8 (stop, invisible).
        n.actions = vec![
            (0, FrameAction::MouseEnabled(false)),
            (4, FrameAction::Stop),
            (4, FrameAction::MouseEnabled(true)),
            (5, FrameAction::MouseEnabled(false)),
            (7, FrameAction::StopHidden),
        ];
    } else if is("Menus_X_fla.escButtonMC_26") || is("Menus_X_fla.escButtonShortMC_12") {
        n.actions = super::button_actions();
    }
    if n.frame == 0 && n.actions.iter().any(|(f, _)| *f == 0) {
        n.goto(movie, 0, n.playing);
    }
    mouse_flags(movie, n);
    for c in &mut n.children {
        scripts(movie, c);
    }
}

/// The mouse settings the classes' constructors and onLoaded make (mouseEnabled / mouseChildren off): Button its
/// text and clip; the rows their labels and values (and the key rows their highlights); Scrollbar its thumb.
fn mouse_flags(movie: &Movie, n: &mut Node) {
    let class = n.character.and_then(|id| movie.class_name(id)).unwrap_or("");
    let mut off = |path: &str, enabled: bool| {
        if let Some(c) = n.path_mut(path) {
            c.mouse_children = false;
            if !enabled {
                c.mouse_enabled = false;
            }
        }
    };
    match class {
        "escButton" | "escButtonShort" | "listButton" | "ArrowButtonL" | "ArrowButtonR"
        | "scrollBarDownArrow" | "scrollbarUpArrow" | "escBindingButton" => {
            off("textfield", false);
            off("theButton", false);
        }
        "spinnerListItem" => off("displayValue", true),
        "spinner" | "spinnerWithList" => {
            off("displayLabel", true);
            off("displayValue", true);
        }
        "spinnerWithBar" => {
            off("displayLabel", false);
            off("displayValue", false);
        }
        "spinnerButton" => off("displayLabel", true),
        "specialFeatureItem" => {
            for p in ["title.textField", "howToActive.textField", "tip1.textField", "tip2.textField"] {
                off(p, false);
            }
        }
        "keyboardBindingItem" | "controllerBindingItem" => {
            off("displayLabel", false);
            off("selectionHighlightMC", false);
        }
        "ScrollBar" => off("theThumb", false),
        // Main(): the cursor clip; EscPage.onLoaded: the help line, the sub-title, the pages' own sub-titles.
        "mainscreen" => {
            if let Some(c) = n.child_mut("mouse") {
                c.mouse_enabled = false;
            }
        }
        "EscScreen" => {
            off("textInform", true);
            off("subTitleMC", false);
            for p in [
                "videoPage.body.subTitle",
                "keyboardPage.body.subTitle",
                "keyboardPage.body.subTitle2",
                "keyboardPage.body.subTitle3",
                "controllerPage.body.subTitle",
                "controllerPage.body.subTitle2",
            ] {
                off(p, false);
            }
        }
        _ => {}
    }
}

/// Aerugo's own page and the button that opens it, which the movie has not: the audio page's clip and the key bindings
/// button again, the button as far below that one as it is below the one before.
fn add_game_page(root: &mut Node) {
    if let Some(body) = root.path_mut("escScreen.sysSettingPage.body")
        && let (Some(above), Some(last)) = (body.child("video"), body.child("keyBinding"))
    {
        let mut b = last.clone();
        b.name = "game".to_owned();
        b.matrix.ty += last.matrix.ty - above.matrix.ty;
        b.matrix.tx += last.matrix.tx - above.matrix.tx;
        body.add_child(b);
    }
    if let Some(screen) = root.child_mut("escScreen")
        && let Some(like) = screen.child("audioPage")
    {
        let mut p = like.clone();
        p.name = "gamePage".to_owned();
        screen.add_child(p);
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
    /// The pages' lists and the one the keys move in (currentList, by its page).
    lists: Vec<(u32, ListBox)>,
    current: Option<u32>,
    /// The bar rows, the arrow held on one, the row the left / right keys hold (_focusTarget).
    bars: Vec<BarRow>,
    bar_hold: Option<BarHold>,
    focus_target: Option<(u32, String)>,
    /// The spinner rows, the drop-down that is the current list (its row), the video page's presets, the calls made the
    /// next frame (nextFrameCall).
    spins: Vec<SpinRow>,
    /// The key binding rows.
    keys: Vec<KeyRow>,
    drop_current: Option<(u32, String)>,
    presets: Option<Presets>,
    next_frame: Vec<Call>,
    /// The mouse ([`mouse`]).
    mouse: mouse::Mouse,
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
        add_game_page(&mut root);
        let mut v = EscView {
            movie,
            root,
            suffix: super::opening::font_suffix(language_type),
            state: page::HOME,
            current_selection: 0,
            control_bar_selected: false,
            titles: Default::default(),
            sub_title: String::new(),
            last_call: 0,
            need_band_sound: false,
            pressed: None,
            clock_ms: 0.0,
            delay_from: 0.0,
            updated_at: 0.0,
            gaps: Vec::new(),
            lists: Vec::new(),
            current: None,
            bars: Vec::new(),
            bar_hold: None,
            focus_target: None,
            spins: Vec::new(),
            keys: Vec::new(),
            drop_current: None,
            presets: None,
            next_frame: Vec::new(),
            mouse: mouse::Mouse::default(),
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
            page::GAME,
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
        // The lists: their boxes, masks and scroll bars, then focused (onReceiveFocus with nothing selected).
        let m = v.movie();
        for (p, path, h, parts) in LISTS {
            let mut l = ListBox::set_up(&mut v.root, &m, path, h, LIST_PADDINGS, parts);
            l.receive_focus(&mut v.root, &m, &row_looks(p));
            v.lists.push((p, l));
        }
        Some(v)
    }

    /// `f` on page `p`'s list (none for a page without one).
    fn with_list<T>(&mut self, p: u32, f: impl FnOnce(&mut ListBox, &mut Node, &Movie) -> T) -> Option<T> {
        let m = self.movie();
        let k = self.lists.iter().position(|e| e.0 == p)?;
        let mut l = std::mem::take(&mut self.lists[k].1);
        let out = f(&mut l, &mut self.root, &m);
        self.lists[k].1 = l;
        Some(out)
    }

    fn list(&self, p: u32) -> Option<&ListBox> {
        self.lists.iter().find(|e| e.0 == p).map(|e| &e.1)
    }

    /// A text holder's BitmapTextField (the holder's class sets its size and alignment: SpecialTextLeft15 16,
    /// SpecialTextLeft19 19.5 → 19, SpecialTextCenter19 19 centred), its width its frame's unless given, its
    /// size unless given; the text's height (textHeight: its glyphs' bounds).
    fn set_holder_text(&self, holder: &mut Node, text: &str, width: Option<f32>, size: Option<f32>) -> f32 {
        let m = self.movie();
        let class = |c: &str| m.class(c).is_some() && holder.character == m.class(c);
        let (class_size, align) = if class("Menus_X_fla.SpecialTextLeft15_1236") {
            (16.0, Align::Left)
        } else if class("Menus_X_fla.SpecialTextCenter19_14") {
            (FONT_SIZE, Align::Center)
        } else {
            (FONT_SIZE, Align::Left)
        };
        let Some(field) = holder.child_mut("textField") else {
            log::error!("GAP: the Esc menu's text holder {} has no textField", holder.name);
            return 0.0;
        };
        let frame_w = field.child("textFrame").map_or(560.0, |t| t.width(&m));
        let mut f = self.field(align, width.unwrap_or(frame_w), false);
        f.font_size = size.unwrap_or(class_size);
        set_text(&m, field, &f, text);
        field.child("textRoot").map_or(0.0, |r| r.height(&m))
    }

    /// addChangeParaPageItem(index, class, label, button text): a row of the class (the game's: "spinnerButton";
    /// SpinnerButton.onLoaded: its label, its button's text, the highlight hidden).
    pub fn add_change_para_page_item(&mut self, index: i32, class: &str, label: &str, value: &str) {
        let m = self.movie();
        let Some(mut row) = Node::of_class(&m, class) else {
            log::error!("GAP: the Esc menu's movie has no {class}");
            return;
        };
        scripts(&m, &mut row);
        if let Some(h) = row.child_mut("selectionHighlightMC") {
            h.visible = false;
        }
        if let Some(h) = row.child_mut("displayLabel") {
            self.set_holder_text(h, label, None, None);
        }
        let button = self.field(Align::Center, 560.0, false);
        if let Some(t) = row.path_mut("displayButton.textfield.textField") {
            set_text(&m, t, &button, value);
        }
        row_looks(page::CHANGE_PARAMETER)(&m, &mut row, false);
        self.with_list(page::CHANGE_PARAMETER, |l, root, m| {
            l.add(root, m, &index.to_string(), row, SPINNER_BUTTON_HEIGHT, false);
        });
    }
    /// A SpinnerWithBar row on page `p`.
    #[allow(clippy::too_many_arguments)]
    fn add_bar_row(&mut self, p: u32, index: i32, class: &str, label: &str, value: &str, default: i32) {
        let m = self.movie();
        let Some(mut row) = Node::of_class(&m, class) else {
            log::error!("GAP: the Esc menu's movie has no {class}");
            return;
        };
        scripts(&m, &mut row);
        if let Some(h) = row.child_mut("selectionHighlightMC") {
            h.visible = false;
        }
        if let Some(h) = row.child_mut("displayLabel") {
            self.set_holder_text(h, label, None, None);
        }
        let id = index.to_string();
        let v = value.parse().unwrap_or(0);
        self.bars.retain(|b| !(b.page == p && b.id == id));
        self.bars.push(BarRow { page: p, id: id.clone(), init_value: v, value: v, default });
        self.show_bar_value(&mut row, value, v);
        self.with_list(p, |l, root, m| l.add(root, m, &id, row, SPINNER_BUTTON_HEIGHT, false));
    }

    /// A bar row's value shown: its text, its bar (Bar.setValue: frame value + 1).
    fn show_bar_value(&self, row: &mut Node, text: &str, v: i32) {
        let m = self.movie();
        if let Some(h) = row.child_mut("displayValue") {
            self.set_holder_text(h, text, None, None);
        }
        if let Some(b) = row.child_mut("barItem") {
            b.goto(&m, v.max(0) as usize, false);
        }
    }

    /// SpinnerWithBar.setValue: its call when the value changes, then the value shown.
    fn bar_set_value(&mut self, p: u32, id: &str, v: i32) {
        let Some(k) = self.bars.iter().position(|b| b.page == p && b.id == id) else { return };
        if live_page(p) && self.bars[k].value != v {
            self.calls.push(Call::Row(p, id.parse().unwrap_or(0), v));
        }
        self.bars[k].value = v;
        let Some(row) = self.lists.iter().position(|e| e.0 == p).and_then(|i| {
            let r = self.lists[i].1.rows.iter().position(|r| r.id == id)?;
            Some((i, r))
        }) else {
            return;
        };
        let l = std::mem::take(&mut self.lists[row.0].1);
        if let Some(mut node) = l.row_node(&mut self.root, row.1).map(|n| {
            let name = n.name.clone();
            std::mem::replace(n, Node::empty(&name))
        }) {
            self.show_bar_value(&mut node, &v.to_string(), v);
            if let Some(n) = l.row_node(&mut self.root, row.1) {
                *n = node;
            }
        }
        self.lists[row.0].1 = l;
    }

    /// SpinnerWithBar.updateKeyDown: one step up or down within 0..100.
    fn bar_step(&mut self, h: &BarHold) {
        let Some(v) = self.bars.iter().find(|b| b.page == h.page && b.id == h.id).map(|b| b.value) else {
            return;
        };
        if h.increase && v < BAR_MAX {
            self.bar_set_value(h.page, &h.id, v + 1);
        } else if !h.increase && v > 0 {
            self.bar_set_value(h.page, &h.id, v - 1);
        }
    }

    /// The rows' onRefresh (a bar row shows its initValue again; the others do nothing).
    fn refresh_rows(&mut self, p: u32) {
        let rows: Vec<(String, i32)> =
            self.bars.iter().filter(|b| b.page == p).map(|b| (b.id.clone(), b.init_value)).collect();
        for (id, v) in rows {
            self.bar_set_value(p, &id, v);
        }
        self.refresh_spins(p);
        self.refresh_keys(p);
    }

    /// The rows' onConfirm (a bar or spinner row keeps its value as its initValue).
    fn confirm_rows(&mut self, p: u32) {
        for b in self.bars.iter_mut().filter(|b| b.page == p) {
            b.init_value = b.value;
        }
        self.confirm_spins(p);
        self.confirm_keys(p);
    }

    /// onDefaultKey (the game's answer to the Default pop-up): the audio or video list's rows to their defaults
    /// (setAsDefault: a default other than −1); Default focused again when the bar has the focus.
    pub fn on_default_key(&mut self) {
        if matches!(self.state, page::AUDIO | page::VIDEO | page::GAME) {
            self.current = Some(self.state);
        }
        if let Some(p) = self.current {
            let rows: Vec<(String, i32)> = self
                .bars
                .iter()
                .filter(|b| b.page == p && b.default != -1)
                .map(|b| (b.id.clone(), b.default))
                .collect();
            for (id, v) in rows {
                self.bar_set_value(p, &id, v);
            }
            self.default_spins(p);
            self.default_keys(p);
        }
        if self.control_bar_selected {
            self.focus(Btn::DefaultSetting);
            self.unfocus(Btn::Cancel);
            self.unfocus(Btn::Confirm);
        }
    }

    /// addSpecialFeaturePageItem(index, title, how to switch it on, tip, second tip line) → a
    /// "specialFeatureItem" row (SpecialFeatureItem.onLoaded: its texts, its background sized to them, the key
    /// text centred on it, the background hidden until the row is focused).
    pub fn add_special_feature_page_item(
        &mut self,
        index: i32,
        title: &str,
        active: &str,
        tip1: &str,
        tip2: &str,
    ) {
        let m = self.movie();
        let Some(mut row) = Node::of_class(&m, "specialFeatureItem") else {
            log::error!("GAP: the Esc menu's movie has no specialFeatureItem");
            return;
        };
        scripts(&m, &mut row);
        let mut put = |name: &str, text: &str, width: Option<f32>, size: Option<f32>| {
            row.child_mut(name).map_or(0.0, |h| self.set_holder_text(h, text, width, size))
        };
        put("title", title, None, None);
        put("howToActive", active, None, None);
        let tip1_h = put("tip1", tip1, Some(FEATURE_TIP_WIDTH), Some(FEATURE_TIP_SIZE));
        let tip2_h = put("tip2", tip2, Some(FEATURE_TIP_WIDTH), Some(FEATURE_TIP_SIZE));
        let y = |row: &Node, n: &str| row.child(n).map_or(0.0, Node::y);
        let bg_h = if tip1.is_empty() {
            for n in ["tip1", "tip2"] {
                if let Some(t) = row.path_mut(&format!("{n}.textField")) {
                    t.visible = false;
                }
            }
            FEATURE_BG_ONE_LINE
        } else if tip2.is_empty() {
            if let Some(t) = row.path_mut("tip2.textField") {
                t.visible = false;
            }
            y(&row, "tip1") + tip1_h + 4.0
        } else {
            let t2 = y(&row, "tip1") + tip1_h;
            if let Some(t) = row.child_mut("tip2") {
                t.set_y(t2);
            }
            t2 + tip2_h + 4.0
        };
        let active_h = row.child("howToActive").map_or(0.0, |n| n.height(&m));
        let (bg_h, active_y) = if active_h - 15.0 > bg_h {
            (active_h - 15.0, (active_h - 15.0 - active_h + 15.0) / 2.0)
        } else {
            (bg_h, (bg_h - active_h) / 2.0)
        };
        if let Some(bg) = row.child_mut("bg") {
            bg.set_height(&m, bg_h);
            bg.visible = false;
        }
        if let Some(n) = row.child_mut("howToActive") {
            n.set_y(active_y);
        }
        if let Some(n) = row.child_mut("clickArea") {
            n.set_height(&m, bg_h);
        }
        let height = row.child("clickArea").map_or(bg_h, |n| n.height(&m)) + FEATURE_EXTRA_HEIGHT;
        self.with_list(page::SPECIAL_FEATURE, |l, root, m| {
            l.add(root, m, &index.to_string(), row, height, false);
        });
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

    fn button(&self, b: Btn) -> ButtonVars {
        self.root.path(b.path()).map(|n| n.button).unwrap_or_default()
    }

    fn button_visible(&self, b: Btn) -> bool {
        self.root.path(b.path()).is_some_and(|n| n.visible)
    }

    fn set_button_visible(&mut self, b: Btn, on: bool) {
        if let Some(n) = self.root.path_mut(b.path()) {
            n.visible = on;
        }
    }

    /// Button.realize.
    fn realize(&mut self, b: Btn) {
        let m = self.movie();
        if let Some(n) = self.root.path_mut(b.path()) {
            realize_button(&m, n);
        }
    }

    /// Button.setText.
    fn set_button_text(&mut self, b: Btn, text: &str) {
        let path = format!("{}.textfield.textField", b.path());
        self.set_field(&path, b.align(), 560.0, false, text);
        self.realize(b);
    }

    fn focus(&mut self, b: Btn) {
        let m = self.movie();
        if let Some(n) = self.root.path_mut(b.path()) {
            focus_button(&m, n, true);
        }
    }

    fn unfocus(&mut self, b: Btn) {
        let m = self.movie();
        if let Some(n) = self.root.path_mut(b.path()) {
            focus_button(&m, n, false);
        }
    }

    /// disable / enable (the state only; the phase kept).
    fn set_disabled(&mut self, b: Btn, disabled: bool) {
        let m = self.movie();
        if let Some(n) = self.root.path_mut(b.path()) {
            n.button.disabled = disabled;
            n.button.selected = false;
            realize_button(&m, n);
        }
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

    pub fn set_sys_setting_page(&mut self, texts: [&str; 4]) {
        for (b, t) in [Btn::Audio, Btn::Video, Btn::KeyBinding, Btn::Game].into_iter().zip(texts) {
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

    /// A page's list: its rows' ids and the focused one (for tests and logs).
    pub fn list_state(&self, p: u32) -> Option<(Vec<String>, Option<String>)> {
        let l = &self.lists.iter().find(|e| e.0 == p)?.1;
        Some((l.rows.iter().map(|r| r.id.clone()).collect(), l.focus_id().map(str::to_owned)))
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
                "GAP: the Esc menu's page {p} was asked for a list it has none of (LISTS does not set one up)"
            );
        }
    }

    /// The list the keys move in (currentList).
    fn current_list(&self) -> Option<u32> {
        self.current
    }

    /// currentList.onReceiveFocus, then its next / previous row: whether the focus moved; none for a page without a
    /// list (said once).
    fn list_step(&mut self, p: u32, next: bool) -> Option<bool> {
        let looks = row_looks(p);
        let moved = self.with_list(p, |l, root, m| {
            l.receive_focus(root, m, &looks);
            l.step(root, m, next, &looks)
        });
        if moved.is_none() {
            self.list_gap(p);
        }
        moved
    }

    /// What left, right (`confirm` false) and confirm do on a list's row: a special feature's row nothing (it
    /// is no spinner or button); confirm on a SpinnerButton's row clicks its button (OnChildMouseEvent of
    /// displayButton, mouse up: the click sound, EscMenuButtonClick([page, row])); the other lists' rows are not
    /// ported yet.
    fn list_row_action(&mut self, p: u32, confirm: bool) {
        match p {
            page::SPECIAL_FEATURE => {}
            page::CHANGE_PARAMETER => {
                if confirm && self.list(p).is_some_and(|l| l.focused) {
                    let item = self.list_focus_item(p);
                    self.play_sound("click");
                    self.calls.push(Call::ButtonClick(self.state, item));
                }
            }
            page::AUDIO | page::VIDEO | page::GAME | page::KEYBOARD | page::CONTROLLER => {}
            _ => self.list_gap(p),
        }
    }

    /// leftItem / rightItem on a bar row: the arrow held (onDecrease / onIncrease: one step now, then every
    /// frame after 500 ms), the row kept as the key's target and the list let go until the key comes up
    /// (keyUpCallBack), the click.
    fn bar_arrow(&mut self, p: u32, increase: bool) {
        if !self.list(p).is_some_and(|l| l.focused) {
            return;
        }
        let Some(id) = self.list(p).and_then(|l| l.focus_id()).map(str::to_owned) else { return };
        let hold = BarHold { page: p, id: id.clone(), increase, since: self.clock_ms };
        self.bar_step(&hold);
        self.bar_hold = Some(hold);
        self.focus_target = Some((p, id));
        self.current = None;
        self.play_sound("click");
    }

    /// The focused row's id as a number (getFocus().getId().split("_")[1]).
    fn list_focus_item(&self, p: u32) -> i32 {
        self.lists
            .iter()
            .find(|e| e.0 == p)
            .and_then(|e| e.1.focus_id())
            .and_then(|id| id.parse().ok())
            .unwrap_or(0)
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
                        page::AUDIO | page::GAME => (true, false),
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
            page::SYSTEM_SETTING | page::AUDIO | page::VIDEO | page::GAME => self.titles[0].clone(),
            page::SPECIAL_FEATURE => self.titles[1].clone(),
            page::CHANGE_PARAMETER => self.titles[2].clone(),
            page::KEY_BINDINGS | page::KEYBOARD | page::CONTROLLER => self.titles[3].clone(),
            _ => before.clone(),
        };
        if title != before {
            self.set_field(&format!("{SUB_TITLE}.body.title.textField"), Align::Left, 560.0, false, &title);
            self.sub_title = title.clone();
        }
        // currentList: the page's list (none on the others); focused, its row 0 focused again, each row's
        // onRefresh (a special feature row's does nothing).
        self.current = has_list(to).then_some(to);
        if has_list(to) {
            let looks = row_looks(to);
            let ported = self.with_list(to, |l, root, m| {
                l.receive_focus(root, m, &looks);
                l.set_focus(root, m, "0", true, &looks);
            });
            if ported.is_none() {
                self.list_gap(to);
            }
            self.refresh_rows(to);
            if key_page(to)
                && let Some(k) = self.focused_key(to)
            {
                self.key_receive(k);
            }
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
        if self.pressed.take().is_some() {
            self.set_current_list_mouse(true);
        }
        // The bar row the left / right key held: its keyUp (the hold ends, keyUpCallBack: its list current
        // again).
        if let Some((p, _)) = self.focus_target.take()
            && self.bar_hold.take().is_some()
        {
            self.current = Some(p);
        }
    }

    /// prevItem / nextItem: the direction held, its first step at once, then updateUpDownKey each frame.
    pub fn prev_item(&mut self) {
        self.hold(false);
    }

    pub fn next_item(&mut self) {
        self.hold(true);
    }

    /// currentList.mouseEnabled (off while a direction is held).
    fn set_current_list_mouse(&mut self, on: bool) {
        let path = match self.drop_row() {
            Some(k) => self.spins[k].drop_down.as_ref().map(|l| l.path.clone()),
            None => self.current.and_then(|p| self.list(p)).map(|l| l.path.clone()),
        };
        if let Some(n) = path.and_then(|p| self.root.path_mut(&p)) {
            n.mouse_enabled = on;
        }
    }

    fn hold(&mut self, next: bool) {
        if self.pressed.is_none() {
            self.pressed = Some(next);
            self.set_current_list_mouse(false);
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
        if matches!(self.state, page::HOME | page::SYSTEM_SETTING | page::KEY_BINDINGS) {
            self.current = None;
            self.drop_current = None;
        }
        // An open drop-down (a SpinnerList): its next row, the "change" sound; at its end nothing.
        if let Some(k) = self.drop_row().filter(|_| !self.control_bar_selected) {
            if self.drop_step(k, true) {
                self.play_sound("change");
            }
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            let step = if key_page(p) { self.key_list_step(p, true) } else { self.list_step(p, true) };
            match step {
                Some(true) => {
                    let item = self.list_focus_item(p);
                    self.call_text_refresh(self.state, item);
                }
                Some(false) => {
                    // Past the last row: the control bar (OK when shown, else Cancel).
                    let looks = row_looks(p);
                    self.with_list(p, |l, root, m| l.lose_focus(root, m, &looks));
                    if key_page(p)
                        && let Some(k) = self.focused_key(p)
                    {
                        self.key_lose(k);
                    }
                    self.control_bar_selected = true;
                    let item = if self.button_visible(Btn::Confirm) {
                        self.focus(Btn::Confirm);
                        ITEM_CONFIRM
                    } else {
                        self.focus(Btn::Cancel);
                        ITEM_CANCEL
                    };
                    self.call_text_refresh(self.state, item);
                }
                None => {}
            }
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
        if matches!(self.state, page::HOME | page::SYSTEM_SETTING | page::KEY_BINDINGS) {
            self.current = None;
            self.drop_current = None;
        }
        if let Some(k) = self.drop_row().filter(|_| !self.control_bar_selected) {
            if self.drop_step(k, false) {
                self.play_sound("change");
            }
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            let step = if key_page(p) { self.key_list_step(p, false) } else { self.list_step(p, false) };
            if step == Some(true) {
                let item = self.list_focus_item(p);
                self.call_text_refresh(self.state, item);
            }
        } else if self.control_bar_selected {
            self.control_bar_selected = false;
            for b in [Btn::Confirm, Btn::Cancel, Btn::DefaultSetting] {
                self.unfocus(b);
            }
            // Back from the bar: the page's list again, focused, its row's help.
            self.current = has_list(self.state).then_some(self.state);
            match self.current_list() {
                Some(p) => {
                    let looks = row_looks(p);
                    if self.with_list(p, |l, root, m| l.receive_focus(root, m, &looks)).is_some() {
                        if key_page(p)
                            && let Some(k) = self.focused_key(p)
                        {
                            self.key_receive(k);
                        }
                        let item = self.list_focus_item(p);
                        self.call_text_refresh(self.state, item);
                    } else {
                        self.list_gap(p);
                    }
                }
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

    /// leftItem / rightItem: the focused row's buttons, bar or spinner, else the control bar's buttons left and right.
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
        // (In an open drop-down left and right do nothing: its rows are no spinners.)
        if self.drop_row().is_some() && !self.control_bar_selected {
            return;
        }
        if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            let bar_row = self
                .list(p)
                .and_then(|l| l.focus_id())
                .is_some_and(|id| self.bars.iter().any(|b| b.page == p && b.id == id));
            if key_page(p) {
                // KeyBindingList.leftItem / rightItem: the focused row's button.
                if self.list(p).is_some_and(|l| l.focused)
                    && let Some(k) = self.focused_key(p)
                {
                    self.key_side(k, right);
                }
            } else if bar_row {
                self.bar_arrow(p, right);
            } else if self.focused_spin(p).is_some() {
                // Spinner / SpinnerWithList: onIncrease / onDecrease, the click.
                if self.list(p).is_some_and(|l| l.focused)
                    && let Some(k) = self.focused_spin(p)
                {
                    self.spin_step(k, right);
                    self.play_sound("click");
                }
            } else {
                self.list_row_action(p, false);
            }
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
        // An open drop-down closes (its page's list current again); editing a key stops; else back.
        if let Some(k) = self.drop_row() {
            self.close_drop_down(k, None);
            return;
        }
        if let Some(p) = self.current.filter(|&p| key_page(p) && self.key_editing(p)) {
            self.key_stop_editing(p);
            return;
        }
        self.on_return(0);
    }

    /// onReturn(how): leaving the audio page keeps its rows' values (onConfirm) and tells the game
    /// (ExitAudioMenu); back to the page above.
    fn on_return(&mut self, how: i32) {
        if live_page(self.state) {
            self.current = Some(self.state);
            self.confirm_rows(self.state);
            if self.state == page::AUDIO {
                self.calls.push(Call::ExitAudioMenu(how));
            }
        }
        self.show_page(self.state / 10);
    }

    pub fn confirm_select(&mut self) {
        if self.confirm_popup_select() {
            return;
        }
        if let Some(k) = self.drop_row().filter(|_| !self.control_bar_selected) {
            // SpinnerList: the click, the focused row confirmed (the list closes on it).
            self.play_sound("click");
            self.drop_confirm(k);
        } else if let Some(p) = self.current_list().filter(|_| !self.control_bar_selected) {
            match self.focused_spin(p).filter(|&k| self.spins[k].drop_down.is_some()) {
                // SpinnerWithList: the click, its drop-down opened or closed.
                Some(k) if self.list(p).is_some_and(|l| l.focused) => {
                    self.play_sound("click");
                    if self.drop_open(k) {
                        self.close_drop_down(k, None);
                    } else {
                        self.open_drop_down(k);
                    }
                }
                _ if key_page(p) && self.list(p).is_some_and(|l| l.focused) => {
                    self.play_sound("click");
                    self.key_start_editing(p);
                }
                _ => self.list_row_action(p, true),
            }
        } else if self.control_bar_selected {
            if self.button_visible(Btn::Confirm) && self.button(Btn::Confirm).focused {
                self.unfocus(Btn::Confirm);
                if self.state == page::VIDEO {
                    self.check_video_confirm();
                } else {
                    self.on_confirm_key();
                }
            } else if self.button_visible(Btn::Cancel) && self.button(Btn::Cancel).focused {
                self.unfocus(Btn::Cancel);
                self.on_cancel_key();
            } else if self.button_visible(Btn::DefaultSetting) && self.button(Btn::DefaultSetting).focused {
                self.play_sound("click");
                self.calls.push(Call::DefaultKey);
            }
        } else if BUTTONS[..PAGE_BUTTONS].iter().any(|&b| self.button(b).focused) {
            self.show_page(self.current_selection as u32);
        }
    }

    fn focus_current_selection(&mut self) {
        for b in &BUTTONS[..PAGE_BUTTONS] {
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
            page::SYSTEM_SETTING => {
                self.current_selection = self.current_selection.clamp(110, PAST_SYSTEM_SETTING);
            }
            page::KEY_BINDINGS => {
                self.current_selection = self.current_selection.clamp(1120, PAST_KEY_BINDINGS);
            }
            _ => {}
        }
        match Btn::of_selection(self.current_selection) {
            Some(b) => self.focus(b),
            None if matches!(self.current_selection, PAST_SYSTEM_SETTING | PAST_KEY_BINDINGS) => {
                self.control_bar_selected = true;
                self.focus(Btn::Cancel);
            }
            None => {}
        }
        let item = if matches!(self.current_selection, PAST_SYSTEM_SETTING | PAST_KEY_BINDINGS) {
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
        // nextFrameCall's calls, then the frame's own work.
        self.calls.append(&mut self.next_frame);
        if self.pressed.is_some() {
            self.update_up_down(true);
        }
        // A bar's arrow held: a step every frame once 500 ms have gone.
        if let Some(h) = self.bar_hold.clone()
            && self.clock_ms - h.since >= BAR_REPEAT_AFTER_MS
        {
            self.bar_step(&h);
        }
        self.mouse_frame();
        let m = self.movie();
        self.root.advance(&m);
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.root.draw(&self.movie, canvas, &Matrix::IDENTITY, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}
