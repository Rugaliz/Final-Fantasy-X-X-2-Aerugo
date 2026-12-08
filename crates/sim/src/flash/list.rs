//! The movies' list (components.List over VerticalContainer, its Navigator and its Scrollbar), hand-ported for the
//! keyboard and pad: rows of their own heights stacked from the scroll (startPadding), the focused row kept inside
//! the shown height, the scroll bar's thumb. The rows' own looks (what a focused row shows) are their callers'.
//! Trace: re/spec/escmenu.md (the Esc menu's lists), re/spec/saveload.md.

use super::{Movie, Node};

/// The scroll bar (components.Scrollbar): its arrows' height, the thumb's least height, what SetScrollbarHeight
/// takes off the bar for the box and moves it down by.
const ARROW_HEIGHT: f32 = 1.0;
const MIN_THUMB_HEIGHT: f32 = 40.0;
const SCROLL_BOX_TAKEN: f32 = 72.0;
const SCROLL_BAR_DOWN: f32 = 20.0;

/// The list's paddings (List's fields; the movie's lists keep the defaults but the mask's height padding).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paddings {
    pub mask_height: f32,
    pub mask_x: f32,
    pub mask_width: f32,
    pub mask_y: f32,
    pub scrollbar_x: f32,
    pub scrollbar_y: f32,
    pub scrollbar_height: f32,
}

impl Paddings {
    /// List's defaults, with its mask height padding.
    pub const fn with_mask_height(mask_height: f32) -> Paddings {
        Paddings {
            mask_height,
            mask_x: -80.0,
            mask_width: -80.0,
            mask_y: 0.0,
            scrollbar_x: -30.0,
            scrollbar_y: -5.0,
            scrollbar_height: 16.0,
        }
    }
}

/// The names of a list's parts: its rows' container, its mask, its box (List: theitems / themask / thelistbox;
/// SpinnerList: theItems / theListMask / theListbox).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    pub items: &'static str,
    pub mask: &'static str,
    pub list_box: &'static str,
}

impl Parts {
    pub const LIST: Parts = Parts { items: "theitems", mask: "themask", list_box: "thelistbox" };
    pub const SPINNER_LIST: Parts = Parts { items: "theItems", mask: "theListMask", list_box: "theListbox" };
}

impl Default for Parts {
    fn default() -> Self {
        Parts::LIST
    }
}

/// A row: its name in the list ("item_<id>"), the id the navigator keeps, its height (getHeight).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub height: f32,
}

impl Row {
    pub fn name(&self) -> String {
        format!("item_{}", self.id)
    }
}

/// A list's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListBox {
    /// The List clip's path from the view's root, and its parts' names.
    pub path: String,
    pub parts: Parts,
    pub rows: Vec<Row>,
    /// The navigator's selection and the focused row (−1 / none: nothing).
    pub selected: Option<usize>,
    pub focus: Option<usize>,
    /// A focus asked for before its row came (focusCacheId).
    focus_cache: Option<String>,
    /// The list has the focus (Widget's focused state).
    pub focused: bool,
    /// The scroll (startPadding), the shown height, VerticalContainer's padding between rows.
    pub start_padding: f32,
    pub display_height: f32,
    pub padding: f32,
    /// The scroll bar's box height and the thumb's place (−1 none yet).
    scrollbox_height: f32,
    thumb_percent: f32,
}

