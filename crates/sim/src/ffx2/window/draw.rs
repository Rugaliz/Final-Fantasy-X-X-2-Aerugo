//! What is drawn of a window: the four-colour ground with its black edge, the three waves that run over it, and the
//! text, an element at a time as it is revealed.

use super::pictures::{self, PICTURE, Quad};
use super::text::{self, Kind, Macros, Until};
use super::{Record, Tables};
use crate::button_icons::ButtonIcons;
use crate::ui2d::{Canvas, HD_H, HD_W, Image, PS2_H, PS2_W, Shading, Vertex};
use aerugo_formats::ftc;

/// The pictures the windows use.
const WAVE_PICTURE: &str = "ffx-2_data/gamedata/ps3data/menu/d3d11/texture.dds.phyre";
const WAVE_SIZE: f32 = 256.0;

/// What a quad is painted with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Colour,
    Wave,
    /// A page of the font, or of its shadows.
    Font {
        page: u8,
        shadow: bool,
    },
    /// The sheet of the hand.
    Hand,
    /// The picture of the key or the pad's button of a binding slot.
    Button {
        slot: u8,
    },
}

/// A corner of a quad in the 512 × 416 frame: its place, its point in the picture, its colour as the shaders take it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub at: [f32; 2],
    pub uv: [f32; 2],
    pub rgba: [f32; 4],
}

/// A quad: its corners from the top left on around, and how many pixels of the 1920 × 1080 screen it stands off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub paint: Paint,
    pub corners: [Corner; 4],
    pub off: [f32; 2],
}

/// A colour of three times 256 parts and an opacity of 128.
fn colour([r, g, b, a]: [u8; 4]) -> [f32; 4] {
    [f32::from(r) / 256.0, f32::from(g) / 256.0, f32::from(b) / 256.0, f32::from(a) / 128.0]
}

/// One of the waves: where its picture starts (in texels), how opaque it is (in 16ths), and what a step adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wave {
    start: [u8; 2],
    opacity: i16,
    moves: [u8; 2],
    brightens: i16,
    most: i16,
}

/// The windows' waves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waves([Wave; 3]);

impl Default for Waves {
    fn default() -> Waves {
        let wave = |opacity, moves, brightens, most| Wave { start: [0; 2], opacity, moves, brightens, most };
        Waves([wave(0x10, [0xff, 0], 12, 12), wave(5, [0xff, 1], 8, 10), wave(12, [1, 0xff], 4, 8)])
    }
}

impl Waves {
    pub fn step(&mut self) {
        for w in &mut self.0 {
            for k in 0..2 {
                w.start[k] = w.start[k].wrapping_add(w.moves[k]) & 0x7f;
            }
            w.opacity += w.brightens;
            if w.opacity < 0 {
                (w.opacity, w.brightens) = (0, -w.brightens);
            }
            if w.most * 16 < w.opacity {
                (w.opacity, w.brightens) = (w.most * 16, -w.brightens);
            }
        }
    }
}

type Box4 = [f32; 4];

/// A box cut to another, its picture's box with it; none when nothing is left.
fn cut([mut x0, mut y0, mut x1, mut y1]: Box4, mut uv: Box4, clip: Box4) -> Option<(Box4, Box4)> {
    if x1 <= clip[0] || x0 > clip[2] || y0 > clip[3] || y1 <= clip[1] {
        return None;
    }
    let mut side = |a: &mut f32, b: &mut f32, k: usize| {
        let (u, v) = (uv[k], uv[k + 2]);
        if *a < clip[k] && clip[k] < *b {
            uv[k] = u + (v - u) * ((clip[k] - *a) / (*b - *a));
            *a = clip[k];
        }
        let (u, v) = (uv[k], uv[k + 2]);
        if *a < clip[k + 2] && clip[k + 2] < *b {
            uv[k + 2] = v - (v - u) * ((*b - clip[k + 2]) / (*b - *a));
            *b = clip[k + 2];
        }
    };
    side(&mut x0, &mut x1, 0);
    side(&mut y0, &mut y1, 1);
    Some(([x0, y0, x1, y1], uv))
}

