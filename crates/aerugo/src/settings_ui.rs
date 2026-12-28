//! The settings drawn with egui: the launcher's panel, and the window over a game that has no settings of its own yet. The
//! rows are [`crate::options`]' (the game's Esc menu has the same ones); the bindings are the Esc menu's key pages.

use aerugo_debug_ui::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, vec2};
use aerugo_sim::traced_tables::{
    ESC_CONTROLLER, ESC_KEYBOARD, KEY_NAME_LINES, KEY_NAMES, PAD_NAME_LINES, PAD_NAMES,
};

use crate::options::{Facts, Id, Kind, Section};
use crate::settings::Settings;

/// The panel's pages: the options' groups, the bindings, and what is the launcher's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Options(Section),
    Controls,
    Saves,
    Launcher,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Options(Section::Display),
        Tab::Options(Section::Picture),
        Tab::Options(Section::Sound),
        Tab::Options(Section::Game),
        Tab::Controls,
        Tab::Saves,
        Tab::Launcher,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Options(s) => s.label(),
            Tab::Controls => "Controls",
            Tab::Saves => "Saves",
            Tab::Launcher => "Launcher",
        }
    }
}

/// The launcher's colours, taken from the original's: near-black panels, its buttons' blue and, under the pointer, orange.
pub mod colours {
    use aerugo_debug_ui::egui::Color32;

    pub const TEXT: Color32 = Color32::from_rgb(232, 236, 244);
    pub const WEAK: Color32 = Color32::from_rgb(158, 168, 186);
    pub const BLUE: Color32 = Color32::from_rgb(58, 112, 222);
    pub const ORANGE: Color32 = Color32::from_rgb(240, 152, 56);
    pub const PANEL: Color32 = Color32::from_rgb(20, 22, 27);
    pub const LINE: Color32 = Color32::from_rgb(92, 98, 110);
}

/// The launcher's look on a part of the interface and the lists that open from it.
pub fn style(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    *v = egui::Visuals::dark();
    v.override_text_color = Some(colours::TEXT);
    v.selection.bg_fill = colours::BLUE;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.slider_trailing_fill = true;
    v.window_fill = colours::PANEL;
    v.panel_fill = colours::PANEL;
    v.extreme_bg_color = Color32::from_rgb(10, 11, 14);
    let round = CornerRadius::same(3);
    let w = &mut v.widgets;
    for (s, fill, line) in [
        (&mut w.inactive, Color32::from_rgb(38, 42, 52), Color32::from_rgb(70, 76, 90)),
        (&mut w.hovered, Color32::from_rgb(52, 58, 74), colours::ORANGE),
        (&mut w.active, Color32::from_rgb(64, 72, 96), colours::ORANGE),
        (&mut w.open, Color32::from_rgb(46, 52, 66), colours::BLUE),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0, line);
        s.corner_radius = round;
        s.fg_stroke = Stroke::new(1.0, colours::TEXT);
    }
    let s = ui.spacing_mut();
    s.item_spacing = vec2(8.0, 6.0);
    s.button_padding = vec2(10.0, 4.0);
    s.interact_size.y = 24.0;
}

/// The names the bindings' page needs from the game: its text lines (the LocKit's).
#[derive(Debug, Clone, Default)]
pub struct Names {
    lines: Vec<String>,
}

impl Names {
    pub fn new(lines: Vec<String>) -> Names {
        Names { lines }
    }

    fn line(&self, n: u16) -> Option<&str> {
        self.lines.get(usize::from(n)).map(String::as_str).filter(|s| !s.is_empty())
    }

