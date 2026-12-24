//! 0514 Passado: Mindy gathers light before her, then fires it at her target shot after shot, sixteen of them.
//!
//! Decompile: work/magic/ego/own_514.c.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::random;
use super::ego_files::random_unit;
use super::ego_walk::{HANDLE, SLOT};
use super::relocate;

pub const TASK: u32 = 0x100a_2150;
pub const JOB: u32 = 0x1000_7de0;
/// Any task's: its state, the frames it counts, how many times more.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x1c;
const LEFT: u32 = 0x20;
/// The states a task is told to end with and says it is gone with; a task waiting for others looks for either's bits.
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// The first task's: the targets and the first's character, the attacker's character.
const TARGETS: u32 = 0x24;
const TARGET: u32 = 0x40;
const ATTACKER: u32 = 0x514;
/// The attacker's place, scale, angles and matrix; the target's place (its point 0x11), scale and matrix.
const PLACE: u32 = 0x5ac;
const SCALE: u32 = 0x5d8;
const ANGLES: u32 = 0x65c;
const MATRIX: u32 = 0x688;
const TARGET_PLACE: u32 = 0x604;
const TARGET_SCALE: u32 = 0x630;
const TARGET_MATRIX: u32 = 0x7d4;
const COLOURS: u32 = 0x1032_4c40;
const SOUND: u32 = 0x1032_4ee0;

/// Its tasks, in its memory: the attacker's motions, the light gathered, the shots, the attacker's glow.
const MOVES: u32 = 0x920;
pub const MOVES_JOB: u32 = 0x1000_6b40;
const GATHERS: u32 = 0x950;
pub const GATHERS_JOB: u32 = 0x1000_6f40;
const SHOOTS: u32 = 0xc20;
pub const SHOOTS_JOB: u32 = 0x1000_7cd0;
const GLOWS: u32 = 0x26f0;
pub const GLOWS_JOB: u32 = 0x1000_6c90;
/// The shots' own: a volley, and in it five muzzle flashes and five hits, used in turn.
const VOLLEY: u32 = 0x40;
pub const VOLLEY_JOB: u32 = 0x1000_78f0;
const FLASHES: u32 = 0x2d8;
const FLASH_SIZE: u32 = 0x1ec;
pub const FLASH_JOB: u32 = 0x1000_7660;
const HITS: u32 = 0xc80;
const HIT_SIZE: u32 = 0x2d0;
pub const HIT_JOB: u32 = 0x1000_7260;
/// How many of each there are.
const EACH: u32 = 5;

/// A part's flags: its colour on its way, its end.
const PART_FLAGS: u32 = 0xe8;

fn counted(c: &mut Ctx, d: u32) {
    let count = c.u32(d + COUNT).wrapping_sub(1);
    c.set_u32(d + COUNT, count);
}

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

/// Whether every task of these says it is over or gone.
fn all_over(c: &Ctx, tasks: impl IntoIterator<Item = u32>) -> bool {
    tasks.into_iter().fold(GONE, |bits, t| bits & c.u32(t + STATE)) != 0
}

fn gone(c: &mut Ctx, task: u32, d: u32) {
    c.item_remove(task);
    c.set_u32(d + STATE, GONE);
}

