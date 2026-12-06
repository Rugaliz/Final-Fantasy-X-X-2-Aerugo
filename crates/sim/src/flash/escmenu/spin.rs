//! The Esc menu's spinner rows — components.Spinner and SpinnerWithList with its drop-down (a SpinnerList of
//! SpinnerListItem rows) — and the video page built on them: addVideoPageItem, checkVideoConfirm, onConfirmKey,
//! checkMutualMSAAHDAO. Trace: re/spec/escmenu.md ("Video page").

use super::{Btn, ButtonState, Call, EscView, page, scripts};
use crate::flash::list::{ListBox, Paddings, Parts};
use crate::flash::{Movie, Node};

/// SpinnerListItem.getHeight; the drop-down shows at most seven rows, its background 80 taller; its place open
/// (under its row) and shut.
const DROP_ROW_HEIGHT: f32 = 38.0;
const DROP_ROWS_SHOWN: usize = 7;
const DROP_BG_EXTRA: f32 = 80.0;
const DROP_OPEN_Y: f32 = 38.0;
const DROP_SHUT_Y: f32 = -310.0;
/// SpinnerList's paddings (its constructor's; the rest List's).
const DROP_PADDINGS: Paddings = Paddings {
    mask_height: 0.0,
    mask_x: -80.0,
    mask_width: -80.0,
    mask_y: 0.0,
    scrollbar_x: -30.0,
    scrollbar_y: 0.0,
    scrollbar_height: 10.0,
};
/// The video rows checkMutualMSAAHDAO looks at (VideoSettingOptionMSAA / VideoSettingOptionHDAO).
const VIDEO_MSAA: usize = 7;
const VIDEO_HDAO: usize = 11;

/// A Spinner or SpinnerWithList row (initData, initValue, the index shown, initDefault; a SpinnerWithList's
/// drop-down).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SpinRow {
    pub page: u32,
    pub id: String,
    pub data: Vec<String>,
    pub init_value: String,
    pub index: usize,
    pub default: i32,
    pub drop_down: Option<ListBox>,
}

/// A drop-down row's focus as it shows (SpinnerListItem: its highlight).
fn drop_looks(_: &Movie, n: &mut Node, on: bool) {
    if let Some(h) = n.child_mut("selectionHighlightMC") {
        h.visible = on;
    }
}

impl EscView {
    fn row_path(&self, p: u32, id: &str) -> Option<String> {
        let l = self.list(p)?;
        Some(format!("{}.{}.item_{id}", l.path, l.parts.items))
    }

    fn spin(&self, p: u32, id: &str) -> Option<usize> {
        self.spins.iter().position(|s| s.page == p && s.id == id)
    }

    /// The value shown on a spinner row (setValue).
    fn spin_show(&mut self, k: usize) {
        let (p, id) = (self.spins[k].page, self.spins[k].id.clone());
        let text = self.spins[k].data.get(self.spins[k].index).cloned().unwrap_or_default();
        let Some(path) = self.row_path(p, &id) else { return };
        let mut node = match self.root.path_mut(&format!("{path}.displayValue")) {
            Some(n) => std::mem::replace(n, Node::empty("")),
            None => return,
        };
        self.set_holder_text(&mut node, &text, None, None);
        if let Some(n) = self.root.path_mut(&format!("{path}.displayValue")) {
            *n = node;
        }
    }

    /// addVideoPageItem(index, class, label, value, data, default): a "spinnerWithBar" (brightness), "spinner" or
    /// "spinnerWithList" row (Spinner.onLoaded: its label and value, the index of the value in its data;
    /// SpinnerWithList also its drop-down, made the frame after: at most seven rows shown, one per value, the
    /// current one focused and selected).
    pub fn add_video_page_item(
        &mut self,
        index: i32,
        class: &str,
        label: &str,
        value: &str,
        data: &[String],
        default: i32,
    ) {
        if class == "spinnerWithBar" {
            self.add_bar_row(page::VIDEO, index, class, label, value, default, "");
            return;
        }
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
        if let Some(h) = row.child_mut("displayValue") {
            self.set_holder_text(h, value, None, None);
        }
        let with_list = class == "spinnerWithList";
        // Spinner: the first data equal to the value; SpinnerWithList.onInit: the last.
        let same = |i: &usize| data[*i] == value;
        let at = if with_list { (0..data.len()).rev().find(same) } else { (0..data.len()).find(same) };
        let id = index.to_string();
        self.spins.retain(|s| !(s.page == page::VIDEO && s.id == id));
        self.spins.push(SpinRow {
            page: page::VIDEO,
            id: id.clone(),
            data: data.to_vec(),
            init_value: value.to_owned(),
            index: at.unwrap_or(0),
            default,
            drop_down: None,
        });
        self.with_list(page::VIDEO, |l, root, m| {
            l.add(root, m, &id, row, super::SPINNER_BUTTON_HEIGHT, false)
        });
        if with_list {
            self.make_drop_down(page::VIDEO, &id);
        }
    }

