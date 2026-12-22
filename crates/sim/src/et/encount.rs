//! The battle transition's script command (opu_encount): the screen broken into blocks of a model (init, a step
//! that drops them along a sweep, and the two frame finals that place their faces and their shine).

use super::broken_screen::{Face, Vertex};
use super::{Final, Hooks, Machine, frame, object, ops};
use crate::chr::elements::{Mat, mul};
use crate::ppp::{Space, VuRand};

/// The work's header, then one record a block.
const BLOCKS: u32 = 0x110;
const BLOCK: u32 = 0x70;

/// The blocks' record.
mod block {
    pub const ALIVE: u32 = 0;
    pub const FALLING: u32 = 1;
    pub const FRAMES: u32 = 2;
    pub const MODEL: u32 = 4;
    pub const POINTS: u32 = 8;
    pub const NORMALS: u32 = 0xc;
    pub const PLACE: u32 = 0x10;
    pub const DRIFT: u32 = 0x20;
    pub const SPEED: u32 = 0x30;
    pub const FALL: u32 = 0x40;
    pub const SPIN: u32 = 0x50;
    pub const DISTANCE: u32 = 0x60;
    pub const ANGLE: u32 = 0x64;
    pub const HEIGHT: u32 = 0x68;
}

/// The work's header.
mod work {
    pub const SWEEP: u32 = 0;
    pub const FIRST_MODEL: u32 = 4;
    pub const COUNT: u32 = 6;
    pub const INSTANCE: u32 = 0x10;
    pub const OBJECT: u32 = 0x14;
    pub const VIEW: u32 = 0x60;
    pub const HIGH: u32 = 0xe0;
    pub const LOW: u32 = 0xf0;
    pub const FARTHEST: u32 = 0x100;
}

fn s16(m: &Space, at: u32) -> i32 {
    i32::from(m.u16(at) as i16)
}

/// op_random_per: a symmetric draw whose size is at least `per` of `p`.
pub(super) fn random_per(vu: &mut VuRand, p: f32, per: f32) -> f32 {
    let l = ops::vu_step(vu);
    vu.seed = (l - 1.887_241_4).to_bits();
    let v = l * 2.0 - 3.0;
    let scaled = v * (1.0 - per);
    (if v < 0.0 { scaled - per } else { scaled + per }) * p
}

