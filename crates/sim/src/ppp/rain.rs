//! The rain of the Thunder Plains (pppDrawRain 7562c0, a map effect's program): so many drops in a cube about the camera,
//! each a line back along its way, its end fading out. A drop that leaves the cube comes in again on the other side.
//!
//! The key: +4 half the cube's side, +8 how many drops, +0x10 their velocity, +0x20 how much of it is by chance, +0x30 a
//! drop's length, +0x34 how much of that is. The program's first work is the drops' colour, its second the key (once the
//! drops are made) and the drops: a place, a velocity and the way to its line's end, four floats each.

use super::programs::{at, works};
use super::rcef::vu0_normalize;
use super::{RenderCall, Run, vfx};
use crate::chr::elements::vu0_inverse;

const DROP: u32 = 0x30;
const VELOCITY: u32 = 0x10;
const END: u32 = 0x20;
/// The most lines the remaster's buffer takes.
const MOST: usize = 0x9c4;

/// The lines of a frame: from where each is to its end, all in one colour, of 0x100.
#[derive(Debug, Clone, PartialEq)]
pub struct RainDraw {
    pub object: u32,
    pub ref_index: u32,
    pub lines: Vec<[[f32; 3]; 2]>,
    pub colour: [f32; 4],
}

/// The camera's place (the scene's view turned round, 705db0).
fn camera(r: &Run) -> [f32; 3] {
    let m = vu0_inverse(&r.world);
    [m[12], m[13], m[14]]
}

/// A drop put anywhere in the cube, or on the side it comes in by (an axis and 1 or −1), with a velocity and a length
/// of its own.
fn drop_in(r: &mut Run, key: u32, drop: u32, camera: [f32; 3], side: Option<(usize, f32)>) {
    let reach = r.m.f32(key + 4);
    for c in 0..3 {
        let v = (r.vu_sym(reach) + f64::from(camera[c])) as f32;
        r.m.set_f32(drop + 4 * c as u32, v);
    }
    r.m.set_f32(drop + 0xc, 1.0);
    if let Some((c, way)) = side {
        r.m.set_f32(drop + 4 * c as u32, camera[c] + way * reach);
    }
    let mut velocity = [0.0f32; 4];
    for (c, v) in velocity[..3].iter_mut().enumerate() {
        let c = 4 * c as u32;
        *v = (r.vu_sym(r.m.f32(key + 0x20 + c)) + f64::from(r.m.f32(key + 0x10 + c))) as f32;
    }
    let long = -(r.vu_sym(r.m.f32(key + 0x34)) + f64::from(r.m.f32(key + 0x30))) as f32;
    let end = vu0_normalize(velocity);
    for c in 0..4 {
        r.m.set_f32(drop + VELOCITY + 4 * c as u32, velocity[c]);
        r.m.set_f32(drop + END + 4 * c as u32, if c < 3 { end[c] * long } else { end[c] });
    }
}

/// 755a00: a drop's frame on its way, and in again where it and its end have left the cube.
fn fall(r: &mut Run, key: u32, drop: u32, camera: [f32; 3]) {
    let reach = r.m.f32(key + 4);
    for c in (0..0x10).step_by(4) {
        r.m.set_f32(drop + c, r.m.f32(drop + VELOCITY + c) + r.m.f32(drop + c));
    }
    let end: [f32; 3] =
        std::array::from_fn(|c| r.m.f32(drop + END + 4 * c as u32) + r.m.f32(drop + 4 * c as u32));
    for (c, way) in [(0, -1.0), (1, -1.0), (2, -1.0), (0, 1.0), (1, 1.0), (2, 1.0)] {
        if out(r.m.f32(drop + 4 * c as u32), end[c], camera[c] + way * reach, way) {
            drop_in(r, key, drop, camera, Some((c, -way)));
        }
    }
}

/// Whether a drop and its line's end are both past the cube's side at `edge` (the way out: −1 or 1).
fn out(at: f32, end: f32, edge: f32, way: f32) -> bool {
    if way < 0.0 { at < edge && end < edge } else { edge < at && edge < end }
}

