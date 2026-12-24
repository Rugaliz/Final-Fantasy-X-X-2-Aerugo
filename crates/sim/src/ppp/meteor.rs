//! 0203 Meteor: the scene goes red and dark, a dozen stones fall about the party one after another, then the great one on them
//! all.
//!
//! Decompile: work/decomp/magic0203.

use super::ego::{Class, Ctx, node};
use super::ego_events::random;
use super::ego_files::random_unit;
use super::ego_foes::{APART, ground_seen};
use super::ego_walk::*;
use super::ultima::{flash, flash_init};

pub const TASK: u32 = 0x100f_ee30;
pub const JOB: u32 = 0x1000_8190;
const STATE: u32 = 0x18;
/// The stones still to come and the frames to the next; the frames the job counts.
const STONES: u32 = 0x28;
const COUNT: u32 = 0x2c;
const WAIT: u32 = 0x34;
/// The middle of the targets on the ground; their characters and how many.
const MIDDLE: u32 = 0x38;
const LIST: u32 = 0x48;
const TARGETS: u32 = 0x54;
/// The light over the great one, as the caster faces, its sound; what is seen of the map.
const LIGHT: u32 = 0x60;
const ANGLES: u32 = 0x170;
const ROAR: u32 = 0x19c;
const CASTS: u32 = 0x1d4;
const GROUND: u32 = 0x1f4 + 4;
const OVER: u32 = 10000;

/// The caster's own task (10007940): its character, whether it is done.
pub const CASTS_JOB: u32 = 0x1000_78c0;
const CASTER_IS: u32 = 0x18;
const CASTER_WAITS: u32 = 0x1c;

const CHARACTERS: u32 = 0x1038_3f20;
const CASTER: u32 = 0x1038_45a0;
const DRAW: u32 = 0x1038_3ee0;
const SHAKE: u32 = 0x1038_4dc0;
const FLASH: u32 = 0x1038_4960;
const COLOURS: u32 = 0x1038_4640;
/// A little over the middle.
const ABOUT: u32 = 0x1038_3e0c;
const DARK_SOUND: u32 = 0x1038_4910;
const FALL_SOUND: u32 = 0x1038_48a0;
const HIT_SOUND: u32 = 0x1038_48d8;
/// The great one: the way it comes and its matrix; its scale, matrix and part.
const WAY: u32 = 0x1038_3e80;
const WAY_MAT: u32 = 0x1038_4c58;
const GREAT: [u32; 3] = [0x1038_3de0, 0x1038_49c0, 0x100f_ed30];
/// The hit: scale and matrix.
const HIT: [u32; 2] = [0x1038_3e38, 0x1038_4b0c];

/// The stones, each its own task.
const STONE: u32 = 0x100f_f450;
const STONE_SIZE: u32 = 0x490;
const STONE_COUNT: u32 = 16;
pub const FALLS_JOB: u32 = 0x1000_79b0;
/// A stone's: how high it is on its way, where it comes down, its scale, the way's angles; its matrix and the way's; its part;
/// the targets' list; its size (0 to 1), its speed, its frames, how many targets, its state (free, falling, down).
mod stone {
    pub const HIGH: u32 = 0x18;
    pub const PLACE: u32 = 0x44;
    pub const SCALE: u32 = 0x70;
    pub const ANGLES: u32 = 0x9c;
    pub const MAT: u32 = 0xc8;
    pub const WAY_MAT: u32 = 0x214;
    pub const PART: u32 = 0x360;
    pub const LIST: u32 = 0x460;
    pub const DOWN_AT: u32 = 0x464;
    pub const SIZE: u32 = 0x468;
    pub const SPEED: u32 = 0x474;
    pub const FRAMES: u32 = 0x480;
    pub const TARGETS: u32 = 0x488;
    pub const STATE: u32 = 0x48c;
    pub const FALLS: u32 = 0;
    pub const DOWN: u32 = 10000;
    pub const FREE: u32 = 20000;
}
const PART_FLAGS: u32 = 0xe8;
const PART_OVER: u32 = 4;
/// The motions a stone throws a target into (1000ce70).
const STAGGERS: [i32; 2] = [0xe, 0xd];
/// A quarter turn off the caster's facing: the way everything comes from; and the great one's slant.
const ASIDE: u32 = 0x4000;
const SLANT: u32 = 0x71c;

