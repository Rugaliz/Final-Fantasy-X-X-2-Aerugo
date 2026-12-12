//! Drawing the results screen onto the 2D layer. Places are given in the remaster's 1920 × 1080 layout and drawn in
//! the menu's 512 × 416 units.

use super::{FULL, Place, Prize, ResultsView, RowView};
use crate::menu_text::{MenuFont, colour, digits};
use crate::ui2d::{Canvas, Image, hd_to_ps2_x as hx, hd_to_ps2_y as hy};

const PLAIN: u32 = 0x8080_8080;
/// The numbers' colour.
const NUMBER: u8 = 0x25;

/// "AP" and the words of the levels, on the window image.
const AP_WORD: [f32; 4] = [0.373_046_88, 0.075_195_31, 434.0 / 1024.0, 0.102_539_06];
const NEXT_WORDS: [f32; 4] = [0.367_187_5, 0.124_023_44, 0.742_187_5, 0.152_343_75];
const RING: [f32; 4] = [0.486_328_12, 0.588_866_7, 0.559_570_3, 0.662_109_4];
const SPHERE_LEVEL: [f32; 4] = [834.0 / 1024.0, 0.082_031_25, 978.0 / 1024.0, 0.113_281_25];
const UP: [f32; 4] = [614.0 / 1024.0, 0.606_445_3, 680.0 / 1024.0, 0.638_671_9];
const HELP_WORD: [f32; 4] = [0.653_320_3, 0.941_406_25, 0.754_882_8, 0.964_843_75];
const GIL_BAR: [f32; 4] = [0.017_578_125, 0.884_765_6, 0.303_710_94, 0.918_945_3];
const GIL_END: [f32; 4] = [0.303_710_94, 0.884_765_6, 0.505_859_4, 0.918_945_3];

/// The titles, in their image.
mod title {
    pub const EQUIPMENT: usize = 6;
    pub const POINTS: usize = 10;
    pub const ITEMS: usize = 11;
    pub const GIL: usize = 12;
}

/// The menus' easing: a part of the way falls by a tenth every 64th.
fn ratio(v: i32) -> i32 {
    let k = (v / 64).clamp(0, 64) as usize;
    let mut r = FULL;
    for _ in k..63 {
        r = r * 9 / 10;
    }
    r
}

fn ratio_back(v: i32) -> i32 {
    ratio(FULL - v)
}

struct Draw<'a, 'b> {
    c: &'a mut Canvas,
    f: MenuFont<'b>,
    v: &'a ResultsView,
    time: f32,
}

/// Draw the screen; `time` is the running patterns' clock in seconds.
pub fn draw(c: &mut Canvas, view: &ResultsView, font: MenuFont<'_>, time: f32) {
    let mut d = Draw { c, f: font, v: view, time };
    d.whole();
    d.c.image_box(Image::MenuGround, 0.0, 0.0, 512.0, 416.0, [0.0, 0.0, 1920.0 / 2048.0, 1.0], PLAIN, PLAIN);
    for (i, row) in view.rows.iter().enumerate() {
        d.row(i, row);
    }
    if view.rows.first().is_some_and(|r| !matches!(r.place, Place::WaitingToCome | Place::Gone)) {
        d.title([590.0, 182.0], 0.0, title::POINTS, 155.0);
    }
    d.page();
    d.button_line();
    d.text_box();
    d.help();
    d.c.black_margins();
    let alpha = ((FULL - view.fade) * 0x80) >> 12;
    let rgb = if view.white { 0x00ff_ffff } else { 0 };
    let shade = (alpha as u32) << 24 | rgb;
    let window = d.c.window();
    d.c.column_box(window, shade, shade);
    d.whole();
    c.finish();
}

impl Draw<'_, '_> {
    fn whole(&mut self) {
        self.c.set_window_scissor();
    }

