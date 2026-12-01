//! The wave of the under-water boss's battle transition (opus_wave_omd_make): a round sheet before the camera, its
//! rings raised by a running wave, lit by one light, showing the frame from where it stands.

use super::{Final, Machine, frame, ops};
use crate::chr::elements::{Mat, apply4, mul, vu0_inverse};
use crate::ppp::vfx::{Depth, Distortion, Mesh, Motion, Scene, Segment};
use crate::ppp::{RenderCall, Space};

/// Spokes (the first one twice) and rings.
const SPOKES: usize = 17;
const RINGS: usize = 25;

/// The record the script's command fills each frame.
mod record {
    pub const INSTANCE: u32 = 0;
    pub const OBJECT: u32 = 4;
    pub const WAVE: u32 = 8;
    pub const PROGRAM: u32 = 0x10;
    pub const SCALE: u32 = 0x20;
    pub const VIEW: u32 = 0x60;
    pub const PROJECTION: u32 = 0xa0;
    pub const SIZE: u32 = 0xe0;
}

/// The sheet as drawn this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveDraw {
    pub object: u32,
    pub blend: u8,
    pub colour: [u8; 4],
    /// Camera space.
    pub matrix: Mat,
    pub vertices: Vec<[f32; 3]>,
    /// Spoke by spoke.
    pub quads: Vec<Quad>,
}

/// A quad's corners: their vertices, colours and places on the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Quad {
    pub corners: [usize; 4],
    pub colours: [[u8; 4]; 4],
    pub places: [[i16; 2]; 4],
}

fn matrix(m: &Space, at: u32) -> Mat {
    std::array::from_fn(|k| m.f32(at + k as u32 * 4))
}

fn set_matrix(m: &mut Space, at: u32, v: &Mat) {
    for (k, c) in v.iter().enumerate() {
        m.set_f32(at + k as u32 * 4, *c);
    }
}

/// The transition's own projection, its middle at `middle`.
fn projection(middle: [f32; 2]) -> Mat {
    let (low, high, near, far) = (1.0f64, 16_777_215.0f64, 1.0f64, 65_536.0f64);
    let mut lens: Mat = [0.0; 16];
    (lens[0], lens[5], lens[11], lens[14]) = (512.0, 512.0, 1.0, 1.0);
    let mut screen = crate::chr::elements::IDENTITY;
    screen[0] = 0.8;
    screen[5] = f32::from_bits(0x3f5f_7319);
    screen[10] = (near * far * (high - low) / (far - near)) as f32;
    (screen[12], screen[13]) = (middle[0], middle[1]);
    screen[14] = ((low * far - high * near) / (far - near)) as f32;
    mul(&screen, &lens)
}

/// A whole number as a byte of it (what does not fit: 0).
fn byte(v: f64) -> u8 {
    if v.is_nan() || v.abs() >= 2_147_483_648.0 { 0 } else { v as i32 as u8 }
}

impl Machine {
    /// The command's third part: the record filled, the sheet drawn at the frame's end.
    pub(super) fn wave(&mut self, m: &mut Space, ctx: u32, obj: u32, pc: u32) -> u32 {
        let heap = m.u32(ctx + frame::HEADER + 0xa8);
        if m.u32(obj + 0xbc) == 0 {
            let at = ops::op_malloc(m, heap, record::SIZE);
            m.set_u32(obj + 0xbc, at);
        }
        let at = m.u32(obj + 0xbc);
        let instance = m.u32(ctx + frame::HEADER + super::header::SELF);
        m.set_u32(at + record::INSTANCE, instance);
        m.set_u32(at + record::OBJECT, obj);
        let wave = ops::no_get(self, m, ctx + frame::HEADER, obj, m.u16(pc + 4));
        m.set_u32(at + record::WAVE, wave);
        m.set_u32(at + record::PROGRAM, pc);
        let mut scale = crate::chr::elements::IDENTITY;
        (scale[0], scale[5], scale[10]) = (0.0625, 0.0625, 0.0625);
        set_matrix(m, at + record::SCALE, &scale);
        let view = matrix(m, ops::parent_matrix(self, m, ctx, obj));
        set_matrix(m, at + record::VIEW, &view);
        let middle = [m.f32(obj + 0x40) + 2048.0, m.f32(obj + 0x44) + 2048.0];
        set_matrix(m, at + record::PROJECTION, &projection(middle));
        self.final_call(0x20, Final::Wave { work: at });
        pc + 0x12
    }

