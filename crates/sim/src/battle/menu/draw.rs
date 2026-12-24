//! Drawing the battle's screen onto the 2D layer. Places are given in the remaster's 1920 × 1080 layout and drawn
//! in the menu's 512 × 416 units.

use super::turn_list::{self, Motion, TurnList};
use super::view::{CharacterView, Counts, EntryView, Face, MenuView, WindowView};
use super::windows::WindowKind;
use crate::battle::numbers::Sign;
use crate::menu_text::{MenuFont, colour};
use crate::ui2d::{Canvas, Corner, Fill, Image, hd_to_ps2_x as hx, hd_to_ps2_y as hy, rgba};

/// Full brightness, opaque.
const PLAIN: u32 = 0x8080_8080;

/// What drawing needs besides the view.
pub struct Screen<'a> {
    pub font: MenuFont<'a>,
    /// Where a point of the world is on the screen, in the menu's units (none behind the camera).
    pub project: &'a dyn Fn([f32; 3]) -> Option<[f32; 2]>,
}

impl std::fmt::Debug for Screen<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screen").finish_non_exhaustive()
    }
}

/// A brightness word: alpha `a` (0x80 opaque) on white.
fn white(a: f32) -> u32 {
    (a as i32 as u32) << 24 | 0x0080_8080
}

/// The slow pulse the cursors and marks share.
fn pulse(clock: f32, speed: f32) -> u32 {
    white((f64::from(clock) * f64::from(speed)).cos() as f32 * 32.0 + 96.0)
}

struct Draw<'a, 'b> {
    c: &'a mut Canvas,
    s: &'a Screen<'b>,
    v: &'a MenuView,
}

impl Draw<'_, '_> {
    /// TODrawAlphaBG: the picture darkened at its top and foot, each fading out toward the middle.
    fn dim(&mut self) {
        if self.v.dim == 0 {
            return;
        }
        let dark = u32::from(self.v.dim) << 24;
        for (y, h, top, bottom) in [
            (40.0, 80.0, dark, 0),
            (296.0, 80.0, 0, dark),
            (0.0, 40.0, dark, dark),
            (376.0, 40.0, dark, dark),
        ] {
            self.c.gradient_box(0.0, y, 512.0, h, top, bottom);
        }
    }

    // ---- Places in HD units. ----

    /// A part of the battle frames (in its texture's 2048 × 1024 pixels).
    fn frame(&mut self, at: [f32; 4], part: [f32; 4], left: u32, right: u32) {
        let [x, y, w, h] = at;
        self.frame_at([hx(x), hy(y), hx(w), hy(h)], part, left, right);
    }

    /// The same at a place in the menu's units.
    fn frame_at(&mut self, at: [f32; 4], part: [f32; 4], left: u32, right: u32) {
        let [u0, v0, u1, v1] = part;
        let uv = [u0 / 2048.0, v0 / 1024.0, u1 / 2048.0, v1 / 1024.0];
        self.c.image_box(Image::BattleFrame, at[0], at[1], at[2], at[3], uv, left, right);
    }

    /// A part of the battle screen's words and signs (texture coordinates 0–1).
    fn part(&mut self, at: [f32; 4], uv: [f32; 4], shade: u32) {
        let [x, y, w, h] = at;
        self.part_at([hx(x), hy(y), hx(w), hy(h)], uv, shade);
    }

    fn part_at(&mut self, at: [f32; 4], uv: [f32; 4], shade: u32) {
        self.c.image_box(Image::Battle, at[0], at[1], at[2], at[3], uv, shade, shade);
    }

