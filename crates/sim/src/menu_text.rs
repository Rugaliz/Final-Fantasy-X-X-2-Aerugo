//! The battle and menu screens' plain text on the 2D layer: a line at a scale with an outline, the menu numbers
//! with their drop shadow, and the widths both are placed by. Positions are the PS2's 512 × 416 units.

use aerugo_formats::ftc::{self, Ftc};

use crate::msgwin::{Metrics, glyph, step, tint};
use crate::ui2d::{Canvas, Corner, Image, hd_to_ps2_y};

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

/// How far the pen goes past a button's picture.
const BUTTON_ADVANCE: f32 = 9.0;

/// The button codes a menu text draws (the PS2 icons 0x30–0x37: the face buttons, then the shoulders'), and
/// whether it is a shoulder button's (its icon sits lower).
fn button(code: Option<&u8>) -> Option<bool> {
    match code? {
        0x30..=0x33 => Some(false),
        0x34..=0x37 => Some(true),
        _ => None,
    }
}

/// What scale the buttons are drawn at whatever the text's.
const BUTTON_SCALE: f32 = 0.63;

impl MenuFont<'_> {
    /// A button's picture in a text (the pen's place): the PS2 icon's first corner (TOMkpCrossExtMesFontLClut's
    /// 8f8ee0; shoulder buttons 2 higher), the remaster's picture of the key or pad button there (6e7050).
    fn button(&self, c: &mut Canvas, code: u8, shoulder: bool, at: [f32; 2], scale: f32) {
        let [x, mut y] = at;
        // (The smallest texts have it on their line.)
        if scale != 0.64 {
            y += if self.metrics.y_offset == 0.0 { 2.5 } else { 1.5 };
        }
        if shoulder {
            y += hd_to_ps2_y(7.0 * BUTTON_SCALE) - 2.0;
        }
        let Some((sheet, [x, y, w, h], uv)) = self.icons.quad(code, [x, y]) else {
            log::error!("GAP: the button picture of code {code:#x} in a menu text");
            return;
        };
        let image = match sheet {
            crate::button_icons::Sheet::Keyboard => Image::KeyboardIcon,
            crate::button_icons::Sheet::Pad => Image::PadIcon,
        };
        c.image_box(image, x, y, w, h, uv, 0x8080_8080, 0x8080_8080);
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
                0x0b if button(bytes.get(i + 1)).is_some() => width += BUTTON_ADVANCE + self.metrics.spacing,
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

    /// A text with its outline.
    pub fn text(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], colour: u8, scale: f32) {
        self.draw(c, bytes, at, colour, scale, [0x80; 4], Back::Outline, scale * 16.0);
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
    pub fn text_shadowed_alpha(&self, c: &mut Canvas, bytes: &[u8], at: [f32; 2], colour: u8, scale: f32, alpha: u8) {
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
        let m = self.metrics;
        let (img_w, img_h) = (f32::from(self.font.image_w), f32::from(self.font.image_h));
        let outline_div = (m.width / 1920.0).max(1.0);
        let [mut x, mut y] = at;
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
                0x0b => match button(bytes.get(i + 1)) {
                    Some(b) => {
                        self.button(c, bytes[i + 1], b, [x, y], scale);
                        x += BUTTON_ADVANCE + m.spacing;
                    }
                    None => log::error!("GAP: a button icon in a menu text ({:02x?})", bytes.get(i + 1)),
                },
                _ => {
                    if let Some((index, _)) = glyph(&bytes[i..]) {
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
                        x = m.snap(x) + m.advance(width, scale);
                    }
                }
            }
            i += step(&bytes[i..]).max(1);
        }
        c.finish();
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
