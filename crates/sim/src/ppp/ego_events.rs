//! Event effects on the Ego toolkit ([`super::ego`]) that show a foe's end: 0389 (mcfr0300: the light goes down, the body
//! plays its last motion and scatters pieces about its element 0x32); 0388 (mtgz0200: the body drifts off on the effect's
//! own matrix, bursts about its element 0x70 over and over, and fades). Decompiles: work/decomp/magic0388, magic0389.
//! And the Spherimorph's end in its battle, 0343 (work/decomp/magic0343).

use super::ego::{Class, Ctx, mat, node};
use super::ego_files::random_unit;
use super::ultima::flash;
use super::{RenderCall, ShapeDraw};
use crate::chr::elements::{IDENTITY, apply4, rot_z};

/// 0389's objects.
mod m0389 {
    pub const TASK: u32 = 0x1030_c420;
    pub const JOB: u32 = 0x1000_6f10;
    pub const CHARACTER: u32 = 0x1030_c460;
    pub const COLOURS: u32 = 0x1030_c500;
    pub const SCATTER: u32 = 0x1030_c8c0;
    pub const PART: u32 = 0x1008_c0f0;
    pub const PART_MAT: u32 = 0x1030_c760;
    pub const PART_PLACE: u32 = 0x1030_c320;
    pub const PART_SCALE: u32 = 0x1030_c34c;
    pub const ACTOR: u32 = 0x14;
    pub const MOTION: u32 = 0x1079_1000;
}

/// A task's state and its frame.
const STATE: u32 = 0x18;
const FRAME: u32 = 0x28;

/// EgoAncBld: pieces thrown out about an element of a character, in a ring of them.
pub(super) mod scatter {
    /// How many the ring holds and a piece's size; the pieces (after the node itself).
    pub const HOLDS: u32 = 0x1c;
    pub const SIZE: u32 = 0x1e;
    pub const FIRST: u32 = 0x20;
    /// The live ones' two runs (where each starts, how many it has).
    pub const RUNS: [u32; 2] = [0x24, 0x28];
    pub const COUNTS: [u32; 2] = [0x2c, 0x2e];
    /// The next to make, how many live, the oldest.
    pub const NEXT: u32 = 0x30;
    pub const LIVE: u32 = 0x32;
    pub const OLDEST: u32 = 0x34;
    pub const CHARACTER: u32 = 0x48;
    /// The two shapes; the pieces drawn last frame; the frames to the next throw; no more are thrown.
    pub const SHAPES: u32 = 0x4c;
    pub const DRAWN: u32 = 0x54;
    pub const WAIT: u32 = 0x58;
    pub const ENDS: u32 = 0x5c;
    pub const PIECES: u32 = 0x60;
}

/// A piece: its place, its shape's frame and time, its fall, its size, which shape, its colour, how far it is out (of
/// 1), its angle, whether it lives.
mod piece {
    pub const FRAME: u32 = 0x10;
    pub const TIME: u32 = 0x12;
    pub const FALL: u32 = 0x18;
    pub const SIZE: u32 = 0x20;
    pub const SHAPE: u32 = 0x24;
    pub const COLOUR: u32 = 0x28;
    pub const OUT: u32 = 0x2c;
    pub const ANGLE: u32 = 0x30;
    pub const LIVES: u32 = 0x34;
}

/// 0388's: everything lies in its main task's memory (10007770's), its other tasks too.
mod m0388 {
    pub const TASK: u32 = 0x100a_90f0;
    pub const JOB: u32 = 0x1000_7770;
    /// The bursts' task: its flash, its sound, its twelve bursts.
    pub const BURSTS: u32 = 0x20;
    pub const BURSTS_JOB: u32 = 0x1000_6dd0;
    pub const BURSTS_FLASH: u32 = 0x28;
    pub const BURSTS_SOUND: u32 = 0x84;
    pub const BURST: u32 = 0xc0;
    pub const BURST_SIZE: u32 = 0x2c0;
    pub const COUNT: u32 = 12;
    /// A burst: its own task, its matrix, place, scale and part.
    pub const BURST_JOB: u32 = 0x1000_6b40;
    pub const BURST_MAT: u32 = 0x1c;
    pub const BURST_PLACE: u32 = 0x168;
    pub const BURST_SCALE: u32 = 0x194;
    pub const BURST_PART: u32 = 0x1c0;
    /// The motions' task and the drift's.
    pub const MOTIONS: u32 = 0x21e0;
    pub const MOTIONS_JOB: u32 = 0x1000_7610;
    pub const DRIFT: u32 = 0x2204;
    pub const DRIFT_JOB: u32 = 0x1000_68b0;
    /// The character, its angles, place, scale and matrix; the point its parts are at, and where that is kept at the end.
    pub const CHARACTER: u32 = 0x2234;
    pub const ANGLES: u32 = 0x22cc;
    pub const PLACE: u32 = 0x2350;
    pub const SCALE: u32 = 0x237c;
    pub const MATRIX: u32 = 0x254c;
    pub const POINT: u32 = 0x2c30;
    pub const KEPT: u32 = 0x22f8;
    pub const FLASH: u32 = 0x2c70;
    /// The three parts (records 2, 3 and 1): scale, matrix, part.
    pub const PARTS: [[u32; 3]; 3] =
        [[0x23d4, 0x27e4, 0x2a30], [0x2324, 0x2400, 0x2930], [0x23a8, 0x2698, 0x2b30]];
    pub const ACTOR: u32 = 0x14;
    pub const FIRST_MOTION: u32 = 0x108e_101a;
    pub const SECOND_MOTION: u32 = 0x108e_101b;
}
/// 0388's tasks' frames left; the state of a task that is over.
const LEFT: u32 = 0x1c;
const OVER: u32 = 20000;

