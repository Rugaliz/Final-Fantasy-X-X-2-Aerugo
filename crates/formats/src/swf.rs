//! Flash movies (`.swf`, SWF 9) as the remaster's Iggy screens use them: the characters (bitmaps, shapes, sprites)
//! and the display lists of the timelines, read from the game data. ActionScript (DoABC) is not read: the screens'
//! code is ported by hand.
//!
//! Coordinates stay in twips (1/20 of a pixel) as the file has them; colours are straight RGBA.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SwfError {
    #[error("not a SWF file")]
    BadMagic,
    #[error("the SWF ends early")]
    Truncated,
    #[error("the compressed SWF does not inflate: {0}")]
    Inflate(std::io::Error),
    #[error("not read: {0}")]
    Unsupported(&'static str),
}

/// A 2D matrix: x' = a·x + c·y + tx, y' = b·x + d·y + ty (tx, ty in twips).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    /// `self` after `inner` (inner's points then this).
    pub fn then(&self, inner: &Matrix) -> Matrix {
        Matrix {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            tx: self.a * inner.tx + self.c * inner.ty + self.tx,
            ty: self.b * inner.tx + self.d * inner.ty + self.ty,
        }
    }

    pub fn apply(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty]
    }

    pub fn inverse(&self) -> Option<Matrix> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Matrix { a, b, c, d, tx: -(a * self.tx + c * self.ty), ty: -(b * self.tx + d * self.ty) })
    }
}

/// A colour transform: each channel · mult + add (mult 1.0 = unchanged, add in 0–255).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorTransform {
    pub mult: [f32; 4],
    pub add: [f32; 4],
}

impl ColorTransform {
    pub const IDENTITY: ColorTransform = ColorTransform { mult: [1.0; 4], add: [0.0; 4] };

    /// `self` after `inner`.
    pub fn then(&self, inner: &ColorTransform) -> ColorTransform {
        let mut out = *self;
        for k in 0..4 {
            out.mult[k] = self.mult[k] * inner.mult[k];
            out.add[k] = self.mult[k] * inner.add[k] + self.add[k];
        }
        out
    }
}

/// A rectangle in twips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
}

/// A shape's fill.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Solid([u8; 4]),
    /// A bitmap through its matrix (bitmap pixels to shape twips); clipped (else repeated), smoothed.
    Bitmap {
        id: u16,
        matrix: Matrix,
        clipped: bool,
        smoothed: bool,
    },
    /// A gradient (kind 0x10 linear, 0x12 radial, 0x13 focal) by its matrix and (ratio, colour) stops.
    Gradient {
        kind: u8,
        matrix: Matrix,
        stops: Vec<(u8, [u8; 4])>,
    },
}

/// A closed outline of one fill (twips).
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    pub fill: usize,
    pub points: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub bounds: Rect,
    pub fills: Vec<Fill>,
    pub polygons: Vec<Polygon>,
}

/// A bitmap as stored; [`Swf::decode_bitmap`] gives its pixels.
#[derive(Debug, Clone, PartialEq)]
pub enum BitmapData {
    /// DefineBitsLossless (`alpha` false) / Lossless2: format 3 (colour mapped), 4 (15-bit), 5 (24 / 32-bit);
    /// the zlib data.
    Lossless { format: u8, width: u16, height: u16, colors: u16, alpha: bool, data: Vec<u8> },
    /// DefineBits (with the movie's JPEGTables), DefineBitsJPEG2, DefineBitsJPEG3 (zlib alpha).
    Jpeg { data: Vec<u8>, tables: bool, alpha: Option<Vec<u8>> },
}

/// Decoded pixels, straight RGBA.
#[derive(Debug, Clone, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A place on a display list (PlaceObject2 / 3).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Place {
    pub depth: u16,
    /// Move an existing object (else a new one).
    pub is_move: bool,
    pub character: Option<u16>,
    pub class_name: Option<String>,
    pub matrix: Option<Matrix>,
    pub color: Option<ColorTransform>,
    pub ratio: Option<u16>,
    pub name: Option<String>,
    pub clip_depth: Option<u16>,
    pub blend_mode: Option<u8>,
    pub visible: Option<bool>,
    /// The filter list (an empty one takes the object's filters away).
    pub filters: Option<Vec<Filter>>,
}

/// A display object's filter (PlaceObject3's FILTERLIST).
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// DROPSHADOWFILTER (id 0): its colour, blur (pixels), angle (radians), distance (pixels), strength, flags.
    DropShadow {
        color: [u8; 4],
        blur: [f32; 2],
        angle: f32,
        distance: f32,
        strength: f32,
        flags: FilterFlags,
    },
    /// GLOWFILTER (id 2).
    Glow { color: [u8; 4], blur: [f32; 2], strength: f32, flags: FilterFlags },
    /// BLURFILTER (id 1): blur, passes.
    Blur { blur: [f32; 2], passes: u8 },
    /// Another (bevel 3, gradient glow 4, convolution 5, colour matrix 6, gradient bevel 7): its id.
    Other(u8),
}

/// A shadow's or glow's flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FilterFlags {
    pub inner: bool,
    pub knockout: bool,
    pub composite_source: bool,
    pub passes: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DisplayOp {
    Place(Place),
    Remove(u16),
}

/// A timeline: its frames' display list changes and its labels (name, frame from 0).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Timeline {
    pub frames: Vec<Vec<DisplayOp>>,
    pub labels: Vec<(String, usize)>,
}

impl Timeline {
    pub fn label(&self, name: &str) -> Option<usize> {
        self.labels.iter().find(|(n, _)| n == name).map(|&(_, f)| f)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Character {
    Bitmap(BitmapData),
    Shape(Shape),
    MorphShape(MorphShape),
    Sprite(Timeline),
    /// DefineFont3.
    Font(Font),
    /// DefineEditText.
    EditText(EditText),
    /// A character the screens do not draw (static texts, older fonts, buttons, sounds…): its tag code.
    Other(u16),
}

/// A DefineFont3 font: its glyphs (outlines in 1/20 of a 1024 em: 20480 a font height), their character codes and
/// advances, its ascent, descent and leading (the same units).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub glyphs: Vec<Shape>,
    pub codes: Vec<u16>,
    pub advances: Vec<i16>,
    pub ascent: u16,
    pub descent: u16,
    pub leading: i16,
}

/// A DefineEditText text field.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditText {
    pub bounds: Rect,
    pub font: Option<u16>,
    /// The font height (twips).
    pub height: u16,
    pub color: Option<[u8; 4]>,
    /// 0 left, 1 right, 2 centre, 3 justify; margins, indent (twips), leading.
    pub align: u8,
    pub left_margin: u16,
    pub right_margin: u16,
    pub indent: u16,
    pub leading: i16,
    pub word_wrap: bool,
    pub multiline: bool,
    pub html: bool,
    pub auto_size: bool,
    pub variable: String,
    pub initial: Option<String>,
}

