//! The remaster's Iggy (Flash) screens: a movie of the game data ([`aerugo_formats::swf`]) as a display tree the
//! screens' hand-ported ActionScript drives, and its drawing onto the 2D layer. Positions are the movie's twips;
//! its stage (1280 × 720 for the menus, 1920 × 1080 for the opening) covers the HD screen.

pub mod autosave;
pub mod escmenu;
pub mod features;
mod filters;
pub mod list;
pub mod opening;
pub mod pause;
pub mod saveload;
pub mod text;
pub mod text_field;

use std::sync::Arc;

use aerugo_formats::swf::{Character, ColorTransform, DisplayOp, Fill, Filter, Matrix, Pixels, Swf};

use crate::ui2d::{Canvas, Corner, Image, hd_to_ps2_x, hd_to_ps2_y};

/// Children a script adds sit above the timeline's (Flash's dynamic depths).
pub const DYNAMIC_DEPTH: i32 = 0x10000;

/// A game text's "@el@" marks as line breaks, as the screens' text calls convert them before handing the
/// text to the movie (6e9700; the plain pop-up and the opening's notice do, the two-button pop-up does not).
pub fn line_breaks(text: &str) -> String {
    text.replace("@el@", "\n")
}

/// A movie and its bitmaps' sizes.
#[derive(Debug)]
pub struct Movie {
    pub path: String,
    pub swf: Swf,
    sizes: std::collections::HashMap<u16, (u32, u32)>,
    /// The library's linkage names by character.
    class_names: std::collections::HashMap<u16, String>,
    /// Bitmaps decoded when a filter needs their alpha.
    bitmaps: std::sync::Mutex<std::collections::HashMap<u16, Option<Arc<Pixels>>>>,
    /// The pieces its shapes' fills are drawn in ([`fill_pieces`]), by character, fill and the size of a curved fill's.
    pieces: std::sync::Mutex<std::collections::HashMap<(u16, usize, u32), Arc<Vec<Piece>>>>,
    /// The part of the screen's width its stage is drawn over (1: the whole).
    screen_share: f32,
}

impl Movie {
    /// A movie whose stage covers the screen.
    pub fn new(path: &str, swf: Swf) -> Arc<Movie> {
        Movie::placed(path, swf, 1.0)
    }

    /// A movie whose stage is drawn over a part of the screen's width.
    pub fn placed(path: &str, swf: Swf, screen_share: f32) -> Arc<Movie> {
        let sizes = swf
            .characters
            .iter()
            .filter_map(|(&id, c)| match c {
                Character::Bitmap(b) => bitmap_size(b).map(|s| (id, s)),
                _ => None,
            })
            .collect();
        let class_names = swf.classes.iter().map(|(n, &id)| (id, n.clone())).collect();
        Arc::new(Movie {
            path: path.to_owned(),
            swf,
            sizes,
            class_names,
            bitmaps: Default::default(),
            pieces: Default::default(),
            screen_share,
        })
    }

    /// A bitmap's pixels (decoded once).
    pub fn bitmap(&self, id: u16) -> Option<Arc<Pixels>> {
        let mut b = self.bitmaps.lock().ok()?;
        b.entry(id).or_insert_with(|| self.swf.decode_bitmap(id).map(Arc::new)).clone()
    }

    /// A character's class (its linkage name), if the library names it.
    pub fn class_name(&self, id: u16) -> Option<&str> {
        self.class_names.get(&id).map(String::as_str)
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
    /// stop(); visible = false (a page's hide animation ending).
    StopHidden,
    GotoPlay(String),
    ChildPlay(String),
    /// mouseEnabled = on.
    MouseEnabled(bool),
}

/// The frame scripts of the screens' buttons' clips (escButtonMC / escButtonShortMC): each phase's run stops at its
/// end, the press runs into its down phase, the release back to up.
pub fn button_actions() -> Vec<(usize, FrameAction)> {
    vec![
        (4, FrameAction::Stop),
        (9, FrameAction::Stop),
        (14, FrameAction::GotoPlay("_Down".into())),
        (19, FrameAction::Stop),
        (24, FrameAction::GotoPlay("_Up".into())),
        (29, FrameAction::Stop),
        (34, FrameAction::Stop),
        (44, FrameAction::Stop),
        (49, FrameAction::GotoPlay("_SelectedUp".into())),
        (54, FrameAction::Stop),
        (59, FrameAction::Stop),
        (74, FrameAction::GotoPlay("_DisabledUp".into())),
    ]
}

/// components.Button's phase (Button.as PHASE_*: the second part of its clip's label).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Up,
    UpToDown,
    Down,
    DownToUp,
    Over,
}