/// 0389's start (10007560) and 0388's (10008020): the parts' matrix, the task tag, the roots, the file; its task.
pub fn start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.parts_mat_init();
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    c.file_init();
    if c.eg.layout.magic == 388 {
        c.task_add(m0388::TASK, m0388::JOB, m0388::TASK);
        c.set_u32(m0388::TASK + STATE, 0);
        return;
    }
    c.task_add(m0389::TASK, m0389::JOB, m0389::TASK);
    for at in [STATE, FRAME, 0x1c] {
        c.set_u32(m0389::TASK + at, 0);
    }
}

pub const SPHERIMORPH_TASK: u32 = 0x1035_98e0;
pub const SPHERIMORPH_JOB: u32 = 0x1000_6ad0;

/// 0343's objects.
mod m0343 {
    pub const TGTS: u32 = 0x1035_9a60;
    pub const CHARACTER: u32 = 0x1035_9f60;
    pub const COLOURS: u32 = 0x1035_a000;
    /// Its three bursts: place, scale, matrix, part and sound.
    pub const BURSTS: [[u32; 5]; 3] = [
        [0x1035_9720, 0x1035_974c, 0x1035_a320, 0x100d_92d0, 0x1035_a260],
        [0x1035_9778, 0x1035_97a4, 0x1035_a46c, 0x100d_93d0, 0x1035_a298],
        [0x1035_97d0, 0x1035_97fc, 0x1035_a5b8, 0x100d_94d0, 0x1035_a2d0],
    ];
    /// The element the first two are at.
    pub const MIDDLE: u32 = 1;
}

/// 0343's job (10006ad0), a state machine whose frames count since its start (+0x28) and since the state began (+0x2c): the
/// attacker's motion, the colours down to a half and part 1 at its middle; after 0xaa frames its second motion and part 0
/// there; at the 0x118th it sinks 30 (an easing of 0.02), at the 0x14ath part 2 lies on its ground; the colours back,
/// and it fades over 30.
pub fn job_0343(c: &mut Ctx, task: u32, d: u32) {
    use m0343::*;
    const SINCE: u32 = 0x2c;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    let (frame, since) = (c.u32(d + FRAME) as i32, c.u32(d + SINCE) as i32);
    let attacker = c.u32(f.attacker);
    let body = c.u32(CHARACTER + 0x54);
    let burst = |c: &mut Ctx, k: usize, at: [f32; 3], size: u32, record: u32| {
        let [place, scale, matrix, part, sound] = BURSTS[k];
        c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
        c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(size)]);
        c.std_mat_init(matrix, root, f.parts_mat, place, f.parts_angles, scale);
        c.set_u8(matrix + 0x148, 1);
        let group = c.eg.group;
        c.part_init(part, parts, matrix, group, f.env, record);
        c.se_init(sound, root, matrix, f.parts_place, f.oef2, k as u32);
        let flags = c.u32(sound + 0x2c) | 1;
        c.set_u32(sound + 0x2c, flags);
        c.set_u32(sound + 0x30, 0);
    };
    let middle = |c: &Ctx| c.h.api.as_deref().and_then(|a| a.element_place(body, MIDDLE)).unwrap_or([0.0; 3]);
    let motion = |c: &mut Ctx, n: u32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(attacker as u8, n);
        }
    };
    let state = c.u32(d + STATE);
    let mut next = match state {
        10 => {
            colours_to(c, COLOURS, 0.5);
            c.colour_ramp(COLOURS, f32::from_bits(0x3ca3_d70a));
            let at = middle(c);
            burst(c, 0, at, 0x3e85_1eb8, 1);
            0x1e
        }
        0x1e if 0xaa <= since => {
            motion(c, 0x4a);
            0x3c
        }
        // (0x4e4: once the file's second textures are in; they are the renderer's.)
        0x3c => {
            let at = middle(c);
            burst(c, 1, at, 0x3e80_0000, 0);
            0x32
        }
        0x32 if 0x118 <= frame => {
            // 100069e0: from where it stands to 30 further down.
            let slot = c.u32(CHARACTER + 0x50) as u8;
            let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place_now(slot));
            c.set_vec(CHARACTER + 0x1c, at);
            c.set_vec(CHARACTER + 0x2c, [at[0], at[1] + 30.0, at[2], at[3]]);
            c.set_f32(CHARACTER + 0x74, f32::from_bits(0x3ca3_d70a));
            let flags = c.u16(CHARACTER + 0x90) | 8;
            c.set_u16(CHARACTER + 0x90, flags);
            0x33
        }
        0x33 if 0x14a <= frame => {
            let (at, ground) =
                c.h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(body), a.chr_ground(body)));
            burst(c, 2, [at[0], ground - 4.0, at[2]], 0x3eb3_3333, 2);
            0x34
        }
        0x34 if 0x5a <= since => {
            colours_to(c, COLOURS, 1.0);
            c.colour_ramp_end(COLOURS, f32::from_bits(0x3c23_d70a), 1.0);
            0x35
        }
        0x35 if 0x78 <= since => {
            c.chr_fade(CHARACTER, 0.0, 0x1e);
            10000
        }
        10000 if 0x1e <= since => {
            c.unlink(CHARACTER);
            c.chr_end(CHARACTER);
            c.item_remove(task);
            state
        }
        _ => state,
    };
    let since = if next == state { since } else { 0 };
    if state == 0 {
        let id = c.u32(f.id);
        c.tgts_init(TGTS, root, id, 0, 1);
        c.chr_init(CHARACTER, root, attacker, 0);
        c.colour_init(COLOURS, parts);
        motion(c, 0x49);
        c.set_u32(CHARACTER + 0x60, 0x49);
        let flags = c.u16(CHARACTER + 0x90) | 0x120;
        c.set_u16(CHARACTER + 0x90, flags);
        next = 10;
    }
    c.set_u32(d + STATE, next);
    c.set_u32(d + FRAME, frame.wrapping_add(1) as u32);
    c.set_u32(d + SINCE, since.wrapping_add(1) as u32);
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (389, m0389::JOB) => job_0389(c, task, d),
        (388, m0388::JOB) => job_0388(c, task, d),
        (388, m0388::BURSTS_JOB) => job_bursts(c, task, d),
        (388, m0388::BURST_JOB) => job_burst(c, task, d),
        (388, m0388::MOTIONS_JOB) => job_motions(c, task, d),
        (388, m0388::DRIFT_JOB) => job_drift(c, task, d),
        _ => return false,
    }
    true
}

