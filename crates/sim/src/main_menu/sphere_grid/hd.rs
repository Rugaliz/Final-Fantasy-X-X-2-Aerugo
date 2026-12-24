//! The remaster's grid geometry: the layer manager's buffers ([ccc838], made by 681c10 per kind) that the game
//! writes quads into (graphicDrawUIAbmapElement 63e930) and the renderer draws: kinds 0, 1, 2, 3, 8, 9, 0xc, 10, 7,
//! 4 under the grid's perspective camera, kind 5 under its orthographic one, 6, 0xd, 0xe flat with the menu.
//!
//! Positions are the HD space of the 2D layer (x · 3.75 − 960, y · 2.5961537 − 540, z 1); colours the game's
//! integers / 255; v flipped (the images are stored bottom-up).

use std::sync::Arc;

/// The grid's textures (menu/abmap/datNN/tex/d3d11), by the texture set (0 dat00, 2 dat12 the Expert's).
pub fn texture(name: &str, set: u8) -> String {
    let dir =
        if set == 2 && matches!(name, "13568_19" | "10000_19" | "14400_19") { "dat12" } else { "dat00" };
    format!("ffx_data/gamedata/ps3data/menu/abmap/{dir}/tex/d3d11/{name}.dds.phyre")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
    pub uv: [f32; 2],
}

/// A sub-mesh (0x6c bytes): its texture (none: "NoTexture"), vertices, indices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub texture: Option<String>,
    pub verts: Vec<Vertex>,
    pub indices: Vec<u16>,
}

/// A corner of an element quad as the game passes it (8 words: x, y, u, v floats; r, g, b, a integers).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Corner {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub rgba: [i32; 4],
}

/// The kinds (graphicDrawUIElement 684cd0), and the pad icons' own buffer (+0xac / +0xc4: kind 6's elements named
/// "pad_icon" while a pad is in use, 6e6450) after them.
pub const KINDS: usize = 16;
pub const PAD_ICONS: usize = 15;

/// The render objects in the order the renderer draws them, with their effect: the grid camera's (0–9), the
/// orthographic camera's (10), the flat ones (11–14).
pub const OBJECTS: [(u8, &str); 15] = [
    (0, "menudefaultshaderntnb"),
    (1, "menudefaultshader"),
    (2, "menudefaultshader"),
    (3, "menudefaultshader"),
    (8, "menudefaultshaderntztest"),
    (9, "abmapshadercone"),
    (0xc, "menudefaultshader"),
    (10, "abmapshaderwave"),
    (7, "menudefaultshaderntztest"),
    (4, "menudefaultshaderntztest"),
    (5, "menudefaultshader"),
    (0xd, "optimizedfontshader"),
    (6, "menudefaultshader"),
    (0xe, "optimizedfontshader"),
    (PAD_ICONS as u8, "menudefaultshader"),
];

/// The buffers, a list of sub-meshes per kind. A kind nobody writes stays the one a picture already has (shared, not
/// copied: the whole board is some 77,000 corners).
#[derive(Debug, Clone, PartialEq)]
pub struct Buffers {
    pub kinds: Vec<Arc<Vec<Mesh>>>,
}

impl Buffers {
    /// 681c10: each kind's sub-meshes and their textures (`set` the texture set; `language` the language type,
    /// which picks the node pictures' sheet: AIO, AIO_fr (2), AIO_es (3), AIO_it (5), menu_cn's (0xb)).
    pub fn new(set: u8, language: u32) -> Buffers {
        let t = |n: &str| Some(texture(n, set));
        let mesh = |texture: Option<String>| Mesh { texture, ..Mesh::default() };
        let mut kinds = vec![Vec::new(); KINDS];
        kinds[0] = vec![mesh(None)];
        kinds[1] = vec![mesh(t("13568_19"))];
        kinds[2] = vec![mesh(t("10000_19"))];
        let cn = |p: String| p.replacen("ps3data/menu/", "ps3data/menu_cn/", 1);
        let sheet = match language {
            2 => texture("aio_fr", 0),
            3 => texture("aio_es", 0),
            5 => texture("aio_it", 0),
            0xb => cn(texture("aio", 0)),
            _ => texture("aio", 0),
        };
        let marks = if language == 0xb { cn(texture("14400_19", set)) } else { texture("14400_19", set) };
        kinds[3] = vec![mesh(Some(sheet)), mesh(Some(marks))];
        kinds[4] = vec![mesh(None)];
        kinds[5] = vec![mesh(t("12288_19"))];
        let menu = |n: &str| Some(format!("ffx_data/gamedata/ps3data/menu/d3d11/{n}.dds.phyre"));
        kinds[6] = vec![
            mesh(t("12288_19")),
            mesh(menu("icon")),
            mesh(menu("face_ply")),
            mesh(menu("keyboard_icon")),
        ];
        kinds[7] = vec![mesh(None)];
        kinds[8] = vec![mesh(None)];
        kinds[9] = vec![mesh(t("lines"))];
        kinds[10] = vec![mesh(t("14336_19"))];
        kinds[0xb] = vec![mesh(None), mesh(None), mesh(None), mesh(None)];
        kinds[0xc] = vec![mesh(t("lines"))];
        kinds[0xd] = vec![mesh(None)];
        kinds[0xe] = vec![mesh(None)];
        kinds[PAD_ICONS] = vec![mesh(None)];
        Buffers { kinds: kinds.into_iter().map(Arc::new).collect() }
    }

    /// A kind's sub-meshes to write.
    pub fn kind_mut(&mut self, kind: usize) -> &mut Vec<Mesh> {
        Arc::make_mut(&mut self.kinds[kind])
    }

    /// 6851d0's clears and the per-frame ones: a kind's sub-meshes emptied.
    pub fn clear(&mut self, kind: usize) {
        if self.kinds[kind].iter().all(|m| m.verts.is_empty() && m.indices.is_empty()) {
            return;
        }
        for m in self.kind_mut(kind).iter_mut() {
            m.verts.clear();
            m.indices.clear();
        }
    }

