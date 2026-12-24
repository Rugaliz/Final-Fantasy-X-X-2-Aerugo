//! 0153 Pain: the attacker raises its hand (its point 2) and gathers there while the scene goes dark and blurs about it;
//! five seconds on, pieces burst out of the hand and the target is struck.
//!
//! Decompile: work/decomp/magic0153.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::{piece_draw, random, scatter, scatter_more};
use super::ego_files::random_unit;
use super::relocate;
use crate::chr::elements::{IDENTITY, apply4};

pub const TASK: u32 = 0x1031_77c0;
pub const JOB: u32 = 0x1000_7bf0;
/// Its state, and the seconds since the state's clock was set.
const STATE: u32 = 0x18;
const ALL: u32 = 0x1c;
const TIME: u32 = 0x20;
const FRAMES: u32 = 0x28;
const OVER: u32 = 10000;

/// The target's middle, the attacker's hand; the way between them and what turns it so.
const TARGET: u32 = 0x1031_79c0;
const HAND: u32 = 0x1031_7ce0;
const WAY: u32 = 0x1031_76c0;
const LOOK: u32 = 0x1031_7fc0;
/// The attacker's body (its handle).
const HANDLE: u32 = 0x1031_8010;
/// The scene's light, its colours, the blur.
const AMBIENT: u32 = 0x1031_9a80;
const COLOURS: u32 = 0x1031_7900;
const BLUR: u32 = 0x1031_7b80;
/// What gathers in the hand: its scale, matrix, sound and part.
const GATHER_SCALE: u32 = 0x1031_7620;
const GATHER: u32 = 0x1031_7d20;
const GATHER_SOUND: u32 = 0x1031_7c20;
const GATHER_PART: u32 = 0x1009_52d0;
/// The burst: the hand's matrix (its element 0xe), the pieces, the sound.
const HAND_MAT: u32 = 0x1031_9b40;
const PIECES: u32 = 0x1031_8020;
const BURST_SOUND: u32 = 0x1031_7c90;
/// The hit: its angles (the way turned half about x), scale, place, matrix, part and sound.
const HIT_ANGLES: u32 = 0x1031_76ec;
const HIT_SCALE: u32 = 0x1031_764c;
const HIT_PLACE: u32 = 0x1031_7678;
const HIT: u32 = 0x1031_7e6c;
const HIT_PART: u32 = 0x1009_53d0;
const HIT_SOUND: u32 = 0x1031_7c58;

/// This file's EgoAncBld beside what 0388's has: the way out (in the matrix), the place and the matrix it is thrown from, the
/// two shapes, its age, the pieces drawn last frame.
mod burst {
    pub const OUT: u32 = 0x38;
    pub const PLACE: u32 = 0x48;
    pub const MATRIX: u32 = 0x4c;
    pub const SHAPES: u32 = 0x50;
    pub const AGE: u32 = 0x58;
    pub const DRAWN: u32 = 0x5c;
    /// A piece's bytes.
    pub const SIZE: u32 = 0x34;
}

/// A piece: its place, its shape's frame and time, its way a frame, its size, which shape, its colour (the alpha its life),
/// how far it is out (of 1), its angle.
mod piece {
    pub const FRAME: u32 = 0x10;
    pub const TIME: u32 = 0x12;
    pub const WAY: u32 = 0x14;
    pub const SIZE: u32 = 0x20;
    pub const SHAPE: u32 = 0x24;
    pub const COLOUR: u32 = 0x28;
    pub const LIFE: u32 = 0x2b;
    pub const OUT: u32 = 0x2c;
    pub const ANGLE: u32 = 0x30;
}

const FRAME: f32 = f32::from_bits(0x3d08_8889);
const SEVEN_TENTHS: f32 = 0.7;

/// 0153's job (10007bf0).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    for at in [ALL, TIME] {
        let t = c.f32(d + at) + FRAME;
        c.set_f32(d + at, t);
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    let attacker = c.u32(c.eg.layout.file.attacker) as u8;
    if c.u32(d + STATE) == 0 {
        begins(c, attacker);
        c.set_u32(d + STATE, 10);
    }
    if c.u32(d + STATE) == 10 {
        gathers(c, attacker);
        c.set_u32(d + STATE, 0x14);
        c.set_f32(d + TIME, 0.0);
    }
    let time = c.f32(d + TIME);
    if c.u32(d + STATE) == 0x14 {
        if time < 2.2 {
            return;
        }
        let f = c.eg.layout.file;
        c.part_init(GATHER_PART, f.roots[1], GATHER, c.eg.group, f.env, 0);
        c.set_u32(d + STATE, 0x1e);
    }
    if c.u32(d + STATE) == 0x1e {
        if time < 5.0 {
            return;
        }
        bursts(c);
        c.set_u32(d + STATE, 0x28);
    }
    if c.u32(d + STATE) == 0x28 {
        if time < 5.2 {
            return;
        }
        hits(c, attacker);
        c.set_u32(d + STATE, 0x29);
    }
    match c.u32(d + STATE) {
        0x29 => {
            if c.h.api.as_deref().is_some_and(|a| a.motion_check(attacker) == 0) {
                return;
            }
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(attacker, 0);
            }
        }
        OVER => {}
        _ => return,
    }
    c.unlink(BLUR);
    c.colour_end(COLOURS);
    c.ambient_end(AMBIENT);
    c.item_remove(task);
}

