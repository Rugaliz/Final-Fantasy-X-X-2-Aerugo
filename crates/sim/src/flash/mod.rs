//! The remaster's Iggy (Flash) screens: a movie of the game data ([`aerugo_formats::swf`]) as a display tree the
//! screens' hand-ported ActionScript drives, and its drawing onto the 2D layer. Positions are the movie's twips;
//! its 1280 × 720 stage covers the HD screen.

pub mod saveload;

use std::sync::Arc;

use aerugo_formats::swf::{Character, ColorTransform, DisplayOp, Fill, Matrix, Swf};

use crate::ui2d::{Canvas, Corner, Image, hd_to_ps2_x, hd_to_ps2_y};

/// Children a script adds sit above the timeline's (Flash's dynamic depths).
pub const DYNAMIC_DEPTH: i32 = 0x10000;

/// A movie and its bitmaps' sizes.
#[derive(Debug)]
pub struct Movie {
    pub path: String,
    pub swf: Swf,
    sizes: std::collections::HashMap<u16, (u32, u32)>,
}

impl Movie {
    pub fn new(path: &str, swf: Swf) -> Arc<Movie> {
        let sizes = swf
            .characters
            .iter()
            .filter_map(|(&id, c)| match c {
                Character::Bitmap(b) => bitmap_size(b).map(|s| (id, s)),
                _ => None,
            })
            .collect();
        Arc::new(Movie { path: path.to_owned(), swf, sizes })
    }

    /// A class's character (the library's linkage names).
    pub fn class(&self, name: &str) -> Option<u16> {
        self.swf.class(name)
    }
}

/// A bitmap's size from its header (a JPEG's from its frame marker).
fn bitmap_size(b: &aerugo_formats::swf::BitmapData) -> Option<(u32, u32)> {
    use aerugo_formats::swf::BitmapData;
    match b {
        BitmapData::Lossless { width, height, .. } => Some((u32::from(*width), u32::from(*height))),
        BitmapData::Jpeg { data, .. } => {
            let mut i = 2;
            while i + 9 < data.len() {
                if data[i] != 0xff {
                    i += 1;
                    continue;
                }
                let marker = data[i + 1];
                let len = usize::from(data[i + 2]) << 8 | usize::from(data[i + 3]);
                if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                    let h = u32::from(data[i + 5]) << 8 | u32::from(data[i + 6]);
                    let w = u32::from(data[i + 7]) << 8 | u32::from(data[i + 8]);
                    return Some((w, h));
                }
                if marker == 0xd8 || marker == 0xd9 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                    i += 2;
                } else {
                    i += 2 + len;
                }
            }
            None
        }
    }
}

/// A frame script (each class's addFrameScript, ported): stop, go to a label and play, play a child from its
/// start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameAction {
    Stop,
    GotoPlay(String),
    ChildPlay(String),
}

/// A display object: a character placed (or a script's empty container), its children by depth.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub character: Option<u16>,
    pub name: String,
    pub depth: i32,
    pub matrix: Matrix,
    pub color: ColorTransform,
    pub visible: bool,
    /// The depth up to which this object masks the ones above it (0 none).
    pub clip_depth: i32,
    pub children: Vec<Node>,
    /// A sprite's frame (from 0) and whether it plays.
    pub frame: usize,
    pub playing: bool,
    /// The frame scripts by frame (from 0).
    pub actions: Vec<(usize, FrameAction)>,
    /// The sibling (by name) masking this object (`mask = …`); this object masks its parent's other child.
    pub mask: Option<String>,
    pub is_mask: bool,
}

impl Node {
    /// An empty container (a script's `new MovieClip()`).
    pub fn empty(name: &str) -> Node {
        Node {
            character: None,
            name: name.to_owned(),
            depth: 0,
            matrix: Matrix::IDENTITY,
            color: ColorTransform::IDENTITY,
            visible: true,
            clip_depth: 0,
            children: Vec::new(),
            frame: 0,
            playing: false,
            actions: Vec::new(),
            mask: None,
            is_mask: false,
        }
    }

