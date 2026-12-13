//! The guide map's models: the pages of the map package's background stream (`YNGM`: rcbgLoad 921d60 case 0xb →
//! 9283b0 / 92b2f0) and the one made from the walk mesh of a scene that has none (rcbgGuideSetModelFromIdMap
//! 91d5e0). Trace: re/spec/guide-map.md.
//!
//! A model is headers of triangles (0x10 bytes: the kind at +1, the count at +2; then 0x14 bytes a triangle: three
//! colours, three indices) over shorts of 6 bytes, a box (+0x90 … +0xac) and a matrix of its own (+0xc0).

use crate::chr::elements::{IDENTITY, Mat};

/// The walk mesh's triangles a model may hold (91d5e0 refuses more).
const WALK_MESH_TRIANGLES: i32 = 0x1ff;
/// The headers of one model the remaster's draw takes (createGuildMapRenderDataBuffer 7133e0).
const HEADERS: usize = 0x1d;
/// rcbgGuideSetModelSub's alpha of every corner (928460).
const ALPHA: u8 = 0x80;

/// A triangle: its corners in the model's own units, and their colours (128 = full).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub corners: [[i16; 3]; 3],
    pub colours: [[u8; 4]; 3],
}

/// A guide map model.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// +0x10: bit 0 culled by the engine's camera (InitGuildMapRenderData), bit 2 its matrices not handed to it.
    pub flags: u32,
    /// +0x90 / +0xa0: the box (w 1).
    pub min: [f32; 4],
    pub max: [f32; 4],
    /// +0xc0: the model's own matrix (its scale).
    pub local: Mat,
    pub triangles: Vec<Triangle>,
    /// The remaster draws headers of kind 0 alone, and a model with any other not at all (7133e0, 717620).
    pub drawn: bool,
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u32(&self, at: usize) -> Option<u32> {
        self.0.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f32(&self, at: usize) -> Option<f32> {
        self.u32(at).map(f32::from_bits)
    }
    fn i16(&self, at: usize) -> Option<i16> {
        self.0.get(at..at + 2).map(|b| i16::from_le_bytes([b[0], b[1]]))
    }
    fn u8(&self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }
}

impl Model {
    /// A `YNGM` chunk's body (92b2f0): the flags, the data's size and the data (+0x14), then +0x20 (0x70 bytes, the
    /// draw block: its pointers, colours and kind are the draw's to set), the box, +0xb0 (0x10), the matrix (0x40)
    /// and +0x100 (0x40, the draw's too).
    pub fn read(chunk: &[u8]) -> Option<Model> {
        let b = Bytes(chunk);
        let flags = b.u32(0)?;
        let size = b.u32(4)? as usize;
        let data = Bytes(chunk.get(8..8 + size)?);
        let after = 8 + size;
        let box_at = after + 0x70;
        let local_at = box_at + 0x30;
        let vec4 = |at: usize| Some([b.f32(at)?, b.f32(at + 4)?, b.f32(at + 8)?, b.f32(at + 0xc)?]);
        let mut local = [0.0; 16];
        for (k, v) in local.iter_mut().enumerate() {
            *v = b.f32(local_at + 4 * k)?;
        }
        let (triangles, drawn) = read_triangles(&data)?;
        Some(Model { flags, min: vec4(box_at)?, max: vec4(box_at + 0x10)?, local, triangles, drawn })
    }