/// 0x4c8: entry `n` of the file's vibrations on the pads' channel 7.
fn vibration(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = super::sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

fn sound(c: &mut Ctx, n: u32, matrix: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], matrix, f.parts_place, f.oef2, index);
    c.sound_starts(n);
}

/// The hand and the target, the dark and the blur.
fn begins(c: &mut Ctx, attacker: u8) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    vibration(c, 0);
    c.node_init(TARGET, Class::ChrPos, root);
    c.set_f32(TARGET + 0x28, 1.0);
    c.set_u8(TARGET + 0x2d, 1);
    let target = c.u8(f.targets);
    c.set_u8(TARGET + 0x2c, target);
    let handle = c.h.api.as_deref().map_or(0, |a| a.chr_handle(attacker));
    c.set_u32(HANDLE, handle);
    c.node_init(HAND, Class::Optpos, root);
    c.set_f32(HAND + 0x28, 1.0);
    c.set_u32(HAND + 0x2c, handle);
    c.set_u32(HAND + 0x30, 2);
    c.ambient_init(AMBIENT, root);
    c.set_vec(AMBIENT + 0x1c, [128.0; 4]);
    c.set_vec(AMBIENT + 0x2c, [128.0, 90.0, 90.0, 128.0]);
    c.set_f32(AMBIENT + 0x4c, 0.01);
    c.set_u32(AMBIENT + 0x54, 1);
    c.colour_init(COLOURS, root);
    colours_ease(c, [0.75, 0.75, 0.75, 1.0], 0.01);
    c.set_vec(COLOURS + 0x1c, [1.0; 4]);
    c.node_init(BLUR, Class::EgdBlur, f.roots[1]);
    c.set_u32(BLUR + 0x6c, HAND);
    c.set_u32(BLUR + 0x70, f.parts_mat);
    c.set_u8(BLUR + 0x74, 0);
    c.set_vec(BLUR + 0x1c, [128.0, 128.0, 128.0, 0.0]);
    c.set_vec(BLUR + 0x2c, [128.0, 128.0, 128.0, 90.0]);
    c.set_vec(BLUR + 0x3c, [0.0, 0.0, 0.0, 90.0]);
    c.set_f32(BLUR + 0x4c, 0.01);
    c.set_f32(BLUR + 0x50, 0.0);
    c.set_f32(BLUR + 0x54, 0.01);
    c.set_f32(BLUR + 0x58, 0.0);
    c.set_f32(BLUR + 0x5c, 1.0);
    c.set_u32(BLUR + 0x60, 0x3f71_eb85);
    c.set_u32(BLUR + 0x64, 0xbd61_47b0);
    c.set_u32(BLUR + 0x68, 0);
}

/// The colour ramp eased to `to`, by `k` a frame.
fn colours_ease(c: &mut Ctx, to: [f32; 4], k: f32) {
    let flags = c.u32(COLOURS + 0xac) | 1;
    c.set_u32(COLOURS + 0xac, flags);
    c.set_vec(COLOURS + 0x2c, to);
    c.set_f32(COLOURS + 0x9c, k);
    c.set_f32(COLOURS + 0xa0, 0.0);
}

/// The attacker's motion; the hand's matrix, turned the way to the target.
fn gathers(c: &mut Ctx, attacker: u8) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(attacker, 0xb8);
    }
    c.node_init(WAY, Class::IVec, root);
    c.node_init(LOOK, Class::LookAng, WAY);
    c.set_u32(LOOK + 0x2c, TARGET);
    c.set_u32(LOOK + 0x30, HAND);
    for at in [0x34, 0x38, 0x3c] {
        c.set_u32(LOOK + at, 0);
    }
    for at in [0x40, 0x44, 0x48] {
        c.set_f32(LOOK + at, 1.0);
    }
    c.set_u16(LOOK + 0x4c, 0);
    c.set_u8(LOOK + 0x4e, 0);
    c.vec_init(GATHER_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.14]);
    c.std_mat_init(GATHER, root, f.parts_mat, HAND, WAY, GATHER_SCALE);
    c.set_u8(GATHER + mat::ORDER, 1);
    sound(c, GATHER_SOUND, GATHER, 0);
}