/// A box with one colour a row: the top corners' and the bottom ones'.
fn boxed(paint: Paint, [x0, y0, x1, y1]: Box4, [u0, v0, u1, v1]: Box4, rows: [[f32; 4]; 2]) -> Piece {
    let corner = |x, y, u, v, row: usize| Corner { at: [x, y], uv: [u, v], rgba: rows[row] };
    let corners = [
        corner(x0, y0, u0, v0, 0),
        corner(x1, y0, u1, v0, 0),
        corner(x1, y1, u1, v1, 1),
        corner(x0, y1, u0, v1, 1),
    ];
    Piece { paint, corners, off: [0.0; 2] }
}

/// The window's ground as far as it is open; what it covers is all that shows of its text.
pub(super) fn frame(r: &Record, tables: &Tables, waves: &Waves, out: &mut Vec<Piece>) -> Box4 {
    let half = |k: usize| f64::from(r.size[k]) * 0.5 * f64::from(r.open) / 4096.0;
    let edge = |k: usize, side: f64| ((f64::from(r.centre[k]) + side * half(k)) as f32).trunc();
    let place @ [x0, y0, x1, y1] = [edge(0, -1.0), edge(1, -1.0), edge(0, 1.0), edge(1, 1.0)];
    let [top_left, top_right, bottom_left, bottom_right] = tables.corners.map(|c| colour(c.to_le_bytes()));
    let corner = |at, rgba| Corner { at, uv: [0.0; 2], rgba };
    let corners = [
        corner([x0, y0], top_left),
        corner([x1, y0], top_right),
        corner([x1, y1], bottom_right),
        corner([x0, y1], bottom_left),
    ];
    out.push(Piece { paint: Paint::Colour, corners, off: [0.0; 2] });
    let black = [colour([0, 0, 0, 0x80]); 2];
    for edge in
        [[x0 - 1.0, y0, x0, y1], [x1, y0, x1 + 1.0, y1], [x0, y0, x1, y0 + 1.0], [x0, y1 - 1.0, x1, y1]]
    {
        out.push(boxed(Paint::Colour, edge, [0.0; 4], black));
    }
    // The waves are as large as the whole window, two units down in it.
    let [w, h] = r.size.map(f32::trunc);
    let y = y0 + 2.0;
    for (i, (wave, tint)) in waves.0.iter().zip(tables.waves).enumerate() {
        let [u, v] = [f32::from(wave.start[0]), f32::from(wave.start[1]) + y];
        let mut uv = [u, v, u + w, v + h];
        match i {
            1 => uv.swap(1, 3),
            2 => uv.swap(0, 2),
            _ => {}
        }
        let [red, green, blue, _] = tint.to_le_bytes();
        let paint = colour([red, green, blue, (wave.opacity >> 4) as u8]);
        if let Some((at, uv)) = cut([x0, y, x0 + w, y + h], uv.map(|t| t / WAVE_SIZE), place) {
            out.push(boxed(Paint::Wave, at, uv, [paint; 2]));
        }
    }
    place
}

/// The glyphs' tints by colour (bottom and top; 0xRRGGBBAA): the font's and the shadows'. A colour's low half is the
/// font's, its high half the shadows'.
const FONT_TINT: [(u32, u32); 8] = [
    (0x9d9d_9dff, 0xffff_ffff),
    (0x6666_66ff, 0x8c8c_8cff),
    (0xff7e_00ff, 0xffd8_00ff),
    (0x9d14_0dff, 0xe726_1cff),
    (0x9d9d_9dff, 0xffff_ffff),
    (0x0000_00ff, 0x3333_33ff),
    (0xdc3d_b1ff, 0xff8b_e0ff),
    (0x00c1_d8ff, 0x39ec_f7ff),
];
const SHADOW_TINT: [(u32, u32); 8] = [
    (0x1a1a_1aff, 0x1a1a_1aff),
    (0x1a1a_1aff, 0x1a1a_1aff),
    (0xcccc_ccff, 0xcccc_ccff),
    (0x0041_0fff, 0x0078_10ff),
    (0x162b_79ff, 0x162b_79ff),
    (0x780b_3fff, 0x780b_3fff),
    (0x2108_7dff, 0x3315_b4ff),
    (0x004a_59ff, 0x146f_b0ff),
];

