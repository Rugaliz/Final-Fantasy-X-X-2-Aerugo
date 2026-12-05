//! The characters' name tags on the grid: their place round each token (a58080), the boxes they take on the
//! screen (a47c60 / a482d0), the search for corners where they do not cover one another (a5a4b0, when +0x115c7
//! asks for it) and their drawing (a4b790: the tag into kind 5, the name with its shadow).

use aerugo_formats::ftc::Ftc;

use super::{SphereGrid, hd};
use crate::msgwin::{Metrics, TextKind, glyph, step};

/// A tag's sizes (a47c60's globals, from the token's name): the box on the screen at the zoom, and the offsets
/// the corners use (1/16 units).
#[derive(Debug, Clone, Copy, Default)]
struct Sizes {
    /// [2305828] the box's width, [2305824] its height.
    width: i32,
    height: i32,
    /// [2305818] / [2305814] the far corners' offset across and down.
    half: i32,
    down: i32,
}

/// 8b70c0: a text's width the way the tags measure it, each step's sum cut to a whole unit (the glyphs at the
/// menu's 0.78 on the 1920 × 1080 screen).
pub fn name_width(bytes: &[u8], font: &Ftc) -> i16 {
    let m = Metrics::new(1920, 1080);
    let scale = TextKind::from_flags(0).scale();
    let mut w = 0i32;
    let mut i = 0;
    while i < bytes.len() && bytes[i] != 0 {
        let adv =
            glyph(&bytes[i..]).map_or(0.0, |(index, _)| m.advance(font.width(index).unwrap_or(0.0), scale));
        w = (w as f32 + adv) as i32;
        i += step(&bytes[i..]).max(1);
    }
    w as i16
}

/// The camera's view and projection (66ca60 / 451c30 / 456b80 at the remaster's 16:9), row-major, for points
/// as column vectors.
fn camera_matrix(sin: f32, cos: f32, cam: [f32; 2], zoom: f32) -> [[f32; 4]; 4] {
    let k = 1080.0 * 1.230_769_3f32;
    let y = cam[1] * 1080.0 * 4.0 / 1536.0;
    let x = -(cam[0] * 1920.0 * 0.001_953_125);
    let eye = [x, (sin * k) / zoom - y, 1.0 - (cos * k) / zoom];
    let target = [x, -y, 1.0];
    let norm = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let up = norm([0.0, cos, sin]);
    let f = norm([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]]);
    let s = norm(cross(f, up));
    let u = norm(cross(s, f));
    // The view: rows s, u, −f, the eye moved to the origin.
    let view = [
        [s[0], s[1], s[2], -dot(s, eye)],
        [u[0], u[1], u[2], -dot(u, eye)],
        [-f[0], -f[1], -f[2], dot(f, eye)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let fov = 2.0 * (0.40625f64).atan() as f32;
    let fy = (std::f32::consts::FRAC_PI_2 - fov * 0.5).tan();
    let (near, far) = (1.0f32, 65536.0f32);
    let r = 1.0 / (near - far);
    let proj = [
        [fy / 2.370_370_4, 0.0, 0.0, 0.0],
        [0.0, fy, 0.0, 0.0],
        [0.0, 0.0, (near + far) * r, 2.0 * near * far * r],
        [0.0, 0.0, -1.0, 0.0],
    ];
    let mut out = [[0.0f32; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| proj[i][k] * view[k][j]).sum();
        }
    }
    out
}

/// A name tag's name on the screen: what, where (menu units), its alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelText {
    pub name: Vec<u8>,
    pub at: [f32; 2],
    pub alpha: u8,
}

impl SphereGrid {
    /// a47c60: the tag's sizes from the token's name (the ends +0x38 = 18).
    fn tag_sizes(&mut self, c: usize) -> Sizes {
        let t = &mut self.tokens[c];
        t.ends = 0x12;
        let (w, h) = (i32::from(t.name_w), i32::from(t.name_h));
        let zoom = self.zoom;
        let width = ((w + i32::from(t.ends)) as f32 / zoom) as i32;
        let height = (f64::from(h as f32) + 2.0) as f32;
        let height = (height / zoom) as i32;
        t.box_half = (height >> 1) as i16;
        t.box_h = height as i16;
        Sizes { width, height, half: ((h + 4) / 2) << 4, down: (h + 4) * 0x10 }
    }