/// 0514's job (10007de0).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    // A state that says so goes on into the next in the same frame.
    loop {
        match c.u32(d + STATE) {
            0 => {
                begins(c, d);
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 if 0x27 < c.u32(d + COUNT) as i32 => {
                gathers(c, d + GATHERS, d + MATRIX);
                c.set_u32(d + STATE, 11);
            }
            11 if 0x28 <= c.u32(d + COUNT) as i32 => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                let shoots = d + SHOOTS;
                c.task_add(shoots, SHOOTS_JOB, shoots);
                c.set_u32(shoots + VOLLEY + STATE, GONE);
                for (at, v) in [(0x24, MATRIX), (0x28, TARGET_MATRIX), (0x2c, TARGET), (0x30, ANGLES)] {
                    c.set_u32(shoots + at, d + v);
                }
                c.set_u32(shoots + STATE, 0);
                c.set_u32(d + STATE, 0x1f);
                c.set_u32(d + LEFT, 0x27);
            }
            0x1f if !waits(c, d + LEFT) => {
                c.set_u32(d + STATE, 0x20);
                c.set_u32(d + LEFT, 0x5a);
                c.set_u32(d + MOVES + STATE, 10);
            }
            0x20 if !waits(c, d + LEFT) => {
                c.set_u32(d + GATHERS + STATE, 0x14);
                c.set_u32(d + SHOOTS + STATE, OVER);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                c.set_u32(d + LEFT, 0x14);
                c.set_u32(d + STATE, 0x15);
            }
            0x15 if !waits(c, d + LEFT) => {
                colours_to(c, 1.0);
                c.colour_ramp_end(COLOURS, 0.02, 1.0);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER if all_over(c, [GLOWS, SHOOTS, GATHERS, MOVES].map(|t| d + t)) => {
                c.unlink(d + TARGETS);
                c.unlink(d + ATTACKER);
                c.chr_end(d + ATTACKER);
                c.item_remove(task);
            }
            _ => {}
        }
        break;
    }
    let (count, left) = (c.u32(d + COUNT), c.u32(d + LEFT));
    c.set_u32(d + COUNT, count.wrapping_add(1));
    c.set_u32(d + LEFT, left.wrapping_sub(1));
}

/// The scene's colours on their way to `to`.
fn colours_to(c: &mut Ctx, to: f32) {
    for k in 0..3 {
        c.set_f32(COLOURS + 0x2c + 4 * k, to);
    }
    c.set_vec(COLOURS + 0x5c, [to; 4]);
}

/// The pair, where they are; the scene goes dark, the sound begins, the attacker moves and glows.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    vibration(c, 0);
    let attacker = c.u32(f.attacker);
    c.chr_init(d + ATTACKER, root, attacker, 0);
    c.tgts_init(d + TARGETS, root, attacker, 0, 0);
    let handle = c.u32(d + ATTACKER + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    c.vec_init(d + PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    scale_of(c, d + ATTACKER, d + SCALE);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(d + ATTACKER, d + ANGLES + node::VALUE);
    c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
    let handle = c.u32(d + TARGET + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
    c.vec_init(d + TARGET_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    scale_of(c, d + TARGET, d + TARGET_SCALE);
    c.std_mat_init(d + TARGET_MATRIX, root, f.parts_mat, d + TARGET_PLACE, d + ANGLES, d + TARGET_SCALE);
    c.colour_init(COLOURS, f.roots[1]);
    colours_to(c, 0.5);
    c.colour_ramp(COLOURS, 0.03);
    c.se_init(SOUND, root, d + MATRIX, f.parts_place, f.oef2, 0);
    c.sound_starts(SOUND);
    let moves = d + MOVES;
    c.task_add(moves, MOVES_JOB, moves);
    c.set_u32(moves + 0x20, d + ATTACKER);
    c.set_u32(moves + STATE, 0);
    let glows = d + GLOWS;
    c.task_add(glows, GLOWS_JOB, glows);
    glow_point(c, glows, d + MATRIX);
    c.set_u32(glows + 0x24, d + ATTACKER);
    c.set_u32(glows + STATE, 0);
}

/// 10002630: a character's scale, w its model's size / 1000.
fn scale_of(c: &mut Ctx, chr: u32, n: u32) {
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    let (s, size) =
        c.h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_scale(0, slot, true), a.data_scale(handle)));
    let root = c.eg.layout.file.roots[0];
    c.vec_init(n, Class::Vec, root, [s[0], s[1], s[2], size * 0.001]);
}

/// 0x4c8: entry `n` of the file's vibrations on the pads' channel 7.
fn vibration(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = super::sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

/// The attacker's job (10006b40): it readies itself and holds; told to, it fires for a while and ends.
pub fn job_moves(c: &mut Ctx, task: u32, d: u32) {
    let slot = c.u32(c.u32(d + LEFT) + SLOT) as u8;
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let mut state = c.u32(d + STATE);
    if state == 11 && !waits(c, d + COUNT) {
        state = 0x14;
        c.set_u32(d + STATE, state);
    }
    let motion = match state {
        0 => 0xb8,
        1 if done => 0xb9,
        10 => 0xba,
        0x14 => 0xbb,
        0x15 if done => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            gone(c, task, d);
            return counted(c, d);
        }
        _ => return counted(c, d),
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, motion);
    }
    c.set_u32(d + STATE, state + 1);
    if state == 10 {
        c.set_u32(d + COUNT, 0x60);
    }
    counted(c, d);
}

