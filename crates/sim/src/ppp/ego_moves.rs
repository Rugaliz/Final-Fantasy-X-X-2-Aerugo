//! Moves on the Ego toolkit ([`super::ego`]) of one job each. 0379 Banish: the target aeon spins in a light that closes on it
//! and is gone. 0173 Breath: threads of light from the attacker's mouth, one to each target. 0424 Sunburst: a sun over the
//! field, the characters it does not burn out of sight while it stands. 0317 Cross Cleave: a blade of light goes round Seymour and
//! cuts whom it passes. 0478 Jecht Bomber: a blast under the target, which bounces if it flies. 0342 Elemental Shift: the body goes
//! through the elements' colours. 0426 Vitality is one of the plain bursts ([`super::ego_files`]); its globals are here.
//!
//! Decompiles: work/decomp/magic0379, magic0173, magic0424, magic0317, magic0478, magic0342.

use super::ego::{Class, Ctx, EgoFile, mat};
use super::ego_threads::{aim_init, angled_cast_init, cast_arrived, pool_init};
use super::ego_walk::{colours_to, done, middle_of_targets, motion, scale_of};
use super::rcef::vu0_normalize;

/// A task's state and its frames since.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;
const OVER: u32 = 10000;
/// The targets' node: its characters, how many; a character's slot.
const TARGET: u32 = 0x1c;
const TARGET_SIZE: u32 = 0x98;
const TARGET_COUNT: u32 = 0x4dc;
const SLOT: u32 = 0x50;
const HANDLE: u32 = 0x54;

/// Where a file's task is, and its job.
pub fn task_of(magic: u32) -> Option<(u32, u32)> {
    match magic {
        379 => Some((m0379::TASK, m0379::JOB)),
        173 => Some((m0173::TASK, m0173::JOB)),
        424 => Some((m0424::TASK, m0424::JOB)),
        146 => Some((super::holy::TASK, super::holy::JOB)),
        342 => Some((m0342::TASK, m0342::JOB)),
        513 => Some((super::camisade::TASK, super::camisade::JOB)),
        585 => Some((super::draws_sword::TASK, super::draws_sword::JOB)),
        645 => Some((super::omnis_death::TASK, super::omnis_death::JOB)),
        317 => Some((m0317::TASK, m0317::JOB)),
        478 => Some((m0478::TASK, m0478::JOB)),
        _ => None,
    }
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (379, m0379::JOB) => banish(c, task, d),
        (173, m0173::JOB) => breath(c, task, d),
        (424, m0424::JOB) => sunburst(c, task, d),
        (146, super::holy::JOB) => super::holy::job(c, task, d),
        (146, super::holy::COMES_JOB) => super::holy::job_comes(c, task, d),
        (342, m0342::JOB) => elemental_shift(c, task, d),
        (513, job) => return super::camisade::job(c, job, task, d),
        (585, job) => return super::draws_sword::job(c, job, task, d),
        (645, job) => return super::omnis_death::job(c, job, task, d),
        (317, m0317::JOB) => cross_cleave(c, task, d),
        (478, m0478::JOB) => jecht_bomber(c, task, d),
        (478, m0478::BOUNCES_JOB) => bounces(c, task, d),
        _ => return false,
    }
    true
}

/// A sound of the file's at `vec` in `matrix`, now.
fn sounds(c: &mut Ctx, n: u32, matrix: u32, vec: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], matrix, vec, f.oef2, index);
    c.sound_starts(n);
}

/// One frame more of a state.
fn counts(c: &mut Ctx, at: u32) {
    let n = c.u32(at).wrapping_add(1);
    c.set_u32(at, n);
}

/// A state begun, this frame its first.
fn goes_on(c: &mut Ctx, d: u32, count: u32, state: u32) {
    c.set_u32(d + STATE, state);
    c.set_u32(d + count, 1);
}

/// A character's slot plays an effect motion.
fn effect_motion(c: &mut Ctx, chr: u32, n: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, n);
    }
}

mod m0379 {
    pub const TASK: u32 = 0x1032_ea40;
    pub const JOB: u32 = 0x1000_6af0;
    pub const TGTS: u32 = 0x1032_ebc0;
    /// The attacker's angles and scale; the scene's colours.
    pub const ANGLES: u32 = 0x1032_f720;
    pub const SCALE: u32 = 0x1032_ea80;
    pub const COLOURS: u32 = 0x1032_f0c0;
    /// The light at the target: place, scale, matrix, part, sound.
    pub const PLACE: u32 = 0x1032_e940;
    pub const LIGHT_SCALE: u32 = 0x1032_e96c;
    pub const LIGHT_MAT: u32 = 0x1032_f58c;
    pub const LIGHT_PART: u32 = 0x100a_e6f0;
    pub const LIGHT_SOUND: u32 = 0x1032_f3c0;
    /// What it goes in: place, scale, matrix, part, sound.
    pub const GONE_PLACE: u32 = 0x1032_f340;
    pub const GONE_SCALE: u32 = 0x1032_f180;
    pub const GONE_MAT: u32 = 0x1032_f440;
    pub const GONE_PART: u32 = 0x100a_e5f0;
    pub const GONE_SOUND: u32 = 0x1032_f3f8;
}

