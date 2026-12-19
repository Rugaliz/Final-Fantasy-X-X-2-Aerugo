//! Flash's display object filters on the 2D layer: a drop shadow's or an outer glow's picture under the object.
//! The object's own picture (its shapes' cover, its fills' alpha through its colour transform) is laid out on a
//! grid in its own space at the HD screen's pixel size, blurred as Flash blurs (a box blurX × blurY wide, `passes`
//! times), its alpha times the strength (at most 1) in the filter's colour, moved by a shadow's angle and distance,
//! then drawn as a picture under the object. Blur sizes and distances are the movie's stage pixels.
//!
//! The blur filter draws the object's own picture blurred in its place.
//!
//! Not drawn yet (said once): inner shadows and glows, knockout, the others (bevels, colour matrices …).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use aerugo_formats::swf::{ColorTransform, Fill, Filter, Matrix, Pixels};

use super::{Movie, Node, gap_once, shaded, stage_to_ps2};
use crate::ui2d::{Canvas, Corner, Image};

/// A filter's picture: its key, its pixels, the rectangle it covers in the object's own space (twips).
#[derive(Debug)]
struct Made {
    key: String,
    pixels: Arc<Pixels>,
    rect: [f32; 4],
}

/// The pictures made, by what they were made from (cleared when it grows past this many).
static MADE: Mutex<Option<HashMap<u64, Option<Arc<Made>>>>> = Mutex::new(None);
const MADE_MAX: usize = 512;

/// The object's filters drawn under it: `m` its matrix to the stage (its own included), `c` its parent's colour.
/// True when a blur filter drew the object itself (the object is then not drawn again).
pub(super) fn draw_under(
    node: &Node,
    movie: &Movie,
    canvas: &mut Canvas,
    m: &Matrix,
    c: &ColorTransform,
) -> bool {
    let mut replaced = false;
    for f in &node.filters {
        let (color, blur, strength, flags, offset) = match f {
            Filter::Glow { color, blur, strength, flags } => (*color, *blur, *strength, *flags, [0.0, 0.0]),
            Filter::DropShadow { color, blur, angle, distance, strength, flags } => {
                (*color, *blur, *strength, *flags, [angle.cos() * distance, angle.sin() * distance])
            }
            Filter::Blur { blur, passes } => {
                if let Some(made) = made(node, movie, m, Kind::Blur { blur: *blur, passes: (*passes).max(1) })
                {
                    put(movie, canvas, m, c, &made);
                    replaced = true;
                }
                continue;
            }
            Filter::Other(id) => {
                gap_once(&format!("Flash filter {id} is not drawn"));
                continue;
            }
        };
        if flags.inner || flags.knockout {
            gap_once("Flash inner / knockout shadow or glow is not drawn");
            continue;
        }
        let kind = Kind::Shadow { color, blur, strength, passes: flags.passes.max(1), offset };
        if let Some(made) = made(node, movie, m, kind) {
            put(movie, canvas, m, c, &made);
        }
    }
    replaced
}

/// A picture made drawn over its rectangle (its colour the parent's multipliers).
fn put(movie: &Movie, canvas: &mut Canvas, m: &Matrix, c: &ColorTransform, made: &Made) {
    let [x0, y0, x1, y1] = made.rect;
    let rgba = shaded(&ColorTransform { add: [0.0; 4], ..*c }, [0xff; 4]);
    let corner = |p: [f32; 2], u: f32, v: f32| {
        let [x, y] = stage_to_ps2(movie, m.apply(p));
        Corner { x, y, u, v: 1.0 - v, rgba }
    };
    canvas.add_pixels(&made.key, made.pixels.clone());
    canvas.flash_piece(
        [
            corner([x0, y0], 0.0, 0.0),
            corner([x1, y0], 1.0, 0.0),
            corner([x1, y1], 1.0, 1.0),
            corner([x0, y1], 0.0, 1.0),
        ],
        Some(Image::Pixels(made.key.clone())),
    );
}