    /// SpinnerWithList.onInit: the drop-down's box (seven rows at most), background, scroll bar and mask, its rows,
    /// the current one focused (setFocus) and shown.
    fn make_drop_down(&mut self, p: u32, id: &str) {
        let Some(k) = self.spin(p, id) else { return };
        let Some(path) = self.row_path(p, id).map(|r| format!("{r}.body")) else { return };
        let m = self.movie();
        let n = self.spins[k].data.len();
        let h = n.min(DROP_ROWS_SHOWN) as f32 * DROP_ROW_HEIGHT;
        if let Some(bg) = self.root.path_mut(&format!("{path}.bg")) {
            bg.set_height(&m, h + DROP_BG_EXTRA);
        }
        let mut l = ListBox::set_up(&mut self.root, &m, &path, h, DROP_PADDINGS, Parts::SPINNER_LIST);
        l.receive_focus(&mut self.root, &m, &drop_looks);
        for (i, v) in self.spins[k].data.clone().iter().enumerate() {
            let Some(mut item) = Node::of_class(&m, "spinnerListItem") else {
                log::error!("GAP: the Esc menu's movie has no spinnerListItem");
                break;
            };
            scripts(&m, &mut item);
            if let Some(hl) = item.child_mut("selectionHighlightMC") {
                hl.visible = false;
            }
            if let Some(d) = item.child_mut("displayValue") {
                self.set_holder_text(d, v, None, None);
            }
            l.add(&mut self.root, &m, &i.to_string(), item, DROP_ROW_HEIGHT, false);
        }
        let at = self.spins[k].index.to_string();
        l.set_focus(&mut self.root, &m, &at, false, &drop_looks);
        self.spins[k].drop_down = Some(l);
        self.spin_show(k);
    }

    /// Whether a SpinnerWithList's drop-down is open (IsOpened: shown).
    pub(super) fn drop_open(&self, k: usize) -> bool {
        let s = &self.spins[k];
        s.drop_down.as_ref().and_then(|l| self.root.path(&l.path)).is_some_and(|n| n.visible)
    }

    /// The open list's button shown focused or not.
    fn open_button(&mut self, p: u32, id: &str, on: bool) {
        let m = self.movie();
        let label = ButtonState { focused: on, selected: on, disabled: false }.label();
        if let Some(path) = self.row_path(p, id)
            && let Some(b) = self.root.path_mut(&format!("{path}.openListButton.theButton"))
        {
            b.goto_label(&m, label, true);
        }
    }

    /// openList: the drop-down becomes the current list, shown under the row, focused on the value; its button
    /// focused.
    pub(super) fn open_drop_down(&mut self, k: usize) {
        let (p, id) = (self.spins[k].page, self.spins[k].id.clone());
        let m = self.movie();
        let Some(mut l) = self.spins[k].drop_down.take() else { return };
        if let Some(n) = self.root.path_mut(&l.path) {
            n.set_y(DROP_OPEN_Y);
            n.visible = true;
        }
        l.receive_focus(&mut self.root, &m, &drop_looks);
        l.set_focus(&mut self.root, &m, &self.spins[k].index.to_string(), false, &drop_looks);
        self.spins[k].drop_down = Some(l);
        self.open_button(p, &id, true);
        self.drop_current = Some((p, id));
    }

    /// closeList(index): the index taken (when given), the page's list current again, the drop-down hidden and
    /// shut, its button let go.
    pub(super) fn close_drop_down(&mut self, k: usize, index: Option<usize>) {
        let (p, id) = (self.spins[k].page, self.spins[k].id.clone());
        if let Some(i) = index {
            self.spins[k].index = i;
            self.spin_show(k);
        }
        self.drop_current = None;
        self.current = Some(p);
        if let Some(path) = self.spins[k].drop_down.as_ref().map(|l| l.path.clone())
            && let Some(n) = self.root.path_mut(&path)
        {
            n.visible = false;
            n.set_y(DROP_SHUT_Y);
        }
        self.open_button(p, &id, false);
    }