/// A movie.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Swf {
    pub version: u8,
    /// The stage in twips, frames a second.
    pub stage: Rect,
    pub frame_rate: f32,
    pub characters: HashMap<u16, Character>,
    pub root: Timeline,
    /// SymbolClass: class names to characters (0 the movie itself).
    pub classes: HashMap<String, u16>,
    /// DefineScalingGrid: a sprite's nine-slice grid.
    pub scaling_grids: HashMap<u16, Rect>,
    pub jpeg_tables: Option<Vec<u8>>,
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    bit: u32,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, pos: 0, bit: 0 }
    }
    fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
    fn ub(&mut self, n: u32) -> Result<u32, SwfError> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.d.get(self.pos).ok_or(SwfError::Truncated)?;
            v = v << 1 | u32::from(byte >> (7 - self.bit) & 1);
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(v)
    }
    fn sb(&mut self, n: u32) -> Result<i32, SwfError> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.ub(n)?;
        Ok(((v << (32 - n)) as i32) >> (32 - n))
    }
    fn fb(&mut self, n: u32) -> Result<f32, SwfError> {
        Ok(self.sb(n)? as f32 / 65536.0)
    }
    fn u8(&mut self) -> Result<u8, SwfError> {
        self.align();
        let v = *self.d.get(self.pos).ok_or(SwfError::Truncated)?;
        self.pos += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16, SwfError> {
        Ok(u16::from(self.u8()?) | u16::from(self.u8()?) << 8)
    }
    fn u32(&mut self) -> Result<u32, SwfError> {
        Ok(u32::from(self.u16()?) | u32::from(self.u16()?) << 16)
    }
    fn string(&mut self) -> Result<String, SwfError> {
        self.align();
        let rest = self.d.get(self.pos..).ok_or(SwfError::Truncated)?;
        let n = rest.iter().position(|&b| b == 0).ok_or(SwfError::Truncated)?;
        self.pos += n + 1;
        Ok(String::from_utf8_lossy(&rest[..n]).into_owned())
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], SwfError> {
        self.align();
        let v = self.d.get(self.pos..self.pos + n).ok_or(SwfError::Truncated)?;
        self.pos += n;
        Ok(v)
    }
    fn rest(&mut self) -> &'a [u8] {
        self.align();
        let v = self.d.get(self.pos..).unwrap_or_default();
        self.pos = self.d.len();
        v
    }
    fn rect(&mut self) -> Result<Rect, SwfError> {
        self.align();
        let n = self.ub(5)?;
        let r = Rect { x_min: self.sb(n)?, x_max: self.sb(n)?, y_min: self.sb(n)?, y_max: self.sb(n)? };
        self.align();
        Ok(r)
    }
    fn matrix(&mut self) -> Result<Matrix, SwfError> {
        self.align();
        let mut m = Matrix::IDENTITY;
        if self.ub(1)? == 1 {
            let n = self.ub(5)?;
            m.a = self.fb(n)?;
            m.d = self.fb(n)?;
        }
        if self.ub(1)? == 1 {
            let n = self.ub(5)?;
            m.b = self.fb(n)?;
            m.c = self.fb(n)?;
        }
        let n = self.ub(5)?;
        m.tx = self.sb(n)? as f32;
        m.ty = self.sb(n)? as f32;
        self.align();
        Ok(m)
    }
    fn cxform(&mut self, alpha: bool) -> Result<ColorTransform, SwfError> {
        self.align();
        let (has_add, has_mult) = (self.ub(1)? == 1, self.ub(1)? == 1);
        let n = self.ub(4)?;
        let channels = if alpha { 4 } else { 3 };
        let mut c = ColorTransform::IDENTITY;
        if has_mult {
            for k in 0..channels {
                c.mult[k] = self.sb(n)? as f32 / 256.0;
            }
        }
        if has_add {
            for k in 0..channels {
                c.add[k] = self.sb(n)? as f32;
            }
        }
        self.align();
        Ok(c)
    }
    fn rgb(&mut self, alpha: bool) -> Result<[u8; 4], SwfError> {
        Ok([self.u8()?, self.u8()?, self.u8()?, if alpha { self.u8()? } else { 0xff }])
    }
}

/// DefineShape's fill styles.
fn fill_styles(r: &mut Bits, version: u8) -> Result<Vec<Fill>, SwfError> {
    let mut n = u16::from(r.u8()?);
    if n == 0xff && version >= 2 {
        n = r.u16()?;
    }
    (0..n).map(|_| fill_style(r, version)).collect()
}

fn fill_style(r: &mut Bits, version: u8) -> Result<Fill, SwfError> {
    let kind = r.u8()?;
    Ok(match kind {
        0x00 => Fill::Solid(r.rgb(version >= 3)?),
        0x10 | 0x12 | 0x13 => {
            let matrix = r.matrix()?;
            let head = r.u8()?;
            let stops = (0..head & 0xf)
                .map(|_| Ok((r.u8()?, r.rgb(version >= 3)?)))
                .collect::<Result<Vec<_>, SwfError>>()?;
            if kind == 0x13 {
                r.u16()?;
            }
            Fill::Gradient { kind, matrix, stops }
        }
        _ => {
            let id = r.u16()?;
            let matrix = r.matrix()?;
            Fill::Bitmap { id, matrix, clipped: kind & 1 != 0, smoothed: kind & 2 == 0 }
        }
    })
}

fn line_styles(r: &mut Bits, version: u8) -> Result<(), SwfError> {
    let mut n = u16::from(r.u8()?);
    if n == 0xff && version >= 2 {
        n = r.u16()?;
    }
    for _ in 0..n {
        r.u16()?;
        if version >= 4 {
            let flags = r.u16()?;
            let join = flags >> 12 & 3;
            let has_fill = flags >> 11 & 1 == 1;
            if join == 2 {
                r.u16()?;
            }
            if has_fill {
                fill_style(r, version)?;
            } else {
                r.rgb(true)?;
            }
        } else {
            r.rgb(version >= 3)?;
        }
    }
    Ok(())
}

