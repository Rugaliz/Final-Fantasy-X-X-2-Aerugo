//! The grid's windows (a58660 → a58900: the frame a462f0, the scroll bar a46120, each entry by its window's
//! kind, the cursor a4f290), the help of the window that has the pad (+0x3c) and the overlays (+0x115ac: the
//! message or the cursor node's help, a59350). Pictures go into kind 6, texts into the font's second layer.

use aerugo_formats::KernelTable;

use super::side::GridText;
use super::windows::{EntryDraw, EntryHelp};
use super::{Overlay, SphereGrid, hd};
use crate::battle::BattleTables;

/// What the windows read as they draw: the tables, the save, which text of each (MsGetSaveConfigHiragana).
#[derive(Debug)]
pub struct DrawTables<'a> {
    pub battle: &'a BattleTables,
    pub panel: Option<&'a KernelTable>,
    pub sphere: Option<&'a KernelTable>,
    pub save: &'a [u8],
    pub second: bool,
}

/// The texture parts the frames use (12288_19): the borders, the two row stripes, the dividers' line.
mod part {
    pub const BORDER_U: (u32, u32) = (0x3a80_0000, 0x3e96_0000);
    pub const BORDER_V: (u32, u32) = (0x3ebb_8000, 0x3ec0_0000);
    pub const ROW_U: (u32, u32) = (0x3eb7_0000, 0x3f25_c000);
    pub const ROW_A: (u32, u32) = (0x3e80_8000, 0x3e97_8000);
    pub const ROW_B: (u32, u32) = (0x3ea8_8000, 0x3ebf_8000);
    pub const LINE_U: (u32, u32) = (0x3f49_0000, 0x3f50_8000);
    pub const LINE_V: (u32, u32) = (0x3f05_c000, 0x3f0d_4000);
}

fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// A quad in 63eee0's / the frames' corner order: (x0, y0), (x0, y1), (x1, y0), (x1, y1).
fn quad(x0: f32, y0: f32, x1: f32, y1: f32, uv: [(f32, f32); 4], rgba: [i32; 4]) -> [hd::Corner; 4] {
    let c = |x: f32, y: f32, (u, v): (f32, f32)| hd::Corner { x, y, u, v, rgba };
    [c(x0, y0, uv[0]), c(x0, y1, uv[1]), c(x1, y0, uv[2]), c(x1, y1, uv[3])]
}

/// A clip rectangle (x0, y0, x1, y1) as TODrawScissorXYWH sets it.
type Clip = [f32; 4];

/// BeginScissor_XYUV: a box cut to the clip, its UVs with it (none when nothing is left).
fn clip_box(x0: f32, y0: f32, x1: f32, y1: f32, uv: [f32; 4], c: Clip) -> Option<([f32; 4], [f32; 4])> {
    let (cx0, cy0, cx1, cy1) = (x0.max(c[0]), y0.max(c[1]), x1.min(c[2]), y1.min(c[3]));
    if cx0 >= cx1 || cy0 >= cy1 {
        return None;
    }
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (tx0, tx1) = ((cx0 - x0) / (x1 - x0), (cx1 - x0) / (x1 - x0));
    let (ty0, ty1) = ((cy0 - y0) / (y1 - y0), (cy1 - y0) / (y1 - y0));
    Some((
        [cx0, cy0, cx1, cy1],
        [lerp(uv[0], uv[2], tx0), lerp(uv[1], uv[3], ty0), lerp(uv[0], uv[2], tx1), lerp(uv[1], uv[3], ty1)],
    ))
}

/// [0x12, 0x30 + k] in a text: slot 7's variable k (8b84f0 / 8b8510), its bytes in place.
fn expand(text: &[u8], vars: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == 0x12
            && let Some(&k) = text.get(i + 1)
            && let Some(v) = k.checked_sub(0x30).and_then(|k| vars.get(usize::from(k)))
        {
            out.extend_from_slice(v);
            i += 2;
            continue;
        }
        out.push(text[i]);
        i += 1;
    }
    out
}