/// 10006f10: the scene's colours to a half in 100 frames, the body's motion; 30 frames on part 0 five over the ground at
/// the body; 150 on the pieces, thrown for 90 frames; the colours back; the motion's end.
fn job_0389(c: &mut Ctx, task: u32, d: u32) {
    use m0389::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    let slow = f32::from_bits(0x3c23_d70a);
    let frame = c.u32(d + FRAME) as i32;
    let mut next = frame.wrapping_add(1);
    let mut state = c.u32(d + STATE);
    if state == 0 {
        c.colour_init(COLOURS, parts);
        c.chr_init(CHARACTER, root, ACTOR, 1);
        state = 10;
    }
    match state {
        10 => {
            colours_to(c, COLOURS, 0.5);
            c.colour_ramp(COLOURS, slow);
            c.chr_motion(CHARACTER, MOTION);
            state = 11;
            next = 1;
        }
        11 if 30 <= frame => {
            let body = c.u32(CHARACTER + 0x54);
            let (at, ground) =
                c.h.api.as_deref().map_or(([0.0; 3], 0.0), |x| (x.chr_position(body), x.chr_ground(body)));
            c.vec_init(PART_PLACE, Class::Vec, root, [at[0], ground - 5.0, at[2], 1.0]);
            c.vec_init(PART_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.5]);
            c.std_mat_init(PART_MAT, root, f.parts_mat, PART_PLACE, f.parts_angles, PART_SCALE);
            let group = c.eg.group;
            c.part_init(PART, parts, PART_MAT, group, f.env, 0);
            state = 20;
            next = 1;
        }
        20 if 150 <= frame => {
            scatter_init(c, SCATTER, parts, CHARACTER);
            for k in 0..2 {
                let shape = super::relocate::oef2_get(&c.e.space, f.oef2, 9, 0);
                c.set_u32(SCATTER + scatter::SHAPES + 4 * k, shape);
            }
            state = 21;
            next = 1;
        }
        21 if 90 <= frame => {
            colours_to(c, COLOURS, 1.0);
            c.colour_ramp_end(COLOURS, slow, 1.0);
            c.set_u32(SCATTER + scatter::ENDS, 1);
            state = 22;
        }
        22 => {
            let body = c.u32(CHARACTER + 0x54);
            if c.h.api.as_deref().is_some_and(|x| x.wait_motion(body) != 0) {
                state = 10000;
            }
        }
        10000 => {
            c.chr_end(CHARACTER);
            c.item_remove(task);
        }
        _ => {}
    }
    c.set_u32(d + STATE, state);
    c.set_u32(d + FRAME, next as u32);
}

