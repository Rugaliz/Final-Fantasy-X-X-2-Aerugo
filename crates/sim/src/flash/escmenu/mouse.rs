//! The Esc menu's mouse: Flash's mouse events on the movie's clips (MOUSE_OVER / MOUSE_OUT on the object under
//! the pointer changing, MOUSE_DOWN, CLICK on a release over the object pressed, MOUSE_WHEEL; each bubbling up
//! through the object's parents) and what the movie's ActionScript does with them: commen_script.MouseHandler
//! (Bind.mouse) on the clips it binds, their OnChildMouseEvent / OnChildMouseScrollEvent targets (Main, EscPage,
//! Spinner, SpinnerWithBar, SpinnerWithList, KeyboardBindingItem, ControllerBindingItem, List, Scrollbar), the
//! scroll bar's own listeners, Main's cursor clip (setMouseVisible). Trace: re/spec/escmenu.md ("Mouse").

use std::collections::HashMap;

use super::{
    BUTTONS, Btn, Call, EscView, PAGE_BUTTONS, PAST_KEY_BINDINGS, PAST_SYSTEM_SETTING, SCREEN_BUTTONS,
    has_list, key_page, page, realize_button, row_looks,
};
use crate::flash::list::ListBox;
use crate::flash::{Movie, Node, Phase};

/// Input.MOUSE_* (what OnChildMouseEvent is told).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ev {
    Down,
    Up,
    DragOver,
    DragOut,
    DoubleDown,
    DoubleUp,
    UpDelayed,
}

/// The movie's classes the mouse code tells apart (by their linkage names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Main,
    EscPage,
    Button,
    Spinner,
    SpinnerWithBar,
    SpinnerWithList,
    SpinnerListItem,
    SpinnerButton,
    SpecialFeatureItem,
    KeyboardItem,
    ControllerItem,
    Bar,
    List,
    Scrollbar,
    Other,
}

fn class_of(m: &Movie, n: &Node) -> Class {
    match n.character.and_then(|id| m.class_name(id)) {
        Some("mainscreen") => Class::Main,
        Some("EscScreen") => Class::EscPage,
        Some(
            "escButton" | "escButtonShort" | "listButton" | "ArrowButtonL" | "ArrowButtonR"
            | "scrollBarDownArrow" | "scrollbarUpArrow" | "escBindingButton",
        ) => Class::Button,
        Some("spinner") => Class::Spinner,
        Some("spinnerWithBar") => Class::SpinnerWithBar,
        Some("spinnerWithList") => Class::SpinnerWithList,
        Some("spinnerListItem") => Class::SpinnerListItem,
        Some("spinnerButton") => Class::SpinnerButton,
        Some("specialFeatureItem") => Class::SpecialFeatureItem,
        Some("keyboardBindingItem") => Class::KeyboardItem,
        Some("controllerBindingItem") => Class::ControllerItem,
        Some("bar") => Class::Bar,
        Some("list" | "keyList" | "SpinnerList") => Class::List,
        Some("ScrollBar") => Class::Scrollbar,
        _ => Class::Other,
    }
}

/// The classes with an OnChildMouseEvent (a MouseHandler's mouseCallbackTarget: its clip's nearest parent with
/// one).
fn has_child_mouse_event(c: Class) -> bool {
    matches!(
        c,
        Class::Main
            | Class::EscPage
            | Class::Spinner
            | Class::SpinnerWithBar
            | Class::SpinnerWithList
            | Class::SpinnerListItem
            | Class::SpecialFeatureItem
            | Class::KeyboardItem
            | Class::ControllerItem
            | Class::Scrollbar
    )
}

/// What listens on a clip, in the order the listeners were added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binding {
    /// Button.onLoaded's Bind.mouse (click / release / mouseIn / mouseOut).
    Button,
    /// A row's own Bind.mouse (its class's callbacks).
    Row(Class),
    /// KeyboardBindingItem / ControllerBindingItem binding its click area and buttons (Listener_OnMouseClick).
    KeyPart(Class),
    /// Bind.mouse(clip, {}) (Bar, List's listbox, Main's plain pop-up).
    Plain,
    /// Scrollbar.onLoaded: its arrows' and box's MOUSE_DOWN listener (not a MouseHandler).
    ScrollPart,
}

/// MouseHandler.MOUSE_DOUBLE_CLICK_SPEED and Environment's (ms).
const DOUBLE_CLICK_MS: f64 = 200.0;
/// SpinnerWithBar / Scrollbar: a held arrow repeats after 500 ms; List.diableListForFewFrame lasts past 200 ms.
const HOLD_REPEAT_AFTER_MS: f64 = 500.0;
const LIST_DISABLED_MS: f64 = 200.0;
/// SpinnerWithBar.update: the bar's pixels a step.
const BAR_PIXELS_A_STEP: f32 = 3.5;
const BAR_MAX: i32 = 100;

/// A clip as the mouse code keeps it: its places from the root (they may have moved since) and its names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Clip {
    at: Vec<usize>,
    names: Vec<String>,
}

impl Clip {
    fn name(&self) -> &str {
        self.names.last().map_or("", String::as_str)
    }

    fn parent_name(&self) -> &str {
        self.names.len().checked_sub(2).map_or("", |k| self.names[k].as_str())
    }

    fn parent(&self) -> Clip {
        let n = self.at.len().saturating_sub(1);
        Clip { at: self.at[..n].to_vec(), names: self.names[..n].to_vec() }
    }

    fn dotted(&self) -> String {
        self.names.join(".")
    }
}

