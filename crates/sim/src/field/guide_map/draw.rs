//! The guide map's 2D primitives as the remaster draws them. Trace: re/spec/guide-map.md ("The remaster's 2D
//! path").
//!
//! rcbgGuideUpdateEx 91da80 draws its frame, grid and markers through the PS2 shape writers (925b60 rectangle,
//! 926c00 line, 9259c0 diamond, 9270c0 arrow, 925ea0 ring), all into rcPrimDraw2D 925f80. Its rc packet half
//! fills the PS2 GS buffer [c498dc] (DMA'd by 927600 to nothing on PC); its other half hands each primitive to
//! graphicDrawUIElement 63eee0 as a block of four corners (x, y, u, v, r, g, b, a) in the PS2 512 × 416 frame:
//! x moved by the GS offset (c5e76c 2048) to the frame's centre (c5e770 256), made 0.75 as wide towards the side
//! the first vertex is on (512 at the right) and held off the edge by the margins; y moved the same (c5e774 208)
//! and held off the top or bottom edge. Colours: r, g, b = ftol(colour · vertex z) >> 8, a = ftol(colour a).

use crate::ui2d::{Corner, Rgba};

/// rcPrimDraw2D's frame: the PS2 primitives' GS offset (c5e76c) and the 2D frame's centre (c5e770, c5e774).
const GS_OFFSET: f32 = 2048.0;
const CENTRE_X: f32 = 256.0;
const CENTRE_Y: f32 = 208.0;
/// A vertex's z of full colour (0x43800000); the arrow's back corners are 176 (0x43300000).
const Z_FULL: f32 = 256.0;
const Z_BACK: f32 = 176.0;

/// The margins rcPrimDraw2D keeps from the screen's edges: none while the PhyreScene's first byte ([ccb9d8] +0,
/// IsInitialized 641c70) is set, else (27, 20). The constructor 64dc00 clears it and no writer was found (its setter
/// 66cb40 has no reference), so the remaster draws with (27, 20).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    pub x: f32,
    pub y: f32,
}

impl Margins {
    pub const SCENE_SET: Margins = Margins { x: 0.0, y: 0.0 };
    pub const SCENE_UNSET: Margins = Margins { x: 27.0, y: 20.0 };
}

/// The UI element list the guide map's writers draw into ([ccc81c] +0x2be0, 638d90 / 6437c0): every writer sets 2
/// when its last argument is set (the guide map always passes 1) and puts 0 back after.
pub const GUIDE_KIND: u32 = 2;
/// The 2D layer's own list: the doors' arrows and rings (91cf10 passes 0), which no frame cuts.
pub const PLAIN_KIND: u32 = 0;
/// A quad at least 100 wide (v3.x − v0.x) goes into list 1 instead, with its screen corner (643720 → [ccb9d8]
/// +0x74: 1 top left, 2 bottom left, 3 top right, 4 bottom right).
pub const WIDE_KIND: u32 = 1;

/// The texture of an element: none (63eee0's "NoTexture" material) or the ring's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Texture {
    None,
    /// `/FFX_Data/GameData/PS3Data/menu/GCM/guide_circle.dds.phyre` (c5e778, made the platform's name once by
    /// fiosUnifyFilename into [193bf88]).
    Circle,
}

/// The archive path of the ring's picture (the remaster's D3D11 folder for its GCM one).
pub const CIRCLE_PATH: &str = "ffx_data/gamedata/ps3data/menu/d3d11/guide_circle.dds.phyre";

/// One graphicDrawUIElement 63eee0 call: its four vertices in its order (triangles 0, 1, 3 and 3, 1, 2), in the
/// PS2 frame, with the block's texture points (the bridge takes v as 1 − v).
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub corners: [Corner; 4],
    pub texture: Texture,
    pub kind: u32,
    /// The wide quad's screen corner (643720).
    pub screen_corner: Option<u32>,
}

/// An RGBA colour of the PS2 code (floats, 128 = full).
pub type Colour = [f32; 4];

