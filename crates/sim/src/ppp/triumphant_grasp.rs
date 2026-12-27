//! 0573 Triumphant Grasp: the final aeon sinks down before its target, seizes it, crushes it in its hand and flings it away.
//!
//! Decompile: work/magic/ego/own_573.c.

use super::ego::{Class, Ctx, add4, mat, node, sub4};
use super::ego_foes::APART;
use super::ego_walk::*;
use super::quake::rigid_inverse;
use super::rcef::vu0_normalize;
use crate::chr::elements::{IDENTITY, apply4, mul};

pub const TASK: u32 = 0x1009_69d0;
pub const JOB: u32 = 0x1000_7ee0;
const STATE: u32 = 0x18;
/// The first task's frames since it began, and the ones it waits; the others wait at the one place or the other.
const FRAMES: u32 = 0x1c;
const WAITS: u32 = 0x20;
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// The first task's: the attacker's character and the target's; the attacker's hand, the target's point 0x11 and the sound
/// there; the target drawn apart.
const ATTACKER: u32 = 0x24;
const TARGET: u32 = 0xbc;
const HAND: u32 = 0x39c;
const HAND_ELEMENT: u32 = 0x46;
const POINT: u32 = 0xec8;
const SOUND: u32 = 0xefc;
const DRAW: u32 = 0xea0;
/// The attacker's eyes: a matrix on its element; at each a point and a part's matrix and part; their scale.
const EYES: u32 = 0x248;
const EYES_ELEMENT: u32 = 0xc;
const EYE: [[u32; 3]; 2] = [[0x4f0, 0x970, 0x570], [0x530, 0xabc, 0x670]];
const EYE_SCALE: u32 = 0x1ac;
/// What is seen in the hand, and where in it: what gathers and what bursts, each scale, matrix, part.
const PALM: u32 = 0x154;
const GATHERS: [u32; 3] = [0x180, 0xc08, 0x770];
const BURSTS: [u32; 3] = [0x1d8, 0xd54, 0x870];

/// Its tasks, in its memory: the attacker, the target, what grows in the hand.
const STOOPS: u32 = 0xf34;
pub const STOOPS_JOB: u32 = 0x1000_72a0;
const SEIZED: u32 = 0x1140;
pub const SEIZED_JOB: u32 = 0x1000_77b0;
const GROWS: u32 = 0x1690;
pub const GROWS_JOB: u32 = 0x1000_70d0;

fn counted(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

fn gone(c: &mut Ctx, task: u32, d: u32) {
    c.item_remove(task);
    c.set_u32(d + STATE, GONE);
}

fn plays(c: &mut Ctx, chr: u32, n: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, n);
    }
}

fn ends_motion(c: &mut Ctx, chr: u32, how: i32) {
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.end_motion(slot, how);
    }
}

fn struck(c: &mut Ctx, how: u32) {
    let f = c.eg.layout.file;
    let (attacker, target) = (c.u32(f.attacker) as u8, i32::from(c.u8(f.targets)));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, target, how);
    }
}

