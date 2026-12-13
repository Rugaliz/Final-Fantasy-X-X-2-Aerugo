//! The character engine's walk mesh and ground step, as the original runs them.
//!
//! The mesh is the map package's walk-mesh section (the MAP1 header names it): a scale (+0xc ÷ 10), int16
//! vertices (x, y, z, pad) and the triangles of group 0 (0x10 bytes: three vertex indices, the three
//! neighbours across edges 0–1, 1–2 and 2–0 (−1: none), and an attribute word). Positions are worked in mesh
//! units (game units × scale).
//!
//! A body's ground step, every frame for bodies that follow the ground (flag bit 0x80 of +0x194 clear): its
//! position goes to mesh units (+0x3c); with no triangle yet it finds the one under it (the nearest floor at
//! or below the point among the triangles containing it, else the last one containing it); then it walks
//! towards position + velocity across the triangles' edges (into a neighbour when the neighbour is not closed
//! to the body and its floor is not more than the step height above the body; at most ten crossings),
//! sliding along the crossed edge when it stops (up to four tries, then it stays where it was); it keeps the triangle (+0x824), its
//! attribute word (+0x828; none: 0xfffe0000), the triangle's vertices (+0x8c…), the ground normal (+0x7c) and
//! the ground height (+0x16c), and takes the new x and z. With no mesh the position moves by the velocity, the
//! ground height is 0 and the normal (0, −1, 0). Off the mesh (no triangle under it) a body moves by ten times its
//! velocity and its ground height stays, until it comes over a triangle.
//!
//! Whatever else asks for a body's ground (its shadow, the effects, the battle's places, the footsteps, the save's
//! place, 5072) reads what this step left in its record: nothing in the engine looks the ground up at another
//! point. 500b sets the ground height by hand until the next step.

use crate::chr::Chr;
use crate::chr::elements::normalize;

/// A walk-mesh triangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tri {
    pub v: [i16; 3],
    pub next: [i16; 3],
    pub attr: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WalkMesh {
    pub scale: f32,
    pub verts: Vec<[i16; 3]>,
    pub tris: Vec<Tri>,
    /// The walk-mesh shade switch: the mesh's version (the section's short at +4) is over 0x1202 (Sg_MapInit).
    pub shade: bool,
}

/// The body record's fields the ground step uses.
const POS: u32 = 0xc;
const VEL_X: u32 = 0x4c;
const VEL_Z: u32 = 0x54;
const MESH_POS: u32 = 0x3c;
const NORMAL: u32 = 0x7c;
const TRI_VERTS: u32 = 0x8c;
const GROUND: u32 = 0x16c;
const FLAGS: u32 = 0x194;
const TRIANGLE: u32 = 0x824;
const ATTR: u32 = 0x828;
/// The step height in mesh units per scale unit.
const STEP: f32 = 300.0;
const NO_ATTR: u32 = 0xfffe_0000;

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// __ftol2 (9497e0) with SSE2 there: cvttsd2si, toward zero, and 0x80000000 for what does not fit (an upright
/// triangle's height).
fn ftol(x: f64) -> i32 {
    if x > -2_147_483_649.0 && x < 2_147_483_648.0 { x as i32 } else { i32::MIN }
}

/// Which side of the edge a → b the point (x, z) lies on (≤ 0: inside for the triangles' winding).
fn edge(a: [i16; 3], b: [i16; 3], x: f32, z: f32) -> f64 {
    let (ax, az, bx, bz) = (i32::from(a[0]), i32::from(a[2]), i32::from(b[0]), i32::from(b[2]));
    // (The two products are stored as floats: past 2^24 they round, which decides points on an edge.)
    (f64::from(az - bz) * d(x) + f64::from(bx - ax) * d(z) + d((ax * bz) as f32)) - d((bx * az) as f32)
}

/// Which side of the line from the old position `o` to the target `p` vertex `v` lies on.
fn across(o: [f32; 2], p: [f32; 2], v: [i16; 3]) -> f64 {
    (d(o[0]) * d(p[1]) + (d(p[0]) - d(o[0])) * f64::from(v[2]) + (d(o[1]) - d(p[1])) * f64::from(v[0]))
        - d(o[1]) * d(p[0])
}