    fn words_at(&mut self, at: [f32; 4], uv: [f32; 4]) {
        self.c.image_box(Image::Meswin, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    fn box_at(&mut self, at: [f32; 4], left: u32, right: u32) {
        let [x, y, w, h] = at;
        self.c.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: rgba(left) },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: rgba(right) },
            None,
            Fill::Columns,
        );
    }

    /// A part of the frames turned about its middle (HD units).
    fn turned(&mut self, at: [f32; 4], part: [f32; 4], angle: f32) {
        let [x, y, w, h] = at;
        let (hw, hh) = (w * 0.5, h * 0.5);
        let (cx, cy) = (x + hw, y + hh);
        let (s, c) = (f64::from(angle).sin() as f32, f64::from(angle).cos() as f32);
        let [u0, v0, u1, v1] = [part[0] / 2048.0, part[1] / 1024.0, part[2] / 2048.0, part[3] / 1024.0];
        let corner = |dx: f32, dy: f32, u: f32, v: f32| Corner {
            x: hx(cx + dx * c - dy * s),
            y: hy(cy + dx * s + dy * c),
            u,
            v,
            rgba: rgba(PLAIN),
        };
        self.c.quad_corners(
            [
                corner(-hw, hh, u0, v1),
                corner(hw, hh, u1, v1),
                corner(hw, -hh, u1, v0),
                corner(-hw, -hh, u0, v0),
            ],
            Some(Image::BattleFrame),
        );
    }

    /// A line of the running pattern (its place in the menu's units; the pattern's pixel and size).
    fn line(&mut self, at: [f32; 4], from: [f32; 2], size: [f32; 2], left: u32, right: u32) {
        let part = |v: f32| v - v.trunc();
        let u = part((self.v.clock * 40.0 + from[0]) / 512.0);
        let v = part((self.v.clock * 40.0 + from[1]) / 256.0);
        let uv = [u, v, u + size[0] / 512.0, v + size[1] / 256.0];
        self.c.image_box(Image::Pattern, at[0], at[1], at[2], at[3], uv, left, right);
    }

    /// The wheel beside a window, opening out of nothing over its first moments, then turning.
    fn wheel_opening(&mut self, centre: [f32; 2], part: f32) {
        let size = part.clamp(0.0, 1.0) * 54.0;
        let off = (1.0 - part.clamp(0.0, 1.0)) * 27.0;
        let [x, y] = centre;
        self.frame([x + off, y + off, size, size], WHEEL, PLAIN, PLAIN);
    }

    fn wheel(&mut self, at: [f32; 2]) {
        let [x, y] = at;
        self.turned([x - 7.0, y - 7.0, 68.0, 68.0], [1.0, 53.0, 101.0, 153.0], self.v.clock);
        self.turned([x, y, 54.0, 54.0], WHEEL, -self.v.clock);
    }

    /// A nine-part window edge (the menu's units), `kind` as the battle's windows use it: 0 plain with its
    /// ground, 1 lit with its ground, 2 plain without, 3 lit without, 4 the ground alone.
    fn net_window(&mut self, at: [f32; 4], kind: u8) {
        let [x, y, w, h] = at;
        let (cx, cy) = (hx(8.0), hy(8.0));
        let us = [0.551_757_8, 0.560_546_9, 0.595_703_1, 0.604_492_2];
        let lit = matches!(kind, 1 | 3);
        let vs = if lit {
            [0.836_914_06, 0.844_726_56, 0.886_718_75, 0.889_648_44]
        } else {
            [0.769_531_25, 0.777_343_75, 0.814_453_1, 0.823_242_2]
        };
        let shade = if lit { pulse(self.v.clock, 3.0) } else { PLAIN };
        let xs = [x, x + cx, x + w - cx, x + w];
        let ys = [y, y + cy, y + h - cy, y + h];
        if kind != 4 {
            for (c, r) in [(0, 0), (0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1), (2, 2)] {
                self.part_at(
                    [xs[c], ys[r], xs[c + 1] - xs[c], ys[r + 1] - ys[r]],
                    [us[c], vs[r], us[c + 1], vs[r + 1]],
                    shade,
                );
            }
        }
        if matches!(kind, 0 | 1 | 4) {
            self.part_at(
                [x + cx, y + cy, w - hx(16.0), h - hy(16.0)],
                [0.560_546_9, 0.777_343_75, 0.595_703_1, 0.814_453_1],
                PLAIN,
            );
        }
    }

    /// The bar that shows how far a list is scrolled: `first` row of `rows` shown of `total`.
    fn scroll_bar(&mut self, at: [f32; 4], first: i32, rows: i32, total: i32) {
        if rows >= total {
            return;
        }
        let [x, y, w, h] = at;
        let (bx, by) = (hx(1.0), hy(1.0));
        let row = ((y + h - by) - (by + y)) / total as f32;
        let top = row * first as f32 + (by + y);
        let mut end = row * rows as f32 + top;
        if total <= first + rows {
            end = y + h - by;
        }
        self.box_at([x, y, w, h], 0x801a_1a1a, 0x801a_1a1a);
        self.box_at([bx + x, top, (x + w - bx) - (bx + x), end - top], 0x80bb_a09f, 0x8097_6c6f);
    }

    /// The pointing hand (the menu's units).
    fn hand(&mut self, x: f32, y: f32) {
        let sway = (f64::from(self.v.clock) * 8.0).cos() as f32 * 3.0;
        self.part_at(
            [x + sway - hx(68.0), y - hy(5.0), hx(68.0), hy(45.0)],
            [0.000_976_562_5, 0.634_765_6, 0.066_406_25, 0.678_710_94],
            PLAIN,
        );
    }

    /// An icon of the icon sheet (17 a row).
    fn icon(&mut self, at: [f32; 4], n: u8) {
        let (u, v) = (f32::from(n % 0x11) * 15.0, f32::from(n / 0x11) * 18.0);
        let uv = [u / 256.0, v / 128.0, (u + 15.0) / 256.0, (v + 18.0) / 128.0];
        self.c.image_box(Image::Icon, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    /// TOMkpShapeXYWHUV(400, …): a piece of the battle texture (its corners in 0–1), plain.
    fn battle_piece(&mut self, at: [f32; 4], uv: [f32; 4]) {
        self.c.image_box(Image::Battle, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    /// TOMkpBtlLimitSpecialGauge (901300): the gauge's left end, its middle `width` long and its right end.
    fn limit_gauge(&mut self, x: f32, y: f32, width: f32) {
        let (end, h) = (hx(27.0), hy(51.0));
        self.battle_piece([x - end, y, end, h], [0.058_593_75, 0.010_742_188, 0.084_960_94, 0.060_546_875]);
        self.battle_piece([x, y, width, h], [0.084_960_94, 0.010_742_188, 0.185_546_88, 0.060_546_875]);
        self.battle_piece([x + width, y, end, h], [0.185_546_88, 0.010_742_188, 0.211_914_06, 0.060_546_875]);
    }

    /// 8f4b20: a box shaded from left to right.
    fn shaded(&mut self, at: [f32; 4], left: u32, right: u32) {
        let [x, y, w, h] = at;
        self.c.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: rgba(left) },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: rgba(right) },
            None,
            Fill::Columns,
        );
    }

    /// TOBtlDrawTidusLimitWindow (897240) / TOBtlDrawAuronLimitWindow (892740) / TOBtlDrawLuluLimitWindow
    /// (895660): Tidus's gauge (at y 511 of 1080), the zone in two halves shaded orange to yellow and back (y 522,
    /// 25 high), the cursor (48 × 63 at y 502); Auron's buttons still to press (1.5 × the icons, 0x1e apart from
    /// dum217's x less 0x2e, y 514); Lulu's spells (dum212), gauge (from x 160, d70e wide) on a black box (from
    /// 160 − 10, d70e + 20 wide) with its fill; each its title centred at y 186, scale 0.78.
    fn limit_window(&mut self, w: &super::view::LimitView) {
        use crate::battle::limit_windows::Kind;
        let gauge_y = hy(511.0) as i32 as f32;
        match w.kind {
            Kind::Tidus => {
                self.limit_gauge(f32::from(w.bar_start), gauge_y, f32::from(w.bar_width));
                let half = f32::from(w.zone_width) * 0.5;
                let zone = f32::from(w.zone_start);
                self.shaded([zone, hy(522.0), half, hy(25.0)], 0x8000_8aff, 0x8036_d2ff);
                self.shaded([half + zone, hy(522.0), half, hy(25.0)], 0x8036_d2ff, 0x8000_8aff);
                let cursor = f32::from(w.cursor) - hx(24.0);
                self.battle_piece(
                    [cursor, hy(502.0), hx(48.0), hy(63.0)],
                    [0.689_453_1, 0.559_570_3, 0.736_328_1, 0.621_093_75],
                );
            }
            Kind::Auron => {
                // TOMkpPadButtonData at icon scale 1.5 (8b1350(−1, bits): the remaster's picture), 0x1e apart
                // from dum217's x less 0x2e by the button's place in the sequence; its element's first corner:
                // the arrows inside a 54 HD cell (up 0.305 across, right 0.55 across and 0.305 down, down 0.305
                // across and 0.5 down, left 0.305 down), the shoulders 7 HD lower.
                let y = hy(514.0) as i32 as f32;
                let (cw, ch) = (hx(54.0), hy(54.0));
                for (k, &bits) in w.buttons.iter().enumerate() {
                    let x = (i32::from(w.buttons_x) - 0x2e + (w.buttons_from + k) as i32 * 0x1e) as f32;
                    let corner = match bits {
                        0x1000 => [cw * 0.305 + x, y],
                        0x2000 => [cw * 0.55 + x, ch * 0.305 + y],
                        0x4000 => [cw * 0.305 + x, ch * 0.5 + y],
                        0x8000 => [x, ch * 0.305 + y],
                        1 | 2 | 4 | 8 => [x, hy(7.0) + y],
                        _ => [x, y],
                    };
                    if let Some(p) = self.s.font.icons.pad_bits_icon(u32::from(bits), corner, [1.5, 1.5]) {
                        let [px, py, pw, ph] = p.rect;
                        let image = crate::menu_text::sheet_image(p.sheet);
                        self.c.image_box(image, px, py, pw, ph, p.uv, PLAIN, PLAIN);
                    }
                }
            }
            Kind::Lulu => {
                let unit = f32::from(w.gauge_unit);
                // 901280: the spells as two digits (TOMkpBtlLimitLuluMidareCounter: TOAdpEasyShapeXYWHC2 of shape
                // 0x1ba + the digit, parts 490–499), 0x10 apart from dum212 + (10, −8).
                let mut list = Vec::new();
                for (i, ch) in format!("{:02}", w.spells).bytes().enumerate() {
                    let x = i32::from(w.count_at[0]) + 10 + 0x10 * i as i32;
                    let part = 0x1ba + i32::from(ch);
                    let at = [x, i32::from(w.count_at[1]) - 8];
                    crate::menu_seq::easy_shape(part, at, [0x80; 4], [0x80; 4], &mut list);
                }
                self.c.effect_ui(&list);
                self.shaded(
                    [160.0 - hx(10.0), hy(522.0), hx(20.0) + unit, hy(25.0)],
                    0x8000_0000,
                    0x8000_0000,
                );
                // 8f4c40 (its width and the full width left on the x87 stack; read in the emulator: re/tools/emu/
                // fury_fill.py): the fill spells / 16 of the full width (20 HD + d70e), coloured from dum210 on
                // the left to dum210 mixed toward dum211 by the fill's share of the full width on the right
                // (alpha 0x80), truncated.
                let full = 20.0 * 512.0 / 1920.0 + f64::from(w.gauge_unit);
                let fill = (f64::from(w.spells) * 0.0625 * full) as f32;
                let t = f64::from(fill) / full;
                let (from, to) = (rgba(w.fill[0]), rgba(w.fill[1]));
                let mix = |k: usize| (f64::from(from[k]) + (f64::from(to[k]) - f64::from(from[k])) * t) as u8;
                let left = 160.0 - hx(10.0);
                let right = [mix(0), mix(1), mix(2), 0x80];
                self.c.quad(
                    Corner { x: left, y: hy(522.0), u: 0.0, v: 0.0, rgba: from },
                    Corner { x: left + fill, y: hy(522.0) + hy(25.0), u: 0.0, v: 0.0, rgba: right },
                    None,
                    Fill::Columns,
                );
                self.limit_gauge(160.0, gauge_y, unit);
            }
        }
        let width = self.s.font.width(&w.title, 0.78);
        self.s.font.text(self.c, &w.title, [(512.0 - width) * 0.5, hy(186.0)], 0, 0.78);
    }

    /// 8955e0 / 901490: the time limit "NN.FF" (the whole seconds, then the hundredths of what is left over) from
    /// the place + (0xf, −0x14), each digit the easy shape 0x1b0 + the digit 0x10 on, the dot (0x1df) 5 back and
    /// 5 on; white, yellow under a second.
    fn limit_timer(&mut self, at: [i16; 2], shown: f32) {
        let colour = rgba(if 1.0 <= shown { 0x8080_8080 } else { 0x8000_8080 });
        let whole = shown as i32;
        let hundredths = ((f64::from(shown) - f64::from(whole as f32)) * 100.0) as i32;
        // Two digits each (a first digit past 9 is no digit and draws nothing).
        let digits = |n: i32| [(b'0' as i32 + n / 10) as u8, (b'0' as i32 + n % 10) as u8];
        let [a, b] = digits(whole);
        let [c, d] = digits(hundredths);
        let text = [a, b, b'.', c, d];
        let (mut x, y) = (i32::from(at[0]) + 0xf, i32::from(at[1]) - 0x14);
        let mut list = Vec::new();
        for ch in text {
            if ch.is_ascii_digit() {
                crate::menu_seq::easy_shape(0x1b0 + i32::from(ch), [x, y], colour, colour, &mut list);
                x += 0x10;
            } else if ch == b'.' {
                crate::menu_seq::easy_shape(0x1df, [x - 5, y], colour, colour, &mut list);
                x += 5;
            }
        }
        self.c.effect_ui(&list);
    }

    /// 893a30: the sensor window at its x (1920 layout) and y 0xf0: the window (385 wide; 51 + 6 high and 43
    /// more for each element row and the statuses), its title piece, the figures (right-aligned at 210 and 360,
    /// "/" at 215; 0.6), the element rows (from 55 down, 43 apart: the frame strip, the row's label, the
    /// elements, a cross on each element the row's bits leave out: 894b40 at the truncated place), the status
    /// shown centred in the 380 of a row (0.78), the wheel, and the fade-in's two pieces.
    fn sensor(&mut self, s: &super::view::SensorView) {
        let f = self.s.font;
        let x = s.x as f32;
        let (wx, wy) = (hx(x), hy(240.0));
        let rows: Vec<(usize, u8)> = s.rows.iter().copied().enumerate().filter(|&(_, b)| b != 0).collect();
        let extra = rows.len() + usize::from(s.status.is_some());
        let height = hy(51.0) + 6.0 + hy(43.0) * extra as f32;
        self.whole();
        self.net_window([wx, wy, hx(385.0), height], 0);
        self.words_at(
            [hx(24.0) + wx, hy(18.0) + wy, hx(61.5), hy(23.0)],
            [0.347_656_25, 0.014_648_437_5, 0.425_781_25, 0.040_039_062],
        );
        // 9055c0 (shadowed digits ending at x), 901660 (the easy string, gap 0).
        f.number_shadowed(self.c, s.figures[0] as i32, hx(210.0) + wx, hy(13.0) + wy, 0, 0.6);
        f.easy_text(self.c, "/", [hx(215.0) + wx, hy(22.0) + wy], 0, 0.6, 0.0, s.language);
        f.number_shadowed(self.c, s.figures[1] as i32, hx(360.0) + wx, hy(13.0) + wy, 0, 0.6);
        let mut y = hy(55.0) + wy;
        const LABELS: [[f32; 4]; 4] = [
            [0.041_015_625, 0.949_218_75, 0.134_765_62, 0.988_281_25],
            [0.041_015_625, 0.886_718_75, 0.134_765_62, 0.925_781_25],
            [0.230_468_75, 0.886_718_75, 0.324_218_75, 0.925_781_25],
            [0.418_945_3, 0.886_718_75, 0.512_695_3, 0.925_781_25],
        ];
        for (k, bits) in rows {
            let frame = [1330.0 / 2048.0, 0.0, 1680.0 / 2048.0, 50.0 / 1024.0];
            self.c.image_box(Image::BattleFrame, hx(10.0) + wx, y, hx(380.0), hy(42.0), frame, PLAIN, PLAIN);
            let (rx0, ry0) = (wx as i32 as f32, y as i32 as f32);
            self.part_at([hx(25.0) + rx0, hy(6.0) + ry0, hx(75.0), hy(26.0)], LABELS[k], PLAIN);
            self.part_at(
                [hx(125.0) + rx0, hy(2.0) + ry0, hx(225.0), hy(35.7)],
                [0.224_609_38, 0.949_218_75, 0.465_820_3, 0.988_281_25],
                PLAIN,
            );
            for (bit, at) in [(1, 125.0), (4, 188.0), (8, 251.0), (2, 316.0)] {
                if bits & bit == 0 {
                    self.part_at(
                        [hx(at) + rx0, hy(4.0) + ry0, hx(32.7), hy(32.7)],
                        [0.543_945_3, 0.951_171_9, 0.580_078_1, 0.986_328_1],
                        PLAIN,
                    );
                }
            }
            y += hy(43.0);
        }
        if let Some(text) = &s.status {
            // 895240 at the truncated x and the row's y + 2, truncated.
            let (rx0, ry0) = (wx as i32 as f32, (f64::from(y) + 2.0) as i32 as f32);
            let width = f.width(text, 0.78);
            f.text(self.c, text, [(hx(380.0) - width) * 0.5 + rx0, ry0], 0, 0.78);
        }
        self.wheel([x - 26.0, 240.0 - 39.0]);
        let shade = u32::from(s.alpha) << 24 | 0x80_8080;
        self.part_at(
            [hx(x - 73.0), hy(240.0 - 86.0), hx(477.0), hy(149.0)],
            [0.0, 0.696_289_06, 0.464_843_75, 0.841_796_9],
            shade,
        );
        self.part_at(
            [hx(x - 4.0), hy(240.0 - 25.0), hx(83.0), hy(25.0)],
            [0.465_820_3, 0.215_820_31, 0.563_476_56, 0.245_117_19],
            shade,
        );
    }

    /// The Libra window (895390): ToDrawLibraWin's frame (the wheel, two fades, the window) and, once in, the page
    /// (_TOBtlDrawLibraLeft and the scan text 89c7d0) at 60 to the right for language type 0.
    fn libra(&mut self, l: &super::view::LibraView) {
        let f = self.s.font;
        let x = l.x as f32;
        self.whole();
        self.wheel([x + 47.0, 495.0]);
        self.part_at(
            [hx(x), hy(448.0), hx(477.0), hy(149.0)],
            [0.0, 0.696_289_06, 0.464_843_75, 0.841_796_9],
            PLAIN,
        );
        self.part_at(
            [hx(x + 65.0), hy(511.0), hx(166.0), hy(24.0)],
            [0.091_796_875, 0.653_320_3, 0.292_968_75, 0.682_617_2],
            PLAIN,
        );
        let width = if l.language == 0 { 880.0 } else { 1000.0 };
        self.net_window([hx(x + 71.0), hy(535.0), hx(width), hy(430.0)], 0);
        if !l.page {
            return;
        }
        let off = if l.language == 0 { hx(60.0).trunc() } else { 0.0 };
        let asian = l.language == 0xb;
        // The name centred in the plate by 0.9 of its message width (_TOGetMessageWH, size type 0).
        let w = crate::msgwin::plain_width(&l.name, f.font, f.metrics);
        f.text(self.c, &l.name, [hx(486.0) + off + (hx(410.0) - w * 0.9) * 0.5, hy(547.0)], 0, 0.64);
        let plate = [1330.0 / 2048.0, 0.0, 1680.0 / 2048.0, 50.0 / 1024.0];
        self.c.image_box(
            Image::BattleFrame,
            hx(486.0) + off,
            hy(586.0),
            hx(410.0),
            hy(42.0),
            plate,
            PLAIN,
            PLAIN,
        );
        if asian {
            self.words_at(
                [hx(520.0) + off - 7.0, hy(582.0) + 2.0, hx(85.0), hy(30.0)],
                [0.361_328_12, 0.011_718_75, 0.444_335_94, 0.041_015_625],
            );
        } else {
            self.words_at(
                [hx(520.0) + off, hy(582.0), hx(60.0), hy(58.0)],
                [0.361_328_12, 0.001_953_125, 0.443_359_38, 0.0625],
            );
        }
        // 9055c0 (shadowed digits ending at x), 902040 (the easy string at 0.78, gap 1), 905550 (shadowed
        // digits from x).
        f.number_shadowed(self.c, l.figures[0] as i32, hx(700.0) + off, hy(589.0), 0, 0.64);
        f.easy_text(self.c, "/", [(hx(705.0) + off).trunc(), hy(594.0).trunc()], 0, 0.78, 1.0, l.language);
        let mp = crate::menu_text::digits(l.figures[1] as i32);
        f.text_shadowed(self.c, &mp, [hx(740.0) + off, hy(589.0)], 0, 0.64);
        let shift = if asian { -5.0 } else { 0.0 };
        self.part_at(
            [hx(518.0) + off + shift, hy(635.0), hx(170.0), hy(30.0)],
            [0.0, 0.315_429_7, 0.3125, 0.375],
            PLAIN,
        );
        self.part_at(
            [hx(518.0) + off + shift, hy(670.0), hx(202.0), hy(30.0)],
            [0.0, 0.251_953_12, 0.371_093_75, 0.3125],
            PLAIN,
        );
        f.number_shadowed(self.c, i32::from(l.powers[0]), hx(800.0) + off, hy(630.0), 0, 0.64);
        f.number_shadowed(self.c, i32::from(l.powers[1]), hx(800.0) + off, hy(665.0), 0, 0.64);
        // The four element rows (895ae0 at trunc(rx 495 + the offsets), each trunc(ry 45) lower from
        // trunc(ry 706); read offline, re/tools/emu/libra_window.py).
        const LABELS: [[f32; 4]; 4] = [
            [0.041_015_625, 0.949_218_75, 0.134_765_62, 0.988_281_25],
            [0.041_015_625, 0.886_718_75, 0.134_765_62, 0.925_781_25],
            [0.230_468_75, 0.886_718_75, 0.324_218_75, 0.925_781_25],
            [0.418_945_3, 0.886_718_75, 0.512_695_3, 0.925_781_25],
        ];
        let rx0 = (hx(495.0) + off + shift).trunc();
        let mut y = hy(706.0).trunc();
        for (k, &bits) in l.rows.iter().enumerate() {
            self.c.image_box(
                Image::BattleFrame,
                hx(486.0) + off,
                y,
                hx(410.0),
                hy(42.0),
                plate,
                PLAIN,
                PLAIN,
            );
            self.part_at([hx(25.0) + rx0, hy(6.0) + y, hx(75.0), hy(26.0)], LABELS[k], PLAIN);
            self.part_at(
                [hx(125.0) + rx0, hy(2.0) + y, hx(225.0), hy(35.7)],
                [0.224_609_38, 0.949_218_75, 0.465_820_3, 0.988_281_25],
                PLAIN,
            );
            for (bit, at) in [(1, 125.0), (4, 188.0), (8, 251.0), (2, 316.0)] {
                if bits & bit == 0 {
                    self.part_at(
                        [hx(at) + rx0, hy(4.0) + y, hx(32.7), hy(32.7)],
                        [0.543_945_3, 0.951_171_9, 0.580_078_1, 0.986_328_1],
                        PLAIN,
                    );
                }
            }
            y += hy(45.0).trunc();
        }
        self.part_at(
            [hx(570.0) + off, hy(887.0), hx(229.0), hy(28.0)],
            [0.0, 0.196_289_06, 0.397_460_94, 0.249_023_44],
            PLAIN,
        );
        if let Some(text) = &l.status {
            // 905290: its glyphs' advances at the draw's scale, less the last spacing.
            let w = f.width(text, 0.64);
            f.text(self.c, text, [hx(684.5) + off - w * 0.5, hy(915.0)], 0, 0.64);
        }
        // 89c7d0: the scan text.
        f.text(self.c, &l.scan, [hx(915.0) + off, hy(590.0)], 0, 0.64);
    }

    /// UI commands of the scenes and the effects, in order: texts with the menu font (9016b0), the rest on the
    /// canvas.
    fn scene_ui(&mut self, list: &[crate::ui2d::UiCommand]) {
        for c in list {
            if let crate::ui2d::UiCommand::Text { bytes, at, scale, centred } = c {
                let x = if *centred { at[0] - self.s.font.width(bytes, *scale) * 0.5 } else { at[0] };
                self.s.font.text(self.c, bytes, [x, at[1]], 0, *scale);
            } else {
                self.c.effect_ui(std::slice::from_ref(c));
            }
        }
    }

    fn whole(&mut self) {
        self.c.set_window_scissor();
    }

    /// A window's item plates coming in from the screen's left edge, three rows of them.
    fn rows_in(&mut self, top: f32, lit: bool, mut t: f32) {
        let (u0, u1) = if lit { (438.0, 876.0) } else { (0.0, 438.0) };
        // (The screen's edge is further out in a wider window.)
        let beyond = self.c.margin()[0] * 3.75;
        for row in 0..3 {
            let x = ((t * (574.0 + beyond)) / 0.1 - (420.0 + beyond)).clamp(-420.0 - beyond, 154.0);
            let y = row as f32 * 52.0;
            t -= 0.1;
            self.frame([x - 30.0, y + top, 480.0, 50.0], [u0, 0.0, u1, 50.0], white(96.0), white(96.0));
            let v = row as f32 * 53.0;
            self.frame(
                [x, y + top + 3.0, 234.0, 44.0],
                [1553.0, v + 270.0, 1788.0, v + 315.0],
                white(64.0),
                white(64.0),
            );
        }
    }

    /// The running lines above and below a row of one column, `x` to `x` + 420 (HD units).
    fn row_lines(&mut self, row: usize, top: f32) {
        let i = row as f32;
        let y = i * 52.0 + top;
        for (y, v) in [(y, (i + 1.0) * 20.0), (y + 45.0, (i + 1.0) * 50.0)] {
            self.line(
                [hx(154.0), hy(y), hx(210.0), hy(3.0)],
                [0.0, v],
                [210.0, 3.0],
                0x0080_8080,
                white(64.0),
            );
            self.line(
                [hx(364.0), hy(y), hx(210.0), hy(3.0)],
                [210.0, v],
                [210.0, 3.0],
                white(64.0),
                0x0080_8080,
            );
        }
    }

    /// The light behind the entry in front (the menu's units for x and width; HD row).
    fn row_light(&mut self, x: f32, w: f32, y: f32) {
        let shade = pulse(self.v.clock, 5.0);
        self.frame_at([x, hy(y), w, hy(50.0)], [1619.0, 105.0, 1920.0, 156.0], shade, shade);
    }
}