/// 0379's job (10006af0).
fn banish(c: &mut Ctx, task: u32, d: u32) {
    use m0379::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    let target = TGTS + TARGET;
    // A state that says so goes on into the next in the same frame.
    loop {
        match c.u32(d + STATE) {
            0 => {
                let (id, attacker) = (c.u32(f.id), c.u32(f.attacker) as u8);
                c.tgts_init(TGTS, root, id, 0, 1);
                c.chr_ang_init(ANGLES, root, attacker);
                c.set_u32(ANGLES + 0x2c, 0x8000);
                c.node_init(SCALE, Class::ChrScl, root);
                c.set_vec(SCALE + 0x2c, [1.0; 4]);
                c.set_u8(SCALE + 0x3c, attacker);
                c.colour_init(COLOURS, parts);
                c.set_u32(d + STATE, 10);
            }
            10 => {
                let slot = c.u32(target + SLOT) as u8;
                let at = if c.u16(target + 0x90) & 1 == 0 { c.centre_place(slot, 0.5) } else { [0.0; 4] };
                c.vec_init(PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                c.vec_init(LIGHT_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x4013_3333)]);
                c.std_mat_init(LIGHT_MAT, root, f.parts_mat, PLACE, ANGLES, LIGHT_SCALE);
                c.set_u8(LIGHT_MAT + mat::ORDER, 1);
                c.part_in(LIGHT_PART, LIGHT_MAT, 0);
                effect_motion(c, target, 0x40);
                sounds(c, LIGHT_SOUND, LIGHT_MAT, f.parts_place, 0);
                colours_to(c, COLOURS, 0.1);
                c.colour_ramp(COLOURS, f32::from_bits(0x3d8f_5c29));
                c.set_u32(d + STATE, 11);
            }
            11 if done(c, target) => {
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                effect_motion(c, target, 0x18);
                c.set_u32(d + STATE, 0x15);
            }
            0x15 if done(c, target) => {
                c.chr_pos2_init(GONE_PLACE, root, target);
                c.set_u8(GONE_PLACE + 0x40, 6);
                c.set_f32(GONE_PLACE + 0x30, -0.1);
                c.node_init(GONE_SCALE, Class::MulVec, root);
                c.set_u32(GONE_SCALE + 0x3c, SCALE);
                c.set_vec(GONE_SCALE + 0x2c, [1.0, 1.2, 1.0, 0.1]);
                c.std_mat_init(GONE_MAT, root, f.parts_mat, GONE_PLACE, f.parts_angles, GONE_SCALE);
                c.set_u8(GONE_MAT + mat::ORDER, 1);
                c.part_in(GONE_PART, GONE_MAT, 1);
                effect_motion(c, target, 0x19);
                sounds(c, GONE_SOUND, GONE_MAT, f.parts_place, 1);
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.02, 1.0);
                return goes_on(c, d, COUNT, 0x16);
            }
            0x16 if 0x1e <= c.u32(d + COUNT) as i32 => {
                c.chr_fade(target, 0.0, 0x14);
                return goes_on(c, d, COUNT, 0x17);
            }
            0x17 if 0x1e <= c.u32(d + COUNT) as i32 => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => c.item_remove(task),
            _ => {}
        }
        return counts(c, d + COUNT);
    }
}

mod m0173 {
    pub const TASK: u32 = 0x1031_b8e0;
    pub const JOB: u32 = 0x1000_6b40;
    pub const TGTS: u32 = 0x1031_ba20;
    /// The attacker's mouth (its element 0x16), its angles; the light there: scale, matrix, part, sound.
    pub const MOUTH: u32 = 0x1031_c180;
    pub const ANGLES: u32 = 0x1031_cb80;
    pub const LIGHT_SCALE: u32 = 0x1031_b760;
    pub const LIGHT_MAT: u32 = 0x1031_c280;
    pub const LIGHT_PART: u32 = 0x1009_4110;
    pub const LIGHT_SOUND: u32 = 0x1031_c200;
    pub const THREADS_SOUND: u32 = 0x1031_c238;
    /// The threads' pool and values, among them their two colours' strengths and how wide they are.
    pub const POOL: u32 = 0x1009_4840;
    pub const VALUES: u32 = 0x1000_acb0;
    pub const STRENGTHS: [u32; 2] = [0x1000_acb3, 0x1000_acb7];
    pub const WIDE: u32 = 0x1000_acd4;
    /// A target's: its place, what the threads aim at, the emitter; whether a thread has come to it.
    pub const PLACES: u32 = 0x1031_c0a0;
    pub const AIMS: u32 = 0x1031_caa0;
    pub const NODE: u32 = 0x44;
    pub const CASTS: u32 = 0x1009_4720;
    pub const CAST: u32 = 0x60;
    pub const REACHED: u32 = 0x1009_410c;
    /// What bursts there: scale, matrix, part.
    pub const BURST_SCALES: u32 = 0x1031_b7b8;
    pub const BURST_MATS: u32 = 0x1031_c664;
    pub const BURST_PARTS: u32 = 0x1009_4410;
    /// The strengths as they were, and how much of them is left.
    pub const WERE: u32 = 0x1c;
    pub const LEFT: u32 = 0x24;
}