/// DefineShape 1–4: the fill styles and each fill's closed outlines (fill 1 edges forward, fill 0 reversed,
/// chained; curves by their control and anchor points).
fn shape(d: &[u8], version: u8) -> Result<(u16, Shape), SwfError> {
    let mut r = Bits::new(d);
    let id = r.u16()?;
    let bounds = r.rect()?;
    if version == 4 {
        r.rect()?;
        r.u8()?;
    }
    let mut fills = fill_styles(&mut r, version)?;
    line_styles(&mut r, version)?;
    let polygons = shape_records(&mut r, &mut fills, version)?;
    Ok((id, Shape { bounds, fills, polygons }))
}

/// A shape's records (from its fill and line bit counts on) as each fill's outlines; new styles add to `fills`.
fn shape_records(r: &mut Bits, fills: &mut Vec<Fill>, version: u8) -> Result<Vec<Polygon>, SwfError> {
    let (mut fill_bits, mut line_bits) = (r.ub(4)?, r.ub(4)?);
    // Edges by fill (global index), as segments.
    let mut edges: Vec<(usize, [f32; 2], [f32; 2])> = Vec::new();
    let (mut x, mut y) = (0i32, 0i32);
    let (mut f0, mut f1) = (0usize, 0usize);
    let mut base = 0usize;
    loop {
        if r.ub(1)? == 0 {
            let flags = r.ub(5)?;
            if flags == 0 {
                break;
            }
            if flags & 1 != 0 {
                let n = r.ub(5)?;
                x = r.sb(n)?;
                y = r.sb(n)?;
            }
            if flags & 2 != 0 {
                let v = r.ub(fill_bits)? as usize;
                f0 = if v == 0 { 0 } else { base + v };
            }
            if flags & 4 != 0 {
                let v = r.ub(fill_bits)? as usize;
                f1 = if v == 0 { 0 } else { base + v };
            }
            if flags & 8 != 0 {
                r.ub(line_bits)?;
            }
            if flags & 16 != 0 {
                base = fills.len();
                fills.extend(fill_styles(r, version)?);
                line_styles(r, version)?;
                fill_bits = r.ub(4)?;
                line_bits = r.ub(4)?;
            }
        } else {
            let mut points = Vec::new();
            if r.ub(1)? == 1 {
                let n = r.ub(4)? + 2;
                let (dx, dy) = if r.ub(1)? == 1 {
                    (r.sb(n)?, r.sb(n)?)
                } else if r.ub(1)? == 1 {
                    (0, r.sb(n)?)
                } else {
                    (r.sb(n)?, 0)
                };
                points.push((x + dx, y + dy));
            } else {
                let n = r.ub(4)? + 2;
                let (cx, cy) = (x + r.sb(n)?, y + r.sb(n)?);
                let (ax, ay) = (cx + r.sb(n)?, cy + r.sb(n)?);
                // A quadratic curve in eight steps.
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let u = 1.0 - t;
                    let px = u * u * x as f32 + 2.0 * u * t * cx as f32 + t * t * ax as f32;
                    let py = u * u * y as f32 + 2.0 * u * t * cy as f32 + t * t * ay as f32;
                    points.push((px.round() as i32, py.round() as i32));
                }
                points.pop();
                points.push((ax, ay));
            }
            let mut from = [x as f32, y as f32];
            for (px, py) in points {
                let to = [px as f32, py as f32];
                if f1 != 0 {
                    edges.push((f1 - 1, from, to));
                }
                if f0 != 0 {
                    edges.push((f0 - 1, to, from));
                }
                from = to;
                (x, y) = (px, py);
            }
        }
    }
    Ok(outlines(&edges))
}

/// DefineFont3 (tag 75).
fn font3(d: &[u8]) -> Result<(u16, Font), SwfError> {
    let mut r = Bits::new(d);
    let id = r.u16()?;
    let flags = r.u8()?;
    let (has_layout, wide_offsets, wide_codes) = (flags & 0x80 != 0, flags & 8 != 0, flags & 4 != 0);
    r.u8()?;
    let name_len = usize::from(r.u8()?);
    let name = String::from_utf8_lossy(r.bytes(name_len)?).trim_end_matches('\0').to_owned();
    let n = usize::from(r.u16()?);
    let table = r.pos;
    let mut offsets = Vec::with_capacity(n + 1);
    for _ in 0..=n {
        offsets.push(if wide_offsets { r.u32()? as usize } else { usize::from(r.u16()?) });
    }
    let mut glyphs = Vec::with_capacity(n);
    for k in 0..n {
        let from = table + offsets[k];
        let to = table + offsets[k + 1];
        let mut g = Bits::new(d.get(from..to).ok_or(SwfError::Truncated)?);
        let mut fills = vec![Fill::Solid([0xff; 4])];
        let polygons = shape_records(&mut g, &mut fills, 3)?;
        let bounds = Rect::default();
        glyphs.push(Shape { bounds, fills, polygons });
    }
    let mut r = Bits::new(d);
    r.pos = table + offsets[n];
    let mut codes = Vec::with_capacity(n);
    for _ in 0..n {
        codes.push(if wide_codes { r.u16()? } else { u16::from(r.u8()?) });
    }
    let mut font =
        Font { name, bold: flags & 1 != 0, italic: flags & 2 != 0, glyphs, codes, ..Font::default() };
    if has_layout {
        font.ascent = r.u16()?;
        font.descent = r.u16()?;
        font.leading = r.u16()? as i16;
        for _ in 0..n {
            font.advances.push(r.u16()? as i16);
        }
    }
    Ok((id, font))
}

/// DefineEditText (tag 37).
fn edit_text(d: &[u8]) -> Result<(u16, EditText), SwfError> {
    let mut r = Bits::new(d);
    let id = r.u16()?;
    let bounds = r.rect()?;
    r.align();
    let (f1, f2) = (r.u8()?, r.u8()?);
    let mut t = EditText {
        bounds,
        word_wrap: f1 & 0x40 != 0,
        multiline: f1 & 0x20 != 0,
        html: f2 & 2 != 0,
        auto_size: f2 & 0x40 != 0,
        ..EditText::default()
    };
    if f1 & 1 != 0 {
        t.font = Some(r.u16()?);
    }
    if f2 & 0x80 != 0 {
        r.string()?;
    }
    if f1 & 1 != 0 {
        t.height = r.u16()?;
    }
    if f1 & 4 != 0 {
        let c = r.bytes(4)?;
        t.color = Some([c[0], c[1], c[2], c[3]]);
    }
    if f1 & 2 != 0 {
        r.u16()?;
    }
    if f2 & 0x20 != 0 {
        t.align = r.u8()?;
        t.left_margin = r.u16()?;
        t.right_margin = r.u16()?;
        t.indent = r.u16()?;
        t.leading = r.u16()? as i16;
    }
    t.variable = r.string()?;
    if f1 & 0x80 != 0 {
        t.initial = Some(r.string()?);
    }
    Ok((id, t))
}