/// What a picture is: a shadow or glow (colour, blur, strength, passes, offset), or the object blurred.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Shadow { color: [u8; 4], blur: [f32; 2], strength: f32, passes: u8, offset: [f32; 2] },
    Blur { blur: [f32; 2], passes: u8 },
}

/// The HD pixels a stage pixel takes (the stage covers the 1920-wide screen, or the movie's share of it).
fn hd_per_stage_pixel(movie: &Movie) -> f32 {
    let s = &movie.swf.stage;
    movie.screen_share * 1920.0 * 20.0 / (s.x_max - s.x_min) as f32
}

fn made(node: &Node, movie: &Movie, m: &Matrix, kind: Kind) -> Option<Arc<Made>> {
    // Grid pixels a twip of the object's own space takes (its scale on the stage; no rotation on these screens).
    let k = hd_per_stage_pixel(movie);
    // (`m` holds the placement on the screen already.)
    let on_screen = k / movie.screen_share / 20.0;
    let scale = [(m.a.hypot(m.b) * on_screen).max(1e-4), (m.c.hypot(m.d) * on_screen).max(1e-4)];
    let mut h = std::collections::hash_map::DefaultHasher::new();
    movie.path.hash(&mut h);
    signature(node, &mut h);
    let (color, blur, strength, passes, offset) = match kind {
        Kind::Shadow { color, blur, strength, passes, offset } => (color, blur, strength, passes, offset),
        Kind::Blur { blur, passes } => ([0; 4], blur, -1.0, passes, [0.0; 2]),
    };
    for v in [scale[0], scale[1], blur[0], blur[1], strength, offset[0], offset[1]] {
        v.to_bits().hash(&mut h);
    }
    (color, passes).hash(&mut h);
    let id = h.finish();
    let mut cache = MADE.lock().ok()?;
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(made) = cache.get(&id) {
        return made.clone();
    }
    if cache.len() >= MADE_MAX {
        cache.clear();
    }
    let made = make(node, movie, scale, k, kind, id).map(Arc::new);
    cache.insert(id, made.clone());
    made
}

/// What the picture is made from: the object's drawn tree (its characters, frames, places, colours).
fn signature(n: &Node, h: &mut impl Hasher) {
    (n.character, n.frame, n.ratio, n.visible, n.is_mask, n.clip_depth, n.children.len()).hash(h);
    for v in [n.matrix.a, n.matrix.b, n.matrix.c, n.matrix.d, n.matrix.tx, n.matrix.ty] {
        v.to_bits().hash(h);
    }
    for v in n.color.mult.iter().chain(&n.color.add) {
        v.to_bits().hash(h);
    }
    for c in &n.children {
        signature(c, h);
    }
}

/// The alpha grid: `w` × `h` pixels, pixel (0, 0) at `origin` (twips) with `scale` pixels a twip.
struct Grid {
    w: usize,
    h: usize,
    origin: [f32; 2],
    scale: [f32; 2],
    /// Premultiplied colour, 0–1.
    px: Vec<[f32; 4]>,
}