/// 10007770: first the character on its own matrix (0x34c), the point on it its parts are at, its motions, bursts and
/// drift. Thirty frames on, then 135: part 2; 64 on: part 3 where the point is now, a flash, the effect level cleared; nine on:
/// part 1; 100 on: the body fades in 60; 89 on: the other tasks end and the parts stay where they are.
fn job_0388(c: &mut Ctx, task: u32, d: u32) {
    use m0388::*;
    let root = c.eg.layout.file.roots[0];
    let left = c.u32(d + LEFT) as i32;
    let set = |c: &mut Ctx, state: u32, left: i32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + LEFT, left as u32);
    };
    match c.u32(d + STATE) {
        0 => {
            set_up_0388(c, d);
            set(c, 20, 30);
        }
        20 if left <= 0 => set(c, 10, 135),
        10 if left < 1 => {
            part_0388(c, d, 0, 2.0, POINT, 2);
            set(c, 11, 65);
        }
        11 if left == 0 => {
            let at = c.vec(d + POINT + node::VALUE);
            c.vec_init(d + KEPT, Class::Vec, root, at);
            part_0388(c, d, 1, f32::from_bits(0x3efa_e147), KEPT, 3);
            flash_init(c, d + FLASH);
            flash_from(c, d + FLASH, 96.0, f32::from_bits(0x3ccc_cccd));
            flash_ends(c, d + FLASH);
            let body = c.u32(d + CHARACTER + 0x54);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_chr_effect_level(body, 0);
            }
            set(c, 12, 10);
        }
        12 if left <= 0 => {
            part_0388(c, d, 2, f32::from_bits(0x3e8f_5c29), POINT, 1);
            set(c, 31, 100);
        }
        31 if left < 1 => {
            fade_out(c, d + CHARACTER, 60);
            set(c, 32, 90);
        }
        32 if left <= 0 => {
            c.set_u32(d + BURSTS + STATE, 10000);
            c.set_u32(d + DRIFT + STATE, 10000);
            let at = c.vec(d + POINT + node::VALUE);
            c.set_vec(d + KEPT + node::VALUE, at);
            for k in [0, 2] {
                c.set_u32(d + PARTS[k][1] + mat::PLACE_NODE, d + KEPT);
            }
            c.set_u32(d + STATE, 10000);
        }
        _ => {}
    }
    if c.u32(d + STATE) == 10000 && [MOTIONS, BURSTS, DRIFT].iter().all(|t| c.u32(d + t + STATE) == OVER) {
        c.unlink(d + CHARACTER);
        c.chr_end(d + CHARACTER);
        c.item_remove(task);
    }
    count_down(c, d);
}

/// A task's frames left, one less.
fn count_down(c: &mut Ctx, d: u32) {
    let left = c.u32(d + LEFT).wrapping_sub(1);
    c.set_u32(d + LEFT, left);
}

/// State 0 of 10007770.
fn set_up_0388(c: &mut Ctx, d: u32) {
    use m0388::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let chr = d + CHARACTER;
    c.chr_init(chr, root, ACTOR, 1);
    c.set_u32(chr + 0x6c, 1);
    let body = c.u32(chr + 0x54);
    let (at, scale, size) = c.h.api.as_deref().map_or(([0.0; 3], [0.0; 3], 0.0), |x| {
        (x.chr_position(body), x.body_scale(body), x.data_scale(body))
    });
    c.vec_init(d + PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(chr, d + ANGLES + node::VALUE);
    let small = size * f32::from_bits(0x3a83_126f);
    c.vec_init(d + SCALE, Class::Vec, root, [scale[0], scale[1], scale[2], small]);
    c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
    c.node_init(d + POINT, Class::RtPos2, root);
    c.set_vec(d + POINT + 0x2c, [2000.0, 10000.0, 15000.0, 1.0]);
    c.set_u32(d + POINT + 0x3c, d + MATRIX);
    c.chr_hold_by(chr, d + MATRIX);
    if let Some(api) = c.h.api.as_deref_mut() {
        let level = api.chr_effect_level(body);
        api.set_chr_effect_level(body, level & 0xffff_ffef);
    }
    // 100076b0.
    c.task_add(d + MOTIONS, MOTIONS_JOB, d + MOTIONS);
    c.chr_motion(chr, FIRST_MOTION);
    c.set_u32(d + MOTIONS + 0x20, chr);
    c.set_u32(d + MOTIONS + STATE, 0);
    c.task_add(d + BURSTS, BURSTS_JOB, d + BURSTS);
    for i in 0..COUNT {
        c.set_u32(d + BURSTS + BURST + i * BURST_SIZE + STATE, OVER);
    }
    for at in [0x20, LEFT, STATE] {
        c.set_u32(d + BURSTS + at, 0);
    }
    c.set_u32(d + BURSTS + 0x24, chr);
    c.task_add(d + DRIFT, DRIFT_JOB, d + DRIFT);
    c.set_u32(d + DRIFT + 0x2c, d + MATRIX);
    c.set_u32(d + DRIFT + STATE, 0);
}

/// Part `k` of the main task at the point `at`, its size `size`.
fn part_0388(c: &mut Ctx, d: u32, k: usize, size: f32, at: u32, record: u32) {
    let f = c.eg.layout.file;
    let [scale, matrix, part] = m0388::PARTS[k].map(|x| d + x);
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, d + at, f.parts_angles, scale);
    let group = c.eg.group;
    c.part_init(part, f.roots[1], matrix, group, f.env, record);
}