/// Each fill's edges chained into closed outlines: from the last edge left on, each time the first one left (as they lie
/// after the ones taken were replaced by the last) that starts where it ends.
fn outlines(edges: &[(usize, [f32; 2], [f32; 2])]) -> Vec<Polygon> {
    // (Equal points as one key: 0 and −0 are.)
    let key = |p: [f32; 2]| p.map(|v| (v + 0.0).to_bits());
    let mut polygons = Vec::new();
    let mut fill_ids: Vec<usize> = edges.iter().map(|e| e.0).collect();
    fill_ids.sort_unstable();
    fill_ids.dedup();
    for fill in fill_ids {
        let mut left: Vec<([f32; 2], [f32; 2])> =
            edges.iter().filter(|e| e.0 == fill).map(|e| (e.1, e.2)).collect();
        // Where the edges that start at a point lie among those left.
        let mut starts: HashMap<[u32; 2], BTreeSet<usize>> = HashMap::new();
        for (k, e) in left.iter().enumerate() {
            starts.entry(key(e.0)).or_default().insert(k);
        }
        while let Some((start, mut at)) = left.pop() {
            starts.entry(key(start)).or_default().remove(&left.len());
            let mut points = vec![start];
            while at != start {
                points.push(at);
                let Some(k) = starts.get(&key(at)).and_then(|s| s.first().copied()) else { break };
                let edge = left.swap_remove(k);
                starts.entry(key(edge.0)).or_default().remove(&k);
                if let Some(moved) = left.get(k) {
                    let s = starts.entry(key(moved.0)).or_default();
                    s.remove(&left.len());
                    s.insert(k);
                }
                at = edge.1;
            }
            polygons.push(Polygon { fill, points });
        }
    }
    polygons
}

/// A quadratic curve's points after its start, in eight steps (as the shapes are flattened).
fn curve_points(from: [f32; 2], control: [f32; 2], anchor: [f32; 2]) -> Vec<[f32; 2]> {
    let mut pts: Vec<[f32; 2]> = (1..8)
        .map(|k| {
            let t = k as f32 / 8.0;
            let u = 1.0 - t;
            std::array::from_fn(|i| u * u * from[i] + 2.0 * u * t * control[i] + t * t * anchor[i])
        })
        .collect();
    pts.push(anchor);
    pts
}

/// A morph shape (DefineMorphShape 1–2): a start and an end outline with the same edges and fills, drawn
/// between them by the ratio the object is placed with (0–65535).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphShape {
    pub start_bounds: Rect,
    pub end_bounds: Rect,
    /// Each fill at the start and at the end.
    pub fills: Vec<(Fill, Fill)>,
    records: Vec<MorphRecord>,
}

/// The outlines' records with both ends' points (twips; a straight edge's control point its middle).
#[derive(Debug, Clone, PartialEq)]
enum MorphRecord {
    Move {
        start: [f32; 2],
        end: [f32; 2],
    },
    /// New fills on each side (0 none, else the fill's index + 1).
    Fills {
        fill0: Option<usize>,
        fill1: Option<usize>,
    },
    Edge {
        start: [[f32; 2]; 2],
        end: [[f32; 2]; 2],
        straight: bool,
    },
}

impl MorphShape {
    /// The shape at `ratio` (0 the start, 65535 the end).
    pub fn at(&self, ratio: u16) -> Shape {
        let t = f32::from(ratio) / 65535.0;
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let mix2 = |a: [f32; 2], b: [f32; 2]| [mix(a[0], b[0]), mix(a[1], b[1])];
        let fills = self.fills.iter().map(|(a, b)| mix_fill(a, b, t)).collect();
        let mut edges = Vec::new();
        let (mut at, mut f0, mut f1) = ([0.0f32; 2], 0usize, 0usize);
        for rec in &self.records {
            match rec {
                MorphRecord::Move { start, end } => at = mix2(*start, *end),
                MorphRecord::Fills { fill0, fill1 } => {
                    if let Some(f) = fill0 {
                        f0 = *f;
                    }
                    if let Some(f) = fill1 {
                        f1 = *f;
                    }
                }
                MorphRecord::Edge { start, end, straight } => {
                    let (control, anchor) = (mix2(start[0], end[0]), mix2(start[1], end[1]));
                    let pts = if *straight { vec![anchor] } else { curve_points(at, control, anchor) };
                    let mut from = at;
                    for to in pts {
                        if f1 != 0 {
                            edges.push((f1 - 1, from, to));
                        }
                        if f0 != 0 {
                            edges.push((f0 - 1, to, from));
                        }
                        from = to;
                    }
                    at = anchor;
                }
            }
        }
        let (a, b) = (&self.start_bounds, &self.end_bounds);
        let mixi = |x: i32, y: i32| mix(x as f32, y as f32).round() as i32;
        let bounds = Rect {
            x_min: mixi(a.x_min, b.x_min),
            x_max: mixi(a.x_max, b.x_max),
            y_min: mixi(a.y_min, b.y_min),
            y_max: mixi(a.y_max, b.y_max),
        };
        Shape { bounds, fills, polygons: outlines(&edges) }
    }
}

/// A morph fill between its two ends (colours, matrices and gradient stops each in proportion).
fn mix_fill(a: &Fill, b: &Fill, t: f32) -> Fill {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let colour = |x: [u8; 4], y: [u8; 4]| -> [u8; 4] {
        std::array::from_fn(|i| mix(f32::from(x[i]), f32::from(y[i])).round() as u8)
    };
    let matrix = |x: &Matrix, y: &Matrix| Matrix {
        a: mix(x.a, y.a),
        b: mix(x.b, y.b),
        c: mix(x.c, y.c),
        d: mix(x.d, y.d),
        tx: mix(x.tx, y.tx),
        ty: mix(x.ty, y.ty),
    };
    match (a, b) {
        (Fill::Solid(x), Fill::Solid(y)) => Fill::Solid(colour(*x, *y)),
        (Fill::Gradient { kind, matrix: ma, stops: sa }, Fill::Gradient { matrix: mb, stops: sb, .. }) => {
            Fill::Gradient {
                kind: *kind,
                matrix: matrix(ma, mb),
                stops: sa
                    .iter()
                    .zip(sb)
                    .map(|(x, y)| (mix(f32::from(x.0), f32::from(y.0)).round() as u8, colour(x.1, y.1)))
                    .collect(),
            }
        }
        (Fill::Bitmap { id, matrix: ma, clipped, smoothed }, Fill::Bitmap { matrix: mb, .. }) => {
            Fill::Bitmap { id: *id, matrix: matrix(ma, mb), clipped: *clipped, smoothed: *smoothed }
        }
        _ => a.clone(),
    }
}

