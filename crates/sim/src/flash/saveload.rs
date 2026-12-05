//! The save / load screen's movie (flash/saveload_jp.swf), its ActionScript hand-ported: Main (the calls the game
//! makes), SaveLoadPage, SaveLoadItem, and the framework pieces it uses (List, Scrollbar, Button,
//! BitmapTextField). Trace: re/spec/saveload.md.

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::{FrameAction, Movie, Node};
use crate::ui2d::Canvas;

/// The movie's path in the game data (English and the other western languages read the Japanese one: 702a80).
pub const PATH: &str = "ffx_data/gamedata/ps3data/flash/saveload_jp.swf";

/// SaveLoadItem.getHeight.
const ITEM_HEIGHT: f32 = 110.0;
/// The page's list settings (SaveLoadPage.onLoaded, List's defaults).
const LISTBOX_HEIGHT: f32 = 556.0;
const MASK_HEIGHT_PADDING: f32 = 3.0;
const MASK_X_PADDING: f32 = -80.0;
const MASK_WIDTH_PADDING: f32 = -80.0;
const MASK_Y_PADDING: f32 = 0.0;
const SCROLLBAR_X_PADDING: f32 = -30.0;
const SCROLLBAR_Y_PADDING: f32 = 5.0;
const SCROLLBAR_HEIGHT_PADDING: f32 = 16.0;
/// Scrollbar's arrows' height, its thumb's least height.
const ARROW_HEIGHT: f32 = 1.0;
const MIN_THUMB_HEIGHT: f32 = 40.0;
/// BitmapTextField: a glyph's scale a point of font size, the default size.
const GLYPH_SCALE: f32 = 0.0185;
const FONT_SIZE: f32 = 22.0;
/// Environment.font_preffix for every language but Korean and Chinese.
const FONT_PREFIX: &str = "s";
/// SaveLoadItem: the autosave row's place moves right.
const AUTOSAVE_PLACE_SHIFT: f32 = 115.0;

/// A row's values (addSaveLoadItem's twelve).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemData {
    pub index: i32,
    pub id: String,
    pub place: String,
    pub save_time: String,
    pub name: String,
    pub play_time: String,
    pub characters: [String; 3],
    pub image: String,
    pub autosave: String,
    pub add_new: String,
}

/// The frame scripts of the movie's timeline classes (saveload_jp_fla.*).
fn scripts(movie: &Movie, n: &mut Node) {
    let is = |class: &str| movie.class(class).is_some() && n.character == movie.class(class);
    let button = |arrow: bool| {
        let mut a = vec![
            (4, FrameAction::Stop),
            (9, FrameAction::Stop),
            (14, FrameAction::GotoPlay("_Down".into())),
            (19, FrameAction::Stop),
            // (bMouseIsHovering stays false: the mouse is not shown.)
            (24, FrameAction::GotoPlay("_Up".into())),
            (29, FrameAction::Stop),
            (34, FrameAction::Stop),
            (44, FrameAction::Stop),
            (49, FrameAction::GotoPlay("_SelectedUp".into())),
            (54, FrameAction::Stop),
            (59, FrameAction::Stop),
            (74, FrameAction::GotoPlay("_DisabledUp".into())),
        ];
        if arrow {
            a.push((25, FrameAction::ChildPlay("arrow".into())));
        }
        a
    };
    if is("saveload_jp_fla.arrow_21") {
        n.actions = vec![(22, FrameAction::GotoPlay("_loop".into()))];
    } else if is("saveload_jp_fla.face_565") {
        n.actions = [2, 5, 8, 11, 14, 17, 20, 23, 26].map(|f| (f, FrameAction::Stop)).to_vec();
    } else if is("saveload_jp_fla.saveLoadItemBg_563") || is("saveload_jp_fla.mouse_26") {
        n.actions = vec![(4, FrameAction::Stop), (9, FrameAction::Stop)];
    } else if is("saveload_jp_fla.escButtonShortMC_19") {
        n.actions = button(true);
    } else if is("saveload_jp_fla.upArrowMC_556") || is("saveload_jp_fla.downArrowMC_553") {
        n.actions = button(false);
    }
    if n.frame == 0 && n.actions.iter().any(|(f, _)| *f == 0) {
        n.goto(movie, 0, n.playing);
    }
    for c in &mut n.children {
        scripts(movie, c);
    }
}

