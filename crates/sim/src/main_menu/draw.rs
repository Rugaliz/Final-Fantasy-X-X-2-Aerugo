//! Drawing the main menu onto the 2D layer. Places are given in the remaster's 1920 × 1080 layout and drawn in the
//! menu's 512 × 416 units. The textures go by the menu's numbers: −1 the battle frames (`battle_kuang`, its pixels),
//! −2 the menus' ground (`ffx_bg`), −3 the menus' frames (`menu_new`, its pixels), and the window parts (`meswin`,
//! coordinates 0–1) below 400.

use super::{FULL, MainMenuView, RowView};
use crate::menu_text::{MenuFont, ascii, colour, digits};
use crate::ui2d::{Canvas, Corner, Fill, Image, hd_to_ps2_x as hx, hd_to_ps2_y as hy, rgba};

/// Full brightness, opaque.
const PLAIN: u32 = 0x8080_8080;
/// The numbers' colour.
const NUMBER: u8 = 0x25;

/// The remaster's language types the menu moves words for.
mod language {
    pub const SPANISH: u32 = 3;
    pub const ELEVENTH: u32 = 0xb;
}

/// The menus' easing (TkMenuGetRatio2: the way left falls by a tenth every 64th).
pub(super) fn ratio_back(v: i32) -> i32 {
    let k = ((FULL - v) / 64).clamp(0, 64) as usize;
    let mut r = FULL;
    for _ in k..63 {
        r = r * 9 / 10;
    }
    r
}

pub(super) struct Draw<'a, 'b> {
    pub(super) c: &'a mut Canvas,
    pub(super) f: MenuFont<'b>,
    pub(super) v: &'a MainMenuView,
    pub(super) language: u32,
}

impl Draw<'_, '_> {
    /// TOMkpShapeXYWHUV / TOMakePktBtlDamageNumRGBA: a part of a texture by the menu's number (the menu's units).
    pub(super) fn shape(&mut self, id: i32, at: [f32; 4], uv: [f32; 4], left: u32, right: u32) {
        let (image, uv) = match id {
            -1 => (Image::BattleFrame, [uv[0] / 2048.0, uv[1] / 1024.0, uv[2] / 2048.0, uv[3] / 1024.0]),
            -2 => (Image::MenuGround, [uv[0] / 2048.0, uv[1] / 1024.0, uv[2] / 2048.0, uv[3] / 1024.0]),
            -3 => (Image::MenuFrame, [uv[0] / 2048.0, uv[1] / 1024.0, uv[2] / 2048.0, uv[3] / 1024.0]),
            400.. => (Image::Battle, uv),
            _ => (Image::Meswin, uv),
        };
        self.c.image_box(image, at[0], at[1], at[2], at[3], uv, left, right);
    }