/// components.Button's own variables, kept on its clip: its focus (_isFocus), its state (selected, disabled:
/// STATE_*) and phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonVars {
    pub focused: bool,
    pub selected: bool,
    pub disabled: bool,
    pub phase: Phase,
}

impl ButtonVars {
    /// "_" + getStateLabel + getPhaseLabel (a disabled selection shows "Over").
    pub fn label(self) -> String {
        let state = match (self.selected, self.disabled) {
            (_, true) => "Disabled",
            (true, false) => "Selected",
            (false, false) => "",
        };
        let phase = match self.phase {
            _ if self.selected && self.disabled => "Over",
            Phase::Up => "Up",
            Phase::UpToDown => "UpToDown",
            Phase::Down => "Down",
            Phase::DownToUp => "DownToUp",
            Phase::Over => "Over",
        };
        format!("_{state}{phase}")
    }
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
    /// A morph shape's place between its ends (0–65535).
    pub ratio: u16,
    /// The filters placed on it ([`filters`]).
    pub filters: Vec<Filter>,
    /// InteractiveObject.mouseEnabled and DisplayObjectContainer.mouseChildren (both on unless a script turns them
    /// off).
    pub mouse_enabled: bool,
    pub mouse_children: bool,
    /// A components.Button's variables (unused on other clips).
    pub button: ButtonVars,
    /// A text field's text a script set (none: its initial text).
    pub text: Option<String>,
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
            ratio: 0,
            filters: Vec::new(),
            mouse_enabled: true,
            mouse_children: true,
            button: ButtonVars::default(),
            text: None,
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
        self.build_timeline(movie, t, frame);
    }

    /// The movie's main timeline at `frame` (this node standing for the stage's root; what scripts did to the
    /// objects it keeps stays).
    pub fn goto_root(&mut self, movie: &Movie, frame: usize) {
        self.build_timeline(movie, &movie.swf.root, frame);
    }

    fn build_timeline(&mut self, movie: &Movie, t: &aerugo_formats::swf::Timeline, frame: usize) {
        let (dynamic, mut before): (Vec<Node>, Vec<Node>) =
            self.children.drain(..).partition(|c| c.depth >= DYNAMIC_DEPTH);
        for f in t.frames.iter().take(frame + 1) {
            for op in f {
                self.apply(movie, op);
            }
        }
        // An object the frame still has at its depth, of the same character, stays as it was (its own frame, its
        // children, what scripts did to it); only its placement is the frame's.
        for c in &mut self.children {
            if let Some(k) = before.iter().position(|b| b.depth == c.depth && b.character == c.character) {
                let mut kept = before.swap_remove(k);
                kept.matrix = c.matrix;
                kept.color = c.color;
                kept.name = std::mem::take(&mut c.name);
                kept.clip_depth = c.clip_depth;
                kept.visible = c.visible;
                kept.ratio = c.ratio;
                kept.filters = std::mem::take(&mut c.filters);
                *c = kept;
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
                let node = match (at, p.character) {
                    (Some(k), None) => &mut self.children[k],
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
                if let Some(r) = p.ratio {
                    node.ratio = r;
                }
                if let Some(f) = &p.filters {
                    node.filters.clone_from(f);
                }
            }
        }
    }

    /// The shape this object draws: its shape, or its morph shape at its ratio.
    fn shape<'a>(&self, movie: &'a Movie) -> Option<std::borrow::Cow<'a, aerugo_formats::swf::Shape>> {
        match movie.swf.characters.get(&self.character?)? {
            Character::Shape(s) => Some(std::borrow::Cow::Borrowed(s)),
            Character::MorphShape(m) => Some(std::borrow::Cow::Owned(m.at(self.ratio))),
            _ => None,
        }
    }

    /// Its character when that is a shape that never changes.
    fn plain_shape(&self, movie: &Movie) -> Option<u16> {
        self.character.filter(|c| matches!(movie.swf.characters.get(c), Some(Character::Shape(_))))
    }

    /// The movie's main timeline entering `frame` (this node standing for the stage's root): its places and
    /// removals.
    pub fn enter_root_frame(&mut self, movie: &Movie, frame: usize) {
        if let Some(ops) = movie.swf.root.frames.get(frame) {
            for op in ops {
                self.apply(movie, op);
            }
        }
        self.frame = frame;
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
                FrameAction::StopHidden => {
                    self.playing = false;
                    self.visible = false;
                }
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
                FrameAction::MouseEnabled(on) => self.mouse_enabled = on,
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

    /// A script's child under the others it added (addChildAt(c, 0) in a container the timeline leaves empty).
    pub fn add_child_under(&mut self, mut c: Node) {
        for k in &mut self.children {
            if k.depth >= DYNAMIC_DEPTH {
                k.depth += 1;
            }
        }
        c.depth = DYNAMIC_DEPTH;
        let at = self.children.iter().position(|k| k.depth >= DYNAMIC_DEPTH).unwrap_or(self.children.len());
        self.children.insert(at, c);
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
        if let Some(s) = self.shape(movie) {
            let r = s.bounds;
            add([r.x_min as f32, r.y_min as f32]);
            add([r.x_max as f32, r.y_max as f32]);
        }
        if let Some([x0, y0, x1, y1]) = text_field::bounds(movie, self) {
            add([x0, y0]);
            add([x1, y1]);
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
        // (A see-through object shows nothing, and nothing under it or through its filters can: their alpha is taken
        // times its own.)
        let own = c.then(&self.color);
        if own.mult[3] <= 0.0 && own.add[3] <= 0.0 {
            return;
        }
        let m = m.then(&self.matrix);
        if !self.filters.is_empty() && filters::draw_under(self, movie, canvas, &m, c) {
            return;
        }
        let c = own;
        text_field::draw(movie, self, canvas, &m, &c);
        if let Some(s) = self.shape(movie) {
            // Each fill with all its outlines (holes are outlines of the same fill), in the order of first use.
            let mut order: Vec<usize> = Vec::new();
            for p in &s.polygons {
                if !order.contains(&p.fill) {
                    order.push(p.fill);
                }
            }
            for fill in order {
                let outlines: Vec<&[[f32; 2]]> =
                    s.polygons.iter().filter(|p| p.fill == fill).map(|p| p.points.as_slice()).collect();
                // (A morph shape's outlines are others at every ratio.)
                let kept = self.plain_shape(movie).map(|id| (id, fill));
                draw_fill(movie, canvas, &m, &c, s.fills.get(fill), &outlines, kept);
            }
        }
        // Masks: an object with a clip depth limits those above it up to that depth to its bounds; a script's mask
        // its one object;
        // one inside another only narrows it.
        type Clip = Option<[f32; 4]>;
        let mut clip: Option<(i32, Clip)> = None;
        for child in &self.children {
            if child.is_mask {
                continue;
            }
            if let Some(mask) = child.mask.as_deref().and_then(|n| self.child(n)) {
                if let Some(r) = screen_rect(movie, &m.then(&mask.matrix), mask) {
                    canvas.finish();
                    let before = canvas.narrow_clip(r);
                    child.draw(movie, canvas, &m, &c);
                    canvas.finish();
                    canvas.set_clip(before);
                }
                continue;
            }
            if let Some((until, before)) = clip
                && child.depth > until
            {
                canvas.finish();
                canvas.set_clip(before);
                clip = None;
            }
            if child.clip_depth > 0 {
                if let Some(r) = screen_rect(movie, &m.then(&child.matrix), child) {
                    canvas.finish();
                    // (A second one before the first ends takes its place.)
                    if let Some((_, before)) = clip {
                        canvas.set_clip(before);
                    }
                    clip = Some((child.clip_depth, canvas.narrow_clip(r)));
                }
                continue;
            }
            child.draw(movie, canvas, &m, &c);
        }
        if let Some((_, before)) = clip {
            canvas.finish();
            canvas.set_clip(before);
        }
    }
}

/// A mouse pick: an object hit (its path), passed up to the parent, or nothing.
enum Pick {
    Hit(Vec<usize>),
    Propagate,
    Miss,
}

/// The mouse on a movie: Flash's hit tests.
impl Node {
    /// A descendant by its places among its parents' children (a path from [`Node::mouse_target`]).
    pub fn at(&self, path: &[usize]) -> Option<&Node> {
        let mut n = self;
        for &k in path {
            n = n.children.get(k)?;
        }
        Some(n)
    }

    pub fn at_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        let mut n = self;
        for &k in path {
            n = n.children.get_mut(k)?;
        }
        Some(n)
    }

    /// The matrix from the descendant at `path` to the stage (this node standing for the stage's root: its own
    /// matrix the first).
    pub fn stage_matrix(&self, path: &[usize]) -> Option<Matrix> {
        let mut m = self.matrix;
        let mut n = self;
        for &k in path {
            n = n.children.get(k)?;
            m = m.then(&n.matrix);
        }
        Some(m)
    }

    /// A stage point (twips) in the descendant's own space, in pixels (its mouseX / mouseY).
    pub fn local_mouse(&self, path: &[usize], p: [f32; 2]) -> Option<[f32; 2]> {
        let [x, y] = self.stage_matrix(path)?.inverse()?.apply(p);
        Some([x / 20.0, y / 20.0])
    }

    /// hitTestPoint(x, y) without the shape flag: whether the stage point (twips) is inside the descendant's
    /// bounds on the stage.
    pub fn hit_test_bounds(&self, movie: &Movie, path: &[usize], p: [f32; 2]) -> bool {
        let (Some(n), Some(m)) = (self.at(path), self.stage_matrix(path)) else { return false };
        let Some([x0, y0, x1, y1]) = n.bounds(movie) else { return false };
        let pts = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|q| m.apply(q));
        let (xs, ys) = (pts.map(|q| q[0]), pts.map(|q| q[1]));
        let min = |v: [f32; 4]| v.iter().copied().fold(f32::MAX, f32::min);
        let max = |v: [f32; 4]| v.iter().copied().fold(f32::MIN, f32::max);
        p[0] >= min(xs) && p[0] <= max(xs) && p[1] >= min(ys) && p[1] <= max(ys)
    }

    /// The object a mouse event goes to at stage point `p` (twips), this node standing for the stage's root: its
    /// path of child places, none when nothing takes it (Flash's AVM2 mouse pick, as Ruffle has it).
    pub fn mouse_target(&self, movie: &Movie, p: [f32; 2]) -> Option<Vec<usize>> {
        match self.pick(movie, &Matrix::IDENTITY, p) {
            Pick::Hit(path) => Some(path),
            _ => None,
        }
    }

    /// A sprite or a script's container (Flash's InteractiveObjects the screens draw).
    fn interactive(&self, movie: &Movie) -> bool {
        match self.character {
            None => true,
            Some(id) => movie.swf.sprite(id).is_some(),
        }
    }

    /// This object taking a hit itself: when its mouseEnabled is on, else passed to its parent.
    fn own_pick(&self) -> Pick {
        if self.mouse_enabled { Pick::Hit(Vec::new()) } else { Pick::Propagate }
    }

    /// A child's pick seen from this object (combine_with_parent): a hit stays the child's while this object's
    /// mouseChildren is on, else it is this object's; a pick passed up is this object's.
    fn combine(&self, k: usize, child: Pick) -> Pick {
        match child {
            Pick::Hit(mut path) if self.mouse_children => {
                path.insert(0, k);
                Pick::Hit(path)
            }
            Pick::Hit(_) | Pick::Propagate => self.own_pick(),
            Pick::Miss => Pick::Miss,
        }
    }

    /// The mouse pick under this node (`m` the parent's matrix): hidden objects and masks miss; the interactive
    /// children from the top, then the shapes; a hit ends it, a pick passed up is kept while the ones below are
    /// tried; then the object's own drawing.
    fn pick(&self, movie: &Movie, m: &Matrix, p: [f32; 2]) -> Pick {
        if !self.visible || self.is_mask || self.clip_depth > 0 {
            return Pick::Miss;
        }
        let m = m.then(&self.matrix);
        let masked_out = |c: &Node| {
            self.children
                .iter()
                .find(|o| o.clip_depth > 0 && o.depth < c.depth && c.depth <= o.clip_depth)
                .or_else(|| c.mask.as_deref().and_then(|n| self.child(n)))
                .is_some_and(|o| !o.covers(movie, &m, p))
        };
        let mut passed = false;
        for (k, c) in self.children.iter().enumerate().rev() {
            if !c.interactive(movie) || masked_out(c) {
                continue;
            }
            match c.pick(movie, &m, p) {
                hit @ Pick::Hit(_) => return self.combine(k, hit),
                Pick::Propagate => passed = true,
                Pick::Miss => {}
            }
        }
        for c in self.children.iter().rev() {
            if c.interactive(movie) || !c.visible || c.is_mask || c.clip_depth > 0 || masked_out(c) {
                continue;
            }
            if c.covers(movie, &m, p) {
                match self.own_pick() {
                    hit @ Pick::Hit(_) => return hit,
                    _ => passed = true,
                }
            }
        }
        if passed {
            return self.own_pick();
        }
        if self.own_shape_hit(movie, &m, p) {
            return self.own_pick();
        }
        Pick::Miss
    }

    /// Whether a mask's shapes (itself and its children, shown or not) cover the point.
    fn covers(&self, movie: &Movie, m: &Matrix, p: [f32; 2]) -> bool {
        let m = m.then(&self.matrix);
        self.own_shape_hit(movie, &m, p) || self.children.iter().any(|c| c.covers(movie, &m, p))
    }

    /// Whether this node's own shape (through `m`, its own matrix included) holds the point: some fill's outlines
    /// wind around it (the outlines' strokes are not in the shapes read).
    fn own_shape_hit(&self, movie: &Movie, m: &Matrix, p: [f32; 2]) -> bool {
        let Some(s) = self.shape(movie) else { return false };
        let Some([x, y]) = m.inverse().map(|i| i.apply(p)) else { return false };
        let r = s.bounds;
        if x < r.x_min as f32 || x > r.x_max as f32 || y < r.y_min as f32 || y > r.y_max as f32 {
            return false;
        }
        let mut fills: Vec<usize> = s.polygons.iter().map(|q| q.fill).collect();
        fills.sort_unstable();
        fills.dedup();
        fills.into_iter().any(|fill| {
            let mut winding = 0;
            for q in s.polygons.iter().filter(|q| q.fill == fill) {
                let pts = &q.points;
                for k in 0..pts.len() {
                    let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                    if (a[1] <= y) != (b[1] <= y) {
                        let cross = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                        if cross > x {
                            winding += if b[1] > a[1] { 1 } else { -1 };
                        }
                    }
                }
            }
            winding != 0
        })
    }
}

