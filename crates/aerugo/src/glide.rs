//! The 2D layer between the game's steps: each step's quads (menus, windows, texts, cursors, the Flash screens) move
//! from where they were drawn last to their new places over the step's time, at the screen's own rate (Aerugo's own; the
//! remaster draws its 30 steps a second as they are). What is new, gone or another picture changes at once, so a press
//! answers in the first picture after its step.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

use aerugo_sim::main_menu::sphere_grid::GridView;
use aerugo_sim::main_menu::sphere_grid::hd::Buffers;
use aerugo_sim::ui2d::{Canvas, Draw, Shading, Vertex};

/// The longest a change takes: one step.
const STEP: f32 = 1.0 / 30.0;
/// A quad that goes further than this (HD units, each way) is taken for another one.
const FURTHEST: f32 = 420.0;
/// Glyphs of one text move together, to this much.
const TOGETHER: f32 = 1.5;
/// The most quads each side of a change that are put in order against each other.
const COMPARED: usize = 512;
/// A list not drawn for this long starts anew.
const FORGOTTEN: f32 = 0.1;

type Quad = [Vertex; 4];

/// One list's way between its steps.
#[derive(Debug, Default)]
struct Way {
    target: Canvas,
    /// For each quad of the target in order: where it starts.
    from: Vec<Option<Quad>>,
    shown: Canvas,
    changed: Option<Instant>,
    drawn: Option<Instant>,
    length: f32,
}

/// Every list's way, by name, and the Sphere Grid's board's.
#[derive(Debug, Default)]
pub struct Glides {
    ways: HashMap<&'static str, Way>,
    board: BoardWay,
}

/// The board's way: where its camera and its moving pieces start, and where they go.
#[derive(Debug, Default)]
struct BoardWay {
    from: Option<Board>,
    target: Option<Board>,
    shown: Option<Board>,
    changed: Option<Instant>,
    drawn: Option<Instant>,
    length: f32,
}

/// What moves of the board: the camera's place, its tilt and zoom, the pieces.
#[derive(Debug, Clone, PartialEq)]
struct Board {
    camera: [f32; 5],
    pieces: Buffers,
}

impl Board {
    /// `self` towards `to`, `share` of the way: the camera; of the pieces each corner that shows the same point of the
    /// same picture and is near.
    fn towards(&self, to: &Board, share: f32) -> Board {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        let mut out = to.clone();
        for (o, f) in out.camera.iter_mut().zip(self.camera) {
            *o = mix(f, *o);
        }
        for (os, fs) in out.pieces.kinds.iter_mut().zip(&self.pieces.kinds) {
            for (o, f) in os.iter_mut().zip(fs) {
                if o.verts.len() != f.verts.len() || o.texture != f.texture {
                    continue;
                }
                for (o, f) in o.verts.iter_mut().zip(&f.verts) {
                    let near = (0..3).all(|c| (o.pos[c] - f.pos[c]).abs() <= FURTHEST);
                    if o.uv == f.uv && near {
                        o.pos = std::array::from_fn(|c| mix(f.pos[c], o.pos[c]));
                        o.color = std::array::from_fn(|c| mix(f.color[c], o.color[c]));
                    }
                }
            }
        }
        out
    }
}

impl Glides {
    /// What to draw of the list `name`, whose step's own quads are `built`, when the picture is shown for `frame`
    /// seconds (none: the step as it is).
    pub fn show(&mut self, name: &'static str, built: Canvas, frame: Option<f32>) -> Canvas {
        let Some(frame) = frame else { return built };
        self.ways.entry(name).or_default().show(built, Instant::now(), frame).clone()
    }