/// 0573's job (10007ee0).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    let next = |c: &mut Ctx, state: u32, waits: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + WAITS, waits);
    };
    let waited = |c: &Ctx| !waits(c, d + WAITS);
    // A state that says so goes on into the next in the same frame.
    loop {
        match c.u32(d + STATE) {
            0 => {
                begins(c, d);
                c.set_u32(d + STATE, 10);
            }
            10 => {
                c.draw_apart(d + TARGET);
                next(c, 11, 0x32);
            }
            11 if waited(c) => {
                eyes_light(c, d);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => next(c, 0x15, 10),
            0x15 if waited(c) => {
                let root = c.eg.layout.file.roots[0];
                c.vec_init(d + PALM, Class::Vec, root, [12.0, -3.0, -3.0, 1.0]);
                in_hand(c, d, GATHERS, 0.08, 3);
                next(c, 0x1f, 0xe);
            }
            0x1f if waited(c) => {
                grows(c, d + GROWS, d + HAND, d + PALM);
                next(c, 0x33, 0x93);
            }
            0x33 if waited(c) => {
                in_hand(c, d, BURSTS, 0.17, 4);
                part_fades_to(c, d + GATHERS[2], [0.0; 4]);
                next(c, 0x34, 10);
            }
            0x34 if waited(c) => {
                struck(c, 4);
                c.set_u32(d + STATE, 0x35);
            }
            0x35 if part_faded(c, d + GATHERS[2]) => {
                c.part_free(d + GATHERS[2]);
                c.part_end(d + GATHERS[2]);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER if c.u32(d + SEIZED + STATE) == GONE => {
                let flags = c.u32(d + DRAW + 0x24) | 1;
                c.set_u32(d + DRAW + 0x24, flags);
                c.set_u32(d + STATE, OVER + 1);
            }
            0x2711 if c.u32(d + STOOPS + STATE) == GONE => {
                c.unlink(d + ATTACKER);
                c.chr_end(d + ATTACKER);
                c.item_remove(task);
            }
            _ => {}
        }
        break;
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    counted(c, d + WAITS);
}

/// The pair; the target drawn apart; the attacker's hand; the sound where the target is.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let (attacker, target) = (c.u32(f.attacker), u32::from(c.u8(f.targets)));
    c.chr_init(d + ATTACKER, root, attacker, 0);
    c.chr_init(d + TARGET, root, target, 0);
    c.node_init(d + DRAW, Class::ChrDraw, f.roots[1]);
    c.set_u32(d + DRAW + 0x1c, d + TARGET);
    c.set_u32(d + DRAW + 0x20, u32::from(APART));
    let handle = c.u32(d + ATTACKER + HANDLE);
    bone_mat_init(c, d + HAND, handle, HAND_ELEMENT);
    c.node_init(d + POINT, Class::Optpos, root);
    c.set_f32(d + POINT + 0x28, 1.0);
    let handle = c.u32(d + TARGET + HANDLE);
    c.set_u32(d + POINT + 0x2c, handle);
    c.set_u32(d + POINT + 0x30, 0x11);
    stoops(c, d + STOOPS, d + ATTACKER);
    seized(c, d + SEIZED, d + TARGET, d + ATTACKER, d + HAND);
    sound(c, d + SOUND, d + POINT, 0);
}

/// A light at each of the attacker's eyes.
fn eyes_light(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let handle = c.u32(d + ATTACKER + HANDLE);
    bone_mat_init(c, d + EYES, handle, EYES_ELEMENT);
    for ([point, ..], z) in EYE.into_iter().zip([-0.4, 0.4]) {
        c.node_init(d + point, Class::RtPos2, root);
        c.set_vec(d + point + 0x2c, [1.65, -0.14, z, 1.0]);
        c.set_u32(d + point + 0x3c, d + EYES);
    }
    c.vec_init(d + EYE_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.7]);
    for [point, matrix, part] in EYE {
        c.std_mat_init(d + matrix, root, f.parts_mat, d + point, f.parts_angles, d + EYE_SCALE);
        c.part_in(d + part, d + matrix, 1);
    }
}

/// Part `index` in the hand, its size `size`.
fn in_hand(c: &mut Ctx, d: u32, [scale, matrix, part]: [u32; 3], size: f32, index: u32) {
    let f = c.eg.layout.file;
    c.vec_init(d + scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
    c.std_mat_init(d + matrix, f.roots[0], d + HAND, d + PALM, f.parts_angles, d + scale);
    c.part_in(d + part, d + matrix, index);
}

/// What grows in the hand: its scale, matrix and part; how far it is (of 1).
const GROWN: [u32; 3] = [0x28, 0x54, 0x1a0];
const GROWN_FROM: u32 = 0x20;
const GROWN_BY: u32 = 0x24;

/// 10007170: it begins, with no size.
fn grows(c: &mut Ctx, d: u32, hand: u32, palm: u32) {
    let f = c.eg.layout.file;
    let [scale, matrix, part] = GROWN.map(|n| d + n);
    c.task_add(d, GROWS_JOB, d);
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 0.0]);
    c.std_mat_init(matrix, f.roots[0], hand, palm, f.parts_angles, scale);
    c.part_in(part, matrix, 0);
    for at in [GROWN_FROM, 0x1c, STATE] {
        c.set_u32(d + at, 0);
    }
}