/// 0173's job (10006b40).
fn breath(c: &mut Ctx, task: u32, d: u32) {
    use m0173::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let attacker = c.u32(f.attacker) as u8;
    let count = c.u32(d + COUNT) as i32;
    let state = c.u32(d + STATE);
    match state {
        0 | 10 => {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(TGTS, root, id, 0, 1);
            }
            c.attacker_motion(0xc2);
            c.set_u32(d + STATE, 11);
            c.set_u32(d + COUNT, 0);
        }
        11 if 4 < count => {
            let handle = c.h.api.as_deref().map_or(0, |a| a.chr_handle(attacker));
            c.bone_pos_init(MOUTH, root, handle, 0x16);
            c.set_f32(MOUTH + 0x34, -1.0);
            c.chr_ang_init(ANGLES, root, attacker);
            c.vec_init(LIGHT_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.3]);
            c.std_mat_init(LIGHT_MAT, root, f.parts_mat, MOUTH, ANGLES, LIGHT_SCALE);
            c.set_u8(LIGHT_MAT + mat::ORDER, 1);
            c.part_in(LIGHT_PART, LIGHT_MAT, 0);
            sounds(c, LIGHT_SOUND, f.parts_mat, MOUTH, 0);
            return goes_on(c, d, COUNT, 0x14);
        }
        0x14 if 0x13 < count => {
            pool_init(c, POOL, [6, 0x60]);
            for k in 0..c.u32(TGTS + TARGET_COUNT) {
                let (place, aim) = (PLACES + k * NODE, AIMS + k * NODE);
                c.chr_pos2_init(place, root, TGTS + TARGET + k * TARGET_SIZE);
                c.set_u8(place + 0x40, 3);
                aim_init(c, aim, place, [15.0, 1.0, 6.0]);
                angled_cast_init(c, CASTS + k * CAST, [MOUTH, ANGLES, aim, POOL, VALUES], 0x10);
            }
            sounds(c, THREADS_SOUND, f.parts_mat, MOUTH, 1);
            return goes_on(c, d, COUNT, 0x15);
        }
        0x15 if 0xe < count => c.set_u32(d + STATE, 0x1e),
        0x15 => {
            for k in 0..c.u32(TGTS + TARGET_COUNT) {
                if c.u8(REACHED + k) != 0 || cast_arrived(c, CASTS + k * CAST).is_none() {
                    continue;
                }
                let (scale, matrix) = (BURST_SCALES + k * 0x2c, BURST_MATS + k * 0x14c);
                c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3fa6_6666)]);
                c.std_mat_init(matrix, root, f.parts_mat, PLACES + k * NODE, f.parts_angles, scale);
                c.set_u8(matrix + mat::ORDER, 1);
                c.part_in(BURST_PARTS + k * 0x100, matrix, 1);
                let slot = c.u32(TGTS + TARGET + k * TARGET_SIZE + SLOT);
                let id = c.u32(f.id) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(id, slot as i32, 0);
                }
                c.set_u8(REACHED + k, 1);
            }
            let wide = c.f32(WIDE);
            if wide < 0.8 {
                c.set_f32(WIDE, (wide * 1.2).min(0.8));
            }
        }
        0x1e | 0x1f => {
            if state == 0x1e {
                for (k, at) in STRENGTHS.into_iter().enumerate() {
                    let v = f32::from(c.u8(at));
                    c.set_f32(d + WERE + 4 * k as u32, v);
                }
                c.set_f32(d + LEFT, 1.0);
                c.set_u32(d + STATE, 0x1f);
            }
            let left = c.f32(d + LEFT);
            if left == 0.0 {
                c.set_u32(d + STATE, OVER);
            } else {
                let left = (left - 0.15).max(0.0);
                c.set_f32(d + LEFT, left);
                for (k, at) in STRENGTHS.into_iter().enumerate() {
                    let v = c.f32(d + WERE + 4 * k as u32) * left;
                    c.set_u8(at, v as i32 as u8);
                }
            }
        }
        OVER if c.h.api.as_deref().is_some_and(|a| a.motion_check(attacker) != 0) => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(attacker, 0);
            }
            c.item_remove(task);
        }
        _ => {}
    }
    counts(c, d + COUNT);
}

mod m0424 {
    pub const TASK: u32 = 0x1032_a400;
    pub const JOB: u32 = 0x1000_6f20;
    pub const COUNT: u32 = 0x1c;
    /// The characters put out of sight, and how many.
    pub const HIDDEN: u32 = 0x28;
    pub const HIDDEN_COUNT: u32 = 0x68;
    /// Its two sounds.
    pub const SOUND: u32 = 0x6c;
    pub const BURST_SOUND: u32 = 0xa4;
    pub const TGTS: u32 = 0x1032_a5e0;
    pub const COLOURS: u32 = 0x1032_aae0;
    /// The sun: place, scale, matrix, part.
    pub const PLACE: u32 = 0x1032_a300;
    pub const SCALE: u32 = 0x1032_a32c;
    pub const MATRIX: u32 = 0x1032_ad40;
    pub const SUN: u32 = 0x100a_a0b0;
}

