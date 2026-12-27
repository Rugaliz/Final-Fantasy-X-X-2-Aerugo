//! 0513 Camisade: the attacker leaps out of sight, dust under it and again where it left; it comes over its target, faster and
//! faster, falls on it with the ground shaking, and goes back to its place.
//!
//! Decompile: work/decomp/magic0513.

use super::ego::{Class, Ctx, add4, node, sub4};
use super::ego_walk::{colours_to, done, scale_of, vibration};
use super::rcef::vu0_normalize;

pub const TASK: u32 = 0x100a_a990;
pub const JOB: u32 = 0x1000_7a90;
/// The jobs of its other tasks: the attacker's motions; a part until it is over; the dust that comes late; the blow.
const MOTIONS_JOB: u32 = 0x1000_6a90;
const PART_JOB: u32 = 0x1000_6d50;
const LATE_JOB: u32 = 0x1000_7090;
const BLOW_JOB: u32 = 0x1000_76e0;

const STATE: u32 = 0x18;
const OVER: u32 = 10000;
const GONE: u32 = 20000;
const SLOT: u32 = 0x50;
const HANDLE: u32 = 0x54;
const TARGET: u32 = 0x1c;

/// The main task: the way to the target; where the attacker leaves from (the fall's beginning, the leap's); its frames and the
/// frames left; how much of the way is behind it and how fast that grows.
const WAY: u32 = 0x1c;
const FROM: u32 = 0x2c;
const HOME: u32 = 0x3c;
const FRAMES: u32 = 0x4c;
const LEFT: u32 = 0x50;
const GONE_BY: u32 = 0x54;
const SPEED: u32 = 0x58;
const TGTS: u32 = 0x5c;
const ATTACKER: u32 = 0x54c;
/// The attacker's place, scale, angles and matrix; the target's place on the ground, scale and matrix.
const PLACE: u32 = 0x5e4;
const SCALE: u32 = 0x610;
const TARGET_PLACE: u32 = 0x63c;
const TARGET_SCALE: u32 = 0x668;
const ANGLES: u32 = 0x694;
/// What moves the place, and what moves that.
const FALL: u32 = 0x6c0;
const PULL: u32 = 0x6f8;
const MATRIX: u32 = 0x724;
const TARGET_MATRIX: u32 = 0x870;
/// The sounds: of the leap, of the way, of the blow; where the second is.
const LEAP_SOUND: u32 = 0x9bc;
const WAY_SOUND: u32 = 0x9f4;
const BLOW_SOUND: u32 = 0xa2c;
const WAY_PLACE: u32 = 0xa64;
const MOTIONS: u32 = 0xaa8;
/// The dust of the leap, of the landing, the blow at the target, the first dust.
const LEAP: u32 = 0xb00;
const LANDING: u32 = 0xdf0;
const BLOW: u32 = 0x10e0;
const DUST: u32 = 0x13d0;
const COLOURS: u32 = 0x1032_c340;
const SHAKE: u32 = 0x1032_c5e0;

/// A task with a part of its own: matrix, place, scale, angles, part.
mod parted {
    pub const LEFT: u32 = 0x1c;
    pub const MATRIX: u32 = 0x20;
    pub const PLACE: u32 = 0x16c;
    pub const SCALE: u32 = 0x198;
    pub const ANGLES: u32 = 0x1c4;
    pub const PART: u32 = 0x1f0;
    pub const PART_FLAGS: u32 = PART + 0xe8;
}

/// The attacker's motions: the frames left and all of them on the way back, where home is, the way there; character, place.
mod back {
    pub const COUNT: u32 = 0x1c;
    pub const LEFT: u32 = 0x20;
    pub const ALL: u32 = 0x24;
    pub const HOME: u32 = 0x28;
    pub const WAY: u32 = 0x38;
    pub const ATTACKER: u32 = 0x48;
    pub const PLACE: u32 = 0x4c;
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        JOB => leaps(c, task, d),
        MOTIONS_JOB => motions(c, task, d),
        PART_JOB => until_over(c, task, d),
        LATE_JOB => comes_late(c, task, d),
        BLOW_JOB => strikes(c, task, d),
        _ => return false,
    }
    true
}

/// 100089a0: the shake out of its list, the screen where it belongs.
pub fn stop(c: &mut Ctx) {
    if c.u32(SHAKE + node::PARENT) != 0 {
        c.unlink(SHAKE);
    }
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(0, 0);
    }
}