impl WalkMesh {
    /// The walk mesh of page `page` (the package's section `page + 2`) of a `mapout.vpa`.
    pub fn from_map_package(vpa: &[u8], page: usize) -> Option<WalkMesh> {
        let u32_at =
            |d: &[u8], at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let i16_at =
            |d: &[u8], at: usize| d.get(at..at + 2).map(|b| i16::from_le_bytes(b.try_into().unwrap()));
        if !vpa.starts_with(b"MAP1") {
            return None;
        }
        let d = vpa.get(u32_at(vpa, 0x18 + 4 * page).filter(|&o| o != 0)? as usize..)?;
        let scale = (f64::from(f32::from_bits(u32_at(d, 0xc)?)) / 10.0) as f32;
        let shade = i16_at(d, 4)? > 0x1202;
        let verts_at = u32_at(d, 0x18)? as usize;
        let group = u32_at(d, 0x1c)? as usize;
        let count = i16_at(d, group + 8)?.max(0) as usize;
        let tris_at = u32_at(d, group + 0xc)? as usize;
        let mut tris = Vec::with_capacity(count);
        let mut top = 0i16;
        for t in 0..count {
            let at = tris_at + t * 0x10;
            let v = [i16_at(d, at)?, i16_at(d, at + 2)?, i16_at(d, at + 4)?];
            top = top.max(v[0]).max(v[1]).max(v[2]);
            tris.push(Tri {
                v,
                next: [i16_at(d, at + 6)?, i16_at(d, at + 8)?, i16_at(d, at + 0xa)?],
                attr: u32_at(d, at + 0xc)?,
            });
        }
        let verts = (0..=top.max(0) as usize)
            .map(|i| {
                let at = verts_at + i * 8;
                Some([i16_at(d, at)?, i16_at(d, at + 2)?, i16_at(d, at + 4)?])
            })
            .collect::<Option<Vec<_>>>()?;
        Some(WalkMesh { scale, verts, tris, shade })
    }

    fn vert(&self, i: i16) -> [i16; 3] {
        usize::try_from(i).ok().and_then(|i| self.verts.get(i)).copied().unwrap_or([0; 3])
    }

    fn corners(&self, t: usize) -> [[i16; 3]; 3] {
        let v = self.tris[t].v;
        [self.vert(v[0]), self.vert(v[1]), self.vert(v[2])]
    }

    /// The triangle's unit normal: (v2 − v0) × (v1 − v0), normalised.
    pub fn normal(&self, t: usize) -> [f32; 4] {
        let [a, b, c] = self.corners(t);
        let e1 = [0, 1, 2].map(|k| (i32::from(b[k]) - i32::from(a[k])) as f32);
        let e2 = [0, 1, 2].map(|k| (i32::from(c[k]) - i32::from(a[k])) as f32);
        let n = [
            (d(e2[1]) * d(e1[2]) - d(e1[1]) * d(e2[2])) as f32,
            (d(e1[0]) * d(e2[2]) - d(e1[2]) * d(e2[0])) as f32,
            (d(e1[1]) * d(e2[0]) - d(e2[1]) * d(e1[0])) as f32,
            0.0,
        ];
        normalize(n)
    }

    /// The floor height of triangle `t` under (x, z) (mesh units; 83e040: each of the two sums and the result
    /// stored as a float).
    pub fn height(&self, x: f32, z: f32, t: usize) -> f32 {
        let n = self.normal(t);
        let a = self.corners(t)[0];
        let top = (d(n[1]) * f64::from(a[1]) + d(n[0]) * f64::from(a[0]) + d(n[2]) * f64::from(a[2])) as f32;
        let side = (d(z) * d(n[2]) + d(x) * d(n[0])) as f32;
        ((d(top) - d(side)) / d(n[1])) as f32
    }

    fn inside(&self, t: usize, x: f32, z: f32) -> bool {
        let [a, b, c] = self.corners(t);
        edge(a, b, x, z) <= 0.0 && edge(b, c, x, z) <= 0.0 && edge(c, a, x, z) <= 0.0
    }