fn make(node: &Node, movie: &Movie, scale: [f32; 2], k: f32, kind: Kind, id: u64) -> Option<Made> {
    let (blur, passes, offset) = match kind {
        Kind::Shadow { blur, passes, offset, .. } => (blur, passes, offset),
        Kind::Blur { blur, passes } => (blur, passes, [0.0; 2]),
    };
    let [x0, y0, x1, y1] = node.bounds(movie)?;
    // Room for the blur's spread and the shadow's move (grid pixels).
    let blur_px = [blur[0] * k, blur[1] * k];
    let off_px = [offset[0] * k, offset[1] * k];
    let pad = [
        (blur_px[0] * f32::from(passes) / 2.0).ceil() + off_px[0].abs().ceil() + 1.0,
        (blur_px[1] * f32::from(passes) / 2.0).ceil() + off_px[1].abs().ceil() + 1.0,
    ];
    let w = ((x1 - x0) * scale[0] + 2.0 * pad[0]).ceil() as usize;
    let h = ((y1 - y0) * scale[1] + 2.0 * pad[1]).ceil() as usize;
    if w == 0 || h == 0 || w * h > 4096 * 4096 {
        return None;
    }
    let origin = [x0 - pad[0] / scale[0], y0 - pad[1] / scale[1]];
    let mut g = Grid { w, h, origin, scale, px: vec![[0.0; 4]; w * h] };
    lay_out(&mut g, node, movie, &Matrix::IDENTITY, &node.color, true);
    let rect = [origin[0], origin[1], origin[0] + w as f32 / scale[0], origin[1] + h as f32 / scale[1]];
    let key = format!("flashfilter{id:016x}");
    let Kind::Shadow { color, strength, .. } = kind else {
        // The object blurred: each premultiplied channel, then straight again.
        let mut ch: Vec<Vec<f32>> = (0..4).map(|k| g.px.iter().map(|p| p[k]).collect()).collect();
        for c in &mut ch {
            for _ in 0..passes {
                box_blur(c, w, h, blur_px[0], true);
                box_blur(c, w, h, blur_px[1], false);
            }
        }
        let mut rgba = vec![0u8; w * h * 4];
        for i in 0..w * h {
            let a = ch[3][i].clamp(0.0, 1.0);
            for k in 0..3 {
                let v = if a > 0.0 { ch[k][i] / a } else { 0.0 };
                rgba[i * 4 + k] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            rgba[i * 4 + 3] = (a * 255.0).round() as u8;
        }
        return Some(Made {
            key,
            pixels: Arc::new(Pixels { width: w as u32, height: h as u32, rgba }),
            rect,
        });
    };
    let mut alpha: Vec<f32> = g.px.iter().map(|p| p[3]).collect();
    for _ in 0..passes {
        box_blur(&mut alpha, w, h, blur_px[0], true);
        box_blur(&mut alpha, w, h, blur_px[1], false);
    }
    // The shadow moved by whole and part pixels (bilinear), coloured.
    let a0 = f32::from(color[3]) / 255.0;
    let mut rgba = vec![0u8; w * h * 4];
    let at = |x: f32, y: f32| -> f32 {
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let get = |xx: f32, yy: f32| {
            if xx < 0.0 || yy < 0.0 || xx >= w as f32 || yy >= h as f32 {
                0.0
            } else {
                alpha[yy as usize * w + xx as usize]
            }
        };
        let top = get(fx, fy) * (1.0 - tx) + get(fx + 1.0, fy) * tx;
        let bottom = get(fx, fy + 1.0) * (1.0 - tx) + get(fx + 1.0, fy + 1.0) * tx;
        top * (1.0 - ty) + bottom * ty
    };
    for y in 0..h {
        for x in 0..w {
            let a = (at(x as f32 - off_px[0], y as f32 - off_px[1]) * strength).clamp(0.0, 1.0) * a0;
            let o = (y * w + x) * 4;
            rgba[o..o + 3].copy_from_slice(&color[..3]);
            rgba[o + 3] = (a * 255.0).round() as u8;
        }
    }
    Some(Made { key, pixels: Arc::new(Pixels { width: w as u32, height: h as u32, rgba }), rect })
}

/// A box blur `size` pixels wide along rows (`across`) or columns, its edges' part pixels weighed.
fn box_blur(a: &mut [f32], w: usize, h: usize, size: f32, across: bool) {
    if size <= 1.0 {
        return;
    }
    let half = size / 2.0;
    let whole = half.floor() as isize;
    let part = half - half.floor();
    let (n, lines) = if across { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
    let mut src = vec![0.0f32; n];
    for line in 0..lines {
        for (i, s) in src.iter_mut().enumerate() {
            *s = a[idx(line, i)];
        }
        let get = |i: isize| if i < 0 || i >= n as isize { 0.0 } else { src[i as usize] };
        for i in 0..n as isize {
            let mut sum = 0.0;
            for d in -whole..=whole {
                sum += get(i + d);
            }
            sum += part * (get(i - whole - 1) + get(i + whole + 1));
            a[idx(line, i as usize)] = sum / size;
        }
    }
}

/// The object's cover laid on the grid: its shapes (each fill's outlines wound, its alpha through the colour
/// transform; a bitmap's alpha where it shows) and its shown children.
fn lay_out(g: &mut Grid, n: &Node, movie: &Movie, m: &Matrix, c: &ColorTransform, top: bool) {
    if !top && (!n.visible || n.is_mask || n.clip_depth > 0) {
        return;
    }
    let (m, c) = if top { (*m, *c) } else { (m.then(&n.matrix), c.then(&n.color)) };
    if let Some(s) = n.shape(movie) {
        let mut order: Vec<usize> = Vec::new();
        for p in &s.polygons {
            if !order.contains(&p.fill) {
                order.push(p.fill);
            }
        }
        for fill in order {
            let outlines: Vec<Vec<[f32; 2]>> = s
                .polygons
                .iter()
                .filter(|p| p.fill == fill)
                .map(|p| p.points.iter().map(|&q| grid_point(g, m.apply(q))).collect())
                .collect();
            let inv = m.inverse();
            let alpha = fill_alpha(movie, &c, s.fills.get(fill));
            let (origin, scale) = (g.origin, g.scale);
            cover(g, &outlines, |x, y| match (&alpha, inv) {
                (FillAlpha::Even(a), _) => *a,
                (FillAlpha::At(f), Some(inv)) => f(inv.apply(twips_of(origin, scale, [x, y]))),
                _ => [0.0; 4],
            });
        }
    }
    for k in &n.children {
        if k.mask.is_some() {
            gap_once("Flash filter over a masked object: the mask is not applied to its picture");
        }
        lay_out(g, k, movie, &m, &c, false);
    }
}

fn grid_point(g: &Grid, [x, y]: [f32; 2]) -> [f32; 2] {
    [(x - g.origin[0]) * g.scale[0], (y - g.origin[1]) * g.scale[1]]
}

fn twips_of(origin: [f32; 2], scale: [f32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    [x / scale[0] + origin[0], y / scale[1] + origin[1]]
}

enum FillAlpha<'a> {
    Even([f32; 4]),
    At(Box<dyn Fn([f32; 2]) -> [f32; 4] + 'a>),
}

/// A fill's colour (straight, 0–1) through the colour transform: even, or by the shape point (a bitmap's pixel, a
/// gradient's stop).
fn fill_alpha<'a>(movie: &'a Movie, c: &'a ColorTransform, fill: Option<&'a Fill>) -> FillAlpha<'a> {
    let through = move |p: [u8; 4]| {
        let mut out = [0.0; 4];
        for k in 0..4 {
            out[k] = (f32::from(p[k]) * c.mult[k] + c.add[k]).clamp(0.0, 255.0) / 255.0;
        }
        out
    };
    match fill {
        Some(Fill::Solid(rgba)) => FillAlpha::Even(through(*rgba)),
        Some(Fill::Bitmap { id, matrix, clipped, .. }) => {
            let (Some(px), Some(inv)) = (movie.bitmap(*id), matrix.inverse()) else {
                return FillAlpha::Even([0.0; 4]);
            };
            let clipped = *clipped;
            FillAlpha::At(Box::new(move |p| {
                let [u, v] = inv.apply(p);
                let (w, h) = (i64::from(px.width), i64::from(px.height));
                let (mut x, mut y) = (u.floor() as i64, v.floor() as i64);
                if clipped {
                    x = x.clamp(0, w - 1);
                    y = y.clamp(0, h - 1);
                } else {
                    x = x.rem_euclid(w);
                    y = y.rem_euclid(h);
                }
                let o = ((y * w + x) * 4) as usize;
                through([px.rgba[o], px.rgba[o + 1], px.rgba[o + 2], px.rgba[o + 3]])
            }))
        }
        Some(Fill::Gradient { kind, matrix, stops }) if matches!(kind, 0x10 | 0x12) => {
            let Some(inv) = matrix.inverse() else { return FillAlpha::Even([0.0; 4]) };
            let radial = *kind == 0x12;
            FillAlpha::At(Box::new(move |p| {
                let [x, y] = inv.apply(p);
                let along = if radial { (x * x + y * y).sqrt() / 16384.0 } else { (x + 16384.0) / 32768.0 };
                through(super::gradient_at(stops, (along * 255.0).clamp(0.0, 255.0)))
            }))
        }
        _ => FillAlpha::Even([0.0; 4]),
    }
}

/// The outlines (grid pixels) wound (non-zero) on the grid, four rows a pixel, each span's ends their part
/// pixels; `alpha` at a pixel's middle.
fn cover(g: &mut Grid, outlines: &[Vec<[f32; 2]>], colour: impl Fn(f32, f32) -> [f32; 4]) {
    const ROWS: usize = 4;
    let mut edges: Vec<([f32; 2], [f32; 2], i32)> = Vec::new();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for pts in outlines {
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            lo = lo.min(a[1]);
            hi = hi.max(a[1]);
            if a[1] != b[1] {
                edges.push(if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) });
            }
        }
    }
    if edges.is_empty() {
        return;
    }
    let mut row_cover = vec![0.0f32; g.w];
    let y_from = lo.floor().max(0.0) as usize;
    let y_to = (hi.ceil().max(0.0) as usize).min(g.h);
    for py in y_from..y_to {
        row_cover.iter_mut().for_each(|v| *v = 0.0);
        for sub in 0..ROWS {
            let y = py as f32 + (sub as f32 + 0.5) / ROWS as f32;
            let mut xs: Vec<(f32, i32)> = edges
                .iter()
                .filter(|e| e.0[1] <= y && e.1[1] > y)
                .map(|e| (e.0[0] + (e.1[0] - e.0[0]) * (y - e.0[1]) / (e.1[1] - e.0[1]), e.2))
                .collect();
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            let mut from = 0.0;
            for (x, dir) in xs {
                let was = winding;
                winding += dir;
                if was == 0 && winding != 0 {
                    from = x;
                } else if was != 0 && winding == 0 {
                    span(&mut row_cover, from, x, 1.0 / ROWS as f32);
                }
            }
        }
        for (px, &v) in row_cover.iter().enumerate() {
            if v > 0.0 {
                let [r, gr, b, a] = colour(px as f32 + 0.5, py as f32 + 0.5);
                let a = a * v.min(1.0);
                let cell = &mut g.px[py * g.w + px];
                // (Over what is there: the pictures laid on one another.)
                let keep = 1.0 - a;
                *cell = [
                    r * a + cell[0] * keep,
                    gr * a + cell[1] * keep,
                    b * a + cell[2] * keep,
                    a + cell[3] * keep,
                ];
            }
        }
    }
}

/// A span's cover added to a row (`weight` a sub-row), its ends' part pixels.
fn span(row: &mut [f32], x0: f32, x1: f32, weight: f32) {
    let n = row.len() as f32;
    let (x0, x1) = (x0.clamp(0.0, n), x1.clamp(0.0, n));
    if x1 <= x0 {
        return;
    }
    let (i0, i1) = (x0.floor() as usize, x1.floor() as usize);
    if i0 == i1 {
        row[i0.min(row.len() - 1)] += (x1 - x0) * weight;
        return;
    }
    row[i0] += (i0 as f32 + 1.0 - x0) * weight;
    let end = i1.min(row.len());
    for v in &mut row[i0 + 1..end] {
        *v += weight;
    }
    if i1 < row.len() {
        row[i1] += (x1 - i1 as f32) * weight;
    }
}