/// A morph fill style: its start and end.
fn morph_fill_style(r: &mut Bits) -> Result<(Fill, Fill), SwfError> {
    let kind = r.u8()?;
    Ok(match kind {
        0x00 => (Fill::Solid(r.rgb(true)?), Fill::Solid(r.rgb(true)?)),
        0x10 | 0x12 | 0x13 => {
            let (ma, mb) = (r.matrix()?, r.matrix()?);
            let n = r.u8()? & 0xf;
            let mut sa = Vec::new();
            let mut sb = Vec::new();
            for _ in 0..n {
                sa.push((r.u8()?, r.rgb(true)?));
                sb.push((r.u8()?, r.rgb(true)?));
            }
            if kind == 0x13 {
                r.u16()?;
                r.u16()?;
            }
            (Fill::Gradient { kind, matrix: ma, stops: sa }, Fill::Gradient { kind, matrix: mb, stops: sb })
        }
        _ => {
            let id = r.u16()?;
            let (ma, mb) = (r.matrix()?, r.matrix()?);
            let (clipped, smoothed) = (kind & 1 != 0, kind & 2 == 0);
            (
                Fill::Bitmap { id, matrix: ma, clipped, smoothed },
                Fill::Bitmap { id, matrix: mb, clipped, smoothed },
            )
        }
    })
}

/// A shape's records without new styles (a morph's outlines): moves, fill changes, edges as (control, anchor)
/// relative to the pen (a straight edge's control none).
enum EdgeRecord {
    Move(i32, i32),
    Fills(Option<usize>, Option<usize>),
    Edge(Option<(i32, i32)>, (i32, i32)),
}

fn edge_records(r: &mut Bits) -> Result<Vec<EdgeRecord>, SwfError> {
    r.align();
    let (fill_bits, line_bits) = (r.ub(4)?, r.ub(4)?);
    let mut out = Vec::new();
    loop {
        if r.ub(1)? == 0 {
            let flags = r.ub(5)?;
            if flags == 0 {
                break;
            }
            if flags & 1 != 0 {
                let n = r.ub(5)?;
                out.push(EdgeRecord::Move(r.sb(n)?, r.sb(n)?));
            }
            let f0 = if flags & 2 != 0 { Some(r.ub(fill_bits)? as usize) } else { None };
            let f1 = if flags & 4 != 0 { Some(r.ub(fill_bits)? as usize) } else { None };
            if f0.is_some() || f1.is_some() {
                out.push(EdgeRecord::Fills(f0, f1));
            }
            if flags & 8 != 0 {
                r.ub(line_bits)?;
            }
            if flags & 16 != 0 {
                return Err(SwfError::Unsupported("new styles in a morph shape's outline"));
            }
        } else if r.ub(1)? == 1 {
            let n = r.ub(4)? + 2;
            let d = if r.ub(1)? == 1 {
                (r.sb(n)?, r.sb(n)?)
            } else if r.ub(1)? == 1 {
                (0, r.sb(n)?)
            } else {
                (r.sb(n)?, 0)
            };
            out.push(EdgeRecord::Edge(None, d));
        } else {
            let n = r.ub(4)? + 2;
            let c = (r.sb(n)?, r.sb(n)?);
            let a = (r.sb(n)?, r.sb(n)?);
            out.push(EdgeRecord::Edge(Some(c), a));
        }
    }
    Ok(out)
}

/// DefineMorphShape (`v2`: DefineMorphShape2): the fills at both ends and the two outlines' records paired (the
/// end's only moves and edges, an edge for each of the start's).
fn morph_shape(d: &[u8], v2: bool) -> Result<(u16, MorphShape), SwfError> {
    let mut r = Bits::new(d);
    let id = r.u16()?;
    let start_bounds = r.rect()?;
    let end_bounds = r.rect()?;
    if v2 {
        r.rect()?;
        r.rect()?;
        r.u8()?;
    }
    let offset = r.u32()? as usize;
    let end_at = r.pos + offset;
    let mut n = usize::from(r.u8()?);
    if n == 0xff {
        n = usize::from(r.u16()?);
    }
    let fills = (0..n).map(|_| morph_fill_style(&mut r)).collect::<Result<Vec<_>, _>>()?;
    let mut lines = usize::from(r.u8()?);
    if lines == 0xff {
        lines = usize::from(r.u16()?);
    }
    for _ in 0..lines {
        r.u16()?;
        r.u16()?;
        if v2 {
            let flags = r.u16()?;
            if flags >> 12 & 3 == 2 {
                r.u16()?;
            }
            if flags >> 11 & 1 == 1 {
                morph_fill_style(&mut r)?;
            } else {
                r.rgb(true)?;
                r.rgb(true)?;
            }
        } else {
            r.rgb(true)?;
            r.rgb(true)?;
        }
    }
    let start = edge_records(&mut r)?;
    let end = edge_records(&mut Bits::new(d.get(end_at..).ok_or(SwfError::Truncated)?))?;
    // The pens of both outlines; each start edge with the end's next edge (end moves taken as they come).
    let mut records = Vec::new();
    let (mut a, mut b) = ((0i32, 0i32), (0i32, 0i32));
    let mut ends = end.into_iter().peekable();
    let end_move = |ends: &mut std::iter::Peekable<std::vec::IntoIter<EdgeRecord>>, b: &mut (i32, i32)| {
        while let Some(EdgeRecord::Move(..) | EdgeRecord::Fills(..)) = ends.peek() {
            if let Some(EdgeRecord::Move(x, y)) = ends.next() {
                *b = (x, y);
            }
        }
    };
    for rec in start {
        match rec {
            EdgeRecord::Move(x, y) => {
                a = (x, y);
                end_move(&mut ends, &mut b);
                let p = |q: (i32, i32)| [q.0 as f32, q.1 as f32];
                records.push(MorphRecord::Move { start: p(a), end: p(b) });
            }
            EdgeRecord::Fills(f0, f1) => records.push(MorphRecord::Fills { fill0: f0, fill1: f1 }),
            EdgeRecord::Edge(c, d) => {
                end_move(&mut ends, &mut b);
                let Some(EdgeRecord::Edge(ec, ed)) = ends.next() else {
                    return Err(SwfError::Unsupported("a morph shape's outlines of different edges"));
                };
                // (Absolute points: a curve's control then its anchor; a straight edge's control its middle.)
                let ends_of = |pen: (i32, i32), c: Option<(i32, i32)>, d: (i32, i32)| -> [[f32; 2]; 2] {
                    match c {
                        Some((cx, cy)) => {
                            let ctrl = (pen.0 + cx, pen.1 + cy);
                            [[ctrl.0 as f32, ctrl.1 as f32], [(ctrl.0 + d.0) as f32, (ctrl.1 + d.1) as f32]]
                        }
                        None => {
                            let to = (pen.0 + d.0, pen.1 + d.1);
                            [
                                [(pen.0 + to.0) as f32 / 2.0, (pen.1 + to.1) as f32 / 2.0],
                                [to.0 as f32, to.1 as f32],
                            ]
                        }
                    }
                };
                let (s, e) = (ends_of(a, c, d), ends_of(b, ec, ed));
                records.push(MorphRecord::Edge { start: s, end: e, straight: c.is_none() && ec.is_none() });
                a = (s[1][0] as i32, s[1][1] as i32);
                b = (e[1][0] as i32, e[1][1] as i32);
            }
        }
    }
    Ok((id, MorphShape { start_bounds, end_bounds, fills, records }))
}

