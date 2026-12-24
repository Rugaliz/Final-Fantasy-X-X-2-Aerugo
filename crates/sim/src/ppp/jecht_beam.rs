//! 0482 Jecht Beam: Braska's Final Aeon gathers light at its eyes and lets it go at its target.
//!
//! Decompile: work/magic/ego/own_482.c.

use super::ego::{Class, Ctx};
use super::ego_walk::*;

pub const TASK: u32 = 0x1007_4230;
pub const JOB: u32 = 0x1000_6e10;
const STATE: u32 = 0x18;
const FRAMES: u32 = 0x1c;
const WAITS: u32 = 0x20;
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// Its memory: the targets and the first's character, the attacker's; where the target is struck, where the beam leaves (a
/// point on a matrix of the attacker's element).
const TARGETS: u32 = 0x24;
const TARGET: u32 = 0x40;
const ATTACKER: u32 = 0x514;
const STRUCK: u32 = 0x5ac;
const LEAVES: u32 = 0x630;
const EYES: u32 = 0x6b4;
const ELEMENT: u32 = 0xc;
/// The beam and the hit: scale, matrix, part, sound.
const BEAM: [u32; 4] = [0x5d8, 0x808, 0xab0, 0xcb0];
const HIT: [u32; 4] = [0x604, 0x95c, 0xbb0, 0xce8];
const COLOURS: u32 = 0x102f_5240;
/// The attacker's motions: a task of its own, its frames to wait.
const MOVES: u32 = 0xd20;
pub const MOVES_JOB: u32 = 0x1000_6d00;
const MOVES_WAIT: u32 = 0x34;

/// The motion it holds its charge in, and the ones it fires with: out of that, out of any other.
const CHARGED: u8 = 0x79;
const FIRES: [u32; 2] = [0x7a, 0x8a];

fn attacker(c: &Ctx) -> u8 {
    c.u32(c.eg.layout.file.attacker) as u8
}

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

fn counted(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

/// 0482's job (10006e10).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        begins(c, d);
        c.set_u32(d + WAITS, 0x19);
        c.set_u32(d + STATE, 11);
    }
    if c.u32(d + STATE) == 11 && !waits(c, d + WAITS) {
        hits(c, d);
        c.set_u32(d + STATE, OVER);
    }
    if c.u32(d + STATE) == OVER && c.u32(d + MOVES + STATE) == GONE {
        c.unlink(d + TARGETS);
        c.unlink(d + ATTACKER);
        c.chr_end(d + ATTACKER);
        c.item_remove(task);
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    counted(c, d + WAITS);
}

/// The beam from the attacker to its target, the scene dark, the sound; the attacker's motions on their way.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let from = c.u32(f.attacker);
    c.chr_init(d + ATTACKER, root, from, 0);
    c.tgts_init(d + TARGETS, root, from, 0, 0);
    let handle = c.u32(d + TARGET + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
    c.vec_init(d + STRUCK, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    let handle = c.u32(d + ATTACKER + HANDLE);
    bone_mat_init(c, d + EYES, handle, ELEMENT);
    c.node_init(d + LEAVES, Class::RtPos2, root);
    let motion = c.h.api.as_deref().map_or(0, |a| a.motion_number(from as u8));
    let [x, z] = if u32::from(motion) == FIRES[0] { [1.0, 1.0] } else { [1.25, -0.4] };
    c.set_vec(d + LEAVES + 0x2c, [x, -0.2, z, 1.0]);
    c.set_u32(d + LEAVES + 0x3c, d + EYES);
    lights(c, d, BEAM, [LEAVES, STRUCK], f32::from_bits(0x3e19_999a), 1);
    c.colour_init(COLOURS, f.roots[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 0.025);
    sound(c, d + BEAM[3], d + LEAVES, 0);
    let moves = d + MOVES;
    c.task_add(moves, MOVES_JOB, moves);
    c.set_u32(moves + 0x3c, d + ATTACKER);
    c.set_u32(moves + 0x30, 0);
    c.set_u32(moves + STATE, 0);
}

/// Part `index` in a matrix that looks from one place to the other, its size `size`.
fn lights(
    c: &mut Ctx,
    d: u32,
    [scale, matrix, part, _]: [u32; 4],
    [from, to]: [u32; 2],
    size: f32,
    index: u32,
) {
    let root = c.eg.layout.file.roots[0];
    c.vec_init(d + scale, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    way_init(c, d + matrix, d + from, d + scale, d + to);
    c.part_in(d + part, d + matrix, index);
}

/// The target struck; the scene black but for a little blue, and back to what it was.
fn hits(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    lights(c, d, HIT, [STRUCK, LEAVES], f32::from_bits(0x4002_8f5d), 0);
    let (from, to) = (attacker(c), i32::from(c.u8(f.targets)));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(from, to, 0);
    }
    sound(c, d + HIT[3], d + STRUCK, 1);
    for (k, v) in [0.0, 0.0, 0.1].into_iter().enumerate() {
        c.set_f32(COLOURS + 0x1c + 4 * k as u32, v);
    }
    c.set_vec(COLOURS + 0x4c, [0.0, 0.0, 0.1, 0.0]);
    colours_to(c, COLOURS, 1.0);
    c.colour_ramp_end(COLOURS, 0.015, 1.0);
}

/// The attacker's job (10006d00).
pub fn job_moves(c: &mut Ctx, task: u32, d: u32) {
    let slot = attacker(c);
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
        c.set_u32(d + MOVES_WAIT, 10);
    }
    match c.u32(d + STATE) {
        1 if !waits(c, d + MOVES_WAIT) => {
            if let Some(api) = c.h.api.as_deref_mut() {
                let fires = FIRES[usize::from(api.motion_number(slot) != CHARGED)];
                api.effect_motion(slot, fires);
            }
            c.set_u32(d + STATE, 11);
        }
        11 if c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0) => {
            c.item_remove(task);
            c.set_u32(d + STATE, GONE);
        }
        _ => {}
    }
    counted(c, d + MOVES_WAIT);
}