/// The marker colours c5e370 (16 RGBA floats, by flags & 0xf; the player's arrow c5e3a0 is entry 3, its ring
/// c5e3c0 entry 5). Read from FFX.exe by re/tools/guide_map_tables.py.
pub const COLOURS: [Colour; 16] = [
    [64.0, 64.0, 64.0, 128.0],
    [192.0, 80.0, 80.0, 128.0],
    [64.0, 192.0, 64.0, 128.0],
    [192.0, 192.0, 64.0, 128.0],
    [64.0, 64.0, 192.0, 128.0],
    [192.0, 64.0, 192.0, 128.0],
    [64.0, 192.0, 192.0, 128.0],
    [192.0, 192.0, 192.0, 128.0],
    [128.0, 128.0, 128.0, 128.0],
    [255.0, 128.0, 128.0, 128.0],
    [128.0, 255.0, 128.0, 128.0],
    [255.0, 255.0, 128.0, 128.0],
    [128.0, 128.0, 255.0, 128.0],
    [255.0, 128.0, 255.0, 128.0],
    [128.0, 255.0, 255.0, 128.0],
    [192.0, 192.0, 192.0, 128.0],
];
pub const PLAYER_ARROW: Colour = COLOURS[3];
pub const PLAYER_RING: Colour = COLOURS[5];

/// The PS2's y radius of a round shape: r · 1.1666666 · 416 / 448.
fn y_radius(r: f32) -> f32 {
    (r * 1.166_666_6 * 416.0) / 448.0
}

/// The sine table c44bf0 (4096 entries of a turn): f32(sin(2π i / 4096)) but entry 2048 (bits 0x250d3000;
/// checked against FFX.exe by re/tools/guide_map_tables.py).
fn sine(i: usize) -> f32 {
    if i == 2048 {
        return f32::from_bits(0x250d_3000);
    }
    (2.0 * std::f64::consts::PI * i as f64 / 4096.0).sin() as f32
}

/// __ftol2: toward zero.
fn ftol(v: f64) -> i32 {
    v as i32
}

/// A vertex's colour (the vertex loop of 925f80).
fn vertex_rgba(c: Colour, z: f32) -> [i32; 4] {
    let ch = |v: f32| ftol(f64::from(v) * f64::from(z)) >> 8;
    [ch(c[0]), ch(c[1]), ch(c[2]), ftol(f64::from(c[3]))]
}

fn rgba(c: [i32; 4]) -> Rgba {
    c.map(|v| v as u8)
}

/// x to the screen towards a side: the right (512 − (256 − dx) · 0.75 − margin) or the left ((256 + dx) · 0.75 +
/// margin).
fn screen_x(x: f32, right: bool, m: Margins) -> f32 {
    let dx = x - GS_OFFSET;
    if right { (512.0 - (CENTRE_X - dx) * 0.75) - m.x } else { (CENTRE_X + dx) * 0.75 + m.x }
}

fn screen_y(y: f32, bottom: bool, m: Margins) -> f32 {
    let t = CENTRE_Y + (y - GS_OFFSET);
    if bottom { t - m.y } else { t + m.y }
}

fn on_right(x: f32) -> bool {
    CENTRE_X + (x - GS_OFFSET) >= 256.0
}

fn on_bottom(y: f32) -> bool {
    CENTRE_Y + (y - GS_OFFSET) >= 208.0
}

fn corner(x: f32, y: f32, u: f32, v: f32, c: [i32; 4]) -> Corner {
    Corner { x, y, u, v, rgba: rgba(c) }
}