    /// The frame's end: the sheet (instance 0's).
    pub fn eternal_wave(&mut self, work: u32) {
        let Some(mut e) = self.eternal.take() else { return };
        self.inside_eternal = true;
        let d = self.wave_sheet(&e.space, work);
        e.render_finals.push(RenderCall::Wave(Box::new(d)));
        self.inside_eternal = false;
        self.eternal = Some(e);
    }

    fn wave_sheet(&self, m: &Space, work: u32) -> WaveDraw {
        let sine = crate::traced_tables::sine();
        let turn = |a: i32| sine[(a & 0xfff) as usize];
        let obj = m.u32(work + record::OBJECT);
        let wave = m.u32(work + record::WAVE);
        let pc = m.u32(work + record::PROGRAM);
        let scale = matrix(m, work + record::SCALE);
        let own = mul(&matrix(m, work + record::PROJECTION), &mul(&matrix(m, work + record::VIEW), &scale));
        let (first, grown) = (m.f32(obj + 0x30), m.f32(obj + 0x34));
        // The rings' radii (one past the last too), and their heights.
        let mut radii = [0.0f32; RINGS + 1];
        let mut step = first;
        for i in 0..RINGS {
            step += grown;
            radii[i + 1] = step + radii[i];
        }
        let mut heights = [0.0f32; RINGS];
        let (mut phase, mut ahead) = (m.f32(wave + 0x30), m.f32(wave + 0x34));
        let (mut high, mut higher) = (m.f32(wave + 0x40), m.f32(wave + 0x44));
        for h in &mut heights {
            *h = high * turn(phase as i32);
            higher += m.f32(wave + 0x48);
            high += higher;
            ahead += m.f32(wave + 0x38);
            phase += ahead;
        }
        let mut vertices = Vec::with_capacity(SPOKES * RINGS);
        for spoke in 0..SPOKES as i32 {
            let a = spoke * 0x100;
            vertices.extend((0..RINGS).map(|i| [turn(a + 0x400) * radii[i], turn(a) * radii[i], heights[i]]));
        }
        // The rings' slopes: each between its own and the last one's.
        let signed = |a: i32| if a < 0x800 { a } else { a - 0x1000 };
        let slope = |i: usize| {
            let (a, b) = (vertices[i], vertices[i + 1]);
            (ops::deg_get(a[0], a[2], b[0], b[2]).0 as i32 - 0x400) & 0xfff
        };
        let mut slopes = [[0.0f32; 2]; RINGS];
        let mut last = slope(0);
        for (i, s) in slopes.iter_mut().enumerate() {
            let here = match i {
                0 => last,
                _ => slope(i.min(RINGS - 2)),
            };
            last = ((signed(here) + signed(last)) / 2) & 0xfff;
            *s = [turn(last), turn(last + 0x400)];
        }
        let (mut place, mut colour) = ([0.0f32; 4], [0.0f32; 4]);
        let id = m.u16(pc + 0xa);
        for k in 1..4 {
            if m.u16(pc + 0xa + k * 2) != 0 {
                log::error!("GAP: a wave transition with more than one light");
            }
        }
        if id != 0 {
            let light = ops::no_get(self, m, m.u32(work + record::INSTANCE), obj, id);
            place = std::array::from_fn(|k| match k {
                3 => m.f32(light + 0x4c) * 0.0625,
                k => m.f32(light + 0x90 + k as u32 * 4),
            });
            colour = std::array::from_fn(|k| f32::from(m.u8(light + 0xc8 + k as u32)) * 0.007_812_5);
        }
        let half = |at: u32| f32::from((f64::from(m.f32(obj + at)) * 0.5) as i32 as u8);
        let (base, lit) = (half(0x3c) * 0.007_812_5, half(0x4c));
        let mut colours = Vec::with_capacity(vertices.len());
        for (n, v) in vertices.iter().enumerate() {
            let (spoke, ring) = ((n / RINGS) as i32 * 0x100, n % RINGS);
            let [tilt, up] = slopes[ring];
            let normal = [turn(spoke + 0x400) * tilt, turn(spoke) * tilt, up];
            let at = apply4(&scale, [v[0], v[1], v[2], 1.0]);
            let to = [place[0] - at[0], place[1] - at[1], place[2] - at[2]];
            let k = place[3] / (to[2] * to[2] + to[0] * to[0] + to[1] * to[1]);
            let to = to.map(|c| c * k);
            let mut dot = to[2] * normal[2] + to[0] * normal[0] + to[1] * normal[1];
            if dot < 0.0 {
                dot = 0.0;
            }
            let shade = (f64::from(lit) * (f64::from(dot) * 1.700_000_047_683_715_8) * 0.007_812_5) as f32;
            colours.push(colour.map(|c| base + shade * c));
        }
        // The frame as the middle and the sheet's width and height show it.
        let seen = |x: f32, y: f32| {
            let s = ops::rtp_w1(&own, [x, y, 0.0, 0.0]);
            [
                (f64::from(s[0].wrapping_sub(0x6ab0) as f32) / 10_922.666_992_187_5) as f32,
                (f64::from(s[1].wrapping_sub(0x7200) as f32) / 7168.0) as f32,
            ]
        };
        let edge = radii[RINGS];
        let middle = seen(0.0, 0.0);
        let wide = (seen(edge, 0.0)[0] - middle[0]).abs() + (seen(-edge, 0.0)[0] - middle[0]).abs();
        let tall = (seen(0.0, edge)[1] - middle[1]).abs() + (seen(0.0, -edge)[1] - middle[1]).abs();
        let (across, down) = (wide / (edge + edge), tall / (edge + edge));
        let shown = |a: i32, r: f32| {
            let u = (f64::from(turn(a + 0x400) * r * across) + f64::from(middle[0])) * 4096.0;
            let v = (f64::from(down * (turn(a) * r)) + f64::from(middle[1])) * 4096.0;
            [u as i32 as i16, 0x1000i32.wrapping_sub(v as i32) as i16]
        };
        let mut quads = Vec::with_capacity((SPOKES - 1) * (RINGS - 1));
        for spoke in 0..SPOKES - 1 {
            let a = spoke as i32 * 0x100;
            for ring in 0..RINGS - 1 {
                let n = spoke * RINGS + ring;
                let corners = [n, n + 1, n + RINGS, n + RINGS + 1];
                let faded = f64::from(0x80 - (ring as i32 * 0x80) / 0x18);
                let tint = corners.map(|c| {
                    let v = colours[c].map(f64::from);
                    [byte(v[0] * 128.0), byte(v[1] * 128.0), byte(v[2] * 128.0), byte(v[3] * faded)]
                });
                let (near, far) = (radii[ring], radii[ring + 1]);
                let places = [shown(a, near), shown(a, far), shown(a + 0x100, near), shown(a + 0x100, far)];
                quads.push(Quad { corners, colours: tint, places });
            }
        }
        WaveDraw {
            object: obj,
            blend: m.u16(obj + 0xc2) as u8,
            colour: std::array::from_fn(|k| m.u8(obj + 0xc8 + k as u32)),
            matrix: mul(&vu0_inverse(&self.screen), &own),
            vertices,
            quads,
        }
    }
}