/// An object's bounds through `m` on the 2D layer (x0, y0, x1, y1).
fn screen_rect(movie: &Movie, m: &Matrix, n: &Node) -> Option<[f32; 4]> {
    let [x0, y0, x1, y1] = n.bounds(movie)?;
    let pts = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|p| stage_to_ps2(movie, m.apply(p)));
    let (xs, ys) = (pts.map(|p| p[0]), pts.map(|p| p[1]));
    Some([
        xs.iter().copied().fold(f32::MAX, f32::min),
        ys.iter().copied().fold(f32::MAX, f32::min),
        xs.iter().copied().fold(f32::MIN, f32::max),
        ys.iter().copied().fold(f32::MIN, f32::max),
    ])
}

/// Stage twips to the 2D layer's units: the movie's stage over the whole 1920 × 1080 screen (the screens are
/// made with the screen's corners as their view, IggyMenu::CreateIggyUi's 0–1 rectangle).
fn stage_to_ps2(movie: &Movie, [x, y]: [f32; 2]) -> [f32; 2] {
    let s = &movie.swf.stage;
    let (w, h) = ((s.x_max - s.x_min) as f32, (s.y_max - s.y_min) as f32);
    [hd_to_ps2_x((x - s.x_min as f32) * 1920.0 / w), hd_to_ps2_y((y - s.y_min as f32) * 1080.0 / h)]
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

/// The same for a fill without a picture: its colour as it is (the plain shader does not double it, as the textured
/// one does), its alpha on the layer's scale.
fn shaded_plain(c: &ColorTransform, rgba: [u8; 4]) -> [u8; 4] {
    let alpha = shaded(c, rgba)[3];
    let mut out = [0, 0, 0, alpha];
    for k in 0..3 {
        out[k] = (f32::from(rgba[k]) * c.mult[k] + c.add[k]).clamp(0.0, 255.0).round() as u8;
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

/// How a fill paints a point of the shape (twips): its image, the image's place, its colour; whether it changes
/// faster than straight across (a radial gradient: drawn in small pieces).
struct Paint<'a> {
    image: Option<Image>,
    uv: Box<dyn Fn([f32; 2]) -> [f32; 2] + 'a>,
    colour: Box<dyn Fn([f32; 2]) -> [u8; 4] + 'a>,
    curved: bool,
}

fn paint<'a>(movie: &'a Movie, c: &'a ColorTransform, fill: Option<&'a Fill>) -> Option<Paint<'a>> {
    match fill? {
        Fill::Bitmap { id, matrix, .. } => {
            let &(w, h) = movie.sizes.get(id)?;
            let inv = matrix.inverse()?;
            let (w, h) = (w as f32, h as f32);
            Some(Paint {
                image: Some(Image::Movie { path: movie.path.clone(), bitmap: *id }),
                // (The bitmaps go up top row first; the layer flips v for the game's bottom-up textures.)
                uv: Box::new(move |p| {
                    let q = inv.apply(p);
                    [q[0] / w, 1.0 - q[1] / h]
                }),
                colour: Box::new(|_| shaded(c, [0xff; 4])),
                curved: false,
            })
        }
        Fill::Solid(rgba) => Some(Paint {
            image: None,
            uv: Box::new(|_| [0.0, 0.0]),
            colour: Box::new(|_| shaded_plain(c, *rgba)),
            curved: false,
        }),
        // A linear gradient: a point's colour at its place along the gradient's square (−16384 to 16384 twips
        // through the gradient's matrix), the stops by ratio; a radial one by its distance from the square's
        // middle (16384 the last stop).
        Fill::Gradient { kind: kind @ (0x10 | 0x12), matrix, stops } => {
            let inv = matrix.inverse()?;
            let radial = *kind == 0x12;
            Some(Paint {
                image: None,
                uv: Box::new(|_| [0.0, 0.0]),
                colour: Box::new(move |p| {
                    let [x, y] = inv.apply(p);
                    let along =
                        if radial { (x * x + y * y).sqrt() / 16384.0 } else { (x + 16384.0) / 32768.0 };
                    shaded_plain(c, gradient_at(stops, (along * 255.0).clamp(0.0, 255.0)))
                }),
                curved: radial,
            })
        }
        Fill::Gradient { kind, .. } => {
            gap_once(&format!("Flash gradient fill {kind:#x} (focal) is not drawn"));
            None
        }
    }
}