/// An outline: the shadow glyph this many pixels off, ten times; a plain glyph has one shadow.
const OUTLINE: [[f32; 2]; 10] = [
    [-2.0, -2.0],
    [0.0, -2.0],
    [2.0, -2.0],
    [-1.0, 0.0],
    [-2.0, 0.0],
    [1.0, 0.0],
    [2.0, 0.0],
    [-2.0, 2.0],
    [0.0, 2.0],
    [2.0, 2.0],
];
const SHADOW: [[f32; 2]; 1] = [[2.0; 2]];
/// How far under a line's top its glyphs start (Western fonts), how much of a cell's top is left out, and how many
/// pixels a slanted glyph leans.
const GLYPH_DOWN: f32 = 2.0;
const CELL_TOP: f32 = 1.3;
const LEAN: f32 = 5.0;

/// How far under the hand's place its picture starts (Western languages).
const HAND_DOWN: i32 = 2;

/// The hand at an answer's place.
pub(super) fn hand(tables: &Tables, clock: u32, [x, y]: [i32; 2], out: &mut Vec<Piece>) {
    for Quad { at, uv, rgba } in tables.pictures.hand(clock, [x, y + HAND_DOWN]) {
        out.push(boxed(Paint::Hand, at, uv, [colour(rgba); 2]));
    }
}

/// How far under a line's top a button is (and one more in the large size).
const BUTTON_DOWN: f32 = 3.0;

/// The text's draw: what changes on the way.
struct Pen<'a, 'b> {
    r: &'a mut Record,
    m: &'a Macros<'b>,
    names: bool,
    clip: Option<Box4>,
    /// The line being written (the first is the speaker's name), and its height.
    line: i32,
    line_height: f32,
    colour: u8,
    x: f32,
    y: f32,
    out: &'a mut Vec<Piece>,
}

/// Writes the window's page as far as it is shown.
pub(super) fn text(r: &mut Record, m: &Macros<'_>, names: bool, clip: Option<Box4>, out: &mut Vec<Piece>) {
    r.colour = r.start_colour;
    r.rate = r.page_rate;
    if r.frame_state == 2 {
        let width = (f64::from(r.lead) + f64::from(r.page_size[0])) * 0.5;
        r.text_at = [
            (f64::from(r.centre[0]) - width) as f32,
            (f64::from(r.centre[1]) - f64::from(r.page_size[1]) * 0.5) as f32,
        ];
    }
    let (style, page, whole) = (r.style, r.text.clone(), r.page_start);
    let [x, y] = r.text_at;
    r.drawn = 0;
    let names = names && r.names > 0;
    r.outline_counts = true;
    let mut pen = Pen { colour: r.colour, r, m, names, clip, line: 0, line_height: 0.0, x, y, out };
    pen.write(&page, whole, 0);
    pen.r.colour = pen.colour;
    pen.r.style = style;
    pen.r.previous_shown = pen.r.shown;
    pen.r.blink = None;
}