fn place(d: &[u8], version: u8) -> Result<Place, SwfError> {
    let mut r = Bits::new(d);
    let flags = r.u8()?;
    let flags2 = if version == 3 { r.u8()? } else { 0 };
    let mut p = Place { depth: r.u16()?, is_move: flags & 1 != 0, ..Place::default() };
    if version == 3 && (flags2 & 8 != 0 || (flags2 & 0x10 != 0 && flags & 2 != 0)) {
        p.class_name = Some(r.string()?);
    }
    if flags & 2 != 0 {
        p.character = Some(r.u16()?);
    }
    if flags & 4 != 0 {
        p.matrix = Some(r.matrix()?);
    }
    if flags & 8 != 0 {
        p.color = Some(r.cxform(true)?);
    }
    if flags & 0x10 != 0 {
        p.ratio = Some(r.u16()?);
    }
    if flags & 0x20 != 0 {
        p.name = Some(r.string()?);
    }
    if flags & 0x40 != 0 {
        p.clip_depth = Some(r.u16()?);
    }
    if version == 3 {
        if flags2 & 1 != 0 {
            let n = r.u8()?;
            let mut list = Vec::new();
            let fixed = |b: &[u8]| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 65536.0;
            let fixed8 = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 256.0;
            let flags_of = |b: u8| FilterFlags {
                inner: b & 0x80 != 0,
                knockout: b & 0x40 != 0,
                composite_source: b & 0x20 != 0,
                passes: b & 0x1f,
            };
            for _ in 0..n {
                let id = r.u8()?;
                let f = match id {
                    0 => {
                        let b = r.bytes(23)?;
                        Filter::DropShadow {
                            color: [b[0], b[1], b[2], b[3]],
                            blur: [fixed(&b[4..]), fixed(&b[8..])],
                            angle: fixed(&b[12..]),
                            distance: fixed(&b[16..]),
                            strength: fixed8(&b[20..]),
                            flags: flags_of(b[22]),
                        }
                    }
                    1 => {
                        let b = r.bytes(9)?;
                        Filter::Blur { blur: [fixed(&b[0..]), fixed(&b[4..])], passes: b[8] >> 3 }
                    }
                    2 => {
                        let b = r.bytes(15)?;
                        Filter::Glow {
                            color: [b[0], b[1], b[2], b[3]],
                            blur: [fixed(&b[4..]), fixed(&b[8..])],
                            strength: fixed8(&b[12..]),
                            flags: flags_of(b[14]),
                        }
                    }
                    _ => {
                        let skip = match id {
                            3 => 27,
                            6 => 80,
                            4 | 7 => {
                                let colors = usize::from(r.u8()?);
                                colors * 5 + 19
                            }
                            5 => {
                                let (x, y) = (usize::from(r.u8()?), usize::from(r.u8()?));
                                8 + x * y * 4 + 5
                            }
                            _ => {
                                p.filters = Some(list);
                                return Ok(p);
                            }
                        };
                        r.bytes(skip)?;
                        Filter::Other(id)
                    }
                };
                list.push(f);
            }
            p.filters = Some(list);
        }
        if flags2 & 2 != 0 {
            p.blend_mode = Some(r.u8()?);
        }
        if flags2 & 4 != 0 {
            r.u8()?;
        }
        if flags2 & 0x20 != 0 {
            p.visible = Some(r.u8()? != 0);
        }
    }
    Ok(p)
}

/// The tags of a timeline into `t`, the definitions into `swf` (the movie's and its sprites').
fn tags(d: &[u8], swf: &mut Swf, t: &mut Timeline) -> Result<(), SwfError> {
    let mut r = Bits::new(d);
    let mut frame = Vec::new();
    while r.pos + 2 <= d.len() {
        let head = r.u16()?;
        let (code, mut len) = (head >> 6, u32::from(head & 0x3f));
        if len == 0x3f {
            len = r.u32()?;
        }
        let body = r.bytes(len as usize)?;
        let mut b = Bits::new(body);
        match code {
            0 => break,
            1 => t.frames.push(std::mem::take(&mut frame)),
            2 | 22 | 32 | 83 => {
                let v = match code {
                    2 => 1,
                    22 => 2,
                    32 => 3,
                    _ => 4,
                };
                let (id, s) = shape(body, v)?;
                swf.characters.insert(id, Character::Shape(s));
            }
            46 | 84 => {
                let (id, m) = morph_shape(body, code == 84)?;
                swf.characters.insert(id, Character::MorphShape(m));
            }
            6 => {
                let id = b.u16()?;
                let data = b.rest().to_vec();
                swf.characters
                    .insert(id, Character::Bitmap(BitmapData::Jpeg { data, tables: true, alpha: None }));
            }
            8 => swf.jpeg_tables = Some(body.to_vec()),
            21 => {
                let id = b.u16()?;
                let data = b.rest().to_vec();
                swf.characters
                    .insert(id, Character::Bitmap(BitmapData::Jpeg { data, tables: false, alpha: None }));
            }
            35 => {
                let id = b.u16()?;
                let offset = b.u32()? as usize;
                let data = b.bytes(offset)?.to_vec();
                let alpha = Some(b.rest().to_vec());
                swf.characters.insert(id, Character::Bitmap(BitmapData::Jpeg { data, tables: false, alpha }));
            }
            20 | 36 => {
                let id = b.u16()?;
                let format = b.u8()?;
                let (width, height) = (b.u16()?, b.u16()?);
                let colors = if format == 3 { u16::from(b.u8()?) + 1 } else { 0 };
                let data = b.rest().to_vec();
                let alpha = code == 36;
                swf.characters.insert(
                    id,
                    Character::Bitmap(BitmapData::Lossless { format, width, height, colors, alpha, data }),
                );
            }
            39 => {
                let id = b.u16()?;
                b.u16()?;
                let mut sprite = Timeline::default();
                tags(b.rest(), swf, &mut sprite)?;
                swf.characters.insert(id, Character::Sprite(sprite));
            }
            26 => frame.push(DisplayOp::Place(place(body, 2)?)),
            70 => frame.push(DisplayOp::Place(place(body, 3)?)),
            5 => {
                b.u16()?;
                frame.push(DisplayOp::Remove(b.u16()?));
            }
            28 => frame.push(DisplayOp::Remove(b.u16()?)),
            43 => t.labels.push((b.string()?, t.frames.len())),
            76 => {
                let n = b.u16()?;
                for _ in 0..n {
                    let id = b.u16()?;
                    let name = b.string()?;
                    swf.classes.insert(name, id);
                }
            }
            78 => {
                let id = b.u16()?;
                let grid = b.rect()?;
                swf.scaling_grids.insert(id, grid);
            }
            75 => {
                if let Ok((id, f)) = font3(body) {
                    swf.characters.insert(id, Character::Font(f));
                }
            }
            37 => {
                if let Ok((id, t)) = edit_text(body) {
                    swf.characters.insert(id, Character::EditText(t));
                }
            }
            // Other fonts, texts, buttons, sounds and the like: kept by id as their code.
            10 | 11 | 13 | 33 | 48 | 62 | 73 | 88 | 7 | 34 | 14 | 18 | 19 | 60 | 87 => {
                if let Ok(id) = b.u16() {
                    swf.characters.entry(id).or_insert(Character::Other(code));
                }
            }
            _ => {}
        }
    }
    if !frame.is_empty() {
        t.frames.push(frame);
    }
    Ok(())
}

