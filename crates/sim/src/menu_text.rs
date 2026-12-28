//! The battle and menu screens' plain text on the 2D layer: a line at a scale with an outline, the menu numbers
//! with their drop shadow, and the widths both are placed by. Positions are the PS2's 512 × 416 units.

use aerugo_formats::ftc::{self, Ftc};

use crate::msgwin::{Metrics, glyph, step, tint};
use crate::ui2d::{Canvas, Corner, Image};

/// The menu font of a language: menu/base.ftc of its master folder, or of its new_ one. Every western language has the
/// English one: only that is in the archive, and the remaster's table of font pictures (c595a0: eight sizes a language)
/// gives them all menu_us's.
pub fn load_font(vfs: &aerugo_vfs::Vfs, lang: aerugo_vfs::Language) -> Option<Ftc> {
    let code = if western(lang) { "us" } else { lang.master_code() };
    [
        format!("ffx_ps2/ffx/master/{code}pc/menu/base.ftc"),
        format!("ffx_ps2/ffx/master/new_{code}pc/menu/base.ftc"),
    ]
    .iter()
    .find_map(|p| vfs.read(p).ok().and_then(|d| Ftc::parse(&d).ok()))
}

fn western(lang: aerugo_vfs::Language) -> bool {
    crate::field::language_region(lang) == 1
}

/// The text colours the menus use (indices into the font tints).
pub mod colour {
    pub const WHITE: u8 = 0;
    /// A command that cannot be used.
    pub const GREY: u8 = 1;
    pub const YELLOW: u8 = 2;
    pub const RED: u8 = 3;
}

/// The outline: where the glyph is drawn on the shadow pages (HD units at 1920 wide).
const OUTLINE: [[f32; 2]; 8] =
    [[-2.0, -2.0], [0.0, -2.0], [2.0, -2.0], [-2.0, 0.0], [2.0, 0.0], [-2.0, 2.0], [0.0, 2.0], [2.0, 2.0]];

/// How a glyph stands out of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Back {
    Outline,
    Shadow,
}

/// The font, the output it is laid out for, and what the button pictures follow.
#[derive(Debug, Clone, Copy)]
pub struct MenuFont<'a> {
    pub font: &'a Ftc,
    pub metrics: &'a Metrics,
    pub icons: crate::button_icons::ButtonIcons,
}

/// A number's digits in the game's text encoding.
pub fn digits(value: i32) -> Vec<u8> {
    value.to_string().bytes().map(|b| if b == b'-' { 0x47 } else { b }).collect()
}

/// ASCII as the game's text (digits, letters and a few signs the menu's own texts use).
pub fn ascii(text: &str) -> Vec<u8> {
    text.bytes()
        .map(|b| match b {
            b'0'..=b'9' => b,
            b'A'..=b'Z' => b - b'A' + 0x50,
            b'a'..=b'z' => b - b'a' + 0x70,
            b' ' => 0x3a,
            b'!' => 0x3b,
            b'%' => 0x3f,
            b'+' => 0x45,
            b',' => 0x46,
            b'-' => 0x47,
            b'.' => 0x48,
            b'/' => 0x49,
            b':' => 0x4a,
            _ => 0x3a,
        })
        .collect()
}

/// What scale the buttons are drawn at whatever the text's (TOMkpCrossExtMesFontLClut: b66864).
const BUTTON_SCALE: f32 = 0.63;
/// The help screens' buttons (8e4e60).
const HELP_BUTTON_SCALE: f32 = 0.73;

/// Whose rule a text's buttons follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Buttons {
    /// The menus' (TOMkpCrossExtMesFontLClut).
    Menu,
    /// The help screens' (8e4e60: the sphere monitor's texts).
    Help,
    /// The arena's lists' (8e4af0).
    Arena,
}

/// Where the pictures go: the PS2 icons' and the remaster's swap of them (the image of a sheet).
pub(crate) fn sheet_image(sheet: crate::button_icons::Sheet) -> Image {
    match sheet {
        crate::button_icons::Sheet::Keyboard => Image::KeyboardIcon,
        crate::button_icons::Sheet::Pad => Image::PadIcon,
    }
}