    fn named(&self, n: i32, own: &[&'static str], lines: &[(u8, u16)]) -> String {
        let at = usize::try_from(n).unwrap_or(usize::MAX);
        let line = lines.iter().find(|l| usize::from(l.0) == at).and_then(|l| self.line(l.1));
        line.or_else(|| own.get(at).copied()).unwrap_or_default().to_owned()
    }

    fn key(&self, n: i32) -> String {
        self.named(n, &KEY_NAMES, &KEY_NAME_LINES)
    }

    fn pad(&self, n: i32) -> String {
        self.named(n, &PAD_NAMES, &PAD_NAME_LINES)
    }
}

/// The keys and pad buttons held (the remaster's numbers), for taking a binding.
#[derive(Debug, Clone, Default)]
pub struct Held {
    pub keys: Vec<u8>,
    pub pad: Vec<u8>,
}

/// A binding being taken: its slot, the key seen, and those held when it began (they count once let go).
#[derive(Debug, Clone)]
struct Taking {
    slot: usize,
    pad: bool,
    key: Option<u8>,
    before: Vec<u8>,
}

const ESC_KEY: u8 = 0x40;

#[derive(Debug)]
pub struct Panel {
    pub tab: Tab,
    taking: Option<Taking>,
    /// The last key was not taken: another row has no other.
    refused: bool,
    /// The option under the pointer or in focus: its help is the line at the bottom.
    shown: Option<Id>,
}

impl Default for Panel {
    fn default() -> Self {
        Panel { tab: Tab::ALL[0], taking: None, refused: false, shown: None }
    }
}

impl Panel {
    /// A binding is being taken: keys and buttons are its own.
    pub fn takes_keys(&self) -> bool {
        self.taking.is_some()
    }