/// A GAP said once a run (a screen draws every frame).
fn gap_once(what: &str) {
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !said.iter().any(|s| s == what) {
        log::error!("GAP: {what}");
        said.push(what.to_owned());
    }
}

/// A fill's outlines (twips) filled: an upright rectangle as one quad; anything else in horizontal bands between
/// its corners' heights, each band's spans where the outlines wind around (the edges' directions: fill 1 forward,
/// fill 0 back), each span a four-cornered piece.
fn draw_fill(
    movie: &Movie,
    canvas: &mut Canvas,
    m: &Matrix,
    c: &ColorTransform,
    fill: Option<&Fill>,
    outlines: &[&[[f32; 2]]],
    kept: Option<(u16, usize)>,
) {
    let Some(paint) = paint(movie, c, fill) else { return };
    let corner = |p: [f32; 2]| {
        let [x, y] = stage_to_ps2(movie, m.apply(p));
        let [u, v] = (paint.uv)(p);
        Corner { x, y, u, v, rgba: (paint.colour)(p) }
    };
    // An upright rectangle on the screen (nearly every shape) goes through the clipping quad: its top-left and
    // bottom-right corners, its colours across or down.
    if let [pts] = outlines
        && pts.len() == 4
        && !paint.curved
    {
        let cs = [corner(pts[0]), corner(pts[1]), corner(pts[2]), corner(pts[3])];
        let on = |v: f32, a: f32, b: f32| (v - a).abs() < 1e-3 || (v - b).abs() < 1e-3;
        let (x0, x1) = (
            cs.iter().map(|c| c.x).fold(f32::MAX, f32::min),
            cs.iter().map(|c| c.x).fold(f32::MIN, f32::max),
        );
        let (y0, y1) = (
            cs.iter().map(|c| c.y).fold(f32::MAX, f32::min),
            cs.iter().map(|c| c.y).fold(f32::MIN, f32::max),
        );
        if cs.iter().all(|c| on(c.x, x0, x1) && on(c.y, y0, y1)) && x1 > x0 && y1 > y0 {
            let near = |x: f32, y: f32| *cs.iter().find(|c| on(c.x, x, x) && on(c.y, y, y)).unwrap_or(&cs[0]);
            let (tl, br, tr) = (near(x0, y0), near(x1, y1), near(x1, y0));
            let fill = if tl.rgba != tr.rgba { crate::ui2d::Fill::Columns } else { crate::ui2d::Fill::Rows };
            canvas.quad(tl, br, paint.image, fill);
            return;
        }
    }
    // (A radial gradient's pieces at most this many twips of the stage a side, so its rings stay round: a shape drawn
    // smaller has fewer.)
    const PIECE: f32 = 40.0;
    let scale = (m.a * m.d - m.b * m.c).abs().sqrt();
    let piece = paint.curved.then_some(if scale > 0.0 { PIECE / scale } else { PIECE });
    let pieces = match kept {
        // (Working them out takes far longer than drawing them, and a shape is drawn again and again.)
        Some((id, fill)) => {
            let key = (id, fill, piece.map_or(0, f32::to_bits));
            let mut all = movie.pieces.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            // (A curved fill that grows or shrinks has new ones each time.)
            if all.len() > KEPT_PIECES {
                all.clear();
            }
            all.entry(key).or_insert_with(|| Arc::new(fill_pieces(outlines, piece))).clone()
        }
        None => Arc::new(fill_pieces(outlines, piece)),
    };
    for p in pieces.iter() {
        canvas.flash_piece(p.map(&corner), paint.image.clone());
    }
}