/// 0424's job (10006f20).
fn sunburst(c: &mut Ctx, task: u32, d: u32) {
    use m0424::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    loop {
        let state = c.u32(d + STATE);
        let count = c.u32(d + COUNT) as i32;
        match state {
            0 | 0x46 => {
                if state == 0 {
                    // (0x5f4 op_wot_triger: the PS2's texture upload switch.)
                    let id = c.u32(f.id);
                    c.tgts_init(TGTS, root, id, 0, 1);
                    let at = middle_of_targets(c);
                    let at = [at[0], at[1] - 10.0, at[2], at[3]];
                    c.vec_init(PLACE, Class::Vec, root, at);
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.switch_focus(false);
                        for (k, v) in at.into_iter().take(3).enumerate() {
                            api.set_camera_float(k as u32, v);
                        }
                    }
                    c.colour_init(COLOURS, parts);
                    sounds(c, d + SOUND, f.parts_mat, PLACE, 0);
                }
                c.vec_init(SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3f0f_5c29)]);
                c.std_mat_init(MATRIX, root, f.parts_mat, PLACE, f.parts_angles, SCALE);
                c.last_part_init(SUN, MATRIX, 0);
                colours_to(c, COLOURS, 0.0);
                c.colour_ramp(COLOURS, f32::from_bits(0x3c5a_740e));
                return goes_on(c, d, COUNT, 0x47);
            }
            0x47 if 0x31 < count => {
                let struck: Vec<u32> = (0..c.u32(TGTS + TARGET_COUNT))
                    .map(|k| c.u32(TGTS + TARGET + k * TARGET_SIZE + SLOT))
                    .collect();
                let mut others = c.h.api.as_deref().map(|a| a.battle_list(0x10)).unwrap_or_default();
                others.retain(|&slot| !struck.contains(&u32::from(slot)));
                for (k, &slot) in others.iter().enumerate() {
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.shade(slot, 0, 0x19);
                    }
                    c.set_u16(d + HIDDEN + 2 * k as u32, u16::from(slot));
                }
                c.set_u16(d + HIDDEN_COUNT, others.len() as u16);
                return goes_on(c, d, COUNT, 0x48);
            }
            0x48 if 4 <= count => {
                c.set_u32(d + STATE, 0x50);
                continue;
            }
            0x50 => return goes_on(c, d, COUNT, 0x51),
            0x51 if 0x52 <= count => {
                sounds(c, d + BURST_SOUND, f.parts_mat, PLACE, 1);
                c.set_u32(d + STATE, 0x3c);
                continue;
            }
            0x3c => return goes_on(c, d, COUNT, 0x3d),
            0x3d if 0x4f < count => {
                for k in 0..u32::from(c.u16(d + HIDDEN_COUNT)) {
                    let slot = c.u16(d + HIDDEN + 2 * k) as u8;
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.shade(slot, 1.0f32.to_bits() as i32, 0xf);
                    }
                }
                c.all_hits_land();
                return goes_on(c, d, COUNT, 0x3e);
            }
            0x3e if 0xe < count => {
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.05, 1.0);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => c.item_remove(task),
            _ => {}
        }
        return counts(c, d + COUNT);
    }
}

mod m0317 {
    pub const TASK: u32 = 0x1031_abc0;
    pub const JOB: u32 = 0x1000_6bc0;
    /// The targets the blade has still to pass.
    pub const UNCUT: u32 = 0x30;
    pub const TGTS: u32 = 0x1031_ad00;
    pub const SEYMOUR: u32 = 0x1031_b200;
    pub const COLOURS: u32 = 0x1031_b2a0;
    /// His ground: place, angles, matrix; where he stands, his sounds.
    pub const PLACE: u32 = 0x1031_a7ec;
    pub const ANGLES: u32 = 0x1031_aa0c;
    pub const MATRIX: u32 = 0x1031_b76c;
    pub const AT: u32 = 0x1031_a7c0;
    pub const SOUNDS: [u32; 2] = [0x1031_b500, 0x1031_b538];
    /// The two blades: places, scales, angles, matrices, parts, sounds.
    pub const BLADE_PLACES: u32 = 0x1031_a818;
    pub const BLADE_SCALES: u32 = 0x1031_a870;
    pub const BLADE_ANGLES: u32 = 0x1031_aa38;
    pub const BLADE_MATS: u32 = 0x1031_b8b8;
    pub const BLADE_PARTS: u32 = 0x1009_a170;
    pub const BLADE_SOUNDS: u32 = 0x1031_b570;
    /// Where the blade is on its way round: angles, matrix.
    pub const ROUND: u32 = 0x1031_a9e0;
    pub const ROUND_MAT: u32 = 0x1031_b620;
    /// A target's cut: place, scale, angles, matrix, part.
    pub const CUT_PLACES: u32 = 0x1031_a8c8;
    pub const CUT_SCALES: u32 = 0x1031_a94c;
    pub const CUT_ANGLES: u32 = 0x1031_aa90;
    pub const CUT_MATS: u32 = 0x1031_bb50;
    pub const CUT_PARTS: u32 = 0x1009_a370;
    /// The bytes from one to the next.
    pub const VEC: u32 = 0x2c;
    pub const MAT: u32 = 0x14c;
    pub const PART: u32 = 0x100;
    pub const SE: u32 = 0x38;
}