impl SphereGrid {
    /// a462f0: a window's frame from (x0, y0) to (x1, y1): its borders, its rows' stripes (window 8 from its
    /// `count`-th row only), the dividers of the windows with columns.
    fn window_frame(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, count: i32) {
        let rows = (y1 - y0) / 0x14;
        let narrow = self.narrow;
        let (xl, xr) = if rows < 5 {
            (x0 as f32, x1 as f32)
        } else if !narrow {
            if x0 == 0x88 { (106.0, 406.0) } else { (48.0, 464.0) }
        } else if x0 == 0xa0 {
            (116.0, 396.0)
        } else {
            (48.0, 464.0)
        };
        let white = [0x80; 4];
        let (f1, f2) = ((y0 - 2) as f32, (y1 - 2) as f32);
        let uv4 = |u: (u32, u32), v: (u32, u32)| {
            [(f(u.0), f(v.0)), (f(u.0), f(v.1)), (f(u.1), f(v.0)), (f(u.1), f(v.1))]
        };
        let border = uv4(part::BORDER_U, part::BORDER_V);
        let edge = 2.311_111_2f32;
        self.hd.element(6, &quad(xl, f1 - edge, xr, f1, border, white), None);
        self.hd.element(6, &quad(xl, f2 + edge, xr, f2, border, white), None);
        let (a, b) = (uv4(part::ROW_U, part::ROW_A), uv4(part::ROW_U, part::ROW_B));
        if count == 0 {
            if rows < 3 {
                self.hd.element(6, &quad(xl, f1, xr, f2, a, white), None);
            } else {
                let mut y = y0 + 0x12;
                for _ in 0..((rows - 1) >> 1) + 1 {
                    self.hd.element(6, &quad(xl, (y - 0x14) as f32, xr, y as f32, a, white), None);
                    y += 0x28;
                }
                if rows > 1 {
                    let mut y = y0 + 0x26;
                    for _ in 0..((rows - 2) >> 1) + 1 {
                        self.hd.element(6, &quad(xl, (y - 0x14) as f32, xr, y as f32, b, white), None);
                        y += 0x28;
                    }
                }
            }
        } else if count < 4 && y1 - y0 > 0x3c {
            let mut y = y0 + count * 0x14 + 0x12;
            for k in count..4 {
                let uv = if k % 2 == 0 { a } else { b };
                self.hd.element(6, &quad(xl, (y - 0x14) as f32, xr, y as f32, uv, white), None);
                y += 0x14;
            }
        }
        // The dividers (a 1-wide line, its texture across).
        let line = [
            (f(part::LINE_U.0), f(part::LINE_V.0)),
            (f(part::LINE_U.1), f(part::LINE_V.0)),
            (f(part::LINE_U.0), f(part::LINE_V.1)),
            (f(part::LINE_U.1), f(part::LINE_V.1)),
        ];
        let blue = [0xb8, 0xb7, 0xef, 0x80];
        let mut divider = |x: f32| self.hd.element(6, &quad(x, f1, x + 1.0, f2, line, blue), None);
        let w = x1 as f32;
        match (narrow, x0) {
            (false, 0x88) => divider((x1 + 0x88) as f32 * 0.5),
            (true, 0xa0) => divider((x1 + 0xa0) as f32 * 0.5),
            (false, 0x40) | (true, 0x60) => {
                let o = x0 as f32;
                divider((w - o) * 0.25 + o);
                divider((w - o) * 0.5 + o);
                divider((o - w) * 0.25 + w);
            }
            (false, 0x48) | (true, 0x5f) => {
                let o = x0 as f32;
                divider((w - o) / 3.0 + o);
                divider((w - o) / 1.5 + o);
            }
            _ => {}
        }
    }