    /// The triangle under `p` (mesh units): the nearest floor at or below the point among the triangles
    /// containing it, else the last one containing it.
    pub fn find(&self, p: [f32; 3]) -> Option<usize> {
        let (mut best, mut best_h, mut last) = (None, 0i32, None);
        for t in 0..self.tris.len() {
            if !self.inside(t, p[0], p[2]) {
                continue;
            }
            let h = ftol(d(self.height(p[0], p[2], t)));
            last = Some(t);
            if p[1] <= h as f32 && (best.is_none() || h < best_h) {
                best = Some(t);
                best_h = h;
            }
        }
        best.or(last)
    }

    /// Whether triangle `t` is closed to the body (its attribute's low 7 bits: 1 always, 2 to all but the
    /// player, 0xd by the body's flag bit 0x4 of +0x198, 0xe to the player; 0x30–0x3f through the scripts'
    /// remap table).
    fn closed(&self, t: usize, body: &Chr, is_player: bool, remap: &[u32; 64]) -> bool {
        let mut kind = self.tris[t].attr & 0x7f;
        loop {
            match kind {
                1 => return true,
                2 => return !is_player,
                0xd => return body.u32(0x198) >> 2 & 1 != 0,
                0xe => return is_player,
                0x30..=0x3f => kind = remap[kind as usize],
                _ => return false,
            }
        }
    }
}

/// The walk across the triangles' edges and the edge it stopped at.
struct Walk<'a> {
    mesh: &'a WalkMesh,
    crossings: u32,
    edge: Option<([i16; 3], [i16; 3])>,
}

impl Walk<'_> {
    /// From triangle `t` towards `p` (mesh units): Some(t) once inside a triangle, None when it stopped.
    fn go(&mut self, body: &mut Chr, p: [f32; 3], t: usize, is_player: bool, remap: &[u32; 64]) -> bool {
        let m = self.mesh;
        let tri = m.tris[t];
        let [a, b, c] = m.corners(t);
        let old = [body.f32(MESH_POS), body.f32(MESH_POS + 8)];
        let to = [p[0], p[2]];
        let mut side = 0;
        let mut next = -1i16;
        let mut stop = (a, b);
        let decided = 'pick: {
            if edge(a, b, p[0], p[2]) > 0.0 {
                side = 1;
                next = tri.next[0];
                stop = (a, b);
            }
            if edge(b, c, p[0], p[2]) > 0.0 {
                if side == 1 && across(old, to, b) < 0.0 {
                    break 'pick true;
                }
                next = tri.next[1];
                side = 2;
                stop = (b, c);
            }
            if edge(c, a, p[0], p[2]) <= 0.0 {
                if side == 0 {
                    for (k, v) in [a, b, c].iter().enumerate() {
                        for (j, x) in v.iter().enumerate() {
                            body.set_f32(TRI_VERTS + k as u32 * 0x10 + j as u32 * 4, f32::from(*x));
                        }
                    }
                    body.set_u16(TRIANGLE, t as u16);
                    return true;
                }
                break 'pick true;
            }
            if side == 1 && across(old, to, a) > 0.0 {
                break 'pick true;
            }
            if (side == 1 || side == 2) && across(old, to, c) < 0.0 {
                break 'pick true;
            }
            next = tri.next[2];
            stop = (c, a);
            true
        };
        let _ = decided;
        let open = next != -1 && !m.closed(next as usize, body, is_player, remap);
        if open || next == -1 {
            if self.crossings > 10 || next == -1 {
                self.edge = Some(stop);
                return false;
            }
            let n = next as usize;
            let ny = m.normal(n)[1];
            let step = STEP * m.scale;
            // (An upright neighbour is crossed whatever its height; so is one whose height is not a number.)
            let top = d(body.f32(MESH_POS + 4)) - d(step);
            let too_high = ny != 0.0 && d(m.height(p[0], p[2], n)) < top;
            if !too_high {
                self.crossings += 1;
                return self.go(body, p, n, is_player, remap);
            }
        }
        self.edge = Some(stop);
        false
    }
}