/// The sheet's mesh: with the frame's distortions, showing their copy of the frame.
pub fn mesh(d: &WaveDraw, s: &Scene) -> Mesh {
    let scale: [f32; 4] = std::array::from_fn(|k| {
        f32::from(d.colour[k]) * if k == 3 { 0.007_812_5 / 256.0 } else { f32::from_bits(0x3800_0000) }
    });
    let mut seg = Segment::default();
    for Quad { corners, colours, places } in &d.quads {
        let base = seg.positions.len() as u16;
        for j in 0..4 {
            seg.positions.push(d.vertices[corners[j]]);
            seg.normals.push([0.0, 0.0, 1.0]);
            seg.colours.push(std::array::from_fn(|k| f32::from(colours[j][k]) * scale[k]));
            let [u, v] = places[j].map(f32::from);
            seg.uvs.push([u * 0.000_244_140_62, 1.0 - v * 0.000_244_140_62]);
        }
        seg.indices.extend([base, base + 2, base + 1, base + 2, base + 3, base + 1]);
    }
    let dim = seg.colours.iter().flatten().all(|&c| c <= 0.5);
    let mut world = mul(&s.inverse_view, &d.matrix);
    (world[3], world[7], world[11], world[15]) = (0.0, 0.0, 0.0, 1.0);
    Mesh {
        ref_index: 0x15,
        object: d.object,
        properties: crate::ppp::vfx::blend_properties(d.blend) | 0x840,
        world,
        z_matrix: None,
        depth: Depth::Unsorted,
        finals: false,
        flash: None,
        segments: vec![seg],
        dim,
        z_correction: None,
        camera_fadeout: None,
        distortion: Some(Distortion { mode: None, last: true }),
        life: 0,
        motion: Motion::Vertices,
    }
}