/// The wheel in the battle frames.
const WHEEL: [f32; 4] = [1759.0, 1.0, 1835.0, 77.0];
/// A list entry's width in the menu's units (420 HD units, whole).
const ENTRY_W: f32 = 112.0;

/// Draw the battle's screen.
pub fn draw(c: &mut Canvas, view: &MenuView, screen: &Screen<'_>) {
    let mut d = Draw { c, s: screen, v: view };
    d.whole();
    d.dim();
    // 89b360: the scenes of layer 0 first.
    d.scene_ui(&view.scene_ui[0]);
    d.whole();
    d.numbers();
    for line in view.notices.iter().flatten() {
        d.notice(line);
    }
    if view.status_shown {
        d.status();
    }
    // 895390 (after the status window and the enemies' overdrive bars).
    if let Some(l) = &view.libra {
        d.libra(l);
    }
    // 89b360: the overdrive windows after the status window.
    if let Some(w) = &view.limit_window {
        d.limit_window(w);
    }
    if let Some((at, shown)) = view.limit_timer {
        d.limit_timer(at, shown);
    }
    if view.slot.is_some() {
        d.marker();
        if let Some(list) = &view.turn_list {
            d.turn_list(list);
        }
        for w in &view.windows {
            match w.kind {
                WindowKind::Main => d.main_window(w),
                WindowKind::List => d.list_window(w),
                WindowKind::Switch => d.switch_window(w),
                WindowKind::Overdrive | WindowKind::Side => d.side_window(w),
                WindowKind::Summon => d.summon_window(w),
                WindowKind::Equipment => d.equipment_window(w),
                WindowKind::Gil => d.gil_window(w),
            }
        }
        d.target_cursors();
        d.help();
        // 893a30 after the help window.
        if let Some(s) = &view.sensor {
            d.sensor(s);
        }
        // 895140 after the sensor window.
        if let Some((rect, texts)) = &view.info_line {
            d.info_line(*rect, texts);
        }
    }
    // 89b360: the scenes of layer 1 after the windows (over the whole screen).
    d.whole();
    d.scene_ui(&view.scene_ui[1]);
    d.scene_ui(&view.effect_ui);
    d.whole();
    c.finish();
}