/// The slide along edge `e` from `old` to `to` (mesh units, x and z): the move turned into the edge's frame,
/// its part across the edge dropped, then pushed back a unit at a time while still on the outer side.
fn slide(e: ([i16; 3], [i16; 3]), old: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let dir = normalize([
        (i32::from(e.1[0]) - i32::from(e.0[0])) as f32,
        0.0,
        (i32::from(e.1[2]) - i32::from(e.0[2])) as f32,
        0.0,
    ]);
    let mv = [to[0] - old[0], 0.0, to[2] - old[2]];
    // The edge frame: columns (dir.x, 0, −dir.z), (0, 1, 0), (dir.z, 0, dir.x); its inverse is its transpose.
    let local = [
        (d(dir[0]) * d(mv[0]) + d(dir[2]) * d(mv[2])) as f32,
        mv[1],
        (d(dir[0]) * d(mv[2]) - d(dir[2]) * d(mv[0])) as f32,
    ];
    let back = |l: [f32; 3]| {
        [
            (d(dir[0]) * d(l[0]) - d(dir[2]) * d(l[2])) as f32,
            l[1],
            (d(dir[2]) * d(l[0]) + d(dir[0]) * d(l[2])) as f32,
        ]
    };
    let mut l = [local[0], local[1], 0.0];
    let mut s = back(l);
    while d(s[2]) * d(dir[0]) - d(s[0]) * d(dir[2]) > 0.0 {
        l[2] -= 1.0;
        s = back(l);
    }
    [s[0] + old[0], to[1], s[2] + old[2]]
}

/// The ground step of one body (see the module notes). `event` is the scene number (0x12a lifts body 1's
/// ground by one); `is_player` whether the body is the player's; `remap` the scripts' attribute remap table;
/// `refind` the engine's flag that makes bodies with flag bit 0x200 of +0x194 look their triangle up afresh
/// each frame without walking.
#[allow(clippy::too_many_arguments)]
pub fn ground_step(
    mesh: Option<&WalkMesh>,
    body: &mut Chr,
    id: u16,
    event: u16,
    is_player: bool,
    remap: &[u32; 64],
    refind: bool,
) {
    let pos = body.pos();
    let vel = [body.f32(VEL_X), body.f32(VEL_Z)];
    let Some(m) = mesh else {
        body.set_u32(ATTR, NO_ATTR);
        body.set_f32(POS, pos[0] + vel[0]);
        body.set_f32(POS + 8, pos[2] + vel[1]);
        body.set_f32(GROUND, 0.0);
        body.set_f32(NORMAL, 0.0);
        body.set_f32(NORMAL + 4, -1.0);
        body.set_f32(NORMAL + 8, 0.0);
        return;
    };
    let s = m.scale;
    let mesh_pos = [pos[0] * s, pos[1] * s, pos[2] * s];
    for (k, v) in mesh_pos.iter().enumerate() {
        body.set_f32(MESH_POS + k as u32 * 4, *v);
    }
    let forced = refind && body.u32(FLAGS) & 0x200 != 0;
    if forced {
        body.set_u16(TRIANGLE, 0xffff);
    }
    if body.u16(TRIANGLE) == 0xffff {
        let t = m.find(mesh_pos).map_or(0xffff, |t| t as u16);
        body.set_u16(TRIANGLE, t);
    }
    let start = body.u16(TRIANGLE);
    let mut target =
        [(d(mesh_pos[0]) + d(s) * d(vel[0])) as f32, 0.0, (d(s) * d(vel[1]) + d(mesh_pos[2])) as f32];
    if start == 0xffff {
        let k = if forced { 1.0 } else { 10.0 };
        body.set_f32(POS, (d(pos[0]) + d(vel[0]) * k) as f32);
        body.set_f32(POS + 8, (d(vel[1]) * k + d(pos[2])) as f32);
        return;
    }
    let mut tries = 0;
    if !forced {
        loop {
            let mut walk = Walk { mesh: m, crossings: 0, edge: None };
            let t = body.u16(TRIANGLE) as usize;
            if walk.go(body, target, t, is_player, remap) || (refind && body.u32(FLAGS) & 0x200 != 0) {
                break;
            }
            if body.u16(TRIANGLE) != 0xffff
                && let Some(e) = walk.edge
            {
                target = slide(e, mesh_pos, target);
            }
            tries += 1;
            body.set_u16(TRIANGLE, start);
            if tries > 3 {
                return;
            }
        }
    }
    let t = body.u16(TRIANGLE);
    let h = if t == 0xffff {
        body.set_u32(ATTR, NO_ATTR);
        0.0
    } else {
        body.set_u32(ATTR, m.tris[t as usize].attr);
        let n = m.normal(t as usize);
        for k in 0..3u32 {
            body.set_f32(NORMAL + k * 4, n[k as usize]);
        }
        m.height(target[0], target[2], t as usize)
    };
    let h = (d(h) / d(s)) as f32;
    let h = if event == 0x12a && id == 1 { h - 1.0 } else { h };
    body.set_f32(GROUND, h);
    body.set_f32(POS, (d(target[0]) / d(s)) as f32);
    body.set_f32(POS + 8, (d(target[2]) / d(s)) as f32);
}