/// EgoFlash's construction (100067a0), under root 1: nothing to run, it stays.
pub(super) fn flash_init(c: &mut Ctx, n: u32) {
    c.node_init(n, Class::Flash, c.eg.layout.file.roots[1]);
    for at in [flash::ALONG, flash::STEP, flash::COUNT] {
        c.set_u32(n + at, 0);
    }
    c.set_u16(n + flash::ENDS, 0);
    c.set_u16(n + flash::BLEND, 0x48);
}

/// 10006810: the flash runs once from grey `from` to nothing, `step` of its way a frame.
pub(super) fn flash_from(c: &mut Ctx, n: u32, from: f32, step: f32) {
    let (now, to) = ([from, from, from, 128.0], [0.0, 0.0, 0.0, 128.0]);
    c.set_vec(n + flash::NOW, now);
    c.set_vec(n + flash::TO, to);
    c.set_vec(n + flash::WAY, std::array::from_fn(|k| to[k] - now[k]));
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, step);
    c.set_f32(n + flash::ALONG, 0.0);
}

pub(super) fn flash_ends(c: &mut Ctx, n: u32) {
    let f = c.u16(n + flash::ENDS) | 1;
    c.set_u16(n + flash::ENDS, f);
}

/// 100024a0 for an actor's character, to nothing: shown, its alpha to 0 in `frames`, then hidden.
fn fade_out(c: &mut Ctx, chr: u32, frames: u32) {
    let body = c.u32(chr + 0x54);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.hide_effect(body, false);
        api.chr_transparency(body, 0.0, frames as i32);
    }
    c.set_u32(chr + 0x58, frames);
    let f = c.u16(chr + 0x90) | 2;
    c.set_u16(chr + 0x90, f);
}

/// 10007610: once the first motion ends the second; 240 frames on it is over.
fn job_motions(c: &mut Ctx, task: u32, d: u32) {
    match c.u32(d + STATE) {
        0 => {
            let chr = c.u32(d + 0x20);
            let body = c.u32(chr + 0x54);
            if c.h.api.as_deref().is_some_and(|x| x.wait_motion(body) != 0) {
                c.chr_motion(chr, m0388::SECOND_MOTION);
                c.set_u32(d + LEFT, 240);
                c.set_u32(d + STATE, 10);
            }
        }
        10 if c.u32(d + LEFT) == 0 => {
            c.item_remove(task);
            c.set_u32(d + STATE, OVER);
        }
        _ => {}
    }
    count_down(c, d);
}

/// 100068b0: the character sinks (7 a frame, a fifth less each) for 60 frames, then drifts off, turning faster and
/// faster, for 80 more at its fastest, and slower until it turns no more; the drift goes on.
fn job_drift(c: &mut Ctx, task: u32, d: u32) {
    const TURN: u32 = 0x20;
    const ASIDE: u32 = 0x24;
    const UP: u32 = 0x28;
    let matrix = c.u32(d + 0x2c);
    let place = c.u32(matrix + mat::PLACE_NODE) + node::VALUE;
    let angle = c.u32(matrix + mat::ANGLE_NODE) + node::VALUE + 4;
    let turn = |c: &mut Ctx| {
        let v = c.u32(angle).wrapping_add(c.u32(d + TURN));
        c.set_u32(angle, v);
    };
    let drift = |c: &mut Ctx| {
        let (aside, up) = (c.f32(d + ASIDE), c.f32(d + UP));
        for (k, by) in [(0, -aside), (4, -up), (8, aside)] {
            let v = c.f32(place + k) + by;
            c.set_f32(place + k, v);
        }
    };
    if c.u32(d + STATE) == 0 {
        c.set_f32(d + ASIDE, 7.0);
        c.set_u32(d + LEFT, 60);
        c.set_u32(d + STATE, 21);
    }
    if c.u32(d + STATE) == 21 {
        let by = c.f32(d + ASIDE) * f32::from_bits(0x3f4c_cccd);
        c.set_f32(d + ASIDE, by);
        let y = by + c.f32(place + 4);
        c.set_f32(place + 4, y);
        if 0 < c.u32(d + LEFT) as i32 {
            return count_down(c, d);
        }
        for at in [TURN, ASIDE, UP] {
            c.set_u32(d + at, 0);
        }
        c.set_u32(d + STATE, 11);
    }
    match c.u32(d + STATE) {
        11 => {
            let by = c.u32(d + TURN).wrapping_add(2);
            c.set_u32(d + TURN, by);
            let v = c.f32(d + ASIDE) + f32::from_bits(0x3bc4_9ba6);
            c.set_f32(d + ASIDE, v);
            let v = c.f32(d + UP) + f32::from_bits(0x3b44_9ba6);
            c.set_f32(d + UP, v);
            turn(c);
            drift(c);
            if 0x7f < by as i32 {
                c.set_u32(d + STATE, 12);
                c.set_u32(d + LEFT, 80);
            }
        }
        12 => {
            turn(c);
            drift(c);
            if (c.u32(d + LEFT) as i32) < 1 {
                c.set_u32(d + STATE, 13);
                c.set_u32(d + LEFT, 240);
            }
        }
        state @ (13 | 14) => {
            if state == 13 {
                let by = (c.u32(d + TURN) as i32) - 4;
                c.set_u32(d + TURN, by as u32);
                turn(c);
                if by < 1 {
                    c.set_u32(d + STATE, 14);
                }
            }
            drift(c);
        }
        10000 => {
            c.item_remove(task);
            c.set_u32(d + STATE, OVER);
        }
        _ => {}
    }
    count_down(c, d);
}