/// 0203's job (10008190).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    let count = c.u32(d + COUNT) as i32;
    let goes_to = |c: &mut Ctx, state: u32, count: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + COUNT, count);
    };
    match c.u32(d + STATE) {
        0 => {
            begins(c, d);
            goes_to(c, 1, 0);
        }
        1 if 0x13 < count => {
            sound(c, FALL_SOUND, ABOUT, 0);
            c.set_u32(d + STATE, 10);
        }
        10 => {
            for k in 0..STONE_COUNT {
                c.set_u32(STONE + STONE_SIZE * k + stone::STATE, stone::FREE);
            }
            c.set_u32(d + STONES, 12);
            c.set_u32(d + WAIT, 0);
            c.set_u32(d + STATE, 11);
        }
        11 => stones(c, d),
        0x14 => {
            great_one(c, d);
            goes_to(c, 0x15, 0);
        }
        state @ (0x15 | 0x16) => {
            c.set_u32(d + STATE, 0x16);
            debug_assert!(state <= 0x16);
            if 0x27 < count {
                strikes(c, d);
                goes_to(c, 0x17, 0);
            }
        }
        state @ (0x17 | 0x18) => {
            let mut state = state;
            if state == 0x17 && 6 < count {
                flashes(c, [130.0, 125.0, 110.0, 212.0], f32::from_bits(0x3d08_8889));
                state = 0x18;
                c.set_u32(d + STATE, state);
            }
            if 0x23 < count {
                let ends = c.u16(FLASH + flash::ENDS) | 1;
                c.set_u16(FLASH + flash::ENDS, ends);
                flashes(c, [180.0, 120.0, 64.0, 0.0], f32::from_bits(0x3c84_2108));
                c.set_u32(d + STATE, state + 1);
            }
        }
        0x19 if 0x27 < count => {
            c.set_vec(COLOURS + 0x2c, [1.0, 1.0, 1.0, c.f32(COLOURS + 0x38)]);
            c.colour_ramp_end(COLOURS, 0.02, 1.0);
            c.set_u32(d + STATE, OVER);
        }
        OVER if c.u32(d + LIGHT + 0xf8) & PART_OVER != 0 => {
            let flags = c.u32(DRAW + 0x28) | 1;
            c.set_u32(DRAW + 0x28, flags);
            goes_to(c, OVER + 1, 0);
        }
        s if s == OVER + 1 && 2 < count => c.item_remove(task),
        _ => {}
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

fn sound(c: &mut Ctx, n: u32, place: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, place, f.oef2, index);
    c.sound_starts(n);
}

/// The characters, the caster casting, the targets and their middle; the scene to half its red and a third of the rest.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let attacker = c.u32(f.attacker);
    c.characters_init(CHARACTERS, root, 0x10);
    c.chr_init(CASTER, root, attacker, 0);
    let casts = d + CASTS;
    c.task_add(casts, CASTS_JOB, casts);
    c.set_u32(casts + CASTER_IS, CASTER);
    let slot = c.u32(CASTER + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, 0xb2);
    }
    c.set_u32(casts + CASTER_WAITS, 0);
    c.set_u32(d + TARGETS, 0);
    let targets: Vec<u32> = (0..c.u32(f.target_count)).map(|k| u32::from(c.u8(f.targets + k))).collect();
    for k in 0..c.u32(CHARACTERS + 0x4dc) {
        let chr = CHARACTERS + 0x1c + 0x98 * k;
        let slot = c.u32(chr + SLOT);
        if slot != attacker && targets.contains(&slot) {
            let n = c.u32(d + TARGETS);
            if n == 3 {
                // (The file has room for three.)
                c.gap("more than three targets");
                break;
            }
            c.set_u32(d + LIST + 4 * n, chr);
            c.set_u32(d + TARGETS, n + 1);
        }
    }
    let mut middle = middle_of_targets(c);
    middle[1] = c.f32(f.ground);
    c.set_vec(d + MIDDLE, middle);
    c.vec_init(ABOUT, Class::Vec, root, [middle[0], middle[1] - 0.2, middle[2], middle[3]]);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(CASTER, d + ANGLES + node::VALUE);
    shake_init(c, SHAKE, f.roots[1]);
    sound(c, DARK_SOUND, f.parts_place, 2);
    c.colour_init(COLOURS, f.roots[1]);
    c.set_vec(COLOURS + 0x2c, [0.5, 0.35, 0.35, 1.0]);
    c.set_vec(COLOURS + 0x5c, [1.0; 4]);
    c.colour_ramp(COLOURS, 0.03);
}