    /// 8f4b20: a box shaded from left to right.
    pub(super) fn shaded_box(&mut self, at: [f32; 4], left: u32, right: u32) {
        let [x, y, w, h] = at;
        self.c.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: rgba(left) },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: rgba(right) },
            None,
            Fill::Columns,
        );
    }

    /// 8e7d30: the pattern running through a row (its pixel, its size, the pixels it runs a second).
    pub(super) fn pattern(&mut self, at: [f32; 4], from: [f32; 2], speed: [f32; 2], left: u32, right: u32) {
        let part = |v: f32| v - v.trunc();
        let u = part((self.v.clock * speed[0] + from[0]) / 512.0);
        let v = part((self.v.clock * speed[1] + from[1]) / 256.0);
        let uv = [u, v, u + 250.0 / 512.0, v + 64.0 / 256.0];
        self.c.image_box(Image::Pattern, at[0], at[1], at[2], at[3], uv, left, right);
    }

    /// DrawCrossMenuIconXYWHRGBA: an icon of the icon sheet (17 a row, 15 × 18 pixels).
    pub(super) fn icon(&mut self, n: u8, at: [f32; 4], colour: u32) {
        let (u, v) = (f32::from(n % 0x11) * 15.0, f32::from(n / 0x11) * 18.0);
        let uv = [u / 256.0, v / 128.0, (u + 15.0) / 256.0, (v + 18.0) / 128.0];
        self.c.image_box(Image::Icon, at[0], at[1], at[2], at[3], uv, colour, colour);
    }

    /// 8f5f70: a plate of a kind: 1 and 2 on stone (ends 300 / 140), 4 and 5 the list's (4 with the sign a count
    /// stands in), 7 and 0xe plain (7 with a strip), 9 and 10 the windows', 0xb the target window's, 0xd the
    /// Status window's.
    pub(super) fn plate(&mut self, kind: u8, at: [f32; 4]) {
        const STRIP: [f32; 4] = [1515.0, 170.0, 1959.0, 228.0];
        match kind {
            1 => self.stone_plate(at, 300.0, 0x5a),
            2 => self.stone_plate(at, 140.0, 0x66),
            4 => {
                self.band(at, 160.0, 6.0, [0x007a_5255, 0x007d_4036], 0x407d_4036, None);
                {
                    let [x, y, ..] = at;
                    self.shape(
                        200,
                        [hx(602.0) + x, y - hy(2.0), hx(68.0), hy(68.0)],
                        [0.486_328_12, 0.588_867_2, 0.559_570_3, 0.662_109_4],
                        PLAIN,
                        PLAIN,
                    );
                }
            }
            5 => self.band(at, 160.0, 6.0, [0x007a_5255, 0x007d_4036], 0x407d_4036, None),
            7 | 0xe => {
                let strip = (kind == 7).then_some(([86.0, 3.0, 554.0, 54.0], 0x4080_8080));
                self.band(at, 140.0, 4.0, [0x0070_3140; 2], 0x4070_3140, strip);
            }
            0xb => self.band(
                at,
                140.0,
                4.0,
                [0x0070_3140; 2],
                0x8070_3140,
                Some(([456.0, 3.0, 504.0, 54.0], PLAIN)),
            ),
            0xd => self.band(at, 200.0, 4.0, [0x0063_2d0d; 2], 0x4063_2d0d, None),
            9 => {
                let [x, y, w, h] = at;
                let (hw, hh) = (w * 1920.0 / 512.0, h * 1080.0 / 416.0);
                self.c.image_box(Image::Stone, x, y, w, h, [0.0, 0.0, hw / 256.0, hh / 256.0], PLAIN, PLAIN);
                self.c.gradient_box(x, y, w, h, 0x668f_4b2d, 0x6617_080a);
                self.c.window_border(x, y, w, h);
            }
            // The message windows' plate (its second colours with TODrawBoxXYWHC2, as the two-choice window).
            10 => {
                let [x, y, w, h] = at;
                self.c.plate_10(x, y, w, h, false);
            }
            _ => log::error!("GAP: menu plate kind {kind:#x} is not ported"),
        }
        let _ = STRIP;
    }

    /// Three boxes shaded across: the ends `end` wide from `outer` into `inner`.
    fn faded(&mut self, at: [f32; 4], end: f32, outer: [u32; 2], inner: u32) {
        let [x, y, w, h] = at;
        self.shaded_box([x, y, end, h], outer[0], inner);
        self.shaded_box([x + end, y, w - end * 2.0, h], inner, inner);
        self.shaded_box([x + w - end, y, end, h], inner, outer[1]);
    }

    /// The plain plates: the shade under, the body, a strip over its right (its place in the plate, its colour),
    /// lit above and dark below.
    fn band(
        &mut self,
        at: [f32; 4],
        end: f32,
        shadow: f32,
        ends: [u32; 2],
        body: u32,
        strip: Option<([f32; 4], u32)>,
    ) {
        let [x, y, w, h] = at;
        let e = hx(end);
        self.faded([x, y + h, w, hy(shadow)], e, [0, 0], 0x2600_0000);
        self.faded(at, e, ends, body);
        if let Some(([sx, sy, sw, sh], c)) = strip {
            self.shape(-1, [hx(sx) + x, hy(sy) + y, hx(sw), hy(sh)], [1515.0, 170.0, 1959.0, 228.0], c, c);
        }
        self.faded([x, y + hy(1.0), w, hy(2.0)], e, [0x00ff_ffff; 2], 0x5aff_ffff);
        self.faded([x, y + h - hy(3.0), w, hy(3.0)], e, [0, 0], 0x8000_0000);
    }

    /// The stone plates (kinds 1 and 2): the stone, its ends fading in, the shade under, the dark body, the
    /// edges.
    fn stone_plate(&mut self, at: [f32; 4], end: f32, body: u32) {
        let [x, y, w, h] = at;
        let e = hx(end);
        let (hw, hh) = (w * 1920.0 / 512.0, h * 1080.0 / 416.0);
        let parts = [
            (x, e, 0.0, end, 0x0080_8080, PLAIN),
            (x + e, w - e * 2.0, end, hw - end, PLAIN, PLAIN),
            (x + w - e, e, hw - end, hw, PLAIN, 0x0080_8080),
        ];
        for (px, pw, u0, u1, left, right) in parts {
            self.c.image_box(
                Image::Stone,
                px,
                y,
                pw,
                h,
                [u0 / 256.0, 0.0, u1 / 256.0, hh / 256.0],
                left,
                right,
            );
        }
        self.faded([x, y + h, w, hy(6.0)], e, [0, 0], 0x2600_0000);
        self.faded(at, e, [0, 0], body << 24);
        self.faded([x, y + hy(1.0), w, hy(2.0)], e, [0x00ff_ffff; 2], 0x5aff_ffff);
        self.faded([x, y + h - hy(3.0), w, hy(3.0)], e, [0, 0], 0x8000_0000);
    }

    /// 8f9280: a page's title on its stone plate (740 × 48), shown by `alpha` (0–0x80), the title from strtex.
    pub(super) fn titled_plate(&mut self, title: u8, x: f32, y: f32, alpha: u32) {
        let (w, h) = (hx(740.0), hy(48.0));
        let end = hx(140.0);
        let hh = h * 1080.0 / 416.0;
        let hw = w * 1920.0 / 512.0;
        let a = alpha << 24;
        let parts = [
            (x, end, 0.0, 140.0, 0x0080_8080, a | 0x0080_8080),
            (x + end, w - hx(280.0), 140.0, hw - 140.0, a | 0x0080_8080, a | 0x0080_8080),
            (x + w - end, end, hw - 140.0, hw, a | 0x0080_8080, 0x0080_8080),
        ];
        for (px, pw, u0, u1, left, right) in parts {
            self.c.image_box(
                Image::Stone,
                px,
                y,
                pw,
                h,
                [u0 / 256.0, 0.0, u1 / 256.0, hh / 256.0],
                left,
                right,
            );
        }
        let k = alpha as f32 / 128.0;
        let round = |v: f32| (v.round() as u32) << 24;
        let faded = |d: &mut Self, at: [f32; 4], inner: u32| {
            let [x, y, w, h] = at;
            d.shaded_box([x, y, end, h], inner & 0x00ff_ffff, inner);
            d.shaded_box([x + end, y, w - hx(280.0), h], inner, inner);
            d.shaded_box([x + w - end, y, end, h], inner, inner & 0x00ff_ffff);
        };
        faded(self, [x, y + h, w, hy(6.0)], round(k * 38.0));
        faded(self, [x, y, w, h], ((k * 90.0) as u32) << 24);
        faded(self, [x, y + hy(1.0), w, hy(2.0)], round(k * 90.0) | 0x00ff_ffff);
        faded(self, [x, y + h - hy(3.0), w, hy(3.0)], round(k * 128.0));
        // 8f8d50: the title (strtex: nine a column of 170 × 14).
        let n = usize::from(title);
        let (u, v) = ((n / 9 * 170) as f32, (n % 9 * 14) as f32);
        let uv = [u / 512.0, v / 128.0, (u + 170.0) / 512.0, (v + 14.0) / 128.0];
        let c = a | 0x0080_8080;
        self.c.image_box(Image::Titles, x + hx(155.0), y + hy(6.0), hx(430.0), hy(36.0), uv, c, c);
    }

    /// TODrawMenuPlateXYWHType 0: a border three units wide, nothing inside (shape 200's frame parts).
    pub(super) fn frame_plate(&mut self, at: [f32; 4]) {
        let [x, y, w, h] = at;
        let (tx, ty, sx, sy) = (hx(3.0), hy(3.0), hx(6.0), hy(6.0));
        let (u, v) = (
            [0.375, 0.378_906_25, 0.434_570_3, 0.438_476_56],
            [0.328_125, 0.332_031_25, 0.387_695_3, 0.391_601_56],
        );
        let parts = [
            ([x, y, tx, ty], [u[0], v[0], u[1], v[1]]),
            ([x + tx, y, w - sx, ty], [u[1], v[0], u[2], v[1]]),
            ([x + w - tx, y, tx, ty], [u[2], v[0], u[3], v[1]]),
            ([x, y + ty, tx, h - sy], [u[0], v[1], u[1], v[2]]),
            ([x, y + h - ty, tx, ty], [u[0], v[2], u[1], v[3]]),
            ([x + tx, y + h - ty, w - sx, ty], [u[1], v[2], u[2], v[3]]),
            ([x + w - tx, y + ty, tx, h - sy], [u[2], v[1], u[3], v[2]]),
            ([x + w - tx, y + h - ty, tx, ty], [u[2], v[2], u[3], v[3]]),
        ];
        for (at, uv) in parts {
            self.shape(200, at, uv, PLAIN, PLAIN);
        }
    }

    /// 902ef0 with the battle frames' sheet (−1): a part of it on a box given in the HD layout, turned by `angle`
    /// (radians) about its middle; `uv` in the sheet's pixels.
    pub(super) fn turned_shape(&mut self, at: [f32; 4], uv: [f32; 4], angle: f32, colour: u32) {
        let [x, y, w, h] = at;
        let (hw, hh) = (w * 0.5, h * 0.5);
        let (cx, cy) = (x + hw, y + hh);
        let (c, s) = (angle.cos(), angle.sin());
        let (u0, v0, u1, v1) = (uv[0] / 2048.0, uv[1] / 1024.0, uv[2] / 2048.0, uv[3] / 1024.0);
        let corner = |dx: f32, dy: f32, u: f32, v: f32| Corner {
            x: hx(cx + dx * c - dy * s),
            y: hy(cy + dx * s + dy * c),
            u,
            v,
            rgba: rgba(colour),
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

    /// TkMn2DrawCrossCursor (the menus' hand), swaying.
    pub(super) fn hand(&mut self, x: f32, y: f32) {
        let sway = (f64::from(self.v.clock) * 8.0).cos() as f32 * 3.0;
        self.shape(
            200,
            [sway + x - hx(68.0), y - hy(5.0), hx(68.0), hy(45.0)],
            [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
            PLAIN,
            PLAIN,
        );
    }

    /// 8c13d0: the hand still.
    pub(super) fn still_hand(&mut self, x: f32, y: f32) {
        self.shape(
            200,
            [x - hx(68.0), y - hy(5.0), hx(68.0), hy(45.0)],
            [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
            PLAIN,
            PLAIN,
        );
    }

    /// 8e0ba0: the top menu: the ground, the characters' rows, the gil and the time, the place.
    fn top(&mut self) {
        self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
        for (i, row) in self.v.rows.iter().enumerate() {
            if row.way != 0 {
                self.row(i, row);
            }
        }
        self.c.finish();
        self.shaded_box([hx(639.0), hy(870.0), hx(600.0), hy(32.0)], 0x00ff_ffff, 0x33c5_6870);
        self.gil([hx(145.0), hy(870.0), hx(1108.0), hy(32.0)]);
        self.shaded_box([hx(145.0), hy(870.0), hx(325.0), hy(32.0)], 0x40ff_ffff, 0x00ff_ffff);
        self.c.finish();
        let colon = if self.v.play_time & 1 != 0 { NUMBER } else { colour::GREY };
        self.timer(hx(270.0), hy(878.0), colon);
        // The place.
        self.shape(
            -1,
            [hx(145.0), hy(951.0), hx(1130.0), hy(55.0)],
            [0.0, 544.0, 1600.0, 599.0],
            PLAIN,
            0x0080_8080,
        );
        self.shape(
            200,
            [hx(145.0), hy(933.0), hx(360.0), hy(28.0)],
            [0.529_296_9, 0.465_820_3, 0.880_859_4, 0.493_164_06],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        self.f.text(self.c, &self.v.place, [hx(235.0), hy(956.0)], colour::WHITE, 0.78);
    }

    /// A character's row.
    fn row(&mut self, i: usize, row: &RowView) {
        let x = (ratio_back(row.way) * -1024) as f32 / 12288.0 + hx(145.0);
        let y = hy(90.0) * i as f32 + hy(200.0);
        let k = i as f32 * 86.0;
        self.shape(-3, [x, y, hx(1109.0), hy(72.0)], [0.0, k, 1109.0, k + 72.0], PLAIN, PLAIN);
        if row.in_party {
            let v = (i as f32 + 1.0) * 64.0;
            let (w, h) = (hx(250.0), hy(64.0));
            self.pattern([x, y, w, h], [0.0, v], [50.0, -20.0], 0x00c5_6870, 0x1ac5_6870);
            self.pattern([x + w, y, w, h], [250.0, v], [50.0, -20.0], 0x1ac5_6870, 0x00c5_6870);
            self.pattern([x, y, w, h], [300.0, v], [-80.0, -10.0], 0x00c5_6870, 0x33c5_6870);
            self.pattern([x + w, y, w, h], [550.0, v], [-80.0, -10.0], 0x33c5_6870, 0x00c5_6870);
        }
        self.c.finish();
        let f = self.f;
        f.text(self.c, &row.name, [x + hx(160.0), y + hy(9.0)], row.colour, 0.82);
        let eleventh = self.language == language::ELEVENTH;
        let (dx, dy, dn) = if eleventh { (22.0, 1.0, 11.0) } else { (0.0, 0.0, 0.0) };
        // HP.
        self.shape(
            0x21,
            [x + hx(490.0), y + hy(5.0), hx(dx + 61.5), hy(dy + 23.0)],
            [0.347_656_25, 0.014_648_437_5, (dx + 436.0) / 1024.0, (dy + 41.0) / 1024.0],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        // 901660 (the easy string) of sprintf("%5d/%5d").
        let hp = format!("{:5}/{:5}", row.hp, row.max_hp);
        f.easy_text(self.c, &hp, [x + hx(604.0) + dn, y + hy(6.0)], NUMBER, 0.72, 0.0, self.language);
        // MP.
        self.shape(
            0x22,
            [x + hx(540.0), y + hy(32.0), hx(dx + 49.0), hy(23.0)],
            [0.498_046_88, 0.014_648_437_5, (dx + 570.0) / 1024.0, 0.040_039_062],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        let mp = format!("{:4}/{:4}", row.mp, row.max_mp);
        f.easy_text(self.c, &mp, [x + hx(625.0) + dn, y + hy(34.0)], NUMBER, 0.72, 0.0, self.language);
        // The sphere level.
        self.shape(
            -1,
            [x + hx(844.0), y + hy(28.0), hx(208.0), hy(33.0)],
            [0.0, 603.0, 208.0, 636.0],
            PLAIN,
            PLAIN,
        );
        self.shape(
            0x3d,
            [x + hx(1038.0), y - hy(3.0), hx(75.0), hy(75.0)],
            [0.486_328_12, 0.588_866_7, 0.559_570_3, 0.662_109_4],
            PLAIN,
            PLAIN,
        );
        let (a, b, c, d) = if eleventh { (-35.0, 20.0, -10.0, 25.0) } else { (0.0, 0.0, 0.0, 0.0) };
        self.shape(
            0x3d,
            [x + hx(c + 952.0), y + hy(35.0), hx(d + 117.0), hy(26.0)],
            [(a + 834.0) / 1024.0, 0.082_031_25, (b + 978.0) / 1024.0, 0.113_281_25],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        let level = digits(row.level);
        let width = f.width(&level, 0.68);
        // 905230 (its width) and 905820: the outlined number from x.
        f.text(self.c, &level, [x + hx(1076.0) - width * 0.5, y + hy(16.0)], colour::WHITE, 0.68);
        // The hands: the character chosen, Formation's first and second.
        let v = self.v;
        if v.chosen == Some(row.chr) {
            self.hand(x + hx(150.0), y + hy(14.0));
        }
        if v.formation.0 == Some(row.chr) {
            if v.formation.1.is_none() {
                self.hand(x + hx(150.0), y + hy(14.0));
            } else if v.blink {
                self.still_hand(x + hx(140.0), y + hy(9.0));
            }
        }
        if v.formation.1.is_some() && v.formation.1 == Some(row.chr) {
            self.hand(x + hx(150.0), y + hy(14.0));
        }
        self.c.finish();
    }

    /// setButtonData: the gil on its bar.
    fn gil(&mut self, at: [f32; 4]) {
        self.button_data(at, self.v.gil as i32);
    }

    /// setButtonData: a value on the gil's bar.
    pub(super) fn button_data(&mut self, at: [f32; 4], value: i32) {
        let [x, y, w, h] = at;
        self.shape(
            200,
            [x, y, w - hx(207.0), h],
            [0.017_578_125, 0.884_765_6, 0.303_710_94, 0.918_945_3],
            PLAIN,
            PLAIN,
        );
        self.shape(
            200,
            [x + w - hx(207.0), y, hx(207.0), h],
            [0.303_710_94, 0.884_765_6, 0.505_859_4, 0.918_945_3],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        let right = if self.language == language::SPANISH { hx(110.0) } else { hx(95.0) };
        let gil = digits(value);
        let width = self.f.width(&gil, 0.68);
        // 8c0a20: 905230 (its width) and 905820: the outlined number from x.
        self.f.text(self.c, &gil, [x + w - right - width, y + hy(-2.0)], NUMBER, 0.68);
    }

    /// TOMenuDrawTimer (8e19f0): the time played, from the right: the minutes ending at `right`, the colon (drawn
    /// while the blink's colour is 0x25) and the hours (at most 999), each ending one font spacing (two in the
    /// language types 1..8) before the piece after it; all outlined (905930) at 0.63, 9 HD units above `y`.
    fn timer(&mut self, right: f32, y: f32, colon: u8) {
        let f = self.f;
        let seconds = self.v.play_time;
        let minutes = ascii(&format!("{:02}", seconds / 60 % 60));
        let hours = digits((seconds / 3600).min(999) as i32);
        let sign = [0x4a];
        let y = y - hy(9.0);
        let gap = f.metrics.spacing * if (1..=8).contains(&self.language) { 2.0 } else { 1.0 };
        let minutes_x = right - f.width(&minutes, 0.63);
        f.text(self.c, &minutes, [minutes_x, y], NUMBER, 0.63);
        let colon_x = minutes_x - (gap + f.width(&sign, 0.63));
        if colon == NUMBER {
            f.text(self.c, &sign, [colon_x, y], NUMBER, 0.63);
        }
        let hours_x = colon_x - (gap + f.width(&hours, 0.63));
        f.text(self.c, &hours, [hours_x, y], NUMBER, 0.63);
    }

    /// TOBtlDrawChangePrim and 8e22a0: the command window: its line, then the commands coming in from above, the
    /// cursor's last.
    fn commands(&mut self) {
        let w = self.v.window as f32;
        self.shape(
            -1,
            [hx(1280.0), hy(w * 194.0 / 4096.0), hx(2.0), hy(w * 805.0 / 4096.0)],
            [1879.0, 542.0, 1881.0, 662.0],
            PLAIN,
            PLAIN,
        );
        if self.v.window == 0 {
            return;
        }
        for i in (0..self.v.commands.len()).filter(|&i| i != self.v.cursor) {
            self.command(i);
        }
        self.command(self.v.cursor);
    }

    fn command(&mut self, i: usize) {
        let t = self.v.window;
        let alpha = (t / 32) as u32;
        let shade = alpha << 24 | 0x0080_8080;
        let k = i as f32;
        let y = ((FULL - t) as f32 * 3.0 + (hy(194.0) + hy(75.0) * k) * t as f32) / 4096.0;
        let x = hx(1304.0);
        self.shape(
            -3,
            [x, y, hx(476.0), hy(60.0)],
            [1118.0, k * 74.7, 1599.0, k * 74.7 + 67.0],
            shade,
            shade,
        );
        self.c.finish();
        let Some((text, enabled)) = self.v.commands.get(i) else { return };
        let width = self.f.width(text, 0.78);
        let c = if *enabled { colour::WHITE } else { colour::GREY };
        self.f.text_alpha(self.c, text, [(hx(476.0) - width) * 0.5 + x, y + hy(7.0)], c, 0.78, alpha as u8);
        if i == self.v.cursor && t == FULL {
            self.hand(hx(115.0) + x, y + hy(10.0));
        }
        self.c.finish();
    }

    /// 8a9350: the help line at the top.
    fn help(&mut self) {
        if self.v.help.is_empty() {
            return;
        }
        self.shape(
            -1,
            [hx(145.0), hy(96.0), hx(1600.0), hy(55.0)],
            [0.0, 544.0, 1600.0, 599.0],
            PLAIN,
            0x0080_8080,
        );
        self.shape(
            0x3e,
            [hx(145.0), hy(78.0), hx(95.0), hy(22.0)],
            [0.653_320_3, 0.941_406_25, 0.754_882_8, 0.964_843_75],
            PLAIN,
            PLAIN,
        );
        self.c.finish();
        self.f.text(self.c, &self.v.help, [hx(235.0), hy(101.0)], colour::WHITE, 0.78);
    }
}

/// The main menu as the menu's loop draws it (8aa290): the scene's ground, the modules (the top menu), the windows
/// by group (the help 6, the command window 7), then the shade over all.
pub fn draw(c: &mut Canvas, view: &MainMenuView, font: MenuFont<'_>, language: u32) {
    c.set_window_scissor();
    let mut d = Draw { c, f: font, v: view, language };
    // 8f5c60: the ground darkened by the menu script's col_menubg0 / col_menubg1 (their alpha alone).
    d.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], 0x8000_0000, 0x8000_0000);
    if view.top_drawn {
        d.top();
    }
    // The modules that run alone paint the ground first (8d9aa0 the Item Shop, 8d7560 the Weapon Shop, 8c3360 the name
    // entry: 8f5c10), then their windows.
    let alone = view.name_entry.is_some() && view.items.is_none();
    if view.shop.is_some() || view.weapon_shop.is_some() || alone {
        d.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
        d.c.finish();
    }
    if let Some(v) = &view.shop {
        d.item_shop(v);
    }
    if let Some(v) = &view.weapon_shop {
        d.weapon_shop(v);
    }
    if let Some(v) = view.name_entry.as_ref().filter(|_| alone) {
        d.name_entry(v);
    }
    // The Config screen's module draw (8cb320).
    if let Some(v) = &view.overdrive {
        d.overdrive_screen(v);
    }
    // The Customize screen (module 9).
    if let Some(v) = &view.customize {
        d.customize_screen(v);
    }
    // The Aeons screen (module 7).
    if let Some(v) = &view.aeons {
        d.aeons_screen(v);
    }
    if let Some(v) = &view.config {
        d.config(v);
    }
    // The Equip screen's module draw (8cf670), its list and yes / no window.
    if let Some(v) = &view.equip {
        d.equip(v);
    }
    // The Abilities screen's module draw (8c64a0), its list and target window.
    if let Some(v) = &view.abilities {
        d.abilities(v);
    }
    // The Items screen's module draw (8c5ee0: the ground), then its windows by group.
    if let Some(v) = &view.items {
        d.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
        d.c.finish();
        d.items_group(v, 1);
        d.items_group(v, 2);
        d.items_group(v, 3);
        // The Rename Card's name entry (layers 3 to 5).
        if let Some(n) = &view.name_entry {
            d.name_entry(n);
        }
    }
    // The windows by draw group: 2 the Status window, 3– its pages (the help with the fourth, the command window
    // with the fifth).
    if let Some(s) = &view.status {
        d.status_window(s);
    }
    let page = |d: &mut Draw, n: u8| {
        if let Some(s) = &view.status {
            for p in s.pages.iter().filter(|p| p.page == n) {
                d.status_page(s, p);
            }
        }
    };
    for n in 0..3 {
        page(&mut d, n);
    }
    // (The top menu's close stops its script layer, the help bar with it.)
    if !view.top_closed {
        d.help();
    }
    page(&mut d, 3);
    d.commands();
    page(&mut d, 4);
    if let Some(m) = &view.world_map {
        d.world_map(m);
    }
    if view.shade > 0 && !view.top_closed {
        let shade = (view.shade as u32) << 24;
        d.c.column_box([0.0, 0.0, 512.0, 416.0], shade, shade);
    }
    d.c.finish();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_easing_is_the_results_screens() {
        assert_eq!(ratio_back(0), 4096);
        assert!(ratio_back(FULL) < 10);
    }
}
