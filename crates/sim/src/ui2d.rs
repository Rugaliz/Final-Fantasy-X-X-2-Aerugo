//! The remaster's 2D layer: the PS2-side drawing calls (boxes, images and glyphs placed in the PS2's 512 × 416
//! frame) turned into HD quads and grouped into draws the way the remaster's menu manager groups them.
//!
//! HD space: 1920 × 1080 units centred on the screen, y down (the menu shaders' orthographic projection maps it
//! to the view). Colours are the PS2's 0–255 integers, where 0x80 is full intensity; the shaders double them.

/// PS2 frame of the 2D layer.
pub const PS2_W: f32 = 512.0;
pub const PS2_H: f32 = 416.0;
/// HD space.
pub const HD_W: f32 = 1920.0;
pub const HD_H: f32 = 1080.0;
/// HD units per PS2 unit.
pub const SCALE_X: f32 = 3.75;
pub const SCALE_Y: f32 = 2.596_153_7;

/// HD units to PS2 units (the remaster sizes its own window parts in HD units).
pub fn hd_to_ps2_x(v: f32) -> f32 {
    (f64::from(v) * f64::from(PS2_W) / f64::from(HD_W)) as f32
}

pub fn hd_to_ps2_y(v: f32) -> f32 {
    (f64::from(v) * f64::from(PS2_H) / f64::from(HD_H)) as f32
}

/// A PS2 colour (r, g, b, a; 0x80 = 1.0).
pub type Rgba = [u8; 4];

/// A colour word as the menu code writes it (0xAABBGGRR, bytes r, g, b, a in memory order).
pub fn rgba(word: u32) -> Rgba {
    word.to_le_bytes()
}

/// The images the 2D layer samples. Paths depend on the text language for the language-specific ones.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Image {
    /// Message window parts (`meswin`, per language).
    Meswin,
    /// The battle screen's parts: with words (`battle`, per language), its frames (`battle_kuang`) and the
    /// pattern that runs through its lines (`texture`).
    Battle,
    BattleFrame,
    Pattern,
    /// The icons (`icon`, per language).
    Icon,
    /// The remaster's button pictures: the keyboard's keys (`keyboard_icon`) and the pad's buttons (`pad_icon`).
    KeyboardIcon,
    PadIcon,
    /// Window background (`stonetexture`).
    Stone,
    /// The menus' frames (`menu_new`), their ground (`ffx_bg`) and their titles (`strtex`, per language).
    MenuFrame,
    MenuGround,
    Titles,
    /// The world map (`worldmap`, per language).
    WorldMap,
    /// A page of the base font, or of its shadow (`base_ftc/font_0_<page>`, `shadow_0_<page>`).
    Font {
        page: u8,
        shadow: bool,
    },
    /// The same of FFX-2's font.
    Ffx2Font {
        page: u8,
        shadow: bool,
    },
    /// A texture of the game data by its archive path (the pre-rendered background's layers).
    Asset(String),
    /// A bitmap of a Flash movie of the game data (the remaster's Iggy screens): the movie's path, the bitmap's id.
    Movie {
        path: String,
        bitmap: u16,
    },
    /// Pixels the screens made (a Flash filter's picture: [`Canvas::add_pixels`]), by their key.
    Pixels(String),
}

/// How a movie bitmap's key starts ([`Image::Movie`]'s path).
pub const MOVIE_PREFIX: &str = "swf:";
/// How the key of a pad sheet starts that is to have PlayStation buttons ([`Image::PadIcon`]).
pub const PLAYSTATION_PREFIX: &str = "playstation:";
/// How made pixels' key starts ([`Image::Pixels`]).
pub const PIXELS_PREFIX: &str = "pixels:";

impl Image {
    /// The image's path in the game data; `lang` is the menu language folder suffix (e.g. `us`).
    pub fn path(&self, lang: &str) -> String {
        let root = "ffx_data/gamedata/ps3data";
        // (Japanese's pictures are in the folder without a language's name.)
        let own = if lang == "jp" { "menu".to_owned() } else { format!("menu_{lang}") };
        match self {
            Image::Meswin => format!("{root}/{own}/d3d11/meswin.dds.phyre"),
            Image::Battle => format!("{root}/{own}/d3d11/battle.dds.phyre"),
            Image::BattleFrame => format!("{root}/menu/d3d11/battle_kuang.dds.phyre"),
            Image::Pattern => format!("{root}/menu/d3d11/texture.dds.phyre"),
            Image::Icon => format!("{root}/{own}/d3d11/icon.dds.phyre"),
            Image::KeyboardIcon => format!("{root}/menu/d3d11/keyboard_icon.dds.phyre"),
            Image::PadIcon => {
                let own = crate::button_icons::pictures() == crate::button_icons::Pictures::PlayStation;
                format!("{}{root}/menu/d3d11/pad_icon.dds.phyre", if own { PLAYSTATION_PREFIX } else { "" })
            }
            Image::MenuFrame => format!("{root}/menu/d3d11/menu_new.dds.phyre"),
            Image::MenuGround => format!("{root}/menu/d3d11/ffx_bg.dds.phyre"),
            Image::Titles => format!("{root}/{own}/d3d11/strtex.dds.phyre"),
            Image::WorldMap => format!("{root}/{own}/d3d11/worldmap.dds.phyre"),
            Image::Stone => format!("{root}/menu/d3d11/stonetexture.dds.phyre"),
            Image::Font { page, shadow } => {
                let kind = if *shadow { "shadow" } else { "font" };
                // (c595a0: the western languages all take the English pages.)
                let own = if matches!(lang, "fr" | "es" | "de" | "it") { "menu_us" } else { &own };
                format!("{root}/{own}/base_ftc/d3d11/{kind}_0_{page}.dds.phyre")
            }
            Image::Ffx2Font { page, shadow } => {
                let kind = if *shadow { "shadow" } else { "font" };
                format!("ffx-2_data/gamedata/ps3data/menu_{lang}/base_ftc/d3d11/{kind}_0_{page}.dds.phyre")
            }
            Image::Asset(path) => path.clone(),
            Image::Movie { path, bitmap } => format!("{MOVIE_PREFIX}{path}#{bitmap}"),
            Image::Pixels(key) => format!("{PIXELS_PREFIX}{key}"),
        }
    }
}