/// Its job (100070d0).
pub fn job_grows(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + GROWN_BY, 0);
        c.set_u32(d + STATE, 1);
    }
    match c.u32(d + STATE) {
        1 => {
            let by = c.f32(d + GROWN_BY) + 0.008;
            c.set_f32(d + GROWN_BY, by);
            if 1.0 <= by {
                c.set_u32(d + STATE, OVER);
            }
        }
        OVER if part_over(c, d + GROWN[2]) => gone(c, task, d),
        _ => {}
    }
    let size = (c.f32(d + GROWN_BY) + c.f32(d + GROWN_FROM)) * 0.02 * 4.5;
    c.set_f32(d + GROWN[0] + node::VALUE + 0xc, size);
}

/// The attacker's: its place, scale, angles and the matrix that holds it; the ground under it, its character, which of its two
/// stances it is in, the frames since it began.
const HOLD: [u32; 4] = [0x17c, 0x1a8, 0x1d4, 0x30];
const STOOP_WAITS: u32 = 0x1c;
const STOOP_FRAMES: u32 = 0x20;
const STANCE: u32 = 0x24;
const STOOP_GROUND: u32 = 0x28;
const STOOP_CHR: u32 = 0x2c;
/// Its motions, out of motion 0xc9 or out of any other: it makes ready, waits, seizes, crushes, flings.
const MOTIONS: [[u32; 5]; 2] = [[0xca, 0xcb, 0xcc, 0xcd, 0xce], [0xd2, 0xd3, 0xd4, 0xd5, 0xd6]];

/// 100074c0: the attacker held where it is, 25 lower.
fn stoops(c: &mut Ctx, d: u32, chr: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, angles, matrix] = HOLD.map(|n| d + n);
    c.task_add(d, STOOPS_JOB, d);
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    c.vec_init(place, Class::Vec, root, [at[0], at[1] + 25.0, at[2], 1.0]);
    c.set_f32(d + STOOP_GROUND, at[1]);
    c.node_init(angles, Class::IVec, root);
    c.facing_angles(chr, angles + node::VALUE);
    scale_of(c, chr, scale);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    c.chr_hold_by(chr, matrix);
    let motion = c.h.api.as_deref().map_or(0, |a| a.motion_number(slot));
    c.set_u32(d + STANCE, u32::from(motion != 0xc9));
    c.set_u32(d + STOOP_CHR, chr);
    c.set_u32(d + STOOP_FRAMES, 0);
    c.set_u32(d + STATE, 0);
}