    /// graphicDrawUIAbmapElement (63e930): a quad into a kind's buffer (kinds 6 / 0xb pick the sub-mesh by the
    /// texture's name: "face" 2, "keyboard_icon" 3, "icon" 1; "stone" and "mes" move the UVs).
    pub fn element(&mut self, kind: usize, quad: &[Corner; 4], name: Option<&str>) {
        let mut q = *quad;
        let mut sub = 0;
        if kind == 6 || kind == 0xb {
            let has = |s: &str| name.is_some_and(|n| n.contains(s));
            if has("face") {
                sub = 2;
            } else if has("keyboard_icon") {
                sub = 3;
            } else if has("pad_icon") {
            } else if has("icon") {
                sub = 1;
            } else if has("stone") {
                // (6843a0 sets the stone's colour from the corners; the UVs are the atlas's stone.)
                let uv = [
                    (0.495_117_2, 0.378_906_25),
                    (0.745_117_2, 0.378_906_25),
                    (0.495_117_2, 0.628_906_25),
                    (0.745_117_2, 0.628_906_25),
                ];
                for (c, (u, v)) in q.iter_mut().zip(uv) {
                    c.u = u;
                    c.v = v;
                }
            } else if has("mes") {
                for c in q.iter_mut() {
                    c.u += 0.534_179_7;
                    c.v -= 0.156_25;
                }
            }
        } else if self.kinds[kind].len() > 1 {
            sub = 0;
        }
        let Some(m) = self.kind_mut(kind).get_mut(sub) else { return };
        let base = m.verts.len() as u16;
        for c in &q {
            m.verts.push(Vertex {
                pos: [c.x * 3.75 - 960.0, c.y * 2.596_153_7 - 540.0, 1.0],
                color: c.rgba.map(|v| v as f32 / 255.0),
                uv: [c.u, 1.0 - c.v],
            });
        }
        m.indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }
}

/// The fixed projection the grid builds its picture with (+0x113e0: the view-screen matrix of 93d960 — distance
/// 512, aspect 1 × 1.0833334, centre 2048 — over a translation (0, 0, 512)): a grid point to GS units.
pub fn project(x: f32, y: f32) -> [f32; 2] {
    let ay = f32::from_bits(0x3f8a_aaab);
    let (m00, m11) = (512.0f32, 512.0 * ay);
    let w = 512.0f32;
    let q = 1.0 / w;
    let px = (f64::from(m00) * f64::from(x) + 2048.0 * f64::from(w)) as f32;
    let py = (f64::from(m11) * f64::from(y) + 2048.0 * f64::from(w)) as f32;
    [(f64::from(q) * f64::from(px)) as f32, (f64::from(q) * f64::from(py)) as f32]
}

/// A point at grid (x, y, z) through the fixed projection, in GS units ×16 as integers (the corners' rounding).
pub fn project16(x: f32, y: f32, z: f32) -> Option<[i32; 2]> {
    let ay = f32::from_bits(0x3f8a_aaab);
    let w = z + 512.0;
    if w <= 0.0 {
        return None;
    }
    let px = (512.0 * f64::from(x) + 2048.0 * f64::from(w)) as f32;
    let py = (f64::from(512.0 * ay) * f64::from(y) + 2048.0 * f64::from(w)) as f32;
    let q = 1.0 / w;
    let (sx, sy) = ((f64::from(q) * f64::from(px)) as f32, (f64::from(q) * f64::from(py)) as f32);
    Some([(f64::from(sx) * 16.0) as i32, (f64::from(sy) * 16.0) as i32])
}

/// An an2 picture's first frame: its quad (corners in 1/16 units: top-left, top-right, bottom-left,
/// bottom-right), its texture rectangle (u, v, w, h in 1/4096) and texture word.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub quad: [[i16; 2]; 4],
    pub uv: [i16; 4],
    pub tex: u32,
    /// Its colour (the data's +4 says where).
    pub rgba: Option<[u8; 4]>,
}

impl Picture {
    /// From an an2 file's data (the file from its +0x10 on).
    pub fn read(d: &[u8]) -> Option<Picture> {
        let s = |at: usize| d.get(at..at + 2).map(|b| i16::from_le_bytes([b[0], b[1]]));
        let tex = u32::from_le_bytes(d.get(0x10..0x14)?.try_into().ok()?);
        let colour_at = u32::from_le_bytes(d.get(4..8)?.try_into().ok()?) as usize;
        Some(Picture {
            quad: [[s(0x20)?, s(0x22)?], [s(0x24)?, s(0x26)?], [s(0x28)?, s(0x2a)?], [s(0x2c)?, s(0x2e)?]],
            uv: [s(0x30)?, s(0x32)?, s(0x34)?, s(0x36)?],
            tex,
            rgba: d.get(colour_at..colour_at + 4).and_then(|c| c.try_into().ok()),
        })
    }

    /// DrawProfileMenu's fix of the one picture drawn 160 wide (sphe001 / ussphe001; the game writes it into
    /// the file as loaded, so it stays for the rest of the run): its right side to 180, its bottom to 186.
    pub fn needs_fix(&self) -> bool {
        self.quad[1][0] == 0xa0
    }

    pub fn fixed(mut self) -> Picture {
        self.quad[1][0] = 0xb4;
        self.quad[2][1] = 0xba;
        self.quad[3] = [0xb4, 0xba];
        self
    }

    /// Its size in pixels (+0xf834: the bottom-right corner less the top-left, / 16).
    pub fn size(&self) -> (i16, i16) {
        let d = |a: i16, b: i16| ((i32::from(a) - i32::from(b)) >> 4) as i16;
        (d(self.quad[3][0], self.quad[0][0]), d(self.quad[3][1], self.quad[0][1]))
    }

    /// The UVs of its corners (1/4096 units).
    pub fn corner_uvs(&self) -> [(f32, f32); 4] {
        let k = 0.000_244_140_62;
        let (u0, v0) = (f32::from(self.uv[0]) * k, f32::from(self.uv[1]) * k);
        let (u1, v1) = (u0 + f32::from(self.uv[2]) * k, v0 + f32::from(self.uv[3]) * k);
        [(u0, v0), (u1, v0), (u0, v1), (u1, v1)]
    }
}

/// a4ce20's move of a PS2 texture page's UVs into the HD atlas (10000_19), by the page (the texture word's low
/// 14 bits; 0x3500 is 10000's own).
fn atlas_uv(page: u32, (u, v): (f32, f32)) -> (f32, f32) {
    match page {
        0x3000 => (u * 0.5 + 0.5, v - 0.25),
        10000 => (u * 0.25 + 0.75, v * 0.5 + 0.5),
        0x2f00 => (u * 0.5 + 0.375, v),
        0x3200 => (u * 0.5, v),
        0x3600 => (u * 0.125 + 0.875, v * 0.25 + 0.25),
        _ => (u, v),
    }
}