    /// a45e30: a part of the scroll bar (the track, or the thumb).
    fn scroll_part(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thumb: bool) {
        let (u0, u1, v1) = if thumb {
            (f(0x3f65_0000), f(0x3f66_8000), f(0x3ea4_8000))
        } else {
            (f(0x3f61_4000), f(0x3f63_4000), f(0x3ee2_0000))
        };
        let v0 = f(0x3e80_8000);
        let uv = [(u0, v0), (u0, v1), (u1, v0), (u1, v1)];
        self.hd.element(6, &quad(x0 as f32, y0 as f32, x1 as f32, y1 as f32, uv, [0x80; 4]), None);
    }

    /// a46120: the scroll bar at (x, y), `h` high: the track and the thumb for the rows shown of the entries.
    fn scroll_bar(&mut self, x: i16, y: i16, h: i16, top: i32, count: i32, rows: i32) {
        let span = i32::from(h - 4);
        let y1 = i32::from(y + 1);
        let (xa, xb) = (i32::from(x + 1), i32::from(x + 3));
        self.scroll_part(xa, y1, xb, span + y1, false);
        if count == 0 {
            return;
        }
        let s0 = ((span * top) / count + y1) as i16;
        let mut s1 = (((rows + top) * span) / count + y1) as i16;
        if s1 <= s0 {
            s1 = s0 + 1;
        }
        self.scroll_part(xa, i32::from(s0), xb, i32::from(s1), true);
    }

    /// TOAddPktMenuIconRGBA: an icon of the menu's icon sheet (17 a row of 15 × 18 on 256 × 128) at (x, y),
    /// 10 × 16, cut to the clip.
    fn icon(&mut self, n: u8, x: f32, y: f32, clip: Clip) {
        let (cu, cv) = (f32::from(n % 0x11) * 15.0, f32::from(n / 0x11) * 18.0);
        let uv = [cu / 256.0, cv / 128.0, (cu + 15.0) / 256.0, (cv + 18.0) / 128.0];
        let Some((r, t)) = clip_box(x, y, x + 10.0, y + 16.0, uv, clip) else { return };
        let uv4 = [(t[0], t[1]), (t[0], t[3]), (t[2], t[1]), (t[2], t[3])];
        self.hd.element(6, &quad(r[0], r[1], r[2], r[3], uv4, [0x80; 4]), Some("icon"));
    }

    fn text(&mut self, bytes: Vec<u8>, x: i32, y: i32, colour: u8, alpha: u8, clip: Option<Clip>) {
        self.texts.push(GridText {
            bytes,
            at: [x as f32, y as f32],
            scale: 0.78,
            alpha,
            right: false,
            colour,
            clip,
        });
    }

    /// 905660 / TOAdpShapeXYC2: a number's digits ending at x (0.8).
    fn number(&mut self, value: i32, right: i32, y: i32, colour: u8) {
        self.texts.push(GridText {
            bytes: crate::menu_text::digits(value),
            at: [right as f32, y as f32],
            scale: 0.8,
            alpha: 0x80,
            right: true,
            colour,
            clip: None,
        });
    }

    /// a594c0: a line with the words' alpha (the font's own layer while it fades).
    fn line(&mut self, bytes: Vec<u8>, x: i32, y: i32, clip: Option<Clip>) {
        let a = self.alpha;
        self.text(bytes, x, y, 0, a, clip);
    }