/// rcPrimDraw2D 925f80's 63eee0 half for 2 (a line), 3 (a triangle), 4 (a quad) or 0x41 (the ring) vertices
/// (x, y, z, w); `kind` is the list in effect.
pub fn prim_draw_2d(v: &[[f32; 4]], colour: Colour, kind: u32, m: Margins) -> Option<Element> {
    let last = v.last().map(|l| vertex_rgba(colour, l[2]))?;
    let none = |corners| Element { corners, texture: Texture::None, kind, screen_corner: None };
    match v.len() {
        // 92653e, mode 0: a box from the first vertex to the second + 0.5.
        2 => {
            let (right, bottom) = (on_right(v[0][0]), on_bottom(v[0][1]));
            let (x0, y0) = (screen_x(v[0][0], right, m), screen_y(v[0][1], bottom, m));
            let x1 = if right {
                ((512.0 - (CENTRE_X - (v[1][0] - GS_OFFSET)) * 0.75) + 0.5) - m.x
            } else {
                ((v[1][0] - GS_OFFSET) + CENTRE_X) * 0.75 + 0.5 + m.x
            };
            let y1 = if bottom {
                (CENTRE_Y + (v[1][1] - GS_OFFSET) + 0.5) - m.y
            } else {
                m.y + CENTRE_Y + (v[1][1] - GS_OFFSET) + 0.5
            };
            Some(none(box_corners(x0, y0, x1, y1, (0.0, 0.0), (0.0, 0.0), last)))
        }
        // 926717, mode 1: each vertex its own colour; the bridge repeats the third.
        3 => {
            let (right, bottom) = (on_right(v[0][0]), on_bottom(v[0][1]));
            let c = |p: &[f32; 4]| {
                corner(
                    screen_x(p[0], right, m),
                    screen_y(p[1], bottom, m),
                    0.0,
                    0.0,
                    vertex_rgba(colour, p[2]),
                )
            };
            let (a, b, d) = (c(&v[0]), c(&v[1]), c(&v[2]));
            Some(none([a, b, d, d]))
        }
        // 926203, mode 4: the block's corners are vertices 0, 2, 3, 1; one at least 100 wide goes into list 1.
        4 => {
            let (right, bottom) = (on_right(v[0][0]), on_bottom(v[0][1]));
            let wide = v[3][0] - v[0][0] >= 100.0;
            let c =
                |p: &[f32; 4]| corner(screen_x(p[0], right, m), screen_y(p[1], bottom, m), 0.0, 0.0, last);
            let screen_corner = wide.then_some(match (right, bottom) {
                (false, false) => 1,
                (false, true) => 2,
                (true, false) => 3,
                (true, true) => 4,
            });
            Some(Element {
                corners: [c(&v[0]), c(&v[2]), c(&v[3]), c(&v[1])],
                texture: Texture::None,
                kind: if wide { WIDE_KIND } else { kind },
                screen_corner,
            })
        }
        // 92697e, mode 0: the ring's picture between its first two vertices, (0xc0, 0x40, 0xc0) at the colour's
        // alpha; its side is where 512 − (256 − dx) · 0.75 falls.
        0x41 => {
            let right = 512.0 - (CENTRE_X - (v[0][0] - GS_OFFSET)) * 0.75 >= 256.0;
            let bottom = on_bottom(v[0][1]);
            let (x0, x1) = (screen_x(v[0][0], right, m), screen_x(v[1][0], right, m));
            let (y0, y1) = (screen_y(v[0][1], bottom, m), screen_y(v[1][1], bottom, m));
            let c = [0xc0, 0x40, 0xc0, last[3]];
            Some(Element {
                corners: box_corners(x0, y0, x1, y1, (0.0, 0.0), (1.0, 1.0), c),
                texture: Texture::Circle,
                kind,
                screen_corner: None,
            })
        }
        _ => None,
    }
}

/// 63eee0's mode 0 vertices: (x0, y1) (x1, y1) (x1, y0) (x0, y0) with the block's texture points.
fn box_corners(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    uv0: (f32, f32),
    uv1: (f32, f32),
    c: [i32; 4],
) -> [Corner; 4] {
    [
        corner(x0, y1, uv0.0, uv1.1, c),
        corner(x1, y1, uv1.0, uv1.1, c),
        corner(x1, y0, uv1.0, uv0.1, c),
        corner(x0, y0, uv0.0, uv0.1, c),
    ]
}

/// The shape writers and the list they write into (their last argument: 2 when it is set, else 0).
#[derive(Debug)]
pub struct Shapes {
    pub margins: Margins,
    pub kind: u32,
    pub elements: Vec<Element>,
}