/// The next stone, 5 to 9 frames after the last, while one of the sixteen is free.
fn stones(c: &mut Ctx, d: u32) {
    let wait = c.u32(d + WAIT) as i32;
    c.set_u32(d + WAIT, wait.wrapping_sub(1) as u32);
    if 0 < wait {
        return;
    }
    let mut all = (0..STONE_COUNT).map(|k| STONE + STONE_SIZE * k);
    let Some(s) = all.find(|&s| c.u32(s + stone::STATE) == stone::FREE) else { return };
    stone_comes(c, s, d);
    let left = c.u32(d + STONES).wrapping_sub(1);
    c.set_u32(d + STONES, left);
    if left == 0 {
        c.set_u32(d + STATE, 0x14);
    } else {
        let wait = random(c) as i32 % 5 + 5;
        c.set_u32(d + WAIT, wait as u32);
    }
}

/// 10007de0: a stone, anywhere within 35 of the middle each way, from high up on a slant to either side.
fn stone_comes(c: &mut Ctx, s: u32, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(s, FALLS_JOB, s);
    c.set_u32(s + stone::LIST, d + LIST);
    let targets = c.u32(d + TARGETS);
    c.set_u32(s + stone::TARGETS, targets);
    let mut at = c.vec(d + MIDDLE);
    at[0] += (random_unit(c) - 1.49) * 70.0;
    at[1] -= 0.2;
    at[2] += (random_unit(c) - 1.49) * 70.0;
    c.vec_init(s + stone::PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    let heading = c.u32(d + ANGLES + 0x20).wrapping_sub(ASIDE);
    let slant = (random(c) & 0x400) + 0x51c;
    c.ivec_init(s + stone::ANGLES, root, [0, heading, slant]);
    let (place, angles) = (s + stone::PLACE, s + stone::ANGLES);
    c.std_mat_init(s + stone::WAY_MAT, root, f.parts_mat, place, angles, f.parts_scale);
    c.vec_init(s + stone::HIGH, Class::Vec, root, [0.0, -200.0, 0.0, 1.0]);
    c.set_f32(s + stone::DOWN_AT, at[1]);
    let size = random_unit(c) - 0.99;
    c.set_f32(s + stone::SIZE, size);
    c.vec_init(s + stone::SCALE, Class::Vec, root, [1.0, 1.0, 1.0, size * 1.5 + 0.5]);
    let (high, way) = (s + stone::HIGH, s + stone::WAY_MAT);
    c.std_mat_init(s + stone::MAT, root, way, high, f.parts_angles, s + stone::SCALE);
    c.set_f32(s + stone::SPEED, (1.0 - size) * 3.0 + 3.0);
    c.part_in(s + stone::PART, s + stone::MAT, 2);
    c.set_u32(s + stone::STATE, stone::FALLS);
}

/// A stone's job (100079b0): down its way faster and faster; there it bursts, the screen shakes and some of the targets
/// stagger; free again once its burst is over.
pub fn job_falls(c: &mut Ctx, task: u32, s: u32) {
    let height = s + stone::HIGH + 0x20;
    if c.u32(s + stone::STATE) == stone::FALLS {
        let speed = c.f32(s + stone::SPEED);
        let y = speed + c.f32(height);
        c.set_f32(height, y);
        c.set_f32(s + stone::SPEED, speed + 0.2);
        if 0.0 <= y {
            bursts(c, s, height);
            c.set_u32(s + stone::STATE, stone::DOWN);
        }
    }
    if c.u32(s + stone::STATE) == stone::DOWN && c.u32(s + stone::PART + PART_FLAGS) & PART_OVER != 0 {
        use stone::{ANGLES, HIGH, MAT, PLACE, SCALE, WAY_MAT};
        for n in [HIGH, PLACE, ANGLES, SCALE, MAT, WAY_MAT] {
            c.unlink(s + n);
        }
        c.set_u32(s + stone::STATE, stone::FREE);
        c.item_remove(task);
    }
    let frames = c.u32(s + stone::FRAMES).wrapping_add(1);
    c.set_u32(s + stone::FRAMES, frames);
}

fn bursts(c: &mut Ctx, s: u32, height: u32) {
    c.set_u32(s + stone::ANGLES + 0x24, 0);
    c.set_f32(height, 0.1);
    let part = s + stone::PART;
    if c.u32(part + PART_FLAGS) & PART_OVER == 0 {
        c.part_free(part);
    }
    c.part_in(part, s + stone::MAT, 3);
    let size = c.f32(s + stone::SIZE);
    let hard = [1.0, size * 4.0 + 2.0 - 1.0, 0.2, size * 8.0 + 4.0 - 0.2];
    shakes_by(c, SHAKE, hard, 30.0, false);
    let who = random(c);
    let list = c.u32(s + stone::LIST);
    for k in 0..c.u32(s + stone::TARGETS) {
        if who >> (k & 0x1f) & 1 == 0 {
            continue;
        }
        let how = STAGGERS[(random(c) & 1) as usize];
        let slot = c.u32(c.u32(list + 4 * k) + SLOT) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.damage_motion(slot, how, 1);
        }
    }
}