    /// The window `w`'s entry `i` at (x, y) (+0x38).
    #[allow(clippy::too_many_arguments)]
    fn entry(&mut self, w: usize, i: i32, x: i32, y: i32, t: &DrawTables, clip: Clip) {
        let win = &self.windows[w];
        let Some(e) = usize::try_from(i).ok().and_then(|i| win.entries.get(i)).cloned() else { return };
        let (rect, text_x, draw) = (win.rect, win.text_x, win.draw);
        match draw {
            EntryDraw::Text | EntryDraw::Line => {
                let dx = if draw == EntryDraw::Text { 0xe } else { 5 };
                if e.disabled {
                    let a = self.alpha;
                    self.text(e.text, x + dx, y, 1, a, Some(clip));
                } else {
                    self.line(e.text, x + dx, y, Some(clip));
                }
            }
            EntryDraw::Title => {
                let a = self.alpha;
                self.text(e.text, x + 10, y, 0, a, Some(clip));
            }
            EntryDraw::Stat => {
                self.line(e.text, x - 0xf, y, Some(clip));
                let r = crate::main_menu::record_at(self.chr);
                let b = |o: usize| i32::from(crate::main_menu::u8_at(t.save, r + o));
                let value = match e.value {
                    0 => crate::main_menu::u32_at(t.save, r + 0x24) as i32,
                    1 => crate::main_menu::u32_at(t.save, r + 0x28) as i32,
                    2 => b(0x2f),
                    3 => b(0x33),
                    4 => b(0x30),
                    5 => b(0x34),
                    6 => b(0x31),
                    7 => b(0x35),
                    8 => b(0x32),
                    9 => b(0x36),
                    _ => x,
                };
                let right = if self.narrow { x + 0x30 } else { x + 0x50 };
                self.number(value, right, y - 1, 0);
            }
            EntryDraw::Command => {
                if !e.disabled {
                    // TOAdpMenuIconCommandAbmap: the command's icon (+0x14) and its name.
                    let id = e.value + 0x3000;
                    let rec =
                        crate::battle::hits::command_record(t.battle, &[id as u8, (id >> 8) as u8, 0xff, 0]);
                    let icon = rec.as_ref().and_then(|(r, _)| r.get(0x14).copied()).unwrap_or(0);
                    let (ix, iy) = (x - 0x1c, y - 1);
                    self.icon(icon, (ix + 0xc) as f32, (iy + 1) as f32, clip);
                    self.text(e.text, ix + 0x1a, iy + 1, 0, 0x80, Some(clip));
                }
            }
            EntryDraw::Sphere => {
                // a4f630: the row's stripe (in the window), the item's icon and name, how many are held.
                let item = (e.value & 0xffff) as u16;
                let held = held_count(t.save, item);
                let (left, right) =
                    ((x - i32::from(text_x)) as f32, (i32::from(rect.w) - i32::from(text_x) + x) as f32);
                let (mut ya, mut yb) = (y - 2, y + 0x12);
                let top = i32::from(rect.y) - 1;
                let bottom = i32::from(rect.h) + i32::from(rect.y) - 3;
                if top < yb && ya < bottom {
                    if ya < top {
                        ya = top;
                    } else if bottom < y + 0x12 {
                        yb = bottom;
                    }
                    let stripe = if i % 2 == 0 { part::ROW_A } else { part::ROW_B };
                    let uv = [
                        (f(part::ROW_U.0), f(stripe.0)),
                        (f(part::ROW_U.0), f(stripe.1)),
                        (f(part::ROW_U.1), f(stripe.0)),
                        (f(part::ROW_U.1), f(stripe.1)),
                    ];
                    self.hd.element(6, &quad(left, ya as f32, right, yb as f32, uv, [0x80; 4]), None);
                    let rec = crate::battle::kernel_record(&t.battle.items, u32::from(item) & 0xfff);
                    let icon = rec.as_ref().and_then(|r| r.bytes.get(0x14).copied()).unwrap_or(0);
                    let name = rec
                        .and_then(|r| t.battle.items.text(&r, if t.second { 4 } else { 0 }))
                        .unwrap_or_default()
                        .to_vec();
                    let grey = u8::from(e.disabled);
                    self.icon(icon, (x + 0xc) as f32, y as f32, clip);
                    self.text(name, x + 0x1a, y, grey, 0x80, Some(clip));
                    self.number(held, i32::from(rect.w) - 0x24 + x, y - 1, grey);
                }
            }
        }
    }

