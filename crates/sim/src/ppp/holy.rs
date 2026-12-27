//! magic_0146 on the Ego toolkit: Holy. The characters it is not cast on go out of sight; light gathers about the target while
//! the scene goes black, then eight threads of it come down on the target one after another and burst about it.
//!
//! Decompile: work/decomp/magic0146.

use super::ego::{Class, Ctx, mat};
use super::ego_threads::{aim_init, angled_cast_init, cast_near, cast_takes, pool_init};
use super::ego_walk::colours_to;

pub const TASK: u32 = 0x1030_50c0;
pub const JOB: u32 = 0x1000_71c0;
/// A thread's own job.
pub const COMES_JOB: u32 = 0x1000_6d60;
const OVER: u32 = 10000;
/// A task's state and its frames since.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;

/// The spell's: the frames before the next thread and those sent; the characters out of sight and how many; whether the
/// characters are drawn apart from the scene.
const WAIT: u32 = 0x28;
const SENT: u32 = 0x30;
const HIDDEN: u32 = 0x34;
const HIDDEN_COUNT: u32 = 0x74;
const APART: u32 = 0x78;
const THREADS: u32 = 8;
/// The one battle (its area and formation) in which they are not until the dark is there.
const LATER_IN: u32 = 0x161_000f;

/// The targets; the target's place (its option point 0x11) and where the threads come from, over it; the scene's colours.
const TGTS: u32 = 0x1030_5240;
const TARGET_COUNT: u32 = TGTS + 0x4dc;
const TARGET: u32 = TGTS + 0x1c;
const TARGET_SIZE: u32 = 0x98;
const SLOT: u32 = 0x50;
const HANDLE: u32 = 0x54;
const PLACE: u32 = 0x1030_4f98;
const FROM: u32 = 0x1030_4fe0;
const HIGH: f32 = -300.0;
const COLOURS: u32 = 0x1030_5740;
const SOUNDS: [u32; 2] = [0x1030_59a0, 0x1030_59d8];
/// The light that gathers (scale, matrix, part), the dark, the light in it.
const GATHERS: [u32; 3] = [0x1030_4f40, 0x1030_5a20, 0x1007_6870];
const DARK: u32 = 0x1007_6970;
const STAYS: [u32; 3] = [0x1030_4f6c, 0x1030_5b6c, 0x1007_6770];
/// The targets it is four times as large at.
const LARGE: [u32; 3] = [0x1088, 0x1089, 0x108c];

/// The threads' tasks, one after another; how many have landed.
const COMES: u32 = 0x1007_6b30;
const COMES_SIZE: u32 = 0x1c70;
const LANDED: u32 = 0x1007_676c;
/// A thread's: its heading's angles, the burst (place, scale, part, matrix), its pool, what it aims at, the emitter.
const ANGLES: u32 = 0x30;
const BURST_PLACE: u32 = 0x5c;
const BURST_SCALE: u32 = 0x88;
const BURST_PART: u32 = 0xc0;
const BURST_MAT: u32 = 0x1c0;
const POOL: u32 = 0x310;
const AIM: u32 = 0x1bc0;
const CAST: u32 = 0x1c10;
/// How the threads go, on their way and once they are there.
const VALUES: u32 = 0x1000_b680;
const VALUES_THERE: u32 = 0x1000_b6d0;
/// The motions the target shakes in, one of them for each thread.
const SHAKES: u32 = 0x1000_b638;

fn sounds(c: &mut Ctx, n: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, PLACE, f.oef2, index);
    c.sound_starts(n);
}

/// A part of record `record` at the target, `size` its scale's w.
fn at_target(c: &mut Ctx, [scale, matrix, part]: [u32; 3], size: f32, record: u32) {
    let f = c.eg.layout.file;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, PLACE, f.parts_angles, scale);
    c.part_in(part, matrix, record);
}

/// 0xdb8: the scene's depth cleared before the characters drawn apart and the effects.
fn over_the_scene(c: &mut Ctx, on: bool) {
    if let Some(m) = c.h.et.as_deref_mut() {
        m.clears_depth = on;
    }
}