/// a4ce20: the clusters (kind 2): each its picture (maho00–07 by kind) at its place, grey at full alpha.
pub fn clusters(b: &mut Buffers, clusters: &[super::layout::Cluster], pictures: &[Option<Picture>]) {
    b.clear(2);
    for c in clusters {
        let Some(Some(p)) = pictures.get(usize::from(c.kind)) else {
            log::error!("GAP: the sphere grid's cluster picture {} is missing", c.kind);
            continue;
        };
        let mut page = p.tex & 0x3fff;
        if page == 0x3500 {
            page = 10000;
        }
        let uvs = p.corner_uvs();
        let mut quad = [Corner::default(); 4];
        let mut ok = true;
        for (k, q) in quad.iter_mut().enumerate() {
            let [ax, ay] = p.quad[k];
            let at = project16(
                f32::from(c.x) + f32::from(ax) * 0.0625,
                f32::from(c.y) + f32::from(ay) * 0.0625,
                f32::from(c.z),
            );
            let Some(g) = at else {
                ok = false;
                break;
            };
            let [x, y] = menu_xy(g);
            let (u, v) = atlas_uv(page, uvs[k]);
            *q = Corner { x, y, u, v, rgba: [0x40, 0x40, 0x40, 0x80] };
        }
        if ok {
            b.element(2, &quad, None);
        }
    }
}

/// The lattice of the ground (a47630): 21 × 18 points from (−2560, −2336) by 256, projected, ×16 as integers.
pub fn lattice() -> Vec<[i32; 2]> {
    let mut out = Vec::with_capacity(21 * 18);
    let mut y = -2336.0f32;
    while y <= 2080.0 {
        let mut x = -2560.0f32;
        while x <= 2560.0 {
            let p = project(x, y);
            out.push([(f64::from(p[0]) * 16.0) as i32, (f64::from(p[1]) * 16.0) as i32]);
            x += 256.0;
        }
        y += 256.0;
    }
    out
}

/// A lattice point in the 2D layer's frame (GS units / 16 − 2048, centred on 256, 208).
fn menu_xy(p: [i32; 2]) -> [f32; 2] {
    [(p[0] as f32 * 0.0625 - 2048.0) + 256.0, (p[1] as f32 * 0.0625 - 2048.0) + 208.0]
}

/// The cells the ground covers (+0x12e60: 17 rows of 20; a47630 sets them all).
pub const CELLS: (usize, usize) = (17, 20);

/// a497b0: the ground (kind 1): a quad a cell, grey at half alpha; above the top row and right of the last column
/// a cell more, mirrored.
pub fn ground(b: &mut Buffers, lattice: &[[i32; 2]], cells: &[bool]) {
    b.clear(1);
    let at = |r: usize, c: usize| lattice[r * 21 + c];
    for r in 0..CELLS.0 {
        for c in 0..CELLS.1 {
            if !cells[r * CELLS.1 + c] {
                continue;
            }
            let (p0, p1, p2, p3) = (at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1));
            let corner = |p: [i32; 2], u: f32, v: f32| {
                let [x, y] = menu_xy(p);
                Corner { x, y, u, v, rgba: [0x80, 0x80, 0x80, 0x40] }
            };
            let uvs = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
            let quad = |ps: [[i32; 2]; 4]| std::array::from_fn(|k| corner(ps[k], uvs[k].0, uvs[k].1));
            b.element(1, &quad([p0, p1, p2, p3]), None);
            if r == 0 {
                let up =
                    [[p0[0], p0[1] * 2 - p2[1]], [p1[0], p1[1] * 2 - p3[1]], [p2[0], p0[1]], [p3[0], p1[1]]];
                b.element(1, &quad(up), None);
            }
            if c == CELLS.1 - 1 {
                let right =
                    [[p1[0], p0[1]], [p1[0] * 2 - p0[0], p1[1]], [p3[0], p2[1]], [p3[0] * 2 - p2[0], p3[1]]];
                b.element(1, &quad(right), None);
            }
        }
    }
}

/// The wave layers' UVs at frame `f` (a49f10 / a4ac20): two layers a cell, scrolling over 512 frames.
fn wave_uvs(f: u32) -> [[(f32, f32); 4]; 2] {
    let f4 = (f & 0x1ff) as f32 * 0.003_906_25 - 1.0;
    let f6 = f4 + 2.0;
    let f5 = 1.0 - f4;
    let f3 = f5 + 0.5;
    [
        [(f4, f4), (f6, f4), (f4, f6), (f6, f6)],
        [(f5, f3), (f5 + 2.0, f3), (f5, f3 + 2.0), (f5 + 2.0, f3 + 2.0)],
    ]
}

/// a49f10: the wave (kind 10): two quads a cell, white at full alpha.
pub fn wave(b: &mut Buffers, lattice: &[[i32; 2]], cells: &[bool], frame: u32) {
    b.clear(10);
    let uvs = wave_uvs(frame);
    let at = |r: usize, c: usize| lattice[r * 21 + c];
    for r in 0..CELLS.0 {
        for c in 0..CELLS.1 {
            if !cells[r * CELLS.1 + c] {
                continue;
            }
            let ps = [at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1)];
            for layer in uvs {
                let quad = std::array::from_fn(|k| {
                    let [x, y] = menu_xy(ps[k]);
                    Corner { x, y, u: layer[k].0, v: layer[k].1, rgba: [0x80; 4] }
                });
                b.element(10, &quad, None);
            }
        }
    }
}

/// a4ac20: each frame the wave's UVs move on (written into the buffer as it is).
pub fn wave_frame(b: &mut Buffers, frame: u32) {
    let uvs = wave_uvs(frame);
    for m in b.kind_mut(10).iter_mut() {
        for (i, v) in m.verts.iter_mut().enumerate() {
            let (u, w) = uvs[(i / 4) % 2][i % 4];
            v.uv = [u, 1.0 - w];
        }
    }
}