/// An instance of a class with its frame scripts.
fn instance(movie: &Movie, class: &str) -> Option<Node> {
    let mut n = Node::of_class(movie, class)?;
    scripts(movie, &mut n);
    Some(n)
}

/// A BitmapTextField (its node holds textRoot and textFrame) and its settings.
#[derive(Debug, Clone, PartialEq)]
struct TextField {
    align: Align,
    font_size: f32,
    width: f32,
    need_scroll: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

/// BitmapTextField.text: each character's glyph class, the space a third of the widest, lines wrapped at the
/// width (unless it scrolls), then the alignment.
fn set_text(movie: &Movie, node: &mut Node, f: &TextField, text: &str) {
    let scale = GLYPH_SCALE * f.font_size;
    let glyph = |ch: char| -> Option<Node> {
        let mut g = Node::of_class(movie, &format!("{}_{FONT_PREFIX}", ch as u32))?;
        g.set_scale(scale, scale);
        Some(g)
    };
    let mut widest = 0i32;
    let mut tallest = 0i32;
    for ch in text.chars().filter(|&c| c != ' ' && c != '\n') {
        if let Some(g) = glyph(ch) {
            widest = widest.max(g.width(movie) as i32);
            tallest = tallest.max(g.height(movie) as i32);
        }
    }
    let space = (widest / 3) as f32;
    let line = tallest as f32;
    let mut placed: Vec<Node> = Vec::new();
    let mut word: Vec<usize> = Vec::new();
    let (mut x, mut y) = (0f32, 0f32);
    for ch in text.chars() {
        if ch == ' ' {
            x += space;
            word.clear();
        } else if ch == '\n' {
            x = 0.0;
            y += line;
            word.clear();
        } else if let Some(mut g) = glyph(ch) {
            let w = g.width(movie);
            g.set_x(x);
            g.set_y(y);
            placed.push(g);
            word.push(placed.len() - 1);
            if x + w > f.width && !f.need_scroll {
                // The word goes down a line (unless it starts the line), its letters as they fit.
                x = 0.0;
                if placed[word[0]].x() != 0.0 {
                    y += line;
                }
                let letters = word.clone();
                for &k in &letters {
                    let lw = placed[k].width(movie);
                    if x + lw > f.width {
                        x = 0.0;
                        y += line;
                        placed[k].set_x(x);
                        placed[k].set_y(y);
                        word = vec![k];
                        x += lw;
                        break;
                    }
                    placed[k].set_x(x);
                    placed[k].set_y(y);
                    x += lw;
                }
            } else {
                x += w;
            }
        } else {
            x += space;
            word.clear();
        }
    }
    let Some(root) = node.child_mut("textRoot") else {
        log::error!("GAP: a BitmapTextField without its textRoot");
        return;
    };
    root.children.retain(|c| c.depth < super::DYNAMIC_DEPTH);
    for g in placed {
        root.add_child(g);
    }
    align(movie, node, f);
}

/// BitmapTextField.realizeAlign.
fn align(movie: &Movie, node: &mut Node, f: &TextField) {
    let frame_w = node.child("textFrame").map_or(f.width, |t| t.width(movie));
    let Some(root) = node.child_mut("textRoot") else { return };
    match f.align {
        Align::Center => {
            // Each line (by its y) moved to the middle of the width.
            let mut ends: Vec<(i32, f32)> = Vec::new();
            for g in root.children.iter().filter(|c| c.depth >= super::DYNAMIC_DEPTH) {
                let key = g.y() as i32;
                let end = g.x() + g.width(movie);
                match ends.iter_mut().find(|e| e.0 == key) {
                    Some(e) => e.1 = e.1.max(end),
                    None => ends.push((key, end)),
                }
            }
            for g in root.children.iter_mut().filter(|c| c.depth >= super::DYNAMIC_DEPTH) {
                let key = g.y() as i32;
                let end = ends.iter().find(|e| e.0 == key).map_or(0.0, |e| e.1);
                g.set_x(g.x() + (f.width - end) / 2.0);
            }
            node.set_x(-f.width / 2.0);
        }
        Align::Right => {
            let w = root.width(movie);
            root.set_x(frame_w - w);
        }
        Align::Left => {
            root.set_x(0.0);
            root.set_alpha(1.0);
        }
    }
}

/// The save / load movie: its display tree and what its scripts keep.
#[derive(Debug, Clone)]
pub struct SaveLoadView {
    movie: Arc<Movie>,
    /// The document's screen (Main: theScreen).
    pub root: Node,
    pub items: Vec<ItemData>,
    /// The list: the focused row, its scroll (startPadding), its height shown.
    pub focus: Option<usize>,
    pending_focus: Option<String>,
    start_padding: f32,
    display_height: f32,
    /// The scroll bar's box height and thumb.
    scrollbox_height: f32,
    thumb_percent: f32,
    /// The big pop-up's focused button: yes (else no).
    pub yes_focused: bool,
}

impl SaveLoadView {
    /// Main() and SaveLoadPage.onLoaded.
    pub fn new(movie: Arc<Movie>) -> Option<SaveLoadView> {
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
        let mut v = SaveLoadView {
            movie,
            root,
            items: Vec::new(),
            focus: None,
            pending_focus: None,
            start_padding: 0.0,
            display_height: 0.0,
            scrollbox_height: 0.0,
            thumb_percent: -1.0,
            yes_focused: false,
        };
        let m = v.movie.clone();
        // Main(): the mouse, the screen and the pop-ups hidden; the titles' widths.
        for name in ["mouse", "saveLoadScreen", "popupsmall", "popupbig"] {
            if let Some(n) = v.root.child_mut(name) {
                n.visible = false;
            }
        }
        // SaveLoadPage.onLoaded: the list's box 556 high, its mask and the scroll bar.
        if let Some(list) = v.root.path_mut("saveLoadScreen.saveLoadList") {
            if let Some(b) = list.child_mut("thelistbox") {
                b.set_height(&m, LISTBOX_HEIGHT);
            }
            let (bx, by, bw, bh) = list
                .child("thelistbox")
                .map_or((0.0, 0.0, 0.0, 0.0), |b| (b.x(), b.y(), b.width(&m), b.height(&m)));
            if let Some(mask) = list.child_mut("themask") {
                mask.set_x(bx + MASK_X_PADDING);
                mask.set_y(by + MASK_Y_PADDING);
                mask.set_width(&m, bw - MASK_WIDTH_PADDING);
                mask.set_height(&m, bh - MASK_HEIGHT_PADDING);
                mask.is_mask = true;
            }
            if let Some(items) = list.child_mut("theitems") {
                items.mask = Some("themask".into());
            }
            let mask_h = list.child("themask").map_or(0.0, |k| k.height(&m));
            v.display_height = mask_h - MASK_Y_PADDING - MASK_HEIGHT_PADDING;
            // enableScrollbar: "ScrollBar" at (box width − 30, items' y + 5), height box − 16 (Bind sets them first).
            let items_y = list.child("theitems").map_or(0.0, Node::y);
            if let Some(mut bar) = instance(&m, "ScrollBar") {
                bar.name = "theScrollbar".into();
                bar.set_x(bw + SCROLLBAR_X_PADDING);
                bar.set_y(items_y + SCROLLBAR_Y_PADDING);
                bar.set_height(&m, bh - SCROLLBAR_HEIGHT_PADDING);
                // Scrollbar.onLoaded: the box to the bar's height, the scale undone, SetScrollbarHeight.
                let h = bar.height(&m);
                if let Some(b) = bar.child_mut("theScrollBox") {
                    b.set_height(&m, h);
                }
                bar.matrix.d = 1.0;
                let h = bar.height(&m);
                bar.set_y(bar.y() + 20.0);
                v.scrollbox_height = h - 72.0;
                if let Some(b) = bar.child_mut("theScrollBox") {
                    b.set_height(&m, h - 72.0);
                }
                if let Some(d) = bar.child_mut("downArrow") {
                    d.set_y(h - 72.0 + 4.0);
                }
                bar.visible = false;
                list.add_child(bar);
            }
        }
        // Main(): the pop-ups' titles' widths (BitmapTextField width only moves its frame and the wrap).
        Some(v)
    }