    /// a4f290: the cursor's hand by window `w`'s cursor (its rows from `first`), swaying.
    fn window_cursor(&mut self, w: usize, first: i32, dx: i32) {
        let win = &self.windows[w];
        let x = ((dx + 2 + i32::from(win.rect.x)) as f32) - (f64::from(self.cursor_sway) / 3.0) as f32;
        let y = (i32::from(win.rect.y) + (i32::from(win.cursor) - first) * 0x14 - 2) as f32;
        let step = |c: i32| (f64::from(c) / 12.0 * f64::from(std::f32::consts::PI)).sin() as f32;
        if self.cursor_swing > 0 {
            self.cursor_sway =
                (f64::from(step(self.cursor_swing)) * 2.0 + f64::from(self.cursor_sway)) as f32;
            self.cursor_swing += 1;
        } else if self.cursor_swing < 0 {
            self.cursor_sway =
                (f64::from(self.cursor_sway) - f64::from(step(-self.cursor_swing)) * 2.0) as f32;
            self.cursor_swing += 1;
        }
        if self.cursor_swing == 0xb || self.cursor_swing == -1 {
            self.cursor_swing = -self.cursor_swing;
        }
        let uv = [
            (f(0x3f40_8000), f(0x3d28_0000)),
            (f(0x3f40_8000), f(0x3dae_0000)),
            (f(0x3f51_8000), f(0x3d28_0000)),
            (f(0x3f51_8000), f(0x3dae_0000)),
        ];
        self.hd.element(6, &quad(x, y, x + 18.0, y + 20.0, uv, [0x80; 4]), None);
    }

    /// a58900: window `w` drawn `dx` across: its frame, scroll bar, the entries shown (scrolling), the cursor.
    fn draw_window(&mut self, w: usize, dx: i32, t: &DrawTables) {
        let win = self.windows[w].clone();
        let x = i32::from(win.rect.x) + dx;
        let count = win.entries.len() as i32;
        let (rx, ry, rw, rh) = (x, i32::from(win.rect.y), i32::from(win.rect.w), i32::from(win.rect.h));
        self.window_frame(x, ry, rw + x, rh + ry, if w == 8 { count } else { 0 });
        let clip: Clip = [rx as f32, (ry - 1) as f32, (rx + rw) as f32, (ry - 1 + rh - 2) as f32];
        let rows = i32::from(win.rows);
        let mut first = i32::from(win.top);
        if rows <= i32::from(win.cursor) - i32::from(win.top) {
            first = i32::from(win.cursor) - rows + 1;
        }
        let shown_first = first;
        if win.more && win.rows > 2 {
            self.scroll_bar(
                win.rect.w - 8 + x as i16,
                win.rect.y - 3,
                win.rect.h + 4,
                i32::from(win.top),
                count,
                rows,
            );
        }
        let columns = i32::from(win.columns.max(1));
        let tx = i32::from(win.text_x) + x;
        let n = columns * rows;
        let frame = i32::from(win.scroll_frame);
        match win.scroll {
            0 => {
                let (mut cx, mut cy, mut col) = (tx, ry, 0);
                for i in (first..).take(n.max(0) as usize) {
                    if count <= i {
                        break;
                    }
                    self.entry(w, i, cx, cy, t, clip);
                    col += 1;
                    cx += rw / columns;
                    if columns <= col {
                        col = 0;
                        cy += 0x14;
                        cx = tx;
                    }
                }
            }
            1 | 2 => {
                if win.scroll == 1 {
                    let mut y = ((frame >> 3) - 0x14) + ry;
                    for k in 0..rows + 1 {
                        self.entry(w, k + first, tx, y, t, clip);
                        y += 0x14;
                    }
                } else {
                    let mut y = ry - (frame >> 3);
                    for k in 0..rows + 1 {
                        self.entry(w, first - 1 + k, tx, y, t, clip);
                        y += 0x14;
                    }
                }
                let wn = &mut self.windows[w];
                wn.scroll_frame = wn.scroll_frame.wrapping_add(0x35);
                if wn.scroll_frame > 0x8b {
                    wn.scroll = 0;
                }
            }
            _ => {
                // 3 / 4: a page back / on, the old page sliding out under the new.
                let wn = &mut self.windows[w];
                wn.scroll_frame = wn.scroll_frame.wrapping_add(1);
                let back = wn.scroll == 3;
                if wn.scroll_frame > 7 {
                    wn.scroll = 0;
                }
                let still = wn.scroll != 0;
                let fr = i32::from(wn.scroll_frame);
                let prev = i32::from(wn.prev_top);
                let part = (fr * rh) / 8;
                let (old_clip, new_y) = if back {
                    (
                        [
                            rx as f32,
                            (ry - 1 + part) as f32,
                            (rx + rw) as f32,
                            (ry - 1 + part + rh - part - 2) as f32,
                        ],
                        ry - rh + part,
                    )
                } else {
                    let left = rh - part;
                    ([rx as f32, (ry - 1) as f32, (rx + rw) as f32, (ry - 1 + left - 2) as f32], ry + left)
                };
                if still {
                    let mut y = ry;
                    for k in 0..n {
                        self.entry(w, prev + k, tx, y, t, old_clip);
                        y += 0x14;
                    }
                }
                let mut y = new_y;
                for k in 0..n {
                    self.entry(w, k + shown_first, tx, y, t, clip);
                    y += 0x14;
                }
            }
        }
        if win.picking {
            self.window_cursor(w, shown_first, dx);
        }
    }