/// 0317's job (10006bc0).
fn cross_cleave(c: &mut Ctx, task: u32, d: u32) {
    use m0317::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    loop {
        let state = c.u32(d + STATE);
        let count = c.u32(d + COUNT) as i32;
        match state {
            0 => {
                let (id, attacker) = (c.u32(f.id), c.u32(f.attacker));
                c.tgts_init(TGTS, root, id, 0, 1);
                c.chr_init(SEYMOUR, root, attacker, 0);
                c.colour_init(COLOURS, parts);
                let at = c.on_ground(c.u32(SEYMOUR + HANDLE));
                c.vec_init(PLACE, Class::Vec, root, [at[0], at[1] - 0.2, at[2], 1.0]);
                c.node_init(ANGLES, Class::IVec, root);
                c.facing_angles(SEYMOUR, ANGLES + 0x1c);
                c.std_mat_init(MATRIX, root, f.parts_mat, PLACE, ANGLES, f.parts_scale);
                c.set_vec(COLOURS + 0x2c, [0.5, 0.5, 0.5, 1.0]);
                c.set_vec(COLOURS + 0x5c, [0.5, 0.5, 0.5, 1.0]);
                c.colour_ramp(COLOURS, 0.03);
                c.set_u32(d + STATE, 10);
            }
            10 => {
                motion(c, SEYMOUR, 0xb2);
                let handle = c.u32(SEYMOUR + HANDLE);
                let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
                c.vec_init(AT, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                sounds(c, SOUNDS[0], f.parts_mat, AT, 0);
                return goes_on(c, d, COUNT, 11);
            }
            11 if 0xbd < count => {
                sounds(c, SOUNDS[1], f.parts_mat, f.parts_place, 1);
                c.set_u32(d + STATE, 12);
            }
            12 if 199 < count => {
                for k in 0..2 {
                    let (place, scale) = (BLADE_PLACES + k * VEC, BLADE_SCALES + k * VEC);
                    let (angles, matrix) = (BLADE_ANGLES + k * VEC, BLADE_MATS + k * MAT);
                    c.vec_init(place, Class::Vec, root, [50.0 - k as f32 * 100.0, -5.0, -50.0, 1.0]);
                    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, -1.0, f32::from_bits(0x3e19_999a)]);
                    c.ivec_init(angles, root, [0, 0x4000, 0]);
                    c.std_mat_init(matrix, root, MATRIX, place, angles, scale);
                    c.set_u8(matrix + mat::ORDER, 1);
                    c.part_in(BLADE_PARTS + k * PART, matrix, 1);
                    sounds(c, BLADE_SOUNDS + k * SE, matrix, f.parts_place, 2);
                }
                c.set_u32(BLADE_ANGLES + 0x20, 0x6000);
                c.set_u32(BLADE_ANGLES + VEC + 0x20, 0x2000);
                for k in 0..c.u32(TGTS + TARGET_COUNT) {
                    c.set_u32(d + UNCUT + 4 * k, 1);
                }
                c.ivec_init(ROUND, root, [0; 3]);
                c.std_mat_init(ROUND_MAT, root, MATRIX, f.parts_place, ROUND, f.parts_scale);
                c.set_u8(ROUND_MAT + mat::ORDER, 1);
                return goes_on(c, d, COUNT, 13);
            }
            13 if 9 < count => return goes_on(c, d, COUNT, 14),
            14 => {
                let mut uncut = false;
                for k in 0..c.u32(TGTS + TARGET_COUNT) {
                    uncut |= cut_passed(c, d, k);
                }
                if !uncut || 0x1d < count {
                    for at in [COLOURS + 0x2c, COLOURS + 0x5c] {
                        (0..3).for_each(|k| c.set_f32(at + 4 * k, 1.0));
                    }
                    c.colour_ramp_end(COLOURS, 0.02, 1.0);
                    c.set_u32(d + STATE, 15);
                }
                let round = c.u32(ROUND + 0x20).wrapping_sub(0x1000);
                c.set_u32(ROUND + 0x20, round);
            }
            15 if done(c, SEYMOUR) => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.unlink(SEYMOUR);
                c.chr_end(SEYMOUR);
                c.item_remove(task);
            }
            _ => {}
        }
        return counts(c, d + COUNT);
    }
}

