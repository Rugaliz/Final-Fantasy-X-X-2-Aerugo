//! The info line: an enemy target's sensor text beside the help window, while a party member with Sensor stands
//! ready or the target has been Scanned; a text wider than its place runs through it from the right, copy after
//! copy (891580 / 899f20 / 897bd0 / TOBtlDrawInfoWinMes 895140). The help window's own running text (8936d0)
//! is here too. Trace: re/spec/sensor-window.md "The info line".

use crate::battle::Battle;
use crate::battle::records::Fields;
use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

/// How an entry stands (its +0).
pub mod kind {
    pub const NONE: u16 = 0;
    /// Running, with no copy behind it yet.
    pub const RUNNING: u16 = 2;
    /// Running, with a copy behind it.
    pub const FOLLOWED: u16 = 3;
    /// A text that fits: it stays.
    pub const STILL: u16 = 8;
}

/// One copy of the text (0x1c bytes at 133f618 + 0x1c · i: +0 its kind, +0xc / +0x10 its place, +0x14 the text's
/// width, +0x18 the text).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub kind: u16,
    pub x: f32,
    pub y: f32,
    pub width: i16,
    pub text: Vec<u8>,
}

/// The line's state (DAT 133c93d shown, f5bc the target it was set up for, the four entries and their count
/// f688, f68c / f690 where a text starts, f694 .. f6a0 its scissor, f61e the place's width).
#[derive(Debug, Clone, PartialEq)]
pub struct InfoLine {
    pub shown: bool,
    pub target: Option<u8>,
    pub entries: [Entry; 4],
    pub count: u16,
    pub start: [i16; 2],
    pub rect: [i16; 4],
    pub width: i16,
    /// The help window's running text's x (DAT 133c940).
    pub help_run: f32,
}

impl Default for InfoLine {
    fn default() -> InfoLine {
        let mut l = InfoLine {
            shown: false,
            target: None,
            entries: Default::default(),
            count: 0,
            start: [0; 2],
            rect: [0; 4],
            width: 0,
            help_run: 0.0,
        };
        l.reset();
        l
    }
}

impl InfoLine {
    /// 897bd0 (the battle menu's set-up 89b660, 89bb10, and each new target): nothing shown, no target; a text
    /// starts at (rx 700, ry 101), its scissor (rx 700, ry 109) – (rx 1400, ry 160), all truncated; the entries
    /// cleared at the start place.
    pub fn reset(&mut self) {
        self.shown = false;
        self.target = None;
        self.start = [hx(700.0) as i16, hy(101.0) as i16];
        self.rect = [hx(700.0) as i16, hy(109.0) as i16, hx(1400.0) as i16, hy(160.0) as i16];
        self.width = self.rect[2] - self.start[0];
        let at = [f32::from(self.start[0]), f32::from(self.start[1])];
        self.entries = std::array::from_fn(|_| Entry { x: at[0], y: at[1], ..Entry::default() });
        self.count = 0;
    }
}

/// MsGetMenuChrInfo(slot, which) (78f7c0) in battle for `which` 1 (the sensor text) or 2 (the scan text): the
/// record's own text (a monster's +0x90 / +0x190; a party member's ply_rom second text) unless its +0xf74 /
/// +0xf75 names a text of the battle's own table and the battle has one ([`Battle::texts`]).
pub fn menu_chr_info(b: &Battle, slot: u8, which: u8) -> Option<Vec<u8>> {
    use crate::battle::records as r;
    let s = usize::from(slot);
    let rec = b.records.get(s);
    let (index, at, size) = if which == 1 {
        (rec.u8_at(0xf74), r::SENSOR_TEXT, r::SENSOR_TEXT_SIZE)
    } else {
        (rec.u8_at(0xf75), r::SCAN_TEXT, r::SCAN_TEXT_SIZE)
    };
    // (The entry's u16 offset, two an entry by the save's text variant.)
    if index != 0xff
        && let Some(t) = b.texts.as_ref()
    {
        let at = usize::from(t.u16_at((usize::from(b.text_variant) + usize::from(index) * 2) * 4));
        let raw = t.get(at..).unwrap_or_default();
        return Some(raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())].to_vec());
    }
    if r::is_monster_slot(s) {
        let raw = rec.get(at..at + size).unwrap_or_default();
        return Some(raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())].to_vec());
    }
    let tables = b.tables.as_ref()?;
    crate::battle::kernel_record(&tables.ply_rom, s as u32)
        .and_then(|k| tables.ply_rom.text(&k, 8))
        .map(<[u8]>::to_vec)
}