/// Where the attacker's glow comes from: a point before it, as far whatever its size.
fn glow_point(c: &mut Ctx, d: u32, matrix: u32) {
    const POINT: u32 = 0xd8;
    let root = c.eg.layout.file.roots[0];
    c.node_init(d + POINT, Class::RtPos2, root);
    let size = c.f32(c.u32(matrix + mat::SCALE_NODE) + node::VALUE + 0xc);
    c.set_vec(d + POINT + 0x2c, [1.0 / size * 0.0, 1.0 / size * -4.5, 1.0 / size * -3.2, 1.0]);
    c.set_u32(d + POINT + 0x3c, matrix);
}

/// The glow's job (10006c90). (The remaster's file has the body's glow itself taken out, an EgoChrOvr it never makes; what is
/// left is the time the glow takes, which the effect's end waits for.)
pub fn job_glows(c: &mut Ctx, task: u32, d: u32) {
    const ALPHA: u32 = 0xa8;
    const FLASH: u32 = 0xa9;
    let next = |c: &mut Ctx, state: u32, count: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + COUNT, count);
    };
    loop {
        match c.u32(d + STATE) {
            0 => {
                let alpha = c.u8(d + ALPHA).wrapping_sub(2);
                c.set_u8(d + ALPHA, alpha);
                if alpha == 0x60 {
                    next(c, 1, 0x1a);
                }
            }
            1 if !waits(c, d + COUNT) => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => next(c, 0x1f, 0x28),
            0x1f if !waits(c, d + COUNT) => {
                next(c, 0x20, 0);
                c.set_u32(d + LEFT, 0x10);
                continue;
            }
            0x20 => {
                let flash = c.u8(d + FLASH);
                if flash != 0 {
                    c.set_u8(d + FLASH, flash.wrapping_sub(0x20));
                }
                if !waits(c, d + COUNT) {
                    let left = c.u32(d + LEFT).wrapping_sub(1);
                    c.set_u32(d + LEFT, left);
                    c.set_u8(d + FLASH, 0x80);
                    if left == 0 {
                        c.set_u32(d + STATE, 0x21);
                    } else {
                        c.set_u32(d + COUNT, 6);
                    }
                }
            }
            0x21 => {
                let flash = c.u8(d + FLASH).wrapping_sub(0x20);
                c.set_u8(d + FLASH, flash);
                if flash == 0 {
                    c.set_u32(d + STATE, 10);
                    continue;
                }
            }
            10 => next(c, 11, 0x14),
            11 if !waits(c, d + COUNT) => c.set_u32(d + STATE, 12),
            12 => {
                let alpha = c.u8(d + ALPHA).wrapping_add(2);
                c.set_u8(d + ALPHA, alpha);
                if alpha == 0x80 {
                    next(c, 13, 2);
                }
            }
            13 if !waits(c, d + COUNT) => gone(c, task, d),
            _ => {}
        }
        break;
    }
    counted(c, d);
}

/// Part `index` before a matrix at `at`, its size `size`; its nodes: place, scale, matrix, part.
fn part_before(
    c: &mut Ctx,
    [place, scale, matrix, part]: [u32; 4],
    of: u32,
    at: [f32; 3],
    size: f32,
    index: u32,
) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(matrix, root, of, place, f.parts_angles, scale);
    c.part_in(part, matrix, index);
}

/// The light gathered: its nodes in its task.
const GATHERED: [u32; 4] = [0x16c, 0x198, 0x20, 0x1d0];

/// 100070b0: the light gathers before the attacker.
fn gathers(c: &mut Ctx, d: u32, matrix: u32) {
    c.task_add(d, GATHERS_JOB, d);
    part_before(c, GATHERED.map(|n| d + n), matrix, [0.0, -4.5, -1.5], 120.0, 0);
    c.set_u32(d + STATE, 0);
}