impl Draw<'_, '_> {
    /// The damage numbers.
    fn numbers(&mut self) {
        let [mx, my] = self.c.margin().map(|m| m as i32);
        for n in &self.v.numbers {
            let Some(&(_, p)) = self.v.number_points.iter().find(|p| p.0 == n.slot) else { continue };
            let Some(p) = (self.s.project)(p) else { continue };
            let mut at = p.map(|v| v as i32);
            if n.inside {
                at = [at[0].clamp(0x1b - mx, 0x1e5 + mx), at[1].clamp(0x22 - my, 0x187 + my)];
            }
            let (x, y) = (at[0] + i32::from(n.offset[0]), at[1] + i32::from(n.offset[1]));
            let (right, bottom) = (x + i32::from(n.size[0]), y + i32::from(n.size[1]));
            if right < -mx || x > 0x200 + mx || bottom < -my || y > 0x1a0 + my {
                continue;
            }
            let (x, y) = (x as f32, y as f32);
            let shade = u32::from_le_bytes([n.rgb[0], n.rgb[1], n.rgb[2], n.alpha]);
            match n.sign {
                Sign::Digit(v) => {
                    let u = f32::from(v % 5) * 49.0 + 444.0;
                    let w = f32::from(v / 5) * 65.0 + 254.0;
                    let uv = [u / 1024.0, w / 1024.0, u / 1024.0 + 0.047_851_562, w / 1024.0 + 0.063_476_56];
                    self.part_at([x, y, hx(34.0), hy(45.0)], uv, shade);
                }
                Sign::Overkill | Sign::Guard | Sign::Miss | Sign::Mp => {
                    let (w, h, px) = match n.sign {
                        Sign::Overkill => (310.0, 38.0, [108.0, 452.0, 550.0, 506.0]),
                        Sign::Guard => (208.0, 60.0, [632.0, 382.0, 952.0, 474.0]),
                        Sign::Miss => (158.0, 38.0, [304.0, 392.0, 464.0, 432.0]),
                        _ => (86.5, 45.0, [0.0, 382.0, 73.0, 420.0]),
                    };
                    let uv = [px[0] / 1024.0, px[1] / 512.0, px[2] / 1024.0, px[3] / 512.0];
                    let a = u32::from(n.alpha) << 24 | 0x0080_8080;
                    self.c.image_box(Image::Icon, x, y, hx(w), hy(h), uv, a, a);
                }
            }
        }
        self.c.finish();
    }

    /// The word "HP" or "MP" (the menu's units, from a place's HD offset).
    fn hp_word(&mut self, x: f32, y: f32) {
        self.words_at(
            [x, y, hx(61.5), hy(23.0)],
            [0.347_656_25, 0.014_648_437_5, 0.425_781_25, 0.040_039_062],
        );
    }

    fn mp_word(&mut self, x: f32, y: f32) {
        self.words_at(
            [x, y, hx(49.0), hy(23.0)],
            [0.498_046_88, 0.014_648_437_5, 0.556_640_6, 0.040_039_062],
        );
    }

    /// HP's colour by how weak it is.
    fn weak_colour(weak: u8) -> u8 {
        match weak {
            0 => colour::WHITE,
            1 | 2 => colour::YELLOW,
            _ => 0x53,
        }
    }