/// The sensor text and its width (_TOGetMessageWH(0, text, .., 0, 0)), as both set-ups read them.
fn sensor_text(b: &Battle, target: u8) -> (Vec<u8>, f32) {
    let text = menu_chr_info(b, target, 1).unwrap_or_default();
    let width = match b.tables.as_ref().and_then(|t| t.font.as_ref()) {
        Some(font) => crate::msgwin::plain_width(&text, font, &crate::msgwin::Metrics::font_screen()),
        None => {
            log::error!("GAP: the info line: the menu font did not read, so its text's width is 0");
            0.0
        }
    };
    (text, width)
}

/// 899f20: a new target's set-up: the reset, then entry 0 with the sensor text at the start place: still when
/// the text is narrower than the place, else running.
fn set_up(b: &mut Battle, target: u8) {
    let (text, width) = sensor_text(b, target);
    let l = &mut b.menu.info_line;
    l.reset();
    let e = &mut l.entries[0];
    e.kind = if width < f32::from(l.width) { kind::STILL } else { kind::RUNNING };
    e.x = f32::from(l.start[0]);
    e.y = f32::from(l.start[1]);
    e.width = width as i16;
    e.text = text;
    l.count = 1;
}

/// The end of the sensor window's set-up (899fd0): entry 0 takes the sensor text and its width and runs, where
/// it stands.
pub fn sensor_set_up(b: &mut Battle, target: u8) {
    let (text, width) = sensor_text(b, target);
    let l = &mut b.menu.info_line;
    let e = &mut l.entries[0];
    e.kind = kind::RUNNING;
    e.width = width as i16;
    e.text = text;
    l.count = 1;
}

/// 891580 (each menu frame after the sensor window's): shown while the targets window is in front with an enemy
/// (0x14..0x1b) in front and a party member's Sensor ready (MsMenuCheckLook) or the target Scanned (+0x616 bit
/// 0); a new target is set up. Then the entries run: each 1.2 to the left; an unfollowed one whose end has come
/// 0x50 inside the right edge gets a copy at the right edge; a followed one whose end has left the left edge
/// goes; the entries left close up.
pub fn frame(b: &mut Battle) {
    if !b.menu.choosing_targets() {
        b.menu.info_line.shown = false;
        return;
    }
    let target = b.menu.targets.front.filter(|t| (0x14..0x1c).contains(t));
    let mut shown = false;
    if let Some(t) = target {
        let scanned = b.records.get(usize::from(t)).u16_at(0x616) & 1 != 0;
        if super::sensor::sensor_ready(b) || scanned {
            if b.menu.info_line.target != Some(t) {
                set_up(b, t);
                b.menu.info_line.target = Some(t);
            }
            shown = true;
        }
    }
    let l = &mut b.menu.info_line;
    l.shown = shown;
    l.run();
}

impl InfoLine {
    /// 891580's run of the entries (whatever shows): see [`frame`].
    fn run(&mut self) {
        if self.entries[0].kind == kind::STILL {
            return;
        }
        for e in self.entries.iter_mut().filter(|e| e.kind != kind::NONE) {
            e.x = (f64::from(e.x) - 1.2) as f32;
        }
        let (left, right) = (f32::from(self.rect[0]), f32::from(self.rect[2]));
        let inside = f64::from(self.rect[2] - 0x50);
        let end = |e: &Entry| f64::from(e.width) + f64::from(e.x);
        // A copy of entry `i` at the right edge in the entry after it.
        fn follow(entries: &mut [Entry; 4], i: usize, right: f32) {
            let from = entries[i].clone();
            entries[i + 1] = Entry { kind: kind::RUNNING, x: right, ..from };
            entries[i].kind = kind::FOLLOWED;
        }
        // (The original's order: entry 0's copy; then entry 1's, when entry 1 runs unfollowed or was just made;
        // then entry 2's, when entry 2 runs unfollowed or was just made.)
        let mut second = self.entries[1].kind == kind::RUNNING;
        if self.entries[0].kind == kind::RUNNING && end(&self.entries[0]) < inside {
            follow(&mut self.entries, 0, right);
            second = true;
        }
        let mut third = self.entries[2].kind == kind::RUNNING;
        if second && end(&self.entries[1]) < inside {
            follow(&mut self.entries, 1, right);
            third = true;
        }
        if third && end(&self.entries[2]) < inside {
            follow(&mut self.entries, 2, right);
        }
        for e in self.entries.iter_mut() {
            if e.kind == kind::FOLLOWED && end(e) < f64::from(left) {
                e.kind = kind::NONE;
            }
        }
        let mut kept: Vec<Entry> = self.entries.iter().filter(|e| e.kind != kind::NONE).cloned().collect();
        self.count = kept.len() as u16;
        kept.resize(4, Entry::default());
        self.entries = kept.try_into().unwrap_or_default();
    }
}