    fn movie(&self) -> Arc<Movie> {
        self.movie.clone()
    }

    /// showSaveLoad.
    pub fn show(&mut self) {
        if let Some(n) = self.root.child_mut("saveLoadScreen") {
            n.visible = true;
        }
    }

    /// setSaveLoadHelpText(text, "n/200").
    pub fn set_help(&mut self, text: &str, limit: &str) {
        let m = self.movie();
        let wide = TextField { align: Align::Left, font_size: FONT_SIZE, width: 800.0, need_scroll: false };
        if let Some(n) = self.root.path_mut("saveLoadScreen.helpInform.textInform.textField") {
            set_text(&m, n, &wide, text);
        }
        if let Some(n) = self.root.path_mut("saveLoadScreen.helpInform.textSaveLimit.textField") {
            let f = TextField { align: Align::Left, font_size: FONT_SIZE, width: 560.0, need_scroll: false };
            set_text(&m, n, &f, limit);
        }
    }

    /// addSaveLoadItem → SaveLoadPage.AddItem → List.AddListItem: the row "item_<index>" (replacing one of that
    /// name), its values set as SaveLoadItem.onLoaded does.
    pub fn add_item(&mut self, d: ItemData) {
        let m = self.movie();
        let Some(mut row) = instance(&m, "saveLoadItem") else {
            log::error!("GAP: the movie has no saveLoadItem");
            return;
        };
        row.name = format!("item_{}", d.index);
        let autosave = !d.autosave.is_empty();
        let id = if autosave { d.autosave.clone() } else { d.id.clone() };
        let field = |align: Align, need_scroll: bool, width: f32| TextField {
            align,
            font_size: FONT_SIZE,
            width,
            need_scroll,
        };
        let id_width = row.child("idTextMask").map_or(0.0, |k| k.width(&m)) - 4.0;
        if let Some(a) = row.child_mut("Arrow") {
            a.visible = false;
        }
        if autosave {
            // (The id's highlight filter is not drawn: the filters are not ported.)
            log::error!("GAP: the autosave row's highlighted id (a filter) is drawn plain");
            if let Some(p) = row.child_mut("textPlace") {
                p.set_x(p.x() + AUTOSAVE_PLACE_SHIFT);
            }
            if let Some(bg) = row.child_mut("bg") {
                bg.goto_label(&m, "_autoSave", true);
            }
        }
        if !d.add_new.is_empty() {
            for name in ["iconCharacter1", "iconCharacter2", "iconCharacter3", "imageContainer"] {
                if let Some(n) = row.child_mut(name) {
                    n.visible = false;
                }
            }
            if let Some(n) = row.child_mut("textName") {
                n.set_x(12.0);
                n.set_y(51.0);
            }
            if let Some(n) = row.path_mut("textName.textField") {
                set_text(&m, n, &field(Align::Left, false, 560.0), &d.add_new);
            }
        } else {
            let texts: [(&str, &str, Align, bool, f32); 5] = [
                ("textID", &id, Align::Left, true, id_width),
                ("textPlace", &d.place, Align::Left, false, 560.0),
                ("textSaveTime", &d.save_time, Align::Right, false, 560.0),
                ("textName", &d.name, Align::Left, false, 560.0),
                ("textPlayTime", &d.play_time, Align::Left, false, 560.0),
            ];
            for (name, t, al, scroll, w) in texts {
                if let Some(n) = row.path_mut(&format!("{name}.textField")) {
                    set_text(&m, n, &field(al, scroll, w), t);
                }
            }
            for (k, c) in d.characters.iter().enumerate() {
                if let Some(n) = row.child_mut(&format!("iconCharacter{}", k + 1))
                    && !n.goto_label(&m, c, true)
                {
                    // (AS3 throws on a missing label, leaving the rest of onLoaded undone; how Iggy takes it is not
                    // traced: the row goes on.)
                    log::error!(
                        "GAP: the save screen's face {c:?} is not in the movie (Iggy's handling not traced)"
                    );
                }
            }
            if let Some(n) = row.child_mut("addSaveData") {
                n.visible = false;
            }
            if !d.image.is_empty() {
                let size = row.child("imageContainer").map(|c| (c.width(&m), c.height(&m)));
                match (instance(&m, &d.image), size) {
                    (Some(mut img), Some((w, h))) => {
                        img.set_width(&m, w);
                        img.set_height(&m, h);
                        img.set_x(-(w * 0.5));
                        img.set_y(-(h * 0.5));
                        if let Some(t) = row.path_mut("imageContainer.imageTarget") {
                            t.children.retain(|c| c.depth < super::DYNAMIC_DEPTH);
                            t.add_child(img);
                        }
                    }
                    _ => log::error!("GAP: the save screen's picture {:?} is not in the movie", d.image),
                }
            }
        }
        // List.add: a row of that name is replaced, else it goes last.
        let index = self.items.iter().position(|i| i.index == d.index);
        match index {
            Some(k) => self.items[k] = d,
            None => self.items.push(d),
        }
        let Some(list) = self.root.path_mut("saveLoadScreen.saveLoadList.theitems") else { return };
        list.children.retain(|c| c.name != row.name);
        list.add_child(row);
        self.realize_positions();
        if let Some(id) = self.pending_focus.take() {
            self.set_focus(&id);
        }
        self.resize_scrollbar();
    }

