//! The trail a weapon leaves (op_2point_shadow): a ring of the last places of two bones, and a longer ring of the
//! pairs along the curves through them.

use super::ops::{spline_point, spline_tables};
use crate::ppp::Space;
use crate::ppp::vfx::{Depth, Mesh, Motion, Segment};

/// The places kept, and the pairs each frame adds.
const PLACES: u32 = 8;
const STEPS: u32 = 16;

/// The trail's record.
mod record {
    pub const FRAMES: u32 = 0;
    pub const PLACES: u32 = 2;
    pub const STEPS: u32 = 4;
    pub const LENGTH: u32 = 6;
    pub const SHOWN: u32 = 8;
    pub const OLDEST: u32 = 0xa;
    pub const RING: u32 = 0x18;
    pub const PAIRS: u32 = 0x1c;
    pub const SIZE: u32 = 0x20;
}

/// One trail as drawn this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TrailDraw {
    pub object: u32,
    /// The pairs from the oldest shown, and the outer end's colour at each.
    pub pairs: Vec<([[f32; 3]; 2], [f32; 4])>,
    /// The inner end's colour.
    pub inner: [f32; 4],
    /// Its pieces cut from the outer end to the next inner one (else from the inner to the next outer).
    pub across: bool,
    pub blend: u32,
}

/// A new trail of `length` frames at `rec`.
pub fn start(m: &mut Space, rec: u32, length: u16) {
    m.set_u16(rec + record::FRAMES, 0);
    m.set_u16(rec + record::PLACES, PLACES as u16);
    m.set_u16(rec + record::STEPS, STEPS as u16);
    m.set_u16(rec + record::LENGTH, length);
    m.set_u16(rec + record::SHOWN, 0);
    m.set_u32(rec + record::RING, rec + record::SIZE);
    m.set_u32(rec + record::PAIRS, rec + record::SIZE + PLACES * 0x20);
}

fn s16(m: &Space, at: u32) -> i32 {
    i32::from(m.u16(at) as i16)
}

/// The frame's two places into the trail; `scratch` is room for the curves' points and tables.
pub fn step(m: &mut Space, rec: u32, ends: [[f32; 3]; 2], scratch: u32) {
    let frames = s16(m, rec + record::FRAMES);
    let places = s16(m, rec + record::PLACES);
    let steps = s16(m, rec + record::STEPS);
    let length = s16(m, rec + record::LENGTH);
    let ring = m.u32(rec + record::RING);
    let at = rec + record::SIZE + (frames % places) as u32 * 0x20;
    for (e, p) in ends.iter().enumerate() {
        for (k, v) in [p[0], p[1], p[2], 1.0].into_iter().enumerate() {
            m.set_f32(at + e as u32 * 0x10 + k as u32 * 4, v);
        }
    }
    m.set_u16(rec + record::SHOWN, 0);
    if frames != 0 {
        let known = if frames < places { frames + 1 } else { places };
        let oldest = if frames < length { 1 } else { frames % length + 1 };
        m.set_u16(rec + record::OLDEST, (steps * oldest) as u16);
        let first = (frames - places + 1).max(0);
        let (points, tables) = (scratch, scratch + places as u32 * 0x10);
        for e in 0..2u32 {
            for k in 0..places {
                let from = ring + ((first + k) % places) as u32 * 0x20 + e * 0x10;
                for i in 0..4 {
                    let v = m.u32(from + i * 4);
                    m.set_u32(points + k as u32 * 0x10 + i * 4, v);
                }
            }
            spline_tables(m, tables, points, known);
            let mut t = m.f32(tables + (known - 2) as u32 * 4);
            let mut span = (1.0 - f64::from(t)) as f32;
            if span == 0.0 {
                span = 1e-11;
            }
            let mut out = m.u32(rec + record::PAIRS) + (frames % length * steps) as u32 * 0x20 + e * 0x10;
            for _ in 0..steps {
                t = (f64::from(t) + f64::from(span) / f64::from(steps)) as f32;
                let p = spline_point(m, t, points, tables, known);
                for (k, v) in [p[0], p[1], p[2], 1.0].into_iter().enumerate() {
                    m.set_f32(out + k as u32 * 4, v);
                }
                out += 0x20;
            }
        }
        m.set_u16(rec + record::SHOWN, (steps * frames.min(length)) as u16);
    }
    let next = frames + 1;
    m.set_u16(rec + record::FRAMES, if next > 0xfff { next % places + places } else { next } as u16);
}

/// The trail at `rec` as drawn: `offset` its shift in 256ths of its length (its newest end let go, or past 0 its
/// oldest), its colour from `to` at the oldest pair back to `from`.
pub fn draw(m: &Space, rec: u32, offset: i32, colours: [u32; 2], blend: u8) -> Option<TrailDraw> {
    let shown = s16(m, rec + record::SHOWN);
    if rec == 0 || shown == 0 {
        return None;
    }
    let [from, to] = colours;
    let whole = s16(m, rec + record::LENGTH) * s16(m, rec + record::STEPS);
    if whole == 0 {
        return None;
    }
    let shift = whole.wrapping_mul(offset) / 256;
    if shift <= -whole || shift >= whole {
        return None;
    }
    let oldest = s16(m, rec + record::OLDEST);
    let (count, first) = if shift < 0 { (shown + shift, oldest - shift) } else { (shown - shift, oldest) };
    if count < 2 {
        return None;
    }
    let channel = |c: u32, k: u32| ((c >> (8 * k) & 0xff) << 16) as i32;
    let mut now: [i32; 4] = std::array::from_fn(|k| channel(to, k as u32));
    let step: [i32; 4] = std::array::from_fn(|k| (now[k] - channel(from, k as u32)) / whole);
    let ring = m.u32(rec + record::PAIRS);
    let pairs = (0..count)
        .map(|i| {
            let at = ring + ((first + i) % whole) as u32 * 0x20;
            let end = |e: u32| std::array::from_fn(|k| m.f32(at + e * 0x10 + k as u32 * 4));
            let colour = now.map(|c| (c >> 16) as f32 / 255.0);
            for (c, s) in now.iter_mut().zip(step) {
                *c -= s;
            }
            ([end(0), end(1)], colour)
        })
        .collect();
    let blend = if blend == 0x42 { 0x10 } else { 2 };
    Some(TrailDraw { object: rec, pairs, inner: [0.0; 4], across: false, blend })
}

/// The trail's strip.
pub fn mesh(d: &TrailDraw) -> Mesh {
    let mut seg = Segment::default();
    for (i, (pair, colour)) in d.pairs.iter().enumerate() {
        seg.positions.extend(pair);
        seg.normals.extend([[0.0, 0.0, 1.0]; 2]);
        seg.colours.extend([d.inner, *colour]);
        seg.uvs.extend([[0.0; 2]; 2]);
        if i > 0 {
            let n = i as u16 * 2;
            seg.indices.extend(if d.across {
                [n - 2, n, n - 1, n, n + 1, n - 1]
            } else {
                [n - 2, n - 1, n + 1, n - 2, n + 1, n]
            });
        }
    }
    Mesh {
        ref_index: 0,
        object: d.object,
        properties: d.blend,
        world: crate::chr::elements::IDENTITY,
        z_matrix: None,
        // (Sorted, and its key is never set.)
        depth: Depth::At(-1.0),
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: vec![seg],
        dim: false,
        z_correction: None,
        camera_fadeout: None,
        distortion: None,
        life: 0,
        motion: Motion::Vertices,
    }
}