/// Target `k` cut if the blade is over it now; whether it is still to be.
fn cut_passed(c: &mut Ctx, d: u32, k: u32) -> bool {
    use m0317::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let target = TGTS + TARGET + k * TARGET_SIZE;
    if c.u32(d + UNCUT + 4 * k) == 0 {
        return false;
    }
    let (at, from) = (c.on_ground(c.u32(target + HANDLE)), c.vec(PLACE + 0x1c));
    let way = vu0_normalize(std::array::from_fn(|n| at[n] - from[n]));
    let blade = vu0_normalize(c.vec(ROUND_MAT + mat::WORLD));
    if -0.9 < way[0] * blade[0] + way[1] * blade[1] + way[2] * blade[2] {
        return true;
    }
    let (place, scale) = (CUT_PLACES + k * VEC, CUT_SCALES + k * VEC);
    let (angles, matrix) = (CUT_ANGLES + k * VEC, CUT_MATS + k * MAT);
    c.node_init(angles, Class::IVec, root);
    c.toward_angles(target, angles + 0x1c, PLACE + 0x1c);
    let turned = c.u32(angles + 0x20).wrapping_sub(0x2000);
    c.set_u32(angles + 0x20, turned);
    let slot = c.u32(target + SLOT);
    let at = if c.u16(target + 0x90) & 1 == 0 { c.centre_place(slot as u8, 0.5) } else { [0.0; 4] };
    c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 0.1]);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    c.set_u8(matrix + mat::ORDER, 1);
    c.part_in(CUT_PARTS + k * PART, matrix, 0);
    let attacker = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, slot as i32, 0);
    }
    c.set_u32(d + UNCUT + 4 * k, 0);
    false
}

mod m0478 {
    pub const TASK: u32 = 0x1006_1f70;
    pub const JOB: u32 = 0x1000_6c40;
    pub const COUNT: u32 = 0x1c;
    pub const LEFT: u32 = 0x20;
    pub const TGTS: u32 = 0x24;
    pub const ATTACKER: u32 = 0x514;
    /// The blast: place, scale, angles, matrix, part, sound.
    pub const PLACE: u32 = 0x5ac;
    pub const SCALE: u32 = 0x5d8;
    pub const ANGLES: u32 = 0x604;
    pub const MATRIX: u32 = 0x77c;
    pub const PART: u32 = 0x8d0;
    pub const SOUND: u32 = 0x9d0;
    pub const COLOURS: u32 = 0x102e_2e80;
    /// The target's own task.
    pub const BOUNCES: u32 = 0xa08;
    pub const BOUNCES_JOB: u32 = 0x1000_6700;
}

/// 0478's job (10006c40).
fn jecht_bomber(c: &mut Ctx, task: u32, d: u32) {
    use m0478::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    loop {
        match c.u32(d + STATE) {
            0 => {
                let attacker = c.u32(f.attacker);
                c.chr_init(d + ATTACKER, root, attacker, 0);
                c.tgts_init(d + TGTS, root, attacker, 0, 0);
                let target = d + TGTS + TARGET;
                let (slot, handle) = (c.u32(target + SLOT) as u8, c.u32(target + HANDLE));
                let api = c.h.api.as_deref();
                let at = api.map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
                let ground = api.map_or(0.0, |a| a.chr_ground(handle));
                let wide = api.map_or(0.0, |a| a.reach(slot));
                c.vec_init(d + PLACE, Class::Vec, root, [at[0], ground - 0.5, at[2], 1.0]);
                c.node_init(d + ANGLES, Class::IVec, root);
                c.facing_angles(target, d + ANGLES + 0x1c);
                c.vec_init(d + SCALE, Class::Vec, root, [1.0, 1.0, 1.0, (wide * 0.1 * 0.7).min(1.0)]);
                c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
                c.part_in(d + PART, d + MATRIX, 0);
                c.colour_init(COLOURS, parts);
                colours_to(c, COLOURS, 0.5);
                c.colour_ramp(COLOURS, 0.03);
                sounds(c, d + SOUND, d + MATRIX, f.parts_place, 0);
                bounces_begin(c, d + BOUNCES, target);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                c.set_u32(d + LEFT, 0x2d);
                c.set_u32(d + STATE, 0x15);
                continue;
            }
            0x15 if c.u32(d + LEFT) as i32 <= 0 => {
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.03, 1.0);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.unlink(d + TGTS);
                c.unlink(d + ATTACKER);
                c.chr_end(d + ATTACKER);
                c.item_remove(task);
            }
            _ => {}
        }
        counts(c, d + COUNT);
        let left = c.u32(d + LEFT).wrapping_sub(1);
        return c.set_u32(d + LEFT, left);
    }
}