    /// clearSaveLoad (List.clear).
    pub fn clear(&mut self) {
        self.items.clear();
        self.focus = None;
        self.pending_focus = None;
        self.start_padding = 0.0;
        if let Some(list) = self.root.path_mut("saveLoadScreen.saveLoadList.theitems") {
            list.children.retain(|c| c.depth < super::DYNAMIC_DEPTH);
        }
        if let Some(bar) = self.root.path_mut("saveLoadScreen.saveLoadList.theScrollbar") {
            bar.visible = false;
        }
    }

    /// setSaveLoadFocus(id) (List.setFocus): the row's arrow, the scroll keeping it inside.
    pub fn set_focus(&mut self, id: &str) {
        let m = self.movie();
        let Some(k) = self.items.iter().position(|i| i.index.to_string() == id) else {
            self.pending_focus = Some(id.to_owned());
            return;
        };
        if self.focus != Some(k) {
            let name = |i: usize| self.items.get(i).map(|d| format!("item_{}", d.index));
            let (old, new) = (self.focus.and_then(name), name(k));
            if let Some(list) = self.root.path_mut("saveLoadScreen.saveLoadList.theitems") {
                if let Some(a) = old.and_then(|n| list.child_mut(&n)).and_then(|r| r.child_mut("Arrow")) {
                    a.visible = false;
                }
                if let Some(a) = new.and_then(|n| list.child_mut(&n)).and_then(|r| r.child_mut("Arrow")) {
                    a.goto(&m, 0, true);
                    a.visible = true;
                }
            }
            self.focus = Some(k);
            // NotifySelectedIndexChanged.
            let total = self.total_height();
            let top = k as f32 * ITEM_HEIGHT + self.start_padding;
            let before = self.start_padding;
            if total > self.display_height {
                if top < 0.0 {
                    self.start_padding -= top;
                } else if top + ITEM_HEIGHT > self.display_height {
                    self.start_padding -= top + ITEM_HEIGHT - self.display_height;
                }
            }
            self.set_thumb(self.window_percent());
            if self.start_padding != before {
                self.realize_positions();
            }
        }
    }