/// 10006dd0: four bursts about the element at once with a white flash and the sound; a fifth and a sixth 59 and 14 frames
/// on, each with a grey one; then one more every 1 to 8 frames, a small one, as soon as the oldest of the twelve is over.
fn job_bursts(c: &mut Ctx, task: u32, d: u32) {
    use m0388::*;
    let f = c.eg.layout.file;
    let tenth = f32::from_bits(0x3dcc_cccd);
    let state = c.u32(d + STATE);
    let next = c.u32(d + 0x20);
    let slot = |i: u32| d + BURST + i * BURST_SIZE;
    match state {
        0 => {
            let Some([x, y, z]) = burst_element(c, d) else { return };
            // (The four ways aside and up; the depth and the size are the same for all.)
            for (i, (aside, up)) in
                [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)].into_iter().enumerate()
            {
                let bx = (random_unit(c) - f32::from_bits(0x3f7d_70a4)) * 50.0;
                let by = (random_unit(c) - f32::from_bits(0x3f7d_70a4)) * 50.0;
                let bz = random_unit(c) * 40.0;
                let at = [x + aside * bx, y + up * by, (z - 60.0) + bz];
                let size = random_unit(c);
                burst_start(c, slot(i as u32), at, size);
            }
            let n = d + BURSTS_FLASH;
            flash_init(c, n);
            flash_from(c, n, 128.0, tenth);
            let sound = d + BURSTS_SOUND;
            c.se_init(sound, f.roots[0], f.parts_mat, f.parts_place, f.oef2, 0);
            let flags = c.u32(sound + 0x2c) | 7;
            c.set_u32(sound + 0x2c, flags);
            c.set_u32(sound + 0x30, 0);
            c.set_u32(d + STATE, 1);
            c.set_u32(d + LEFT, 60);
            c.set_u32(d + 0x20, 4);
        }
        1 | 2 if (c.u32(d + LEFT) as i32) < 1 => {
            let Some(at) = burst_near(c, d) else { return };
            let size = random_unit(c) + f32::from_bits(0x3e99_999a);
            burst_start(c, slot(next), at, size);
            flash_from(c, d + BURSTS_FLASH, 96.0, tenth);
            if state == 1 {
                c.set_u32(d + 0x20, next + 1);
                c.set_u32(d + STATE, 2);
                c.set_u32(d + LEFT, 15);
            } else {
                // (The next burst waits for this one: the count stays.)
                flash_ends(c, d + BURSTS_FLASH);
                c.set_u32(d + STATE, 10);
                let wait = (random(c) & 7) + 8;
                c.set_u32(d + LEFT, wait);
            }
        }
        10 if (c.u32(d + LEFT) as i32) < 1 && c.u32(slot(next % COUNT) + STATE) == OVER => {
            let Some(at) = burst_near(c, d) else { return };
            let size = random_unit(c) - f32::from_bits(0x3f7d_70a4);
            burst_start(c, slot(next % COUNT), at, size);
            c.set_u32(d + 0x20, next + 1);
            let wait = (random(c) & 7) + 1;
            c.set_u32(d + LEFT, wait);
        }
        10000 => {
            c.item_remove(task);
            c.set_u32(d + STATE, OVER);
        }
        _ => {}
    }
    count_down(c, d);
}

/// Where the character's element 0x70 is.
fn burst_element(c: &mut Ctx, d: u32) -> Option<[f32; 3]> {
    let body = c.u32(c.u32(d + 0x24) + 0x54);
    let at = c.h.api.as_deref().and_then(|x| x.element_place(body, 0x70));
    if at.is_none() {
        c.gap("0x3b4: the body has no matrix for its element 0x70 yet");
    }
    at
}

/// A place within 25 of it on each axis.
fn burst_near(c: &mut Ctx, d: u32) -> Option<[f32; 3]> {
    let at = burst_element(c, d)?;
    Some(at.map(|v| (random_unit(c) * 50.0 - 75.0) + v))
}