    /// a58660: the windows shown, those that follow the side panel slid with it (drawn on both sides while it
    /// slides); then the help of the window that has the pad.
    fn draw_windows(&mut self, t: &DrawTables) {
        // The panel's slide (its frame, as a4fbe0 left it this frame) carries windows 6–8 across.
        let slide = |base: i32, s: &SphereGrid| -> Option<i32> {
            if !s.side_sliding {
                return None;
            }
            let n = if s.side { 3 - i32::from(s.side_frame) } else { i32::from(s.side_frame) };
            Some(n * base / 4)
        };
        for w in 0..self.windows.len().min(12) {
            if !self.windows[w].shown {
                continue;
            }
            let narrow = self.narrow;
            match w {
                6..=8 => {
                    let (base, add, right) = match w {
                        7 => (0x88, 0x1b, 0x150),
                        8 => (0xa5, 0x21, if narrow { 0x110 } else { 0xf0 }),
                        _ => (0x4c, 0xf, if narrow { 0x120 } else { 0xf0 }),
                    };
                    let at = match slide(base, self) {
                        None => {
                            if self.side {
                                0
                            } else {
                                base
                            }
                        }
                        Some(v) => v + add,
                    };
                    if !(self.side && !self.side_sliding) && at > 0 {
                        self.draw_window(w, at - base, t);
                    }
                    if at < base {
                        self.draw_window(w, at + right, t);
                    }
                }
                9 => {
                    let dx = if self.side { if narrow { 0x140 } else { 0x110 } } else { 0 };
                    self.draw_window(w, dx, t);
                }
                10 => {
                    let dx = if self.side { if narrow { 0x130 } else { 0x110 } } else { 0 };
                    self.draw_window(w, dx, t);
                }
                11 => {
                    let dx = if self.side { 0x150 } else { 0 };
                    self.draw_window(w, dx, t);
                }
                _ => self.draw_window(w, 0, t),
            }
        }
        // The help of the window that has the pad, for the entry under its cursor.
        if let Some(w) = self.current {
            let win = &self.windows[w];
            let at = win.cursor.max(0) as usize;
            if let (Some(help), Some(e)) = (win.help, win.entries.get(at).cloned()) {
                let text = match help {
                    EntryHelp::MenuText => crate::main_menu::table_text(
                        t.battle.main_menu_text.as_ref(),
                        e.value,
                        true,
                        t.second,
                    ),
                    EntryHelp::Sphere => {
                        let s = crate::battle::kernel_record(&t.battle.items, e.value & 0xfff)
                            .and_then(|r| r.bytes.get(0x5d).copied())
                            .filter(|&s| s != 0xff);
                        match (s, t.sphere) {
                            (Some(s), Some(table)) => crate::battle::kernel_record(table, u32::from(s))
                                .and_then(|r| table.text(&r, if t.second { 4 } else { 0 }))
                                .map(<[u8]>::to_vec),
                            _ => None,
                        }
                        .unwrap_or_default()
                    }
                };
                self.overlay_text(Some(text), t);
            }
        }
    }