    /// SpinnerWithList.confirmSelect(i): the drop-down's confirmSelect (a new row: its ConfirmSelect closes the
    /// list on it and focuses it), the index, the value shown.
    fn spin_confirm_select(&mut self, k: usize, i: usize) {
        let m = self.movie();
        if let Some(mut l) = self.spins[k].drop_down.take() {
            let confirmed = l.confirm_select(&mut self.root, &m, &i.to_string(), false, &drop_looks);
            self.spins[k].drop_down = Some(l);
            if confirmed {
                self.close_drop_down(k, Some(i));
                if let Some(mut l) = self.spins[k].drop_down.take() {
                    l.set_focus(&mut self.root, &m, &i.to_string(), false, &drop_looks);
                    self.spins[k].drop_down = Some(l);
                }
            }
        }
        self.spins[k].index = i;
        self.spin_show(k);
    }

    /// onIncrease / onDecrease: the next or previous value, round past either end.
    pub(super) fn spin_step(&mut self, k: usize, increase: bool) {
        let n = self.spins[k].data.len();
        if n == 0 {
            return;
        }
        let i = self.spins[k].index;
        let to = if increase {
            if i + 1 < n { i + 1 } else { 0 }
        } else if i > 0 {
            i - 1
        } else {
            n - 1
        };
        if self.spins[k].drop_down.is_some() {
            self.spin_confirm_select(k, to);
        } else {
            self.spins[k].index = to;
            self.spin_show(k);
        }
    }

    /// A spinner row's onRefresh (the initValue's index — the last one equal — shown again).
    pub(super) fn refresh_spins(&mut self, p: u32) {
        for k in 0..self.spins.len() {
            if self.spins[k].page != p {
                continue;
            }
            let s = &self.spins[k];
            if let Some(i) = (0..s.data.len()).rev().find(|&i| s.data[i] == s.init_value) {
                self.spins[k].index = i;
            }
            if self.spins[k].drop_down.is_some() {
                let i = self.spins[k].index;
                self.spin_confirm_select(k, i);
            } else {
                self.spin_show(k);
            }
        }
    }

    /// onConfirm: the shown value becomes the initValue.
    pub(super) fn confirm_spins(&mut self, p: u32) {
        for s in self.spins.iter_mut().filter(|s| s.page == p) {
            s.init_value = s.data.get(s.index).cloned().unwrap_or_default();
        }
    }

    /// setAsDefault: a default other than −1 taken.
    pub(super) fn default_spins(&mut self, p: u32) {
        for k in 0..self.spins.len() {
            let s = &self.spins[k];
            if s.page != p || s.default == -1 {
                continue;
            }
            let i = s.default as usize;
            if self.spins[k].drop_down.is_some() {
                self.spin_confirm_select(k, i);
            } else {
                self.spins[k].index = i;
                self.spin_show(k);
            }
        }
    }

    /// The rows' getValue in the list's order (a spinner its index, a bar its value).
    pub(super) fn row_values(&self, p: u32) -> Vec<i32> {
        let Some(l) = self.list(p) else { return Vec::new() };
        l.rows
            .iter()
            .map(|r| {
                if let Some(s) = self.spins.iter().find(|s| s.page == p && s.id == r.id) {
                    s.index as i32
                } else {
                    self.bars.iter().find(|b| b.page == p && b.id == r.id).map_or(0, |b| b.value)
                }
            })
            .collect()
    }

    /// The spinner row focused on page `p` (its place in `spins`).
    pub(super) fn focused_spin(&self, p: u32) -> Option<usize> {
        let id = self.list(p)?.focus_id()?;
        self.spin(p, id)
    }

    /// The open drop-down (its row's place in `spins`).
    pub(super) fn drop_row(&self) -> Option<usize> {
        let (p, id) = self.drop_current.as_ref()?;
        self.spin(*p, id)
    }

    /// The drop-down's next / previous row: whether it moved.
    pub(super) fn drop_step(&mut self, k: usize, next: bool) -> bool {
        let m = self.movie();
        let Some(mut l) = self.spins[k].drop_down.take() else { return false };
        l.receive_focus(&mut self.root, &m, &drop_looks);
        let moved = l.step(&mut self.root, &m, next, &drop_looks);
        self.spins[k].drop_down = Some(l);
        moved
    }

    /// Confirm in the open drop-down: SpinnerList.confirmSelect(the focused row, forced) → its ConfirmSelect:
    /// the list closed on it.
    pub(super) fn drop_confirm(&mut self, k: usize) {
        let m = self.movie();
        let Some(mut l) = self.spins[k].drop_down.take() else { return };
        let id = l.focus_id().unwrap_or("0").to_owned();
        let confirmed = l.confirm_select(&mut self.root, &m, &id, true, &drop_looks);
        self.spins[k].drop_down = Some(l);
        if confirmed {
            let i = id.parse().unwrap_or(0);
            self.close_drop_down(k, Some(i));
            if let Some(mut l) = self.spins[k].drop_down.take() {
                l.set_focus(&mut self.root, &m, &id, false, &drop_looks);
                self.spins[k].drop_down = Some(l);
            }
        }
    }