fn counts_down(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

/// The screen shakes up and down by `down` and up to `more` over it, less and less, for `frames`.
fn shakes(c: &mut Ctx, [down, more]: [f32; 2], frames: f32) {
    c.set_vec(SHAKE + 0x1c, [0.0, 0.0, down, more]);
    c.set_f32(SHAKE + 0x2c, frames);
    c.set_f32(SHAKE + 0x30, frames);
    c.set_f32(SHAKE + 0x38, 0.0);
    c.set_f32(SHAKE + 0x3c, -1.0);
    let flags = c.u8(SHAKE + 0x40) | 1;
    c.set_u8(SHAKE + 0x40, flags);
}

fn sounds(c: &mut Ctx, n: u32, matrix: u32, vec: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], matrix, vec, f.oef2, index);
    c.sound_starts(n);
}

/// The main job (10007a90).
fn leaps(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    loop {
        match c.u32(d + STATE) {
            0 => {
                begins(c, d);
                c.set_u32(d + STATE, 10);
            }
            10 => {
                dust_late(c, d + DUST, d + HOME, d + ANGLES);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + LEFT, 0x3c);
            }
            11 if c.u32(d + LEFT) as i32 <= 0 => c.set_u32(d + STATE, 0x1e),
            0x1e => {
                c.set_f32(d + FALL + node::VALUE + 4, -10.0);
                c.set_u32(d + STATE, 0x1f);
                break;
            }
            0x1f => {
                dust_of_leap(c, d + LEAP, d + HOME, d + ANGLES);
                c.set_u32(d + STATE, 0x20);
                c.set_u32(d + MOTIONS + STATE, 10);
                c.set_u32(d + LEFT, 15);
            }
            0x20 if c.u32(d + LEFT) as i32 <= 0 => c.set_u32(d + STATE, 0x14),
            0x14 => {
                c.set_u32(d + MOTIONS + STATE, 0x1e);
                c.set_f32(d + PULL + node::VALUE + 4, 0.5);
                let at = c.vec(d + PLACE + node::VALUE);
                c.set_vec(d + FROM, at);
                c.chr_pos2_init(d + WAY_PLACE, f.roots[0], d + ATTACKER);
                c.set_u8(d + WAY_PLACE + 0x40, 3);
                sounds(c, d + WAY_SOUND, f.parts_mat, d + WAY_PLACE, 1);
                c.set_u32(d + STATE, 0x15);
                c.set_f32(d + GONE_BY, 0.0);
                c.set_f32(d + SPEED, 0.0);
            }
            0x15 => {
                let speed = c.f32(d + SPEED) + 0.0012;
                c.set_f32(d + SPEED, speed);
                let by = speed + c.f32(d + GONE_BY);
                c.set_f32(d + GONE_BY, by);
                if 1.0 <= by {
                    c.set_u32(d + STATE, 0x16);
                    c.set_f32(d + GONE_BY, 1.0);
                }
                let by = c.f32(d + GONE_BY);
                for k in [0, 8] {
                    let at = c.f32(d + WAY + k) * by + c.f32(d + FROM + k);
                    c.set_f32(d + PLACE + node::VALUE + k, at);
                }
                break;
            }
            0x16 => {
                let ground = c.f32(d + TARGET_PLACE + node::VALUE + 4);
                if c.f32(d + PLACE + node::VALUE + 4) < ground {
                    break;
                }
                c.set_f32(d + PLACE + node::VALUE + 4, ground);
                c.set_f32(d + FALL + node::VALUE + 4, 0.0);
                c.set_f32(d + PULL + node::VALUE + 4, 0.0);
                shakes(c, [5.0, 7.0], 20.0);
                dust_of_landing(c, d + LANDING, d + PLACE, d + ANGLES);
                blow(c, d + BLOW, d + TGTS + TARGET, d + ATTACKER);
                sounds(c, d + BLOW_SOUND, f.parts_mat, d + PLACE, 2);
                c.set_u32(d + STATE, 0x3c);
            }
            0x3c => {
                c.set_u32(d + MOTIONS + STATE, OVER);
                c.set_u32(d + LEFT, 0x1e);
                c.set_u32(d + STATE, 0x3d);
            }
            0x3d if c.u32(d + LEFT) as i32 <= 0 => {
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.02, 1.0);
                c.set_u32(d + STATE, OVER);
            }
            OVER => {
                // (Bits of the other task's state, not a comparison: every state it can be in here has one of them.)
                if c.u32(d + MOTIONS + STATE) & GONE != 0 {
                    c.item_remove(task);
                }
                break;
            }
            _ => break,
        }
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    counts_down(c, d + LEFT);
}