    /// A part of the menus' frames (its 2048 × 1024 pixels) at a place in the menu's units.
    fn frame(&mut self, at: [f32; 4], part: [f32; 4]) {
        let uv = [part[0] / 2048.0, part[1] / 1024.0, part[2] / 2048.0, part[3] / 1024.0];
        self.c.image_box(Image::MenuFrame, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    fn words(&mut self, at: [f32; 4], uv: [f32; 4]) {
        self.c.image_box(Image::Meswin, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    /// A title's plate and its words (HD place, moved by `offset` menu units).
    fn title(&mut self, at: [f32; 2], offset: f32, n: usize, inset: f32) {
        let [x, y] = at;
        self.c.title_plate([hx(x) + offset, hy(y), hx(740.0), hy(60.0)]);
        let (u, v) = ((n / 9 * 170) as f32, (n % 9 * 14) as f32);
        let uv = [u / 512.0, v / 128.0, (u + 170.0) / 512.0, (v + 14.0) / 128.0];
        self.c.image_box(
            Image::Titles,
            hx(x + inset) + offset,
            hy(y + 12.0),
            hx(430.0),
            hy(36.0),
            uv,
            PLAIN,
            PLAIN,
        );
    }

    /// A piece of the pattern running behind a row: its pixel, the pixels it runs a second.
    fn pattern(&mut self, at: [f32; 4], from: [f32; 2], speed: [f32; 2], left: u32, right: u32) {
        let part = |v: f32| v - v.trunc();
        let u = part((self.time * speed[0] + from[0]) / 512.0);
        let v = part((self.time * speed[1] + from[1]) / 256.0);
        let uv = [u, v, u + 250.0 / 512.0, v + 64.0 / 256.0];
        self.c.image_box(Image::Pattern, at[0], at[1], at[2], at[3], uv, left, right);
    }

    /// A character's row.
    fn row(&mut self, i: usize, row: &RowView) {
        let offset = match row.place {
            Place::WaitingToCome | Place::Gone => return,
            Place::Coming => ratio_back(row.value) * -0x200 / FULL,
            Place::There | Place::WaitingToGo => 0,
            Place::Going => (ratio(FULL - row.value) - FULL) * 0x200 / FULL,
        };
        let x = hx(210.0) + offset as f32;
        let y = hy(i as f32 * 90.0 + 278.0);
        let k = i as f32 * 86.0;
        self.frame([x, y, hx(1110.0), hy(72.0)], [0.0, k, 1110.0, k + 72.0]);
        let v = (i as f32 + 1.0) * 64.0;
        let (w, h) = (hx(250.0), hy(64.0));
        self.pattern([x, y, w, h], [0.0, v], [50.0, -20.0], 0x00c5_6870, 0x1ac5_6870);
        self.pattern([x + w, y, w, h], [250.0, v], [50.0, -20.0], 0x1ac5_6870, 0x00c5_6870);
        self.pattern([x, y, w, h], [300.0, v], [-80.0, -10.0], 0x00c5_6870, 0x33c5_6870);
        self.pattern([x + w, y, w, h], [550.0, v], [-80.0, -10.0], 0x33c5_6870, 0x00c5_6870);
        self.frame([x + hx(1090.0), y, hx(415.0), hy(70.0)], [689.0, 618.0, 1104.0, 688.0]);
        self.c.finish();
        let f = self.f;
        f.text(self.c, &row.name, [x + hx(160.0), y + hy(9.0)], colour::WHITE, 0.82);
        // What it earned.
        self.words([x + hx(758.0), y + hy(33.0), hx(55.0), hy(28.0)], AP_WORD);
        f.number_shadowed(self.c, row.points, x + hx(748.0), y + hy(27.0), NUMBER, 0.7);
        // Its levels.
        self.words([x + hx(1096.0), y + hy(2.0), hx(384.0), hy(28.0)], NEXT_WORDS);
        self.c.image_box(
            Image::BattleFrame,
            x + hx(844.0),
            y + hy(29.0),
            hx(208.0),
            hy(33.0),
            [0.0, 603.0 / 1024.0, 208.0 / 2048.0, 636.0 / 1024.0],
            PLAIN,
            PLAIN,
        );
        self.words([x + hx(1038.0), y - hy(3.0), hx(75.0), hy(75.0)], RING);
        self.words([x + hx(935.0), y + hy(32.0), hx(144.0), hy(32.0)], SPHERE_LEVEL);
        let level = digits(i32::from(row.level));
        let width = f.width(&level, 0.7);
        f.text_shadowed(self.c, &level, [x + hx(1076.0) - width * 0.5, y + hy(16.0)], colour::WHITE, 0.7);
        // What the next one needs.
        self.words([x + hx(1348.0), y + hy(34.0), hx(55.0), hy(28.0)], AP_WORD);
        match row.next {
            Some(next) => f.number_shadowed(self.c, next, x + hx(1333.0), y + hy(28.0), NUMBER, 0.7),
            None => {
                // 901660("-----", rx 1210 + x, ry 38 + y, 0x25, 0.7, 0): the easy string (no letter, '/' or
                // ':' in it: the language type changes nothing of it).
                f.easy_text(self.c, "-----", [x + hx(1210.0), y + hy(38.0)], NUMBER, 0.7, 0.0, 1);
            }
        }
        if row.level_up > 0 {
            let k = (15 - row.level_up).clamp(0, 2);
            let (px, py) = (x + hx(1110.0), y + hy(32.0));
            self.c.plate_10(px, py, hx(100.0) * (k + 1) as f32, hy(54.0), false);
            if k == 2 {
                self.words([x + hx(1152.0), y + hy(43.0), hx(144.0), hy(32.0)], SPHERE_LEVEL);
                self.words([x + hx(1265.0), y + hy(43.0), hx(66.0), hy(33.0)], UP);
            }
        }
        self.c.finish();
    }

    /// The items, the equipment and the gil.
    fn page(&mut self) {
        let page = self.v.page;
        if page.at == 0 {
            return;
        }
        let way = if page.at == FULL {
            0
        } else if page.speed > 0 {
            ratio_back(page.at)
        } else {
            (FULL - ratio(page.at)) * 5 / 4
        };
        let offset = (way * 0x200 / FULL) as f32;
        let top = 270.0;
        self.title([210.0, top - 86.0], -offset, title::ITEMS, 155.0);
        for (i, p) in self.v.items.iter().enumerate() {
            let (x, y) = (hx(210.0) - offset, hy(top) + hy(84.0) * i as f32);
            self.prize([x, y], p, true);
            let count = digits(i32::from(p.count));
            let w = self.f.width(&count, 0.68);
            let at = [x + hx(637.0) - w * 0.5, y + hy(14.0)];
            self.f.text(self.c, &count, at, colour::WHITE, 0.68);
        }
        self.title([970.0, top - 86.0], offset, title::EQUIPMENT, 155.0);
        for (i, p) in self.v.equipment.iter().take(6).enumerate() {
            self.prize([hx(970.0) + offset, hy(top) + hy(84.0) * i as f32], p, false);
        }
        self.title([210.0, 700.0], -offset, title::GIL, 155.0);
        for (value, y) in [(self.v.gil_left, 786.0), (self.v.gil, 838.0)] {
            let (x, y, w, h) = (hx(210.0) - offset, hy(y), hx(740.0), hy(32.0));
            self.words([x, y, w - hx(207.0), h], GIL_BAR);
            self.words([x + w - hx(207.0), y, hx(207.0), h], GIL_END);
            self.f.number(self.c, value, x + w - hx(95.0), y + hy(-2.0), NUMBER, 0.68);
        }
        self.c.finish();
    }

    /// An item or a piece of equipment on its plate.
    fn prize(&mut self, at: [f32; 2], p: &Prize, counted: bool) {
        let [x, y] = at;
        self.c.row_plate([x, y, hx(740.0), hy(60.0)], counted);
        let (u, v) = (f32::from(p.icon % 0x11) * 15.0, f32::from(p.icon / 0x11) * 18.0);
        let uv = [u / 256.0, v / 128.0, (u + 15.0) / 256.0, (v + 18.0) / 128.0];
        self.c.image_box(Image::Icon, x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0), uv, PLAIN, PLAIN);
        self.f.text_shadowed(self.c, &p.name, [x + hx(240.0), y + hy(8.0)], colour::WHITE, 0.78);
    }

    /// What the buttons do, at the bottom right.
    fn button_line(&mut self) {
        let text = &self.v.button;
        let w = self.f.width(text, 0.78);
        let width = if w <= hx(660.0) { hx(740.0) } else { hx(80.0) + w };
        let x = hx(1806.0) - width;
        self.c.title_plate([x, hy(925.0), width, hy(48.0)]);
        self.f.text(self.c, text, [x + (width - w) * 0.5, hy(927.0)], colour::WHITE, 0.78);
    }

    /// The box that says nothing was earned.
    fn text_box(&mut self) {
        if self.v.box_open == 0 {
            return;
        }
        let text = &self.v.box_text;
        let lines = text.split(|&b| b == 3).count() as f32;
        let (w, h) = (self.f.width(text, 0.78), (16.0 * lines + 2.0) * 0.78);
        let (width, height) = ((w + 36.0).trunc(), (h + 10.0).trunc());
        let open = (self.v.box_open * width as i32 / FULL) as f32;
        let (x, y) = (((512.0 - open) * 0.5).trunc(), ((416.0 - height) * 0.5).trunc());
        self.c.plate_10(x, y, open, height, false);
        self.c.set_scissor(x, y, open, height);
        let at = [((512.0 - width) * 0.5).trunc() + 18.0, ((416.0 - height) * 0.5).trunc() + 4.0];
        self.f.text(self.c, text, at, colour::WHITE, 0.78);
        self.whole();
    }

    /// The help line at the top.
    fn help(&mut self) {
        self.c.image_box(
            Image::BattleFrame,
            hx(145.0),
            hy(96.0),
            hx(1600.0),
            hy(55.0),
            [0.0, 544.0 / 1024.0, 1600.0 / 2048.0, 599.0 / 1024.0],
            PLAIN,
            0x0080_8080,
        );
        self.words([hx(145.0), hy(78.0), hx(95.0), hy(22.0)], HELP_WORD);
        self.c.finish();
        self.f.text(self.c, &self.v.help, [hx(235.0), hy(101.0)], colour::WHITE, 0.78);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_easing_ends_full() {
        assert_eq!((ratio(FULL), ratio(FULL - 64)), (4096, 4096));
        assert_eq!(ratio(FULL - 128), 3686);
        assert!(ratio(0) < 8);
        assert_eq!(ratio_back(0), 4096);
    }
}