    /// rcbgGuideSetModelFromIdMap 91d5e0: the walk mesh flattened, from its section of the map package: every
    /// group's triangles in white (none when they are more than 0x1ff), its vertices' x and z over its scale (+0xc),
    /// in shorts over the largest coordinate / 4000.
    pub fn of_walk_mesh(section: &[u8]) -> Option<Model> {
        let b = Bytes(section);
        let d = f64::from;
        let groups = b.i16(6)?.max(0) as usize;
        let group_at = b.u32(0x1c)? as usize;
        let mut count = 0i32;
        for g in 0..groups {
            count += i32::from(b.i16(group_at + g * 0x10 + 8)?);
        }
        if count > WALK_MESH_TRIANGLES {
            // (rcPrint: the original says so and leaves the object with no model.)
            log::debug!("the guide map has no model: {count} walk-mesh triangles are too many");
            return None;
        }
        let vertices_at = b.u32(0x18)? as usize;
        let per_unit = (1.0 / d(b.f32(0xc)?)) as f32;
        let vertices = (0..b.i16(0xa)?.max(0) as usize)
            .map(|v| {
                let at = vertices_at + v * 8;
                let on = |c: i16| (f64::from(c) * d(per_unit)) as f32;
                Some([on(b.i16(at)?), 0.0, on(b.i16(at + 4)?), 0.0])
            })
            .collect::<Option<Vec<[f32; 4]>>>()?;
        let (min, max) = bounds(&vertices);
        // 921410: the largest coordinate of the box / 4000.
        let largest =
            [min[0], max[0], min[1], max[1], min[2], max[2]].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let unit = (d(largest) / 4000.0) as f32;
        let inverse = (1.0 / d(unit)) as f32;
        let shorts: Vec<[i16; 3]> = vertices
            .iter()
            .map(|v| std::array::from_fn(|k| ((d(v[k]) * d(inverse)) as f32) as i32 as i16))
            .collect();
        let mut triangles = Vec::with_capacity(count.max(0) as usize);
        for g in 0..groups {
            let at = group_at + g * 0x10;
            let list = b.u32(at + 0xc)? as usize;
            for t in 0..b.i16(at + 8)?.max(0) as usize {
                let mut corners = [[0; 3]; 3];
                for (k, c) in corners.iter_mut().enumerate() {
                    let v = b.i16(list + t * 0x10 + 2 * k)? as u16;
                    *c = shorts.get(usize::from(v)).copied()?;
                }
                triangles.push(Triangle { corners, colours: [[0xff, 0xff, 0xff, ALPHA]; 3] });
            }
        }
        // rcbgModelSetScale 928540: the shorts' unit · 10.
        let scale = (d(unit) * 10.0) as f32;
        let mut local = IDENTITY;
        (local[0], local[5], local[10]) = (scale, scale, scale);
        Some(Model { flags: 6, min, max, local, triangles, drawn: true })
    }

    /// rcBBoxGetCenter 9213d0 (+0x50; w 0).
    pub fn centre(&self) -> [f32; 4] {
        let d = f64::from;
        let mid = |k: usize| ((d(self.max[k]) + d(self.min[k])) * 0.5) as f32;
        [mid(0), mid(1), mid(2), 0.0]
    }

    /// rcbgGuideSetModelSub 91d880: the larger of the box's width and depth (+0x60).
    pub fn extent(&self) -> f32 {
        let width = self.max[0] - self.min[0];
        let depth = self.max[2] - self.min[2];
        if depth < width { width } else { depth }
    }
}

/// The box of these points (921530; rcBBoxInit leaves w 1).
fn bounds(points: &[[f32; 4]]) -> ([f32; 4], [f32; 4]) {
    let (mut min, mut max) = ([f32::MAX; 4], [-f32::MAX; 4]);
    for p in points {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min[3], max[3]) = (1.0, 1.0);
    (min, max)
}

/// The data's triangles: headers at +4, shorts at +8, +0x10 triangles in all. The alpha of every corner is 0x80
/// (928460 writes it over the file's).
fn read_triangles(data: &Bytes<'_>) -> Option<(Vec<Triangle>, bool)> {
    let shorts = data.u32(8)? as usize;
    let mut at = data.u32(4)? as usize;
    let mut left = i32::from(data.i16(0x10)?);
    let mut out = Vec::new();
    let mut headers = 0;
    while left > 0 {
        headers += 1;
        let count = data.i16(at + 2)?;
        if data.u8(at + 1)? != 0 || headers > HEADERS {
            return Some((Vec::new(), false));
        }
        at += 0x10;
        for _ in 0..count.max(0) {
            let mut t = Triangle { corners: [[0; 3]; 3], colours: [[0; 4]; 3] };
            for k in 0..3 {
                let c = at + 4 * k;
                t.colours[k] = [data.u8(c)?, data.u8(c + 1)?, data.u8(c + 2)?, ALPHA];
                let v = shorts + usize::from(data.i16(at + 0xc + 2 * k)? as u16) * 6;
                t.corners[k] = [data.i16(v)?, data.i16(v + 2)?, data.i16(v + 4)?];
            }
            out.push(t);
            at += 0x14;
        }
        left -= i32::from(count);
        if count <= 0 {
            // (A header of none never ends the original's loop; no page has one.)
            return Some((out, false));
        }
    }
    Some((out, true))
}
