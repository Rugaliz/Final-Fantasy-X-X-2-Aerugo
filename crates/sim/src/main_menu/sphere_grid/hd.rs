//! The remaster's grid geometry: the layer manager's buffers ([ccc838], made by 681c10 per kind) that the game
//! writes quads into (graphicDrawUIAbmapElement 63e930) and the renderer draws: kinds 0, 1, 2, 3, 8, 9, 0xc, 10, 7,
//! 4 under the grid's perspective camera, kind 5 under its orthographic one, 6, 0xd, 0xe flat with the menu.
//!
//! Positions are the HD space of the 2D layer (x · 3.75 − 960, y · 2.5961537 − 540, z 1); colours the game's
//! integers / 255; v flipped (the images are stored bottom-up).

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

/// The kinds (graphicDrawUIElement 684cd0).
pub const KINDS: usize = 15;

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
    (6, "menudefaultshader"),
];

/// The buffers, a list of sub-meshes per kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Buffers {
    pub kinds: Vec<Vec<Mesh>>,
}

impl Buffers {
    /// 681c10: each kind's sub-meshes and their textures (`set` the texture set).
    pub fn new(set: u8) -> Buffers {
        let t = |n: &str| Some(texture(n, set));
        let mesh = |texture: Option<String>| Mesh { texture, ..Mesh::default() };
        let mut kinds = vec![Vec::new(); KINDS];
        kinds[0] = vec![mesh(None)];
        kinds[1] = vec![mesh(t("13568_19"))];
        kinds[2] = vec![mesh(t("10000_19"))];
        kinds[3] = vec![mesh(None), mesh(t("14400_19"))];
        kinds[4] = vec![mesh(None)];
        kinds[5] = vec![mesh(t("12288_19"))];
        kinds[6] = vec![mesh(t("12288_19")), mesh(None), mesh(None), mesh(None)];
        kinds[7] = vec![mesh(None)];
        kinds[8] = vec![mesh(None)];
        kinds[9] = vec![mesh(t("lines"))];
        kinds[10] = vec![mesh(t("14336_19"))];
        kinds[0xb] = vec![mesh(None), mesh(None), mesh(None), mesh(None)];
        kinds[0xc] = vec![mesh(None)];
        kinds[0xd] = vec![mesh(None)];
        kinds[0xe] = vec![mesh(None)];
        Buffers { kinds }
    }

    /// 6851d0's clears and the per-frame ones: a kind's sub-meshes emptied.
    pub fn clear(&mut self, kind: usize) {
        for m in self.kinds[kind].iter_mut() {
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
        let Some(m) = self.kinds[kind].get_mut(sub) else { return };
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
}

impl Picture {
    /// From an an2 file's data (the file from its +0x10 on).
    pub fn read(d: &[u8]) -> Option<Picture> {
        let s = |at: usize| d.get(at..at + 2).map(|b| i16::from_le_bytes([b[0], b[1]]));
        let tex = u32::from_le_bytes(d.get(0x10..0x14)?.try_into().ok()?);
        Some(Picture {
            quad: [[s(0x20)?, s(0x22)?], [s(0x24)?, s(0x26)?], [s(0x28)?, s(0x2a)?], [s(0x2c)?, s(0x2e)?]],
            uv: [s(0x30)?, s(0x32)?, s(0x34)?, s(0x36)?],
            tex,
        })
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
    for m in b.kinds[10].iter_mut() {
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
    let m = &mut b.kinds[0][0];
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
fn ribbon_point(p: &LinePoint) -> Option<[[i32; 2]; 7]> {
    let w = 512.0f32;
    let g = project16(p[0], p[1], 0.0)?;
    let side = |nx: f32, ny: f32, k: f32| {
        let x = ((f64::from(512.0 * nx) / f64::from(w)) as f32) * k;
        let y = ((f64::from(512.0 * ny) / f64::from(w)) as f32) * k;
        [(f64::from(x) * 16.0) as i32 + g[0], (f64::from(y) * 16.0) as i32 + g[1]]
    };
    Some([
        g,
        side(p[2], p[3], 1.0),
        side(p[2], p[3], 2.0),
        side(p[2], p[3], 4.0),
        side(p[4], p[5], 1.0),
        side(p[4], p[5], 2.0),
        side(p[4], p[5], 4.0),
    ])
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
pub fn link(b: &mut Buffers, line: &[LinePoint], look: LinkLook) {
    let pts: Vec<[[i32; 2]; 7]> = line.iter().map_while(ribbon_point).collect();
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