    /// An instance of character `id` at its first frame (a sprite plays on from it).
    pub fn new(movie: &Movie, id: u16) -> Node {
        let mut n = Node::empty("");
        n.character = Some(id);
        n.playing = movie.swf.sprite(id).is_some_and(|t| t.frames.len() > 1);
        n.build(movie, 0);
        n
    }

    /// An instance of a library class.
    pub fn of_class(movie: &Movie, class: &str) -> Option<Node> {
        Some(Node::new(movie, movie.class(class)?))
    }

    /// The display list at `frame` from the timeline's start (the script's children kept).
    fn build(&mut self, movie: &Movie, frame: usize) {
        let Some(t) = self.character.and_then(|id| movie.swf.sprite(id)) else { return };
        let dynamic: Vec<Node> = self.children.drain(..).filter(|c| c.depth >= DYNAMIC_DEPTH).collect();
        for f in t.frames.iter().take(frame + 1) {
            for op in f {
                self.apply(movie, op);
            }
        }
        self.children.extend(dynamic);
        self.children.sort_by_key(|c| c.depth);
        self.frame = frame.min(t.frames.len().saturating_sub(1));
    }

    fn apply(&mut self, movie: &Movie, op: &DisplayOp) {
        match op {
            DisplayOp::Remove(depth) => self.children.retain(|c| c.depth != i32::from(*depth)),
            DisplayOp::Place(p) => {
                let depth = i32::from(p.depth);
                let at = self.children.iter().position(|c| c.depth == depth);
                let replace = p.character.is_some() && (!p.is_move || at.is_none());
                let node = match (at, replace) {
                    (Some(k), false) => &mut self.children[k],
                    _ => {
                        let mut n = Node::new(movie, p.character.unwrap_or(0));
                        n.depth = depth;
                        if let Some(k) = at {
                            // (A move with a new character keeps the old one's place and colour.)
                            if p.is_move {
                                n.matrix = self.children[k].matrix;
                                n.color = self.children[k].color;
                                n.name = self.children[k].name.clone();
                            }
                            self.children[k] = n;
                            &mut self.children[k]
                        } else {
                            self.children.push(n);
                            self.children.sort_by_key(|c| c.depth);
                            let k = self.children.iter().position(|c| c.depth == depth).unwrap_or(0);
                            &mut self.children[k]
                        }
                    }
                };
                if let Some(m) = p.matrix {
                    node.matrix = m;
                }
                if let Some(c) = p.color {
                    node.color = c;
                }
                if let Some(name) = &p.name {
                    node.name.clone_from(name);
                }
                if let Some(d) = p.clip_depth {
                    node.clip_depth = i32::from(d);
                }
                if let Some(v) = p.visible {
                    node.visible = v;
                }
            }
        }
    }

    /// gotoAndPlay / gotoAndStop by frame (from 0); the frame's scripts run.
    pub fn goto(&mut self, movie: &Movie, frame: usize, play: bool) {
        self.build(movie, frame);
        self.playing = play;
        self.run_actions(movie, 0);
    }

    /// The scripts of the frame entered (a goto they make runs the new frame's in turn, a few deep at most).
    fn run_actions(&mut self, movie: &Movie, deep: u8) {
        let here: Vec<FrameAction> =
            self.actions.iter().filter(|(f, _)| *f == self.frame).map(|(_, a)| a.clone()).collect();
        for a in here {
            match a {
                FrameAction::Stop => self.playing = false,
                FrameAction::GotoPlay(label) if deep < 4 => {
                    if let Some(f) =
                        self.character.and_then(|id| movie.swf.sprite(id)).and_then(|t| t.label(&label))
                    {
                        self.build(movie, f);
                        self.playing = true;
                        self.run_actions(movie, deep + 1);
                    }
                }
                FrameAction::GotoPlay(_) => {}
                FrameAction::ChildPlay(name) => {
                    if let Some(c) = self.child_mut(&name) {
                        c.goto(movie, 0, true);
                    }
                }
            }
        }
    }

    /// gotoAndPlay / gotoAndStop by label; false when the label is not there.
    pub fn goto_label(&mut self, movie: &Movie, label: &str, play: bool) -> bool {
        let Some(f) = self.character.and_then(|id| movie.swf.sprite(id)).and_then(|t| t.label(label)) else {
            return false;
        };
        self.goto(movie, f, play);
        true
    }