impl Shapes {
    pub fn new(margins: Margins) -> Self {
        Shapes { margins, kind: GUIDE_KIND, elements: Vec::new() }
    }

    fn draw(&mut self, v: &[[f32; 4]], colour: Colour) {
        if let Some(e) = prim_draw_2d(v, colour, self.kind, self.margins) {
            self.elements.push(e);
        }
    }

    /// 925b60: a w × h rectangle about (x, y).
    pub fn rectangle(&mut self, x: f32, y: f32, w: f32, h: f32, colour: Colour) {
        let (x0, y0, x1, y1) = (x - w * 0.5, y - h * 0.5, w * 0.5 + x, h * 0.5 + y);
        self.draw(
            &[[x0, y0, Z_FULL, 0.0], [x1, y0, Z_FULL, 0.0], [x0, y1, Z_FULL, 0.0], [x1, y1, Z_FULL, 0.0]],
            colour,
        );
    }

    /// 926c00: a line.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, colour: Colour) {
        self.draw(&[[x0, y0, Z_FULL, 0.0], [x1, y1, Z_FULL, 0.0]], colour);
    }

    /// 9259c0: a diamond w wide (its inner corners 2 / 3 of the half width), two quads.
    pub fn diamond(&mut self, x: f32, y: f32, w: f32, colour: Colour) {
        let half = w * 0.5;
        let inner = half * 0.666_666_7;
        let (ry_half, ry_inner) = (y_radius(half), y_radius(inner));
        let (left, top_inner) = (x - half, y - ry_inner);
        let (left_inner, top) = (x - inner, y - ry_half);
        let (right_inner, bottom) = (x + inner, ry_half + y);
        let (right, bottom_inner) = (half + x, ry_inner + y);
        let z = |x: f32, y: f32| [x, y, Z_FULL, 0.0];
        self.draw(
            &[z(left, top_inner), z(left_inner, top), z(right_inner, bottom), z(right, bottom_inner)],
            colour,
        );
        self.draw(
            &[z(right_inner, top), z(right, top_inner), z(left, bottom_inner), z(left_inner, bottom)],
            colour,
        );
    }

    /// 9270c0: an arrow (a triangle of radius r) facing `angle` (radians): its point at the full colour, its back
    /// corners at z 176.
    pub fn arrow(&mut self, x: f32, y: f32, r: f32, angle: f32, colour: Colour) {
        let angle = ftol(f64::from(angle) * 65536.0 / 6.283_185_482_025_146_5);
        let s = |offset: i32| sine((angle.wrapping_add(offset) >> 4 & 0xfff) as usize);
        let tip = [x + r * s(0x4000), y + (r * s(0x8000) * 1.166_666_6 * 416.0) / 448.0, Z_FULL, 0.0];
        let back = |cos: i32, sin: i32| {
            [s(cos) * r + x, (s(sin) * r * 1.166_666_6 * 416.0) / 448.0 + y, Z_BACK, 0.0]
        };
        self.draw(&[tip, back(0xa38e, 0xe38e), back(0xdc71, 0x11c71)], colour);
    }

    /// 925ea0: a ring of radius r (the remaster's picture between its corners).
    pub fn ring(&mut self, x: f32, y: f32, r: f32, colour: Colour) {
        let ry = y_radius(r);
        let mut v = vec![[0.0f32; 4]; 0x41];
        v[0] = [x - r, y - ry, Z_FULL, 0.0];
        v[1] = [x + r, y + ry, Z_FULL, 0.0];
        self.draw(&v, colour);
    }
}

/// 91da30: the scale (size / 256) and the centre made relative to the PS2 frame's (− (256, 208)).
pub(super) fn scale_and_centre(size: i32, centre: (i32, i32)) -> (f32, f32, f32) {
    (size as f32 * 0.003_906_25, centre.0 as f32 - 256.0, centre.1 as f32 - 208.0)
}