/// Its job (100072a0): its motions, and from the fortieth frame it rises back to where it stood.
pub fn job_stoops(c: &mut Ctx, task: u32, d: u32) {
    let chr = c.u32(d + STOOP_CHR);
    let motions = MOTIONS[c.u32(d + STANCE) as usize & 1];
    let slot = c.u32(chr + SLOT) as u8;
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let waited = !waits(c, d + STOOP_WAITS);
    let next = match c.u32(d + STATE) {
        0 => Some((0, 1, None)),
        1 if done => Some((1, 2, Some(0x45))),
        2 if waited => Some((2, 11, None)),
        11 if done => Some((3, 12, Some(0x1e))),
        12 if waited => Some((4, OVER + 1, None)),
        0x2711 if done => {
            c.chr_let_go(chr);
            ends_motion(c, chr, 0);
            gone(c, task, d);
            None
        }
        _ => None,
    };
    if let Some((motion, state, frames)) = next {
        plays(c, chr, motions[motion]);
        c.set_u32(d + STATE, state);
        if let Some(frames) = frames {
            c.set_u32(d + STOOP_WAITS, frames);
        }
    }
    let frames = c.u32(d + STOOP_FRAMES);
    c.set_u32(d + STOOP_FRAMES, frames.wrapping_add(1));
    let y = d + HOLD[0] + node::VALUE + 4;
    let (at, ground) = (c.f32(y), c.f32(d + STOOP_GROUND));
    if 0x27 < frames as i32 && ground < at {
        let up = at - 0.15;
        c.set_f32(y, if up <= ground { ground } else { up });
    }
    counted(c, d + STOOP_WAITS);
}

/// The target's: its scale, its angles, the matrix that carries it (an EgoMovMat); its character, the hand; the way it is
/// flung (from where, how far) and how much of it it has gone.
const CARRIED: [u32; 3] = [0x5c, 0xe0, 0x10c];
const FLUNG: u32 = 0x2c;
const SEIZED_CHR: u32 = 0x30;
const SEIZED_BY: u32 = 0x34;
const SEIZED_HAND: u32 = 0x38;
const FLUNG_FROM: u32 = 0x3c;
const FLUNG_WAY: u32 = 0x4c;
/// Where it lands: place, scale, matrix, part, sound.
const LANDS: [u32; 5] = [0x88, 0xb4, 0x2bc, 0x410, 0x510];

/// This file's EgoMovMat beside a matrix node's: it goes from one matrix to another without a jump: to go over, the matrix it
/// goes over to, how it lies in the one it is in (its turn and place), its size there, its character.
pub(super) mod carry {
    pub const GOES: u32 = 0x149;
    pub const TO: u32 = 0x14c;
    pub const LIES: u32 = 0x150;
    pub const PLACE: u32 = 0x190;
    pub const KEPT: u32 = 0x1a0;
    pub const SIZE: u32 = 0x1a4;
    pub const NEXT_SIZE: u32 = 0x1a8;
    pub const CHR: u32 = 0x1ac;
}

/// 10007b70: the target held far out before the attacker, 25 lower.
fn seized(c: &mut Ctx, d: u32, chr: u32, by: u32, hand: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [scale, angles, matrix] = CARRIED.map(|n| d + n);
    c.task_add(d, SEIZED_JOB, d);
    scale_of(c, chr, scale);
    c.node_init(angles, Class::IVec, root);
    c.facing_angles(chr, angles + node::VALUE);
    carry_init(c, matrix, angles, scale, chr);
    c.set_u8(matrix + mat::ORDER, 1);
    let handle = c.u32(by + HANDLE);
    match c.h.api.as_deref().and_then(|a| a.chr_root(handle)) {
        Some(stands) => {
            let at = apply4(&stands, [500.0, -2000.0, f32::from_bits(0xc67d_2001), 1.0]);
            c.set_vec(matrix + carry::PLACE, [at[0], at[1] + 25.0, at[2], at[3]]);
        }
        None => c.gap("0x348: the matrix of a body before its first batch"),
    }
    c.chr_hold_by(chr, matrix);
    for (at, v) in [(SEIZED_HAND, hand), (SEIZED_CHR, chr), (SEIZED_BY, by), (0x28, 0), (0x1c, 0), (STATE, 0)]
    {
        c.set_u32(d + at, v);
    }
}