    /// A frame of the movie: each playing clip to its next frame (back to the first after the last), then its
    /// children.
    pub fn advance(&mut self, movie: &Movie) {
        if self.playing
            && let Some(t) = self.character.and_then(|id| movie.swf.sprite(id))
        {
            let next = self.frame + 1;
            if next >= t.frames.len() {
                self.build(movie, 0);
            } else {
                for op in &t.frames[next] {
                    self.apply(movie, op);
                }
                self.frame = next;
            }
            self.run_actions(movie, 0);
        }
        for c in &mut self.children {
            c.advance(movie);
        }
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.children.iter_mut().find(|c| c.name == name)
    }

    /// A descendant by its names ("a.b.c").
    pub fn path_mut(&mut self, path: &str) -> Option<&mut Node> {
        let mut n = self;
        for part in path.split('.') {
            n = n.child_mut(part)?;
        }
        Some(n)
    }

    pub fn path(&self, path: &str) -> Option<&Node> {
        let mut n = self;
        for part in path.split('.') {
            n = n.child(part)?;
        }
        Some(n)
    }

    /// A script's child on top (addChild), at the next dynamic depth.
    pub fn add_child(&mut self, mut c: Node) {
        c.depth = self.children.iter().map(|c| c.depth + 1).max().unwrap_or(0).max(DYNAMIC_DEPTH);
        self.children.push(c);
    }

    /// The bounds of this object's content in its own space (twips): x0, y0, x1, y1; none when empty.
    pub fn bounds(&self, movie: &Movie) -> Option<[f32; 4]> {
        let mut b: Option<[f32; 4]> = None;
        let mut add = |p: [f32; 2]| {
            b = Some(match b {
                None => [p[0], p[1], p[0], p[1]],
                Some(r) => [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])],
            });
        };
        if let Some(Character::Shape(s)) = self.character.and_then(|id| movie.swf.characters.get(&id)) {
            let r = s.bounds;
            add([r.x_min as f32, r.y_min as f32]);
            add([r.x_max as f32, r.y_max as f32]);
        }
        // (Flash counts hidden children in the bounds too; a script's mask is not counted.)
        for c in self.children.iter().filter(|c| !c.is_mask) {
            if let Some([x0, y0, x1, y1]) = c.bounds(movie) {
                for p in [[x0, y0], [x1, y0], [x0, y1], [x1, y1]] {
                    add(c.matrix.apply(p));
                }
            }
        }
        b
    }

    /// Flash's `width` in pixels (the bounds through this object's own matrix).
    pub fn width(&self, movie: &Movie) -> f32 {
        self.bounds(movie).map_or(0.0, |[x0, _, x1, _]| (x1 - x0) * self.matrix.a.abs() / 20.0)
    }

    pub fn height(&self, movie: &Movie) -> f32 {
        self.bounds(movie).map_or(0.0, |[_, y0, _, y1]| (y1 - y0) * self.matrix.d.abs() / 20.0)
    }

    /// Setting `width` (pixels): the x scale so the bounds take it.
    pub fn set_width(&mut self, movie: &Movie, w: f32) {
        if let Some([x0, _, x1, _]) = self.bounds(movie)
            && x1 > x0
        {
            self.matrix.a = w * 20.0 / (x1 - x0);
        }
    }

    pub fn set_height(&mut self, movie: &Movie, h: f32) {
        if let Some([_, y0, _, y1]) = self.bounds(movie)
            && y1 > y0
        {
            self.matrix.d = h * 20.0 / (y1 - y0);
        }
    }

    /// x and y in pixels.
    pub fn x(&self) -> f32 {
        self.matrix.tx / 20.0
    }
    pub fn y(&self) -> f32 {
        self.matrix.ty / 20.0
    }
    pub fn set_x(&mut self, x: f32) {
        self.matrix.tx = x * 20.0;
    }
    pub fn set_y(&mut self, y: f32) {
        self.matrix.ty = y * 20.0;
    }
    /// scaleX / scaleY (no rotation on these screens).
    pub fn set_scale(&mut self, sx: f32, sy: f32) {
        self.matrix.a = sx;
        self.matrix.d = sy;
    }
    pub fn set_alpha(&mut self, a: f32) {
        self.color.mult[3] = a;
    }

    /// Draw this object and its children: `m` and `c` the parent's matrix (twips to stage twips) and colour.
    pub fn draw(&self, movie: &Movie, canvas: &mut Canvas, m: &Matrix, c: &ColorTransform) {
        if !self.visible {
            return;
        }
        let m = m.then(&self.matrix);
        let c = c.then(&self.color);
        if let Some(Character::Shape(s)) = self.character.and_then(|id| movie.swf.characters.get(&id)) {
            for p in &s.polygons {
                draw_polygon(movie, canvas, &m, &c, s.fills.get(p.fill), &p.points);
            }
        }
        // Masks: an object with a clip depth limits those above it up to that depth to its bounds; a script's mask
        // its one object.
        let mut clip: Option<(i32, [f32; 4])> = None;
        for child in &self.children {
            if child.is_mask {
                continue;
            }
            if let Some(mask) = child.mask.as_deref().and_then(|n| self.child(n)) {
                if let Some(r) = screen_rect(movie, &m.then(&mask.matrix), mask) {
                    canvas.finish();
                    canvas.set_scissor_corners(r[0], r[1], r[2], r[3]);
                    child.draw(movie, canvas, &m, &c);
                    canvas.finish();
                    canvas.set_window_scissor();
                }
                continue;
            }
            if let Some((until, _)) = clip
                && child.depth > until
            {
                canvas.finish();
                canvas.set_window_scissor();
                clip = None;
            }
            if child.clip_depth > 0 {
                if let Some(r) = screen_rect(movie, &m.then(&child.matrix), child) {
                    canvas.finish();
                    canvas.set_scissor_corners(r[0], r[1], r[2], r[3]);
                    clip = Some((child.clip_depth, r));
                }
                continue;
            }
            child.draw(movie, canvas, &m, &c);
        }
        if clip.is_some() {
            canvas.finish();
            canvas.set_window_scissor();
        }
    }
}