impl Pen<'_, '_> {
    /// Writes a text from `i` to its or its page's end, or as far as the window shows.
    fn write(&mut self, text: &[u8], mut i: usize, depth: u32) {
        if self.r.shown <= self.r.drawn || depth > 8 {
            return;
        }
        let (mut start, style) = (self.x, self.r.style);
        while !matches!(text::at(text, i), 0 | 1) {
            let argument = text::at(text, i + 1);
            match text::kind(text[i]) {
                Kind::End => self.line_end(text, i, &mut start),
                Kind::Control => self.control(text, i, style),
                Kind::Macro if self.line < 1 && !self.names => {}
                Kind::Macro => {
                    let (t, own) = self.m.drawn_text(text[i], argument);
                    let colour = self.colour;
                    self.colour = own.unwrap_or(colour);
                    self.write(&t, 0, depth + 1);
                    self.colour = colour;
                }
                Kind::Glyph => {
                    if self.line >= 1 || self.names {
                        self.glyph(text, i);
                    }
                    self.element_shown();
                }
                Kind::Icon => {
                    self.button(argument);
                    self.x += text::icon_advance(argument);
                    self.element_shown();
                }
            }
            i = text::next(text, i);
            if self.r.shown <= self.r.drawn {
                return;
            }
        }
    }

    /// A button's picture: where its own first quad is, as far as the window shows that.
    fn button(&mut self, code: u8) {
        let y = self.y + BUTTON_DOWN + f32::from(self.r.large());
        for (n, quad) in self.m.tables.pictures.button(code, [self.x, y]).into_iter().enumerate() {
            let quad_at = match self.clip {
                Some(clip) => cut(quad.at, quad.uv, clip).map(|(at, _)| at),
                None => Some(quad.at),
            };
            if let (Some([x, y, ..]), Some((slot, [dx, dy]))) = (quad_at, pictures::button_picture(code, n)) {
                let at = [x + dx, y + dy, x + dx + PICTURE[0], y + dy + PICTURE[1]];
                self.out.push(boxed(Paint::Button { slot }, at, [0.0; 4], [colour(quad.rgba); 2]));
            }
        }
    }

    /// An element was written: at rate 0 the next one comes with it.
    fn element_shown(&mut self) {
        let r = &mut *self.r;
        r.drawn += 1;
        if r.hold == 0 && r.rate == 0 && r.shown < r.count {
            r.shown += 1;
        }
    }

    fn line_end(&mut self, text: &[u8], i: usize, start: &mut f32) {
        let size = self.r.glyph_size();
        if self.line == 0 {
            if self.names {
                self.colour = 0;
                self.x += self.name_gap(size, |language| language == 2);
                self.separator();
                self.x += self.m.macro_size(&text::SEPARATOR, 0, size)[0];
                self.x += self.name_gap(size, |language| (1..=5).contains(&language));
            }
            *start = self.x;
        }
        self.x = *start;
        if self.line > 0 {
            if i > 0 && text[i - 1] == text::LINE_END && text[i] == text::LINE_END {
                self.line_height = size.line();
            }
            self.y += self.line_height + 1.0;
        }
        self.line += 1;
    }

    /// A space beside the name's separator, in the languages that have one there.
    fn name_gap(&self, size: text::Size, has: impl Fn(u32) -> bool) -> f32 {
        if !has(self.m.tables.language) {
            return 0.0;
        }
        text::advance(&self.m.tables.font, &[text::SPACE], 0, size)
    }

    /// The separator after the name. (Its glyphs all stand on one place: it is a single one.)
    fn separator(&mut self) {
        let t = self.m.text(text::SEPARATOR[0], text::SEPARATOR[1]).unwrap_or_default();
        let mut i = 0;
        while text::at(&t, i) != 0 && self.r.drawn < self.r.shown {
            self.draw_glyph(&t, i, self.colour, self.r.alpha);
            self.element_shown();
            i = text::next(&t, i);
        }
    }