/// Its job (10006f40): told to, it fades over twenty frames.
pub fn job_gathers(c: &mut Ctx, task: u32, d: u32) {
    const FADE: u32 = 20;
    let part = d + GATHERED[3];
    match c.u32(d + STATE) {
        0x14 => {
            for k in 0..4 {
                let v = f32::from(c.u16(part + 0xd0 + 2 * k)) / 4096.0;
                c.set_f32(part + 0x2c + 4 * k, v);
            }
            c.set_vec(part + 0x3c, [1.0, 1.0, 1.0, 0.0]);
            let flags = c.u32(part + PART_FLAGS) | 1;
            c.set_u32(part + PART_FLAGS, flags);
            c.set_u32(part + 0xe4, FADE << 16 | FADE);
            c.set_u32(d + STATE, 0x15);
        }
        0x15 => {}
        _ => return counted(c, d),
    }
    if c.u32(part + PART_FLAGS) & 1 == 0 {
        c.part_free(part);
        c.part_end(part);
        gone(c, task, d);
    }
    counted(c, d);
}

/// The shots' job (10007cd0): a volley, and another once it is gone.
pub fn job_shoots(c: &mut Ctx, task: u32, d: u32) {
    let volley = d + VOLLEY;
    match c.u32(d + STATE) {
        0 => {
            c.set_u32(d + COUNT, 0);
            c.set_u32(d + LEFT, 0);
            c.set_u32(d + STATE, 1);
        }
        1 => {}
        OVER if all_over(c, [volley]) => {
            gone(c, task, d);
            return counted(c, d);
        }
        _ => return counted(c, d),
    }
    if !waits(c, d + COUNT) && c.u32(volley + STATE) == GONE {
        shoots(c, volley, [0x24, 0x28, 0x2c, 0x30].map(|at| c.u32(d + at)));
        let volleys = c.u32(d + LEFT).wrapping_add(1);
        c.set_u32(d + LEFT, volleys);
        c.set_u32(d + COUNT, 10);
    }
    counted(c, d);
}

/// A volley's: the attacker's matrix, the target's, the target, the angles; its nodes.
const FROM: u32 = 0x170;
const TO: u32 = 0x174;
const AT: u32 = 0x2d0;
const TURNED: u32 = 0x2d4;
const BEAM: [u32; 4] = [0x178, 0x1a4, 0x24, 0x1d0];

/// 10007a90: a volley begins.
fn shoots(c: &mut Ctx, d: u32, [from, to, at, turned]: [u32; 4]) {
    c.task_add(d, VOLLEY_JOB, d);
    part_before(c, BEAM.map(|n| d + n), from, [0.0, -4.5, -3.2], 75.0, 1);
    for k in 0..EACH {
        c.set_u32(d + FLASHES + FLASH_SIZE * k + STATE, GONE);
        c.set_u32(d + HITS + HIT_SIZE * k + STATE, GONE);
    }
    for (n, v) in [(FROM, from), (TO, to), (AT, at), (TURNED, turned), (STATE, 0)] {
        c.set_u32(d + n, v);
    }
}

/// A volley's job (100078f0): forty frames on, sixteen shots, one every six frames.
pub fn job_volley(c: &mut Ctx, task: u32, d: u32) {
    match c.u32(d + STATE) {
        0 => {
            c.set_u32(d + COUNT, 0x28);
            c.set_u32(d + STATE, 1);
        }
        1 if !waits(c, d + COUNT) => {
            c.set_u32(d + STATE, 2);
            c.set_u32(d + COUNT, 0);
            c.set_u32(d + LEFT, 0x10);
        }
        _ => {}
    }
    if c.u32(d + STATE) == 2 && !waits(c, d + COUNT) {
        let left = c.u32(d + LEFT);
        let (flash, hit) = (d + FLASHES + FLASH_SIZE * (left % EACH), d + HITS + HIT_SIZE * (left % EACH));
        if c.u32(flash + STATE) == GONE && c.u32(hit + STATE) == GONE {
            flashes(c, flash, c.u32(d + FROM), d + BEAM[0]);
            hits(c, hit, c.u32(d + TO), c.u32(d + AT), c.u32(d + TURNED));
            c.set_u32(d + LEFT, left - 1);
            if left == 1 {
                c.set_u32(d + STATE, OVER);
            } else {
                c.set_u32(d + COUNT, 6);
            }
        }
    }
    if c.u32(d + STATE) == OVER
        && c.u32(d + BEAM[3] + PART_FLAGS) & 4 != 0
        && all_over(c, (0..EACH).map(|k| d + FLASHES + FLASH_SIZE * k))
    {
        for n in [BEAM[2], BEAM[0], BEAM[1]] {
            c.unlink(d + n);
        }
        gone(c, task, d);
    }
    counted(c, d);
}