/// Its job (100077b0).
pub fn job_seized(c: &mut Ctx, task: u32, d: u32) {
    let matrix = d + CARRIED[2];
    let chr = c.u32(d + SEIZED_CHR);
    let goes_over = |c: &mut Ctx, to: u32, size: f32| {
        c.set_u32(matrix + carry::TO, to);
        c.set_u8(matrix + carry::GOES, 1);
        c.set_f32(matrix + carry::NEXT_SIZE, size);
    };
    // A state that says so goes on into the next in the same frame.
    loop {
        match c.u32(d + STATE) {
            0 => {
                c.set_u32(d + WAITS, 0x1b);
                c.set_u32(d + STATE, 1);
            }
            1 if !waits(c, d + WAITS) => {
                let hand = c.u32(d + SEIZED_HAND);
                goes_over(c, hand, 0.25);
                let x = d + CARRIED[1] + node::VALUE;
                let turned = c.u32(x).wrapping_sub(0x1800);
                c.set_u32(x, turned);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + WAITS, 0x11a);
            }
            11 if !waits(c, d + WAITS) => {
                let (world, frame) = (c.eg.layout.file.parts_mat, c.u8(c.eg.layout.file.frame));
                goes_over(c, world, 1.0);
                c.run_node(matrix, frame);
                let from = c.vec(matrix + carry::PLACE);
                c.set_vec(d + FLUNG_FROM, from);
                let slot = c.u32(chr + SLOT) as u8;
                let home = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
                c.set_vec(d + FLUNG_WAY, sub4(home, from));
                c.set_u32(d + STATE, 0x15);
                c.set_u32(d + FLUNG, 0);
                c.set_u32(d + WAITS, 4);
                continue;
            }
            0x15 => {
                let part = c.f32(d + FLUNG) + 0.2;
                c.set_f32(d + FLUNG, part);
                let (from, way) = (c.vec(d + FLUNG_FROM), c.vec(d + FLUNG_WAY));
                let at = add4(from, way.map(|v| v * part));
                c.set_vec(matrix + carry::PLACE, [at[0], at[1], at[2], 1.0]);
                if c.u32(d + WAITS) == 0 {
                    plays(c, chr, 0x49);
                }
                if 1.0 <= part {
                    let at = add4(from, way);
                    c.set_vec(matrix + carry::PLACE, [at[0], at[1], at[2], 1.0]);
                    lands(c, d, chr);
                    c.set_u32(d + STATE, OVER);
                }
            }
            OVER => gone(c, task, d),
            _ => {}
        }
        break;
    }
    counted(c, d + WAITS);
}

/// The target let go where it was before, with a burst and a sound; it is struck.
fn lands(c: &mut Ctx, d: u32, chr: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, matrix, part, noise] = LANDS.map(|n| d + n);
    c.chr_let_go(chr);
    let at = c.vec(d + CARRIED[2] + carry::PLACE);
    c.vec_init(place, Class::Vec, root, [at[0], at[1] - 0.2, at[2], at[3]]);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 0.8]);
    c.std_mat_init(matrix, root, f.parts_mat, place, f.parts_angles, scale);
    c.part_in(part, matrix, 2);
    sound(c, noise, place, 1);
    struck(c, 2);
    ends_motion(c, chr, 5);
}