/// A name's number after its "_" (name.split("_")[1] through int(): 0 when there is none).
fn number_of(name: &str) -> i32 {
    name.split('_').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// A listener on the way up from the object under the mouse.
#[derive(Debug, Clone)]
struct Bound {
    clip: Clip,
    binding: Binding,
    /// mouseCallbackTarget and mouseScrollCallbackTarget.
    target: Option<(Class, Clip)>,
    scroll: Option<(Class, Clip)>,
}

/// A SpinnerWithBar part held down (its _currentTarget): the row (page, id), which part, since (ms).
#[derive(Debug, Clone, PartialEq)]
struct BarPress {
    page: u32,
    id: String,
    part: String,
    since: f64,
}

/// A scroll bar held: an arrow (down or up) since, or the thumb dragged (onClickMouseY, onClickThumbY).
#[derive(Debug, Clone, PartialEq)]
enum ScrollPress {
    Arrow { list: String, down: bool, since: f64 },
    Thumb { list: String, mouse_y: f32, thumb_y: f32 },
}

/// The mouse's state.
#[derive(Debug, Clone, Default)]
pub(super) struct Mouse {
    /// Where it is (stage twips), whether its button is down.
    pos: Option<[f32; 2]>,
    down: bool,
    /// The object it is over and the one last pressed (the event targets).
    over: Option<Clip>,
    pressed: Option<Clip>,
    /// Each MouseHandler's lastClick (ms) and numClicks, by its clip and binding.
    clicks: HashMap<(String, u8), (f64, u32)>,
    bar_press: Option<BarPress>,
    scroll_press: Option<ScrollPress>,
    /// The lists whose box is on top since (List._listDisableTimer), by the list's path.
    lists_disabled: Vec<(String, f64)>,
    /// Main._mouse.visible (setMouseVisible: the system's cursor hidden while it shows).
    pub cursor: bool,
}

impl EscView {
    /// Main.setMouseVisible: the movie's cursor shown (the system's hidden) or not.
    pub fn set_mouse_visible(&mut self, on: bool) {
        self.mouse.cursor = on;
        if let Some(n) = self.root.child_mut("mouse") {
            n.visible = on;
        }
    }

    /// Whether the system's cursor is hidden (Mouse.hide: the movie draws its own).
    pub fn hides_system_cursor(&self) -> bool {
        self.mouse.cursor
    }

    /// The mouse at (x, y) on the HD screen (1920 × 1080: the movie's stage covers it).
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        let s = &self.movie.swf.stage;
        let (w, h) = ((s.x_max - s.x_min) as f32, (s.y_max - s.y_min) as f32);
        self.mouse.pos = Some([s.x_min as f32 + x * w / 1920.0, s.y_min as f32 + y * h / 1080.0]);
        self.update_over();
    }

    /// The mouse's button pressed or let go (MOUSE_DOWN at the object under it; CLICK when let go over the object
    /// pressed; the stage's MOUSE_UP).
    pub fn mouse_button(&mut self, down: bool) {
        if down == self.mouse.down {
            return;
        }
        self.mouse.down = down;
        self.update_over();
        let target = self.mouse.over.clone();
        if down {
            self.mouse.pressed = target.clone();
            if let Some(t) = target {
                for b in self.listeners(&t) {
                    self.press(&b);
                }
            }
        } else {
            let pressed = self.mouse.pressed.take();
            if let Some(t) = target.filter(|t| pressed.as_ref() == Some(t)) {
                for b in self.listeners(&t) {
                    self.release(&b);
                }
            }
            // The stage's MOUSE_UP: a bar's or a scroll bar's hold ends.
            self.bar_mouse_up();
            self.mouse.scroll_press = None;
        }
    }

    /// The wheel turned (`delta` > 0 away from the user): MOUSE_WHEEL at the object under it.
    pub fn mouse_wheel(&mut self, delta: f32) {
        self.update_over();
        let Some(t) = self.mouse.over.clone() else { return };
        for b in self.listeners(&t) {
            if b.binding == Binding::ScrollPart {
                continue;
            }
            if let Some((class, clip)) = &b.scroll {
                self.child_mouse_scroll_event(*class, clip, delta);
            }
        }
    }

    /// The middle of a clip's bounds on the HD screen (by its names from the root; for tests and tools).
    pub fn hd_middle(&self, path: &str) -> Option<[f32; 2]> {
        let at =
            self.places_of(&Clip { at: Vec::new(), names: path.split('.').map(str::to_owned).collect() })?;
        let m = self.movie();
        let [x0, y0, x1, y1] = self.root.at(&at)?.bounds(&m)?;
        let [x, y] = self.root.stage_matrix(&at)?.apply([(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
        let s = &self.movie.swf.stage;
        let (w, h) = ((s.x_max - s.x_min) as f32, (s.y_max - s.y_min) as f32);
        Some([(x - s.x_min as f32) * 1920.0 / w, (y - s.y_min as f32) * 1080.0 / h])
    }

    /// The mouse's frame work (each frame, before the movie's): the cursor clip to the mouse (Main.onUpdateMouse),
    /// the object under it again, held arrows and drags (their ENTER_FRAME), the lists' boxes put back
    /// (List.onResetListEnable).
    pub(super) fn mouse_frame(&mut self) {
        if let Some(p) = self.mouse.pos
            && let Some([x, y]) = self.root.local_mouse(&[], p)
            && let Some(n) = self.root.child_mut("mouse")
        {
            n.set_x(x);
            n.set_y(y);
        }
        let now = self.clock_ms;
        let done: Vec<String> = self
            .mouse
            .lists_disabled
            .iter()
            .filter(|(_, since)| now - since > LIST_DISABLED_MS)
            .map(|(l, _)| l.clone())
            .collect();
        for l in done {
            self.mouse.lists_disabled.retain(|(k, _)| *k != l);
            self.move_list_box(&l, false);
        }
        if self.mouse.pos.is_some() {
            self.update_over();
        }
        if self.mouse.bar_press.is_some() {
            self.bar_update(true);
        }
        match self.mouse.scroll_press.clone() {
            Some(ScrollPress::Arrow { list, down, since }) if now - since >= HOLD_REPEAT_AFTER_MS => {
                self.with_list_at(&list, |l, root, m| l.arrow_step(root, m, down));
            }
            Some(ScrollPress::Thumb { list, mouse_y, thumb_y }) => {
                if let Some(y) = self.scroll_bar_mouse_y(&list) {
                    self.with_list_at(&list, |l, root, m| l.drag_thumb(root, m, y + (thumb_y - mouse_y)));
                }
            }
            _ => {}
        }
    }

    // ---- The objects under the mouse and their listeners. ----

    fn clip_at(&self, at: &[usize]) -> Clip {
        let mut names = Vec::with_capacity(at.len());
        let mut n = &self.root;
        for &k in at {
            n = &n.children[k];
            names.push(n.name.clone());
        }
        Clip { at: at.to_vec(), names }
    }

    /// The clip's node: at its places while they still hold it, else by its names.
    fn node_of_mut(&mut self, c: &Clip) -> Option<&mut Node> {
        if c.at.is_empty() {
            return Some(&mut self.root);
        }
        if self.root.at(&c.at).is_some() && self.clip_at(&c.at).names == c.names {
            return self.root.at_mut(&c.at);
        }
        self.root.path_mut(&c.dotted())
    }

    /// The clip's places now (its names looked up when its places moved).
    fn places_of(&self, c: &Clip) -> Option<Vec<usize>> {
        if self.root.at(&c.at).is_some() && self.clip_at(&c.at).names == c.names {
            return Some(c.at.clone());
        }
        let mut at = Vec::new();
        let mut n = &self.root;
        for name in &c.names {
            let k = n.children.iter().position(|k| &k.name == name)?;
            at.push(k);
            n = &n.children[k];
        }
        Some(at)
    }

    /// The object under the mouse again: MOUSE_OUT to the one it left, MOUSE_OVER to the one it is on (each up
    /// through its parents).
    fn update_over(&mut self) {
        let m = self.movie();
        let now = self.mouse.pos.and_then(|p| self.root.mouse_target(&m, p)).map(|at| self.clip_at(&at));
        if now == self.mouse.over {
            return;
        }
        if let Some(old) = std::mem::replace(&mut self.mouse.over, now.clone()) {
            for b in self.listeners(&old) {
                self.out(&b);
            }
        }
        if let Some(new) = now {
            for b in self.listeners(&new) {
                self.over(&b);
            }
        }
    }

    /// The listeners from the object up to the root (the object's first), each clip's in the order they were
    /// added.
    fn listeners(&self, target: &Clip) -> Vec<Bound> {
        let m = self.movie();
        let Some(at) = self.places_of(target) else { return Vec::new() };
        let mut nodes: Vec<&Node> = vec![&self.root];
        for &k in &at {
            nodes.push(&nodes[nodes.len() - 1].children[k]);
        }
        let classes: Vec<Class> = nodes.iter().map(|n| class_of(&m, n)).collect();
        let mut out = Vec::new();
        for d in (0..nodes.len()).rev() {
            let clip = self.clip_at(&at[..d]);
            let parent = if d > 0 { classes[d - 1] } else { Class::Other };
            let name = nodes[d].name.as_str();
            let mut bindings = Vec::new();
            match classes[d] {
                Class::Button => bindings.push(Binding::Button),
                c @ (Class::Spinner
                | Class::SpinnerWithBar
                | Class::SpinnerWithList
                | Class::SpinnerListItem
                | Class::SpinnerButton
                | Class::SpecialFeatureItem) => bindings.push(Binding::Row(c)),
                Class::Bar => bindings.push(Binding::Plain),
                _ => {}
            }
            match (parent, name) {
                (Class::KeyboardItem, "clickArea" | "displayButton" | "displayButton2")
                | (Class::ControllerItem, "clickArea" | "displayButton") => {
                    bindings.push(Binding::KeyPart(parent))
                }
                (Class::List, "thelistbox" | "theListbox" | "thelistframe") | (Class::Main, "popupsmall") => {
                    bindings.push(Binding::Plain);
                }
                (Class::Scrollbar, "upArrow" | "downArrow" | "theScrollBox") => {
                    bindings.push(Binding::ScrollPart)
                }
                _ => {}
            }
            if bindings.is_empty() {
                continue;
            }
            let up = |want: fn(Class) -> bool| {
                (0..d).rev().find(|&k| want(classes[k])).map(|k| (classes[k], self.clip_at(&at[..k])))
            };
            let target = up(has_child_mouse_event);
            let scroll = up(|c| matches!(c, Class::List | Class::Scrollbar));
            for binding in bindings {
                out.push(Bound {
                    clip: clip.clone(),
                    binding,
                    target: target.clone(),
                    scroll: scroll.clone(),
                });
            }
        }
        out
    }

    fn click_key(b: &Bound) -> (String, u8) {
        let tag = match b.binding {
            Binding::Button => 0,
            Binding::Row(_) => 1,
            Binding::KeyPart(_) => 2,
            Binding::Plain => 3,
            Binding::ScrollPart => 4,
        };
        (b.clip.dotted(), tag)
    }

    fn tell(&mut self, b: &Bound, ev: Ev) {
        if let Some((class, owner)) = b.target.clone() {
            self.child_mouse_event(class, &owner, &b.clip, ev);
        }
    }

    /// MouseHandler_onDragOver (MOUSE_OVER).
    fn over(&mut self, b: &Bound) {
        match b.binding {
            Binding::ScrollPart => return,
            Binding::Button => self.button_phase(&b.clip, Phase::Over, Some(true)),
            Binding::Row(Class::SpinnerListItem) => self.drop_item_over(&b.clip),
            _ => {}
        }
        self.tell(b, Ev::DragOver);
    }

    /// MouseHandler_onDragOut (MOUSE_OUT).
    fn out(&mut self, b: &Bound) {
        match b.binding {
            Binding::ScrollPart => return,
            Binding::Button => self.button_phase(&b.clip, Phase::Up, Some(false)),
            _ => {}
        }
        self.tell(b, Ev::DragOut);
    }

    /// MouseHandler_onPress (MOUSE_DOWN; its getNextChildHandler finds nothing: a for-in over a clip sees only
    /// its dynamic properties, and the bound clips' children are declared members), or the scroll bar's
    /// listener.
    fn press(&mut self, b: &Bound) {
        if b.binding == Binding::ScrollPart {
            self.scroll_part_down(&b.clip);
            return;
        }
        let now = self.clock_ms;
        let key = Self::click_key(b);
        let (last, _) = self.mouse.clicks.get(&key).copied().unwrap_or((0.0, 0));
        let double = last - now + DOUBLE_CLICK_MS > 0.0;
        self.mouse.clicks.insert(key, (now, if double { 2 } else { 1 }));
        if double {
            self.tell(b, Ev::DoubleDown);
        }
        if b.binding == Binding::Button {
            self.button_phase(&b.clip, Phase::UpToDown, None);
        }
        self.tell(b, Ev::Down);
    }

    /// MouseHandler_onRelease (CLICK).
    fn release(&mut self, b: &Bound) {
        if b.binding == Binding::ScrollPart {
            return;
        }
        let key = Self::click_key(b);
        if let Some(c) = self.mouse.clicks.get_mut(&key)
            && c.1 == 2
        {
            c.0 = -DOUBLE_CLICK_MS;
            self.tell(b, Ev::DoubleUp);
        }
        self.tell(b, Ev::UpDelayed);
        match b.binding {
            Binding::Button => self.button_phase(&b.clip, Phase::DownToUp, None),
            Binding::Row(
                Class::Spinner | Class::SpinnerWithBar | Class::SpinnerWithList | Class::SpinnerButton,
            ) => {
                self.row_click(&b.clip);
            }
            Binding::Row(Class::SpinnerListItem) => self.drop_item_click(&b.clip),
            Binding::KeyPart(Class::KeyboardItem) => self.key_item_click(&b.clip.parent(), true),
            Binding::KeyPart(Class::ControllerItem) => self.key_item_click(&b.clip.parent(), false),
            _ => {}
        }
        self.tell(b, Ev::Up);
    }

    /// Button.mouseIn / mouseOut (the phase, then select / deselect) or click / release (the phase).
    fn button_phase(&mut self, c: &Clip, phase: Phase, select: Option<bool>) {
        let m = self.movie();
        if let Some(n) = self.node_of_mut(c) {
            n.button.phase = phase;
            if let Some(on) = select {
                n.button.selected = on;
            }
            realize_button(&m, n);
        }
    }

    fn child_mouse_event(&mut self, class: Class, owner: &Clip, clip: &Clip, ev: Ev) {
        match class {
            Class::Main => self.main_mouse(clip, ev),
            Class::EscPage => self.page_mouse(clip, ev),
            Class::Spinner | Class::SpinnerWithList => self.spinner_mouse(owner, clip, ev),
            Class::SpinnerWithBar => self.bar_row_mouse(owner, clip, ev),
            Class::KeyboardItem => self.key_item_mouse(owner, clip, ev, true),
            Class::ControllerItem => self.key_item_mouse(owner, clip, ev, false),
            // (SpinnerListItem's, SpecialFeatureItem's and Scrollbar's do nothing.)
            _ => {}
        }
    }

    fn child_mouse_scroll_event(&mut self, class: Class, owner: &Clip, delta: f32) {
        match class {
            // List: with its scroll bar shown, its box on top for a while, then the bar's arrow.
            Class::List => {
                let list = owner.dotted();
                let shown = self.root.path(&format!("{list}.theScrollbar")).is_some_and(|n| n.visible);
                if shown {
                    self.mouse.lists_disabled.retain(|(l, _)| *l != list);
                    self.mouse.lists_disabled.push((list.clone(), self.clock_ms));
                    self.move_list_box(&list, true);
                    self.with_list_at(&list, |l, root, m| l.click_arrow(root, m, delta <= 0.0));
                }
            }
            Class::Scrollbar => {
                let list = owner.parent().dotted();
                self.with_list_at(&list, |l, root, m| l.click_arrow(root, m, delta <= 0.0));
            }
            _ => {}
        }
    }

    // ---- Lists. ----

    /// `f` on the list at `path` (a page's or a drop-down's).
    fn with_list_at<T>(
        &mut self,
        path: &str,
        f: impl FnOnce(&mut ListBox, &mut Node, &Movie) -> T,
    ) -> Option<T> {
        let m = self.movie();
        if let Some(k) = self.lists.iter().position(|e| e.1.path == path) {
            let mut l = std::mem::take(&mut self.lists[k].1);
            let out = f(&mut l, &mut self.root, &m);
            self.lists[k].1 = l;
            return Some(out);
        }
        let k = self.spins.iter().position(|s| s.drop_down.as_ref().is_some_and(|l| l.path == path))?;
        let mut l = self.spins[k].drop_down.take()?;
        let out = f(&mut l, &mut self.root, &m);
        self.spins[k].drop_down = Some(l);
        Some(out)
    }

    /// diableListForFewFrame (addChild: the box on top of the list's children) / onResetListEnable (addChildAt 0:
    /// under them all).
    fn move_list_box(&mut self, list: &str, on_top: bool) {
        let Some(l) = self.root.path_mut(list) else { return };
        let Some(k) = l
            .children
            .iter()
            .position(|c| matches!(c.name.as_str(), "thelistbox" | "theListbox" | "thelistframe"))
        else {
            return;
        };
        let mut b = l.children.remove(k);
        if on_top {
            b.depth = l.children.iter().map(|c| c.depth + 1).max().unwrap_or(0);
            l.children.push(b);
        } else {
            b.depth = l.children.iter().map(|c| c.depth - 1).min().unwrap_or(0);
            l.children.insert(0, b);
        }
    }

    /// A page's row clip: its page and id.
    fn row_of(&self, row: &Clip) -> Option<(u32, String)> {
        let parent = row.parent().dotted();
        let (p, _) = self.lists.iter().find(|(_, l)| format!("{}.{}", l.path, l.parts.items) == parent)?;
        Some((*p, row.name().split('_').nth(1)?.to_owned()))
    }

    /// The list's onReceiveFocus (a key row's focus shown too).
    fn list_receive(&mut self, p: u32) {
        let looks = row_looks(p);
        self.with_list(p, |l, root, m| l.receive_focus(root, m, &looks));
        if key_page(p)
            && let Some(k) = self.focused_key(p)
        {
            self.key_receive(k);
        }
    }

    /// The list's onLoseFocus.
    fn list_lose(&mut self, p: u32) {
        let looks = row_looks(p);
        self.with_list(p, |l, root, m| l.lose_focus(root, m, &looks));
        if key_page(p)
            && let Some(k) = self.focused_key(p)
        {
            self.key_lose(k);
        }
    }

    /// The list's setFocus(id, force) (a key row's onLoseFocus / onReceiveFocus too).
    fn list_set_focus(&mut self, p: u32, id: &str, force: bool) {
        let before = if key_page(p) { self.focused_key(p) } else { None };
        let looks = row_looks(p);
        let moved = self.with_list(p, |l, root, m| l.set_focus(root, m, id, force, &looks)).unwrap_or(false);
        if moved && key_page(p) {
            if let Some(k) = before {
                self.key_lose(k);
            }
            if let Some(k) = self.focused_key(p) {
                self.key_receive(k);
            }
        }
    }

    /// A row's onLoseFocus.
    fn row_lose_focus(&mut self, p: u32, id: &str) {
        if key_page(p) {
            if let Some(k) = self.keys.iter().position(|r| r.page == p && r.id == id) {
                self.key_lose(k);
            }
            return;
        }
        let looks = row_looks(p);
        self.with_list(p, |l, root, m| {
            if let Some(k) = l.rows.iter().position(|r| r.id == id)
                && let Some(n) = l.row_node(root, k)
            {
                looks(m, n, false);
            }
        });
    }

    /// getCurrentList: the page's list (pages without one leave it).
    fn get_current_list(&mut self) {
        if has_list(self.state) {
            self.current = Some(self.state);
        }
    }

    /// A row's Listener_OnMouseClick (Spinner, SpinnerWithBar, SpinnerWithList, SpinnerButton):
    /// _container.setFocus(its id).
    fn row_click(&mut self, row: &Clip) {
        if let Some((p, id)) = self.row_of(row) {
            self.list_set_focus(p, &id, false);
        }
    }

    // ---- Main. ----

    /// Main.OnChildMouseEvent: the pop-up's yes / no buttons, the plain pop-up.
    fn main_mouse(&mut self, clip: &Clip, ev: Ev) {
        let in_big = clip.parent_name() == "popupbig";
        let (yes, no) = (in_big && clip.name() == "yesBtn", in_big && clip.name() == "noBtn");
        match ev {
            Ev::DragOver if yes || no => {
                let (this, other) = if yes { (Btn::Yes, Btn::No) } else { (Btn::No, Btn::Yes) };
                if self.button(other).focused {
                    self.calls.push(Call::Sound("change"));
                    self.unfocus(other);
                }
                self.focus(this);
            }
            Ev::DragOut if yes || no => {
                let (this, other) = if yes { (Btn::Yes, Btn::No) } else { (Btn::No, Btn::Yes) };
                if !self.button(other).focused {
                    self.focus(this);
                }
            }
            Ev::Up if yes || no => {
                self.calls.push(Call::Sound(if yes { "click" } else { "cancel" }));
                self.hide_popup_with_btn();
                self.calls.push(Call::PopUpConfirmed(yes));
            }
            Ev::Up if clip.name() == "popupsmall" && clip.names.len() == 1 => self.hide_popup_std(),
            _ => {}
        }
    }

    // ---- EscPage. ----

    /// The page buttons and the control bar's by their names (EscPage's _resume.name …).
    fn button_named(name: &str) -> Option<Btn> {
        BUTTONS[..SCREEN_BUTTONS].iter().copied().find(|b| b.path().rsplit('.').next() == Some(name))
    }

    /// EscPage.OnChildMouseEvent.
    pub(super) fn page_mouse(&mut self, clip: &Clip, ev: Ev) {
        let name = clip.name().to_owned();
        if name == "clickArea" && key_page(self.state) {
            return;
        }
        if matches!(name.as_str(), "thelistframe" | "thelistbox" | "theListbox") {
            return;
        }
        let btn = Self::button_named(&name);
        if self.key_editing(page::KEYBOARD) || self.key_editing(page::CONTROLLER) || self.drop_row().is_some()
        {
            if let Some(b @ (Btn::Cancel | Btn::Confirm | Btn::DefaultSetting)) = btn {
                self.unfocus(b);
            }
            return;
        }
        let state = self.state as i32;
        let item = match btn {
            Some(Btn::Confirm) => 101,
            Some(Btn::Cancel) => 102,
            Some(Btn::DefaultSetting) => 100,
            Some(b) => b.page() as i32 - state * 10,
            None if matches!(name.as_str(), "displayButton" | "displayButton2") => {
                number_of(clip.parent_name())
            }
            None => number_of(&name),
        };
        let row_id = |c: &Clip, of_parent: bool| {
            let n = if of_parent { c.parent_name() } else { c.name() };
            n.split('_').nth(1).map(str::to_owned)
        };
        if self.pressed.is_some() {
            self.get_current_list();
            if let Some(p) = self.current_list() {
                let focus = self.list(p).and_then(|l| l.focus_id()).map(str::to_owned);
                let row = if name.contains("item") {
                    row_id(clip, false)
                } else if name.contains("displayButton") {
                    row_id(clip, true)
                } else {
                    None
                };
                if let Some(id) = row.filter(|id| Some(id) != focus.as_ref()) {
                    self.row_lose_focus(p, &id);
                }
                self.bar_button_hover(btn, true);
            } else {
                match btn {
                    Some(b) if (b as usize) < PAGE_BUTTONS => {
                        if self.current_selection != b.page() as i32 {
                            self.unfocus(b);
                        }
                    }
                    Some(Btn::Cancel) => {
                        let keep = match self.state {
                            page::KEY_BINDINGS => Some(PAST_KEY_BINDINGS),
                            page::SYSTEM_SETTING => Some(PAST_SYSTEM_SETTING),
                            _ => None,
                        };
                        if keep.is_some_and(|s| self.current_selection != s) {
                            self.unfocus(Btn::Cancel);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        if ev == Ev::DragOver {
            let blocked = [Btn::ChangeParameter, Btn::SpecialFeature, Btn::KeyBinding]
                .into_iter()
                .any(|b| btn == Some(b) && self.button(b).disabled);
            if !blocked {
                for b in BUTTONS[..SCREEN_BUTTONS].iter().copied() {
                    self.unfocus(b);
                }
                if self.drop_row().is_none() {
                    self.get_current_list();
                    if let Some(p) = self.current_list() {
                        self.list_receive(p);
                        if name.contains("item") {
                            if let Some(id) = row_id(clip, false) {
                                self.list_set_focus(p, &id, false);
                            }
                            self.control_bar_selected = false;
                        } else if name.contains("displayButton") {
                            if let Some(id) = row_id(clip, true) {
                                self.list_set_focus(p, &id, false);
                            }
                            self.control_bar_selected = false;
                        } else if let Some(b @ (Btn::Cancel | Btn::Confirm | Btn::DefaultSetting)) = btn {
                            self.control_bar_selected = true;
                            self.list_lose(p);
                            self.focus(b);
                        }
                    } else {
                        match btn {
                            Some(b) if (b as usize) < PAGE_BUTTONS => {
                                self.current_selection = b.page() as i32;
                                self.focus(b);
                            }
                            Some(Btn::Cancel) => {
                                match self.state {
                                    page::KEY_BINDINGS => self.current_selection = PAST_KEY_BINDINGS,
                                    page::SYSTEM_SETTING => {
                                        self.current_selection = PAST_SYSTEM_SETTING;
                                    }
                                    _ => {}
                                }
                                self.focus(Btn::Cancel);
                                self.control_bar_selected = true;
                            }
                            _ => {}
                        }
                        if btn != Some(Btn::Cancel) {
                            self.control_bar_selected = false;
                        }
                    }
                }
                // (The three that can be disabled refresh the help only when enabled; blocked ones never get here.)
                self.call_text_refresh(self.state, item);
            }
        }
        if ev == Ev::DragOut {
            if self.drop_row().is_none() {
                self.get_current_list();
                if let Some(p) = self.current_list() {
                    if self.control_bar_selected {
                        self.list_lose(p);
                    } else if (name.contains("displayButton") || name.contains("item"))
                        && let Some(id) = self.list(p).and_then(|l| l.focus_id()).map(str::to_owned)
                    {
                        self.list_set_focus(p, &id, true);
                    }
                }
            }
            match btn {
                Some(b) if (b as usize) < PAGE_BUTTONS => {
                    if self.current_selection == b.page() as i32 {
                        self.focus(b);
                    }
                }
                _ => self.bar_button_hover(btn, false),
            }
        }
        if ev == Ev::Up {
            match btn {
                Some(b @ (Btn::SpecialFeature | Btn::ChangeParameter | Btn::KeyBinding))
                    if self.button(b).disabled =>
                {
                    self.play_sound("error");
                }
                Some(b) if (b as usize) < PAGE_BUTTONS => self.show_page(b.page()),
                Some(Btn::Cancel) => {
                    self.play_sound("cancel");
                    self.on_return(0);
                }
                Some(Btn::Confirm) => {
                    if self.state == page::VIDEO {
                        self.check_video_confirm();
                    } else {
                        self.on_confirm_key();
                    }
                }
                Some(Btn::DefaultSetting) => {
                    self.play_sound("click");
                    self.calls.push(Call::DefaultKey);
                }
                _ if name == "displayButton" => {
                    self.play_sound("click");
                    self.calls.push(Call::ButtonClick(self.state, item));
                }
                _ => {
                    if name.contains("item") && self.control_bar_selected {
                        for b in [Btn::DefaultSetting, Btn::Confirm, Btn::Cancel] {
                            self.unfocus(b);
                        }
                        self.control_bar_selected = false;
                        if let Some(p) = self.current_list() {
                            self.list_receive(p);
                        }
                    }
                    self.play_sound("click");
                }
            }
        }
    }

    /// The control bar's buttons while the mouse leaves one (`leaving`) or a key is held: each keeps its focus
    /// only while the bar has the focus and neither other bar button has it.
    fn bar_button_hover(&mut self, btn: Option<Btn>, held: bool) {
        let Some(b @ (Btn::Cancel | Btn::Confirm | Btn::DefaultSetting)) = btn else { return };
        let others = [Btn::Cancel, Btn::Confirm, Btn::DefaultSetting].into_iter().filter(|&o| o != b);
        let alone = self.control_bar_selected && others.clone().all(|o| !self.button(o).focused);
        if alone {
            self.focus(b);
        } else if held {
            self.unfocus(b);
        }
    }

    // ---- Spinner, SpinnerWithList. ----

    /// Spinner / SpinnerWithList.OnChildMouseEvent: a release on an arrow steps the value; on the list button the
    /// drop-down opens or closes.
    fn spinner_mouse(&mut self, owner: &Clip, clip: &Clip, ev: Ev) {
        if ev != Ev::Up {
            return;
        }
        let Some((p, id)) = self.row_of(owner) else { return };
        let Some(k) = self.spins.iter().position(|s| s.page == p && s.id == id) else { return };
        match clip.name() {
            "rightArrow" => self.spin_step(k, true),
            "leftArrow" => self.spin_step(k, false),
            "openListButton" if self.spins[k].drop_down.is_some() => {
                if self.drop_open(k) {
                    self.close_drop_down(k, None);
                } else {
                    self.open_drop_down(k);
                }
            }
            _ => {}
        }
    }

    /// A drop-down's row: the mouse over it focuses it (SpinnerListItem.Listener_OnMouseOver, the "change"
    /// sound).
    fn drop_item_over(&mut self, item: &Clip) {
        let list = item.parent().parent().dotted();
        let id = item.name().split('_').nth(1).unwrap_or(item.name()).to_owned();
        self.with_list_at(&list, |l, root, m| l.set_focus(root, m, &id, false, &super::spin::drop_looks));
        self.calls.push(Call::Sound("change"));
    }

    /// SpinnerListItem.ConfirmSelect: its spinner's list closed on it, then focused.
    fn drop_item_click(&mut self, item: &Clip) {
        let list = item.parent().parent().dotted();
        let id = item.name().split('_').nth(1).unwrap_or(item.name()).to_owned();
        if let Some(k) = self.spins.iter().position(|s| s.drop_down.as_ref().is_some_and(|l| l.path == list))
        {
            self.close_drop_down(k, id.parse().ok());
            self.spin_changed(k);
        }
        self.with_list_at(&list, |l, root, m| l.set_focus(root, m, &id, false, &super::spin::drop_looks));
    }

    // ---- SpinnerWithBar. ----

    /// SpinnerWithBar.OnChildMouseEvent: a press on an arrow or the bar holds it (one step now, then each frame).
    fn bar_row_mouse(&mut self, owner: &Clip, clip: &Clip, ev: Ev) {
        if ev != Ev::Down {
            return;
        }
        let Some((p, id)) = self.row_of(owner) else { return };
        self.mouse.bar_press =
            Some(BarPress { page: p, id, part: clip.name().to_owned(), since: self.clock_ms });
        self.bar_update(false);
    }

    /// SpinnerWithBar.update: an arrow steps (after 500 ms when repeating), the bar takes the mouse's place —
    /// while the mouse is on the part's click area.
    fn bar_update(&mut self, repeat: bool) {
        let Some(h) = self.mouse.bar_press.clone() else { return };
        if repeat && self.clock_ms - h.since < HOLD_REPEAT_AFTER_MS && h.part != "barItem" {
            return;
        }
        let Some(p) = self.mouse.pos else { return };
        let Some(v) = self.bars.iter().find(|b| b.page == h.page && b.id == h.id).map(|b| b.value) else {
            return;
        };
        let Some(l) = self.list(h.page) else { return };
        let part_path = format!("{}.{}.item_{}.{}", l.path, l.parts.items, h.id, h.part);
        let m = self.movie();
        let at = |s: &EscView, path: &str| {
            s.places_of(&Clip { at: Vec::new(), names: path.split('.').map(str::to_owned).collect() })
        };
        let Some(area) = at(self, &format!("{part_path}.clickArea")) else { return };
        if !self.root.hit_test_bounds(&m, &area, p) {
            return;
        }
        let to = match h.part.as_str() {
            "rightArrow" if v < BAR_MAX => v + 1,
            "leftArrow" if v > 0 => v - 1,
            "barItem" => {
                let Some(bar) = at(self, &part_path) else { return };
                let x = self.root.local_mouse(&bar, p).map_or(0.0, |q| q[0]);
                ((x / BAR_PIXELS_A_STEP) as i32).clamp(0, BAR_MAX)
            }
            _ => return,
        };
        self.bar_set_value(h.page, &h.id, to);
    }

    /// SpinnerWithBar.Listener_OnMouseUp: the hold ends (its keyUpCallBack, when a key hold set one: the list
    /// current again).
    fn bar_mouse_up(&mut self) {
        let Some(h) = self.mouse.bar_press.take() else { return };
        if self.focus_target.as_ref().is_some_and(|(p, id)| *p == h.page && *id == h.id) {
            self.focus_target = None;
            self.current = Some(h.page);
        }
    }

    // ---- Scroll bars. ----

    /// The scroll bar's mouseY (pixels, its own space) for the list at `list`.
    fn scroll_bar_mouse_y(&self, list: &str) -> Option<f32> {
        let p = self.mouse.pos?;
        let at = self.places_of(&Clip {
            at: Vec::new(),
            names: format!("{list}.theScrollbar").split('.').map(str::to_owned).collect(),
        })?;
        self.root.local_mouse(&at, p).map(|q| q[1])
    }

    /// Scrollbar.Listener_OnMouseDown: the click; an arrow held (one step now, then each frame after 500 ms) or
    /// the thumb dragged from where the box was pressed.
    fn scroll_part_down(&mut self, part: &Clip) {
        self.calls.push(Call::Sound("click"));
        let list = part.parent().parent().dotted();
        match part.name() {
            name @ ("upArrow" | "downArrow") => {
                let down = name == "downArrow";
                self.with_list_at(&list, |l, root, m| l.arrow_step(root, m, down));
                self.mouse.scroll_press = Some(ScrollPress::Arrow { list, down, since: self.clock_ms });
            }
            _ => {
                let Some(mouse_y) = self.scroll_bar_mouse_y(&list) else { return };
                let thumb_y = self.root.path(&format!("{list}.theScrollbar.theThumb")).map_or(0.0, Node::y);
                self.mouse.scroll_press = Some(ScrollPress::Thumb { list, mouse_y, thumb_y });
            }
        }
    }

    // ---- KeyboardBindingItem, ControllerBindingItem. ----

    fn key_row_of(&self, row: &Clip) -> Option<(u32, usize)> {
        let (p, id) = self.row_of(row)?;
        Some((p, self.keys.iter().position(|r| r.page == p && r.id == id)?))
    }

    /// KeyboardBindingItem / ControllerBindingItem.OnChildMouseEvent: while the list edits a key the buttons show
    /// only the one being edited; else the mouse over a button makes it the current one (the other let go), and
    /// over / out go on to EscPage.
    fn key_item_mouse(&mut self, owner: &Clip, clip: &Clip, ev: Ev, pair: bool) {
        let Some((p, k)) = self.key_row_of(owner) else { return };
        if self.key_editing(p) {
            let (right, editing) = (self.keys[k].right, self.keys[k].editing);
            if pair {
                self.key_button(k, false, None, Some(false));
                self.key_button(k, true, None, Some(false));
                if editing {
                    self.key_button(k, right, None, Some(true));
                }
            } else {
                self.key_button(k, false, None, Some(editing));
            }
            return;
        }
        match ev {
            Ev::DragOver => {
                if pair {
                    let right = match clip.name() {
                        "displayButton" => Some(false),
                        "displayButton2" => Some(true),
                        _ => None,
                    };
                    if let Some(right) = right {
                        self.keys[k].right = right;
                        let other = self.keys[k].values[usize::from(!right)].clone();
                        self.key_button(k, !right, Some(&other), Some(false));
                    }
                }
                self.page_mouse(clip, Ev::DragOver);
            }
            Ev::DragOut => self.page_mouse(clip, Ev::DragOut),
            _ => {}
        }
    }

    /// Listener_OnMouseClick: the row focused (forced); on a button's click area that button current, focused,
    /// and editing starts (KeyboardBindingItem: either button; ControllerBindingItem: its one).
    fn key_item_click(&mut self, row: &Clip, pair: bool) {
        let Some((p, k)) = self.key_row_of(row) else { return };
        let id = self.keys[k].id.clone();
        let m = self.movie();
        let on = |s: &EscView, button: &str| {
            let names: Vec<String> =
                row.names.iter().cloned().chain([button.to_owned(), "clickArea".into()]).collect();
            let c = Clip { at: Vec::new(), names };
            match (s.places_of(&c), s.mouse.pos) {
                (Some(at), Some(pos)) => s.root.hit_test_bounds(&m, &at, pos),
                _ => false,
            }
        };
        let side = if on(self, "displayButton") {
            Some(false)
        } else if pair && on(self, "displayButton2") {
            Some(true)
        } else {
            None
        };
        match side {
            Some(right) => {
                if pair {
                    self.keys[k].right = right;
                    let other = self.keys[k].values[usize::from(!right)].clone();
                    self.key_button(k, !right, Some(&other), Some(false));
                }
                self.list_set_focus(p, &id, true);
                self.key_button(k, right, None, Some(true));
                self.key_start_editing(p);
            }
            None => {
                if pair {
                    self.keys[k].right = false;
                }
                self.list_set_focus(p, &id, true);
            }
        }
    }
}

impl Btn {
    /// The page a page button shows (its selection).
    pub(super) fn page(self) -> u32 {
        match self {
            Btn::Resume => page::RESUME,
            Btn::SystemSetting => page::SYSTEM_SETTING,
            Btn::SpecialFeature => page::SPECIAL_FEATURE,
            Btn::ChangeParameter => page::CHANGE_PARAMETER,
            Btn::Quit => page::QUIT,
            Btn::Audio => page::AUDIO,
            Btn::Video => page::VIDEO,
            Btn::KeyBinding => page::KEY_BINDINGS,
            Btn::Game => page::GAME,
            Btn::Keyboard => page::KEYBOARD,
            Btn::Controller => page::CONTROLLER,
            _ => page::NONE,
        }
    }
}