/// The main job's first state: the attacker held by a matrix of its own, the way it will go, the scene darker by half.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    c.node_init(SHAKE, Class::Shake, root);
    c.set_u8(SHAKE + 0x40, 0);
    c.set_f32(SHAKE + 0x34, 0.0);
    let attacker = c.u32(f.attacker);
    let chr = d + ATTACKER;
    c.chr_init(chr, root, attacker, 0);
    c.tgts_init(d + TGTS, root, attacker, 0, 0);
    let target = d + TGTS + TARGET;
    let (handle, held) = (c.u32(chr + HANDLE), c.u32(target + HANDLE));
    let api = c.h.api.as_deref();
    let at = api.map_or([0.0; 3], |a| a.chr_position(handle));
    let point = api.map_or([0.0; 4], |a| a.chr_point(held, 0x11));
    let ground = api.map_or(0.0, |a| a.chr_ground(held));
    let reach = api.map_or(0.0, |a| a.reach(attacker as u8));

    let home = [at[0], at[1], at[2], 1.0];
    c.vec_init(d + PLACE, Class::Vec, root, home);
    c.set_vec(d + HOME, home);
    scale_of(c, chr, d + SCALE);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(chr, d + ANGLES + node::VALUE);
    c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
    c.chr_hold_by(chr, d + MATRIX);

    let there = [point[0], ground, point[2], 1.0];
    c.vec_init(d + TARGET_PLACE, Class::Vec, root, there);
    scale_of(c, target, d + TARGET_SCALE);
    c.std_mat_init(d + TARGET_MATRIX, root, f.parts_mat, d + TARGET_PLACE, d + ANGLES, d + TARGET_SCALE);

    c.vec_init(d + FALL, Class::VecGdHit, d + PLACE, [0.0; 4]);
    c.set_f32(d + FALL + 0x2c, 0.0);
    c.set_f32(d + FALL + 0x30, 0.0);
    c.set_f32(d + FALL + 0x34, ground);
    c.vec_init(d + PULL, Class::AddVec, d + FALL, [0.0; 4]);

    // Three times its own reach short of the target.
    let way = sub4(there, home);
    let short = vu0_normalize(way).map(|v| v * (reach * 3.0));
    c.set_vec(d + WAY, sub4(way, short));

    c.colour_init(COLOURS, parts);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 0.03);
    sounds(c, d + LEAP_SOUND, d + MATRIX, f.parts_place, 0);

    let m = d + MOTIONS;
    c.task_add(m, MOTIONS_JOB, m);
    c.set_vec(m + back::HOME, home);
    c.set_u32(m + back::PLACE, d + PLACE);
    c.set_u32(m + back::ATTACKER, chr);
    c.set_u32(m + STATE, 0);
}