/// a4b260: the black ground under it all (kind 0): one quad far past the screen (the screen's size / 0.1).
pub fn backdrop(b: &mut Buffers, screen: (f32, f32)) {
    b.clear(0);
    let (w, h) = (screen.0 / 0.1, screen.1 / 0.1);
    let m = &mut b.kind_mut(0)[0];
    for p in [[-w, -h], [-w, h], [w, h], [w, -h]] {
        m.verts.push(Vertex { pos: [p[0], p[1], 1.0], color: [0.0, 0.0, 0.0, 1.0], uv: [0.0, 0.0] });
    }
    m.indices.extend([0, 1, 3, 3, 1, 2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lattice_centres_the_grid() {
        let l = lattice();
        assert_eq!(l.len(), 21 * 18);
        // Grid (0, 0) is the lattice's column 10 at y −2336 + 256·k: x 2048 · 16.
        assert_eq!(l[10][0], 2048 * 16);
        assert_eq!(menu_xy([2048 * 16, 2048 * 16]), [256.0, 208.0]);
    }
}

/// A point of a link's line (6 floats): where it is and the two sides' normals (n, −n).
pub type LinePoint = [f32; 6];

/// The grid's way of a vector's length (the squares stored, y² + x², the root) plus 0.
fn length(dx: f32, dy: f32) -> f32 {
    let (x2, y2) = (dx * dx, dy * dy);
    let sum = y2 + x2;
    f64::from(sum.abs()).sqrt() as f32
}

/// A unit vector the grid's way (1 / (length + 0), each part times it).
fn unit(dx: f32, dy: f32) -> [f32; 2] {
    let k = (1.0 / f64::from(length(dx, dy))) as f32;
    [(f64::from(k) * f64::from(dx)) as f32, (f64::from(k) * f64::from(dy)) as f32]
}

/// a581f0: a straight line between two nodes, each end pulled in by its node's radius.
fn straight(p0: [f32; 2], p1: [f32; 2], r0: f32, r1: f32) -> Vec<LinePoint> {
    let d = unit(p1[0] - p0[0], p1[1] - p0[1]);
    let a = [
        (f64::from(p0[0]) + f64::from(r0) * f64::from(d[0])) as f32,
        (f64::from(p0[1]) + f64::from(d[1]) * f64::from(r0)) as f32,
    ];
    let b = [
        (f64::from(p1[0]) - f64::from(r1) * f64::from(d[0])) as f32,
        (f64::from(p1[1]) - f64::from(d[1]) * f64::from(r1)) as f32,
    ];
    vec![[a[0], a[1], d[1], -d[0], -d[1], d[0]], [b[0], b[1], d[1], -d[0], -d[1], d[0]]]
}

/// a57710: a line bending round node `c`: an arc from p0 to p1 (the angle the short way, each end in by its
/// node's radius as arc length; the distance from `c` eased), in 2–6 steps by its length / 20; each point's
/// normal is that of its two segments' directions summed.
fn curved(p0: [f32; 2], p1: [f32; 2], c: [f32; 2], r0: f32, r1: f32) -> Vec<LinePoint> {
    const PI: f64 = std::f32::consts::PI as f64;
    const TAU: f64 = std::f32::consts::TAU as f64;
    let e0 = [p0[0] - c[0], p0[1] - c[1]];
    let a0 = f64::from(e0[1]).atan2(f64::from(e0[0])) as f32;
    let e1 = [p1[0] - c[0], p1[1] - c[1]];
    let a1 = f64::from(e1[1]).atan2(f64::from(e1[0])) as f32;
    let d0 = length(e0[0], e0[1]);
    let d1 = length(e1[0], e1[1]);
    let mut d = (f64::from(a1) - f64::from(a0)) as f32;
    if a0 > a1 {
        if f64::from(d) < -PI {
            d = (f64::from(d) + TAU) as f32;
        }
    } else if f64::from(d) > PI {
        d = (f64::from(d) - TAU) as f32;
    }
    let (k0, k1) = (f64::from(r0) / f64::from(d0), f64::from(r1) / f64::from(d1));
    let (start, sweep) = if d > 0.0 {
        ((f64::from(a0) + k0) as f32, (f64::from(d) - k0 - k1) as f32)
    } else {
        ((f64::from(a0) - k0) as f32, (f64::from(d) + k0 + k1) as f32)
    };
    let l = ((f64::from(d1) + f64::from(d0)) * f64::from(sweep)) as f32;
    let n = ((f64::from(l.abs()) / 20.0) as i32 as i16).clamp(2, 6);
    let k = (1.0 / f64::from(f32::from(n + 1))) as f32;
    let da = (f64::from(sweep) * f64::from(k)) as f32;
    let dr = ((f64::from(d1) - f64::from(d0)) * f64::from(k)) as f32;
    let sine = crate::traced_tables::sine();
    let mut pts = vec![p0];
    let (mut a, mut r) = (start, d0);
    for _ in 0..n + 2 {
        let ang = ((f64::from(a) * 32768.0) / PI) as i32 as u16;
        let cos = sine[((u32::from(ang) + 0x4000) >> 4 & 0xfff) as usize];
        let sin = sine[usize::from(ang >> 4)];
        pts.push([
            (f64::from(r) * f64::from(cos) + f64::from(c[0])) as f32,
            (f64::from(sin) * f64::from(r) + f64::from(c[1])) as f32,
        ]);
        r = (f64::from(r) + f64::from(dr)) as f32;
        a = (f64::from(a) + f64::from(da)) as f32;
    }
    pts.push(p1);
    (1..pts.len() - 1)
        .map(|i| {
            let u = unit(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
            let v = unit(pts[i + 1][0] - pts[i][0], pts[i + 1][1] - pts[i][1]);
            let s = [(f64::from(v[0]) + f64::from(u[0])) as f32, (f64::from(v[1]) + f64::from(u[1])) as f32];
            let m = unit(s[0], s[1]);
            [pts[i][0], pts[i][1], m[1], -m[0], -m[1], m[0]]
        })
        .collect()
}

/// a5a800: every link's line (a5b4c0: a node's place and its picture's half width, whole units).
pub fn lines(layout: &super::layout::Layout, radius: &dyn Fn(u16) -> f32) -> Vec<Vec<LinePoint>> {
    let at =
        |n: u16| layout.nodes.get(usize::from(n)).map_or([0.0, 0.0], |p| [f32::from(p.x), f32::from(p.y)]);
    layout
        .links
        .iter()
        .map(|l| {
            let (p0, p1) = (at(l.a), at(l.b));
            let (r0, r1) = (radius(l.a), radius(l.b));
            if l.anchor == super::layout::NONE {
                straight(p0, p1, r0, r1)
            } else {
                curved(p0, p1, at(l.anchor), r0, r1)
            }
        })
        .collect()
}

/// A line point through the fixed projection (+0x113e0, then over its w) and its normals (+0x114e0: the view
/// screen with no centre, over the point's w), as GS units ×16: the point, ±n, ±2n, ±4n.
fn ribbon_point(p: &LinePoint, zoom: f32) -> Option<[[i32; 2]; 7]> {
    let g = project16(p[0], p[1], 0.0)?;
    let ay = f32::from_bits(0x3f8a_aaab);
    let w = 512.0f32;
    // The far offsets are spread for the zoom (a51720 / a521a0: zoom · 0.6 + 0.1).
    let d = (f64::from(zoom) * 0.600_000_023_841_857_9 + 0.100_000_001_490_116_1) as f32;
    let whole = |v: f32| (f64::from(v) * 16.0) as i32;
    let spread = |v: f32| (f64::from(whole(v) as f32) / f64::from(d)) as i32;
    // A normal through the projection without its place (+0x114e0) over the point's w.
    let side = |nx: f32, ny: f32| {
        let n = [
            (f64::from(512.0 * nx) / f64::from(w)) as f32,
            (f64::from(512.0 * ay * ny) / f64::from(w)) as f32,
        ];
        let n2 = [n[0] + n[0], n[1] + n[1]];
        let n4 = [n2[0] + n2[0], n2[1] + n2[1]];
        [
            [whole(n[0]) + g[0], whole(n[1]) + g[1]],
            [spread(n2[0]) + g[0], spread(n2[1]) + g[1]],
            [spread(n4[0]) + g[0], spread(n4[1]) + g[1]],
        ]
    };
    let a = side(p[2], p[3]);
    let b = side(p[4], p[5]);
    Some([g, a[0], a[1], a[2], b[0], b[1], b[2]])
}

/// How a link is drawn (a4b4b0): not travelled by the character (a51720), or travelled (a521a0) in the
/// character's colour (its cell of the lines sheet), the link just walked brightening with the walk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinkLook {
    Plain,
    Travelled { cell: (u8, u8), brightness: f32 },
}

/// The characters' cells of the lines sheet (a4b4b0's words: column, row).
pub const LINK_CELLS: [(u8, u8); 7] = [(1, 0), (2, 0), (0, 0), (0, 1), (2, 1), (1, 1), (3, 0)];

/// a51720 / a521a0: a link's ribbon, a quad a segment into kinds 9 and 0xc.
pub fn link(b: &mut Buffers, line: &[LinePoint], look: LinkLook, zoom: f32) {
    let pts: Vec<[[i32; 2]; 7]> = line.iter().map_while(|p| ribbon_point(p, zoom)).collect();
    for s in pts.windows(2) {
        let (p, q) = (s[0], s[1]);
        let quad = |a: [i32; 2],
                    b2: [i32; 2],
                    c: [i32; 2],
                    d: [i32; 2],
                    uv: [(f32, f32); 4],
                    rgba: [i32; 4]|
         -> [Corner; 4] {
            let ps = [a, b2, c, d];
            std::array::from_fn(|k| {
                let [x, y] = menu_xy(ps[k]);
                Corner { x, y, u: uv[k].0, v: uv[k].1, rgba }
            })
        };
        match look {
            LinkLook::Plain => {
                let grey = [0x40, 0x40, 0x40, 0x80];
                let (u0, u1) = (0.031_25, 0.109_375);
                b.element(
                    9,
                    &quad(
                        p[2],
                        q[2],
                        p[5],
                        q[5],
                        [(u0, 0.125), (u1, 0.125), (u0, 0.234_375), (u1, 0.234_375)],
                        grey,
                    ),
                    None,
                );
                b.element(
                    0xc,
                    &quad(
                        p[2],
                        q[2],
                        p[5],
                        q[5],
                        [(u0, 0.0), (u1, 0.0), (u0, 0.109_375), (u1, 0.109_375)],
                        grey,
                    ),
                    None,
                );
            }
            LinkLook::Travelled { cell, brightness } => {
                let v = (brightness as f64) as i32;
                let rgba = [v; 4];
                let (cu, cv) = (f64::from(cell.0), f64::from(cell.1));
                let u0 = ((cu * 12.0 + 13.0) * 0.015_625) as f32;
                let u1 = ((cu * 12.0 + 20.0) * 0.015_625) as f32;
                let v9 = (((cv * 20.0 + 12.0) * 0.015_625) as f32, ((cv * 20.0 + 19.0) * 0.015_625) as f32);
                let vc = (((cv * 20.0) * 0.015_625) as f32, ((cv * 20.0 + 11.0) * 0.015_625) as f32);
                b.element(
                    9,
                    &quad(p[2], q[2], p[5], q[5], [(u0, v9.0), (u1, v9.0), (u0, v9.1), (u1, v9.1)], rgba),
                    None,
                );
                b.element(
                    0xc,
                    &quad(p[3], q[3], p[6], q[6], [(u0, vc.0), (u1, vc.0), (u0, vc.1), (u1, vc.1)], rgba),
                    None,
                );
            }
        }
    }
}

/// An omd model as the dots use it (op1_md_draw_eiabm_sphe in the remaster: a quad, not the model): its first
/// primitive's three vertex colours and the two vertices that make the quad's corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DotModel {
    pub colours: [[u8; 4]; 3],
    pub v0: [i16; 2],
    pub v1: [i16; 2],
}

impl DotModel {
    /// +4 the primitive (+0x10 colours, +0x1e / +0x20 the vertices' indices), +8 the vertices (6 bytes each).
    pub fn read(d: &[u8]) -> Option<DotModel> {
        let u32_at =
            |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let (prim, verts) = (u32_at(4)?, u32_at(8)?);
        let c = |k: usize| -> Option<[u8; 4]> {
            d.get(prim + 0x10 + k * 4..prim + 0x14 + k * 4)?.try_into().ok()
        };
        let v = |i: usize| -> Option<[i16; 2]> {
            let at = verts + i * 6;
            Some([
                i16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]),
                i16::from_le_bytes([*d.get(at + 2)?, *d.get(at + 3)?]),
            ])
        };
        Some(DotModel {
            colours: [c(0)?, c(1)?, c(2)?],
            v0: v(usize::from(*d.get(prim + 0x1e)?))?,
            v1: v(usize::from(*d.get(prim + 0x20)?))?,
        })
    }
}