    /// The Sphere Grid's board the same way.
    pub fn board(&mut self, step: &GridView, frame: Option<f32>) -> GridView {
        let mut out = step.clone();
        let Some(frame) = frame else { return out };
        let (now, way) = (Instant::now(), &mut self.board);
        let since = |t: Option<Instant>| t.map_or(f32::MAX, |t| (now - t).as_secs_f32());
        let target = Board {
            camera: [step.camera[0], step.camera[1], step.zoom, step.sin, step.cos],
            pieces: step.hd.clone(),
        };
        if since(way.drawn.replace(now)) > FORGOTTEN.max(frame * 2.0) {
            (way.from, way.length, way.changed) = (None, 0.0, Some(now));
        } else if way.target.as_ref() != Some(&target) {
            way.length = since(way.changed).min(STEP);
            (way.from, way.changed) = (way.shown.take(), Some(now));
        }
        let gone = since(way.changed) + frame;
        let share = if way.length > 0.0 { (gone / way.length).min(1.0) } else { 1.0 };
        let shown = match &way.from {
            Some(from) if share < 1.0 => from.towards(&target, share),
            _ => target.clone(),
        };
        out.camera = [shown.camera[0], shown.camera[1]];
        [out.zoom, out.sin, out.cos] = [shown.camera[2], shown.camera[3], shown.camera[4]];
        out.hd.clone_from(&shown.pieces);
        (way.target, way.shown) = (Some(target), Some(shown));
        out
    }
}

impl Way {
    fn show(&mut self, built: Canvas, now: Instant, frame: f32) -> &Canvas {
        let since = |t: Option<Instant>| t.map_or(f32::MAX, |t| (now - t).as_secs_f32());
        let fresh = since(self.drawn.replace(now)) > FORGOTTEN.max(frame * 2.0);
        if fresh {
            self.from.clear();
            self.length = 0.0;
            self.changed = Some(now);
            self.target = built;
        } else if built.draws != self.target.draws {
            self.from = starts(&self.shown.draws, &built.draws);
            // (A list that changes with every picture has nothing between its changes.)
            self.length = since(self.changed).min(STEP);
            self.changed = Some(now);
            self.target = built;
        } else {
            self.target = built;
        }
        // Where it is at the end of this picture's time: the last picture before the next step shows the step whole.
        let gone = since(self.changed) + frame;
        let share = if self.length > 0.0 { (gone / self.length).min(1.0) } else { 1.0 };
        self.shown.clone_from(&self.target);
        if share < 1.0 {
            let quads = self.shown.draws.iter_mut().flat_map(|d| d.quads.iter_mut());
            for (q, from) in quads.zip(&self.from) {
                if let Some(from) = from {
                    for (v, f) in q.iter_mut().zip(from) {
                        let mix = |a: f32, b: f32| a + (b - a) * share;
                        v.pos = [mix(f.pos[0], v.pos[0]), mix(f.pos[1], v.pos[1])];
                        for c in 0..4 {
                            v.color[c] = mix(f.color[c], v.color[c]);
                        }
                    }
                }
            }
        }
        &self.shown
    }
}

/// A quad as it is told from others: its picture and the part of it, not its place or colour.
struct Known<'a> {
    key: u64,
    glyph: bool,
    quad: &'a Quad,
}

fn known(draws: &[Draw]) -> Vec<Known<'_>> {
    let mut out = Vec::new();
    for d in draws {
        let mut h = DefaultHasher::new();
        (d.shading as u8, &d.image, d.repeat, d.guide_corner).hash(&mut h);
        let of_draw = h.finish();
        for quad in &d.quads {
            let mut h = DefaultHasher::new();
            of_draw.hash(&mut h);
            for v in quad {
                for t in v.uv {
                    ((t * 8192.0).round() as i32).hash(&mut h);
                }
            }
            out.push(Known { key: h.finish(), glyph: d.shading == Shading::Font, quad });
        }
    }
    out
}

fn moved(from: &Quad, to: &Quad) -> [f32; 2] {
    let mid = |q: &Quad, c: usize| q.iter().map(|v| v.pos[c]).sum::<f32>() / 4.0;
    [mid(to, 0) - mid(from, 0), mid(to, 1) - mid(from, 1)]
}

/// Where each new quad comes from: the same one of the old list (both lists in order), unless it is too far off, or a
/// glyph that does not move with the ones beside it.
fn starts(old: &[Draw], new: &[Draw]) -> Vec<Option<Quad>> {
    let (a, b) = (known(old), known(new));
    let pairs = in_order(&a, &b);
    let way = |i: usize| pairs[i].map(|j| moved(a[j].quad, b[i].quad));
    let together = |i: usize, k: usize| {
        let beside = pairs[i].zip(pairs[k]).is_some_and(|(p, q)| p.abs_diff(q) == 1) && b[k].glyph;
        beside
            && way(i)
                .zip(way(k))
                .is_some_and(|(m, n)| (m[0] - n[0]).abs() <= TOGETHER && (m[1] - n[1]).abs() <= TOGETHER)
    };
    (0..b.len())
        .map(|i| {
            let m = way(i)?;
            if m[0].abs().max(m[1].abs()) > FURTHEST {
                return None;
            }
            let still = m[0].abs().max(m[1].abs()) <= TOGETHER;
            let alone = b[i].glyph
                && !still
                && !(i > 0 && together(i, i - 1))
                && !(i + 1 < b.len() && together(i, i + 1));
            if alone { None } else { pairs[i].map(|j| *a[j].quad) }
        })
        .collect()
}