impl MenuFont<'_> {
    /// A button in a text at the pen: TOMkpCrossExtMesFontLClut draws its PS2 icon at the pen (3 lower, less
    /// half a unit in Japanese text or one and a half in the others; the smallest texts on their line) at 0.63,
    /// which the remaster swaps for its pictures (crate::button_icons).
    fn button(&self, c: &mut Canvas, code: u8, at: [f32; 2], scale: f32) {
        let [x, mut y] = at;
        if scale != 0.64 {
            y += if self.metrics.y_offset == 0.0 { 2.5 } else { 1.5 };
        }
        for p in self.icons.text_button(code, [x, y], BUTTON_SCALE) {
            let [x, y, w, h] = p.rect;
            c.image_box(sheet_image(p.sheet), x, y, w, h, p.uv, 0x8080_8080, 0x8080_8080);
        }
    }

    /// 8e4e60's button: at 0.73, the pen's y + 3.5 in Japanese (4 + 8e5280's −0.5), else + 5 (2.5 higher for
    /// the shoulders, the directions' codes, 0x42, and 0x30 / 0x48 above y 350); the pen then goes 1 past it.
    /// The arena's (8e4af0): y + 4 in Japanese, else + 3.
    fn help_button(&self, c: &mut Canvas, code: u8, at: [f32; 2], arena: bool) -> f32 {
        let [x, y] = at;
        let japanese = self.metrics.y_offset == 0.0;
        let y = if arena {
            y + if japanese { 4.0 } else { 3.0 }
        } else if japanese {
            y + 3.5
        } else {
            let high = matches!(code, 0x34..=0x37 | 0x20..=0x22 | 0x42)
                || (y < 350.0 && matches!(code, 0x30 | 0x48));
            (if high { y - 2.5 } else { y }) + 5.0
        };
        for p in self.icons.text_button(code, [x, y], HELP_BUTTON_SCALE) {
            let [x, y, w, h] = p.rect;
            c.image_box(sheet_image(p.sheet), x, y, w, h, p.uv, 0x8080_8080, 0x8080_8080);
        }
        match crate::button_icons::advance(code, HELP_BUTTON_SCALE) {
            Some(a) => 1.0 + a,
            None => {
                log::error!("GAP: a button icon in a help text ({code:02x})");
                0.0
            }
        }
    }

    /// 8e4e60 (by 8e52e0, the sphere monitor's) and 8e4af0 (by 8e52b0, the arena's): a help text at its place,
    /// glyphs at 0.78 with their drop shadow, lines 16 apart, its buttons by the help rule. The bottom line (y
    /// 355) has its glyphs a little lower: 1 in Japanese, else 3, the arena's 2.
    pub fn help_text(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], arena: bool) {
        let buttons = if arena { Buttons::Arena } else { Buttons::Help };
        self.draw_with(c, bytes, at, colour::WHITE, 0.78, [0x80; 4], Back::Shadow, 16.0, buttons);
    }

    /// A text's width at a scale (the space after the last glyph left out).
    pub fn width(&self, bytes: &[u8], scale: f32) -> f32 {
        let mut width = 0.0;
        let mut i = 0;
        while i < bytes.len() && bytes[i] != 0 {
            match bytes[i] {
                0x07 => {
                    if let Some(&p @ 0xe1..0xf0) = bytes.get(i + 1) {
                        width += f32::from(p - 0xe0);
                    }
                }
                0x0b if bytes
                    .get(i + 1)
                    .and_then(|&b| crate::button_icons::advance(b, BUTTON_SCALE))
                    .is_some() =>
                {
                    width += crate::button_icons::advance(bytes[i + 1], BUTTON_SCALE).unwrap_or(0.0)
                        + self.metrics.spacing;
                }
                _ => {
                    if let Some((index, _)) = glyph(&bytes[i..]) {
                        width += self.metrics.advance(self.font.width(index).unwrap_or(0.0), scale);
                    }
                }
            }
            i += step(&bytes[i..]).max(1);
        }
        width - self.metrics.spacing
    }

    /// A text with its outline (TOMkpCrossExtMesFontLClut 901700): a line break moves the pen down 16 × the
    /// scale, or 13.6 at the scale 0.64 exactly.
    pub fn text(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], colour: u8, scale: f32) {
        let line = if scale == 0.64 { 13.6 } else { scale * 16.0 };
        self.draw(c, bytes, at, colour, scale, [0x80; 4], Back::Outline, line);
    }

    /// A text with its outline, at an alpha (0x80 = opaque).
    pub fn text_alpha(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], colour: u8, scale: f32, alpha: u8) {
        let rgba = [0x80, 0x80, 0x80, alpha];
        self.draw(c, bytes, at, colour, scale, rgba, Back::Outline, scale * 16.0);
    }

    /// A text with its drop shadow.
    pub fn text_shadowed(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], colour: u8, scale: f32) {
        self.draw(c, bytes, at, colour, scale, [0x80; 4], Back::Shadow, scale * 16.0);
    }

    /// A text with its drop shadow, at an alpha (0x80 = opaque; TOAddPktBaseMesFontLAbmap's one shadow glyph).
    pub fn text_shadowed_alpha(
        &self,
        c: &mut Canvas,
        bytes: &[u8],
        at: [f32; 2],
        colour: u8,
        scale: f32,
        alpha: u8,
    ) {
        let rgba = [0x80, 0x80, 0x80, alpha];
        self.draw(c, bytes, at, colour, scale, rgba, Back::Shadow, scale * 16.0);
    }

    /// A text in a width: cut with an ellipsis when it is wider; `centred` places it around `at`'s x.
    #[allow(clippy::too_many_arguments)]
    pub fn text_limited(
        &self,
        c: &mut Canvas,
        bytes: &[u8],
        at: [f32; 2],
        limit: f32,
        colour: u8,
        scale: f32,
        centred: bool,
    ) {
        const ELLIPSIS: [u8; 3] = [0x48, 0x48, 0x48];
        let width = self.width(bytes, scale);
        let x = if centred { at[0] - width.min(limit) * 0.5 } else { at[0] };
        if width <= limit {
            self.text(c, bytes, [x, at[1]], colour, scale);
            return;
        }
        // The text goes on while its next glyph ends before the ellipsis.
        let end = x + limit - self.width(&ELLIPSIS, scale);
        let mut pen = x;
        let mut i = 0;
        while i < bytes.len() && bytes[i] != 0 {
            if let Some((index, _)) = glyph(&bytes[i..]) {
                let advance = self.metrics.advance(self.font.width(index).unwrap_or(0.0), scale);
                if pen + advance > end {
                    break;
                }
                pen = self.metrics.snap(pen) + advance;
            }
            i += step(&bytes[i..]).max(1);
        }
        let mut cut = bytes[..i].to_vec();
        cut.extend(ELLIPSIS);
        self.text(c, &cut, [x, at[1]], colour, scale);
    }

    /// A number ending at `right`, outlined.
    pub fn number(&self, c: &mut Canvas, value: i32, right: f32, y: f32, colour: u8, scale: f32) {
        let bytes = digits(value);
        self.text(c, &bytes, [right - self.width(&bytes, scale), y], colour, scale);
    }

    /// A number ending at `right`, with the menu numbers' drop shadow.
    pub fn number_shadowed(&self, c: &mut Canvas, value: i32, right: f32, y: f32, colour: u8, scale: f32) {
        let bytes = digits(value);
        self.text_shadowed(c, &bytes, [right - self.width(&bytes, scale), y], colour, scale);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        c: &mut Canvas,
        bytes: &[u8],
        at: [f32; 2],
        colour: u8,
        scale: f32,
        rgba: [u8; 4],
        back: Back,
        line: f32,
    ) {
        self.draw_with(c, bytes, at, colour, scale, rgba, back, line, Buttons::Menu);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_with(
        &self,
        c: &mut Canvas,
        bytes: &[u8],
        at: [f32; 2],
        colour: u8,
        scale: f32,
        rgba: [u8; 4],
        back: Back,
        line: f32,
        buttons: Buttons,
    ) {
        let m = self.metrics;
        let [mut x, mut y] = at;
        let lower = match buttons {
            Buttons::Help | Buttons::Arena if at[1] != 355.0 => 0.0,
            Buttons::Help | Buttons::Arena if m.y_offset == 0.0 => 1.0,
            Buttons::Help => 3.0,
            Buttons::Arena => 2.0,
            Buttons::Menu => 0.0,
        };
        let mut colour = colour;
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                0 => break,
                1..=3 => {
                    x = at[0];
                    y += line;
                }
                0x07 => {
                    if let Some(&p @ 0xe1..0xf0) = bytes.get(i + 1) {
                        x += f32::from(p - 0xe0);
                    }
                }
                0x0a => {
                    if let Some(&p) = bytes.get(i + 1) {
                        if p & 0xf != 0 {
                            colour = colour & 0xf0 | ((p & 0xf) - 1);
                        }
                        if p & 0xf0 > 0x3f {
                            colour = colour & 0xf | ((p & 0xf0) - 0x40);
                        }
                    }
                }
                0x0b if buttons != Buttons::Menu => {
                    if let Some(&code) = bytes.get(i + 1) {
                        x += self.help_button(c, code, [x, y], buttons == Buttons::Arena);
                    }
                }
                0x0b => match bytes.get(i + 1).and_then(|&b| crate::button_icons::advance(b, BUTTON_SCALE)) {
                    Some(advance) => {
                        self.button(c, bytes[i + 1], [x, y], scale);
                        x += advance + m.spacing;
                    }
                    None => log::error!("GAP: a button icon in a menu text ({:02x?})", bytes.get(i + 1)),
                },
                _ => {
                    if let Some((index, _)) = glyph(&bytes[i..]) {
                        let width = self.glyph_at(c, index, [x, y + lower], scale, colour, rgba, back);
                        x = m.snap(x) + m.advance(width, scale);
                    }
                }
            }
            i += step(&bytes[i..]).max(1);
        }
        c.finish();
    }

    /// A glyph at the pen (8fb940) over its back: the eight outline copies (8fae40, 2 away over the font
    /// screen's width / 1920 when that is over 1) or the one shadow copy (8fbae0, 2 right and down). Its width.
    #[allow(clippy::too_many_arguments)]
    fn glyph_at(
        &self,
        c: &mut Canvas,
        index: u32,
        at: [f32; 2],
        scale: f32,
        colour: u8,
        rgba: [u8; 4],
        back: Back,
    ) -> f32 {
        let m = self.metrics;
        let (img_w, img_h) = (f32::from(self.font.image_w), f32::from(self.font.image_h));
        let outline_div = (m.width / 1920.0).max(1.0);
        let [x, y] = at;
        let width = self.font.width(index).unwrap_or(0.0);
        let (page, cx, cy) = ftc::cell(index);
        let (cx, cy) = (cx as f32, cy as f32);
        let a = Corner { x, y: y + scale * m.y_offset, u: cx / img_w, v: cy / img_h, rgba };
        let b = Corner {
            x: x + width * scale,
            y: y + (18.0 + m.y_offset) * scale,
            u: (cx + width) / img_w,
            v: (cy + 18.0) / img_h,
            rgba,
        };
        let (font_shadowed, font_tint) = tint(colour & 0xf, false);
        let (_, shadow_tint) = tint(colour >> 4, true);
        let shadow = Image::Font { page, shadow: true };
        match back {
            Back::Outline => {
                for [dx, dy] in OUTLINE {
                    let offset = [dx / outline_div, dy / outline_div];
                    c.glyph(a, b, shadow.clone(), offset, shadow_tint, 0);
                }
            }
            Back::Shadow => c.glyph(a, b, shadow, [2.0, 2.0], shadow_tint, 0),
        }
        c.glyph(a, b, Image::Font { page, shadow: font_shadowed }, [0.0, 0.0], font_tint, 1);
        width
    }

    /// Where an easy string's glyphs go (8ec2f0's pen): each glyph's index, x and scale.
    fn easy_pens(&self, bytes: &[u8], x: f32, scale: f32, gap: f32, western: bool) -> Vec<(u32, f32, f32)> {
        let m = self.metrics;
        let wide = m.widescreen_scale();
        let mut x = x;
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if let Some((index, _)) = glyph(&bytes[i..]) {
                let width = self.font.width(index).unwrap_or(0.0);
                if western && matches!(bytes[i], 0x49 | 0x4a) {
                    x += (8.0 - width) / wide * 0.5;
                    out.push((index, x, scale * 0.9));
                    x += (((8.0 - width) * 0.5 + width) / wide + gap) * scale;
                } else {
                    out.push((index, x, scale));
                    x = m.snap(x) + m.advance(width, scale);
                }
            }
            i += step(&bytes[i..]).max(1);
        }
        out
    }

    /// TOAdpCrossEasyStrFontSClutRGBA (8ec2f0; 901660 and 902040 call it): an ASCII string as shadowed glyphs.
    /// Its characters become the game's by the language type (digits as they are; letters + 0xf in types 1..8,
    /// page 0x2c in type 0, + 0x19 / + 0x13 in types 9 and 10; space, '-', '/', ':' → 0x3a, 0x47, 0x49, 0x4a;
    /// anything else is left out). The pen starts 9 HD units higher. In types 1..8 a '/' or ':' is drawn at 0.9
    /// of the scale, centred in a cell 8 wide (over the font screen's wide scale), and moves the pen by that
    /// cell and `gap`, times the scale, unsnapped; any other glyph moves it as the texts do (8e8ed0).
    #[allow(clippy::too_many_arguments)]
    pub fn easy_text(
        &self,
        c: &mut Canvas,
        text: &str,
        at: [f32; 2],
        colour: u8,
        scale: f32,
        gap: f32,
        language_type: u32,
    ) {
        let western = (1..=8).contains(&language_type);
        let mut bytes = Vec::new();
        for ch in text.bytes() {
            match ch {
                b'0'..=b'9' => bytes.push(ch),
                b'A'..=b'Z' | b'a'..=b'z' => {
                    let upper = ch.is_ascii_uppercase();
                    match language_type {
                        1..=8 => bytes.push(ch + 0xf),
                        0 => bytes.extend([0x2c, ch - if upper { 0x11 } else { 0x17 }]),
                        9 | 10 => bytes.push(ch + if upper { 0x19 } else { 0x13 }),
                        // (Other types: a capital is left out; a small letter ends the string's making in the
                        // original's loop, which never moves on. No such type is set.)
                        _ => {}
                    }
                }
                b' ' => bytes.push(0x3a),
                b'-' => bytes.push(0x47),
                b'/' => bytes.push(0x49),
                b':' => bytes.push(0x4a),
                _ => {}
            }
        }
        let y = at[1] - crate::ui2d::hd_to_ps2_y(9.0);
        for (index, x, scale) in self.easy_pens(&bytes, at[0], scale, gap, western) {
            self.glyph_at(c, index, [x, y], scale, colour, [0x80; 4], Back::Shadow);
        }
        c.finish();
    }
}