/// The frame's box in whole units (91e10e…91e2ad): W = scale · 256, H = W · 0.8125; x0 = ftol(256 + cx − W / 2),
/// y0 = ftol(208 + cy − H / 2), x1 = x0 + ftol(W) − 1, the bottom y0 + ftol(H). The scissor (920450) is x0…x1 by
/// y0…bottom − 1; rcbgGuideUpdateWalk and the doors (91cf10) get (x0 + 0x700, y0 + 0x730, x1 + 0x700, bottom +
/// 0x72f).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameBox {
    pub width: f32,
    pub height: f32,
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub bottom: i32,
}

pub fn frame_box(size: i32, centre: (i32, i32)) -> FrameBox {
    let (scale, cx, cy) = scale_and_centre(size, centre);
    let width = scale * 256.0;
    let height = width * 0.8125;
    let x0 = ftol(256.0 + (f64::from(cx) - f64::from(width * 0.5)));
    let y0 = ftol(f64::from(cy) - f64::from(height * 0.5) + 208.0);
    FrameBox {
        width,
        height,
        x0,
        y0,
        x1: x0 + ftol(f64::from(width)) - 1,
        bottom: y0 + ftol(f64::from(height)),
    }
}

impl FrameBox {
    /// The box as rcbgGuideUpdateWalk and the doors get it (in GS space): left, top, right, bottom.
    pub fn placed(&self) -> [f32; 4] {
        [self.x0 + 0x700, self.y0 + 0x730, self.x1 + 0x700, self.bottom + 0x72f].map(|v| v as f32)
    }
}

/// The frame (91da80): a rectangle about the guide map's centre moved into GS space, W × H, in (0, 30, 20) at 80 of
/// the fade's alpha / 128.
pub fn frame(shapes: &mut Shapes, size: i32, centre: (i32, i32), alpha: i32) {
    let (_, cx, cy) = scale_and_centre(size, centre);
    let b = frame_box(size, centre);
    let alpha = alpha as f32 * 0.007_812_5;
    shapes.rectangle(cx + 2048.0, cy + 2048.0, b.width, b.height, [0.0, 30.0, 20.0, alpha * 80.0]);
}

/// The place on the map the grid is hung on (91e37b: z 1).
pub const GRID_ORIGIN: [f32; 3] = [0.0, 0.0, 1.0];

/// The grid over the frame (91e342…91e577), in (60, 100, 80) at 48 of the fade's alpha / 128: `origin` is
/// [`GRID_ORIGIN`] through the guide camera and its divide (6ed2e0, 6ed420). ftol(W / 32 + 1) + 1 lines down,
/// every 32 from x0 + 0x700 + (ftol(origin x + 0.5 − 2048) − x0 + 0x100) % 32, from y0 + 0x730 to bottom + 0x730;
/// ftol(H / 34 + 1) + 1 lines across, every 34 from y0 + 0x730 + (ftol(origin y + 0.5 − 2048) − y0 + 0xd0) % 34,
/// from x0 + 0x700 to x1 + 0x701.
pub fn grid(shapes: &mut Shapes, size: i32, centre: (i32, i32), alpha: i32, origin: [f32; 2]) {
    let b = frame_box(size, centre);
    let colour = [60.0, 100.0, 80.0, alpha as f32 * 0.007_812_5 * 48.0];
    let gy = ftol(f64::from(origin[1]) + 0.5 - 2048.0);
    let row_offset = (gy - b.y0 + 0xd0) % 0x22;
    let columns = ftol(f64::from(b.width) * 0.031_25 + 1.0);
    let gx = ftol(0.5 + f64::from(origin[0]) - 2048.0);
    let column_offset = (gx - b.x0 + 0x100) % 0x20;
    let mut x = (column_offset + 0x700 + b.x0) as f32;
    let (top, bottom) = ((b.y0 + 0x730) as f32, (b.bottom + 0x730) as f32);
    for _ in 0..=columns.max(-1) {
        shapes.line(x, top, x, bottom, colour);
        x = (f64::from(x) + 32.0) as f32;
    }
    let rows = ftol(f64::from(b.height) / 34.0 + 1.0);
    let mut y = (b.y0 + 0x730 + row_offset) as f32;
    let (left, right) = ((b.x0 + 0x700) as f32, (b.x1 + 0x701) as f32);
    for _ in 0..=rows.max(-1) {
        shapes.line(left, y, right, y, colour);
        y = (f64::from(y) + 34.0) as f32;
    }
}