impl Machine {
    /// opu_encount: the next pc.
    pub(super) fn encount(&mut self, m: &mut Space, ctx: u32, pc: u32, hooks: &mut dyn Hooks) -> Option<u32> {
        let obj = m.u32(ctx + frame::OBJECT);
        let file =
            m.u32(ctx + frame::HEADER + super::header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
        let heap = m.u32(ctx + frame::HEADER + 0xa8);
        let at = m.u32(obj + 0xbc);
        Some(match m.u16(pc + 2) {
            // A grid of points for a model the remaster no longer draws.
            0 => {
                let at = ops::op_malloc(m, heap, 0xd830);
                m.set_u32(obj + 0xbc, at);
                pc + 6
            }
            1 => pc + 4,
            2 => self.wave(m, ctx, obj, pc),
            // The transition waits for the battle to be ready.
            4 => {
                if !self.battle_ready {
                    m.set_u8(ctx + frame::YIELD, 1);
                    return Some(pc);
                }
                pc + 4
            }
            8 => {
                let (first, count) = (m.u16(pc + 4), m.u16(pc + 6));
                let points: i32 = (0..u32::from(count))
                    .map(|k| s16(m, ops::oef2_at(m, file, 4, u32::from(first) + k) + 0x12))
                    .sum();
                let size = ((i32::from(count) * 7 + points + 0x11) * 0x10) as u32;
                let at = ops::op_malloc(m, heap, size);
                m.set_u32(obj + 0xbc, at);
                self.break_screen(
                    m,
                    at,
                    file,
                    m.u32(ctx + frame::HEADER + super::header::SELF),
                    obj,
                    pc,
                    hooks.vu(),
                );
                pc + 10
            }
            9 => {
                let sweep = ops::no_get(self, m, ctx + frame::HEADER, obj, m.u16(pc + 4));
                if !self.drop_blocks(m, at, ctx, obj, sweep, hooks.vu()) {
                    let f = m.u16(obj + 0xb0);
                    m.set_u16(obj + 0xb0, f | 0x8000);
                }
                pc + 6
            }
            sub @ (10 | 11) => {
                let parent = ops::parent_matrix(self, m, ctx, obj);
                for k in 0..16 {
                    let v = m.u32(parent + k * 4);
                    m.set_u32(at + work::VIEW + k * 4, v);
                }
                let face = if sub == 10 { Face::Shine } else { Face::Front };
                self.final_call(0x60, Final::BrokenScreen { work: at, pc, face });
                pc + 10
            }
            12 => {
                self.radial_lines.start();
                pc + 2
            }
            13 => {
                let byte = |m: &Space, at: u32| f32::from(m.u8(obj + at));
                let (edge, blue) = (byte(m, 0xc9) / 255.0, byte(m, 0xca) / 255.0);
                let weights = [0x48, 0x4c].map(|at| m.f32(obj + at) as i32 as f32 * 0.007_812_5);
                let paused = m.u16(ctx + 0x212) != 0;
                self.radial_lines.lines_step(paused, [edge, edge, blue], weights);
                pc + 2
            }
            sub => {
                log::error!("GAP: ET opcode 84 {sub}: the original stays on it");
                return None;
            }
        })
    }

    /// opus_encount4_init: the blocks' records from the models (centred, with their distance and angle from the
    /// middle), their spins drawn, the frame asked for.
    #[allow(clippy::too_many_arguments)]
    fn break_screen(
        &mut self,
        m: &mut Space,
        at: u32,
        file: u32,
        instance: u32,
        obj: u32,
        pc: u32,
        vu: &mut VuRand,
    ) {
        self.broken_screen.reset();
        let (first, count) = (m.u16(pc + 4), m.u16(pc + 6));
        m.set_u32(at + work::SWEEP, s16(m, pc + 8) as u32);
        m.set_u16(at + work::FIRST_MODEL, first);
        m.set_u16(at + work::COUNT, count);
        for k in 0..3 {
            m.set_f32(at + work::HIGH + k * 4, -65536.0);
            m.set_f32(at + work::LOW + k * 4, 65536.0);
        }
        m.set_u32(at + work::FARTHEST, 0);
        m.set_u32(at + work::INSTANCE, instance);
        m.set_u32(at + work::OBJECT, obj);
        let mut out = at + BLOCKS + u32::from(count) * BLOCK;
        for i in 0..u32::from(count) {
            let b = at + BLOCKS + i * BLOCK;
            m.set_u32(b + block::ALIVE, 1);
            let model = ops::oef2_at(m, file, 4, u32::from(first) + i);
            m.set_u32(b + block::MODEL, model);
            let n = s16(m, model + 0x12).max(0) as u32;
            let points = model.wrapping_add(m.u32(model + 8));
            let mut sum = [0.0f32; 3];
            for v in 0..n {
                for (c, s) in sum.iter_mut().enumerate() {
                    *s = (f64::from(*s) + f64::from(s16(m, points + v * 6 + c as u32 * 2))) as f32;
                }
            }
            let count_f = n as f32;
            let mean = sum.map(|s| s / count_f);
            for (c, v) in mean.iter().enumerate() {
                m.set_f32(b + block::PLACE + c as u32 * 4, *v);
            }
            m.set_f32(b + block::HEIGHT, mean[1]);
            // The bounds: each axis against the x bound, as the original compares them.
            for (c, v) in mean.iter().enumerate() {
                if m.f32(at + work::HIGH) < *v {
                    m.set_f32(at + work::HIGH + c as u32 * 4, *v);
                }
            }
            for (c, v) in mean.iter().enumerate() {
                if *v < m.f32(at + work::LOW) {
                    m.set_f32(at + work::LOW + c as u32 * 4, *v);
                }
            }
            let (angle, distance) = ops::deg_get(0.0, 0.0, mean[0], mean[2]);
            m.set_f32(b + block::DISTANCE, distance);
            m.set_f32(b + block::ANGLE, angle);
            if m.f32(at + work::FARTHEST) < distance {
                m.set_f32(at + work::FARTHEST, distance);
            }
            let mut vertices = Vec::new();
            m.set_u32(b + block::POINTS, out);
            for v in 0..n {
                let p: [f32; 3] = std::array::from_fn(|c| s16(m, points + v * 6 + c as u32 * 2) as f32);
                for c in 0..3 {
                    m.set_f32(out + c * 4, p[c as usize] - mean[c as usize]);
                }
                m.set_f32(out + 12, 1.0);
                out += 16;
                let uv = |x: f32| ((f64::from(x) / 14000.0) * 0.5 + 0.5) as f32;
                vertices.push(Vertex { uv: [uv(p[0]), uv(p[2])], ..Vertex::default() });
            }
            let normals = model.wrapping_add(m.u32(model + 0xc));
            m.set_u32(b + block::NORMALS, out);
            for v in 0..s16(m, model + 0x14).max(0) as u32 {
                for c in 0..3 {
                    let x = s16(m, normals + v * 6 + c * 2) as f32;
                    m.set_f32(out + c * 4, x * 0.000_244_140_62);
                }
                m.set_f32(out + 12, 1.0);
                out += 16;
            }
            self.broken_screen.add_block(vertices);
            for k in (block::DRIFT..block::SPIN).step_by(4) {
                m.set_u32(b + k, if k & 0xf == 0xc { 1.0f32.to_bits() } else { 0 });
            }
            for k in 0..3 {
                m.set_f32(b + block::SPIN + k * 4, random_per(vu, 16.0, 0.5));
            }
        }
        self.broken_screen.captures = self.broken_screen.captures.wrapping_add(1);
        self.shards_start = true;
    }

    /// opus_encount4_calc: the blocks the sweep reaches let go, the falling ones stepped, every one placed on its
    /// circle by the sweep object's scale; the ones that left end. False when none is left.
    fn drop_blocks(
        &mut self,
        m: &mut Space,
        at: u32,
        ctx: u32,
        obj: u32,
        sweep: u32,
        vu: &mut VuRand,
    ) -> bool {
        let count = u32::from(m.u16(at + work::COUNT));
        let mut moved = false;
        if m.u8(obj + 0xb0) & 1 != 0 && m.u16(ctx + 0x212) == 0 {
            let kind = m.u32(at + work::SWEEP);
            let mut low = (f64::from(m.f32(at + work::LOW)) * 1.200_000_047_683_715_8) as f32;
            let mut high = (f64::from(m.f32(at + work::HIGH)) * 1.200_000_047_683_715_8) as f32;
            let span = high - low;
            let reach = (f64::from(m.f32(sweep + 0x40)) * f64::from(span) * 0.003_906_25) as f32;
            match kind {
                0 | 1 => high = reach + low,
                2 | 3 => low = high - reach,
                _ => {}
            }
            for i in 0..count {
                let b = at + BLOCKS + i * BLOCK;
                if m.u8(b + block::ALIVE) == 0 {
                    continue;
                }
                let x = m.f32(b + block::PLACE);
                if m.u8(b + block::FALLING) & 1 == 0 && low <= x && x <= high && kind <= 3 {
                    let pull = if kind & 1 == 0 { -48.0 } else { 48.0 };
                    m.set_f32(b + block::FALL, pull);
                    let f = m.u8(b + block::FALLING);
                    m.set_u8(b + block::FALLING, f | 1);
                    let v = (f64::from(ops::op_random(vu, 16.0)) + f64::from(pull)) as f32;
                    m.set_f32(b + block::FALL, v);
                    let v = (f64::from(ops::op_random(vu, 128.0)) - 512.0) as f32;
                    m.set_f32(b + block::SPEED + 4, v);
                    let v = ops::op_random(vu, 64.0);
                    m.set_f32(b + block::SPEED + 8, v);
                }
                if m.u8(b + block::FALLING) & 1 != 0 {
                    moved = true;
                    let n = m.u16(b + block::FRAMES);
                    m.set_u16(b + block::FRAMES, n.wrapping_add(1));
                    for c in 0..3 {
                        let speed = m.f32(b + block::FALL + c * 4) + m.f32(b + block::SPEED + c * 4);
                        m.set_f32(b + block::SPEED + c * 4, speed);
                        let drift = speed + m.f32(b + block::DRIFT + c * 4);
                        m.set_f32(b + block::DRIFT + c * 4, drift);
                    }
                }
            }
        }
        let sine = crate::traced_tables::sine();
        let mut left = 0i32;
        for i in 0..count {
            let b = at + BLOCKS + i * BLOCK;
            let a = (m.f32(b + block::ANGLE) as i32 & 0x3fff) + 0x400;
            let (distance, scale) = (m.f32(b + block::DISTANCE), f64::from(m.f32(sweep + 0x3c)));
            let on = |t: f32| (f64::from(t * distance) * scale * 0.000_244_140_625) as f32;
            let x = on(sine[((a - 0x400) & 0xfff) as usize]);
            let z = on(sine[(a & 0xfff) as usize]);
            let x = m.f32(b + block::DRIFT) + x;
            m.set_f32(b + block::PLACE, x);
            let y = m.f32(b + block::HEIGHT) + m.f32(b + block::DRIFT + 4);
            m.set_f32(b + block::PLACE + 4, y);
            let z = m.f32(b + block::DRIFT + 8) + z;
            m.set_f32(b + block::PLACE + 8, z);
            if !(-20000.0..=20000.0).contains(&x) {
                m.set_u8(b + block::ALIVE, 0);
            }
            left += i32::from(m.u8(b + block::ALIVE));
        }
        self.broken_screen.keep_frame = left >= 0x65;
        if left >= 0x3d {
            self.broken_screen.opacity = ((left as f32 as f64 - 60.0) / 46.0) as f32;
            if moved {
                if std::mem::take(&mut self.shards_start) {
                    self.motion_blur = Some(1);
                } else {
                    self.motion_blur = Some(left as i16);
                }
            }
        } else {
            self.broken_screen.opacity = 0.0;
            if moved {
                self.motion_blur = Some((left * 2 - 0x3c).max(0) as i16);
            }
        }
        if left > 0 {
            self.broken_screen.active = true;
            true
        } else {
            self.motion_blur = Some(0);
            false
        }
    }

    /// The transition's frame finals: every block's corners through the screen's own view, with their normals; the
    /// shine pass also sets the light (the first named object's colour, the last one's place, its intensity the
    /// work object's scale).
    pub fn broken_screen_final(&mut self, m: &mut Space, at: u32, pc: u32, face: Face) {
        let head = m.u32(at + work::INSTANCE);
        let obj = m.u32(at + work::OBJECT);
        let turn = ops::no_get(self, m, head, obj, m.u16(pc + 4));
        if face == Face::Shine {
            let list = pc.wrapping_add((s16(m, pc + 6) - 2) as u32);
            let mut light = [0.0f32; 4];
            let mut colour = [0.0f32; 3];
            for k in 0..4 {
                let id = m.u16(list + 2 + k * 2);
                if id == 0 {
                    continue;
                }
                let o = ops::no_get(self, m, head, obj, id);
                if k == 3 {
                    light = std::array::from_fn(|c| m.f32(o + 0x90 + c as u32 * 4));
                } else if k == 0 {
                    colour = std::array::from_fn(|c| f32::from(m.u8(o + 0xc8 + c as u32)) * 0.007_812_5);
                }
            }
            let intensity = ((m.f32(obj + 0x4c) as i32) / 2).clamp(0, 0x80) as f32 * 0.007_812_5;
            let b = &mut self.broken_screen;
            b.light = [light[0], light[1], light[2] * 0.015_625];
            b.light_colour = colour;
            b.intensity = intensity;
        }
        let mut eye: Mat = [0.0; 16];
        eye[0] = 0.75;
        eye[5] = 1.0;
        eye[10] = 1.0;
        eye[11] = 1.0;
        let view: Mat = std::array::from_fn(|k| m.f32(at + work::VIEW + k as u32 * 4));
        for i in 0..u32::from(m.u16(at + work::COUNT)) {
            let b = at + BLOCKS + i * BLOCK;
            if m.u8(b + block::ALIVE) == 0 {
                continue;
            }
            let turned = (f64::from(m.u16(b + block::FRAMES)) * 4.0
                + (f64::from(m.f32(turn + 0x3c)) - 4096.0) * 0.015_625) as f32;
            let mut world: Mat = [0.0; 16];
            world[0] = 0.001_953_125;
            world[5] = 0.000_976_562_5;
            world[10] = 0.001_953_125;
            world[15] = 1.0;
            for (axis, c) in [(b'z', 2), (b'y', 1), (b'x', 0)] {
                world = ops::turn(&world, axis, m.f32(b + block::SPIN + c * 4) * turned);
            }
            for c in 0..3 {
                world[12 + c] += m.f32(b + block::PLACE + c as u32 * 4) * 0.001_953_125;
            }
            let screen = mul(&mul(&eye, &view), &world);
            let points = m.u32(b + block::POINTS);
            let normals = m.u32(b + block::NORMALS);
            let n = s16(m, m.u32(b + block::MODEL) + 0x12).max(0) as u32;
            let mut corners = Vec::with_capacity(n as usize);
            for v in 0..n {
                let p = points + v * 16;
                let r = ops::point_through(&screen, [m.f32(p), m.f32(p + 4), m.f32(p + 8)]);
                let x = ((f64::from(r[0]) / f64::from(r[3])) as f32) * 2.0;
                let y = ((f64::from(r[1]) / f64::from(r[3])) as f32) * -2.0;
                let z = (f64::from(((f64::from(r[2]) * 0.5 + 24.0) - 16.0) as f32) * 0.007_812_5) as f32;
                let q = normals + v * 16;
                corners.push(([x, y, z], [m.f32(q), m.f32(q + 4), m.f32(q + 8)]));
            }
            self.broken_screen.place(i as usize, face, &corners, &world);
        }
    }
}