/// The longest run of quads both lists have in the same order: for each new one, its place in the old list.
fn in_order(a: &[Known<'_>], b: &[Known<'_>]) -> Vec<Option<usize>> {
    let mut out = vec![None; b.len()];
    let head = a.iter().zip(b).take_while(|(x, y)| x.key == y.key).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x.key == y.key).count();
    for (i, o) in out.iter_mut().enumerate().take(head) {
        *o = Some(i);
    }
    for k in 1..=tail {
        out[b.len() - k] = Some(a.len() - k);
    }
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if a.is_empty() || b.is_empty() || a.len() > COMPARED || b.len() > COMPARED {
        return out;
    }
    let w = b.len() + 1;
    let mut longest = vec![0u16; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * w + j] = if a[i].key == b[j].key {
                longest[(i + 1) * w + j + 1] + 1
            } else {
                longest[(i + 1) * w + j].max(longest[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].key == b[j].key {
            out[head + j] = Some(head + i);
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * w + j] >= longest[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aerugo_sim::ui2d::Image;
    use std::time::Duration;

    fn quad(x: f32, y: f32, u: f32) -> Quad {
        let v =
            |dx: f32, dy: f32| Vertex { pos: [x + dx, y + dy], uv: [u + dx / 1000.0, dy], color: [1.0; 4] };
        [v(0.0, 0.0), v(10.0, 0.0), v(0.0, 10.0), v(10.0, 10.0)]
    }
    fn list(shading: Shading, image: Image, quads: &[(f32, f32, f32)]) -> Canvas {
        let quads = quads.iter().map(|&(x, y, u)| quad(x, y, u)).collect();
        let mut c = Canvas::new();
        c.draws = vec![Draw { shading, image: Some(image), quads, repeat: false, guide_corner: None }];
        c
    }
    const FONT: Image = Image::Font { page: 0, shadow: false };
    fn x(c: &Canvas, i: usize) -> f32 {
        c.draws[0].quads[i][0].pos[0]
    }

    #[test]
    fn a_picture_goes_to_its_place_over_a_step() {
        let mut w = Way::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let here = |x: f32| list(Shading::Textured, Image::Icon, &[(x, 0.0, 0.5)]);
        // The first picture is the step as it is; the next step's starts from it.
        assert_eq!(x(w.show(here(0.0), at(0), 0.0), 0), 0.0);
        w.show(here(0.0), at(50), 0.0);
        assert!(x(w.show(here(30.0), at(100), 0.0), 0).abs() < 1e-3);
        assert!((x(w.show(here(30.0), at(110), 0.0), 0) - 9.0).abs() < 0.1);
        assert_eq!(x(w.show(here(30.0), at(134), 0.0), 0), 30.0);
        // Far off: at once.
        assert_eq!(x(w.show(here(900.0), at(140), 0.0), 0), 900.0);
    }

    #[test]
    fn another_text_does_not_fly_there() {
        // "ab" to "ba" elsewhere: one letter is common, alone: it stands at its new place at once.
        let old = list(Shading::Font, FONT, &[(0.0, 0.0, 0.1), (10.0, 0.0, 0.2)]);
        let new = list(Shading::Font, FONT, &[(50.0, 90.0, 0.2), (60.0, 90.0, 0.1)]);
        assert!(starts(&old.draws, &new.draws).iter().all(Option::is_none));
        // The same text moved goes there whole.
        let new = list(Shading::Font, FONT, &[(0.0, 40.0, 0.1), (10.0, 40.0, 0.2)]);
        assert!(starts(&old.draws, &new.draws).iter().all(Option::is_some));
    }
}