/// A dot's look (the parameter block op1_md_draw_eiabm_sphe reads): its colour (none: hidden) and depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub center: [f32; 2],
    pub scale: f32,
    pub rgba: [u8; 4],
    pub z: f32,
}

/// The dots' kind and slots: node · 7 + character.
pub const DOTS: usize = 7;

/// op1_md_draw_eiabm_sphe (the remaster's half): the dot as a quad in its slot of kind 7 (−10000 away when its
/// alpha is 0); the corners from the model's two vertices scaled for the screen (1920 × 1080 over 512 × 416).
pub fn dot(b: &mut Buffers, model: &DotModel, slot: usize, d: &Dot) {
    let m = &mut b.kind_mut(7)[0];
    if m.verts.len() < (slot + 1) * 4 {
        m.verts.resize((slot + 1) * 4, Vertex { pos: [0.0; 3], color: [0.0; 4], uv: [0.0; 2] });
        while m.indices.len() < (slot + 1) * 6 {
            let q = (m.indices.len() / 6 * 4) as u16;
            m.indices.extend([q, q + 1, q + 2, q + 2, q + 1, q + 3]);
        }
    }
    let k = 0.007_812_5f32;
    let tint = d.rgba.map(|c| f32::from(c) * k);
    let colour = |c: [u8; 4]| -> [f32; 4] { std::array::from_fn(|i| f32::from(c[i]) * tint[i] / 255.0) };
    let cs = [
        colour(model.colours[0]),
        colour(model.colours[1]),
        colour(model.colours[2]),
        colour(model.colours[2]),
    ];
    let (w, h) = (1920.0f32, 1080.0f32);
    let (kx, ky) = (w * 0.001_953_125, h / 416.0);
    let sy = if d.scale == 0.0 { 1.0 } else { d.scale };
    let sx = (ky * 4.0 * sy) / (kx * 3.0);
    let (hx, hy) = (w * 0.5, h * 0.5);
    let corner = |sign: f32, v: [i16; 2]| -> [f32; 3] {
        if d.rgba[3] == 0 {
            return [-10000.0, -10000.0, d.z];
        }
        [
            kx * (d.center[0] + sign * f32::from(v[0]) * sx) - hx,
            ky * (d.center[1] + sign * f32::from(v[1]) * sy) - hy,
            d.z,
        ]
    };
    let ps = [corner(1.0, model.v0), corner(-1.0, model.v1), corner(1.0, model.v1), corner(-1.0, model.v0)];
    for (i, (p, c)) in ps.into_iter().zip(cs).enumerate() {
        m.verts[slot * 4 + i] = Vertex { pos: p, color: c, uv: [0.0, 0.0] };
    }
}