/// An object's bounds through `m` on the 2D layer (x0, y0, x1, y1).
fn screen_rect(movie: &Movie, m: &Matrix, n: &Node) -> Option<[f32; 4]> {
    let [x0, y0, x1, y1] = n.bounds(movie)?;
    let pts = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|p| stage_to_ps2(m.apply(p)));
    let (xs, ys) = (pts.map(|p| p[0]), pts.map(|p| p[1]));
    Some([
        xs.iter().copied().fold(f32::MAX, f32::min),
        ys.iter().copied().fold(f32::MAX, f32::min),
        xs.iter().copied().fold(f32::MIN, f32::max),
        ys.iter().copied().fold(f32::MIN, f32::max),
    ])
}

/// Stage twips to the 2D layer's units (the 1280 × 720 stage over the 1920 × 1080 screen).
fn stage_to_ps2([x, y]: [f32; 2]) -> [f32; 2] {
    [hd_to_ps2_x(x / 20.0 * 1.5), hd_to_ps2_y(y / 20.0 * 1.5)]
}

/// A colour through a transform as the 2D layer takes it (0x80 full).
fn shaded(c: &ColorTransform, rgba: [u8; 4]) -> [u8; 4] {
    let mut out = [0u8; 4];
    for k in 0..4 {
        let v = (f32::from(rgba[k]) * c.mult[k] + c.add[k]).clamp(0.0, 255.0);
        out[k] = (v * 128.0 / 255.0).round() as u8;
    }
    out
}

/// A gradient's colour at ratio `t` (0–255) between its stops.
fn gradient_at(stops: &[(u8, [u8; 4])], t: f32) -> [u8; 4] {
    let Some(first) = stops.first() else { return [0; 4] };
    if t <= f32::from(first.0) {
        return first.1;
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= f32::from(b.0) {
            let k = (t - f32::from(a.0)) / f32::from(b.0.saturating_sub(a.0)).max(1.0);
            return std::array::from_fn(|i| {
                (f32::from(a.1[i]) + (f32::from(b.1[i]) - f32::from(a.1[i])) * k).round() as u8
            });
        }
    }
    stops.last().map_or([0; 4], |s| s.1)
}