    /// The tabs' line. `pad`: the focus goes to the open one.
    pub fn tabs(&mut self, ui: &mut egui::Ui, tabs: &[Tab], pad: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &t in tabs {
                let on = self.tab == t;
                let text =
                    RichText::new(t.label()).size(15.0).color(if on { colours::TEXT } else { colours::WEAK });
                let r = ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::NONE));
                if on {
                    let line = r.rect.with_min_y(r.rect.max.y - 2.0);
                    ui.painter().rect_filled(line, 0.0, colours::BLUE);
                    crate::app::take_focus(ui, &r, pad);
                }
                if r.clicked() {
                    self.tab = t;
                    self.taking = None;
                    self.shown = None;
                }
            }
        });
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().min.y, Stroke::new(1.0, colours::LINE));
        ui.add_space(8.0);
    }

    /// A group's options, scrolling when there is no room for all, and the help line under them.
    pub fn options(&mut self, ui: &mut egui::Ui, section: Section, settings: &mut Settings, facts: &Facts) {
        let mut shown = None;
        egui::Panel::bottom(ui.id().with("help")).frame(egui::Frame::NONE).show_separator_line(false).show(
            ui,
            |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let text = self.shown.map(|id| id.help().english).unwrap_or_default();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if ui.button("Defaults").clicked() {
                            let defaults = Settings::default();
                            for &id in section.ids().iter().filter(|&&id| id != Id::WindowSize) {
                                id.set(settings, &defaults, facts, id.value(&defaults, facts));
                            }
                        }
                        let hint = "Everything on this page as the remaster has it at its highest quality";
                        let of_it = section.ids().iter().any(|id| id.remaster(facts).is_some());
                        if of_it && ui.button("As the remaster").on_hover_text(hint).clicked() {
                            section.ids().iter().for_each(|id| id.set_as_remaster(settings, facts));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(text).size(13.0).color(colours::WEAK)).wrap(),
                            );
                        });
                    });
                });
                ui.add_space(2.0);
            },
        );
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).id_salt(section.label()).show(ui, |ui| {
                for (k, &id) in section.ids().iter().enumerate() {
                    if option_row(ui, k, id, settings, facts) {
                        shown = Some(id);
                    }
                }
            });
        });
        self.shown = shown.or(self.shown);
    }

    /// The bindings of the keyboard (two keys each) and the gamepad.
    pub fn bindings(&mut self, ui: &mut egui::Ui, settings: &mut Settings, names: &Names, held: &Held) {
        self.take(ui, settings, held);
        let taking = self.taking.as_ref().map(|t| (t.slot, t.pad));
        let help = match taking {
            Some((_, true)) => "Press the button to use; Esc leaves it as it was.",
            Some((_, false)) => "Press the key to use; Esc leaves it as it was.",
            None if self.refused => {
                "That key is the only one another row has: give that row a new one first."
            }
            None => "Click a key to change it. One that is in use changes places with the old one.",
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(help).size(13.0).color(colours::WEAK));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if ui.button("Defaults").clicked() {
                    settings.game.key_bindings = crate::settings::default_bindings();
                }
            });
        });
        ui.add_space(4.0);
        let mut start = None;
        egui::ScrollArea::vertical().auto_shrink(false).id_salt("bindings").show(ui, |ui| {
            ui.set_width(ui.available_width());
            let slot_button =
                |ui: &mut egui::Ui, slot: usize, pad: bool, width: f32, start: &mut Option<_>| {
                    let n = settings.game.key_bindings.get(slot).copied().unwrap_or(0);
                    let name = if pad { names.pad(n) } else { names.key(n) };
                    let mine = taking == Some((slot, pad));
                    let text = if mine {
                        "…".to_owned()
                    } else if name.is_empty() {
                        "–".into()
                    } else {
                        name
                    };
                    let mut b = egui::Button::new(RichText::new(text).size(14.0)).min_size(vec2(width, 22.0));
                    if mine {
                        b = b.fill(colours::BLUE);
                    }
                    if ui.add(b).clicked() {
                        *start = Some((slot, pad));
                    }
                };
            for (title, pad) in [("Keyboard", false), ("Gamepad", true)] {
                ui.add_space(4.0);
                ui.label(RichText::new(title).size(16.0).strong());
                let rows: Vec<(u16, usize, Option<usize>)> = if pad {
                    ESC_CONTROLLER.iter().map(|&(s, l)| (l, usize::from(s), None)).collect()
                } else {
                    ESC_KEYBOARD.iter().map(|&(a, b, l)| (l, a.into(), Some(b.into()))).collect()
                };
                for (k, (label, first, second)) in rows.into_iter().enumerate() {
                    let label = names.line(label).map_or_else(|| format!("Slot {first}"), str::to_owned);
                    row(ui, k, &label, true, |ui| {
                        let width = (ui.available_width() / 2.0 - 8.0).clamp(60.0, 130.0);
                        if let Some(second) = second {
                            slot_button(ui, second, pad, width, &mut start);
                        }
                        slot_button(ui, first, pad, width, &mut start);
                    });
                }
            }
        });
        if let Some((slot, pad)) = start {
            let before = if pad { held.pad.clone() } else { held.keys.clone() };
            self.refused = false;
            self.taking = Some(Taking { slot, pad, key: None, before });
        }
    }

    /// The binding being taken: the key let go after it was pressed is the one (as 701190 takes it).
    fn take(&mut self, ui: &egui::Ui, settings: &mut Settings, held: &Held) {
        let Some(t) = &mut self.taking else { return };
        ui.ctx().request_repaint();
        if held.keys.contains(&ESC_KEY) && !(t.before.contains(&ESC_KEY) && !t.pad) {
            self.taking = None;
            return;
        }
        let down = if t.pad { &held.pad } else { &held.keys };
        t.before.retain(|k| down.contains(k));
        match t.key {
            None => t.key = down.iter().copied().find(|k| !t.before.contains(k)),
            Some(k) if !down.contains(&k) => {
                let (slot, pad) = (t.slot, t.pad);
                self.refused = !bind(&mut settings.game.key_bindings, slot, pad, i32::from(k));
                self.taking = None;
            }
            Some(_) => {}
        }
    }
}