/// The great one on its way.
fn great_one(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let heading = c.u32(d + ANGLES + 0x20).wrapping_sub(ASIDE);
    c.ivec_init(WAY, root, [0, heading, SLANT]);
    c.std_mat_init(WAY_MAT, root, f.parts_mat, ABOUT, WAY, f.parts_scale);
    let [scale, matrix, part] = GREAT;
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 1.25]);
    c.std_mat_init(matrix, root, WAY_MAT, f.parts_place, f.parts_angles, scale);
    c.part_in(part, matrix, 0);
}

/// It is there: everyone struck and thrown down, the ground about them, the light, the sounds, the shake and the first flash.
fn strikes(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    for k in 0..c.u32(CHARACTERS + 0x4dc) {
        c.draw_apart(CHARACTERS + 0x1c + 0x98 * k);
    }
    c.draw_apart(CASTER);
    c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
    c.set_u32(DRAW + 0x1c, CASTER);
    c.set_u32(DRAW + 0x20, CHARACTERS);
    c.set_u32(DRAW + 0x24, u32::from(APART));
    c.set_u32(DRAW + 0x28, 0);
    let attacker = c.u32(f.attacker) as u8;
    for k in 0..c.u32(d + TARGETS) {
        let chr = c.u32(d + LIST + 4 * k);
        let slot = c.u32(chr + SLOT) as u8;
        let mut aeon = false;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, i32::from(slot), 2);
            aeon = api.aeon(slot);
        }
        let (falls, lies, gets_up) = if aeon { (0x18, 0x19, 4) } else { (0x48, 0x49, 5) };
        motion_then(c, chr, falls, lies);
        c.set_u32(chr + 0x6c, gets_up);
    }
    shakes_by(c, SHAKE, [2.0, 8.0, 5.0, 15.0], 28.0, true);
    let [scale, matrix] = HIT;
    c.vec_init(scale, Class::Vec, root, [1.0; 4]);
    c.std_mat_init(matrix, root, f.parts_mat, ABOUT, d + ANGLES, scale);
    c.lit_part_init(d + LIGHT, f.roots[1], matrix, c.eg.group, 1, COLOURS);
    ground_seen(c, d + GROUND, ABOUT, d + ANGLES, 8.0);
    for (n, index) in [(HIT_SOUND, 1), (d + ROAR, 3)] {
        c.se_init(n, root, matrix, f.parts_place, f.oef2, index);
        c.sound_starts(n);
    }
    log::trace!("Ego effect 203: its textures 0x11 and 0x12 (7e4830) are the renderer's");
    flash_init(c, FLASH);
    c.set_vec(FLASH + flash::NOW, [0.0, 0.0, 0.0, 128.0]);
    flashes(c, [140.0, 120.0, 165.0, 128.0], 0.125);
}

/// 10007610: the flash goes to `to` once more, by `step` of its way a frame.
fn flashes(c: &mut Ctx, to: [f32; 4], step: f32) {
    let now = c.vec(FLASH + flash::NOW);
    c.set_vec(FLASH + flash::TO, to);
    c.set_vec(FLASH + flash::WAY, std::array::from_fn(|k| to[k] - now[k]));
    c.set_u32(FLASH + flash::COUNT, 1);
    c.set_f32(FLASH + flash::STEP, step);
    c.set_f32(FLASH + flash::ALONG, 0.0);
}

/// The caster's job (100078c0): its casting over, the motion it ends with.
pub fn job_casts(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + CASTER_WAITS) != 0 {
        return;
    }
    let slot = c.u32(c.u32(d + CASTER_IS) + SLOT) as u8;
    let Some(api) = c.h.api.as_deref_mut() else { return };
    if api.motion_check(slot) != 0 {
        api.effect_motion(slot, 0xb3);
        api.end_motion(slot, 6);
        c.item_remove(task);
    }
}