fn draw_polygon(
    movie: &Movie,
    canvas: &mut Canvas,
    m: &Matrix,
    c: &ColorTransform,
    fill: Option<&Fill>,
    pts: &[[f32; 2]],
) {
    if pts.len() < 3 {
        return;
    }
    type Colour<'a> = Box<dyn Fn([f32; 2]) -> [u8; 4] + 'a>;
    type Uv = Box<dyn Fn([f32; 2]) -> [f32; 2]>;
    let (image, uv_of, colour): (Option<Image>, Uv, Colour) = match fill {
        Some(Fill::Bitmap { id, matrix, .. }) => {
            let Some(&(w, h)) = movie.sizes.get(id) else { return };
            let Some(inv) = matrix.inverse() else { return };
            let (w, h) = (w as f32, h as f32);
            (
                Some(Image::Movie { path: movie.path.clone(), bitmap: *id }),
                // (The bitmaps go up top row first; the layer flips v for the game's bottom-up textures.)
                Box::new(move |p| {
                    let q = inv.apply(p);
                    [q[0] / w, 1.0 - q[1] / h]
                }),
                Box::new(|_| shaded(c, [0xff; 4])),
            )
        }
        Some(Fill::Solid(rgba)) => (None, Box::new(|_| [0.0, 0.0]), Box::new(|_| shaded(c, *rgba))),
        // A linear gradient: each corner its colour at its place along the gradient's square (−16384 to 16384 twips
        // through the gradient's matrix), the stops by ratio.
        Some(Fill::Gradient { kind: 0x10, matrix, stops }) => {
            let Some(inv) = matrix.inverse() else { return };
            (
                None,
                Box::new(|_| [0.0, 0.0]),
                Box::new(move |p| {
                    let t = ((inv.apply(p)[0] + 16384.0) / 32768.0 * 255.0).clamp(0.0, 255.0);
                    shaded(c, gradient_at(stops, t))
                }),
            )
        }
        Some(Fill::Gradient { kind, .. }) => {
            log::error!("GAP: Flash gradient fill {kind:#x} (not linear) is not drawn");
            return;
        }
        None => return,
    };
    let corner = |p: [f32; 2]| {
        let [x, y] = stage_to_ps2(m.apply(p));
        let [u, v] = uv_of(p);
        Corner { x, y, u, v, rgba: colour(p) }
    };
    // An upright rectangle on the screen (nearly every shape) goes through the clipping quad: its top-left and
    // bottom-right corners, its colours across or down.
    if pts.len() == 4 {
        let cs = [corner(pts[0]), corner(pts[1]), corner(pts[2]), corner(pts[3])];
        let xs: Vec<f32> = cs.iter().map(|c| c.x).collect();
        let ys: Vec<f32> = cs.iter().map(|c| c.y).collect();
        let on = |v: f32, a: f32, b: f32| (v - a).abs() < 1e-3 || (v - b).abs() < 1e-3;
        let (x0, x1) =
            (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
        let (y0, y1) =
            (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max));
        if cs.iter().all(|c| on(c.x, x0, x1) && on(c.y, y0, y1)) && x1 > x0 && y1 > y0 {
            let near = |x: f32, y: f32| *cs.iter().find(|c| on(c.x, x, x) && on(c.y, y, y)).unwrap_or(&cs[0]);
            let (tl, br, tr) = (near(x0, y0), near(x1, y1), near(x1, y0));
            let fill = if tl.rgba != tr.rgba { crate::ui2d::Fill::Columns } else { crate::ui2d::Fill::Rows };
            canvas.quad(tl, br, image, fill);
            return;
        }
    }
    // A fan of quads (the last corner doubled for a triangle).
    let mut k = 1;
    while k + 1 < pts.len() {
        let d = if k + 2 < pts.len() { pts[k + 2] } else { pts[k + 1] };
        canvas.quad_corners([corner(pts[0]), corner(pts[k]), corner(pts[k + 1]), corner(d)], image.clone());
        k += 2;
    }
}