/// The spell's job (100071c0).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    // A state that says so goes on into the next in the same frame; one that ends does so with its frames counted anew.
    loop {
        let state = c.u32(d + STATE);
        let count = c.u32(d + COUNT) as i32;
        let next = match state {
            0 => {
                let id = c.u32(f.id);
                c.tgts_init(TGTS, root, id, 0, 1);
                let handle = c.u32(TARGET + HANDLE);
                let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
                c.vec_init(PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                sounds(c, SOUNDS[0], 0);
                c.colour_init(COLOURS, parts);
                if c.h.api.as_deref().is_some_and(|a| a.battle_label() != LATER_IN) {
                    c.set_u32(d + APART, 1);
                }
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                colours_to(c, COLOURS, 0.5);
                c.colour_ramp(COLOURS, 0.05);
                hides(c, d);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 | 0x28 | 0x32 => state + 1,
            0x15 if 0xf <= count => {
                at_target(c, GATHERS, 0.7, 1);
                c.set_u32(d + STATE, 0x28);
                continue;
            }
            0x29 if 0x1e <= count => {
                c.part_in(DARK, f.parts_mat, 3);
                0x2a
            }
            0x2a => {
                over_the_scene(c, true);
                if 4 < count {
                    colours_to(c, COLOURS, 0.0);
                    c.colour_ramp(COLOURS, 1.0);
                    let slot = c.u8(f.targets);
                    let large = c.h.api.as_deref().is_some_and(|a| LARGE.contains(&a.chr_id(slot)));
                    at_target(c, STAYS, if large { 4.0 } else { 1.0 }, 0);
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.body_hits(slot, 0);
                    }
                    0x2b
                } else {
                    state
                }
            }
            0x2b => {
                if count == 10 && c.h.api.as_deref().is_some_and(|a| a.battle_label() == LATER_IN) {
                    c.set_u32(d + APART, 1);
                }
                if 0x32 <= count {
                    c.set_u32(d + STATE, 0x1e);
                    continue;
                }
                state
            }
            0x1e => {
                c.node_init(FROM, Class::OfsVec, root);
                c.set_u32(FROM + 0x38, PLACE);
                c.set_f32(FROM + 0x28, 1.0);
                c.set_f32(FROM + 0x30, HIGH);
                sounds(c, SOUNDS[1], 1);
                c.set_u32(d + STATE, 0x1f);
                c.set_u32(d + WAIT, 0);
                c.set_u32(d + SENT, 0);
                0x1f
            }
            0x1f => {
                let wait = c.u32(d + WAIT);
                c.set_u32(d + WAIT, wait.wrapping_sub(1));
                if wait == 0 {
                    let sent = c.u32(d + SENT);
                    let comes = COMES + sent * COMES_SIZE;
                    c.task_add(comes, COMES_JOB, comes);
                    c.set_u32(comes + STATE, 0);
                    c.set_u32(d + SENT, sent + 1);
                    if THREADS <= sent + 1 {
                        c.set_u32(d + STATE, 0x32);
                        continue;
                    }
                    let wait = (c.h.master_random() & 3) + 2;
                    c.set_u32(d + WAIT, wait);
                }
                state
            }
            0x33 if 0x19 <= count => {
                for k in 0..u32::from(c.u16(d + HIDDEN_COUNT)) {
                    let slot = c.u16(d + HIDDEN + 2 * k) as u8;
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.set_visible(slot, 2, 1);
                        api.shade(slot, 1.0f32.to_bits() as i32, 0xf);
                    }
                }
                0x34
            }
            0x34 if 0xe < count => {
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.05, 1.0);
                c.set_u32(d + APART, 0);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.item_remove(task);
                over_the_scene(c, false);
                state
            }
            _ => state,
        };
        if next != state && state != 0x1e {
            c.set_u32(d + STATE, next);
            c.set_u32(d + COUNT, 0);
        }
        break;
    }
    if c.u32(d + APART) != 0
        && let Some(m) = c.h.et.as_deref_mut()
    {
        m.characters_apart(true);
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

/// The battle's characters but the targets fade in ten frames.
fn hides(c: &mut Ctx, d: u32) {
    let struck: Vec<u32> = (0..c.u32(TARGET_COUNT)).map(|k| c.u32(TARGET + k * TARGET_SIZE + SLOT)).collect();
    let mut others = c.h.api.as_deref().map(|a| a.battle_list(0x10)).unwrap_or_default();
    others.retain(|&slot| !struck.contains(&u32::from(slot)));
    for (k, &slot) in others.iter().enumerate() {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.shade(slot, 0, 10);
        }
        c.set_u16(d + HIDDEN + 2 * k as u32, u16::from(slot));
    }
    c.set_u16(d + HIDDEN_COUNT, others.len() as u16);
}

/// A thread's job (10006d60): sent from over the target at random, it bursts near it; the last one's hits land.
pub fn job_comes(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    match c.u32(d + STATE) {
        0 => {
            pool_init(c, d + POOL, [1, 0x40]);
            let angles = std::array::from_fn(|_| c.h.master_random() & 0xffff);
            c.ivec_init(d + ANGLES, root, angles);
            aim_init(c, d + AIM, PLACE, [50.0, 0.0, 0.0]);
            angled_cast_init(c, d + CAST, [FROM, d + ANGLES, d + AIM, d + POOL, VALUES], 0x2c);
            c.set_u32(d + STATE, 1);
            c.set_u32(d + COUNT, 0);
        }
        1 => {
            if let Some(at) = cast_near(c, d + CAST) {
                cast_takes(c, d + CAST, VALUES_THERE);
                bursts(c, d, at);
                c.set_u32(d + STATE, OVER);
            }
        }
        OVER => c.item_remove(task),
        _ => {}
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

fn bursts(c: &mut Ctx, d: u32, at: [f32; 3]) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    // (0x4cc is one more than the draw.)
    let mut about = |v: f32| (25.0 - ((c.h.draw() + 1.0) - 0.99) * 50.0) + v;
    let x = about(at[0]);
    let z = about(at[2]);
    c.vec_init(d + BURST_PLACE, Class::Vec, root, [x, at[1], z, 1.0]);
    let size = ((c.h.draw() + 1.0) - 0.99) * 0.2 + 1.0;
    c.vec_init(d + BURST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    let nodes = [d + BURST_PLACE, f.parts_angles, d + BURST_SCALE];
    c.std_mat_init(d + BURST_MAT, root, f.parts_mat, nodes[0], nodes[1], nodes[2]);
    c.set_u8(d + BURST_MAT + mat::ORDER, 1);
    c.part_in(d + BURST_PART, d + BURST_MAT, 2);
    let landed = c.u32(LANDED) + 1;
    c.set_u32(LANDED, landed);
    let slot = c.u8(f.targets);
    let motion = if landed < THREADS {
        let which = c.h.master_random() & 3;
        Some(c.u32(SHAKES + 4 * which) as i32)
    } else {
        None
    };
    let id = c.u32(f.id) as u8;
    let Some(api) = c.h.api.as_deref_mut() else { return };
    match motion {
        Some(motion) => api.damage_motion(slot, motion, 1),
        None => {
            api.end_motion(slot, 0);
            api.set_damage_all(id, i32::from(slot), 0);
        }
    }
}
