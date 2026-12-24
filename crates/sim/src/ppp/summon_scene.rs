//! What the files that bring an aeon out of the ground have alike (0042 at Luca, 0533): the camera's matrix, the two trails about
//! what rises, the models that climb with it, the radial blur.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::random;
use super::ego_files::random_unit;
use super::relocate;

/// EgoCamMat's own nodes and fields: its place, scale and angles; the focus and the eye, each a matrix and a point in it; how much of
/// the way to a new focus it goes in a frame; the camera.
pub mod camera {
    pub const PLACE: u32 = 0x17c;
    pub const SCALE: u32 = 0x1a8;
    pub const ANGLES: u32 = 0x1d4;
    pub const FOCUS_MATRIX: u32 = 0x15c;
    pub const EYE_MATRIX: u32 = 0x160;
    pub const FOCUS: u32 = 0x164;
    pub const EYE: u32 = 0x168;
    pub const EASE: u32 = 0x16c;
    pub const HANDLE: u32 = 0x170;
    pub const AHEAD: u32 = 0x178;
}

/// EgoCamMat's construction (10003960 in 0042, 10003720 in 0533) but for its camera: the focus and the eye, each a matrix and a
/// point.
pub fn camera_mat_init(c: &mut Ctx, n: u32, root: u32, focus: [u32; 2], eye: [u32; 2]) {
    let parts = c.eg.layout.file.parts_mat;
    c.std_mat_init(n, root, parts, n + camera::PLACE, n + camera::ANGLES, n + camera::SCALE);
    let d = c.descriptor(Class::CamMat);
    c.set_u32(n, d);
    c.ivec_init(n + camera::ANGLES, n, [0; 3]);
    c.set_u32(n + camera::ANGLES + 0x28, 1);
    c.vec_init(n + camera::SCALE, Class::Vec, n, [1.0; 4]);
    c.vec_init(n + camera::PLACE, Class::Vec, n, [0.0, 0.0, 0.0, 1.0]);
    c.set_u32(n + camera::FOCUS_MATRIX, focus[0]);
    c.set_u32(n + camera::FOCUS, focus[1]);
    c.set_u32(n + camera::EYE_MATRIX, eye[0]);
    c.set_u32(n + camera::EYE, eye[1]);
    c.set_u8(n + camera::AHEAD, 0);
}

/// Two trails: for each a point beside what rises, that point in the world two ways (added to where it is, in its matrix), the last
/// 64 of them, the trail's node.
pub struct Trails {
    pub out: u32,
    pub sum: u32,
    pub point: u32,
    pub stack: u32,
    pub buffer: u32,
    pub trail: u32,
}

impl Trails {
    const NODES: [u32; 5] = [0x2c, 0x34, 0x34, 0x3c, 0x24];

    /// About what rises at `at` in the matrix `matrix`.
    pub fn init(&self, c: &mut Ctx, [at, matrix]: [u32; 2]) {
        let [root, parts] = c.eg.layout.file.roots;
        for k in 0..2 {
            let [out, sum, point, stack, trail] = self.nodes(k);
            c.node_init(out, Class::Vec, root);
            c.set_f32(out + 0x20, f32::from_bits(0x479e_b100));
            c.set_f32(out + 0x28, 1.0);
            c.node_init(sum, Class::SumVec, root);
            c.set_u32(sum + 0x2c, out);
            c.set_u32(sum + 0x30, at);
            c.node_init(point, Class::RtPos, root);
            c.set_u32(point + 0x2c, out);
            c.set_u32(point + 0x30, matrix);
            c.node_init(stack, Class::VecStk, root);
            c.set_u32(stack + 0x20, self.buffer + k * 0x400);
            c.set_u32(stack + 0x30, 0);
            c.set_u16(stack + 0x34, 0);
            c.set_u32(stack + 0x1c, 0x10_0040);
            c.set_u32(stack + 0x38, point);
            c.node_init(trail, Class::DttTail, parts);
            c.set_u32(trail + 0x1c, stack);
            c.set_u16(trail + 0x20, (k * 3 + 4) as u16);
        }
        for (k, [x, z]) in [[-6000.0, 3000.0], [4000.0, 0.0]].into_iter().enumerate() {
            let [out, ..] = self.nodes(k as u32);
            c.set_f32(out + 0x1c, x);
            c.set_f32(out + 0x24, z);
        }
    }

    fn nodes(&self, k: u32) -> [u32; 5] {
        let first = [self.out, self.sum, self.point, self.stack, self.trail];
        std::array::from_fn(|i| first[i] + k * Self::NODES[i])
    }