    /// The overlay while no window has the pad (+0x115ac): the cursor node's help, or the message (a51700; at a
    /// teleport's start and end a4c430) and the effect's step.
    fn draw_overlay(&mut self, t: &DrawTables, e: Option<&mut super::effects::Engine>) {
        if self.current.is_some() {
            return;
        }
        match self.overlay {
            Some(Overlay::NodeHelp) => {
                let panel = self.layout.nodes.get(usize::from(self.cursor_node)).map(|n| n.panel);
                let text = panel.map(|p| crate::main_menu::table_text(t.panel, u32::from(p), true, t.second));
                self.overlay_text(text, t);
            }
            Some(Overlay::Message) => {
                self.overlay_text(None, t);
                self.effect_step(e);
            }
            Some(Overlay::TeleportMessage) if self.anim.phase == 0 || self.anim.phase == 2 => {
                self.overlay_text(None, t);
                self.effect_step(e);
            }
            Some(Overlay::TeleportMessage) | None => {}
        }
    }

    /// pppPartLoop on the grid's effect slot, with the grid's world (+0x11420) and screen (+0x113a0).
    fn effect_step(&mut self, e: Option<&mut super::effects::Engine>) {
        let Some(e) = e else {
            log::error!("GAP: the sphere grid's effect steps with no engine lent: it does not run");
            return;
        };
        let world = super::effects::world_matrix(self.turn, self.zoom, self.camera);
        if let Some(fx) = self.effects.as_mut() {
            fx.step(&world, &super::effects::screen_matrix(), e);
        }
    }

    /// a59350: the message while its frames last (its words in place of slot 7's variables), else `text`; at
    /// (0x48, 0x23).
    fn overlay_text(&mut self, text: Option<Vec<u8>>, _t: &DrawTables) {
        if self.message.frames < 1 {
            if let Some(text) = text {
                self.line(text, 0x48, 0x23, None);
            }
            return;
        }
        self.message.frames -= 1;
        let m = &self.message;
        let vars: Vec<Vec<u8>> = match m.kind {
            0 => vec![m.first.clone(), m.second.clone(), crate::menu_text::digits(m.value as i32)],
            1 | 2 => vec![m.first.clone(), m.second.clone()],
            _ => Vec::new(),
        };
        if !m.head.is_empty() {
            let head = expand(&m.head, &vars);
            self.line(head, 0x48, 0x23, None);
        }
    }

    /// The windows and the overlay in the draw's order (a545a0: the windows, then the overlay; the first draw the
    /// other way round).
    pub(super) fn draw_ui(&mut self, t: &DrawTables, first: bool, e: Option<&mut super::effects::Engine>) {
        if first {
            self.draw_overlay(t, e);
            self.draw_windows(t);
        } else {
            self.draw_windows(t);
            self.draw_overlay(t, e);
        }
    }
}

/// MsGetSaveItemNum: how many of an item are held.
fn held_count(save: &[u8], item: u16) -> i32 {
    (0..crate::items::ITEM_SLOTS)
        .find(|&i| crate::main_menu::u16_at(save, crate::items::offset::ITEM_IDS + i * 2) == item)
        .map_or(0, |i| i32::from(crate::main_menu::u8_at(save, crate::items::offset::ITEM_COUNTS + i)))
}