/// A body's shade from the walk mesh (Ch_IdShadeCalc with the walk-mesh shade switch on, for bodies with flag
/// bit 0x40000 of +0x194): with d the distances from its mesh position (+0x3c) to its triangle's corners (+0x8c…)
/// and w = normalize(1 − normalize(d)), |w ⊙ shades / 31|, the shades being 5-bit fields of the attribute word's
/// bits 17–31 (+0x828). With no triangle (0xfffe0000) all three are 31, so the body is fully lit.
pub fn id_shade(body: &Chr) -> f32 {
    let length = |v: [f32; 3]| (d(v[0]) * d(v[0]) + d(v[1]) * d(v[1]) + d(v[2]) * d(v[2])).sqrt() as f32;
    let dist =
        |k: u32| length([0, 4, 8].map(|j| body.f32(TRI_VERTS + k * 0x10 + j) - body.f32(MESH_POS + j)));
    let near = normalize([dist(0), dist(1), dist(2), 0.0]);
    let w = normalize([1.0 - near[0], 1.0 - near[1], 1.0 - near[2], near[3]]);
    let bits = (body.u32(ATTR) as i32 >> 17) & 0x7fff;
    let lit = |k: usize| (f64::from(bits >> (5 * k) & 0x1f) / 31.0 * d(w[k])) as f32;
    length([lit(0), lit(1), lit(2)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chr::Block;

    /// A walk: the map, its page, where the body is placed, the velocity it keeps for 40 frames, then its place,
    /// its triangle, attribute word and shade (the bits of the floats).
    type Walked = (&'static str, usize, [f32; 3], [f32; 2], [u32; 3], u16, u32, u32);

    /// What the original's 83e5f0 and 834110 gave on the game's walk meshes, run offline
    /// (re/tools/emu/ground_walk.py rows): on Besaid, Kilika, Luca and the S.S. Liki a slope or stairs walked in
    /// full, a slide along the mesh's edge and a walk stopped at it.
    #[rustfmt::skip]
    const WALKS: [Walked; 18] = [
        ("bsil04", 0, [54.42, -100.75, -96.05], [1.893, -0.164], [0x4259e575, 0xbfe45c6f, 0xc2bef407], 372, 0xa35a0000, 0x3eddcb54), // stop: -100.8 to -1.8, 0.6 of 76
        ("bsil04", 0, [44.28, -69.79, 9.59], [-0.356, 1.866], [0x425979c6, 0xc28830b7, 0x4238c2d4], 42, 0xfff48200, 0x3f7cc9d2), // slide: -69.8 to -68.1, 38.0 of 76
        ("bsil04", 0, [32.83, -150.78, -25.41], [1.637, 0.965], [0x42c49eb9, 0xc101883d, 0x41530a42], 575, 0xffda0000, 0x3f5d1bcd), // climb: -150.8 to -8.1, 76.0 of 76
        ("bsil07", 0, [-11.71, 53.35, -299.63], [0.021, 1.9], [0xc12deb77, 0x3ff86d2b, 0xc35fa132], 10, 0xac9a0000, 0x3f0d2b78), // climb: 53.4 to 1.9, 76.0 of 76
        ("bsil07", 0, [-92.33, 10.43, -237.44], [-1.888, 0.212], [0xc2bfe553, 0x411df105, 0xc36b3199], 634, 0x84200000, 0x3f042108), // stop: 10.4 to 9.9, 4.3 of 76
        ("bsil07", 0, [43.77, 89.18, -381.36], [-1.356, -1.331], [0x41d38573, 0x42c89b0b, 0xc3cf9be9], 90, 0xfffe0000, 0x3f800000), // slide: 89.2 to 100.3, 38.0 of 76
        ("klyt00", 0, [-159.2, -24.76, -104.88], [-1.318, 1.368], [0xc31f8ac2, 0xc1c54df8, 0xc2d29d7d], 604, 0x9ce60000, 0x3f1ce73a), // stop: -24.8 to -24.7, 0.5 of 76
        ("klyt00", 0, [-70.28, -47.65, 444.66], [-1.756, 0.725], [0xc2bdba5b, 0xc263ef34, 0x43ecd485], 669, 0x9ce70000, 0x3f1ce73a), // slide: -47.6 to -57.0, 38.0 of 76
        ("klyt00", 0, [-84.14, -62.65, 494.99], [-0.196, 1.89], [0xc2b7f5d2, 0xc2ba1e10, 0x440ea5c6], 696, 0x9ce70000, 0x3f1ce73a), // climb: -62.6 to -93.1, 76.0 of 76
        ("klyt10", 0, [-1.67, -11.53, -182.11], [-1.869, -0.344], [0xc214b957, 0xc11ffa83, 0xc343deaa], 142, 0x63180000, 0x3ec6318d), // slide: -11.5 to -10.0, 38.1 of 76
        ("klyt10", 0, [51.16, 10.06, 208.95], [0.354, -1.867], [0x42515f53, 0x41203848, 0x434f1637], 289, 0xdef60000, 0x3f5ef7bd), // stop: 10.1 to 10.0, 2.2 of 76
        ("klyt10", 0, [-46.33, 9.34, 205.16], [0.769, -1.738], [0xc17fa964, 0xc120186a, 0x4308c781], 65, 0xc31c0000, 0x3ef1c685), // climb: 9.3 to -10.0, 74.8 of 76
        ("lchb02", 0, [226.36, -0.99, 270.69], [1.862, 0.377], [0x437e534f, 0xc06b9c73, 0x43749521], 450, 0xffe20000, 0x3f6f94ae), // slide: -1.0 to -3.7, 38.3 of 76
        ("lchb02", 0, [372.92, -35.09, 392.34], [0.461, -1.843], [0x43bb3ff9, 0xc20c5f94, 0x43c26457], 622, 0xfffe0000, 0x3f800000), // stop: -35.1 to -35.1, 3.9 of 76
        ("lchb02", 0, [333.96, -25.09, 513.07], [0.877, -1.686], [0x43b8851e, 0xc20c5f94, 0x43ded090], 501, 0xfffe0000, 0x3f800001), // climb: -25.1 to -35.1, 76.0 of 76
        ("slik02", 0, [15.39, -50.0, -50.83], [1.657, -0.93], [0x42415eb0, 0xc247fc2e, 0xc28b8b6d], 332, 0x84200000, 0x3f042108), // slide: -50.0 to -50.0, 38.0 of 76
        ("slik02", 0, [-36.5, -50.0, -72.69], [0.898, -1.674], [0xc2129cd4, 0xc247fc2e, 0xc2918b86], 714, 0x84200000, 0x3f042108), // stop: -50.0 to -50.0, 0.2 of 76
        ("slik02", 0, [-26.66, -50.0, 166.66], [0.65, 1.785], [0xbf28f689, 0xc26ff99d, 0x436e0f4d], 236, 0xfffe0000, 0x3f800000), // climb: -50.0 to -60.0, 76.0 of 76
    ];

    #[test]
    fn walks_the_games_meshes_as_the_original_does() {
        let Some(install) = aerugo_vfs::install_from_env() else {
            eprintln!("skipped: no game installation (AERUGO_GAME_DIR)");
            return;
        };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).unwrap();
        for (map, page, place, velocity, end, triangle, attr, shade) in WALKS {
            let path = format!("ffx_ps2/ffx/master/jppc/map/{}/{map}/bin/mapout.vpa", &map[..4]);
            let mesh = WalkMesh::from_map_package(&vfs.read(&path).unwrap(), page).unwrap();
            let mut body = Chr::allocate(1, Block::default());
            body.set_pos(place);
            for _ in 0..40 {
                body.set_f32(VEL_X, velocity[0]);
                body.set_f32(VEL_Z, velocity[1]);
                ground_step(Some(&mesh), &mut body, 1, 0, false, &[0; 64], false);
                // (A body of height mode 0 falls onto its ground.)
                body.set_u32(POS + 4, body.u32(GROUND));
            }
            let got = (body.pos().map(f32::to_bits), body.u16(TRIANGLE), body.u32(ATTR));
            assert_eq!(got, (end, triangle, attr), "{map} from {place:?}: at {:?}", body.pos());
            assert_eq!(id_shade(&body).to_bits(), shade, "{map} from {place:?}: shade {}", id_shade(&body));
        }
    }

    /// A square of two triangles, ten units wide at scale 10 (100 mesh units), sloping down 5 units along x.
    fn square() -> WalkMesh {
        let tri = |v, next| Tri { v, next, attr: 0x84200000 };
        WalkMesh {
            scale: 10.0,
            verts: vec![[0, 0, 0], [100, 50, 0], [100, 50, 100], [0, 0, 100]],
            tris: vec![tri([0, 2, 1], [1, -1, -1]), tri([0, 3, 2], [-1, -1, 0])],
            shade: true,
        }
    }

    fn step(mesh: Option<&WalkMesh>, body: &mut Chr, velocity: [f32; 2]) {
        body.set_f32(VEL_X, velocity[0]);
        body.set_f32(VEL_Z, velocity[1]);
        ground_step(mesh, body, 1, 0, false, &[0; 64], false);
    }

    /// No walk mesh: the body moves freely over a ground of height 0 and is fully lit.
    #[test]
    fn without_a_mesh_the_ground_is_flat() {
        let mut body = Chr::allocate(1, Block::default());
        body.set_pos([3.0, 7.0, 4.0]);
        body.set_f32(GROUND, 9.0);
        step(None, &mut body, [1.0, -2.0]);
        assert_eq!(body.pos(), [4.0, 7.0, 2.0]);
        assert_eq!((body.f32(GROUND), body.u32(ATTR), body.u16(TRIANGLE)), (0.0, NO_ATTR, 0xffff));
        assert_eq!([0, 4, 8].map(|k| body.f32(NORMAL + k)), [0.0, -1.0, 0.0]);
        assert!((id_shade(&body) - 1.0).abs() < 1e-6);
    }

    /// Off the mesh a body moves ten times its velocity and keeps its ground height until it is over a triangle.
    #[test]
    fn off_the_mesh_it_moves_tenfold() {
        let mesh = square();
        let mut body = Chr::allocate(1, Block::default());
        body.set_pos([-5.0, 0.0, 6.0]);
        body.set_f32(GROUND, 3.0);
        step(Some(&mesh), &mut body, [0.75, 0.0]);
        assert_eq!((body.pos(), body.f32(GROUND), body.u16(TRIANGLE)), ([2.5, 0.0, 6.0], 3.0, 0xffff));
        step(Some(&mesh), &mut body, [1.0, 0.0]);
        assert_eq!((body.pos(), body.u16(TRIANGLE)), ([3.5, 0.0, 6.0], 1));
        assert!((body.f32(GROUND) - 1.75).abs() < 1e-5);
    }

    /// A mesh of no triangles is a mesh all the same: no body finds ground on it (no map of the game has one).
    #[test]
    fn an_empty_mesh_is_not_no_mesh() {
        let mesh = WalkMesh { scale: 1.0, ..WalkMesh::default() };
        let mut body = Chr::allocate(1, Block::default());
        step(Some(&mesh), &mut body, [1.0, 0.0]);
        assert_eq!(body.pos(), [10.0, 0.0, 0.0]);
    }
}
