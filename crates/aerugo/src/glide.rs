//! The 2D layer between the game's steps: each step's quads (menus, windows, texts, cursors, the Flash screens) move
//! from where they were drawn last to their new places over the step's time, at the screen's own rate (Aerugo's own; the
//! remaster draws its 30 steps a second as they are). What is new, gone or another picture changes at once, so a press
//! answers in the first picture after its step.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;

use aerugo_sim::main_menu::sphere_grid::GridView;
use aerugo_sim::main_menu::sphere_grid::hd::{Buffers, Mesh};
use aerugo_sim::ui2d::{Canvas, Draw, Image, Shading, Vertex};

/// The longest a change takes: one step.
const STEP: f32 = 1.0 / 30.0;
/// A quad that goes further than this (HD units, each way) is taken for another one.
const FURTHEST: f32 = 420.0;
/// Glyphs of one text move together, to this much.
const TOGETHER: f32 = 1.5;
/// Two lists with more quads than this only one of them has are two screens.
const DIFFERENT: i32 = 700;
/// The old quads looked at for one that is cut off elsewhere.
const LOOKED_AT: usize = 24;
/// The glyphs looked at on each side of one that has no place to come from.
const BESIDE: usize = 12;
/// The most the running pattern moves on in a step (of its picture).
const RUN: f32 = 0.2;
/// A list not drawn for this long starts anew.
const FORGOTTEN: f32 = 0.1;

/// The Sphere Grid's kind whose picture moves over its quads (a4ac20's wave), and the most it moves in a step (more: it
/// starts over).
const WAVE: usize = 10;
const SCROLL: f32 = 0.04;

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

/// The board's way: where its camera, its moving pieces and its effects start, and where they go.
#[derive(Debug, Default)]
struct BoardWay {
    from: Option<Board>,
    target: Option<Board>,
    shown: Option<Board>,
    /// The step's own kinds, as they came: one seen again is not looked through again.
    came: Vec<Arc<Vec<Mesh>>>,
    /// The effects a step ago.
    effects: Vec<aerugo_sim::ppp::vfx::Mesh>,
    changed: Option<Instant>,
    drawn: Option<Instant>,
    length: f32,
}

/// What moves of the board: the camera's place, its tilt and zoom, the pieces, the effects.
#[derive(Debug, Clone)]
struct Board {
    camera: [f32; 5],
    pieces: Buffers,
    effects: Vec<aerugo_sim::ppp::vfx::Mesh>,
}

impl Board {
    fn same(&self, o: &Board) -> bool {
        self.camera == o.camera
            && self.pieces.kinds.len() == o.pieces.kinds.len()
            && self.pieces.kinds.iter().zip(&o.pieces.kinds).all(|(a, b)| Arc::ptr_eq(a, b))
            && self.effects == o.effects
    }

