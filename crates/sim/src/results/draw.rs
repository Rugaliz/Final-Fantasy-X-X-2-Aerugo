//! Drawing the results screen onto the 2D layer. Places are given in the remaster's 1920 × 1080 layout and drawn in
//! the menu's 512 × 416 units.

use super::discard::{DiscardView, PieceView, ROWS};
use super::{FULL, Place, Prize, ResultsView, RowView, Slide};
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
    pub const ABILITIES: usize = 7;
    pub const POINTS: usize = 10;
    pub const ITEMS: usize = 11;
    pub const GIL: usize = 12;
    pub const BAG: usize = 13;
    pub const WON: usize = 14;
}

/// The icon of a piece its owner wears.
const WORN_ICON: u8 = 0x31;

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

/// How far out a page is (8bc080 / 8bd940), in menu units.
fn page_offset(page: Slide) -> f32 {
    let way = if page.at == FULL {
        0
    } else if page.speed > 0 {
        ratio_back(page.at)
    } else {
        (FULL - ratio(page.at)) * 5 / 4
    };
    (way * 0x200 / FULL) as f32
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
    if let Some(v) = &view.discard {
        d.discard(v);
        d.discard_buttons(v);
    } else {
        d.button_line();
    }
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
        let offset = page_offset(page);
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

    /// The window to make room (8bd940: the bag 8bd280, the ones won 8bd670, the slots 8bd020).
    fn discard(&mut self, v: &DiscardView) {
        let offset = page_offset(v.slide);
        self.discard_bag(v, -offset);
        self.discard_won(v, offset);
        self.discard_slots(v, -offset);
    }

    /// A list's title over its first row, at the place its rows start (8f5f70 kind 2 and the title's words).
    fn list_title(&mut self, x: f32, y: f32, n: usize) {
        self.c.title_plate([x, y - hy(66.0), hx(740.0), hy(60.0)]);
        let (u, v) = ((n / 9 * 170) as f32, (n % 9 * 14) as f32);
        let uv = [u / 512.0, v / 128.0, (u + 170.0) / 512.0, (v + 14.0) / 128.0];
        self.c.image_box(Image::Titles, hx(155.0) + x, y - hy(54.0), hx(430.0), hy(36.0), uv, PLAIN, PLAIN);
    }

    fn discard_bag(&mut self, v: &DiscardView, offset: f32) {
        self.whole();
        let (x, y) = (hx(210.0) + offset, hy(250.0));
        self.list_title(x, y, title::BAG);
        self.c.finish();
        let clip = [x - 5.0, y, hx(740.0) + 10.0, hy(66.0) * 6.0 + hy(6.0)].map(f32::trunc);
        self.c.set_scissor(clip[0], clip[1], clip[2], clip[3]);
        let left = x.trunc();
        let slide = v.scroll as f32 * hy(66.0) / 4096.0;
        if v.top == v.next_top {
            let mut at = y - hy(66.0);
            for k in -1..=ROWS as i32 {
                let row = (at.trunc() + slide).trunc();
                self.bag_row(v, v.top + k, [left, row]);
                at += hy(66.0);
            }
        } else {
            // The page that goes stays where it is, the one that comes slides over it.
            for (first, start) in [(v.top, y), (v.next_top, y + v.scroll as f32 * (hy(66.0) * 6.0) / 4096.0)]
            {
                let mut at = start;
                for k in 0..ROWS as i32 {
                    self.bag_row(v, first + k, [left, at.trunc()]);
                    at += hy(66.0);
                }
            }
        }
        let on = if v.side == 0 { !v.picked || v.blink } else { v.picked };
        if on {
            self.hand((hx(180.0) + x).trunc(), (hy(66.0) * v.rows[0] as f32 + (y + 3.0)).trunc());
        }
        self.c.finish();
        self.whole();
        if offset == 0.0 {
            let at = [hx(955.0), y, hx(10.0), hy(396.0)];
            self.scroll_bar(at, v.top, ROWS as i32, v.bag.len() as i32);
        }
        self.c.finish();
    }

    /// 8be0d0: a row of the bag (nothing outside the list, or for an empty slot).
    fn bag_row(&mut self, v: &DiscardView, n: i32, at: [f32; 2]) {
        if let Some(Some(p)) = usize::try_from(n).ok().and_then(|n| v.bag.get(n)) {
            self.piece(at, p);
        }
    }

    fn discard_won(&mut self, v: &DiscardView, offset: f32) {
        self.whole();
        let (x, y) = (hx(970.0) + offset, hy(250.0));
        self.list_title(x, y, title::WON);
        self.c.finish();
        let mut at = y;
        for p in &v.won {
            if let Some(p) = p {
                self.piece([x, at], p);
            }
            at += hy(66.0);
        }
        let on = if v.side == 1 { !v.picked || v.blink } else { v.picked };
        if on {
            self.hand((hx(180.0) + x).trunc(), (hy(66.0) * v.rows[1] as f32 + (y + 3.0)).trunc());
        }
        self.c.finish();
    }

    fn discard_slots(&mut self, v: &DiscardView, offset: f32) {
        self.whole();
        self.title([210.0, 670.0], offset, title::ABILITIES, 155.0);
        self.c.finish();
        let x = hx(210.0) + offset;
        let mut y = hy(736.0);
        for slot in &v.slots {
            self.c.strip_plate([x, y, hx(740.0), hy(60.0)]);
            if let Some((icon, name)) = slot {
                self.icon([hx(170.0) + x, y + hy(7.0)], *icon);
                self.c.finish();
                self.f.text_shadowed(self.c, name, [hx(236.0) + x, y + hy(10.0)], colour::WHITE, 0.78);
            }
            self.c.finish();
            y += hy(66.0);
        }
    }

    /// DrawCrossMenuIconWeaponName on a kind 5 plate.
    fn piece(&mut self, at: [f32; 2], p: &PieceView) {
        let [x, y] = at;
        self.c.row_plate([x, y, hx(740.0), hy(60.0)], false);
        self.icon([hx(180.0) + x, y + hy(7.0)], p.icon);
        self.c.finish();
        let colour = if p.grey { colour::GREY } else { colour::WHITE };
        self.f.text_shadowed(self.c, &p.name, [hx(240.0) + x, y + hy(8.0)], colour, 0.78);
        self.c.finish();
        if p.worn {
            self.icon([hx(180.0) + x, y + hy(7.0)], WORN_ICON);
        }
        self.c.finish();
    }

    /// An icon of the icon sheet.
    fn icon(&mut self, at: [f32; 2], n: u8) {
        let (u, v) = (f32::from(n % 0x11) * 15.0, f32::from(n / 0x11) * 18.0);
        let uv = [u / 256.0, v / 128.0, (u + 15.0) / 256.0, (v + 18.0) / 128.0];
        self.c.image_box(Image::Icon, at[0], at[1], hx(38.0), hy(46.0), uv, PLAIN, PLAIN);
    }

    /// TOBtlDrawInfoWin 0: the pointing hand.
    fn hand(&mut self, x: f32, y: f32) {
        let sway = (f64::from(self.time) * 8.0).cos() as f32 * 3.0;
        let uv = [0.000_976_562_5, 0.634_765_6, 0.066_406_25, 0.678_710_94];
        let at = [x + sway - hx(68.0), y - hy(5.0), hx(68.0), hy(45.0)];
        self.c.image_box(Image::Battle, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
    }

    /// MsBattleCursorCalc: how far a list is scrolled.
    fn scroll_bar(&mut self, at: [f32; 4], first: i32, rows: i32, total: i32) {
        if rows >= total {
            return;
        }
        let [x, y, w, h] = at;
        let (bx, by) = (hx(1.0), hy(1.0));
        let row = ((y + h - by) - (by + y)) / total as f32;
        let top = row * first as f32 + (by + y);
        let end = if total <= first + rows { y + h - by } else { row * rows as f32 + top };
        self.c.column_box([x, y, w, h], 0x801a_1a1a, 0x801a_1a1a);
        self.c.column_box([bx + x, top, (x + w - bx) - (bx + x), end - top], 0x80bb_a09f, 0x8097_6c6f);
    }

    /// 8b9f30 while the window is in: the two lines of what the buttons do, as wide as the wider.
    fn discard_buttons(&mut self, v: &DiscardView) {
        let w = v.buttons.iter().map(|t| self.f.width(t, 0.78)).fold(0.0, f32::max);
        let width = if w <= hx(660.0) { hx(740.0) } else { hx(80.0) + w };
        let x = hx(1806.0) - width;
        for (text, y) in v.buttons.iter().zip([870.0, 925.0]) {
            self.c.title_plate([x, hy(y), width, hy(48.0)]);
            self.f.text(self.c, text, [(width - w) * 0.5 + x, hy(y + 2.0)], colour::WHITE, 0.78);
        }
        self.c.finish();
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
        // TOGetCrossMessageWH: the widest line, 16 a line.
        let lines: Vec<&[u8]> = text.split(|&b| b == 3).collect();
        let w = lines.iter().map(|line| self.f.width(line, 0.78)).fold(0.0, f32::max);
        let h = (16.0 * lines.len() as f32 + 2.0) * 0.78;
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