impl Swf {
    pub fn parse(data: &[u8]) -> Result<Swf, SwfError> {
        let magic = data.get(..3).ok_or(SwfError::Truncated)?;
        let version = *data.get(3).ok_or(SwfError::Truncated)?;
        let body: Vec<u8> = match magic {
            b"FWS" => data.get(8..).ok_or(SwfError::Truncated)?.to_vec(),
            b"CWS" => {
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(data.get(8..).ok_or(SwfError::Truncated)?)
                    .read_to_end(&mut out)
                    .map_err(SwfError::Inflate)?;
                out
            }
            _ => return Err(SwfError::BadMagic),
        };
        let mut r = Bits::new(&body);
        let stage = r.rect()?;
        let frame_rate = f32::from(r.u16()?) / 256.0;
        r.u16()?;
        let mut swf = Swf { version, stage, frame_rate, ..Swf::default() };
        let mut root = Timeline::default();
        tags(r.rest(), &mut swf, &mut root)?;
        swf.root = root;
        Ok(swf)
    }

    /// A class's character (SymbolClass).
    pub fn class(&self, name: &str) -> Option<u16> {
        self.classes.get(name).copied()
    }

    pub fn sprite(&self, id: u16) -> Option<&Timeline> {
        match self.characters.get(&id)? {
            Character::Sprite(t) => Some(t),
            _ => None,
        }
    }

    /// A bitmap's pixels (straight RGBA); none when it is not a bitmap or does not decode.
    pub fn decode_bitmap(&self, id: u16) -> Option<Pixels> {
        let Character::Bitmap(b) = self.characters.get(&id)? else { return None };
        match b {
            BitmapData::Lossless { format, width, height, colors, alpha, data } => {
                let mut raw = Vec::new();
                flate2::read::ZlibDecoder::new(&data[..]).read_to_end(&mut raw).ok()?;
                let (w, h) = (usize::from(*width), usize::from(*height));
                let mut rgba = vec![0u8; w * h * 4];
                match format {
                    3 => {
                        let entry = if *alpha { 4 } else { 3 };
                        let table = raw.get(..usize::from(*colors) * entry)?;
                        let stride = (w + 3) & !3;
                        for y in 0..h {
                            for x in 0..w {
                                let i = usize::from(*raw.get(table.len() + y * stride + x)?);
                                let c = table.get(i * entry..i * entry + entry)?;
                                let a = if *alpha { c[3] } else { 0xff };
                                put(&mut rgba, y * w + x, [c[0], c[1], c[2], a], *alpha);
                            }
                        }
                    }
                    5 => {
                        for i in 0..w * h {
                            let p = raw.get(i * 4..i * 4 + 4)?;
                            let a = if *alpha { p[0] } else { 0xff };
                            put(&mut rgba, i, [p[1], p[2], p[3], a], *alpha);
                        }
                    }
                    4 => {
                        let stride = (w * 2 + 3) & !3;
                        for y in 0..h {
                            for x in 0..w {
                                let at = y * stride + x * 2;
                                let v = u16::from(*raw.get(at)?) << 8 | u16::from(*raw.get(at + 1)?);
                                let c = |s: u16| ((v >> s & 0x1f) * 255 / 31) as u8;
                                put(&mut rgba, y * w + x, [c(10), c(5), c(0), 0xff], false);
                            }
                        }
                    }
                    _ => return None,
                }
                Some(Pixels { width: u32::from(*width), height: u32::from(*height), rgba })
            }
            BitmapData::Jpeg { data, tables, alpha } => {
                let mut jpeg = Vec::new();
                // (An empty JPEGTables: each image is a whole JPEG of its own.)
                if *tables && let Some(t) = self.jpeg_tables.as_ref().filter(|t| t.len() > 4) {
                    jpeg.extend_from_slice(strip_jpeg(t));
                    // The tables' end (FF D9) and the image's start (FF D8) go.
                    if jpeg.ends_with(&[0xff, 0xd9]) {
                        jpeg.truncate(jpeg.len() - 2);
                    }
                    let image = strip_jpeg(data);
                    jpeg.extend_from_slice(image.strip_prefix(&[0xff, 0xd8][..]).unwrap_or(image));
                } else {
                    jpeg.extend_from_slice(strip_jpeg(data));
                }
                let mut dec = jpeg_decoder::Decoder::new(&jpeg[..]);
                let px = dec.decode().ok()?;
                let info = dec.info()?;
                let (w, h) = (usize::from(info.width), usize::from(info.height));
                let mut rgba = vec![0xffu8; w * h * 4];
                match info.pixel_format {
                    jpeg_decoder::PixelFormat::RGB24 => {
                        for i in 0..w * h {
                            rgba[i * 4..i * 4 + 3].copy_from_slice(px.get(i * 3..i * 3 + 3)?);
                        }
                    }
                    jpeg_decoder::PixelFormat::L8 => {
                        for i in 0..w * h {
                            let v = *px.get(i)?;
                            rgba[i * 4..i * 4 + 3].copy_from_slice(&[v, v, v]);
                        }
                    }
                    _ => return None,
                }
                if let Some(a) = alpha {
                    let mut raw = Vec::new();
                    flate2::read::ZlibDecoder::new(&a[..]).read_to_end(&mut raw).ok()?;
                    for i in 0..w * h {
                        let av = *raw.get(i)?;
                        // (The colour is stored premultiplied by the alpha.)
                        for k in 0..3 {
                            let c = u32::from(rgba[i * 4 + k]);
                            rgba[i * 4 + k] =
                                if av == 0 { 0 } else { (c * 255 / u32::from(av)).min(255) as u8 };
                        }
                        rgba[i * 4 + 3] = av;
                    }
                }
                Some(Pixels { width: u32::from(info.width), height: u32::from(info.height), rgba })
            }
        }
    }
}