/// A marker's shape and colour (91da80's marker loop, for a marker not a door nor the player): the colour by
/// flags & 0xf at the fade's alpha (or with 0x1000 the blink's), the shape by flags & 0xf0300, a ring with 0x400
/// in the colour (flags >> 4) & 0xf. `at` is the projected point; `ends` the projected end points of a line marker's
/// worker (actor types 2 / 5 only); `angle` the facing plus the page's base.
pub fn marker(
    shapes: &mut Shapes,
    flags: u32,
    at: [f32; 2],
    ends: Option<[[f32; 2]; 2]>,
    angle: f32,
    alpha_factor: f32,
    blink: f32,
) {
    let mut colour = COLOURS[(flags & 0xf) as usize];
    colour[3] = if flags & 0x1000 == 0 { colour[3] * alpha_factor } else { blink };
    match flags & 0xf0300 {
        0x10000 => {
            if let Some([a, b]) = ends {
                shapes.line(a[0], a[1], b[0], b[1], colour);
            }
        }
        0x100 => shapes.rectangle(at[0], at[1], 6.0, 6.5, colour),
        0x200 => shapes.arrow(at[0], at[1], 6.0, angle, colour),
        0x20000 => shapes.diamond(at[0], at[1], 8.0, colour),
        _ => {}
    }
    if flags & 0x400 != 0 {
        // The ring takes the table's colour whole (925ea0 is handed the entry itself).
        shapes.ring(at[0], at[1], 10.0, COLOURS[((flags as i32 >> 4) & 0xf) as usize]);
    }
}

/// The player's marker after the loop: the arrow in c5e3a0 and the ring in c5e3c0, both at the fade's alpha.
pub fn player(shapes: &mut Shapes, at: [f32; 2], angle: f32, alpha_factor: f32) {
    let mut arrow = PLAYER_ARROW;
    arrow[3] *= alpha_factor;
    shapes.arrow(at[0], at[1], 6.0, angle, arrow);
    let mut ring = PLAYER_RING;
    ring[3] *= alpha_factor;
    shapes.ring(at[0], at[1], 10.0, ring);
}