/// How a draw is shaded: the menu effect with a texture or without one, or the font effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    Plain,
    Textured,
    Font,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// HD space.
    pub pos: [f32; 2],
    /// Texture coordinates (v already flipped for the bottom-up images).
    pub uv: [f32; 2],
    /// Colour in the shaders' terms (channel / 255; glyph alpha doubled).
    pub color: [f32; 4],
}

/// One draw: quads (corners in index order 0, 1, 3, 3, 1, 2) sharing an image.
#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub shading: Shading,
    pub image: Option<Image>,
    pub quads: Vec<[Vertex; 4]>,
    /// The menu manager's geometry samples with the scene's own sampler, which repeats (657a50: linear with
    /// mipmaps, wrap mode 1 on every axis; MenuDynamicGeometry 6a3100 → getLinearSampler 65e050; only a video
    /// frame takes the clamped second one). Not this: the pre-rendered pictures and the Flash pieces.
    pub repeat: bool,
    /// Of the guide map's own list: cut to its place in this screen corner (PhyreScene +0x74).
    pub guide_corner: Option<u32>,
}

/// Quads a reused mesh instance takes before a new one starts (a first quad, then an upgraded instance
/// counted from 3 up to 12).
const RUN_LIMIT: usize = 11;
/// Quads one Flash draw takes (four corners each under 16-bit indices).
const FLASH_RUN_LIMIT: usize = 0x3fff;
/// Textures one glyph group holds, and quads per texture.
const GROUP_TEXTURES: usize = 6;
const GROUP_QUADS: usize = 12;

/// What a rectangle (x0, y0, x1, y1) leaves of a convex shape: its corners in order.
fn clipped(shape: &[Corner], [x0, y0, x1, y1]: [f32; 4]) -> Vec<Corner> {
    // How far inside of each edge a corner is.
    let edges: [&dyn Fn(&Corner) -> f32; 4] = [&|c| c.x - x0, &|c| x1 - c.x, &|c| c.y - y0, &|c| y1 - c.y];
    let mut left = shape.to_vec();
    for inside in edges {
        let mut kept = Vec::with_capacity(left.len() + 1);
        for (k, a) in left.iter().enumerate() {
            let b = &left[(k + 1) % left.len()];
            let (da, db) = (inside(a), inside(b));
            if da >= 0.0 {
                kept.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                let mix = |p: f32, q: f32| p + (q - p) * t;
                let colour = |k: usize| mix(f32::from(a.rgba[k]), f32::from(b.rgba[k])).round() as u8;
                kept.push(Corner {
                    x: mix(a.x, b.x),
                    y: mix(a.y, b.y),
                    u: mix(a.u, b.u),
                    v: mix(a.v, b.v),
                    rgba: [colour(0), colour(1), colour(2), colour(3)],
                });
            }
        }
        left = kept;
    }
    left
}

/// An open glyph group: its draws (indices into the list) and each draw's kind (0 shadow pass, 1 font pass).
#[derive(Debug, Default, Clone)]
struct Group {
    members: Vec<(usize, u8)>,
}

/// Whether a box covers the 2D layer's whole frame.
fn covers_frame(a: &Corner, b: &Corner) -> bool {
    a.x <= 0.5 && a.y <= 0.5 && b.x >= PS2_W - 0.5 && b.y >= PS2_H - 0.5
}

/// The draw list of one frame.
#[derive(Debug, Default, Clone)]
pub struct Canvas {
    pub draws: Vec<Draw>,
    /// The draw the last ungrouped quad went to, while it may take more.
    run: Option<usize>,
    group: Option<Group>,
    /// Scissor rectangle in PS2 units (x0, y0, x1, y1); none = no clipping.
    scissor: Option<[f32; 4]>,
    /// The scissor is the font's (OpenFontScissor 8e8940, [18716d4] = 1): glyphs are clipped by their drawn
    /// width (BeginScissor_XYUV 8e5a20), not their layout width.
    font_scissor: bool,
    /// How much further than the 2D layer's frame the window goes on each side and above and below (PS2 units): the
    /// frame keeps the remaster's 16:9 in the middle of a window of another shape.
    margin: [f32; 2],
    /// A plain box over the whole frame goes on to the window's edges (the pause's fade).
    pub frame_fills_window: bool,
    /// The pixels this frame's draws made ([`Image::Pixels`]), by key.
    pub pixels: Vec<(String, std::sync::Arc<aerugo_formats::swf::Pixels>)>,
    /// The game whose menu shaders draw it (FFX's when none is said).
    pub shaders: Option<aerugo_formats::Game>,
}

/// The corners of a box as the PS2 code passes them: top-left and bottom-right, each with texture coordinates
/// (in 0–1 of the image) and a colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub rgba: Rgba,
}

/// An effect's 2D draw, kept for the screen's draw: the UI scissor on (PS2 units, x0, y0, x1, y1; TOBtlInitGS
/// 0xcb4) or off (0xcb8); a rectangle between two corners (graphicDrawUIElementAfterSet 0xcb0 after the
/// corners' places 0xca4, texture points 0xca8 and colours 0xcac; its mode 0 by columns, 2 by rows); the reel
/// window's draw (0xa28) at that point.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    Scissor(Option<[f32; 4]>),
    Rect {
        a: Corner,
        b: Corner,
        image: Option<Image>,
        fill: Fill,
    },
    ReelWindow,
    /// TOMkpShapeXYWHUV: a piece of an image (PS2 units: x, y, width, height; its corners in 0–1).
    Image {
        image: Image,
        at: [f32; 4],
        uv: [f32; 4],
        rgba: Rgba,
    },
    /// A menu text (its bytes), at a place (centred on its x when `centred`), at a scale: the screen's draw
    /// writes it with the menu font.
    Text {
        bytes: Vec<u8>,
        at: [f32; 2],
        scale: f32,
        centred: bool,
    },
}

/// How the quad bridge colours a box: per column (left = first colour) or per row (top = first colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Columns,
    Rows,
}