/// The pieces burst out of the hand; the scene darkest, the blur going.
fn bursts(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let handle = c.u32(HANDLE);
    c.bone_mat_init(HAND_MAT, f.roots[0], [f.parts_place, f.parts_angles, f.parts_scale], handle, 0xe);
    c.node_init(PIECES, Class::AncBld, f.roots[1]);
    c.set_u16(PIECES + scatter::HOLDS, 0x80);
    c.set_u16(PIECES + scatter::SIZE, burst::SIZE as u16);
    c.set_u32(PIECES + scatter::FIRST, PIECES + scatter::PIECES);
    for at in [scatter::NEXT, scatter::LIVE, scatter::OLDEST] {
        c.set_u16(PIECES + at, 0);
    }
    c.set_u32(PIECES + burst::PLACE, HAND);
    c.set_u32(PIECES + burst::MATRIX, HAND_MAT);
    c.set_f32(PIECES + burst::AGE, 0.0);
    for k in 0..2 {
        let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, k);
        c.set_u32(PIECES + burst::SHAPES + 4 * k, shape);
    }
    c.set_vec(PIECES + burst::OUT, [0.0, -1.0, -1.0, 1.0]);
    colours_ease(c, [0.005, 0.005, 0.005, 1.0], SEVEN_TENTHS);
    c.set_f32(BLUR + 0x38, 0.0);
    c.set_f32(BLUR + 0x60, 1.0);
    c.set_f32(BLUR + 0x4c, SEVEN_TENTHS);
    c.set_f32(BLUR + 0x54, SEVEN_TENTHS);
    c.set_u32(BLUR + 0x68, 1);
    sound(c, BURST_SOUND, GATHER, 2);
}

/// The target is struck; the scene back as it was.
fn hits(c: &mut Ctx, attacker: u8) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let way = [0, 4, 8].map(|k| c.u32(WAY + node::VALUE + k));
    c.ivec_init(HIT_ANGLES, root, [way[0].wrapping_add(0x8000), way[1], way[2]]);
    c.vec_init(HIT_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.23]);
    let target = c.u8(f.targets);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(a.chr_handle(target), 0x11));
    c.vec_init(HIT_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.std_mat_init(HIT, root, f.parts_mat, HIT_PLACE, HIT_ANGLES, HIT_SCALE);
    c.set_u8(HIT + mat::ORDER, 1);
    c.part_init(HIT_PART, f.roots[1], HIT, c.eg.group, f.env, 1);
    vibration(c, 1);
    sound(c, HIT_SOUND, HIT, 1);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, -5, 0);
    }
    c.set_vec(COLOURS + 0x2c, [1.0; 4]);
    c.colour_ramp_end(COLOURS, 0.02, f32::from_bits(0x3f7f_be77));
    for k in 0..3 {
        c.set_f32(AMBIENT + 0x2c + 4 * k, 128.0);
    }
    for k in (0..16).step_by(4) {
        let by = c.f32(AMBIENT + 0x2c + k) - c.f32(AMBIENT + 0x1c + k);
        c.set_f32(AMBIENT + 0x3c + k, by);
    }
    c.set_f32(AMBIENT + 0x4c, 0.02);
    c.set_f32(AMBIENT + 0x50, 0.0);
    c.set_u32(AMBIENT + 0x54, 0);
}

/// EgdBlur's run in this file (10001000), its children run: the radial blur about the hand, its colour and size stepped.
pub fn blur_run(c: &mut Ctx, n: u32, frame: u8) {
    let centre = c.u32(n + 0x6c);
    c.run_node(centre, frame);
    let matrix = c.u32(n + 0x70);
    c.run_node(matrix, frame);
    let (alpha, size) = (c.f32(n + 0x28), c.f32(n + 0x5c));
    if 0.0 < alpha && 0.0 < size {
        let colour = c.vec(n + 0x1c).map(|v| v * 0.007_812_5);
        let p = c.vec(centre + node::VALUE);
        if let Some(m) = c.h.et.as_deref_mut() {
            m.blur_effect(0);
            m.blur_params(colour, [1.0 / size, 1.0 / size], [p[0], p[1], p[2], 1.0]);
        }
    }
    let eased = c.u32(n + 0x68) != 0;
    c.blur_steps(n, eased);
}