/// The blink's alpha of a 0x1000 marker: the frames drawn % 30 folded at 15, · 128 / 15 · the fade's factor.
pub fn blink_alpha(frames: i32, alpha_factor: f32) -> f32 {
    let mut t = frames % 0x1e;
    if t > 0xf {
        t = 0x1e - t;
    }
    ((t as f32 * 128.0) / 15.0) * alpha_factor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_of_mode_3_is_a_wide_quad_at_the_bottom_right() {
        // Mode 3: size 128, centre (0x1b0, 0x160); alpha 128.
        let mut s = Shapes::new(Margins::SCENE_SET);
        frame(&mut s, 128, (0x1b0, 0x160), 128);
        let e = &s.elements[0];
        assert_eq!((e.kind, e.screen_corner, e.texture), (WIDE_KIND, Some(4), Texture::None));
        // Centre (176, 144) from the frame's: x0 = 2048 + 176 − 64 → 512 − (256 − 112) · 0.75 = 404.
        let xs: Vec<f32> = e.corners.iter().map(|c| c.x).collect();
        let ys: Vec<f32> = e.corners.iter().map(|c| c.y).collect();
        assert_eq!(xs, vec![404.0, 404.0, 500.0, 500.0]);
        assert_eq!(ys, vec![300.0, 404.0, 404.0, 300.0]);
        assert_eq!(e.corners[0].rgba, [0, 30, 20, 80]);
    }

    #[test]
    fn small_quads_stay_in_the_guide_list() {
        let mut s = Shapes::new(Margins::SCENE_UNSET);
        s.rectangle(2048.0 - 100.0, 2048.0 - 50.0, 6.0, 6.5, COLOURS[1]);
        let e = &s.elements[0];
        assert_eq!((e.kind, e.screen_corner), (GUIDE_KIND, None));
        // Left and top: (256 + dx) · 0.75 + 27, 208 + dy + 20.
        assert_eq!(e.corners[0].x, (256.0 - 103.0) * 0.75 + 27.0);
        assert_eq!(e.corners[0].y, 208.0 - 53.25 + 20.0);
        assert_eq!(e.corners[0].rgba, [192, 80, 80, 128]);
    }

    #[test]
    fn line_adds_half_a_unit_to_its_end() {
        let mut s = Shapes::new(Margins::SCENE_SET);
        s.line(2100.0, 2100.0, 2100.0, 2140.0, [60.0, 100.0, 80.0, 48.0]);
        let e = &s.elements[0];
        // (x0, y1) (x1, y1) (x1, y0) (x0, y0); right of centre: 512 − (256 − 52) · 0.75.
        assert_eq!(e.corners[3].x, 359.0);
        assert_eq!(e.corners[1].x, 359.5);
        assert_eq!(e.corners[3].y, 260.0);
        assert_eq!(e.corners[1].y, 300.5);
        assert_eq!(e.corners[0].rgba, [60, 100, 80, 48]);
    }

    #[test]
    fn arrow_back_corners_are_darker() {
        let mut s = Shapes::new(Margins::SCENE_SET);
        s.arrow(2048.0, 2048.0, 6.0, 0.0, PLAYER_ARROW);
        let e = &s.elements[0];
        assert_eq!(e.corners[0].rgba, [192, 192, 64, 128]);
        // 192 · 176 >> 8 = 132, 64 · 176 >> 8 = 44.
        assert_eq!(e.corners[1].rgba, [132, 132, 44, 128]);
        assert_eq!(e.corners[2], e.corners[3]);
    }

    #[test]
    fn ring_is_the_circle_picture_in_its_fixed_colour() {
        let mut s = Shapes::new(Margins::SCENE_SET);
        s.ring(2048.0, 2048.0, 10.0, [64.0, 192.0, 64.0, 64.0]);
        let e = &s.elements[0];
        assert_eq!(e.texture, Texture::Circle);
        assert_eq!(e.corners[0].rgba, [0xc0, 0x40, 0xc0, 64]);
        assert_eq!((e.corners[3].u, e.corners[3].v, e.corners[1].u, e.corners[1].v), (0.0, 0.0, 1.0, 1.0));
    }

    #[test]
    fn grid_of_mode_3() {
        // W 128, H 104; x0 = ftol(256 + 176 − 64) = 368, y0 = ftol(144 − 52 + 208) = 300, x1 = 495, bottom 404.
        let b = frame_box(128, (0x1b0, 0x160));
        assert_eq!((b.x0, b.y0, b.x1, b.bottom), (368, 300, 495, 404));
        let mut s = Shapes::new(Margins::SCENE_SET);
        grid(&mut s, 128, (0x1b0, 0x160), 128, [2048.0, 2048.0]);
        // ftol(128 / 32 + 1) + 1 = 6 lines down, ftol(104 / 34 + 1) + 1 = 5 across.
        assert_eq!(s.elements.len(), 11);
        // The first line down: x = 0x700 + 368 + (0 − 368 + 256) % 32 = 2160 − 16 → GS x 2144.
        let first = &s.elements[0];
        assert_eq!(first.corners[3].x, 512.0 - (256.0 - 96.0) * 0.75);
        assert_eq!(first.corners[0].rgba, [60, 100, 80, 48]);
    }

    #[test]
    fn sine_table_quarter_points() {
        assert_eq!(sine(0), 0.0);
        assert_eq!(sine(1024), 1.0);
        assert_eq!(sine(3072), -1.0);
    }

    #[test]
    fn blink_folds_at_15() {
        assert_eq!(blink_alpha(15, 1.0), 128.0);
        assert_eq!(blink_alpha(16, 1.0), (14.0 * 128.0) / 15.0);
        assert_eq!(blink_alpha(30, 1.0), 0.0);
    }
}