    /// a58080: token `c`'s tag at its corner: the anchor on its ring at the corner's angle, the offsets.
    pub(super) fn place_tag(&mut self, c: usize) {
        let s = self.tag_sizes(c);
        let sine = crate::traced_tables::sine();
        let t = &mut self.tokens[c];
        let angle = u16::from(t.corner).wrapping_mul(0x4000).wrapping_add(0x2000);
        t.anchor = [
            sine[((i32::from(angle) + 0x4000) >> 4 & 0xfff) as usize] * t.radius + t.pos[0],
            t.pos[1] - sine[usize::from(angle >> 4)] * t.radius,
            0.0,
            1.0,
        ];
        let (across, down) = if t.corner & 4 == 0 { (0, 0) } else { (s.down as i16, s.half as i16) };
        let w = t.name_w;
        match t.corner & 3 {
            0 => {
                t.off = [down, -across];
                t.off_4a = 0xb;
                t.text_dy = -0x12;
            }
            1 => {
                t.off = [-down, -across];
                t.off_4a = -(w + 10);
                t.text_dy = -0x12;
            }
            2 => {
                t.off = [-down, across];
                t.off_4a = -(w + 10);
                t.text_dy = 0;
            }
            _ => {
                t.off = [down, across];
                t.off_4a = 0xb;
                t.text_dy = 0;
            }
        }
    }

    /// a482d0: the box token `c`'s tag takes on the screen (x0, y0, x1, y1; x0 1e11 when behind the eye).
    fn tag_box(&mut self, c: usize) -> [f32; 4] {
        let s = self.tag_sizes(c);
        let t = self.tokens[c];
        let a = t.anchor;
        let ay = f32::from_bits(0x3f8a_aaab);
        let w = a[2] + 512.0 * a[3];
        if w <= 0.0 {
            return [1e11, 0.0, 0.0, 0.0];
        }
        let px = 512.0 * a[0] + 2048.0 * w;
        let py = 512.0 * ay * a[1] + 2048.0 * w;
        let q = 1.0 / w;
        let zoom = self.zoom;
        let x = f32::from(t.off[0] >> 4) / zoom + q * px;
        let y = f32::from(t.off[1] >> 4) / zoom + q * py;
        let width = (10.0 / f64::from(zoom) + f64::from(s.width)) as i32 as f32;
        let height = s.height as f32;
        match t.corner & 3 {
            0 => [x, y - height, width + x, y],
            1 => [x - width, y - height, x, y],
            2 => [x - width, y, x, y + height],
            _ => [x, y, x + width, y + height],
        }
    }

    /// a5a4b0: each tag from its first corner on, moved round its token while it covers one placed before it
    /// (from the character's on); then again against all the others.
    pub(super) fn relayout_tags(&mut self) {
        for c in 0..7 {
            self.tokens[c].corner = 0;
            self.place_tag(c);
        }
        let mut boxes = [[0.0f32; 4]; 7];
        let next = |c: usize| if c + 1 > 6 { 0 } else { c + 1 };
        let mut c = usize::from(self.chr).min(6);
        for k in 0..7 {
            boxes[k] = self.tag_box(c);
            loop {
                if !(0..k).any(|i| overlaps(&boxes[k], &boxes[i])) {
                    break;
                }
                self.tokens[c].corner += 1;
                self.place_tag(c);
                boxes[k] = self.tag_box(c);
                if self.tokens[c].corner >= 7 {
                    break;
                }
            }
            c = next(c);
        }
        let mut c = usize::from(self.chr).min(6);
        for k in 0..7 {
            loop {
                if !(0..7).any(|i| i != k && overlaps(&boxes[k], &boxes[i])) {
                    break;
                }
                self.tokens[c].corner += 1;
                self.place_tag(c);
                boxes[k] = self.tag_box(c);
                if self.tokens[c].corner >= 7 {
                    break;
                }
            }
            c = next(c);
        }
    }