fn shade(c: Rgba) -> [f32; 4] {
    c.map(|x| f32::from(x) / 255.0)
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas::default()
    }

    /// A canvas whose frame is `frame` pixels in the middle of a `window` (pixels).
    pub fn in_window(frame: (u32, u32), window: (u32, u32)) -> Canvas {
        let beyond = |of: u32, all: u32, units: f32| all.saturating_sub(of) as f32 / of as f32 * units * 0.5;
        let margin = [beyond(frame.0, window.0, PS2_W), beyond(frame.1, window.1, PS2_H)];
        Canvas { margin, ..Canvas::default() }
    }

    /// Where the next draw begins: nothing after this joins one before it.
    pub fn part(&mut self) -> usize {
        self.close_group();
        self.run = None;
        self.draws.len()
    }

    /// Everything drawn since `part` made `by` times as large around a place, then moved (PS2 units).
    pub fn enlarge(&mut self, part: usize, by: f32, around: [f32; 2], moved: [f32; 2]) {
        self.close_group();
        self.run = None;
        let centre = [around[0] * SCALE_X - HD_W / 2.0, around[1] * SCALE_Y - HD_H / 2.0];
        let moved = [moved[0] * SCALE_X, moved[1] * SCALE_Y];
        for v in self.draws[part..].iter_mut().flat_map(|d| &mut d.quads).flatten() {
            (0..2).for_each(|k| v.pos[k] = centre[k] + (v.pos[k] - centre[k]) * by + moved[k]);
        }
    }

    pub fn margin(&self) -> [f32; 2] {
        self.margin
    }

    /// The whole window (PS2 units: x, y, width, height).
    pub fn window(&self) -> [f32; 4] {
        let [x, y] = self.margin;
        [-x, -y, PS2_W + 2.0 * x, PS2_H + 2.0 * y]
    }

    /// Clip everything after this to the whole window.
    pub fn set_window_scissor(&mut self) {
        let [x, y, w, h] = self.window();
        self.set_scissor(x, y, w, h);
    }

    /// Clip nothing after this (the UI scissor off: 8e5cd0).
    pub fn clear_scissor(&mut self) {
        self.scissor = None;
        self.font_scissor = false;
    }

    /// An effect's 2D draws replayed in order ([`UiCommand`]).
    pub fn effect_ui(&mut self, list: &[UiCommand]) {
        for c in list {
            match c {
                UiCommand::Scissor(Some([x0, y0, x1, y1])) => self.set_scissor_corners(*x0, *y0, *x1, *y1),
                UiCommand::Scissor(None) => self.clear_scissor(),
                UiCommand::Rect { a, b, image, fill } => self.quad(*a, *b, image.clone(), *fill),
                UiCommand::Image { image, at, uv, rgba } => {
                    let c = u32::from_le_bytes(*rgba);
                    self.image_box(image.clone(), at[0], at[1], at[2], at[3], *uv, c, c);
                }
                UiCommand::Text { .. } => {}
                // The effect's ask for the reel window's draw: the battle answers it with its commands.
                UiCommand::ReelWindow => {}
            }
        }
    }

    /// The film mode's overlay over the whole window, whatever its shape: the noise sheet goes on at its own size, the
    /// tint and the vignette cover it, the dirt falls anywhere on it.
    pub fn film(&mut self, list: &[UiCommand]) {
        let [x, y, w, h] = self.window();
        let (kx, ky) = (w / PS2_W, h / PS2_H);
        for c in list {
            let UiCommand::Rect { a, b, image, fill } = c else { continue };
            let (mut a, mut b) = (*a, *b);
            if covers_frame(&a, &b) {
                // (The vignette's picture is one for the screen; the noise repeats.)
                if b.u - a.u > 1.0 {
                    b.u = a.u + (b.u - a.u) * kx;
                    b.v = a.v + (b.v - a.v) * ky;
                }
                (a.x, a.y, b.x, b.y) = (x, y, x + w, y + h);
            } else {
                let moved = [x + a.x * kx - a.x, y + a.y * ky - a.y];
                (a.x, b.x) = (a.x + moved[0], b.x + moved[0]);
                (a.y, b.y) = (a.y + moved[1], b.y + moved[1]);
            }
            self.quad(a, b, image.clone(), *fill);
        }
    }

    /// Clip everything after this to the rectangle (PS2 units, x, y, width, height).
    pub fn set_scissor(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.font_scissor = false;
        self.scissor = Some([x, y, x + w, y + h]);
    }

    /// Close an open glyph group: its shadow draws move ahead of its font draws (each in first-use order).
    fn close_group(&mut self) {
        let Some(g) = self.group.take() else { return };
        let Some(first) = g.members.iter().map(|m| m.0).min() else { return };
        let mut taken: Vec<(Draw, u8)> = g
            .members
            .iter()
            .map(|&(i, k)| (std::mem::replace(&mut self.draws[i], empty_draw()), k))
            .collect();
        let mut order: Vec<Draw> = Vec::with_capacity(taken.len());
        for kind in [0, 1] {
            for (d, k) in &mut taken {
                if *k == kind {
                    order.push(std::mem::replace(d, empty_draw()));
                }
            }
        }
        for (i, d) in order.into_iter().enumerate() {
            self.draws[first + i] = d;
        }
    }

    /// The draw an ungrouped quad on `image` goes to.
    fn run_draw(&mut self, shading: Shading, image: Option<Image>) -> usize {
        self.run_draw_up_to(shading, image, RUN_LIMIT, true, None)
    }

    fn run_draw_up_to(
        &mut self,
        shading: Shading,
        image: Option<Image>,
        limit: usize,
        repeat: bool,
        guide: Option<u32>,
    ) -> usize {
        self.close_group();
        if let Some(i) = self.run
            && self.draws[i].image == image
            && self.draws[i].shading == shading
            && self.draws[i].repeat == repeat
            && self.draws[i].guide_corner == guide
            && self.draws[i].quads.len() < limit
        {
            return i;
        }
        self.draws.push(Draw { shading, image, quads: Vec::new(), repeat, guide_corner: guide });
        self.run = Some(self.draws.len() - 1);
        self.draws.len() - 1
    }

    /// The draw a glyph on `image` goes to (`kind` 0 for shadow passes, 1 for font passes).
    fn glyph_draw(&mut self, image: Image, kind: u8) -> usize {
        self.run = None;
        if let Some(g) = &self.group {
            if let Some(&(i, _)) =
                g.members.iter().find(|(i, _)| self.draws[*i].image.as_ref() == Some(&image))
            {
                if self.draws[i].quads.len() < GROUP_QUADS {
                    return i;
                }
                self.close_group();
            } else if g.members.len() >= GROUP_TEXTURES {
                self.close_group();
            }
        }
        self.draws.push(Draw {
            shading: Shading::Font,
            image: Some(image),
            quads: Vec::new(),
            repeat: true,
            guide_corner: None,
        });
        let i = self.draws.len() - 1;
        self.group.get_or_insert_with(Group::default).members.push((i, kind));
        i
    }

    /// Clip a box against the scissor, adjusting its texture coordinates; false when nothing is left.
    fn clip(&self, a: &mut Corner, b: &mut Corner) -> bool {
        let Some([sx0, sy0, sx1, sy1]) = self.scissor else { return true };
        if b.x <= sx0 || a.x > sx1 || a.y > sy1 || b.y <= sy0 {
            return false;
        }
        if a.x < sx0 && sx0 < b.x {
            a.u += (b.u - a.u) * ((sx0 - a.x) / (b.x - a.x));
            a.x = sx0;
        }
        if a.x < sx1 && sx1 < b.x {
            b.u -= (b.u - a.u) * ((b.x - sx1) / (b.x - a.x));
            b.x = sx1;
        }
        if a.y < sy0 && sy0 < b.y {
            a.v += (b.v - a.v) * ((sy0 - a.y) / (b.y - a.y));
            a.y = sy0;
        }
        if a.y < sy1 && sy1 < b.y {
            b.v -= (b.v - a.v) * ((b.y - sy1) / (b.y - a.y));
            b.y = sy1;
        }
        true
    }

    /// The quad bridge for a box in PS2 units: corners (x0, y1) (x1, y1) (x1, y0) (x0, y0).
    pub fn quad(&mut self, mut a: Corner, mut b: Corner, image: Option<Image>, fill: Fill) {
        if self.frame_fills_window && image.is_none() && covers_frame(&a, &b) {
            let [x, y, w, h] = self.window();
            (a.x, a.y, b.x, b.y) = (x, y, x + w, y + h);
        }
        if !self.clip(&mut a, &mut b) {
            return;
        }
        let hx = |x: f32| x * SCALE_X - HD_W / 2.0;
        let hy = |y: f32| y * SCALE_Y - HD_H / 2.0;
        let (c0, c1, c2, c3) = match fill {
            Fill::Columns => (a.rgba, b.rgba, b.rgba, a.rgba),
            Fill::Rows => (b.rgba, b.rgba, a.rgba, a.rgba),
        };
        let quad = [
            Vertex { pos: [hx(a.x), hy(b.y)], uv: [a.u, 1.0 - b.v], color: shade(c0) },
            Vertex { pos: [hx(b.x), hy(b.y)], uv: [b.u, 1.0 - b.v], color: shade(c1) },
            Vertex { pos: [hx(b.x), hy(a.y)], uv: [b.u, 1.0 - a.v], color: shade(c2) },
            Vertex { pos: [hx(a.x), hy(a.y)], uv: [a.u, 1.0 - a.v], color: shade(c3) },
        ];
        let shading = if image.is_some() { Shading::Textured } else { Shading::Plain };
        let d = self.run_draw(shading, image);
        self.draws[d].quads.push(quad);
    }

    /// A quad already on the screen, drawn after everything before it; `clamped`, its picture does not repeat.
    pub fn push_quad(&mut self, shading: Shading, image: Option<Image>, quad: [Vertex; 4], clamped: bool) {
        let d = self.run_draw_up_to(shading, image, RUN_LIMIT, !clamped, None);
        self.draws[d].quads.push(quad);
    }

    /// Clip everything after this to the rectangle between two corners (PS2 units).
    pub fn set_scissor_corners(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.font_scissor = false;
        self.scissor = Some([x0, y0, x1, y1]);
    }

    /// The clip of everything after this narrowed to the rectangle between two corners: what it was, for
    /// [`Canvas::set_clip`] to put back.
    pub fn narrow_clip(&mut self, [x0, y0, x1, y1]: [f32; 4]) -> Option<[f32; 4]> {
        let before = self.scissor;
        self.scissor = Some(match before {
            Some(b) => {
                let (x0, y0) = (x0.max(b[0]), y0.max(b[1]));
                [x0, y0, x1.min(b[2]).max(x0), y1.min(b[3]).max(y0)]
            }
            None => [x0, y0, x1, y1],
        });
        self.font_scissor = false;
        before
    }

    pub fn set_clip(&mut self, clip: Option<[f32; 4]>) {
        self.scissor = clip;
    }

    /// OpenFontScissor (8e8940): the scissor by its corners, with glyphs clipped by their drawn width (a glyph is
    /// (width × the screen's y scale / its x scale) wide on the screen: BeginScissor_XYUV's [18716d4] path).
    pub fn set_font_scissor(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.font_scissor = true;
        self.scissor = Some([x0, y0, x1, y1]);
    }

    /// A quad of four corners in PS2 units, in the quads' order (0, 1, 3 and 3, 1, 2 are its triangles). Nothing
    /// clips it.
    pub fn quad_corners(&mut self, corners: [Corner; 4], image: Option<Image>) {
        self.corners_up_to(corners, image, RUN_LIMIT, None);
    }

    /// Pixels a draw of this frame samples ([`Image::Pixels`]).
    pub fn add_pixels(&mut self, key: &str, px: std::sync::Arc<aerugo_formats::swf::Pixels>) {
        if !self.pixels.iter().any(|(k, _)| k == key) {
            self.pixels.push((key.to_owned(), px));
        }
    }

    /// A quad of the guide map's list in a screen corner (its corners in PS2 units, as [`Canvas::quad_corners`]): the
    /// menu manager gives that list meshes of its own.
    pub fn guide_quad(&mut self, corners: [Corner; 4], image: Option<Image>, screen_corner: u32) {
        self.corners_up_to(corners, image, RUN_LIMIT, Some(screen_corner));
    }

    /// A piece of a Flash screen's picture (Iggy draws it, not the game's mesh batches): a draw takes as many as
    /// its 16-bit indices reach. What the movie's masks leave of it.
    pub fn flash_piece(&mut self, corners: [Corner; 4], image: Option<Image>) {
        let inside = |[x0, y0, x1, y1]: [f32; 4]| {
            corners.iter().all(|c| c.x >= x0 && c.x <= x1 && c.y >= y0 && c.y <= y1)
        };
        let Some(clip) = self.scissor.filter(|&s| !inside(s)) else {
            self.corners_up_to(corners, image, FLASH_RUN_LIMIT, None);
            return;
        };
        let [a, b, c, d] = corners;
        for triangle in [[a, b, d], [d, b, c]] {
            let left = clipped(&triangle, clip);
            for k in 2..left.len() {
                let piece = [left[0], left[k - 1], left[k], left[k]];
                self.corners_up_to(piece, image.clone(), FLASH_RUN_LIMIT, None);
            }
        }
    }

    fn corners_up_to(
        &mut self,
        corners: [Corner; 4],
        image: Option<Image>,
        limit: usize,
        guide: Option<u32>,
    ) {
        let vertex = |c: Corner| Vertex {
            pos: [c.x * SCALE_X - HD_W / 2.0, c.y * SCALE_Y - HD_H / 2.0],
            uv: [c.u, 1.0 - c.v],
            color: shade(c.rgba),
        };
        let shading = if image.is_some() { Shading::Textured } else { Shading::Plain };
        let d = self.run_draw_up_to(shading, image, limit, limit != FLASH_RUN_LIMIT, guide);
        self.draws[d].quads.push(corners.map(vertex));
    }

    /// A layer of the map's pre-rendered background: a rectangle (x0, y0, x1, y1) of the PS2's 512 × 448 frame
    /// with its texture coordinates at the top-left and bottom-right corners as the layer mesh holds them, at
    /// `alpha` (0x80 = opaque). The prerender scene's orthographic camera sees the whole frame; its picture is then
    /// made 4 / 3 as tall and moved, so that 336 of its 448 rows fill the screen: the last ones at `bias` 0, the first
    /// ones at 1 / 3. Without a bias the whole frame fills the screen.
    pub fn prebg_layer(
        &mut self,
        image: Image,
        rect: [f32; 4],
        uv: [[f32; 2]; 2],
        alpha: u8,
        bias: Option<f32>,
    ) {
        let hx = |x: f32| x * SCALE_X - HD_W / 2.0;
        let (tall, down) = bias.map_or((1.0, 0.0), |b| (4.0 / 3.0, 1.0 / 3.0 - 2.0 * b));
        let hy = |y: f32| {
            let clip = (1.0 - y / 224.0) * tall + down;
            -clip * HD_H / 2.0
        };
        let c = shade([0x80, 0x80, 0x80, alpha]);
        let [x0, y0, x1, y1] = rect;
        let [[u0, v0], [u1, v1]] = uv;
        // The corners' order is the quad bridge's: (x0, y1) (x1, y1) (x1, y0) (x0, y0).
        let quad = |left: (f32, f32, [f32; 4]), right: (f32, f32, [f32; 4])| {
            [(left, y1, v1), (right, y1, v1), (right, y0, v0), (left, y0, v0)]
                .map(|((x, u, color), y, v)| Vertex { pos: [x, hy(y)], uv: [u, v], color })
        };
        let (left, right) = ((hx(x0), u0, c), (hx(x1), u1, c));
        let d = self.run_draw_up_to(Shading::Textured, Some(image), RUN_LIMIT, false, None);
        self.draws[d].quads.push(quad(left, right));
    }

    /// Black over all of the window that is not the frame.
    pub fn black_margins(&mut self) {
        let [mx, my] = self.margin;
        let [x, y, w, h] = self.window();
        let black = 0x8000_0000;
        if mx > 0.0 {
            self.fill_box(x, y, mx, h, black);
            self.fill_box(PS2_W, y, mx, h, black);
        }
        if my > 0.0 {
            self.fill_box(x, y, w, my, black);
            self.fill_box(x, PS2_H, w, my, black);
        }
    }

    /// The glyph bridge: a glyph box in PS2 units, offset by (`sx`, `sy`) HD units and snapped to whole units;
    /// its width is scaled like heights so glyphs keep their shape. `tint` multiplies the bottom (`.0`) and top
    /// (`.1`) colours (0xRRGGBBAA words).
    pub fn glyph(
        &mut self,
        mut a: Corner,
        mut b: Corner,
        image: Image,
        offset: [f32; 2],
        tint: (u32, u32),
        kind: u8,
    ) {
        if self.font_scissor && self.scissor.is_some() {
            b.x = (b.x - a.x) * SCALE_Y / SCALE_X + a.x;
            if !self.clip(&mut a, &mut b) {
                return;
            }
            b.x = (b.x - a.x) * SCALE_X / SCALE_Y + a.x;
        } else if !self.clip(&mut a, &mut b) {
            return;
        }
        let round = |v: f32| (f64::from(v) + 0.5).trunc() as f32;
        let x0 = round(a.x * SCALE_X + offset[0]);
        let x1 = round(x0 + (b.x - a.x) * SCALE_Y);
        let y0 = round(a.y * SCALE_Y + offset[1]);
        let y1 = round(b.y * SCALE_Y + offset[1]);
        let (xa, xb, ya, yb) = (x0 - HD_W / 2.0, x1 - HD_W / 2.0, y0 - HD_H / 2.0, y1 - HD_H / 2.0);
        let col = |c: Rgba, t: u32| {
            let [tr, tg, tb, ta] = t.to_be_bytes();
            let ch = |x: u8, m: u8| f32::from(x) / 255.0 * (f32::from(m) / 255.0);
            [
                ch(c[0], tr),
                ch(c[1], tg),
                ch(c[2], tb),
                f32::from(c[3]) * 2.0 / 255.0 * (f32::from(ta) * 2.0 / 255.0),
            ]
        };
        let quad = [
            Vertex { pos: [xa, yb], uv: [a.u, 1.0 - b.v], color: col(a.rgba, tint.0) },
            Vertex { pos: [xb, yb], uv: [b.u, 1.0 - b.v], color: col(b.rgba, tint.0) },
            Vertex { pos: [xb, ya], uv: [b.u, 1.0 - a.v], color: col(b.rgba, tint.1) },
            Vertex { pos: [xa, ya], uv: [a.u, 1.0 - a.v], color: col(a.rgba, tint.1) },
        ];
        let d = self.glyph_draw(image, kind);
        self.draws[d].quads.push(quad);
    }

    /// Finish the frame (closes an open glyph group).
    pub fn finish(&mut self) {
        self.close_group();
        self.run = None;
    }

    // ---- Menu primitives (the PS2 menu code's box, gradient and image helpers). ----

    /// A plain box of one colour.
    pub fn fill_box(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        let c = rgba(color);
        self.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: c },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: c },
            None,
            Fill::Columns,
        );
    }

    /// A box shaded from `top` to `bottom`.
    pub fn gradient_box(&mut self, x: f32, y: f32, w: f32, h: f32, top: u32, bottom: u32) {
        self.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: rgba(top) },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: rgba(bottom) },
            None,
            Fill::Rows,
        );
    }

    /// An image rectangle with texture coordinates in 0–1 and colours `left`/`right`.
    #[allow(clippy::too_many_arguments)]
    pub fn image_box(
        &mut self,
        image: Image,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        left: u32,
        right: u32,
    ) {
        self.quad(
            Corner { x, y, u: uv[0], v: uv[1], rgba: rgba(left) },
            Corner { x: x + w, y: y + h, u: uv[2], v: uv[3], rgba: rgba(right) },
            Some(image),
            Fill::Columns,
        );
    }

    /// A box shaded from its left to its right.
    pub fn column_box(&mut self, at: [f32; 4], left: u32, right: u32) {
        let [x, y, w, h] = at;
        self.quad(
            Corner { x, y, u: 0.0, v: 0.0, rgba: rgba(left) },
            Corner { x: x + w, y: y + h, u: 0.0, v: 0.0, rgba: rgba(right) },
            None,
            Fill::Columns,
        );
    }

    /// Three boxes side by side: ends `end` wide that fade in from `outer` to `inner` and out again, and the
    /// middle in `inner`.
    fn faded_box(&mut self, at: [f32; 4], end: f32, outer: [u32; 2], inner: u32) {
        let [x, y, w, h] = at;
        self.column_box([x, y, end, h], outer[0], inner);
        self.column_box([x + end, y, w - end * 2.0, h], inner, inner);
        self.column_box([x + w - end, y, end, h], inner, outer[1]);
    }

    /// A menu title's plate: the stone and a shade over it, its ends fading out, lit above and dark below.
    pub fn title_plate(&mut self, at: [f32; 4]) {
        const END: f32 = 140.0;
        let [x, y, w, h] = at;
        let end = hd_to_ps2_x(END);
        let (hw, hh) = (w * HD_W / PS2_W, h * HD_H / PS2_H);
        let parts = [
            (x, end, 0.0, END, 0x0080_8080, 0x8080_8080),
            (x + end, w - end * 2.0, END, hw - END, 0x8080_8080, 0x8080_8080),
            (x + w - end, end, hw - END, hw, 0x8080_8080, 0x0080_8080),
        ];
        for (px, pw, u0, u1, left, right) in parts {
            let uv = [u0 / 256.0, 0.0, u1 / 256.0, hh / 256.0];
            self.image_box(Image::Stone, px, y, pw, h, uv, left, right);
        }
        self.faded_box([x, y + h, w, hd_to_ps2_y(6.0)], end, [0, 0], 0x2600_0000);
        self.faded_box(at, end, [0, 0], 0x6600_0000);
        self.plate_edges(at, end);
    }

    /// A list row's plate; `counted` has the sign a count stands by.
    pub fn row_plate(&mut self, at: [f32; 4], counted: bool) {
        let [x, y, w, h] = at;
        let end = hd_to_ps2_x(160.0);
        self.faded_box([x, y + h, w, hd_to_ps2_y(6.0)], end, [0, 0], 0x2600_0000);
        self.faded_box(at, end, [0x007a_5255, 0x007d_4036], 0x407d_4036);
        self.plate_edges(at, end);
        if counted {
            self.image_box(
                Image::Meswin,
                x + hd_to_ps2_x(602.0),
                y - hd_to_ps2_y(2.0),
                hd_to_ps2_x(68.0),
                hd_to_ps2_y(68.0),
                [0.486_328_12, 0.588_866_7, 0.559_570_3, 0.662_109_4],
                0x8080_8080,
                0x8080_8080,
            );
        }
    }

    /// 8f5f70's plain plates (kinds 7 / 0xe and 0xd): a shade under (`shadow` HD units high), the body in `body`
    /// with its ends (`end` HD units) fading in from nothing, lit above and dark below.
    pub fn band_plate(&mut self, at: [f32; 4], end: f32, shadow: f32, body: u32) {
        let [x, y, w, h] = at;
        let end = hd_to_ps2_x(end);
        self.faded_box([x, y + h, w, hd_to_ps2_y(shadow)], end, [0, 0], 0x2600_0000);
        self.faded_box(at, end, [body & 0x00ff_ffff, body & 0x00ff_ffff], body);
        self.plate_edges(at, end);
    }

    /// 8f5f70's kind 7: a plain plate with a strip of the battle's frames over its right.
    pub fn strip_plate(&mut self, at: [f32; 4]) {
        let [x, y, w, h] = at;
        let end = hd_to_ps2_x(140.0);
        self.faded_box([x, y + h, w, hd_to_ps2_y(4.0)], end, [0, 0], 0x2600_0000);
        self.faded_box(at, end, [0x0070_3140, 0x0070_3140], 0x4070_3140);
        self.image_box(
            Image::BattleFrame,
            x + hd_to_ps2_x(86.0),
            y + hd_to_ps2_y(3.0),
            hd_to_ps2_x(554.0),
            hd_to_ps2_y(54.0),
            [1515.0 / 2048.0, 170.0 / 1024.0, 1959.0 / 2048.0, 228.0 / 1024.0],
            0x4080_8080,
            0x4080_8080,
        );
        self.plate_edges(at, end);
    }

    fn plate_edges(&mut self, at: [f32; 4], end: f32) {
        let [x, y, w, h] = at;
        let light = [x, y + hd_to_ps2_y(1.0), w, hd_to_ps2_y(2.0)];
        self.faded_box(light, end, [0x00ff_ffff, 0x00ff_ffff], 0x5aff_ffff);
        let dark = [x, y + h - hd_to_ps2_y(3.0), w, hd_to_ps2_y(3.0)];
        self.faded_box(dark, end, [0, 0], 0x8000_0000);
    }

    /// The window plate in its style 10 (message windows): a drop shadow, the stone background, a purple
    /// gradient and a nine-slice border with 7-unit corners. Nothing is drawn narrower than 14 HD units.
    /// `alt_colors` picks the second gradient (a menu-side flag).
    pub fn plate_10(&mut self, x: f32, y: f32, w: f32, h: f32, alt_colors: bool) {
        if w < hd_to_ps2_x(14.0) {
            return;
        }
        self.fill_box(x + hd_to_ps2_x(6.0), y + hd_to_ps2_y(6.0), w, h, 0x401a_1a1a);
        let (hw, hh) = (w * HD_W / PS2_W, h * HD_H / PS2_H);
        self.image_box(
            Image::Stone,
            x,
            y,
            w,
            h,
            [0.0, 0.0, hw / 256.0, hh / 256.0],
            0x4080_8080,
            0x4080_8080,
        );
        if alt_colors {
            self.gradient_box(x, y, w, h, 0x6034_0614, 0x6030_0410);
        } else {
            self.gradient_box(x, y, w, h, 0x608f_2c45, 0x6050_1826);
        }
        self.window_border(x, y, w, h);
    }

    /// The window border (8f5f70 kinds 9 and 10): corners 7 × 7 HD units, edges stretched between them.
    pub fn window_border(&mut self, x: f32, y: f32, w: f32, h: f32) {
        // Texture columns 385/393/441/450 and rows 415/424/471/480 of the 1024-texel window image.
        let (cw, ch) = (hd_to_ps2_x(7.0), hd_to_ps2_y(7.0));
        let us = [385.0 / 1024.0, 393.0 / 1024.0, 441.0 / 1024.0, 450.0 / 1024.0];
        let vs = [415.0 / 1024.0, 424.0 / 1024.0, 471.0 / 1024.0, 480.0 / 1024.0];
        let xs = [x, x + cw, x + w - cw, x + w];
        let ys = [y, y + ch, y + h - ch, y + h];
        // Left column (top, middle, bottom), then the top and bottom middles, then the right column.
        let pieces = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1), (2, 2)];
        for (c, r) in pieces {
            self.image_box(
                Image::Meswin,
                xs[c],
                ys[r],
                xs[c + 1] - xs[c],
                ys[r + 1] - ys[r],
                [us[c], vs[r], us[c + 1], vs[r + 1]],
                0x8080_8080,
                0x8080_8080,
            );
        }
    }
}