/// A key given to a slot: the slot that had it takes the old one. Refused when that would leave a row without its first key
/// (as the game's own pages do not take such a set).
fn bind(bindings: &mut [i32], slot: usize, pad: bool, key: i32) -> bool {
    let (first, second): (Vec<usize>, Vec<usize>) = if pad {
        (ESC_CONTROLLER.iter().map(|r| usize::from(r.0)).collect(), Vec::new())
    } else {
        ESC_KEYBOARD.iter().map(|r| (usize::from(r.0), usize::from(r.1))).unzip()
    };
    let Some(&old) = bindings.get(slot) else { return false };
    let has = |s: &&usize| **s != slot && bindings.get(**s) == Some(&key);
    if old == 0 && first.iter().any(|s| has(&s)) {
        return false;
    }
    let others: Vec<usize> = first.iter().chain(&second).filter(has).copied().collect();
    for s in others {
        bindings[s] = old;
    }
    bindings[slot] = key;
    true
}

/// A row: its label on the left, its control on the right, every second one on a lighter ground.
pub fn row<R>(
    ui: &mut egui::Ui,
    k: usize,
    label: &str,
    enabled: bool,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, egui::Rect) {
    noted_row(ui, k, label, None, enabled, control)
}

/// A row with a small note beside its label, and whether that is to catch the eye.
fn noted_row<R>(
    ui: &mut egui::Ui,
    k: usize,
    label: &str,
    note: Option<(String, bool)>,
    enabled: bool,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, egui::Rect) {
    let size = vec2(ui.available_width(), 32.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if k.is_multiple_of(2) {
        ui.painter().rect_filled(rect, 2.0, Color32::from_white_alpha(8));
    }
    let inner = rect.shrink2(vec2(10.0, 3.0));
    // (The label gives way: long ones end in "…" before the control.)
    let share = (inner.width() * 0.5).min(300.0);
    let text = egui::Rect::from_min_max(inner.min, egui::pos2(inner.max.x - share - 8.0, inner.max.y));
    let colour = if enabled { colours::TEXT } else { colours::WEAK };
    let mut left = ui.new_child(
        egui::UiBuilder::new().max_rect(text).layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    left.add(egui::Label::new(RichText::new(label).size(15.0).color(colour)).truncate().selectable(false));
    if let Some((note, loud)) = note {
        let colour = if loud { colours::ORANGE } else { colours::WEAK.gamma_multiply(0.75) };
        left.add_space(4.0);
        left.add(egui::Label::new(RichText::new(note).size(12.0).color(colour)).truncate().selectable(false));
    }
    let right = egui::Rect::from_min_max(egui::pos2(inner.max.x - share, inner.min.y), inner.max);
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(egui::Layout::right_to_left(egui::Align::Center))
            .id_salt(label),
    );
    if !enabled {
        right.disable();
    }
    (control(&mut right), rect)
}

/// An option's row; whether the pointer or the focus is on it.
fn option_row(ui: &mut egui::Ui, k: usize, id: Id, settings: &mut Settings, facts: &Facts) -> bool {
    let value = id.value(settings, facts);
    let label = id.label().english;
    // (What the remaster has, in orange where the setting is another.)
    let remaster = id.remaster(facts);
    let changed = !id.as_remaster(settings, facts);
    let note = remaster.as_ref().map(|r| (format!("Remaster: {r}"), changed));
    let (new, rect) =
        noted_row(ui, k, &label, note, id.enabled(settings, facts), |ui| match id.kind(settings, facts) {
            Kind::Switch => {
                let mut on = value != 0;
                let r = switch(ui, &mut on);
                (i32::from(on), r)
            }
            Kind::Bar => {
                let mut v = value;
                ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(40.0);
                let r = ui.add(egui::Slider::new(&mut v, 0..=100));
                (v, r)
            }
            Kind::Choice(c) => {
                let names: Vec<&str> = c.iter().map(|t| t.english.as_str()).collect();
                let own = id == Id::Preset;
                choice(ui, id, value, &names, own, remaster.as_deref())
            }
        });
    let (v, response) = new;
    if v != value {
        let offered = settings.clone();
        id.set(settings, &offered, facts, v);
    }
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response.has_focus() || ui.rect_contains_pointer(rect)
}

/// An on/off switch.
fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40.0, 20.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let on = *on;
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, ""));
    let at = ui.ctx().animate_bool_responsive(r.id, on);
    let line = if r.hovered() || r.has_focus() { colours::ORANGE } else { colours::LINE };
    let off = Color32::from_rgb(38, 42, 52);
    let fill = off.lerp_to_gamma(colours::BLUE, at);
    let radius = rect.height() / 2.0;
    ui.painter().rect(rect, radius, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let x = egui::lerp(rect.left() + radius..=rect.right() - radius, at);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), radius - 4.0, colours::TEXT);
    ui.painter().text(
        rect.left_center() - vec2(8.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        if on { "On" } else { "Off" },
        egui::FontId::proportional(14.0),
        colours::WEAK,
    );
    r
}