    fn total_height(&self) -> f32 {
        self.items.len() as f32 * ITEM_HEIGHT
    }

    fn window_percent(&self) -> f32 {
        -self.start_padding / (self.total_height() - self.display_height)
    }

    /// VerticalContainer.realizePositions: rows down from startPadding, those far outside left off.
    fn realize_positions(&mut self) {
        let (start, shown) = (self.start_padding, self.display_height);
        let names: Vec<String> = self.items.iter().map(|d| format!("item_{}", d.index)).collect();
        let Some(list) = self.root.path_mut("saveLoadScreen.saveLoadList.theitems") else { return };
        for (k, name) in names.iter().enumerate() {
            let y = start + k as f32 * ITEM_HEIGHT;
            if let Some(r) = list.child_mut(name) {
                r.set_y(y);
                r.visible = !(y > shown + 50.0 || y < -ITEM_HEIGHT - 50.0);
            }
        }
    }

    /// Scrollbar.Resize.
    fn resize_scrollbar(&mut self) {
        let m = self.movie();
        let total = self.total_height();
        let scroll_h = self.scrollbox_height - 2.0 * ARROW_HEIGHT;
        let selected = self.focus.unwrap_or(0) as f32;
        let percent = self.thumb_percent;
        let Some(bar) = self.root.path_mut("saveLoadScreen.saveLoadList.theScrollbar") else { return };
        if total < scroll_h || scroll_h <= 0.0 {
            bar.visible = false;
            return;
        }
        bar.visible = true;
        let thumb_h = (scroll_h * scroll_h / total).max(MIN_THUMB_HEIGHT);
        if let Some(t) = bar.child_mut("theThumb") {
            t.set_height(&m, thumb_h);
            t.set_y(ARROW_HEIGHT + selected * thumb_h);
        }
        if percent >= 0.0 {
            self.set_thumb(percent);
        }
    }