    pub fn end(&self, c: &mut Ctx) {
        for n in (0..2).flat_map(|k| self.nodes(k)) {
            c.unlink(n);
        }
    }
}

/// The four models' places in their task's data: place, scale, how it grows, angles, how they turn (0x2c apart), matrix, model.
const MODELS: u32 = 4;
const PLACES: u32 = 0x84;
const SCALES: u32 = 0x134;
const GROWTHS: u32 = 0x1e4;
const ANGLES: u32 = 0x294;
const TURNS: u32 = 0x344;
const MATRICES: u32 = 0x3f4;
const CLIMBERS: u32 = 0x924;
const NODE: u32 = 0x2c;

/// Every 0.17 s, up to four times, a model (entry 0 of `models`) 320 below what rises: twice as high as wide, half round, turning
/// and growing by chance. `count` and `time`: how many there are, the time since the last.
pub fn model_climbs(c: &mut Ctx, d: u32, [count, time]: [u32; 2], rises: u32, models: u32) {
    let k = c.u32(count);
    if MODELS as i32 <= k as i32 || c.f32(time) < f32::from_bits(0x3e2e_147b) {
        return;
    }
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let any = random(c);
    let [place, scale, growth, angles, turns] =
        [PLACES, SCALES, GROWTHS, ANGLES, TURNS].map(|n| d + n + k * NODE);
    let p = c.vec(rises + mat::WORLD_PLACE);
    c.vec_init(place, Class::Vec, root, [p[0], p[1] + 320.0, p[2], p[3]]);
    let s = c.vec(f.parts_scale + node::VALUE);
    c.vec_init(scale, Class::Vec, root, [s[0], 2.0, s[2], 0.0]);
    c.ivec_init(angles, root, [0x8000, any & 0xffff, 0]);
    c.node_init(turns, Class::AddIVec, angles);
    for (i, v) in [0, (any & 0x400) + 0x200, 0].into_iter().enumerate() {
        c.set_u32(turns + node::VALUE + 4 * i as u32, v);
    }
    c.node_init(growth, Class::AddVec, scale);
    let still = c.vec(f.parts_place + node::VALUE);
    let by = (random_unit(c) - f32::from_bits(0x3f7d_70a4)) * f32::from_bits(0x39d1_b717)
        + f32::from_bits(0x38d1_b717);
    c.set_vec(growth + node::VALUE, [still[0], still[1], still[2], by]);
    let matrix = d + MATRICES + k * 0x14c;
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    let model = relocate::oef2_get(&c.e.space, models, 4, 0);
    let climber = d + CLIMBERS + k * 0x28;
    c.omd_init(climber, f.roots[1], matrix, model, 0x8080_8080);
    c.set_u8(climber + 0x27, 0x40);
    c.set_u32(count, k + 1);
    c.set_f32(time, 0.0);
}

/// EgdBlur2's: its colour (its strength last) and the one it goes to, how fast it and its size go there, the size and the one it goes
/// to, its flags, the point it is about, a matrix.
pub mod blur {
    pub const COLOUR: u32 = 0x1c;
    pub const COLOUR_TO: u32 = 0x2c;
    /// From what it was to that (not eased), and by how much of it a frame (eased: of what is left).
    pub const COLOUR_WAY: u32 = 0x3c;
    pub const SIZE_WAY: u32 = 0x64;
    pub const FAST: [u32; 2] = [0x4c, 0x54];
    pub const SIZE: u32 = 0x5c;
    pub const SIZE_TO: u32 = 0x60;
    pub const FLAGS: u32 = 0x68;
    pub const ABOUT: u32 = 0x6c;
    pub const MATRIX: u32 = 0x70;
    pub const HELD: u32 = 0x74;
    pub const ON: u32 = 1;
    pub const EASED: u32 = 2;
}

/// EgdBlur2's run (10001160 in 0533): while it is on, the picture blurred about its point, as far as its size says; then its colour
/// and size on their way.
pub fn blur_run(c: &mut Ctx, n: u32) {
    let flags = c.u32(n + blur::FLAGS);
    let (colour, size) = (c.vec(n + blur::COLOUR), c.f32(n + blur::SIZE));
    if flags & blur::ON != 0 && 0.0 < colour[3] && 0.0 < size {
        let p = c.vec(c.u32(n + blur::ABOUT) + node::VALUE);
        if let Some(m) = c.h.et.as_deref_mut() {
            m.blur_effect(0);
            m.blur_params(colour.map(|v| v * 0.007_812_5), [1.0 / size; 2], [p[0], p[1], p[2], 1.0]);
        }
    }
    c.blur_steps(n, flags & blur::EASED != 0);
}