/// The colours of the dots (DAT c8659c activated, c86644 not), by character.
pub const DOT_ON: [[u8; 4]; 7] = [
    [0x30, 0x90, 0xc0, 0x80],
    [0x90, 0x90, 0xc0, 0x80],
    [0xc0, 0x30, 0x00, 0x80],
    [0x30, 0x30, 0xc0, 0x80],
    [0xc0, 0x90, 0x30, 0x80],
    [0x90, 0x30, 0xc0, 0x80],
    [0x30, 0xc0, 0x30, 0x80],
];
pub const DOT_OFF: [[u8; 4]; 7] = [
    [0x1e, 0x2b, 0x31, 0x80],
    [0x2b, 0x2b, 0x31, 0x80],
    [0x31, 0x1e, 0x18, 0x80],
    [0x1e, 0x1e, 0x31, 0x80],
    [0x31, 0x2b, 0x1e, 0x80],
    [0x2b, 0x1e, 0x31, 0x80],
    [0x1e, 0x31, 0x1e, 0x80],
];

/// The activated dots' pulse (a505e0 / a50ed0 / a50b50): 0x6c − trunc(−96 · 0.15 · sin(phase)).
pub fn dot_brightness(order: u16, frames: u32) -> u8 {
    let s = crate::traced_tables::sine()
        [(((frames << 11).wrapping_add(u32::from(order)) as i32 >> 4) & 0xfff) as usize];
    let v = (-96.0 * (f64::from(0.15f32) * f64::from(s))) as i32;
    (0x6c - v) as u8
}

/// A grid point through the fixed projection, in the 2D layer's frame (the matrix's place over its w).
pub fn project_menu(x: f32, y: f32) -> [f32; 2] {
    project_menu_z(x, y, 0.0)
}

/// The same at height `z` (w = z + 512).
pub fn project_menu_z(x: f32, y: f32, z: f32) -> [f32; 2] {
    let ay = f32::from_bits(0x3f8a_aaab);
    let w = f64::from(z) + 512.0;
    let px = 512.0 * f64::from(x) + 2048.0 * w;
    let py = f64::from(512.0 * ay) * f64::from(y) + 2048.0 * w;
    [((px / w) - 2048.0 + 256.0) as f32, ((py / w) - 2048.0 + 208.0) as f32]
}

/// a5b230: a panel's seven dot places round it (its picture's half width + 3 away, a seventh of a turn apart);
/// none (0x1000) for a panel that raises nothing or is a lock.
pub fn ring(width: i16, raises: u16) -> Option<[[i16; 2]; 7]> {
    if raises == 0 || raises & 0x8000 != 0 {
        return None;
    }
    let r = (f64::from(width >> 1) + 3.0) as f32;
    let sine = crate::traced_tables::sine();
    let mut a = 0.0f32;
    let mut out = [[0i16; 2]; 7];
    for o in out.iter_mut() {
        let k = a as i32;
        let s = sine[((k >> 4) & 0xfff) as usize];
        let c = sine[(((k + 0x4000) >> 4) & 0xfff) as usize];
        *o = [
            (f64::from(s) * f64::from(r)) as i32 as i16,
            ((f64::from(c) * f64::from(r)) as i32 as i16).wrapping_neg(),
        ];
        a = (f64::from(a) + 9_362.286_132_812_5) as f32;
    }
    Some(out)
}