pub(super) fn draw_rain(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, wb) = works(r, rf);
    let work = at(o, wb);
    let count = r.m.u32(key + 8);
    let camera = camera(r);
    if r.m.u32(work) == 0 {
        // 756320.
        let drops = r.env.alloc(r.m, count.wrapping_mul(DROP));
        r.m.set_u32(work + 4, drops);
        if drops == 0 {
            return;
        }
        for i in 0..count {
            drop_in(r, key, drops + i * DROP, camera, None);
        }
        r.m.set_u32(work, key);
    }
    let drops = r.m.u32(work + 4);
    for i in 0..count {
        fall(r, key, drops + i * DROP, camera);
    }
    // 755430.
    let colour = at(o, wa);
    let colour = std::array::from_fn(|c| {
        ((i32::from(r.m.u16(colour + 2 * c as u32) as i16) * i32::from(r.part_colour[c])) >> 0x13) as f32
    });
    let lines: Vec<[[f32; 3]; 2]> = (0..count)
        .map(|i| {
            let place = |off: u32| [0, 4, 8].map(|c| r.m.f32(drops + i * DROP + off + c));
            let (from, way) = (place(0), place(END));
            [from, std::array::from_fn(|c| way[c] + from[c])]
        })
        .collect();
    if lines.len() > MOST {
        log::error!("GAP: {} drops of rain, more than the remaster's buffer takes", lines.len());
    }
    r.render.push(RenderCall::Rain(Box::new(RainDraw { object: o, ref_index: r.ref_index, lines, colour })));
}

pub(super) fn draw_rain_init(r: &mut Run, o: u32, rf: u32) {
    let (_, wb) = works(r, rf);
    r.m.set_u32(at(o, wb), 0);
    r.m.set_u32(at(o, wb) + 4, 0);
}

pub(super) fn draw_rain_free(r: &mut Run, o: u32, rf: u32) {
    let (_, wb) = works(r, rf);
    let drops = r.m.u32(at(o, wb) + 4);
    if drops != 0 {
        r.env.free(r.m, drops);
    }
    r.m.set_u32(at(o, wb) + 4, 0);
}

impl RainDraw {
    /// 71a0c0: the lines as they are in the world, each fading out to its end.
    pub fn mesh(&self) -> vfx::Mesh {
        let [red, green, blue, alpha] = self.colour.map(|v| v * 0.003_906_25);
        let n = self.lines.len() * 2;
        let segment = vfx::Segment {
            positions: self.lines.iter().flatten().copied().collect(),
            normals: vec![[0.0; 3]; n],
            colours: (0..n).map(|k| [red, green, blue, if k % 2 == 0 { alpha } else { 0.0 }]).collect(),
            uvs: vec![[0.0; 2]; n],
            indices: (0..n as u16).collect(),
            lines: true,
            ..vfx::Segment::default()
        };
        vfx::Mesh {
            ref_index: self.ref_index,
            object: self.object,
            properties: 0,
            world: crate::chr::elements::IDENTITY,
            depth: vfx::Depth::At(0.0),
            flash: None,
            segments: vec![segment],
            motion: vfx::Motion::Vertices,
            ..vfx::Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_is_out_with_all_its_line() {
        assert!(out(-210.0, -201.0, -200.0, -1.0));
        assert!(!out(-210.0, -199.0, -200.0, -1.0));
        assert!(out(210.0, 201.0, 200.0, 1.0));
        assert!(!out(199.0, 210.0, 200.0, 1.0));
    }

    #[test]
    fn a_line_fades_out_to_its_end() {
        let lines = vec![[[0.0; 3], [1.0, -9.0, 0.0]], [[5.0; 3], [6.0; 3]]];
        let m = RainDraw { object: 1, ref_index: 2, lines, colour: [128.0, 128.0, 128.0, 16.0] }.mesh();
        let s = &m.segments[0];
        assert!(s.lines);
        assert_eq!(s.indices, [0, 1, 2, 3]);
        assert_eq!((s.positions[1], s.positions[2]), ([1.0, -9.0, 0.0], [5.0; 3]));
        assert_eq!([0, 1, 2, 3].map(|k| s.colours[k][3]), [0.0625, 0.0, 0.0625, 0.0]);
    }
}