    /// `self` towards `to`, `share` of the way: the camera; of the pieces each corner that shows the same point of the
    /// same picture and is near; the wave's picture where it moves on. (A kind that is the same one is not touched.)
    fn towards(&self, to: &Board, share: f32) -> Board {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        let mut out = to.clone();
        for (o, f) in out.camera.iter_mut().zip(self.camera) {
            *o = mix(f, *o);
        }
        for (kind, (os, fs)) in out.pieces.kinds.iter_mut().zip(&self.pieces.kinds).enumerate() {
            if Arc::ptr_eq(os, fs) {
                continue;
            }
            let comes = |o: &Mesh, f: &Mesh| o.verts.len() == f.verts.len() && o.texture == f.texture;
            if !os.iter().zip(fs.iter()).any(|(o, f)| comes(o, f) && !o.verts.is_empty()) {
                continue;
            }
            for (o, f) in Arc::make_mut(os).iter_mut().zip(fs.iter()).filter(|(o, f)| comes(o, f)) {
                for (o, f) in o.verts.iter_mut().zip(&f.verts) {
                    let near = (0..3).all(|c| (o.pos[c] - f.pos[c]).abs() <= FURTHEST);
                    if near && kind == WAVE && (0..2).all(|c| (o.uv[c] - f.uv[c]).abs() <= SCROLL) {
                        o.uv = std::array::from_fn(|c| mix(f.uv[c], o.uv[c]));
                    } else if !near || o.uv != f.uv {
                        continue;
                    }
                    o.pos = std::array::from_fn(|c| mix(f.pos[c], o.pos[c]));
                    o.color = std::array::from_fn(|c| mix(f.color[c], o.color[c]));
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
        let way = self.ways.entry(name).or_default();
        let step = log::log_enabled!(target: "glide", log::Level::Debug) && built.draws != way.target.draws;
        let shown = way.show(built, Instant::now(), frame).clone();
        if step {
            way.report(name);
        }
        shown
    }

    /// The Sphere Grid's board the same way.
    pub fn board(&mut self, step: &GridView, frame: Option<f32>) -> GridView {
        self.board.show(step, Instant::now(), frame)
    }
}

impl BoardWay {
    fn show(&mut self, step: &GridView, now: Instant, frame: Option<f32>) -> GridView {
        let mut out = step.clone();
        let Some(frame) = frame else { return out };
        let since = |t: Option<Instant>| t.map_or(f32::MAX, |t| (now - t).as_secs_f32());
        let mut target = Board {
            camera: [step.camera[0], step.camera[1], step.zoom, step.sin, step.cos],
            pieces: step.hd.clone(),
            effects: step.effects.clone(),
        };
        // A kind written again as it was is the one already shown.
        if let Some(old) = &self.target {
            for (k, (new, old)) in target.pieces.kinds.iter_mut().zip(&old.pieces.kinds).enumerate() {
                if self.came.get(k).is_some_and(|c| Arc::ptr_eq(c, new)) || *new == *old {
                    *new = old.clone();
                }
            }
        }
        self.came.clone_from(&step.hd.kinds);
        if since(self.drawn.replace(now)) > FORGOTTEN.max(frame * 2.0) {
            (self.from, self.length, self.changed) = (None, 0.0, Some(now));
        } else if !self.target.as_ref().is_some_and(|t| t.same(&target)) {
            self.length = since(self.changed).min(STEP);
            (self.from, self.changed) = (self.shown.take(), Some(now));
            self.effects = self.target.take().map(|t| t.effects).unwrap_or_default();
        }
        let gone = since(self.changed) + frame;
        let share = if self.length > 0.0 { (gone / self.length).min(1.0) } else { 1.0 };
        let mut shown = match &self.from {
            Some(from) if share < 1.0 => from.towards(&target, share),
            _ => target.clone(),
        };
        if share < 1.0 && self.from.is_some() && !shown.effects.is_empty() {
            shown.effects = crate::blend::effects(&self.effects, &target.effects, share);
        }
        out.camera = [shown.camera[0], shown.camera[1]];
        [out.zoom, out.sin, out.cos] = [shown.camera[2], shown.camera[3], shown.camera[4]];
        out.hd.clone_from(&shown.pieces);
        out.effects.clone_from(&shown.effects);
        (self.target, self.shown) = (Some(target), Some(shown));
        out
    }
}

impl Way {
    /// (`RUST_LOG=glide=debug`: each step's quads by what becomes of them: moving to their places; elsewhere than any
    /// quad of the last step with the same picture could come from, the first few named; new pictures.)
    fn report(&self, name: &str) {
        let now = self.target.draws.iter().flat_map(|d| d.quads.iter().map(move |q| (d, q)));
        let (mut all, mut moving, mut fresh, mut named) = (0, 0, 0, Vec::new());
        for ((d, q), from) in now.zip(&self.from) {
            all += 1;
            match from {
                Some(f) if f.iter().zip(q).any(|(a, b)| a.pos != b.pos || a.color != b.color) => moving += 1,
                Some(_) => {}
                None => {
                    fresh += 1;
                    if named.len() < 6 && (named.is_empty() || fresh % 7 == 0) {
                        let [x, y] = q[0].pos;
                        let image = format!("{:?}", d.image);
                        let tail = image.len().saturating_sub(46);
                        named.push(format!("{x:.0},{y:.0} {}", &image[tail..]));
                    }
                }
            }
        }
        if moving + fresh > 0 {
            let named = named.join("; ");
            log::debug!(target: "glide", "{name}: {all} quads, {moving} moving, {fresh} new: {named}");
        }
    }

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
                        v.uv = [mix(f.uv[0], v.uv[0]), mix(f.uv[1], v.uv[1])];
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
    /// Its picture alone.
    picture: u64,
    glyph: bool,
    /// The pattern that runs through the menus' lines: the part shown moves on with every step.
    runs: bool,
    /// The picture repeats, so a part a whole picture on is the same one.
    repeats: bool,
    quad: &'a Quad,
}

fn known(draws: &[Draw]) -> Vec<Known<'_>> {
    let mut out = Vec::new();
    for d in draws {
        let mut h = DefaultHasher::new();
        (d.shading as u8, &d.image, d.repeat, d.guide_corner).hash(&mut h);
        let picture = h.finish();
        for quad in &d.quads {
            let mut h = DefaultHasher::new();
            picture.hash(&mut h);
            for v in quad {
                for t in v.uv {
                    ((t * 8192.0).round() as i32).hash(&mut h);
                }
            }
            out.push(Known {
                key: h.finish(),
                picture,
                glyph: d.shading == Shading::Font,
                runs: d.image == Some(Image::Pattern),
                repeats: d.repeat,
                quad,
            });
        }
    }
    out
}

fn moved(from: &Quad, to: &Quad) -> [f32; 2] {
    let mid = |q: &Quad, c: usize| q.iter().map(|v| v.pos[c]).sum::<f32>() / 4.0;
    [mid(to, 0) - mid(from, 0), mid(to, 1) - mid(from, 1)]
}

/// The part of the picture a quad shows: its left, top, right and bottom.
fn part(q: &Quad) -> [f32; 4] {
    let of = |c: usize, f: fn(f32, f32) -> f32| q.iter().map(|v| v.uv[c]).reduce(f).unwrap_or(0.0);
    [of(0, f32::min), of(1, f32::min), of(0, f32::max), of(1, f32::max)]
}

/// Whether two quads show the same thing cut off differently (at the screen's side, by a window's edge): of the part
/// of the picture one direction is the same, of the other one side.
fn cut(a: &Quad, b: &Quad) -> bool {
    let (a, b) = (part(a), part(b));
    let same = |k: usize| (a[k] - b[k]).abs() < 1.0 / 8192.0;
    let has_size = |p: [f32; 4]| p[2] > p[0] && p[3] > p[1];
    has_size(a) && has_size(b) && [0, 1, 2, 3].into_iter().filter(|&k| same(k)).count() == 3
}

/// Where a quad of the running pattern starts so that the pattern moves on by what it moved in the step (the short way
/// round its repeats), none when it is another line's.
fn ran(a: &Known<'_>, b: &Known<'_>) -> Option<Quad> {
    let mut from = *a.quad;
    for c in 0..2 {
        let on: [f32; 4] = std::array::from_fn(|k| b.quad[k].uv[c] - a.quad[k].uv[c]);
        // (All corners move on alike, or the line grew.)
        let turns = if a.repeats { on[0].round() } else { 0.0 };
        if on.iter().any(|d| (d - turns).abs() > RUN) {
            return None;
        }
        from.iter_mut().for_each(|v| v.uv[c] += turns);
    }
    Some(from)
}

/// Where each new quad comes from: the same one of the old list (both lists in order), unless it is too far off, or a
/// glyph that does not move with the ones beside it; between those, one that is only cut off elsewhere, or whose
/// pattern ran on.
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
    let mut out: Vec<Option<Quad>> = (0..b.len())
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
        .collect();
    // The quads of the new list no old one is the same as, against the old ones left over at that place in the order.
    let mut i = 0;
    let mut before = 0;
    while i < b.len() {
        if let Some(j) = pairs[i] {
            before = j + 1;
            i += 1;
            continue;
        }
        let end = (i..b.len()).find(|&k| pairs[k].is_some()).unwrap_or(b.len());
        let last = if end < b.len() { pairs[end].unwrap_or(a.len()) } else { a.len() };
        let mut j = before;
        for k in i..end {
            let from = (j..last.min(j + LOOKED_AT)).find_map(|n| {
                let (o, w) = (&a[n], &b[k]);
                if o.picture != w.picture {
                    return None;
                }
                let m = moved(o.quad, w.quad);
                if m[0].abs().max(m[1].abs()) > FURTHEST {
                    return None;
                }
                let from = if w.runs { ran(o, w) } else { cut(o.quad, w.quad).then_some(*o.quad) };
                from.map(|q| (n, q))
            });
            if let Some((n, q)) = from {
                (out[k], j) = (Some(q), n + 1);
            }
        }
        i = end;
    }
    // A glyph of a row that comes in sideways goes with the ones beside it: it has only now come into view, or was
    // taken for one of another row. (Not up or down: there a window's edge cuts it.)
    let beside: Vec<Option<Quad>> = (0..b.len())
        .map(|i| {
            if out[i].is_some() || !b[i].glyph {
                return None;
            }
            let near = (i.saturating_sub(BESIDE)..(i + BESIDE + 1).min(b.len())).filter(|&k| b[k].glyph);
            let on = near.filter_map(|k| out[k].map(|f| (k, moved(&f, b[k].quad)))).find(|&(k, m)| {
                let (p, q) = (b[i].quad[0].pos, b[k].quad[0].pos);
                m[1].abs() < 0.01
                    && m[0].abs() > TOGETHER
                    && (p[1] - q[1]).abs() < 12.0
                    && (p[0] - q[0]).abs() < 60.0
            })?;
            let mut from = *b[i].quad;
            from.iter_mut().for_each(|v| v.pos[0] -= on.1[0]);
            Some(from)
        })
        .collect();
    for (o, f) in out.iter_mut().zip(beside) {
        *o = o.or(f);
    }
    out
}

/// The longest run of quads both lists have in the same order: for each new one, its place in the old list. (Myers'
/// way: the time goes with how much differs; past [`DIFFERENT`] quads they are two screens, and nothing is paired
/// between the lists' same start and end.)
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
    if a.is_empty() || b.is_empty() {
        return out;
    }
    let (n, m) = (a.len() as i32, b.len() as i32);
    let most = (n + m).min(DIFFERENT);
    let at = |k: i32| (k + most + 1) as usize;
    // The furthest place in the old list on each diagonal, and those of every round (to go back by).
    let mut v = vec![0i32; (2 * most + 3) as usize];
    let mut rounds: Vec<Vec<i32>> = Vec::new();
    let mut met = None;
    'rounds: for d in 0..=most {
        rounds.push(v[at(-d - 1)..=at(d + 1)].to_vec());
        for k in (-d..=d).step_by(2) {
            let down = k == -d || k != d && v[at(k - 1)] < v[at(k + 1)];
            let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            while x < n && x - k < m && x >= 0 && x - k >= 0 && a[x as usize].key == b[(x - k) as usize].key {
                x += 1;
            }
            v[at(k)] = x;
            if x >= n && x - k >= m {
                met = Some(d);
                break 'rounds;
            }
        }
    }
    let Some(d) = met else { return out };
    let (mut x, mut y) = (n, m);
    for d in (0..=d).rev() {
        let round = &rounds[d as usize];
        let of = |k: i32| round[(k + d + 1) as usize];
        let k = x - y;
        let down = k == -d || k != d && of(k - 1) < of(k + 1);
        let (px, py) = if d == 0 {
            (0, 0)
        } else if down {
            (of(k + 1), of(k + 1) - (k + 1))
        } else {
            (of(k - 1), of(k - 1) - (k - 1))
        };
        while x > px && y > py && x > 0 && y > 0 && a[x as usize - 1].key == b[y as usize - 1].key {
            (x, y) = (x - 1, y - 1);
            out[head + y as usize] = Some(head + x as usize);
        }
        (x, y) = (px, py);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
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

    /// Two lists put in order: as many pairs as the plain way finds (a table of both), all of the same quads and in order.
    #[test]
    fn the_lists_are_paired_as_far_as_they_go() {
        let mut seed = 7u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        for round in 0..300 {
            let kinds = 2 + round % 9;
            let mut one = |n: u32| -> Vec<(f32, f32, f32)> {
                (0..next(n)).map(|_| (0.0, 0.0, next(kinds) as f32 * 0.1)).collect()
            };
            let (old, new) = (one(40), one(40));
            let (old, new) =
                (list(Shading::Textured, Image::Icon, &old), list(Shading::Textured, Image::Icon, &new));
            let (a, b) = (known(&old.draws), known(&new.draws));
            let mut table = vec![vec![0usize; b.len() + 1]; a.len() + 1];
            for i in 0..a.len() {
                for j in 0..b.len() {
                    table[i + 1][j + 1] = if a[i].key == b[j].key {
                        table[i][j] + 1
                    } else {
                        table[i][j + 1].max(table[i + 1][j])
                    };
                }
            }
            let pairs = in_order(&a, &b);
            let found: Vec<(usize, usize)> =
                pairs.iter().enumerate().filter_map(|(j, i)| i.map(|i| (i, j))).collect();
            assert!(found.windows(2).all(|w| w[0].0 < w[1].0), "round {round}: out of order");
            assert!(found.iter().all(|&(i, j)| a[i].key == b[j].key), "round {round}: another quad");
            assert_eq!(found.len(), table[a.len()][b.len()], "round {round}");
        }
    }

    #[test]
    fn a_long_list_with_changes_at_both_ends_still_moves() {
        let row = |at: f32| (0..900).map(move |i| (at, i as f32, 0.001 * i as f32));
        let old: Vec<_> = [(0.0, 0.0, 3.0)].into_iter().chain(row(0.0)).chain([(0.0, 0.0, 4.0)]).collect();
        let new: Vec<_> = [(0.0, 0.0, 5.0)].into_iter().chain(row(30.0)).chain([(0.0, 0.0, 6.0)]).collect();
        let (old, new) =
            (list(Shading::Textured, Image::Icon, &old), list(Shading::Textured, Image::Icon, &new));
        let from = starts(&old.draws, &new.draws);
        assert!(from[0].is_none() && from[901].is_none());
        assert!(from[1..901].iter().all(|f| f.is_some_and(|q| q[0].pos[0] == 0.0)));
    }

    #[test]
    fn a_bar_comes_in_past_the_edge_and_the_pattern_runs_on() {
        let bar = |x0: f32, x1: f32, u0: f32, u1: f32| -> Quad {
            [(x0, 0.0, u0, 0.1), (x1, 0.0, u1, 0.1), (x0, 9.0, u0, 0.2), (x1, 9.0, u1, 0.2)]
                .map(|(x, y, u, v)| Vertex { pos: [x, y], uv: [u, v], color: [1.0; 4] })
        };
        let one = |image: Image, repeat: bool, q: Quad| {
            vec![Draw {
                shading: Shading::Textured,
                image: Some(image),
                quads: vec![q],
                repeat,
                guide_corner: None,
            }]
        };
        // The left of it is still past the screen's side: it goes in, not to its place at once.
        let (a, b) = (bar(-960.0, -900.0, 0.4, 0.5), bar(-960.0, -840.0, 0.3, 0.5));
        let from = starts(&one(Image::MenuFrame, true, a), &one(Image::MenuFrame, true, b));
        assert_eq!(from, [Some(a)]);
        // Another piece of the same sheet is another picture.
        let c = bar(-960.0, -840.0, 0.6, 0.7);
        assert_eq!(starts(&one(Image::MenuFrame, true, a), &one(Image::MenuFrame, true, c)), [None]);
        // The pattern goes on over the end of its picture.
        let (a, b) = (bar(0.0, 50.0, 0.98, 1.4), bar(0.0, 50.0, 0.01, 0.43));
        let from = starts(&one(Image::Pattern, true, a), &one(Image::Pattern, true, b));
        let start = from[0].unwrap();
        assert!((start[0].uv[0] + 0.02).abs() < 1e-5 && (start[1].uv[0] - 0.4).abs() < 1e-5);
    }

    #[test]
    fn a_glyph_that_comes_into_view_slides_with_its_row() {
        let old = list(Shading::Font, FONT, &[(0.0, 0.0, 0.1), (10.0, 0.0, 0.2)]);
        let new = list(Shading::Font, FONT, &[(30.0, 0.0, 0.3), (40.0, 0.0, 0.1), (50.0, 0.0, 0.2)]);
        let from = starts(&old.draws, &new.draws);
        assert_eq!(from[0].map(|q| q[0].pos[0]), Some(-10.0));
        // A list that scrolls up: the new row stands at once.
        let new = list(Shading::Font, FONT, &[(0.0, 40.0, 0.1), (10.0, 40.0, 0.2), (20.0, 40.0, 0.3)]);
        assert_eq!(starts(&old.draws, &new.draws)[2], None);
    }
}