/// One of several: a list that opens; with the focus on it, left and right go through them. `last_is_shown_only`: the last
/// says that it is none of the others.
fn choice(
    ui: &mut egui::Ui,
    id: Id,
    value: i32,
    names: &[&str],
    last_is_shown_only: bool,
    remaster: Option<&str>,
) -> (i32, egui::Response) {
    let mut v = value;
    let n = names.len() as i32 - i32::from(last_is_shown_only);
    let width = ui.available_width().min(210.0);
    let now = names.get(value.max(0) as usize).copied().unwrap_or("?");
    let r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(RichText::new(now).size(14.0))
        .truncate()
        .show_ui(ui, |ui| {
            for (k, name) in names.iter().take(n.max(0) as usize).enumerate() {
                let text = match remaster == Some(*name) {
                    true => format!("{name}  (remaster)"),
                    false => (*name).to_owned(),
                };
                ui.selectable_value(&mut v, k as i32, text);
            }
        })
        .response;
    if r.has_focus() && !egui::Popup::is_any_open(ui.ctx()) {
        let sideways = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, sideways));
        let step = ui.input(|i| {
            i32::from(i.key_pressed(egui::Key::ArrowRight)) - i32::from(i.key_pressed(egui::Key::ArrowLeft))
        });
        if step != 0 && n > 0 {
            v = if value >= n { if step > 0 { 0 } else { n - 1 } } else { (value + step).rem_euclid(n) };
        }
    }
    (v, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_in_use_changes_places() {
        let mut b = crate::settings::default_bindings();
        let (first, other) = (usize::from(ESC_KEYBOARD[0].0), usize::from(ESC_KEYBOARD[1].0));
        let (old, new) = (b[first], b[other]);
        bind(&mut b, first, false, new);
        assert_eq!((b[first], b[other]), (new, old));
        // (The pad's slots are another matter: the same number there stays.)
        let pad = usize::from(ESC_CONTROLLER[0].0);
        let before = b[pad];
        bind(&mut b, first, false, before);
        assert_eq!(b[pad], before);
        // An empty second place does not take a row's only key; it does take a free one.
        let empty = usize::from(ESC_KEYBOARD[0].1);
        assert_eq!(b[empty], 0);
        let only = b[other];
        assert!(!bind(&mut b, empty, false, only));
        assert_eq!((b[empty], b[other]), (0, only));
        assert!(bind(&mut b, empty, false, 0x7f));
    }

    #[test]
    fn a_binding_is_the_key_let_go() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        let slot = usize::from(ESC_KEYBOARD[0].0);
        let mut p = Panel {
            taking: Some(Taking { slot, pad: false, key: None, before: vec![0x1c] }),
            ..Panel::default()
        };
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            // Enter, held from the click that began it, does not count; the next key does once it is let go.
            for keys in [vec![0x1c], vec![0x1c, 0x22], vec![0x22]] {
                p.take(ui, &mut s, &Held { keys, pad: vec![] });
                assert!(p.takes_keys());
            }
            p.take(ui, &mut s, &Held::default());
        });
        // (Nothing draws it: its textures are let go of by hand, as egui asks.)
        out.textures_delta.clear();
        assert!(!p.takes_keys());
        assert_eq!(s.game.key_bindings[slot], 0x22);
    }
}