/// A piece of a fill: its corners in the shape's twips.
type Piece = [[f32; 2]; 4];

/// How many fills' pieces a movie keeps.
const KEPT_PIECES: usize = 4096;

/// The four-cornered pieces between a fill's outlines; with `piece`, none larger than that a side.
fn fill_pieces(outlines: &[&[[f32; 2]]], piece: Option<f32>) -> Vec<Piece> {
    let mut pieces = Vec::new();
    // The edges going up or down (+1 down, −1 up), and the heights where one starts or ends.
    let mut edges: Vec<([f32; 2], [f32; 2], i32)> = Vec::new();
    let mut ys: Vec<f32> = Vec::new();
    for pts in outlines {
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            ys.push(a[1]);
            if a[1] != b[1] {
                edges.push(if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) });
            }
        }
    }
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    let x_at =
        |e: &([f32; 2], [f32; 2], i32), y: f32| e.0[0] + (e.1[0] - e.0[0]) * (y - e.0[1]) / (e.1[1] - e.0[1]);
    for band in ys.windows(2) {
        let (y0, y1) = (band[0], band[1]);
        let mid = (y0 + y1) / 2.0;
        let mut crossing: Vec<(f32, f32, f32, i32)> = edges
            .iter()
            .filter(|e| e.0[1] <= y0 && e.1[1] >= y1)
            .map(|e| (x_at(e, mid), x_at(e, y0), x_at(e, y1), e.2))
            .collect();
        crossing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        let mut from: Option<(f32, f32)> = None;
        for &(_, top, bottom, dir) in &crossing {
            let was = winding;
            winding += dir;
            if was == 0 && winding != 0 {
                from = Some((top, bottom));
            } else if was != 0
                && winding == 0
                && let Some((left_top, left_bottom)) = from.take()
            {
                let rows = piece.map_or(1, |p| ((y1 - y0) / p).ceil().max(1.0) as usize);
                let wide = (top - left_top).max(bottom - left_bottom);
                let cols = piece.map_or(1, |p| (wide / p).ceil().max(1.0) as usize);
                for i in 0..rows {
                    let (t0, t1) = (i as f32 / rows as f32, (i + 1) as f32 / rows as f32);
                    let (ya, yb) = (y0 + (y1 - y0) * t0, y0 + (y1 - y0) * t1);
                    let (la, lb) =
                        (left_top + (left_bottom - left_top) * t0, left_top + (left_bottom - left_top) * t1);
                    let (ra, rb) = (top + (bottom - top) * t0, top + (bottom - top) * t1);
                    for j in 0..cols {
                        let (s0, s1) = (j as f32 / cols as f32, (j + 1) as f32 / cols as f32);
                        let xa = |s: f32| la + (ra - la) * s;
                        let xb = |s: f32| lb + (rb - lb) * s;
                        pieces.push([[xa(s0), ya], [xa(s1), ya], [xb(s1), yb], [xb(s0), yb]]);
                    }
                }
            }
        }
    }
    pieces
}