/// EgoAncBld's run in this file (10001980), its children run: for four tenths of a second 2 to 5 more pieces a frame from the
/// hand, each its own way out of it; all of them drawn, grown to seven tenths, falling, fading by 4 a frame. It goes once a
/// frame drew none.
pub fn pieces_run(c: &mut Ctx, n: u32, frame: u8) {
    let (place, matrix) = (c.u32(n + burst::PLACE), c.u32(n + burst::MATRIX));
    c.run_node(place, frame);
    c.run_node(matrix, frame);
    let age = c.f32(n + burst::AGE);
    if age < 0.4 {
        pieces_throw(c, n, place, matrix);
    } else if c.u32(n + burst::DRAWN) == 0 {
        c.unlink(n);
        for p in pieces(c, n) {
            c.e.render.push(super::RenderCall::Destroy { object: p + piece::FRAME, ref_index: 0 });
        }
        return;
    }
    let view = c.mat(c.eg.layout.file.view);
    let sine = crate::traced_tables::sine();
    let mut drawn = 0;
    for p in pieces(c, n) {
        let life = c.u8(p + piece::LIFE);
        if life == 0 {
            continue;
        }
        let out = c.f32(p + piece::OUT);
        let size = c.f32(p + piece::SIZE) * out;
        let angle = c.u32(p + piece::ANGLE);
        let sin = sine[(angle >> 4 & 0xfff) as usize];
        let cos = sine[(angle.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
        let mut m = IDENTITY;
        (m[0], m[1]) = (cos * size, sin * size);
        (m[4], m[5]) = (-(sin * size), cos * size);
        m[10] = size;
        m[12..].copy_from_slice(&apply4(&view, c.vec(p)));
        if out < SEVEN_TENTHS {
            let out = out + 0.07;
            c.set_f32(p + piece::OUT, if 1.0 < out { SEVEN_TENTHS } else { out });
        }
        let shape = c.u32(n + burst::SHAPES + 4 * c.u32(p + piece::SHAPE));
        piece_draw(c, p, shape, m, true);
        c.set_u8(p + piece::LIFE, life.wrapping_sub(4));
        let way = c.vec(p + piece::WAY);
        for k in 0..3 {
            let v = way[k] + c.f32(p + 4 * k as u32);
            c.set_f32(p + 4 * k as u32, v);
        }
        c.set_f32(p + piece::WAY + 4, way[1] + 0.03);
        drawn += 1;
    }
    c.set_u32(n + burst::DRAWN, drawn);
    c.set_f32(n + burst::AGE, age + FRAME);
}

/// The live pieces of the ring, the oldest first.
fn pieces(c: &Ctx, n: u32) -> Vec<u32> {
    let run = |k: usize| {
        let first = c.u32(n + scatter::RUNS[k]);
        (0..u32::from(c.u16(n + scatter::COUNTS[k]))).map(move |i| first + burst::SIZE * i)
    };
    run(0).chain(run(1)).collect()
}

fn pieces_throw(c: &mut Ctx, n: u32, place: u32, matrix: u32) {
    let count = (random(c) >> 2 & 3) as u16 + 2;
    let made = scatter_more(c, n, count);
    let to = apply4(&c.mat(matrix + mat::WORLD), c.vec(n + burst::OUT));
    let from = c.vec(matrix + mat::WORLD_PLACE);
    let way: [f32; 3] = std::array::from_fn(|k| to[k] - from[k]);
    for (first, count) in made {
        for i in 0..u32::from(count) {
            let p = first + burst::SIZE * i;
            c.set_u32(p + piece::FRAME, 0);
            let k = random_unit(c) - 0.99;
            let r = random(c);
            // One in four is a small one, upright.
            let small = r & 3 == 0;
            c.set_u16(p + piece::TIME, r as u16);
            c.set_u32(p + piece::SHAPE, u32::from(small));
            c.set_f32(p + piece::SIZE, if small { (k * 0.1 + 0.05) * 0.5 } else { 0.2 });
            c.set_u32(p + piece::COLOUR, if small { 0x8060_6060 } else { 0x8080_8000 });
            c.set_u32(p + piece::ANGLE, if small { 0 } else { r & 0xffff });
            c.set_f32(p + piece::OUT, 0.0);
            let speed = k * 2.0 + 0.2;
            for (axis, way) in way.iter().enumerate() {
                let each = (random_unit(c) - 0.99) * 0.5 + 0.8;
                c.set_f32(p + piece::WAY + 4 * axis as u32, each * (way * speed) * 0.7 * 0.25);
            }
            let at = c.vec(place + node::VALUE);
            c.set_vec(p, at);
        }
    }
}