impl ListBox {
    /// List.onLoaded with the box made `listbox_height` high, enableScrollbar and setMaskAndRootSize (in the order
    /// the pages' onLoaded call them).
    pub fn set_up(
        root: &mut Node,
        m: &Movie,
        path: &str,
        listbox_height: f32,
        pads: Paddings,
        parts: Parts,
    ) -> ListBox {
        let box_name = parts.list_box;
        let mut l = ListBox { path: path.to_owned(), parts, thumb_percent: -1.0, ..ListBox::default() };
        let Some(list) = root.path_mut(path) else {
            log::error!("GAP: the movie has no list {path}");
            return l;
        };
        if let Some(b) = list.child_mut(box_name) {
            b.set_height(m, listbox_height);
        }
        let (bx, by, bw, bh) =
            list.child(box_name).map_or((0.0, 0.0, 0.0, 0.0), |b| (b.x(), b.y(), b.width(m), b.height(m)));
        // enableScrollbar: "ScrollBar" at (box width + x padding, the rows' y + y padding), its height the box's
        // less the height padding (Bind sets them before the bar's onLoaded).
        let items_y = list.child(parts.items).map_or(0.0, Node::y);
        if let Some(mut bar) = Node::of_class(m, "ScrollBar") {
            bar.name = "theScrollbar".into();
            bar.set_x(bw + pads.scrollbar_x);
            bar.set_y(items_y + pads.scrollbar_y);
            bar.set_height(m, bh - pads.scrollbar_height);
            // Scrollbar.onLoaded: the box to the bar's height, the scale undone, SetScrollbarHeight (the bar 20
            // down, the box 72 shorter, the down arrow under it).
            let h = bar.height(m);
            if let Some(b) = bar.child_mut("theScrollBox") {
                b.set_height(m, h);
            }
            bar.matrix.d = 1.0;
            let h = bar.height(m);
            bar.set_y(bar.y() + SCROLL_BAR_DOWN);
            l.scrollbox_height = h - SCROLL_BOX_TAKEN;
            if let Some(b) = bar.child_mut("theScrollBox") {
                b.set_height(m, h - SCROLL_BOX_TAKEN);
            }
            if let Some(d) = bar.child_mut("downArrow") {
                d.set_y(h - SCROLL_BOX_TAKEN + 4.0);
            }
            bar.visible = false;
            list.add_child(bar);
        }
        // setMaskAndRootSize.
        if let Some(mask) = list.child_mut(parts.mask) {
            mask.set_x(bx + pads.mask_x);
            mask.set_y(by + pads.mask_y);
            mask.set_width(m, bw - pads.mask_width);
            mask.set_height(m, bh - pads.mask_height);
            mask.is_mask = true;
        }
        if let Some(items) = list.child_mut(parts.items) {
            items.mask = Some(parts.mask.into());
        }
        let mask_h = list.child(parts.mask).map_or(0.0, |k| k.height(m));
        l.display_height = mask_h - pads.mask_y - pads.mask_height;
        l
    }