/// The target's task in 0478: what it does with its hits, the frames left, a swing's frames and swings, how high it is over the
/// ground, how much of that height it is at, its place's height, a jump's speed, its character.
mod bounce {
    pub const HITS: u32 = 0x1c;
    pub const LEFT: u32 = 0x20;
    pub const SWING: u32 = 0x24;
    pub const SWINGS: u32 = 0x28;
    pub const HEIGHT: u32 = 0x2c;
    pub const AT: u32 = 0x30;
    pub const PLACE_Y: u32 = 0x34;
    pub const SCALE_Y: u32 = 0x38;
    pub const SPEED: u32 = 0x3c;
    pub const TARGET: u32 = 0x40;
    /// Its nodes: scale, place, angles, matrix.
    pub const SCALE: u32 = 0x44;
    pub const PLACE: u32 = 0x70;
    pub const ANGLES: u32 = 0x9c;
    pub const MATRIX: u32 = 0xc8;
    pub const GONE: u32 = 20000;
}

/// 100069a0: the target held by a matrix of its own place.
fn bounces_begin(c: &mut Ctx, b: u32, target: u32) {
    use bounce::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(b, m0478::BOUNCES_JOB, b);
    let (slot, handle) = (c.u32(target + SLOT) as u8, c.u32(target + HANDLE));
    let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    c.vec_init(b + PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.set_f32(b + PLACE_Y, at[1]);
    c.node_init(b + ANGLES, Class::IVec, root);
    c.facing_angles(target, b + ANGLES + 0x1c);
    scale_of(c, target, b + SCALE);
    let tall = c.f32(b + SCALE + 0x20);
    c.set_f32(b + SCALE_Y, tall);
    c.std_mat_init(b + MATRIX, root, f.parts_mat, b + PLACE, b + ANGLES, b + SCALE);
    c.chr_hold_by(target, b + MATRIX);
    let height = c.h.api.as_deref().map_or(0.0, |a| a.home_height(slot));
    c.set_f32(b + HEIGHT, height);
    c.set_u32(b + bounce::TARGET, target);
    c.set_u32(b + HITS, 0);
    c.set_u32(b + STATE, 0);
}

/// The target's job in 0478 (10006700): it shakes, sinks, shakes less and rises again, as far as it is over the ground.
fn bounces(c: &mut Ctx, task: u32, b: u32) {
    use bounce::*;
    loop {
        let state = c.u32(b + STATE);
        match state {
            0 | 10 => {
                if state == 0 {
                    c.set_f32(b + AT, 1.0);
                    c.set_u32(b + LEFT, 6);
                }
                c.set_u32(b + SWING, 0);
                c.set_u32(b + SWINGS, 0);
                c.set_u32(b + STATE, state + 1);
                continue;
            }
            1 | 11 => {
                let swings = c.u32(b + SWINGS);
                let by = if state == 1 { 0.05 } else { 0.03 };
                let at = (1 - 2 * (swings & 1) as i32) as f32 * by + c.f32(b + AT);
                c.set_f32(b + AT, at);
                // (A swing is one frame long.)
                c.set_u32(b + SWING, 0);
                c.set_u32(b + SWINGS, swings.wrapping_add(1));
                if c.u32(b + LEFT) as i32 <= 0 {
                    c.set_u32(b + STATE, if state == 1 { 0x14 } else { 0x1e });
                    continue;
                }
            }
            0x14 | 0x15 => {
                if state == 0x14 {
                    c.set_f32(b + SPEED, f32::from_bits(0x3e19_999a));
                    c.set_u32(b + LEFT, 0x19);
                    c.set_u32(b + STATE, 0x15);
                }
                let speed = c.f32(b + SPEED) - 0.02;
                c.set_f32(b + SPEED, speed);
                if speed <= 0.0 {
                    c.set_u32(b + STATE, 10);
                    continue;
                }
                let at = c.f32(b + AT) - speed;
                c.set_f32(b + AT, at);
            }
            0x1e | 0x1f => {
                if state == 0x1e {
                    c.set_u32(b + HITS, 10);
                    c.set_u32(b + STATE, 0x1f);
                }
                let at = c.f32(b + AT) + 0.05;
                c.set_f32(b + AT, at);
                if 1.0 <= at {
                    c.set_f32(b + AT, 1.0);
                    c.set_u32(b + STATE, OVER);
                    continue;
                }
            }
            OVER => {
                c.item_remove(task);
                c.set_u32(b + STATE, GONE);
            }
            _ => {}
        }
        break;
    }
    let target = c.u32(b + bounce::TARGET);
    let slot = c.u32(target + SLOT);
    let hits = c.u32(b + HITS);
    let over = c.h.api.as_deref().is_some_and(|a| a.motion_check(slot as u8) != 0);
    if matches!(hits, 0 | 10) || hits == 1 && over {
        match hits {
            0 => effect_motion(c, target, 0x18),
            1 => effect_motion(c, target, 0x19),
            _ => {
                let attacker = c.u32(c.eg.layout.file.attacker) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, slot as i32, 0);
                }
            }
        }
        c.set_u32(b + HITS, hits + 1);
    }
    let y = c.f32(b + PLACE_Y) - (1.0 - c.f32(b + AT)) * c.f32(b + HEIGHT);
    c.set_f32(b + PLACE + 0x20, y);
    let left = c.u32(b + LEFT).wrapping_sub(1);
    c.set_u32(b + LEFT, left);
}