/// A task with a matrix at `at`, turned as `angles`, of size `size`.
fn parted_init(c: &mut Ctx, t: u32, job: u32, at: [f32; 4], angles: [u32; 4], size: f32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(t, job, t);
    c.vec_init(t + parted::PLACE, Class::Vec, root, at);
    c.node_init(t + parted::ANGLES, Class::IVec, root);
    c.set_ints(t + parted::ANGLES + node::VALUE, angles);
    c.vec_init(t + parted::SCALE, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(
        t + parted::MATRIX,
        root,
        f.parts_mat,
        t + parted::PLACE,
        t + parted::ANGLES,
        t + parted::SCALE,
    );
    c.set_u32(t + STATE, 0);
}

/// 10006db0: the dust it leaves in, the screen shaking.
fn dust_of_leap(c: &mut Ctx, t: u32, home: u32, angles: u32) {
    let (at, turned) = (c.vec(home), c.ints(angles + node::VALUE));
    parted_init(c, t, PART_JOB, at, turned, 1.0);
    c.part_in(t + parted::PART, t + parted::MATRIX, 0);
    shakes(c, [5.0, 7.0], 5.0);
    vibration(c, 1);
}

/// 10007200: the dust that comes while it gathers itself; none yet.
fn dust_late(c: &mut Ctx, t: u32, home: u32, angles: u32) {
    let ([x, y, z, w], turned) = (c.vec(home), c.ints(angles + node::VALUE));
    parted_init(c, t, LATE_JOB, [x, y - 0.4, z, w], turned, 1.0);
}

/// 10007430: the dust it lands in.
fn dust_of_landing(c: &mut Ctx, t: u32, place: u32, angles: u32) {
    let frame = c.u8(c.eg.layout.file.frame);
    c.children_only(place, frame);
    let ([x, y, z, w], turned) = (c.vec(place + node::VALUE), c.ints(angles + node::VALUE));
    parted_init(c, t, PART_JOB, [x, y - 0.02, z, w], turned, 1.0);
    c.part_in(t + parted::PART, t + parted::MATRIX, 2);
}

/// 100077d0: the blow at the target, turned as the attacker is and as wide as the target; no part yet.
fn blow(c: &mut Ctx, t: u32, target: u32, attacker: u32) {
    let (slot, handle) = (c.u32(target + SLOT) as u8, c.u32(target + HANDLE));
    let api = c.h.api.as_deref();
    let at = api.map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
    let wide = api.map_or(0.0, |a| a.reach(slot)).clamp(10.0, 20.0);
    parted_init(c, t, BLOW_JOB, [at[0], at[1], at[2], 1.0], [0; 4], wide * 0.25);
    c.facing_angles(attacker, t + parted::ANGLES + node::VALUE);
}

/// 10006d50: the task goes with its part.
fn until_over(c: &mut Ctx, task: u32, t: u32) {
    if matches!(c.u32(t + STATE), 0 | OVER) {
        ends_with_part(c, task, t);
    }
    counts_down(c, t + parted::LEFT);
}

/// The task out of its list once its part is over.
fn ends_with_part(c: &mut Ctx, task: u32, t: u32) {
    if c.u32(t + STATE) != OVER && c.u32(t + parted::PART_FLAGS) & 4 == 0 {
        return;
    }
    c.item_remove(task);
    c.set_u32(t + STATE, GONE);
}

/// 10007090: thirty-eight frames, then the dust, the screen shaking.
fn comes_late(c: &mut Ctx, task: u32, t: u32) {
    let state = c.u32(t + STATE);
    if state == 0 {
        c.set_u32(t + STATE, 1);
        c.set_u32(t + parted::LEFT, 0x26);
    }
    match state {
        0 | 1 if (c.u32(t + parted::LEFT) as i32) < 1 => {
            shakes(c, [1.0, 2.0], 15.0);
            c.part_in(t + parted::PART, t + parted::MATRIX, 3);
            vibration(c, 0);
            c.set_u32(t + STATE, 2);
        }
        2 | OVER => ends_with_part(c, task, t),
        _ => {}
    }
    counts_down(c, t + parted::LEFT);
}

/// 100076e0: two frames, then the blow's light and its hit.
fn strikes(c: &mut Ctx, task: u32, t: u32) {
    match c.u32(t + STATE) {
        0 => {
            c.set_u32(t + STATE, 1);
            c.set_u32(t + parted::LEFT, 3);
        }
        1 if (c.u32(t + parted::LEFT) as i32) < 1 => {
            c.part_in(t + parted::PART, t + parted::MATRIX, 1);
            let f = c.eg.layout.file;
            let (attacker, target) = (c.u32(f.attacker) as u8, c.u8(f.targets) as i8);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, i32::from(target), 0);
            }
            vibration(c, 2);
            c.set_u32(t + STATE, 2);
        }
        2 | OVER => ends_with_part(c, task, t),
        _ => {}
    }
    counts_down(c, t + parted::LEFT);
}

/// 10006a90: the attacker's motions, each begun by the main job and followed by the next once over; the last ones take it home.
fn motions(c: &mut Ctx, task: u32, m: u32) {
    let chr = c.u32(m + back::ATTACKER);
    let place = c.u32(m + back::PLACE) + node::VALUE;
    let slot = c.u32(chr + SLOT) as u8;
    let state = c.u32(m + STATE);
    let plays = |c: &mut Ctx, n: u32| {
        let frames = c.h.api.as_deref_mut().map_or(0, |a| a.effect_motion(slot, n));
        c.set_u32(m + STATE, state + 1);
        frames
    };
    match state {
        0 => _ = plays(c, 0xb8),
        1 if done(c, chr) => _ = plays(c, 0xb9),
        10 => _ = plays(c, 0xba),
        11 if done(c, chr) => _ = plays(c, 0xbb),
        0x1e => _ = plays(c, 0xbc),
        0x1f if done(c, chr) => _ = plays(c, 0xbd),
        OVER => _ = plays(c, 0xb5),
        10001 if done(c, chr) => {
            let frames = plays(c, 0xb6) as f32;
            c.set_f32(m + back::LEFT, frames);
            c.set_f32(m + back::ALL, frames);
            let way = sub4(c.vec(place), c.vec(m + back::HOME));
            c.set_vec(m + back::WAY, way);
        }
        10002 => {
            let left = c.f32(m + back::LEFT) - 1.0;
            c.set_f32(m + back::LEFT, left);
            let by = left / c.f32(m + back::ALL);
            let at = add4(c.vec(m + back::HOME), c.vec(m + back::WAY).map(|v| v * by));
            c.set_vec(place, at);
            if done(c, chr) {
                plays(c, 0xb7);
            }
        }
        10003 if done(c, chr) => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            c.chr_let_go(chr);
            c.item_remove(task);
            c.set_u32(m + STATE, GONE);
        }
        _ => {}
    }
    counts_down(c, m + back::COUNT);
}