/// This file's EgoMovMat's construction (10003660).
pub(super) fn carry_init(c: &mut Ctx, n: u32, angles: u32, scale: u32, chr: u32) {
    let f = c.eg.layout.file;
    c.node_init(n, Class::MovMat, f.roots[0]);
    for (at, v) in [
        (mat::PLACE_NODE, f.parts_place),
        (mat::ANGLE_NODE, angles),
        (mat::SCALE_NODE, scale),
        (mat::PARENT, f.parts_mat),
        (carry::CHR, chr),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_u16(n + mat::ORDER, 0);
    for at in [carry::KEPT, carry::NEXT_SIZE, carry::SIZE] {
        c.set_f32(n + at, 1.0);
    }
    c.set_vec(n + mat::WORLD + 0x10, [0.0, 1.0, 0.0, 0.0]);
    for k in 0..3 {
        c.set_u32(n + mat::ANGLES + 4 * k, 0);
    }
    for at in [carry::LIES, mat::TURN, mat::WORLD_TURN, mat::ROWS] {
        c.set_mat(n + at, &IDENTITY);
    }
    let s = c.vec(f.parts_scale + node::VALUE);
    c.set_vec(n + mat::SCALE, s);
}

/// Its run (100037a0), its children run: its world matrix from the matrix it is in; told to go over to another, how it lies in
/// that one worked out, for the next frame. Then its character's elements by it, and its weapons'.
pub fn carry_run(c: &mut Ctx, n: u32, frame: u8) {
    let parent = c.u32(n + mat::PARENT);
    let (angles, scale) = (c.u32(n + mat::ANGLE_NODE), c.u32(n + mat::SCALE_NODE));
    for node in [scale, angles, parent] {
        c.run_node(node, frame);
    }
    let a = c.ints(angles + node::VALUE);
    let Some(turn) = super::ego::turn(c.u8(n + mat::ORDER), [a[0], a[1], a[2]]) else {
        return c.gap("an order of turns");
    };
    let lies = c.mat(n + carry::LIES);
    let turned = mul(&lies, &turn);
    c.set_mat(n + mat::TURN, &turned);
    let s = c.vec(scale + node::VALUE);
    let size = s[3] * c.f32(n + carry::SIZE);
    for r in 0..3 {
        let row: [f32; 4] = std::array::from_fn(|k| turned[4 * r + k] * (s[r] * size));
        c.set_vec(n + mat::ROWS + 0x10 * r as u32, row);
    }
    let place = c.vec(n + carry::PLACE);
    c.set_vec(n + mat::PLACE, place);
    let of = c.vec(parent + mat::SCALE);
    c.set_vec(n + mat::SCALE, std::array::from_fn(|k| of[k] * s[k]));
    let parent_turn = c.mat(parent + mat::WORLD_TURN);
    c.set_mat(n + mat::WORLD_TURN, &mul(&parent_turn, &turned));
    let world = mul(&c.mat(parent + mat::WORLD), &c.mat(n + mat::ROWS));
    c.set_mat(n + mat::WORLD, &world);
    let (at, of) = (apply4(&parent_turn, place), c.vec(parent + mat::WORLD_PLACE));
    let at = [at[0] + of[0], at[1] + of[1], at[2] + of[2], at[3]];
    c.set_vec(n + mat::WORLD_PLACE, at);
    if c.u8(n + carry::GOES) != 0 {
        let to = c.u32(n + carry::TO);
        let size = c.f32(n + carry::NEXT_SIZE);
        c.set_f32(n + carry::SIZE, size);
        c.run_node(to, frame);
        let back = rigid_inverse(&c.mat(to + mat::WORLD));
        let lies = mul(&back, &mul(&parent_turn, &lies));
        for r in 0..3 {
            let row = vu0_normalize(std::array::from_fn(|k| lies[4 * r + k]));
            c.set_vec(n + carry::LIES + 0x10 * r as u32, row);
        }
        let place = apply4(&back, at).map(|v| v * size);
        c.set_vec(n + carry::PLACE, [place[0], place[1], place[2], 1.0]);
        c.set_u32(n + mat::PARENT, to);
        c.set_u8(n + carry::GOES, 0);
    }
    // (0577's stops here: its body reads the matrix by itself.)
    if c.eg.layout.magic == 577 {
        return;
    }
    let chr = c.u32(n + carry::CHR);
    let (slot, handle, held) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE), c.u16(chr + FLAGS) & 0x10 != 0);
    let world = c.mat(n + mat::WORLD);
    let Some(api) = c.h.api.as_deref_mut() else { return };
    if held {
        api.set_org(handle, Some(world));
    }
    api.elements_again(handle);
    for k in 0..2 {
        let weapon = api.weapon_handle(slot, k);
        if weapon != 0 {
            api.elements_again(weapon);
        }
    }
}