    /// a4b790: the tags of the tokens on the grid and in front of the eye: the character's orange, the others
    /// grey (12288_19), a point toward the token and the body under the name; the names to draw after them.
    pub(super) fn draw_tags(&mut self) -> Vec<LabelText> {
        let mut out = Vec::new();
        let sine = crate::traced_tables::sine();
        let t = self.turn;
        let m = camera_matrix(
            sine[((t >> 4) & 0xfff) as usize],
            sine[(((t + 0x4000) >> 4) & 0xfff) as usize],
            [self.camera[0], self.camera[1]],
            self.zoom,
        );
        for c in 0..7 {
            let tk = self.tokens[c];
            if tk.radius <= 0.0 {
                continue;
            }
            // The tag's anchor through the fixed projection, whole pixels.
            let Some(g) = hd::project16(tk.anchor[0], tk.anchor[1], tk.anchor[2]) else { continue };
            let sx = ((g[0] >> 4) - 0x800) as f32;
            let side = tk.corner & 3;
            let sy = if side == 0 || side == 2 {
                (tk.pos[0] - sx) + tk.pos[1]
            } else {
                tk.pos[1] - (tk.pos[0] - sx)
            };
            // 6526a0(2): through the grid camera onto the menu's screen.
            let p = [-(sx * 3.75), -(sy * 2.8125), 1.0, 1.0];
            let clip: [f32; 4] = std::array::from_fn(|i| (0..4).map(|k| m[i][k] * p[k]).sum());
            let (mut nx, mut ny) = (clip[0] / clip[3], clip[1] / clip[3]);
            if clip[3] < 0.0 {
                nx = -nx;
                ny = -ny;
            }
            let ox = (f64::from(nx) * 512.0 * 0.5) as i32;
            let oy = (f64::from(-ny) * 416.0 * 0.5) as i32;
            let mut x = ox + 0x100;
            let mut y = oy + 0xd0;
            if tk.off[0] != 0 {
                x += i32::from(tk.off[0] >> 4);
            }
            if tk.off[1] != 0 {
                y += i32::from(tk.off[1] >> 4);
            }
            let current = c == usize::from(self.chr);
            let w = i32::from(tk.ends) + i32::from(tk.name_w);
            let (mut u, v, text_y) = match side {
                0 => (0.25f32, 0.185_546_88f32, 0x13),
                1 => {
                    x += -7 - w;
                    (0.514_648_44, 0.185_546_88, 0x13)
                }
                2 => {
                    x += -7 - w;
                    (0.514_648_44, 0.119_140_625, 1)
                }
                _ => (0.25, 0.119_140_625, 1),
            };
            if side < 2 {
                y -= 0x13;
            }
            let left = if current {
                if u > 0.5 {
                    u = 0.764_648_44;
                    true
                } else {
                    u = 0.0;
                    false
                }
            } else {
                u >= 0.5
            };
            let v1 = (f64::from(v) + 0.050_781_25) as f32;
            let quad = |x0: f32, x1: f32, u0: f32, u1: f32| -> [hd::Corner; 4] {
                let rgba = [0x80; 4];
                let (y0, y1) = (y as f32, (y + 0x13) as f32);
                [
                    hd::Corner { x: x0, y: y0, u: u0, v, rgba },
                    hd::Corner { x: x1, y: y0, u: u1, v, rgba },
                    hd::Corner { x: x0, y: y1, u: u0, v: v1, rgba },
                    hd::Corner { x: x1, y: y1, u: u1, v: v1, rgba },
                ]
            };
            let (xf, wf) = (x as f32, w as f32);
            if left {
                let ue = (f64::from(u) + 0.209_960_94) as f32;
                let ur = (f64::from(u) + 0.236_328_125) as f32;
                self.hd.element(5, &quad(wf + xf, xf + 7.0 + wf, ue, ur), None);
                self.hd.element(5, &quad(wf + xf, xf, ue, u), None);
            } else {
                let ua = (f64::from(u) + 0.026_367_187_5) as f32;
                let ub = (f64::from(u) + 0.236_328_125) as f32;
                self.hd.element(5, &quad(xf, xf + 7.0, u, ua), None);
                self.hd.element(5, &quad((w + 7) as f32 + xf, xf + 7.0, ub, ua), None);
            }
            // The name, centred over the body (with the point's 7 on the right-hand tags).
            let tw = self.name_text_widths[c];
            let dx = if side == 1 || side == 2 {
                (f64::from(w as f32 - tw as f32) * 0.5) as i32
            } else {
                (f64::from(w as f32 - tw as f32) * 0.5 + 7.0) as i32
            };
            out.push(LabelText {
                name: self.names[c].clone(),
                at: [(x + dx) as f32, (i32::from(tk.text_dy) + text_y + y) as f32],
                alpha: self.alpha,
            });
        }
        out
    }
}

/// a49270 / a57000: two boxes meet (either behind the eye: not).
fn overlaps(a: &[f32; 4], b: &[f32; 4]) -> bool {
    if a[0] == 1e11 || b[0] == 1e11 {
        return false;
    }
    let (lo, hi) = if b[0] <= a[0] {
        if a[0] <= b[0] {
            return spans(a[1], a[3], b[1], b[3]);
        }
        (a[0], b[2])
    } else {
        (b[0], a[2])
    };
    if hi < lo {
        return false;
    }
    spans(a[1], a[3], b[1], b[3])
}

/// a57000: two spans meet.
fn spans(p1: f32, p2: f32, p3: f32, p4: f32) -> bool {
    let (mut hi, mut lo) = (p2, p3);
    if p3 <= p1 {
        if p1 <= p3 {
            return true;
        }
        lo = p1;
        hi = p4;
    }
    hi >= lo
}