fn empty_draw() -> Draw {
    Draw { shading: Shading::Plain, image: None, quads: Vec::new(), repeat: true, guide_corner: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    /// A slanted piece past the clip's edge: cut there, its picture's points with it, its area what is left.
    #[test]
    fn a_flash_piece_is_cut_at_its_mask() {
        let at = |x: f32, y: f32, u: f32, v: f32| Corner { x, y, u, v, rgba: [0x80; 4] };
        let whole = [
            at(0.0, 10.0, 0.0, 1.0),
            at(10.0, 10.0, 1.0, 1.0),
            at(10.0, 0.0, 1.0, 0.0),
            at(0.0, 0.0, 0.0, 0.0),
        ];
        let mut c = Canvas::new();
        c.narrow_clip([2.0, -5.0, 50.0, 4.0]);
        c.flash_piece(whole, None);
        let mut area = 0.0;
        for q in c.draws.iter().flat_map(|d| &d.quads) {
            for [a, b, c] in [[q[0], q[1], q[3]], [q[3], q[1], q[2]]] {
                let (ab, ac) =
                    ([b.pos[0] - a.pos[0], b.pos[1] - a.pos[1]], [c.pos[0] - a.pos[0], c.pos[1] - a.pos[1]]);
                area += (ab[0] * ac[1] - ab[1] * ac[0]).abs() / 2.0;
            }
            for v in q {
                let x = (v.pos[0] + HD_W / 2.0) / SCALE_X;
                assert!(x >= 2.0 - 1e-3 && (v.uv[0] - x / 10.0).abs() < 1e-3, "{v:?}");
            }
        }
        assert!((area / (SCALE_X * SCALE_Y) - 8.0 * 4.0).abs() < 0.01, "{area}");
        // Wholly outside: nothing.
        let mut c = Canvas::new();
        c.narrow_clip([20.0, 0.0, 50.0, 40.0]);
        c.flash_piece(whole, None);
        assert!(c.draws.is_empty());
    }

    #[test]
    fn plate_geometry_and_batches() {
        let mut c = Canvas::new();
        c.plate_10(229.0, 196.0, 54.0, 54.0, false);
        c.finish();
        // Shadow, stone, gradient, one border draw of 8 pieces.
        let kinds: Vec<(Shading, usize)> = c.draws.iter().map(|d| (d.shading, d.quads.len())).collect();
        assert_eq!(
            kinds,
            [(Shading::Plain, 1), (Shading::Textured, 1), (Shading::Plain, 1), (Shading::Textured, 8)]
        );
        // Shadow offset by 6 HD units both ways; the box spans 54 PS2 units.
        let s = c.draws[0].quads[0];
        assert!(close(s[3].pos[0], (229.0 + 6.0 * 512.0 / 1920.0) * 3.75 - 960.0));
        assert!(close(s[3].pos[1], (196.0 + 6.0 * 416.0 / 1080.0) * SCALE_Y - 540.0));
        // Gradient: the first colour on top (corners 2 and 3), the second at the bottom.
        let g = c.draws[2].quads[0];
        assert_eq!(g[3].color, shade([0x45, 0x2c, 0x8f, 0x60]));
        assert_eq!(g[0].color, shade([0x26, 0x18, 0x50, 0x60]));
        // Border top-left corner: 7 × 7 HD units at the box corner, its texels flipped vertically.
        let tl = c.draws[3].quads[0];
        assert!(close(tl[3].pos[0], 229.0 * 3.75 - 960.0) && close(tl[1].pos[0] - tl[0].pos[0], 7.0));
        assert!(close(tl[3].uv[1], 1.0 - 415.0 / 1024.0));
    }

    #[test]
    fn glyphs_snap_and_group_shadows_first() {
        let mut c = Canvas::new();
        let corner = |x: f32, y: f32, u: f32| Corner { x, y, u, v: 0.0, rgba: [0x80; 4] };
        let page = |p: u8, shadow: bool| Image::Font { page: p, shadow };
        for (x, p) in [(245.0, 0), (249.0, 0), (253.0, 1)] {
            c.glyph(
                corner(x, 207.78, 0.0),
                corner(x + 6.825, 221.82, 0.1),
                page(p, true),
                [2.0, 2.0],
                (!0, !0),
                0,
            );
            c.glyph(
                corner(x, 207.78, 0.0),
                corner(x + 6.825, 221.82, 0.1),
                page(p, false),
                [0.0, 0.0],
                (!0, !0),
                1,
            );
        }
        c.finish();
        let order: Vec<(u8, bool, usize)> = c
            .draws
            .iter()
            .map(|d| match d.image {
                Some(Image::Font { page, shadow }) => (page, shadow, d.quads.len()),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(order, [(0, true, 2), (1, true, 1), (0, false, 2), (1, false, 1)]);
        // Snapped: x0 = round(245·3.75 + 2), x1 = round(x0 + 6.825·2.596), y = round(y·2.596 + 2).
        let q = c.draws[0].quads[0];
        assert_eq!((q[0].pos[0], q[1].pos[0]), (921.0 - 960.0, 939.0 - 960.0));
        assert_eq!((q[2].pos[1], q[0].pos[1]), (541.0 - 540.0, 578.0 - 540.0));
        // Alpha 0x80 × tint alpha 0xff, both doubled.
        assert!(close(q[0].color[3], 128.0 * 2.0 / 255.0 * (255.0 * 2.0 / 255.0)));
    }

    /// The last 336 rows of a pre-rendered picture fill the screen, or the first ones at the far end of the bias.
    #[test]
    fn prebg_layers_crop_to_the_screen() {
        for (bias, rows) in
            [(Some(0.0), [112.0, 448.0]), (Some(1.0 / 3.0), [0.0, 336.0]), (None, [0.0, 448.0])]
        {
            let mut c = Canvas::in_window((2560, 1440), (3440, 1440));
            c.prebg_layer(
                Image::Meswin,
                [0.0, rows[0], 512.0, rows[1]],
                [[0.0, 1.0], [1.0, 0.0]],
                0x80,
                bias,
            );
            c.finish();
            let q = c.draws[0].quads[0];
            assert!((q[3].pos[0] + 960.0).abs() < 1e-2 && (q[3].pos[1] + 540.0).abs() < 1e-2);
            assert!((q[1].pos[0] - 960.0).abs() < 1e-2 && (q[1].pos[1] - 540.0).abs() < 1e-2);
            // Nothing of it goes on to a wider window's sides.
            assert_eq!(c.draws[0].quads.len(), 1);
        }
    }

    /// In an ultrawide window the film's overlay and the pause's fade reach its sides.
    #[test]
    fn whole_screen_filters_reach_the_windows_sides() {
        let at = |x: f32, y: f32, u: f32, v: f32| Corner { x, y, u, v, rgba: [0x80; 4] };
        let sheet = |u: f32| UiCommand::Rect {
            a: at(0.0, 0.0, 0.0, 0.0),
            b: at(512.0, 416.0, u, 1.0),
            image: Some(Image::Meswin),
            fill: Fill::Columns,
        };
        let mut c = Canvas::in_window((2560, 1440), (3440, 1440));
        c.film(&[sheet(1.875), sheet(1.0)]);
        c.frame_fills_window = true;
        c.fill_box(0.0, 0.0, 512.0, 416.0, 0x8000_0000);
        c.finish();
        let quads: Vec<_> = c.draws.iter().flat_map(|d| &d.quads).collect();
        assert_eq!(quads.len(), 3);
        for q in &quads {
            assert!((q[0].pos[0] + 1290.0).abs() < 0.1 && (q[1].pos[0] - 1290.0).abs() < 0.1, "{q:?}");
        }
        assert!((quads[0][1].uv[0] - 1.875 * 3440.0 / 2560.0).abs() < 1e-3);
        assert!((quads[1][1].uv[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn runs_split_by_image_and_size() {
        let mut c = Canvas::new();
        for _ in 0..13 {
            c.fill_box(0.0, 0.0, 1.0, 1.0, 0x8080_8080);
        }
        c.image_box(Image::Meswin, 0.0, 0.0, 1.0, 1.0, [0.0; 4], 0, 0);
        c.fill_box(0.0, 0.0, 1.0, 1.0, 0x8080_8080);
        c.finish();
        let sizes: Vec<usize> = c.draws.iter().map(|d| d.quads.len()).collect();
        assert_eq!(sizes, [11, 2, 1, 1]);
    }

    #[test]
    fn scissor_clips_texture_coordinates() {
        let mut c = Canvas::new();
        c.set_scissor(10.0, 0.0, 100.0, 100.0);
        c.image_box(Image::Meswin, 0.0, 0.0, 20.0, 10.0, [0.0, 0.0, 1.0, 1.0], 0x8080_8080, 0x8080_8080);
        c.image_box(Image::Meswin, 200.0, 0.0, 20.0, 10.0, [0.0, 0.0, 1.0, 1.0], 0x8080_8080, 0x8080_8080);
        c.finish();
        assert_eq!(c.draws.len(), 1);
        let q = c.draws[0].quads[0];
        assert!(close(q[0].pos[0], 10.0 * 3.75 - 960.0) && close(q[0].uv[0], 0.5));
    }
}