/// 8936d0's state (each drawn frame): the help's running text. Nothing under Auto Battle or with the help off;
/// without a help text the run starts over; a text wider than rx 435 runs 0.8 a frame to the left while the
/// info line shows, and starts again 20 after its end once that end has passed x 40.
pub fn help_draw_step(b: &mut Battle, help_shown: bool) {
    if b.globals.auto_battle || !help_shown {
        return;
    }
    let Some(help) = b.menu.help.as_ref() else {
        b.menu.info_line.help_run = 0.0;
        return;
    };
    if !b.menu.info_line.shown {
        return;
    }
    let Some(width) = help_width(b, help) else { return };
    if hx(435.0) < width {
        let l = &mut b.menu.info_line;
        l.help_run = (f64::from(l.help_run) - 0.8) as f32;
        if f64::from(width) + f64::from(l.help_run) + f64::from(hx(235.0)) < 40.0 {
            l.help_run = (f64::from(l.help_run) + 20.0 + f64::from(width)) as f32;
        }
    }
}

/// 905320(0, text, &w, 0.78, 1): the help text's width at 0.78 (its glyphs' advances, {07:e1..ef} steps and
/// buttons, less the last spacing).
pub fn help_width(b: &Battle, help: &[u8]) -> Option<f32> {
    let font = b.tables.as_ref()?.font.as_ref()?;
    let metrics = crate::msgwin::Metrics::font_screen();
    let f = crate::menu_text::MenuFont { font, metrics: &metrics, icons: Default::default() };
    Some(f.width(help, 0.78))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the original's frame runs a text 300 wide (re/tools/emu/info_line.py 300 700): a copy at the right
    /// edge at frame 160, the first gone at 250, the same again at 477 and 566.
    #[test]
    fn a_wide_text_runs_copy_after_copy() {
        let mut l = InfoLine::default();
        l.entries[0] = Entry { kind: kind::RUNNING, x: 186.0, y: 38.0, width: 300, text: vec![0x50] };
        l.count = 1;
        let mut seen = Vec::new();
        for frame in 0..700 {
            l.run();
            if [0, 160, 250, 477, 566].contains(&frame) {
                let e: Vec<(u16, f32, i16)> = l.entries.iter().map(|e| (e.kind, e.x, e.width)).collect();
                seen.push((e, l.count));
            }
        }
        let want: [([(u16, f32, i16); 4], u16); 5] = [
            ([(2, 184.8, 300), (0, 0.0, 0), (0, 0.0, 0), (0, 0.0, 0)], 1),
            ([(3, -7.1997, 300), (2, 373.0, 300), (0, 0.0, 0), (0, 0.0, 0)], 2),
            ([(2, 264.9989, 300), (0, 0.0, 0), (0, 0.0, 0), (0, 0.0, 0)], 1),
            ([(3, -7.4007, 300), (2, 373.0, 300), (0, 0.0, 0), (0, 0.0, 0)], 2),
            ([(2, 266.1989, 300), (0, 0.0, 0), (0, 0.0, 0), (0, 0.0, 0)], 1),
        ];
        for ((got, count), (entries, want_count)) in seen.iter().zip(want) {
            assert_eq!(*count, want_count);
            for (g, w) in got.iter().zip(entries) {
                assert!(g.0 == w.0 && (g.1 - w.1).abs() < 1e-3 && g.2 == w.2, "{got:?} {entries:?}");
            }
        }
    }

    #[test]
    fn the_place_is_the_originals() {
        // 897bd0 on the 1920 × 1080 layout: trunc(700 · 512 / 1920) = 186, trunc(101 · 416 / 1080) = 38, the
        // scissor (186, 41) – (373, 61), the place 187 wide.
        let l = InfoLine::default();
        assert_eq!((l.start, l.rect, l.width), ([186, 38], [186, 41, 373, 61], 187));
        assert!(l.entries.iter().all(|e| e.kind == kind::NONE && e.x == 186.0 && e.y == 38.0));
    }
}