/// A muzzle flash's nodes: place, scale, matrix, model.
const MUZZLE: [u32; 4] = [0x16c, 0x198, 0x20, 0x1c4];

/// 100076f0: a flash (the file's model) before the attacker, above where the beam leaves.
fn flashes(c: &mut Ctx, d: u32, from: u32, beam: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, matrix, model] = MUZZLE.map(|n| d + n);
    c.task_add(d, FLASH_JOB, d);
    let at = c.vec(beam + node::VALUE);
    c.vec_init(place, Class::Vec, root, [at[0], -0.5, at[2], 1.0]);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3d4c_cccc)]);
    c.std_mat_init(matrix, root, from, place, f.parts_angles, scale);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 4, 0);
    c.omd_init(model, f.roots[1], matrix, shape, 0x4080_8080);
    c.set_u32(d + STATE, 0);
}

/// Its job (10007660): gone in four frames.
pub fn job_flash(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
    }
    if c.u32(d + STATE) == 1 {
        let alpha = d + MUZZLE[3] + 0x27;
        let left = c.u8(alpha).wrapping_sub(0x10);
        c.set_u8(alpha, left);
        if left == 0 {
            let [place, scale, matrix, model] = MUZZLE.map(|n| d + n);
            for n in [model, matrix, place, scale] {
                c.unlink(n);
            }
            gone(c, task, d);
        }
    }
    counted(c, d);
}

/// A hit's nodes: place, scale, matrix, part.
const STRUCK: [u32; 4] = [0x170, 0x19c, 0x20, 0x1d0];

/// 100072f0: a shot strikes the target, somewhere about its point 0x11 (as far off as it is wide).
fn hits(c: &mut Ctx, d: u32, to: u32, chr: u32, angles: u32) {
    const MOTIONS: [i32; 2] = [0xe, 0xd];
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, matrix, part] = STRUCK.map(|n| d + n);
    let target = c.u8(f.targets);
    let wide = c.h.api.as_deref().map_or(0.0, |a| a.reach(target)).min(20.0) * 0.1;
    c.task_add(d, HIT_JOB, d);
    let handle = c.u32(chr + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
    let x = ((random_unit(c) - 0.99) * 14.0 - 7.0) * wide + at[0];
    let y = ((random_unit(c) - 0.99) * 14.0 - 7.0) * wide + at[1];
    let z = at[2] - ((random_unit(c) - 0.99) * 5.0 + 4.0) * wide;
    c.vec_init(place, Class::Vec, root, [x, y, z, 1.0]);
    let size = random_unit(c) - 0.99 + 0.5;
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    c.part_in(part, matrix, 2);
    let motion = MOTIONS[(random(c) & 1) as usize];
    let attacker = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.damage_motion(target, motion, 1);
        api.set_damage_all(attacker, i32::from(target), 6);
    }
    vibration(c, 1);
    c.set_u32(d + 0x16c, to);
    c.set_u32(d + STATE, 0);
}

/// Its job (10007260): gone once its part is.
pub fn job_hit(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + COUNT, 2);
        c.set_u32(d + STATE, 1);
    }
    if c.u32(d + STATE) == 1 && !waits(c, d + COUNT) {
        c.set_u32(d + STATE, OVER);
    }
    if c.u32(d + STATE) == OVER && c.u32(d + STRUCK[3] + PART_FLAGS) & 4 != 0 {
        let [place, scale, matrix, _] = STRUCK.map(|n| d + n);
        for n in [matrix, place, scale] {
            c.unlink(n);
        }
        gone(c, task, d);
    }
    counted(c, d);
}