    fn control(&mut self, text: &[u8], i: usize, style: u16) {
        let argument = text::at(text, i + 1);
        let r = &mut *self.r;
        match text[i] {
            7 if self.line != 0 => {
                let left = f64::from(r.lead) + f64::from(r.text_at[0]);
                let setting = r.setting();
                let rest = || text::measure(self.m, text, i + 2, setting, Until::LineEnd, false).0[0];
                match argument {
                    0xe0..=0xef => {
                        self.x = (f64::from(self.x) + f64::from(argument - 0xe0) * text::UNIT) as f32
                    }
                    0x31 => {
                        let room = f64::from(r.lead) + f64::from(r.page_size[0]) - f64::from(rest());
                        self.x = (room * 0.5 + f64::from(r.text_at[0])) as f32;
                    }
                    0x32 => self.x = (f64::from(r.page_size[0]) - f64::from(rest()) + left) as f32,
                    0x45 if i > 1 && text[i - 2..i] == [0x60, text::LINE_END] => self.x = left as f32,
                    0x40..=0xbf => {
                        self.x = (f64::from(i32::from(argument) * 4 - 0x100) * text::UNIT + left) as f32;
                    }
                    _ => {}
                }
            }
            9 => {
                if argument >= 0xc0 {
                    r.drawn += 1;
                    if r.previous_shown < r.drawn {
                        r.hold = i32::from(argument) - 0xc0;
                        r.shown = r.drawn;
                    }
                } else {
                    r.rate = i32::from(argument) - 0x30;
                }
            }
            0xa => {
                if argument & 0xf != 0 {
                    self.colour = (self.colour & 0xf0) | ((argument & 0xf) - 1);
                }
                let high = argument & 0xf0;
                if matches!(self.colour, 0 | 6) && high != 0x40 {
                    if style == 0 {
                        (r.style, r.outline_counts) = (text::OUTLINED, false);
                    }
                } else if r.style != style {
                    (r.style, r.outline_counts) = (style, true);
                }
                if high > 0x3f {
                    self.colour = (self.colour & 0xf) | (high - 0x40);
                }
            }
            0xc => match argument {
                0x30..=0x3e if r.phase == super::Phase::Waiting => r.blink = Some(argument - 0x30),
                0x40..=0x43 => r.fade_steps[0] = 8 >> (argument - 0x40),
                0x44..=0x47 => r.fade_steps[1] = 8 >> (argument - 0x44),
                0x30..=0x3f => r.blink = None,
                _ => {}
            },
            0xe => match argument {
                0x40 => r.style |= text::SLANTED,
                0x41 => {
                    if r.style & text::SLANTED != 0 {
                        self.x += 2.0;
                    }
                    r.style &= !text::SLANTED;
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn glyph(&mut self, text: &[u8], i: usize) {
        let size = self.r.glyph_size();
        if text[i] != text::SPACE {
            let (colour, alpha) = if self.line == 0 {
                (0, self.r.alpha)
            } else {
                let on = self.r.blink.is_none_or(|b| self.r.blink_on(b));
                (self.colour, if on { self.r.alpha } else { 0 })
            };
            self.draw_glyph(text, i, colour, alpha);
        }
        self.x += text::advance(&self.m.tables.font, text, i, size);
        self.line_height = self.line_height.max(size.line());
    }

    fn draw_glyph(&mut self, text: &[u8], i: usize, colour: u8, alpha: u8) {
        let Some(mut g) = text::glyph(&self.m.tables.font, text, i) else {
            return;
        };
        // (A character with next to no width is drawn from a wider piece of its cell.)
        if g.width == 0.5 {
            g.width = 1.75;
        }
        let r = &*self.r;
        let size = r.glyph_size();
        let (page, cell_x, cell_y) = ftc::cell(g.index);
        let (mut u0, mut u1) = (cell_x as f32, cell_x as f32 + g.width);
        let (v0, v1) = (cell_y as f32, cell_y as f32 + ftc::CELL_H as f32);
        let mut width = g.width;
        if text[i] == b'G' {
            (u0, u1, width) = (u0 + 2.0, u1 - 2.0, g.times as f32 * g.width);
        }
        let y = self.y + GLYPH_DOWN;
        let at = [
            self.x,
            y,
            (f64::from(width) * f64::from(size.scale[0]) + f64::from(self.x)) as f32,
            (f64::from(y) + f64::from(ftc::CELL_H as f32) * f64::from(size.scale[1])) as f32,
        ];
        let font = &self.m.tables.font;
        let (iw, ih) = (f32::from(font.image_w), f32::from(font.image_h));
        let slanted = r.style & text::SLANTED != 0;
        let outlined = r.style & text::OUTLINED != 0;
        let mut put = |paint, off: &[[f32; 2]], (bottom, top): (u32, u32), cell_top: f32| {
            let uv = [u0 / iw, (v0 + cell_top) / ih, u1 / iw, v1 / ih];
            let Some((at, uv)) = (match self.clip {
                Some(clip) => cut(at, uv, clip),
                None => Some((at, uv)),
            }) else {
                return;
            };
            let tint = |word: u32| {
                let half = [0.5, 0.5, 0.5, f32::from(alpha) / 128.0];
                let c = word.to_be_bytes();
                [0, 1, 2, 3].map(|k| half[k] * f32::from(c[k]) / 255.0)
            };
            let mut piece = boxed(paint, at, uv, [tint(top), tint(bottom)]);
            if slanted {
                for c in &mut piece.corners[..2] {
                    c.at[0] += LEAN * PS2_W / HD_W;
                }
            }
            for &off in off {
                self.out.push(Piece { off, ..piece });
            }
        };
        let (low, high) = (colour & 0xf, colour >> 4);
        let tint = |c: u8, shadows: bool| {
            let i = usize::from(c & 7);
            if shadows || c > 7 { SHADOW_TINT[i] } else { FONT_TINT[i] }
        };
        let trimmed = if slanted { 0.0 } else { CELL_TOP };
        let shadow = Paint::Font { page, shadow: true };
        if outlined {
            put(shadow, &OUTLINE, tint(high, true), trimmed);
        } else {
            put(shadow, &SHADOW, tint(high, true), 0.0);
        }
        put(Paint::Font { page, shadow: low > 7 }, &[[0.0; 2]], tint(low, false), trimmed);
    }
}

/// Puts the windows' quads on the 2D layer.
pub fn onto(canvas: &mut Canvas, pieces: &[Piece], icons: ButtonIcons) {
    canvas.shaders = Some(aerugo_formats::Game::Ffx2);
    for p in pieces {
        let (shading, image) = match p.paint {
            Paint::Colour => (Shading::Plain, None),
            Paint::Wave => (Shading::Textured, Some(Image::Asset(WAVE_PICTURE.to_owned()))),
            Paint::Font { page, shadow } => (Shading::Font, Some(Image::Ffx2Font { page, shadow })),
            Paint::Hand => (Shading::Textured, Some(Image::Asset(pictures::SHEET.to_owned()))),
            Paint::Button { .. } => {
                (Shading::Textured, Some(Image::Asset(pictures::sheet(icons).to_owned())))
            }
        };
        let mut corners = p.corners;
        if let Paint::Button { slot } = p.paint {
            let [u0, v0, u1, v1] = pictures::cell(icons, slot);
            for (c, uv) in corners.iter_mut().zip([[u0, v0], [u1, v0], [u1, v1], [u0, v1]]) {
                c.uv = uv;
            }
        }
        let clamped = matches!(p.paint, Paint::Hand | Paint::Button { .. });
        let vertex = |c: &Corner| Vertex {
            pos: [
                c.at[0] * (HD_W / PS2_W) + p.off[0] - HD_W / 2.0,
                c.at[1] * (HD_H / PS2_H) + p.off[1] - HD_H / 2.0,
            ],
            uv: [c.uv[0], 1.0 - c.uv[1]],
            color: c.rgba,
        };
        // (A quad's two triangles meet between its top right and its bottom left.)
        canvas.push_quad(shading, image, [2, 1, 0, 3].map(|i| vertex(&corners[i])), clamped);
    }
}