    /// Scrollbar.SetThumbAtPercent.
    fn set_thumb(&mut self, p: f32) {
        let m = self.movie();
        let p = if p.is_nan() { 0.0 } else { p.clamp(0.0, 1.0) };
        let box_h = self.scrollbox_height;
        self.thumb_percent = p;
        if let Some(t) = self.root.path_mut("saveLoadScreen.saveLoadList.theScrollbar.theThumb") {
            let th = t.height(&m);
            t.set_y(ARROW_HEIGHT + p * (box_h - th - 2.0 * ARROW_HEIGHT));
        }
    }

    /// showPopUpWithBtn(title, yes, no, mouse off, one button).
    pub fn popup_with_buttons(&mut self, title: &str, yes: &str, no: &str, one_button: bool) {
        let m = self.movie();
        let Some(p) = self.root.child_mut("popupbig") else { return };
        p.visible = true;
        let centered =
            TextField { align: Align::Center, font_size: FONT_SIZE, width: 460.0, need_scroll: false };
        if let Some(t) = p.path_mut("title.textField") {
            set_text(&m, t, &centered, title);
        }
        let button_text =
            TextField { align: Align::Center, font_size: FONT_SIZE, width: 560.0, need_scroll: false };
        for (name, t) in [("yesBtn", yes), ("noBtn", no)] {
            if let Some(f) = p.path_mut(&format!("{name}.textfield.textField")) {
                set_text(&m, f, &button_text, t);
            }
        }
        if let Some(n) = p.child_mut("mouseEnable") {
            n.visible = false;
        }
        if one_button {
            if let Some(b) = p.child_mut("yesBtn") {
                b.set_x(-70.0);
            }
            focus_button(&m, p, "yesBtn", true);
            focus_button(&m, p, "noBtn", false);
            self.yes_focused = true;
            if let Some(b) = p.child_mut("noBtn") {
                b.visible = false;
            }
        } else {
            if let Some(b) = p.child_mut("yesBtn") {
                b.set_x(-160.0);
            }
            if let Some(b) = p.child_mut("noBtn") {
                b.set_x(21.0);
                b.visible = true;
            }
            focus_button(&m, p, "yesBtn", false);
            focus_button(&m, p, "noBtn", true);
            self.yes_focused = false;
        }
        let title_h = p.child("title").map_or(0.0, |t| t.height(&m));
        let h = title_h.max(50.0);
        let bg_h = (h + 90.0) * 1.15;
        if let Some(bg) = p.child_mut("bg") {
            bg.set_height(&m, bg_h);
            bg.set_y(-bg_h / 2.0 / 1.15);
        }
        let by = bg_h / 2.0 / 1.15 - 60.0;
        for name in ["yesBtn", "noBtn"] {
            if let Some(b) = p.child_mut(name) {
                b.set_y(by);
            }
        }
        if let Some(t) = p.child_mut("title") {
            t.set_y(-title_h / 2.0 / 1.15 - 32.0);
        }
    }