/// 684b00: a PS2 texture page's UVs in the node pictures' sheet (kind 3's first sub-mesh); any other page (0, 0).
fn sheet_uv(page: u32, u: f32, v: f32) -> (f32, f32) {
    match page {
        0x3700 => (u * 0.5, v * 0.25),
        0x3720 => (u * 0.5, v * 0.25 + 0.25),
        0x3740 => (u * 0.5 + 0.5, v * 0.25),
        0x3760 => (u * 0.5, v * 0.5 + 0.5),
        0x37a0 => (u * 0.5 + 0.5, v * 0.5 + 0.5),
        _ => (0.0, 0.0),
    }
}

/// Where DrawProfileMenu puts a picture: its matrix's place over w in the 2D layer's frame, and its +0x2c (0: 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub center: [f32; 2],
    pub scale: f32,
}

/// DrawProfileMenu (7f49e0): an an2 picture as a quad at `place` (its corners / 15, x narrowed for the screen),
/// its colour times `tint` / 128 (alpha / 128 again), z 1; the UVs moved into the node pictures' sheet when
/// `sheet`.
pub fn sprite(p: &Picture, place: Place, tint: [u8; 4], sheet: bool) -> [Vertex; 4] {
    let (w, h) = (1920.0f32, 1080.0f32);
    let (kx, ky) = (w * 0.001_953_125, h / 416.0);
    let sy = if place.scale == 0.0 { 1.0 } else { place.scale };
    let sx = (ky * 4.0 * sy) / (kx * 3.0);
    let (hx, hy) = (w * 0.5, h * 0.5);
    let pic = p.rgba.unwrap_or_else(|| {
        log::error!("GAP: a sphere grid picture has no colour");
        [0; 4]
    });
    let k = 0.007_812_5f32;
    let c = |i: usize| f32::from(pic[i]) * f32::from(tint[i]) * k;
    let color = [c(0) / 255.0, c(1) / 255.0, c(2) / 255.0, c(3) * k];
    let q = 0.000_244_140_62f32;
    let u0 = f32::from(p.uv[0]) * q;
    let v0 = 1.0 - f32::from(p.uv[1]) * q;
    let u1 = f32::from(p.uv[2]) * q + u0;
    let v1 = v0 - f32::from(p.uv[3]) * q;
    let uvs = [(u0, v0), (u1, v0), (u0, v1), (u1, v1)];
    let page = p.tex & 0x3fff;
    std::array::from_fn(|i| {
        let [ax, ay] = p.quad[i];
        let x = kx * (place.center[0] + (sx * f32::from(ax)) / 15.0) - hx;
        let y = ky * (place.center[1] + (f32::from(ay) * sy) / 15.0) - hy;
        let (u, v) = if sheet { sheet_uv(page, uvs[i].0, uvs[i].1) } else { uvs[i] };
        Vertex { pos: [x, y, 1.0], color, uv: [u, v] }
    })
}

impl Buffers {
    /// A quad's indices on a sub-mesh's vertex count, the count up by four (`verts` written there, else the
    /// vertices left as they were: here zeros).
    pub fn append_quad(&mut self, kind: usize, sub: usize, verts: Option<[Vertex; 4]>) {
        let m = &mut self.kind_mut(kind)[sub];
        let base = m.verts.len() as u16;
        m.indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        m.verts.extend(verts.unwrap_or([Vertex { pos: [0.0; 3], color: [0.0; 4], uv: [0.0; 2] }; 4]));
    }

    /// A quad's vertices into slot `slot` of a sub-mesh (its indices as they are).
    pub fn set_quad(&mut self, kind: usize, sub: usize, slot: usize, verts: [Vertex; 4]) {
        let m = &mut self.kind_mut(kind)[sub];
        match m.verts.get_mut(slot * 4..slot * 4 + 4) {
            Some(v) => v.copy_from_slice(&verts),
            None => log::error!("GAP: the sphere grid's kind {kind} has no quad {slot} to write"),
        }
    }
}

/// The light a lit model gets (a657c0 with flag 0x40): the model's own matrix (row-vector, 16 floats: its rows'
/// directions normalised turn the normals), the grid's four lights (+0x11520: place, strength), their colours
/// (+0x11560, a row each) and the strength of it all / 128 (the parameter block's +0x4d).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub local: [f32; 16],
    pub lights: [[f32; 4]; 4],
    pub colours: [[f32; 4]; 4],
    pub strength: u8,
}

/// How a657c0 draws a model: at `place` (its x, y times the scale, x narrowed for the screen), its colours times
/// `tint` / 128, at depth `z`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelDraw {
    pub place: Place,
    pub tint: [u8; 4],
    pub z: f32,
    pub lit: Option<Lighting>,
}

/// FFXVu0ApplyMatrix: a row vector through a matrix (out[i] = Σ v[j] · m[j][i]).
fn apply(m: &[f32; 16], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i] * v[3])
}

/// The lit colour of one vertex (a657c0's light block): the four lights' pull on the turned normal (each light's
/// way over its distance squared, times its strength), none below 0, through the colours, none below 0, times
/// the strength / 128.
fn light_vertex(l: &Lighting, pos: [i16; 3], normal: [i16; 3]) -> [f32; 3] {
    let p = apply(&l.local, [f32::from(pos[0]), f32::from(pos[1]), f32::from(pos[2]), 1.0]);
    // The model's turn: its rows normalised (the place row as it is).
    let mut turn = [0.0f32; 16];
    for j in 0..3 {
        let r = &l.local[j * 4..j * 4 + 4];
        let inv = 1.0 / ((f64::from(r[0] * r[0] + r[1] * r[1] + r[2] * r[2])).sqrt() as f32);
        turn[j * 4..j * 4 + 4].copy_from_slice(&[inv * r[0], inv * r[1], inv * r[2], r[3]]);
    }
    let pull: [[f32; 4]; 4] = std::array::from_fn(|c| {
        let li = l.lights[c];
        let (dx, dy, dz) = (li[0] - p[0], li[1] - p[1], li[2] - p[2]);
        let q = dz * dz + dy * dy + dx * dx + 0.0;
        [(li[3] * dx) / q, (dy * li[3]) / q, (dz * li[3]) / q, 0.0]
    });
    let mut m = [0.0f32; 16];
    for j in 0..3 {
        for (c, t) in pull.iter().enumerate() {
            m[j * 4 + c] = turn[j * 4 + 2] * t[2] + t[0] * turn[j * 4] + t[1] * turn[j * 4 + 1];
        }
    }
    m[12..16].copy_from_slice(&l.local[12..16]);
    let k = 0.000_244_140_62f32;
    let n = [f32::from(normal[0]) * k, f32::from(normal[1]) * k, f32::from(normal[2]) * k, 0.0];
    let each = apply(&m, n).map(|v| v.max(0.0));
    let mut colours = [0.0f32; 16];
    for (c, row) in l.colours.iter().enumerate() {
        colours[c * 4..c * 4 + 4].copy_from_slice(row);
    }
    let s = f32::from(l.strength) * 0.007_812_5;
    let out = apply(&colours, each).map(|v| v.max(0.0) * s);
    [out[0], out[1], out[2]]
}