    /// videoSettingMSAAHDAOPopUpMessageInit(on Direct3D 10, the MSAA message, the HDAO message).
    pub fn video_setting_msaa_hdao_popup_message_init(&mut self, d3d10: bool, msaa: &str, hdao: &str) {
        self.msaa_hdao = (d3d10, msaa.to_owned(), hdao.to_owned());
    }

    /// checkMutualMSAAHDAO (each frame): on Direct3D 10 hardware MSAA and HDAO do not go together: the one
    /// just set turns the other off, with its message.
    pub(super) fn check_mutual_msaa_hdao(&mut self) {
        if !self.msaa_hdao.0
            || self.current != Some(page::VIDEO)
            || !self.list(page::VIDEO).is_some_and(|l| l.focused)
        {
            return;
        }
        let Some(sel) = self.list(page::VIDEO).and_then(|l| l.selected) else { return };
        let at = |v: &EscView, row: usize| v.spin(page::VIDEO, &row.to_string());
        let (Some(msaa), Some(hdao)) = (at(self, VIDEO_MSAA), at(self, VIDEO_HDAO)) else { return };
        if self.spins[msaa].index == 0 || self.spins[hdao].index == 0 {
            return;
        }
        if sel == VIDEO_MSAA {
            let text = self.msaa_hdao.1.clone();
            self.show_popup_std(&text);
            self.spins[hdao].index = 0;
            self.spin_show(hdao);
        } else if sel == VIDEO_HDAO {
            let text = self.msaa_hdao.2.clone();
            self.show_popup_std(&text);
            self.spins[msaa].index = 0;
            self.spin_show(msaa);
        }
    }

    /// checkVideoConfirm: the video rows' values to the game the next frame (EscMenuOnConfirmKey).
    pub(super) fn check_video_confirm(&mut self) {
        self.current = Some(page::VIDEO);
        let values = self.row_values(page::VIDEO);
        self.next_frame.push(Call::VideoConfirm(values));
    }

    /// onConfirmKey (the game's, after its "apply?" yes, or the keyboard / controller pages' OK): the rows keep
    /// their values, the game gets them the next frame (EscMenuAudioSettingRefresh / VideoSettingRefresh / …),
    /// OK focused when the bar has the focus, then back to the page above (onReturn(1)).
    pub fn on_confirm_key(&mut self) {
        self.play_sound("click");
        if matches!(self.state, page::AUDIO | page::VIDEO) {
            self.current = Some(self.state);
        }
        let mut back = true;
        if let Some(p) = self.current {
            let values = self.row_values(p);
            // The key rows: every row needs its first key, else the game warns and the page stays.
            let complete = !matches!(p, page::KEYBOARD | page::CONTROLLER)
                || self.key_values(p).iter().all(|v| !v.split('\n').next().unwrap_or("").is_empty());
            if complete {
                self.confirm_rows(p);
            }
            match p {
                page::AUDIO | page::VIDEO => self.next_frame.push(Call::SettingRefresh(p, values)),
                page::KEYBOARD | page::CONTROLLER if complete => {
                    let keys = self.key_values(p);
                    self.next_frame.push(Call::KeyRefresh(p, keys));
                }
                page::KEYBOARD | page::CONTROLLER => {
                    back = false;
                    self.next_frame.push(Call::KeyIncomplete(p));
                }
                // (EscMenuChangeParamRefresh: no native answers it.)
                _ => {}
            }
            if self.control_bar_selected {
                self.focus(Btn::Confirm);
                self.unfocus(Btn::Cancel);
                self.unfocus(Btn::DefaultSetting);
            }
        }
        if back {
            self.on_return(1);
        }
    }
}

/// A video row's focus as it shows (Spinner / SpinnerWithList / SpinnerWithBar: the highlight; a
/// SpinnerWithList losing it closes its drop-down).
pub(super) fn video_looks(m: &Movie, n: &mut Node, on: bool) {
    if let Some(h) = n.child_mut("selectionHighlightMC") {
        h.visible = on;
    }
    if !on && let Some(body) = n.child_mut("body") {
        body.visible = false;
        body.set_y(DROP_SHUT_Y);
        let label = ButtonState::default().label();
        if let Some(b) = n.path_mut("openListButton.theButton") {
            b.goto_label(m, label, true);
        }
    }
}