#[cfg(test)]
mod font_tests {
    /// Every language has a font, and the pictures its menus are drawn with.
    #[test]
    fn every_language_has_its_font_and_pictures() {
        use aerugo_vfs::Language;
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).unwrap();
        // (Simplified Chinese has none of its own in the archive: not a language of this release's menus yet.)
        for lang in Language::ALL.into_iter().filter(|&l| l != Language::ChineseSimplified) {
            assert!(super::load_font(&vfs, lang).is_some(), "{lang:?}");
            let font = |page, shadow| crate::ui2d::Image::Font { page, shadow };
            use crate::ui2d::Image::*;
            for image in [
                font(0, false),
                font(1, false),
                font(0, true),
                font(1, true),
                Meswin,
                Battle,
                Icon,
                Titles,
                WorldMap,
            ] {
                let path = image.path(lang.code());
                assert!(vfs.exists(&path), "{lang:?}: {path}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Ftc {
        Ftc { slot: 4, image_w: 128, image_h: 234, widths: vec![32; 230] }
    }

    #[test]
    fn numbers_end_at_their_place() {
        let (font, metrics) = (font(), Metrics::new(1920, 1080));
        let f = MenuFont { font: &font, metrics: &metrics, icons: Default::default() };
        let w = f.width(&digits(123), 0.78);
        assert!((w - (f.width(&digits(1), 0.78) + metrics.spacing) * 3.0 + metrics.spacing).abs() < 1e-3);
    }

    /// As the original's function draws them offline (re/tools/emu/easy_text.py "12/3:4" 100.3 50 0.65 0 and
    /// "/" 188 228 0.78 1, glyphs 6 wide, type 1).
    #[test]
    fn easy_strings_place_their_signs_in_a_cell() {
        let font = Ftc { slot: 4, image_w: 128, image_h: 234, widths: vec![24; 230] };
        let metrics = Metrics::new(1920, 1080);
        let f = MenuFont { font: &font, metrics: &metrics, icons: Default::default() };
        let pens = f.easy_pens(&[0x31, 0x32, 0x49, 0x33, 0x4a, 0x34], 100.3, 0.65, 0.0, true);
        let want = [
            (100.300_003, 0.65),
            (103.733_337, 0.65),
            (107.892_303, 0.585),
            (111.042_305, 0.65),
            (115.092_308, 0.585),
            (118.242_31, 0.65),
        ];
        assert_eq!(pens.len(), want.len());
        for (p, w) in pens.iter().zip(want) {
            assert!((p.1 - w.0).abs() < 1e-4 && (p.2 - w.1).abs() < 1e-6, "{p:?} {w:?}");
        }
        let pens = f.easy_pens(&[0x49], 188.0, 0.78, 1.0, true);
        assert!((pens[0].1 - 188.692_31).abs() < 1e-4 && (pens[0].2 - 0.702).abs() < 1e-6);
    }

    #[test]
    fn long_texts_are_cut() {
        let (font, metrics) = (font(), Metrics::new(1920, 1080));
        let f = MenuFont { font: &font, metrics: &metrics, icons: Default::default() };
        let mut c = Canvas::new();
        f.text_limited(&mut c, &ascii("abcdefgh"), [0.0, 0.0], 30.0, 0, 0.78, false);
        let right = c.draws.iter().flat_map(|d| &d.quads).map(|q| q[1].pos[0]).fold(f32::MIN, f32::max);
        assert!(right <= 30.0 * 3.75 - 960.0 + 4.0);
    }
}