/// A pixel, its colour out of premultiplied form when it has alpha.
fn put(rgba: &mut [u8], i: usize, [r, g, b, a]: [u8; 4], premultiplied: bool) {
    let un = |c: u8| {
        if premultiplied && a != 0 && a != 0xff {
            (u32::from(c) * 255 / u32::from(a)).min(255) as u8
        } else {
            c
        }
    };
    rgba[i * 4..i * 4 + 4].copy_from_slice(&[un(r), un(g), un(b), a]);
}

/// A JPEG stream without the erroneous header some movies carry (FF D9 FF D8 before the image).
fn strip_jpeg(d: &[u8]) -> &[u8] {
    d.strip_prefix(&[0xff, 0xd9, 0xff, 0xd8][..]).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outlines as the plain search through the edges left gives them, also where several edges start at one point.
    #[test]
    fn outlines_are_the_plain_searchs() {
        fn plain(edges: &[(usize, [f32; 2], [f32; 2])]) -> Vec<Polygon> {
            let mut polygons = Vec::new();
            for fill in 0..3 {
                let mut left: Vec<_> = edges.iter().filter(|e| e.0 == fill).map(|e| (e.1, e.2)).collect();
                while let Some((start, mut at)) = left.pop() {
                    let mut points = vec![start];
                    while at != start {
                        points.push(at);
                        let Some(k) = left.iter().position(|e| e.0 == at) else { break };
                        at = left.swap_remove(k).1;
                    }
                    polygons.push(Polygon { fill, points });
                }
            }
            polygons
        }
        let mut n = 12345u32;
        let mut roll = |m: u32| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (n >> 16) % m
        };
        for _ in 0..200 {
            let count = 1 + roll(60);
            let edges: Vec<_> = (0..count)
                .map(|_| {
                    let mut p = || [roll(5) as f32 - 2.0, -(roll(5) as f32 - 2.0)];
                    (0, p(), p())
                })
                .map(|(_, a, b)| (((a[0] + b[1]) as i32).rem_euclid(3) as usize, a, b))
                .collect();
            assert_eq!(outlines(&edges), plain(&edges));
        }
    }

    #[test]
    fn bits_read_signed_and_fixed() {
        let mut b = Bits::new(&[0b1111_0000, 0b1000_0000]);
        assert_eq!(b.sb(4).unwrap(), -1);
        assert_eq!(b.ub(4).unwrap(), 0);
        assert_eq!(b.sb(2).unwrap(), -2);
    }

    #[test]
    fn matrices_compose() {
        let m = Matrix { a: 2.0, b: 0.0, c: 0.0, d: 3.0, tx: 10.0, ty: 20.0 };
        let n = Matrix { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 5.0, ty: 5.0 };
        assert_eq!(m.then(&n).apply([0.0, 0.0]), [20.0, 35.0]);
        let i = m.inverse().unwrap();
        assert_eq!(i.apply(m.apply([7.0, 9.0])), [7.0, 9.0]);
    }

    /// A rectangle drawn as the remaster's shapes are (move, four straight edges, fill style 1 on the right).
    #[test]
    fn a_rectangle_shape_is_one_polygon() {
        // DefineShape: id 2, bounds, one bitmap fill (clipped, id 1, scale 20), no lines, edges.
        let mut w = BitWriter::default();
        w.u16(2);
        w.rect(0, 320, 0, 1780);
        w.u8(1);
        w.u8(0x41);
        w.u16(1);
        w.ub(1, 1);
        w.ub(22, 5);
        w.sb(20 << 16, 22);
        w.sb(20 << 16, 22);
        w.ub(0, 1);
        w.ub(0, 5);
        w.align();
        w.u8(0);
        w.ub(1, 4);
        w.ub(0, 4);
        // Style change: move to (320, 0), fill 1.
        w.ub(0, 1);
        w.ub(0b00101, 5);
        w.ub(10, 5);
        w.sb(320, 10);
        w.sb(0, 10);
        w.ub(1, 1);
        for (vert, v) in [(true, 1780), (false, -320), (true, -1780), (false, 320)] {
            w.ub(1, 1);
            w.ub(1, 1);
            w.ub(10, 4);
            w.ub(0, 1);
            w.ub(u32::from(vert), 1);
            w.sb(v, 12);
        }
        w.ub(0, 6);
        w.align();
        let (id, s) = shape(&w.out, 1).unwrap();
        assert_eq!(id, 2);
        assert_eq!(s.polygons.len(), 1);
        assert_eq!(s.polygons[0].points.len(), 4);
        assert!(matches!(s.fills[0], Fill::Bitmap { id: 1, clipped: true, .. }));
    }

    #[derive(Default)]
    struct BitWriter {
        out: Vec<u8>,
        bit: u32,
    }

    impl BitWriter {
        fn ub(&mut self, v: u32, n: u32) {
            for k in (0..n).rev() {
                if self.bit == 0 {
                    self.out.push(0);
                }
                let last = self.out.last_mut().unwrap();
                *last |= ((v >> k & 1) as u8) << (7 - self.bit);
                self.bit = (self.bit + 1) % 8;
            }
        }
        fn sb(&mut self, v: i32, n: u32) {
            self.ub(v as u32 & ((1u64 << n) - 1) as u32, n);
        }
        fn align(&mut self) {
            self.bit = 0;
        }
        fn u8(&mut self, v: u8) {
            self.align();
            self.out.push(v);
        }
        fn u16(&mut self, v: u16) {
            self.u8(v as u8);
            self.u8((v >> 8) as u8);
        }
        fn rect(&mut self, a: i32, b: i32, c: i32, d: i32) {
            self.align();
            self.ub(13, 5);
            for v in [a, b, c, d] {
                self.sb(v, 13);
            }
            self.align();
        }
    }
}