    /// showPopUpStd(text).
    pub fn popup(&mut self, text: &str) {
        let m = self.movie();
        let Some(p) = self.root.child_mut("popupsmall") else { return };
        p.visible = true;
        let f = TextField { align: Align::Center, font_size: FONT_SIZE, width: 800.0, need_scroll: false };
        let mut text_w = 0.0;
        if let Some(t) = p.path_mut("title.textField") {
            set_text(&m, t, &f, text);
            text_w = t.child("textRoot").map_or(0.0, |r| r.width(&m));
        }
        let title_h = p.child("title").map_or(0.0, |t| t.height(&m));
        let h = title_h.max(50.0);
        if let Some(bg) = p.child_mut("bg") {
            bg.set_height(&m, h + 50.0);
            bg.set_y(-(h + 50.0) / 2.0);
            bg.set_width(&m, text_w + 50.0);
            bg.set_x(-(text_w + 50.0) / 2.0);
        }
        if let Some(t) = p.child_mut("title") {
            t.set_y(-title_h / 2.0 - 3.0);
        }
    }

    pub fn hide_popup_with_buttons(&mut self) {
        if let Some(p) = self.root.child_mut("popupbig") {
            p.visible = false;
        }
    }

    pub fn hide_popup(&mut self) {
        if let Some(p) = self.root.child_mut("popupsmall") {
            p.visible = false;
        }
    }

    /// changeSelectedBtn: the other of yes and no takes the focus.
    pub fn change_selected_button(&mut self) {
        let m = self.movie();
        let Some(p) = self.root.child_mut("popupbig") else { return };
        if !p.visible {
            return;
        }
        let yes = !self.yes_focused;
        focus_button(&m, p, "noBtn", !yes);
        focus_button(&m, p, "yesBtn", yes);
        self.yes_focused = yes;
    }

    /// A frame of the movie (30 a second).
    pub fn advance(&mut self) {
        let m = self.movie();
        self.root.advance(&m);
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.root.draw(&self.movie, canvas, &Matrix::IDENTITY, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}

/// Button.onReceiveFocus / onLoseFocus: "_SelectedUp" / "_Up" on its clip.
fn focus_button(movie: &Movie, popup: &mut Node, name: &str, focused: bool) {
    if let Some(clip) = popup.child_mut(name).and_then(|b| b.child_mut("theButton")) {
        clip.goto_label(movie, if focused { "_SelectedUp" } else { "_Up" }, true);
    }
}