/// a657c0: an omd model into a kind's first sub-mesh ("NoTexture"): +4 its groups (a 16-byte head: +1 the
/// primitives' kind, +2 how many), +8 its vertices (x, y, z: 6 bytes), +0xc its normals (the same, / 4096), +0x10
/// how many primitives in all. Kinds 0 / 1 triangles (20 / 28 bytes: three colours, three vertices; 1 three
/// normals and lit), 4 / 5 quads (24 / 32 bytes: four colours, four vertices; 5 four normals and lit); 2, 3, 6, 7
/// passed over (32, 40, 40, 48 bytes). Positions are x, y only, flat at `z`.
pub fn model(b: &mut Buffers, kind: usize, d: &[u8], m: &ModelDraw) {
    let u32_at = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let u16_at = |at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (Some(groups), Some(verts), Some(normals), Some(total)) =
        (u32_at(4), u32_at(8), u32_at(0xc), u16_at(0x10))
    else {
        log::error!("GAP: a sphere grid model's head did not read");
        return;
    };
    let vec3 = |table: usize, i: u16| -> [i16; 3] {
        let at = table + usize::from(i) * 6;
        let s = |o: usize| d.get(at + o..at + o + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]));
        [s(0), s(2), s(4)]
    };
    let (w, h) = (1920.0f32, 1080.0f32);
    let (kx, ky) = (w * 0.001_953_125, h / 416.0);
    let sy = if m.place.scale == 0.0 { 1.0 } else { m.place.scale };
    let sx = (ky * 4.0 * sy) / (kx * 3.0);
    let (hx, hy) = (w * 0.5, h * 0.5);
    let tint = m.tint.map(|c| f32::from(c) * 0.007_812_5);
    let lit = m.lit;
    let mut left = i32::from(total as i16);
    let mut at = groups;
    let mesh = &mut b.kind_mut(kind)[0];
    while left > 0 {
        let (Some(&kind_of), Some(count)) = (d.get(at + 1), u16_at(at + 2)) else {
            log::error!("GAP: a sphere grid model's group at {at:#x} did not read");
            return;
        };
        let count = count as i16;
        let mut p = at + 0x10;
        let (corners, stride, lit_kind): (usize, usize, bool) = match kind_of {
            0 => (3, 0x14, false),
            1 => (3, 0x1c, true),
            4 => (4, 0x18, false),
            5 => (4, 0x20, true),
            2 => (0, 0x20, false),
            3 | 6 => (0, 0x28, false),
            7 => (0, 0x30, false),
            _ => {
                log::error!("GAP: a sphere grid model has primitives of kind {kind_of}");
                return;
            }
        };
        for _ in 0..count.max(0) {
            if corners > 0 {
                let base = mesh.verts.len() as u16;
                let idx_at = p + corners * 4;
                for c in 0..corners {
                    let vi = u16_at(idx_at + c * 2).unwrap_or(0);
                    let v = vec3(verts, vi);
                    let col = d.get(p + c * 4..p + c * 4 + 4).unwrap_or(&[0; 4]);
                    let mut colour: [f32; 4] = std::array::from_fn(|i| f32::from(col[i]) * tint[i]);
                    if lit_kind && let Some(l) = &lit {
                        let n = vec3(normals, u16_at(idx_at + 8 + c * 2).unwrap_or(0));
                        let light = light_vertex(l, v, n);
                        for i in 0..3 {
                            colour[i] *= light[i];
                        }
                    }
                    mesh.verts.push(Vertex {
                        pos: [
                            kx * (m.place.center[0] + f32::from(v[0]) * sx) - hx,
                            ky * (m.place.center[1] + sy * f32::from(v[1])) - hy,
                            m.z,
                        ],
                        color: colour.map(|c| c / 255.0),
                        uv: [0.0, 0.0],
                    });
                }
                if corners == 3 {
                    mesh.indices.extend([base, base + 1, base + 2]);
                } else {
                    mesh.indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
                }
            }
            p += stride;
        }
        left -= i32::from(count);
        at = p;
    }
}

/// The kinds emptied every frame (6390c0 → 6853d0, the half the frame writes): 4, 5, 6 (and 0xb), 0xd, 0xe, the
/// pad icons.
pub const PER_FRAME: [usize; 7] = [4, 5, 6, 0xb, 0xd, 0xe, PAD_ICONS];

/// a4c460 (the remaster's half, 63eee0): the fade, a black quad over the whole 512 × 416 screen into kind 6
/// (12288_19's corner u 0.76171875–0.830078, v 0.5175781–0.5859375), its alpha `level` · 2.
pub fn fade(b: &mut Buffers, level: i32, set: u8) {
    let (u0, v0, u1, v1) =
        (0.761_718_75, 0.517_578_1, f32::from_bits(0x3f54_8000), f32::from_bits(0x3f16_0000));
    let rgba = [0, 0, 0, level * 2];
    // 63eee0's corners: top-left, bottom-left, top-right, bottom-right.
    let quad = [
        Corner { x: 0.0, y: 0.0, u: u0, v: v0, rgba },
        Corner { x: 0.0, y: 416.0, u: u0, v: v1, rgba },
        Corner { x: 512.0, y: 0.0, u: u1, v: v0, rgba },
        Corner { x: 512.0, y: 416.0, u: u1, v: v1, rgba },
    ];
    b.element(6, &quad, Some(&texture("12288_19", set)));
}
