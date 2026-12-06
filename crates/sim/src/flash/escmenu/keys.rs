//! The Esc menu's key binding rows — components.KeyBindingList with KeyboardBindingItem rows: a label and two
//! binding buttons (the first and the second key), left / right choose the button, confirm starts editing it (the
//! game then takes the next key: setKeyBinding), a key set is taken off the other rows that had it. Trace:
//! re/spec/escmenu.md ("Keyboard page").

use super::{ButtonState, Call, EscView, page, scripts};
use crate::flash::Node;
use crate::flash::text::{Align, set_text};

/// KeyboardBindingItem: its label's size (fontSize = 19.5, an int).
const LABEL_SIZE: f32 = 19.0;

/// A KeyboardBindingItem row (its values shown, as kept, as defaults; the editing text; which button; editing).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct KeyRow {
    pub page: u32,
    pub id: String,
    pub values: [String; 2],
    pub init: [String; 2],
    pub defaults: [String; 2],
    pub editing_text: String,
    pub right: bool,
    pub editing: bool,
}

impl EscView {
    fn key_row(&self, p: u32, id: &str) -> Option<usize> {
        self.keys.iter().position(|r| r.page == p && r.id == id)
    }

    fn key_row_path(&self, k: usize) -> Option<String> {
        let r = &self.keys[k];
        let l = self.list(r.page)?;
        Some(format!("{}.{}.item_{}", l.path, l.parts.items, r.id))
    }

    /// A binding button's text (Button.setText) and look (focused or not; setColor's filters are not drawn).
    fn key_button(&mut self, k: usize, right: bool, text: Option<&str>, focused: Option<bool>) {
        let Some(path) = self.key_row_path(k) else { return };
        let name = if right { "displayButton2" } else { "displayButton" };
        let m = self.movie();
        if let Some(text) = text {
            let f = self.field(Align::Center, 560.0, false);
            if let Some(t) = self.root.path_mut(&format!("{path}.{name}.textfield.textField")) {
                set_text(&m, t, &f, text);
            }
        }
        if let Some(on) = focused {
            let label = ButtonState { focused: on, selected: on, disabled: false }.label();
            if let Some(b) = self.root.path_mut(&format!("{path}.{name}.theButton")) {
                b.goto_label(&m, label, true);
            }
        }
    }

    fn key_highlight(&mut self, k: usize, on: bool) {
        if let Some(path) = self.key_row_path(k)
            && let Some(h) = self.root.path_mut(&format!("{path}.selectionHighlightMC"))
        {
            h.visible = on;
        }
    }

    /// addKeyboardPageItem(index, class, label, first key, second key, editing text, first default, second
    /// default): a "keyboardBindingItem" row (KeyboardBindingItem.onLoaded: its label at 19.5, its height the
    /// label's text height; the highlight and the click area that tall plus its line count, the buttons centred on
    /// it; the first button current).
    #[allow(clippy::too_many_arguments)]
    pub fn add_keyboard_page_item(
        &mut self,
        p: u32,
        index: i32,
        class: &str,
        label: &str,
        values: [&str; 2],
        editing: &str,
        defaults: [&str; 2],
    ) {
        let m = self.movie();
        let Some(mut row) = Node::of_class(&m, class) else {
            log::error!("GAP: the Esc menu's movie has no {class}");
            return;
        };
        scripts(&m, &mut row);
        if let Some(h) = row.child_mut("selectionHighlightMC") {
            h.visible = false;
        }
        let text_h = row
            .child_mut("displayLabel")
            .map_or(0.0, |h| self.set_holder_text(h, label, None, Some(LABEL_SIZE)));
        // lineNumber + 1: the lines the label wrapped into (its glyph rows).
        let lines = row
            .path("displayLabel.textField.textRoot")
            .map(|r| {
                let mut ys: Vec<i32> = r
                    .children
                    .iter()
                    .filter(|c| c.depth >= crate::flash::DYNAMIC_DEPTH)
                    .map(|c| c.y() as i32)
                    .collect();
                ys.sort_unstable();
                ys.dedup();
                ys.len().max(1)
            })
            .unwrap_or(1) as f32;
        if let Some(h) = row.child_mut("selectionHighlightMC") {
            h.set_height(&m, text_h + lines);
        }
        if let Some(c) = row.child_mut("clickArea") {
            c.set_height(&m, text_h + lines);
        }
        let button_h = row.child("displayButton").map_or(0.0, |b| b.height(&m));
        for name in ["displayButton", "displayButton2"] {
            if let Some(b) = row.child_mut(name) {
                b.set_y((text_h - button_h) / 2.0);
            }
        }
        let id = index.to_string();
        self.keys.retain(|r| !(r.page == p && r.id == id));
        self.keys.push(KeyRow {
            page: p,
            id: id.clone(),
            values: values.map(str::to_owned),
            init: values.map(str::to_owned),
            defaults: defaults.map(str::to_owned),
            editing_text: editing.to_owned(),
            right: false,
            editing: false,
        });
        self.with_list(p, |l, root, m| l.add(root, m, &id, row, text_h, false));
        let k = self.keys.len() - 1;
        self.key_button(k, false, Some(values[0]), Some(false));
        self.key_button(k, true, Some(values[1]), Some(false));
    }

    /// onReceiveFocus: the highlight, the current button focused.
    pub(super) fn key_receive(&mut self, k: usize) {
        self.key_highlight(k, true);
        let right = self.keys[k].right;
        self.key_button(k, right, None, Some(true));
    }