/// 0426's globals (its draw entry calls an empty engine function first, so the scan does not know it).
pub const VITALITY_FILE: EgoFile = EgoFile {
    oef2: 0x1000_aaf0,
    table: 0x1000_a640,
    env: 0x1005_8d54,
    heap: 0x1005_8d90,
    heap_size: 0x10_0000,
    group: 0,
    stream: u32::MAX,
    tag: 0x102d_a180,
    parts_mat: 0x102d_a020,
    frame: 0x102d_ae2c,
    held: 0x1005_84c0,
    state: 0x1005_84c8,
    id: 0x102d_a194,
    screen: 0x102d_ae40,
    view: 0x102d_aea0,
    view_copy: 0x102d_aee0,
    fog: 0x102d_af50,
    light: 0x102d_af20,
    parts_place: 0x102d_9100,
    parts_angles: 0x102d_ae00,
    parts_scale: 0x102d_9140,
    attacker: 0x102d_ade4,
    target_count: 0x102d_ade0,
    targets: 0x102d_ae80,
    places: 0x102d_9960,
    ground: 0x102d_8e00,
    task: 0x102d_9180,
    job: 0x1000_7130,
    lights: [0x102d_af20, 0x102d_af30, 0x102d_af40],
    roots: [0x102d_90e0, 0x102d_a1a0],
};

/// 0342's (it has no colour ramp, and none of what one keeps).
pub const ELEMENTAL_SHIFT_FILE: EgoFile = EgoFile {
    oef2: 0x1000_a9a0,
    table: 0x1000_a638,
    env: 0x1003_5184,
    heap: 0x1003_51c0,
    heap_size: 0x8_0000,
    group: 0,
    stream: u32::MAX,
    tag: 0x102b_55e0,
    parts_mat: 0x102b_5480,
    frame: 0x102b_56ec,
    held: 0x1003_4e04,
    state: 0x1003_4e08,
    id: 0x102b_55f4,
    screen: 0x102b_5780,
    view: 0x102b_5740,
    view_copy: 0x102b_5700,
    fog: 0,
    light: 0x102b_57c0,
    parts_place: 0x102b_5260,
    parts_angles: 0x102b_56c0,
    parts_scale: 0x102b_52a0,
    attacker: 0x102b_56bc,
    target_count: 0x102b_56b8,
    targets: 0x102b_56f0,
    places: 0x102b_52e0,
    ground: 0x102b_5220,
    task: m0342::TASK,
    job: m0342::JOB,
    lights: [0; 3],
    roots: [0x102b_5240, 0x102b_5660],
};

mod m0342 {
    pub const TASK: u32 = 0x1003_4e10;
    pub const JOB: u32 = 0x1000_6c40;
    pub const FOE: u32 = 0x102b_53e0;
    /// Its middle (element 1) and the sound.
    pub const MIDDLE: u32 = 0x102b_5600;
    pub const SOUND: u32 = 0x102b_5680;
    /// The light about it: scale, matrix, part.
    pub const SCALE: u32 = 0x74;
    pub const MATRIX: u32 = 0xa0;
    pub const PART: u32 = 0x1f0;
    /// The colours it goes through, fifteen frames each: red, yellow, green, light blue, blue, purple, and its own.
    pub const COLOURS: [[f32; 3]; 7] = [
        [1.0, 0.4, 0.4],
        [1.0, 1.0, 0.4],
        [0.4, 1.0, 0.4],
        [0.4, 1.0, 1.0],
        [0.4, 0.4, 1.0],
        [1.0, 0.4, 1.0],
        [1.0, 1.0, 1.0],
    ];
    pub const FIRST: u32 = 0x1e;
    pub const LAST: u32 = 0x24;
}

/// 0342's job (10006c40).
fn elemental_shift(c: &mut Ctx, task: u32, d: u32) {
    use m0342::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    if c.u32(d + STATE) == 0 {
        let attacker = c.u32(f.attacker);
        c.chr_init(FOE, root, attacker, 0);
        let handle = c.u32(FOE + HANDLE);
        c.bone_pos_init(MIDDLE, root, handle, 1);
        c.vec_init(d + SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.2]);
        c.std_mat_init(d + MATRIX, root, f.parts_mat, MIDDLE, f.parts_angles, d + SCALE);
        c.part_in(d + PART, d + MATRIX, 0);
        sounds(c, SOUND, f.parts_mat, MIDDLE, 0);
        c.set_u32(d + STATE, FIRST);
    }
    match c.u32(d + STATE) {
        state @ FIRST..=LAST if state == FIRST || 0xe < c.u32(d + COUNT) as i32 => {
            let handle = c.u32(FOE + HANDLE);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.shade_rgb(handle, COLOURS[(state - FIRST) as usize], 0xf);
            }
            return goes_on(c, d, COUNT, if state == LAST { OVER } else { state + 1 });
        }
        OVER => {
            c.unlink(FOE);
            c.chr_end(FOE);
            c.item_remove(task);
        }
        _ => {}
    }
    counts(c, d + COUNT);
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [146, 379, 173, 424, 317, 478, 342, 426, 513] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