/// 10006ba0: a burst: its task, and part 0 at its place, a quarter of `size` and a tenth big.
fn burst_start(c: &mut Ctx, b: u32, at: [f32; 3], size: f32) {
    use m0388::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(b, BURST_JOB, b);
    c.vec_init(b + BURST_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    let size = size * 0.25 + f32::from_bits(0x3dcc_cccd);
    c.vec_init(b + BURST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    let (matrix, place, scale) = (b + BURST_MAT, b + BURST_PLACE, b + BURST_SCALE);
    c.std_mat_init(matrix, root, f.parts_mat, place, f.parts_angles, scale);
    let group = c.eg.group;
    c.part_init(b + BURST_PART, f.roots[1], matrix, group, f.env, 0);
    c.set_u32(b + STATE, 0);
}

/// 10006b40: a burst whose part is done gives its nodes back.
fn job_burst(c: &mut Ctx, task: u32, b: u32) {
    use m0388::*;
    if c.u32(b + STATE) == 0 && c.u32(b + BURST_PART + 0xe8) & 4 != 0 {
        for at in [BURST_PLACE, BURST_SCALE, BURST_MAT] {
            c.unlink(b + at);
        }
        c.item_remove(task);
        c.set_u32(b + STATE, OVER);
    }
}

/// A colour ramp's targets: the multipliers (not the fourth) and the offsets all `to`.
pub(super) fn colours_to(c: &mut Ctx, n: u32, to: f32) {
    for k in 0..4 {
        if k < 3 {
            c.set_f32(n + 0x2c + 4 * k, to);
        }
        c.set_f32(n + 0x5c + 4 * k, to);
    }
}

/// EgoAncBld's construction (10001990): an empty ring of 0x80 pieces.
fn scatter_init(c: &mut Ctx, n: u32, parent: u32, character: u32) {
    c.node_init(n, Class::AncBld, parent);
    c.set_u16(n + scatter::HOLDS, 0x80);
    c.set_u16(n + scatter::SIZE, 0x40);
    c.set_u32(n + scatter::FIRST, n + scatter::PIECES);
    for at in [scatter::NEXT, scatter::LIVE, scatter::OLDEST] {
        c.set_u16(n + at, 0);
    }
    c.set_u32(n + scatter::CHARACTER, character);
    c.set_u32(n + scatter::WAIT, 0);
    c.set_u32(n + scatter::ENDS, 0);
}

/// 10001830: `count` more pieces of the ring (the oldest give way): their two runs; the live ones' runs set.
pub(super) fn scatter_more(c: &mut Ctx, n: u32, count: u16) -> [(u32, u16); 2] {
    let holds = c.u16(n + scatter::HOLDS);
    if holds < count {
        return [(0, 0); 2];
    }
    let (first, size) = (c.u32(n + scatter::FIRST), u32::from(c.u16(n + scatter::SIZE)));
    let from = c.u16(n + scatter::NEXT);
    let to = count.wrapping_add(from);
    let made = if holds < to {
        let head = holds - from;
        [(first + u32::from(from) * size, head), (first, count - head)]
    } else {
        [(first + u32::from(from) * size, count), (0, 0)]
    };
    let next = if holds <= to { to - holds } else { to };
    c.set_u16(n + scatter::NEXT, next);
    let live = c.u16(n + scatter::LIVE);
    if live < holds {
        c.set_u16(n + scatter::LIVE, live.wrapping_add(count).min(holds));
    } else {
        c.set_u16(n + scatter::OLDEST, next);
    }
    let (oldest, live) = (c.u16(n + scatter::OLDEST), c.u16(n + scatter::LIVE));
    c.set_u32(n + scatter::RUNS[0], u32::from(oldest) * size + first);
    if holds < oldest.wrapping_add(live) {
        let head = holds - oldest;
        c.set_u16(n + scatter::COUNTS[0], head);
        c.set_u16(n + scatter::COUNTS[1], live - head);
        c.set_u32(n + scatter::RUNS[1], first);
    } else {
        c.set_u16(n + scatter::COUNTS[0], live);
        c.set_u16(n + scatter::COUNTS[1], 0);
        c.set_u32(n + scatter::RUNS[1], size * u32::from(live) + first);
    }
    made
}

/// EgoAncBld's run (10001a10), its children run: every 1 to 4 frames 2 to 5 more pieces ten out from the character's
/// element 0x32, each way at random; all of them drawn, grown to seven tenths, falling faster and faster. Told to end, it
/// goes once a frame drew none.
pub(super) fn scatter_run(c: &mut Ctx, n: u32, frame: u8) {
    let chr = c.u32(n + scatter::CHARACTER);
    c.run_node(chr, frame);
    if c.u32(n + scatter::ENDS) == 0 {
        let wait = c.u32(n + scatter::WAIT);
        c.set_u32(n + scatter::WAIT, wait.wrapping_sub(1));
        if wait == 0 {
            scatter_throw(c, n, chr);
        }
    } else if c.u32(n + scatter::DRAWN) == 0 {
        return c.unlink(n);
    }
    let view = c.mat(c.eg.layout.file.view);
    let mut drawn = 0;
    for k in 0..2 {
        let first = c.u32(n + scatter::RUNS[k]);
        for i in 0..u32::from(c.u16(n + scatter::COUNTS[k])) {
            let p = first + 0x40 * i;
            if c.u8(p + piece::LIVES) == 0 {
                continue;
            }
            let (size, out) = (c.f32(p + piece::SIZE), c.f32(p + piece::OUT));
            let mut m = IDENTITY;
            for axis in [0, 5, 10] {
                m[axis] = size * out;
            }
            let mut m = rot_z(&m, f64::from(c.u32(p + piece::ANGLE)) as f32);
            m[12..].copy_from_slice(&apply4(&view, c.vec(p)));
            if out < f32::from_bits(0x3f33_3333) {
                let out = out + f32::from_bits(0x3d8f_5c29);
                c.set_f32(p + piece::OUT, if 1.0 < out { f32::from_bits(0x3f33_3333) } else { out });
            }
            let shape = c.u32(n + scatter::SHAPES + 4 * c.u32(p + piece::SHAPE));
            let lives = piece_draw(c, p, shape, m, false);
            c.set_u8(p + piece::LIVES, u8::from(lives));
            let fall = c.f32(p + piece::FALL);
            let y = fall + c.f32(p + 4);
            c.set_f32(p + 4, y);
            c.set_f32(p + piece::FALL, fall + f32::from_bits(0x3cf5_c28f));
            drawn += 1;
        }
    }
    c.set_u32(n + scatter::DRAWN, drawn);
}

/// The master generator's next (0x510).
pub(super) fn random(c: &mut Ctx) -> u32 {
    c.h.api.as_deref_mut().map_or(0, |x| x.effect_random())
}

fn scatter_throw(c: &mut Ctx, n: u32, chr: u32) {
    let r = random(c);
    c.set_u32(n + scatter::WAIT, (r & 3) + 1);
    let made = scatter_more(c, n, ((r >> 2) & 3) as u16 + 2);
    let body = c.u32(chr + 0x54);
    let Some(from) = c.h.api.as_deref().and_then(|x| x.element_place(body, 0x32)) else {
        return c.gap("0x3b4: the body has no matrix for its element 0x32 yet");
    };
    for (first, count) in made {
        for i in 0..u32::from(count) {
            let p = first + 0x40 * i;
            c.set_u32(p + piece::FRAME, 0);
            let k = random_unit(c) - 0.99;
            let r = random(c);
            // One in four is a small one, upright.
            let small = r & 3 == 0;
            c.set_u16(p + piece::TIME, r as u16);
            c.set_u32(p + piece::COLOUR, 0x8080_8080);
            c.set_u32(p + piece::SHAPE, u32::from(small));
            c.set_u32(p + piece::ANGLE, if small { 0 } else { r & 0xffff });
            let size = if small { k * 0.1 + 0.05 } else { k * 0.75 + 0.15 };
            c.set_f32(p + piece::SIZE, size * 0.05 * 0.6 + f32::from_bits(0x3cf5_c290));
            c.set_u8(p + piece::LIVES, 1);
            c.set_u32(p + piece::OUT, 0);
            let fall = (random_unit(c) - 0.99) * 0.5;
            c.set_f32(p + piece::FALL, fall);
            let angles = [0, random(c), random(c) & 0x7fff];
            let turned = super::ego::turn(0, angles).unwrap_or(IDENTITY);
            let out = apply4(&turned, [10.0, 0.0, 0.0, 1.0]);
            c.set_vec(p, [out[0] + from[0], out[1] + from[1], out[2] + from[2], 1.0]);
        }
    }
}

/// 10001110: a piece's sprite drawn at its shape's frame, then its time on (`again`: 0153's 10001650, from the first after
/// the last); false (its entry given back) past the last.
pub(super) fn piece_draw(c: &mut Ctx, p: u32, shape: u32, m: crate::chr::elements::Mat, again: bool) -> bool {
    let key = p + piece::FRAME;
    let frame = c.u16(key);
    if i32::from(c.u16(shape + 6) as i16) <= i32::from(frame) {
        c.e.render.push(RenderCall::Destroy { object: key, ref_index: 0 });
        return false;
    }
    let entry = shape + 0x10 + u32::from(frame) * 8;
    let pieces = shape.wrapping_add(c.u16(entry) as i16 as i32 as u32);
    let blend = match c.u8(pieces.wrapping_add(c.u32(pieces + 4)) + 4) {
        0 => 0x48,
        b => b,
    };
    c.e.render.push(RenderCall::Shape(Box::new(ShapeDraw {
        object: key,
        ref_index: 0,
        entry: 0,
        shape,
        frame: u32::from(frame),
        flags: 0x80,
        colour: c.u32(p + piece::COLOUR).to_le_bytes(),
        matrix: m,
        work_matrix: Some(m),
        create: Some(super::programs::blend_state(blend)),
        path3: false,
        age: 0,
    })));
    let time = c.u16(p + piece::TIME).wrapping_add(0x100);
    let lasts = c.u16(entry + 2);
    if i32::from(lasts as i16) <= i32::from(time) {
        c.set_u16(p + piece::TIME, time.wrapping_sub(lasts));
        c.set_u16(key, frame + 1);
        if again && i32::from(c.u16(shape + 6) as i16) <= i32::from(frame) + 1 {
            c.set_u32(key, 0);
        }
    } else {
        c.set_u16(p + piece::TIME, time);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [388, 389] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