    /// onLoseFocus: not editing, the highlight off, both buttons let go with their values.
    pub(super) fn key_lose(&mut self, k: usize) {
        self.keys[k].editing = false;
        self.key_highlight(k, false);
        let v = self.keys[k].values.clone();
        self.key_button(k, false, Some(&v[0]), Some(false));
        self.key_button(k, true, Some(&v[1]), Some(false));
    }

    /// leftItem / rightItem: that button current and focused, the other let go with its value.
    pub(super) fn key_side(&mut self, k: usize, right: bool) {
        self.keys[k].right = right;
        self.keys[k].editing = false;
        self.key_button(k, right, None, Some(true));
        let other = self.keys[k].values[usize::from(!right)].clone();
        self.key_button(k, !right, Some(&other), Some(false));
    }

    /// The focused key row of page `p`.
    pub(super) fn focused_key(&self, p: u32) -> Option<usize> {
        let id = self.list(p)?.focus_id()?;
        self.key_row(p, id)
    }

    /// KeyBindingList.nextItem / prevItem: the row after (or before) takes the same side.
    pub(super) fn key_list_step(&mut self, p: u32, next: bool) -> Option<bool> {
        let before = self.focused_key(p);
        let right = before.is_some_and(|k| self.keys[k].right);
        let moved = self.list_step(p, next)?;
        if moved {
            if let Some(k) = before {
                self.key_lose(k);
            }
            if let Some(k) = self.focused_key(p) {
                self.key_receive(k);
                self.key_side(k, right);
            }
        }
        Some(moved)
    }

    /// startEditing (confirm on a row): when its current button has the focus, editing it (the editing text when
    /// it has no key), the game told (EscMenuStartKeyEditing), the held direction let go.
    pub(super) fn key_start_editing(&mut self, p: u32) {
        let Some(k) = self.focused_key(p) else { return };
        let right = self.keys[k].right;
        let value = self.keys[k].values[usize::from(right)].clone();
        self.keys[k].editing = true;
        let shown = if value.is_empty() { self.keys[k].editing_text.clone() } else { value };
        self.key_button(k, right, Some(&shown), None);
        self.calls.push(Call::StartKeyEditing(p));
        self.key_up();
    }

    /// Whether the page's focused row is being edited (for tests and logs).
    pub fn key_editing_now(&self, p: u32) -> bool {
        self.key_editing(p)
    }

    /// Whether the page's focused row is being edited (KeyBindingList.IsEditing).
    pub(super) fn key_editing(&self, p: u32) -> bool {
        self.focused_key(p).is_some_and(|k| self.keys[k].editing)
    }

    /// stopEditing (cancel while editing): the row loses the focus and takes it again.
    pub(super) fn key_stop_editing(&mut self, p: u32) {
        if let Some(k) = self.focused_key(p) {
            self.key_lose(k);
            self.key_receive(k);
        }
    }

    /// setKeyBinding(name) (the game, the key taken): on the keyboard or controller page being edited, the
    /// current button takes it (editing ends), every row gives it up where it had it, then it is set again.
    pub fn set_key_binding(&mut self, name: &str) {
        let Some(p) = self.current.filter(|&p| matches!(p, page::KEYBOARD | page::CONTROLLER)) else {
            return;
        };
        if !self.key_editing(p) {
            return;
        }
        let Some(k) = self.focused_key(p) else { return };
        self.key_set_value(k, name);
        for j in 0..self.keys.len() {
            if self.keys[j].page != p {
                continue;
            }
            for side in [false, true] {
                if self.keys[j].values[usize::from(side)] == name {
                    self.keys[j].values[usize::from(side)] = String::new();
                    self.key_button(j, side, Some(""), None);
                }
            }
        }
        self.key_set_value(k, name);
    }

    /// KeyboardBindingItem.setValue: the current button's value, not editing.
    fn key_set_value(&mut self, k: usize, name: &str) {
        let right = self.keys[k].right;
        self.keys[k].values[usize::from(right)] = name.to_owned();
        self.keys[k].editing = false;
        self.key_button(k, right, Some(name), None);
    }

    /// The rows' onRefresh / onConfirm / setAsDefault.
    pub(super) fn refresh_keys(&mut self, p: u32) {
        let rows: Vec<usize> = (0..self.keys.len()).filter(|&k| self.keys[k].page == p).collect();
        for k in rows {
            self.keys[k].values = self.keys[k].init.clone();
            let v = self.keys[k].values.clone();
            self.key_button(k, false, Some(&v[0]), None);
            self.key_button(k, true, Some(&v[1]), None);
        }
    }

    pub(super) fn confirm_keys(&mut self, p: u32) {
        for r in self.keys.iter_mut().filter(|r| r.page == p) {
            r.init = r.values.clone();
        }
    }

    pub(super) fn default_keys(&mut self, p: u32) {
        let rows: Vec<usize> = (0..self.keys.len()).filter(|&k| self.keys[k].page == p).collect();
        for k in rows {
            self.keys[k].values = self.keys[k].defaults.clone();
            let v = self.keys[k].values.clone();
            self.key_button(k, false, Some(&v[0]), None);
            self.key_button(k, true, Some(&v[1]), None);
        }
    }

    /// The rows' getValue: "first\nsecond".
    pub(super) fn key_values(&self, p: u32) -> Vec<String> {
        let Some(l) = self.list(p) else { return Vec::new() };
        l.rows
            .iter()
            .filter_map(|r| self.key_row(p, &r.id))
            .map(|k| format!("{}\n{}", self.keys[k].values[0], self.keys[k].values[1]))
            .collect()
    }
}
