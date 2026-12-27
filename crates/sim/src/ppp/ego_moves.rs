//! Moves on the Ego toolkit ([`super::ego`]) of one job each. 0379 Banish: the target aeon spins in a light that closes on it
//! and is gone. 0173 Breath: threads of light from the attacker's mouth, one to each target. 0424 Sunburst: a sun over the
//! field, the characters it does not burn out of sight while it stands.
//!
//! Decompiles: work/decomp/magic0379, magic0173, magic0424.

use super::ego::{Class, Ctx, mat};
use super::ego_threads::{aim_init, angled_cast_init, cast_arrived, pool_init};
use super::ego_walk::{colours_to, done, middle_of_targets};

/// A task's state and its frames since.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;
const OVER: u32 = 10000;
/// The targets' node: its characters, how many; a character's slot.
const TARGET: u32 = 0x1c;
const TARGET_SIZE: u32 = 0x98;
const TARGET_COUNT: u32 = 0x4dc;
const SLOT: u32 = 0x50;

/// Where a file's task is, and its job.
pub fn task_of(magic: u32) -> Option<(u32, u32)> {
    match magic {
        379 => Some((m0379::TASK, m0379::JOB)),
        173 => Some((m0173::TASK, m0173::JOB)),
        424 => Some((m0424::TASK, m0424::JOB)),
        _ => None,
    }
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (379, m0379::JOB) => banish(c, task, d),
        (173, m0173::JOB) => breath(c, task, d),
        (424, m0424::JOB) => sunburst(c, task, d),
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
                angled_cast_init(c, CASTS + k * CAST, [MOUTH, ANGLES, aim, POOL, VALUES]);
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

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [379, 173, 424] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