    fn items<'a>(&self, root: &'a mut Node) -> Option<&'a mut Node> {
        root.path_mut(&format!("{}.{}", self.path, self.parts.items))
    }

    /// The row node of row `k`.
    pub fn row_node<'a>(&self, root: &'a mut Node, k: usize) -> Option<&'a mut Node> {
        let name = self.rows.get(k)?.name();
        self.items(root)?.child_mut(&name)
    }

    /// AddListItem / Container.add: the row (replacing one of its name; a new one under the others), the
    /// navigator's option, the first selected when `select` and it is the only one; then the rows' places, a
    /// focus asked for before, the scroll bar.
    pub fn add(&mut self, root: &mut Node, m: &Movie, id: &str, mut node: Node, height: f32, select: bool) {
        node.name = format!("item_{id}");
        match self.rows.iter().position(|r| r.id == id) {
            Some(k) => self.rows[k].height = height,
            None => self.rows.push(Row { id: id.to_owned(), height }),
        }
        if select && self.rows.len() == 1 {
            self.selected = Some(0);
        }
        if let Some(items) = self.items(root) {
            items.children.retain(|c| c.name != node.name);
            items.add_child_under(node);
        }
        // onItemLoad (the row loads at once): VerticalContainer's places, the cached focus, the bar.
        self.realize_positions(root);
        if let Some(id) = self.focus_cache.clone()
            && self.rows.iter().any(|r| r.id == id)
        {
            self.focus_cache = None;
            self.set_focus(root, m, &id, false, &|_, _, _| {});
        }
        self.resize_scrollbar(root, m);
    }

    /// clear (Container's rows gone, the scroll back, the bar hidden).
    pub fn clear(&mut self, root: &mut Node) {
        self.rows.clear();
        self.selected = None;
        self.focus = None;
        self.focus_cache = None;
        self.start_padding = 0.0;
        if let Some(items) = self.items(root) {
            items.children.retain(|c| c.depth < super::DYNAMIC_DEPTH);
        }
        if let Some(bar) = root.path_mut(&format!("{}.theScrollbar", self.path)) {
            bar.visible = false;
        }
    }

    /// The focused row's id.
    pub fn focus_id(&self) -> Option<&str> {
        self.focus.and_then(|k| self.rows.get(k)).map(|r| r.id.as_str())
    }

    /// setFocus(id, force): the row focused (`looks` shows a row's focus, on or off), the scroll keeping it in;
    /// a row not there yet is kept for when it comes. Whether the focus moved.
    pub fn set_focus(
        &mut self,
        root: &mut Node,
        m: &Movie,
        id: &str,
        force: bool,
        looks: &dyn Fn(&Movie, &mut Node, bool),
    ) -> bool {
        self.focus_cache = Some(id.to_owned());
        let Some(k) = self.rows.iter().position(|r| r.id == id) else { return false };
        if self.focus != Some(k) || force {
            self.selected = Some(k);
            if let Some(n) = self.focus.and_then(|o| self.row_node(root, o)) {
                looks(m, n, false);
            }
            self.focus = Some(k);
            if let Some(n) = self.row_node(root, k) {
                looks(m, n, true);
            }
            self.notify_selected_index_changed(root, m);
            return true;
        }
        self.realize_positions(root);
        false
    }

    /// SpinnerList.confirmSelect(id, force): as setFocus, but the row newly focused is not shown focused (its
    /// ConfirmSelect follows, the caller's). Whether the row was confirmed.
    pub fn confirm_select(
        &mut self,
        root: &mut Node,
        m: &Movie,
        id: &str,
        force: bool,
        looks: &dyn Fn(&Movie, &mut Node, bool),
    ) -> bool {
        let Some(k) = self.rows.iter().position(|r| r.id == id) else {
            self.focus_cache = Some(id.to_owned());
            return false;
        };
        if self.focus != Some(k) || force {
            self.selected = Some(k);
            if let Some(n) = self.focus.and_then(|o| self.row_node(root, o)) {
                looks(m, n, false);
            }
            self.focus = Some(k);
            self.focus_cache = Some(id.to_owned());
            self.notify_selected_index_changed(root, m);
            return true;
        }
        self.realize_positions(root);
        false
    }

    /// nextItem / prevItem (the navigator stops at the ends): whether the focus moved (true with no rows).
    pub fn step(
        &mut self,
        root: &mut Node,
        m: &Movie,
        next: bool,
        looks: &dyn Fn(&Movie, &mut Node, bool),
    ) -> bool {
        if self.rows.is_empty() {
            return true;
        }
        let before = self.selected.map_or(-1, |s| s as i64);
        let n = self.rows.len() as i64;
        let after = if next {
            let a = before + 1;
            if a == n { a - 1 } else { a }
        } else {
            let a = before - 1;
            if a < 0 { a + 1 } else { a }
        };
        self.selected = usize::try_from(after).ok();
        if after != before
            && let Some(id) = self.selected.map(|s| self.rows[s].id.clone())
        {
            self.set_focus(root, m, &id, false, looks);
            return true;
        }
        false
    }

    /// onReceiveFocus: the list focused; with a selection, its row focused again.
    pub fn receive_focus(&mut self, root: &mut Node, m: &Movie, looks: &dyn Fn(&Movie, &mut Node, bool)) {
        self.focused = true;
        if let Some(s) = self.selected {
            let id = self.rows[s].id.clone();
            self.set_focus(root, m, &id, false, looks);
            if let Some(n) = self.row_node(root, s) {
                looks(m, n, true);
            }
        }
    }

    /// onLoseFocus: the list and its selected row lose the focus.
    pub fn lose_focus(&mut self, root: &mut Node, m: &Movie, looks: &dyn Fn(&Movie, &mut Node, bool)) {
        self.focused = false;
        if let Some(n) = self.selected.and_then(|s| self.row_node(root, s)) {
            looks(m, n, false);
        }
    }

    /// getTotalHeight(from, to): the rows' heights and the padding between them.
    pub fn total_height(&self, from: usize, to: usize) -> f32 {
        let to = if to == 0 { self.rows.len() } else { to };
        let mut h = 0.0;
        for k in from..to.min(self.rows.len()) {
            h += self.rows[k].height;
            if k + 1 < to {
                h += self.padding;
            }
        }
        h
    }

    /// NotifySelectedIndexChanged: the scroll moved to keep the focused row inside; the thumb.
    fn notify_selected_index_changed(&mut self, root: &mut Node, m: &Movie) {
        let Some(k) = self.focus_cache.as_ref().and_then(|id| self.rows.iter().position(|r| &r.id == id))
        else {
            return;
        };
        let Some(f) = self.focus else { return };
        let row_h = self.rows[f].height + self.padding;
        let total = self.total_height(0, 0);
        let before = self.start_padding;
        let top = if k == 0 { 0.0 } else { self.total_height(0, k) } + self.start_padding;
        if total > self.display_height {
            if top < 0.0 {
                self.start_padding -= top;
            } else if top + row_h > self.display_height {
                self.start_padding -= top + row_h - self.display_height;
            }
        }
        self.set_thumb(root, m, self.window_percent());
        if self.start_padding != before {
            self.realize_positions(root);
        }
    }

    fn window_percent(&self) -> f32 {
        -self.start_padding / (self.total_height(0, 0) - self.display_height)
    }

    /// VerticalContainer.realizePositions (top aligned): rows down from the scroll, those far outside left off.
    pub fn realize_positions(&mut self, root: &mut Node) {
        let (mut y, shown, pad) = (self.start_padding, self.display_height, self.padding);
        let rows = self.rows.clone();
        let Some(items) = self.items(root) else { return };
        for r in &rows {
            if let Some(n) = items.child_mut(&r.name()) {
                n.set_y(y);
                n.visible = !(y > shown + 50.0 || y < -r.height - 50.0);
            }
            y += r.height + pad;
        }
    }

    /// Scrollbar.Resize: hidden while the rows fit, else the thumb sized to what shows.
    fn resize_scrollbar(&mut self, root: &mut Node, m: &Movie) {
        let total = self.total_height(0, 0);
        let scroll_h = self.scrollbox_height - 2.0 * ARROW_HEIGHT;
        let selected = self.selected.map_or(-1.0, |s| s as f32);
        let percent = self.thumb_percent;
        let Some(bar) = root.path_mut(&format!("{}.theScrollbar", self.path)) else { return };
        if total < scroll_h || scroll_h <= 0.0 {
            bar.visible = false;
            return;
        }
        bar.visible = true;
        let thumb_h = (scroll_h * scroll_h / total).max(MIN_THUMB_HEIGHT);
        if let Some(t) = bar.child_mut("theThumb") {
            t.set_height(m, thumb_h);
            t.set_y(ARROW_HEIGHT + selected * thumb_h);
        }
        if percent >= 0.0 {
            self.set_thumb(root, m, percent);
        }
    }

    /// The scroll bar's thumb (its y and height in pixels).
    fn thumb(&self, root: &Node, m: &Movie) -> (f32, f32) {
        root.path(&format!("{}.theScrollbar.theThumb", self.path))
            .map_or((0.0, 0.0), |t| (t.y(), t.height(m)))
    }

    /// Scrollbar.GetPercentShownByThumb.
    fn percent_shown_by_thumb(&self, root: &Node, m: &Movie) -> f32 {
        let (y, h) = self.thumb(root, m);
        (y - ARROW_HEIGHT) / (self.scrollbox_height - h - 2.0 * ARROW_HEIGHT)
    }

    /// List.SetWindow(percent): the scroll at that share of what does not show.
    pub fn set_window(&mut self, root: &mut Node, p: f32) {
        let before = self.start_padding;
        self.start_padding = -(p * (self.total_height(0, 0) - self.display_height));
        if self.start_padding != before {
            self.realize_positions(root);
        }
    }

    /// Scrollbar.ClickArrow (the wheel): a third of the thumb's share on, down or up.
    pub fn click_arrow(&mut self, root: &mut Node, m: &Movie, down: bool) {
        let p = self.percent_shown_by_thumb(root, m);
        let (_, h) = self.thumb(root, m);
        let step = h / (self.scrollbox_height - (h - 2.0 * ARROW_HEIGHT)) / 3.0;
        let to = if down { p + step } else { p - step }.clamp(0.0, 1.0);
        self.set_window(root, to);
        self.set_thumb(root, m, to);
    }

    /// Scrollbar.updateKeyDown (an arrow held): the window to the thumb, then a tenth on, down or up.
    pub fn arrow_step(&mut self, root: &mut Node, m: &Movie, down: bool) {
        let p = self.percent_shown_by_thumb(root, m);
        self.set_window(root, p);
        let to = if down { (p + 0.1).min(1.0) } else { (p - 0.1).max(0.0) };
        self.set_window(root, to);
        self.set_thumb(root, m, to);
    }

    /// Scrollbar.onUpdate (the thumb dragged): the thumb at `y` (kept between the arrows), the window to it.
    pub fn drag_thumb(&mut self, root: &mut Node, m: &Movie, y: f32) {
        let (_, h) = self.thumb(root, m);
        let y = y.max(ARROW_HEIGHT).min(self.scrollbox_height - ARROW_HEIGHT - h);
        if let Some(t) = root.path_mut(&format!("{}.theScrollbar.theThumb", self.path)) {
            t.set_y(y);
        }
        let p = self.percent_shown_by_thumb(root, m);
        self.set_window(root, p);
    }

    /// Scrollbar.SetThumbAtPercent.
    fn set_thumb(&mut self, root: &mut Node, m: &Movie, p: f32) {
        let p = if p.is_nan() { 0.0 } else { p.clamp(0.0, 1.0) };
        let box_h = self.scrollbox_height;
        self.thumb_percent = p;
        if let Some(t) = root.path_mut(&format!("{}.theScrollbar.theThumb", self.path)) {
            let th = t.height(m);
            t.set_y(ARROW_HEIGHT + p * (box_h - th - 2.0 * ARROW_HEIGHT));
        }
    }
}