    /// The status window.
    fn status(&mut self) {
        let status = self.v.status.clone();
        for (i, row) in status.rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let Some(who) = self.v.characters.iter().find(|c| c.slot == row.slot).cloned() else { continue };
            let (x, y) = (hx(1231.0), hy(0x343 as f32 + i as f32 * 52.0));
            let chosen = self.v.targets >> row.slot & 1 != 0;
            let light = |d: &mut Self| {
                d.frame_at(
                    [x - hx(65.0), y - hy(2.0), hx(680.0), hy(52.0)],
                    [1536.0, 458.0, 2047.0, 510.0],
                    PLAIN,
                    PLAIN,
                );
            };
            let f = self.s.font;
            let hp_colour = Self::weak_colour(row.weak);
            match status.kind {
                0 | 1 => {
                    if chosen {
                        light(self);
                    }
                    f.text(self.c, &who.name, [x + hx(21.0), y - hy(4.0)], hp_colour, 0.68);
                    let (now, most, c) = if status.kind == 0 {
                        self.hp_word(x + hx(240.0), y + hy(5.0));
                        (row.hp.shown, who.max_hp, hp_colour)
                    } else {
                        self.mp_word(x + hx(240.0), y + hy(5.0));
                        // (In the HP's colour too: the original passes the same byte.)
                        (row.mp.shown, who.max_mp, hp_colour)
                    };
                    f.number(self.c, now, x + hx(395.0), y + hy(-2.0), c, 0.65);
                    // 901660("/", rx 420 + x, ry 6 + y, 0, 0.65, 0): the easy string.
                    f.easy_text(
                        self.c,
                        "/",
                        [x + hx(420.0), y + hy(6.0)],
                        colour::WHITE,
                        0.65,
                        0.0,
                        self.v.language,
                    );
                    f.number(self.c, most, x + hx(540.0), y + hy(-2.0), colour::WHITE, 0.65);
                }
                // The name and, one at a time, the statuses.
                2 => {
                    if chosen {
                        light(self);
                    }
                    f.text(self.c, &who.name, [x + hx(21.0), y - hy(4.0)], hp_colour, 0.68);
                    if let Some(text) = self.v.status_texts[i].clone() {
                        f.text_shadowed(self.c, &text, [x + hx(279.0), y + hy(4.0)], colour::WHITE, 0.78);
                    }
                }
                _ => {
                    if self.v.slot == Some(row.slot) {
                        self.frame_at(
                            [x - hx(65.0), y - hy(2.0), hx(680.0), hy(52.0)],
                            [983.0, 95.0, 1584.0, 147.0],
                            PLAIN,
                            PLAIN,
                        );
                    }
                    self.overdrive_bar(row.overdrive_shown, [x + hx(21.0), y + hy(35.0), hx(520.0), hy(8.0)]);
                    f.text(self.c, &who.name, [x + hx(21.0), y - hy(4.0)], hp_colour, 0.68);
                    self.hp_word(x + hx(240.0), y + hy(5.0));
                    f.number(self.c, row.hp.shown, x + hx(395.0), y + hy(-2.0), hp_colour, 0.65);
                    self.mp_word(x + hx(420.0), y + hy(5.0));
                    f.number(self.c, row.mp.shown, x + hx(540.0), y + hy(-2.0), colour::WHITE, 0.65);
                }
            }
        }
        self.c.finish();
    }

    /// An overdrive gauge (the menu's units), of the full length's parts.
    fn overdrive_bar(&mut self, value: i32, at: [f32; 4]) {
        let [x, y, w, h] = at;
        let full = self.v.overdrive_full.max(1);
        if full <= value {
            let shade = pulse(self.v.clock, 3.0);
            self.frame_at(
                [x - hx(6.0), y - hy(4.0), hx(12.0) + w, hy(8.0) + h],
                [870.0, 260.0, 1332.0, 277.0],
                shade,
                shade,
            );
        }
        self.box_at([x - hx(2.0), y - hy(2.0), hx(4.0) + w, hy(4.0) + h], 0x8000_0000, 0x8000_0000);
        let inner = [hx(1.0) + x, hy(1.0) + y, w - hx(2.0), h - hy(2.0)];
        self.box_at(inner, 0x401a_1a1a, 0x401a_1a1a);
        let part = inner[2] * value as f32 / full as f32;
        if full <= value {
            self.box_at([inner[0], inner[1], part, inner[3]], 0x8000_53ff, 0x8000_53ff);
        } else if value > 0 {
            self.box_at([inner[0], inner[1], part, inner[3]], 0x8000_d2ff, 0x8000_8aff);
        }
    }

    /// The marker over the character's head.
    fn marker(&mut self) {
        let Some(head) = self.v.head else { return };
        let (s, c) = (f64::from(self.v.marker_turn).sin() as f32, f64::from(self.v.marker_turn).cos() as f32);
        let point = |x: f32, y: f32| (self.s.project)([c * x + head[0], y + head[1], s * x + head[2]]);
        let (Some(a), Some(b), Some(e)) = (point(0.0, -0.3), point(-1.0, -2.3), point(1.0, -2.3)) else {
            return;
        };
        let [side, tip] = self.v.marker_colors;
        let corner = |p: [f32; 2], word: u32| Corner {
            x: p[0].trunc(),
            y: p[1].trunc(),
            u: 0.0,
            v: 0.0,
            rgba: rgba(word),
        };
        self.c.quad_corners([corner(a, tip), corner(b, side), corner(e, side), corner(e, side)], None);
        self.c.finish();
    }

    /// A notice, centred on the help line's plate.
    fn notice(&mut self, line: &[u8]) {
        self.help_plate();
        let f = self.s.font;
        let x = (512.0 - f.width(line, 0.78)) * 0.5;
        f.text(self.c, line, [x, hy(101.0)], colour::WHITE, 0.78);
    }

    /// The plate of the help line and the notices.
    fn help_plate(&mut self) {
        self.frame([145.0, 96.0, 1600.0, 55.0], [0.0, 544.0, 1600.0, 599.0], PLAIN, 0x0080_8080);
        self.words_at(
            [hx(145.0), hy(78.0), hx(95.0), hy(22.0)],
            [0.653_320_3, 0.941_406_25, 0.754_882_8, 0.964_843_75],
        );
        self.c.finish();
    }

    /// TOBtlDrawHelpWin (8936d0): the plate and the help text at (rx 235, ry 101), 0.78. While the info line
    /// shows, a text wider than rx 435 runs inside the font scissor (40, 40) – (178, 62): at its run's x, with a
    /// second copy 20 after its end once that end is left of 158.
    fn help(&mut self) {
        let Some(help) = self.v.help.clone().filter(|_| self.v.help_shown) else { return };
        self.whole();
        self.help_plate();
        let f = self.s.font;
        let (x, y) = (hx(235.0), hy(101.0));
        let width = f.width(&help, 0.78);
        match self.v.help_run.filter(|_| hx(435.0) < width) {
            Some(run) => {
                self.c.set_font_scissor(40.0, 40.0, 178.0, 62.0);
                f.text(self.c, &help, [x + run, y], colour::WHITE, 0.78);
                if f64::from(x) + f64::from(run) + f64::from(width) < 158.0 {
                    f.text(self.c, &help, [x + run + width + 20.0, y], colour::WHITE, 0.78);
                }
                self.c.clear_scissor();
            }
            None => f.text(self.c, &help, [x, y], colour::WHITE, 0.78),
        }
    }

    /// TOBtlDrawInfoWinMes (895140): the line's texts inside its font scissor, 0.78.
    fn info_line(&mut self, rect: [i16; 4], texts: &[(Vec<u8>, [f32; 2])]) {
        let [x0, y0, x1, y1] = rect.map(f32::from);
        self.c.set_font_scissor(x0, y0, x1, y1);
        for (text, at) in texts {
            self.s.font.text(self.c, text, *at, colour::WHITE, 0.78);
        }
        self.c.clear_scissor();
    }

    /// The main window.
    fn main_window(&mut self, w: &WindowView) {
        if w.age < 0.2 {
            self.wheel_opening([127.0, 949.0], w.age / 0.2);
            self.c.finish();
            return;
        }
        let top = 808.0;
        let row = f32::from((w.cursor - w.top) / w.columns.max(1));
        self.row_light(hx(154.0), ENTRY_W, row * 52.0 + top);
        self.rows_in(top, w.overdrive != 0, w.age - 0.2);
        self.overdrive_tags(w);
        if w.age > 0.5 {
            for i in 0..3 {
                self.row_lines(i, top);
            }
        }
        self.scroll_bar(
            [hx(570.0), hy(top), hx(8.0), hy(154.0)],
            i32::from(w.top / w.columns.max(1)),
            i32::from(w.rows),
            w.entries.len() as i32,
        );
        self.wheel([127.0, 949.0]);
        if w.overdrive > 1 && w.age > 0.5 {
            self.overdrive_rings(w.age - 0.5);
        }
        let t = ((w.age - 0.2) / 0.3).clamp(0.0, 1.0);
        let shade = white(t * 128.0);
        let x = t * 132.0;
        self.part([x - 52.0, 902.0, 477.0, 149.0], [0.0, 0.696_289_06, 0.464_843_75, 0.841_796_9], shade);
        self.part(
            [x + 11.0, 964.0, 182.4, 24.0],
            [0.346_679_7, 0.589_843_75, 0.569_335_94, 0.619_140_6],
            shade,
        );
        self.part([x + 220.0, 964.0, 225.0, 28.0], [0.0, 0.395_507_8, 0.221_679_69, 0.422_851_56], shade);
        self.c.finish();
        // The entries, centred in their width.
        self.c.set_scissor_corners(
            hx(191.0).trunc(),
            hy(top + 3.0).trunc(),
            hx(574.0).trunc(),
            hy(962.0).trunc(),
        );
        let f = self.s.font;
        let (x0, y0) = (hx(154.0), hy(top + 3.0));
        for (i, e) in self.shown(w) {
            let width = f.width(&e.name, 0.78);
            let x = ((ENTRY_W - width) * 0.5 + x0).trunc();
            let y = (hy((i / i32::from(w.columns.max(1))) as f32 * 52.0) + y0).trunc();
            let c = if e.refused { colour::GREY } else { colour::WHITE };
            f.text(self.c, &e.name, [x, y], c, 0.78);
        }
        self.whole();
        let y = (hy(row * 52.0 + 5.0) + y0).trunc();
        if !self.v.choosing_targets {
            self.hand(hx(191.0).trunc(), y);
        }
        self.c.finish();
    }

    /// The entries in view (their position from the first shown).
    fn shown<'w>(&self, w: &'w WindowView) -> impl Iterator<Item = (i32, &'w EntryView)> + use<'w> {
        let top = w.top.max(0) as usize;
        let count = (w.rows * w.columns).max(0) as usize;
        w.entries
            .iter()
            .skip(top)
            .take(count)
            .enumerate()
            .map(|(i, e)| (i as i32, e))
            .filter(|(_, e)| !e.hidden)
    }

    /// The overdrive menu's tags above the main window.
    fn overdrive_tags(&mut self, w: &WindowView) {
        let t = ((w.age - 0.2) / 0.3).clamp(0.0, 1.0);
        let off = (1.0 - t) * 300.0;
        let shade = pulse(self.v.clock, 5.0);
        // The glint runs along the tag.
        let other = |d: &mut Self, y: f32| {
            d.frame([off + 141.0, y, 365.0, 31.0], [270.0, 111.0, 635.0, 142.0], shade, shade);
        };
        let full = |d: &mut Self, y: f32| {
            d.frame([off + 141.0, y, 332.0, 32.0], [274.0, 61.0, 606.0, 93.0], shade, shade);
        };
        let run = |d: &mut Self, length: f32, y: f32| {
            let p = (w.age - 0.2) * 0.5;
            let g = p - p.trunc();
            let a = white(64.0 - g * 64.0);
            d.frame([g * length + 141.0 + off, y, 50.0, 25.0], [1853.0, 44.0, 1903.0, 69.0], a, a);
        };
        let full_word = [0.0625, 0.456_054_7, 0.334_960_94, 0.492_187_5];
        let other_word = [0.060_546_875, 0.514_648_44, 0.481_445_3, 0.549_804_7];
        match w.overdrive {
            1 => {
                other(self, 775.0);
                run(self, 315.0, 778.0);
                self.part([off + 175.0, 779.0, 302.0, 24.0], other_word, PLAIN);
            }
            2 => {
                full(self, 775.0);
                run(self, 282.0, 778.0);
                self.part([off + 175.0, 779.0, 201.0, 24.0], full_word, PLAIN);
            }
            3 => {
                full(self, 742.0);
                other(self, 775.0);
                run(self, 282.0, 745.0);
                run(self, 315.0, 778.0);
                self.part([off + 175.0, 747.0, 201.0, 24.0], full_word, PLAIN);
                self.part([off + 175.0, 779.0, 302.0, 24.0], other_word, PLAIN);
            }
            _ => {}
        }
    }

    /// The beat of a full overdrive gauge on the wheel.
    fn overdrive_rings(&mut self, t: f32) {
        self.frame([126.0, 948.0, 56.0, 56.0], [109.0, 53.0, 191.0, 135.0], white(37.0), white(37.0));
        let part = [195.0, 54.0, 271.0, 130.0];
        let p = t / 1.4;
        let t = (p - p.trunc()) * 1.4;
        let ring = |d: &mut Self, r: f32, shade: u32| {
            d.frame([154.0 - r, 976.0 - r, r * 2.0, r * 2.0], part, shade, shade);
        };
        if t <= 0.9 {
            let k = t / 0.3;
            let r = ((k - k.trunc()) * 7.5 + 21.0).clamp(21.0, 26.0);
            ring(self, r, PLAIN);
        }
        for start in [0.3, 0.6, 0.9] {
            if t > start && t <= start + 0.5 {
                let k = t - start;
                ring(self, k * 2.0 * 11.5 + 26.0, white(128.0 - k * 96.0 * 2.0));
            }
        }
    }

    /// A list of commands or items in two columns.
    fn list_window(&mut self, w: &WindowView) {
        let top = 835.0;
        let columns = i32::from(w.columns.max(1));
        let at = i32::from(w.cursor - w.top);
        if (0..columns * 3).contains(&at) {
            self.row_light(
                hx(154.0) + (at % columns) as f32 * ENTRY_W,
                ENTRY_W,
                (at / columns) as f32 * 52.0 + top,
            );
        }
        let mut t = w.age;
        let out = ENTRY_W + self.c.margin()[0];
        for row in 0..3 {
            let y = row as f32 * 52.0;
            let x = ((t * (hx(154.0) + out)) / 0.1 - out).clamp(-out, hx(154.0));
            let plate = [0.0, 0.0, 438.0, 50.0];
            self.frame_at([x, hy(y + top), ENTRY_W, hy(50.0)], plate, white(96.0), white(96.0));
            let v = row as f32 * 53.0;
            self.frame_at(
                [x, hy(y + top + 3.0), hx(234.0), hy(44.0)],
                [1553.0, v + 270.0, 1788.0, v + 315.0],
                white(64.0),
                white(64.0),
            );
            let x = ((hx(154.0) + ENTRY_W + out) * t / 0.1 - out).clamp(-out, hx(154.0) + ENTRY_W);
            self.frame_at([x, hy(y + top), ENTRY_W, hy(50.0)], plate, white(96.0), white(96.0));
            t -= 0.1;
        }
        if w.age > 0.3 {
            for row in 0..3 {
                let i = row as f32;
                for column in 0..2 {
                    let x = hx(154.0) + ENTRY_W * column as f32;
                    let u = if column == 0 { 0.0 } else { i * 20.0 };
                    for (y, v) in [(top, (i + 1.0) * 20.0), (top + 45.0, (i + 1.0) * 50.0)] {
                        let y = hy(i * 52.0 + y);
                        let half = ENTRY_W * 0.5;
                        self.line([x, y, half, hy(3.0)], [u, v], [210.0, 3.0], 0x0080_8080, white(64.0));
                        self.line(
                            [x + half, y, half, hy(3.0)],
                            [u + 210.0, v],
                            [210.0, 3.0],
                            white(64.0),
                            0x0080_8080,
                        );
                    }
                }
            }
        }
        self.list_entries(w, top, if w.counts == Counts::Held { 74.0 } else { 75.0 });
    }

    /// The bar, the entries and the hand of a list (`top` its first row).
    fn list_entries(&mut self, w: &WindowView, top: f32, limit: f32) {
        let columns = i32::from(w.columns.max(1));
        let at = i32::from(w.cursor - w.top);
        self.scroll_bar(
            [hx(150.0) + ENTRY_W, hy(835.0), hx(8.0), hy(154.0)],
            i32::from(w.top) / columns,
            i32::from(w.rows),
            (w.entries.len() as i32 - 1 + columns) / columns,
        );
        self.c.finish();
        let (x0, y0) = (hx(154.0), hy(top + 3.0));
        let right = if columns > 1 { 994.0 } else { 574.0 };
        self.c.set_scissor_corners(x0.trunc(), hy(top).trunc(), hx(right).trunc(), hy(top + 154.0).trunc());
        let f = self.s.font;
        let centred = matches!(w.kind, WindowKind::Overdrive | WindowKind::Side | WindowKind::Summon);
        for (i, e) in self.shown(w) {
            let x = (i % columns) as f32 * ENTRY_W + x0.trunc();
            let y = (hy((i / columns) as f32 * 52.0) + y0).trunc();
            let c = if e.refused { colour::GREY } else { colour::WHITE };
            if let Some(n) = e.icon.filter(|_| !centred) {
                self.icon(
                    [
                        x + hx(37.0),
                        y + hy(if w.kind == WindowKind::Equipment { 2.0 } else { 3.0 }),
                        hx(29.0),
                        hy(36.0),
                    ],
                    n,
                );
                if e.equipped {
                    self.icon([x + hx(37.0), y + hy(2.0), hx(29.0), hy(36.0)], 0x31);
                }
                self.c.finish();
            }
            if centred {
                f.text_limited(self.c, &e.name, [ENTRY_W * 0.5 + x, y], limit, c, 0.78, true);
            } else {
                f.text_limited(self.c, &e.name, [x + hx(72.0), y], limit, c, 0.78, false);
            }
            if w.counts == Counts::Held || (w.counts == Counts::Cost && e.count > 0) {
                f.number_shadowed(self.c, e.count, x + ENTRY_W - hx(28.0), y, c, 0.78);
            }
        }
        self.whole();
        if (0..columns * i32::from(w.rows)).contains(&at) && !self.v.choosing_targets {
            let x = (at % columns) as f32 * ENTRY_W + hx(191.0).trunc();
            self.hand(x, (hy((at / columns) as f32 * 52.0 + 5.0) + y0).trunc());
        }
        self.c.finish();
    }

    /// The overdrive menu (to the left) and the side menu (to the right), in the main window's place.
    fn side_window(&mut self, w: &WindowView) {
        if w.age < 0.2 {
            let t = (w.age / 0.2).clamp(0.0, 1.0);
            let off = (1.0 - t) * 27.0;
            self.frame(
                [off + 127.0, off + 949.0, t * 54.0, t * 54.0],
                [1762.0, 0.0, 1838.0, 76.0],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            return;
        }
        let top = 808.0;
        let overdrive = w.kind == WindowKind::Overdrive;
        let row = f32::from((w.cursor - w.top) / w.columns.max(1));
        self.row_light(hx(154.0), ENTRY_W, row * 52.0 + top);
        self.rows_in(top, overdrive && w.overdrive != 0, w.age - 0.2);
        if w.age > 0.5 {
            for i in 0..3 {
                self.row_lines(i, top);
            }
        }
        self.wheel([127.0, 949.0]);
        if overdrive && w.overdrive > 1 && w.age > 0.5 {
            self.overdrive_rings(w.age - 0.5);
        }
        let t = ((w.age - 0.2) / 0.3).clamp(0.0, 1.0);
        let shade = white(t * 128.0);
        let x = t * 132.0;
        self.part([x - 52.0, 902.0, 477.0, 149.0], [0.0, 0.696_289_06, 0.464_843_75, 0.841_796_9], shade);
        self.part(
            [x + 11.0, 964.0, 182.4, 24.0],
            [0.346_679_7, 0.589_843_75, 0.569_335_94, 0.619_140_6],
            shade,
        );
        if overdrive {
            self.part(
                [x + 220.0, 964.0, 225.0, 28.0],
                [0.470_703_12, 0.395_507_8, 0.690_429_7, 0.422_851_56],
                shade,
            );
        } else {
            self.part(
                [454.0 - t * 300.0, 779.0, 225.0, 28.0],
                [0.242_187_5, 0.395_507_8, 0.461_914_06, 0.422_851_56],
                PLAIN,
            );
        }
        self.list_entries(w, top, 80.0);
    }

    /// The plates of a one-column list low on the screen, with its light and lines.
    fn column(&mut self, w: &WindowView) {
        let top = 835.0;
        let row = f32::from((w.cursor - w.top) / w.columns.max(1));
        self.row_light(hx(154.0), ENTRY_W, row * 52.0 + top);
        self.rows_in(top, false, w.age);
        if w.age > 0.3 {
            for i in 0..3 {
                self.row_lines(i, top);
            }
        }
    }

    /// The aeons, with the plate of the one in front (or the three sisters').
    fn summon_window(&mut self, w: &WindowView) {
        self.column(w);
        self.list_entries(w, 835.0, 80.0);
        let front = w.entries.get(w.cursor.max(0) as usize);
        let slots: Vec<u8> = match front.map(|e| e.slot) {
            Some(Some(s)) => vec![s],
            Some(None) => vec![0xf, 0x10, 0x11],
            None => Vec::new(),
        };
        let single = slots.len() == 1;
        for (i, s) in slots.into_iter().enumerate() {
            let Some(who) = self.v.characters.iter().find(|c| c.slot == s).cloned() else { continue };
            let place = if single { 2 } else { i };
            let at = [hx(194.0).trunc(), (hy(115.0) * place as f32 + 183.0).trunc()];
            self.net_window([at[0], at[1], hx(344.0), hy(114.0)], 0);
            self.c.finish();
            let f = self.s.font;
            let width = f.width(&who.name, 0.7);
            let x = (hx(344.0) - width) * 0.5 + at[0];
            f.text(self.c, &who.name, [x, hy(16.0) + at[1]], colour::WHITE, 0.7);
            self.parameter_plate(&who, [hx(15.0) + at[0], hy(61.0) + at[1]]);
        }
        self.c.finish();
    }

    /// Weapons or armour, with the abilities of the piece in front.
    fn equipment_window(&mut self, w: &WindowView) {
        self.column(w);
        self.list_entries(w, 835.0, 80.0);
        let Some(e) = w.entries.get(w.cursor.max(0) as usize).filter(|e| !e.abilities.is_empty()) else {
            return;
        };
        let f = self.s.font;
        let widest = e.abilities.iter().flatten().map(|a| f.width(&a.1, 0.78)).fold(0.0f32, f32::max).trunc();
        let width = hx(300.0).trunc().max(widest);
        let n = e.abilities.len() as f32;
        let x = hx(30.0) + hx(574.0);
        let y = hy(835.0) - if n > 3.0 { hy((n - 3.0) * 52.0) } else { 0.0 };
        self.net_window([x, y, hx(90.0) + width, hy(n * 52.0 - 2.0)], 0);
        self.c.finish();
        for (i, a) in e.abilities.iter().enumerate() {
            let row = 3.0 + i as f32 * 52.0;
            match a {
                None => {
                    let text = self.v.empty_slot.clone();
                    f.text_shadowed(self.c, &text, [hx(16.0) + x, hy(row) + y], colour::WHITE, 0.78);
                }
                Some((icon, name)) => {
                    self.icon([hx(11.0) + x, hy(row + 4.0) + y, hx(29.0), hy(36.0)], *icon);
                    self.c.finish();
                    f.text_shadowed(self.c, name, [hx(45.0) + x, hy(row) + y], colour::WHITE, 0.78);
                }
            }
        }
        self.c.finish();
    }

    /// The gil to pay and what is left.
    fn gil_window(&mut self, _w: &WindowView) {
        let f = self.s.font;
        let [ask, left] = self.v.gil_texts.clone();
        let words = f.width(&ask, 0.78).max(f.width(&left, 0.78));
        let inner = words + 54.0 + 10.0;
        let (x, y) = (hx(154.0), hy(835.0));
        let mut right = hx(30.0) * 2.0 + (x + inner);
        let bottom = hy(20.0) * 2.0 + (y + 32.0);
        if right - x < self.v.gil_width {
            right = self.v.gil_width + x;
        }
        self.net_window([x, y, right - x, bottom - y], 0);
        self.c.finish();
        let (tx, ty) = (x + hx(30.0), y + hy(20.0));
        let end = inner + tx;
        f.text_shadowed(self.c, &ask, [tx, ty], colour::WHITE, 0.78);
        self.box_at(
            [(end - 6.0) - f32::from(self.v.gil.digit) * 6.0, ty, 6.0, 16.0],
            0x8000_8080,
            0x8000_8080,
        );
        self.c.finish();
        let rest = (ty + 18.0) - 2.0;
        f.text_shadowed(self.c, &left, [tx, rest], colour::WHITE, 0.78);
        // (Each number's nine digits stand 6 apart, from the right; the places above it are blank.)
        for (value, y) in [(self.v.gil.amount, ty), (self.v.gil.held - self.v.gil.amount, rest)] {
            for (i, d) in crate::menu_text::digits(value).into_iter().rev().enumerate() {
                f.text_shadowed(self.c, &[d], [end - 6.0 * (i + 1) as f32, y], colour::WHITE, 0.78);
            }
        }
        self.c.finish();
    }

    /// Who can come in, each on a plate.
    fn switch_window(&mut self, w: &WindowView) {
        if w.age < 0.2 {
            self.wheel_opening([153.0, 201.0], w.age / 0.2);
            self.c.finish();
            return;
        }
        let t = ((w.age - 0.2) / 0.2).clamp(0.0, 1.0);
        for (i, e) in w.entries.iter().enumerate() {
            let Some(who) = e.slot.and_then(|s| self.v.characters.iter().find(|c| c.slot == s)).cloned()
            else {
                continue;
            };
            let y = i as f32 * 114.0 * t + 240.0;
            let at = [hx(180.0), hy(y), hx(344.0), hy(116.0)];
            self.net_window(at, 4);
            self.character_plate(&who, [hx(180.0).trunc(), hy(y).trunc()]);
            self.net_window(at, if i as i16 == w.cursor { 3 } else { 2 });
            self.c.finish();
        }
        self.wheel([154.0, 201.0]);
        let shade = white(t * 128.0);
        self.part(
            [t * 132.0 - 25.0, 154.0, 477.0, 149.0],
            [0.0, 0.696_289_06, 0.464_843_75, 0.841_796_9],
            shade,
        );
        self.part(
            [t * 132.0 + 38.0, 216.0, 170.5, 29.0],
            [0.0, 0.589_843_75, 0.195_312_5, 0.623_046_9],
            shade,
        );
        self.c.finish();
    }

    /// A character's plate: face, name, HP, MP and the overdrive gauge (the menu's units).
    fn character_plate(&mut self, who: &CharacterView, at: [f32; 2]) {
        let [x, y] = at;
        let f = self.s.font;
        self.face(self.face_of(who.slot), [x + hx(20.0), y + hy(14.0), hx(70.0), hy(50.0)]);
        self.c.finish();
        let width = f.width(&who.name, 0.71);
        f.text(self.c, &who.name, [x + hx(210.0) - width * 0.5, y + hy(16.0)], colour::WHITE, 0.71);
        self.parameter_plate(who, [x + hx(12.0), y + hy(62.0)]);
    }

    /// HP, MP and the overdrive gauge on their plate (the menu's units).
    fn parameter_plate(&mut self, who: &CharacterView, at: [f32; 2]) {
        let [x, y] = at;
        let f = self.s.font;
        self.frame_at([x, y, hx(320.0), hy(45.0)], [984.0, 98.0, 1581.0, 148.0], PLAIN, PLAIN);
        let full = self.v.overdrive_full;
        let value = if who.overdrive_max > 0 { who.overdrive * full / who.overdrive_max } else { 0 };
        self.overdrive_bar(value, [x + hx(10.0), y + hy(29.0), hx(300.0), hy(8.0)]);
        self.hp_word(x + hx(5.0), y + hy(2.0));
        self.mp_word(x + hx(185.0), y + hy(2.0));
        self.c.finish();
        let c = Self::weak_colour(who.weak);
        f.number(self.c, who.hp, x + hx(160.0), y - hy(4.0), c, 0.65);
        f.number(self.c, who.mp, x + hx(305.0), y - hy(4.0), colour::WHITE, 0.65);
    }

    fn face_of(&self, slot: u8) -> Face {
        self.v
            .faces
            .iter()
            .find(|f| f.0 == slot)
            .map_or_else(|| if slot < 8 { Face::Character(slot) } else { Face::Aeon }, |f| f.1)
    }

    /// A turn list face (the menu's units).
    fn face(&mut self, face: Face, at: [f32; 4]) {
        let [x, y, w, h] = at;
        let sheet = |n: i32| {
            let u = (n % 2) as f32 * 129.0 + 768.0;
            let v = (n / 2) as f32 * 96.0;
            [u / 1024.0, v / 1024.0, (u + 120.0) / 1024.0, (v + 80.0) / 1024.0]
        };
        let uv = match face {
            Face::Character(n) => sheet(i32::from(n)),
            Face::Aeon => sheet(8),
            Face::Boss => sheet(10),
            Face::Monster => sheet(9),
            Face::Special => [0.875_976_56, 0.5625, 0.993_164_06, 0.640_625],
            Face::SecondLook => [0.75, 0.656_25, 0.867_187_5, 0.734_375],
            Face::Number(n) => {
                self.part_at(at, [0.875_976_56, 0.468_75, 0.993_164_06, 0.546_875], PLAIN);
                let u = (f32::from(n) * 31.0 + 769.0) / 1024.0;
                self.part_at(
                    [w * 0.3 + x, h * 0.2 + y, w * 0.4, h * 0.6],
                    [u, 0.810_546_9, u + 0.029_296_875, 0.855_468_75],
                    PLAIN,
                );
                return;
            }
            Face::Letter(n) => {
                self.part_at(at, [0.75, 0.5625, 0.867_187_5, 0.640_625], PLAIN);
                let mut u = (f32::from(n % 4) * 60.0 + 769.0) / 1024.0;
                if n == 4 {
                    u += 0.000_976_562_5;
                }
                let v = if n < 4 { 0.873_046_9 } else { 0.931_640_6 };
                self.part_at(
                    [w * 0.52 + x, h * 0.55 + y, w * 0.288, h * 0.4],
                    [u, v, u + 0.045_898_438, v + 0.048_828_125],
                    PLAIN,
                );
                return;
            }
        };
        self.part_at(at, uv, PLAIN);
    }

    /// The turn list.
    fn turn_list(&mut self, list: &TurnList) {
        let (x0, y0, x1, y1) = (hx(1637.0), hy(194.0), hx(1765.0), hy(482.0));
        self.whole();
        self.net_window([x0 - hx(8.0), y0 - hy(8.0), hx(16.0) + (x1 - x0), hy(16.0) + (y1 - y0)], 0);
        if list.scroll > 0 {
            self.list_arrow([x0 + hx(44.0), y0 - hy(10.0)], true);
        }
        if list.scroll < 10 {
            self.list_arrow([x0 + hx(44.0), y1 + hy(10.0)], false);
        }
        self.scroll_bar([x0, y0, hx(8.0), y1 - y0], i32::from(list.scroll), 6, 16);
        self.c.set_scissor_corners(x0, y0, x1, y1);
        for (i, row) in list.rows.iter().enumerate() {
            let Some(row) = row else { continue };
            if row.motion == Motion::MoveOut {
                continue;
            }
            let y = hy(f32::from(list.offset) * 48.0 / 22.0 + f32::from(row.y) / 22.0 * 48.0) + y0;
            if i == 0 && list.offset == 0 {
                self.part_at(
                    [x1 - hx(23.0), y0 + hy(7.0), hx(23.0), hy(33.0)],
                    [0.707_031_25, 0.289_062_5, 0.739_257_8, 0.334_960_94],
                    PLAIN,
                );
            }
            self.turn_row(row, [hx(15.0) + f32::from(row.x) + x0, y]);
        }
        self.c.finish();
        if self.v.choosing_targets {
            self.c.set_scissor_corners((x0 - 30.0).trunc(), y0.trunc(), x1.trunc(), y1.trunc());
            for (i, row) in list.rows.iter().take(turn_list::ROWS).enumerate() {
                let Some(row) = row else { continue };
                if list.marked >> (row.slot & 31) & 1 == 0 {
                    continue;
                }
                let y = hy(f32::from(list.offset) * 48.0 / 22.0 + i as f32 * 48.0) + y0 + hy(6.0);
                let uv = if row.slot < 0x14 {
                    [0.552_734_4, 0.510_742_2, 0.619_140_6, 0.554_687_5]
                } else {
                    [0.552_734_4, 0.452_148_44, 0.619_140_6, 0.496_093_75]
                };
                self.part_at([x0 - hx(30.0), y, hx(54.0), hy(33.0)], uv, 0x4d80_8080);
            }
        }
        self.whole();
        self.c.finish();
    }

    fn list_arrow(&mut self, at: [f32; 2], up: bool) {
        let [x, y] = at;
        // (A button's sign beside an arrow; the sign is the pad's, the same for both.)
        let dy = if up { -11.0 } else { -2.0 };
        self.part_at(
            [hx(11.0) + x - 1.0, y + dy, hx(14.0), hy(15.0)],
            [0.716_796_9, 0.940_429_7, 0.751_953_1, 0.979_492_2],
            PLAIN,
        );
        let (y, v0, v1) = if up {
            (y - hy(38.0) - 3.0, 0.692_382_8, 0.719_726_56)
        } else {
            (hy(26.0) + y + 2.0, 0.842_773_44, 0.871_093_75)
        };
        self.part_at([hx(11.0) + x, y, hx(24.0), hy(12.0)], [0.685_546_9, v0, 0.739_257_8, v1], PLAIN);
    }

    /// A row of the turn list: its wait as a bar, then its face.
    fn turn_row(&mut self, row: &turn_list::Row, at: [f32; 2]) {
        let [x, y] = at;
        let wait = row.shown;
        let unit = hx(2.0);
        let h = hy(45.0);
        let bar = |d: &mut Self, x: f32, w: f32, shade: u32| d.box_at([x, y, w, h], shade, shade);
        let (slow, middle, quick) = (0x807c_0f59, 0x80c1_3995, 0x80d6_75b5);
        if wait > 0x3b {
            bar(self, x, unit * 40.0, slow);
        }
        if (0x28..0x3c).contains(&wait) {
            bar(self, x, unit * (wait - 0x28) as f32, slow);
            let w = if wait * 2 < 0x6f { 80 } else { (0x5f - wait) * 2 };
            bar(self, unit * (wait - 0x28) as f32 + x, hx(w as f32), middle);
        }
        let mut place = wait;
        if wait < 0x14 {
            bar(self, x, unit * wait as f32, quick);
        } else {
            if wait < 0x28 {
                bar(self, x, unit * (wait - 0x14) as f32, middle);
                let w = if wait * 2 + 0x28 < 0x6f { 80 } else { (0x4b - wait) * 2 };
                bar(self, unit * (wait - 0x14) as f32 + x, hx(w as f32), quick);
            }
            place = 0x14;
        }
        let face = self.face_of(row.slot);
        self.face(face, [unit * place as f32 + x, y, hx(70.0), hy(46.0)]);
    }

    /// The cursors at the targets.
    fn target_cursors(&mut self) {
        for &(p, enemy) in &self.v.cursors {
            let Some([x, y]) = (self.s.project)(p) else { continue };
            let y = y - hy(22.0);
            let (x, uv) = if enemy {
                (x, [0.619_140_6, 0.452_148_44, 0.552_734_4, 0.496_093_75])
            } else {
                (x - hx(100.0), [0.552_734_4, 0.510_742_2, 0.619_140_6, 0.554_687_5])
            };
            self.part_at([x, y, hx(68.0), hy(45.0)], uv, PLAIN);
        }
        self.c.finish();
    }
}
