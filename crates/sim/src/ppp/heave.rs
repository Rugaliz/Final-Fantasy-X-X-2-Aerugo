//! 0201 Heave and Pop Fly: the foe goes up to its target and throws it into the air, turning over and over; it falls where it
//! stood. One that keeps its place is only struck.
//!
//! Decompile: work/decomp/magic0201.

use super::ego::{Class, Ctx, mat, node};
use super::ego_foes::{APART, ground_seen};
use super::ego_walk::*;

pub const TASK: u32 = 0x1033_9080;
pub const JOB: u32 = 0x1000_7d90;
const STATE: u32 = 0x18;
const TARGET: u32 = 0x1c;
const COUNT: u32 = 0x30;
/// The angles the foe faced; what is seen of the map (0x4c, 0xd0 on: four bytes further than in 0272's).
const ANGLES: u32 = 0x34;
const GROUND: u32 = 0x60 + 4;
const OVER: u32 = 10000;

/// The thrown target's task.
const FLIES: u32 = 0x1033_a140;
pub const FLIES_JOB: u32 = 0x1000_70d0;
/// Its: speed, how high it has landed again, what its first rise slows by and is left of, where it stood; its frames; its sound.
const SPEED: u32 = 0x28;
const LANDS_AT: u32 = 0x2c;
const SLOWS: u32 = 0x30;
const RISE: u32 = 0x34;
const STOOD: u32 = 0x38;
const FRAMES: u32 = 0x44;
const LANDED_SOUND: u32 = 0x4c;

const CHARACTERS: u32 = 0x1033_8b00;
const DRAW: u32 = 0x1033_8ac0;
const FOE: u32 = 0x1033_9580;
const SHAKE: u32 = 0x1033_a100;
/// The target's ground: place, scale, matrix; the part and the sound of its landing there.
const LANDING: [u32; 3] = [0x1033_890c, 0x1033_8938, 0x1033_9f9c];
const LANDING_PART: u32 = 0x100b_8430;
const LANDING_SOUND: u32 = 0x1033_98d8;
/// Where the foe goes.
const TO: u32 = 0x1033_88e0;
/// The grip: angles, place; scale, matrix, part; sound.
const GRIP_ANGLES: u32 = 0x1033_8a5c;
const GRIP_PLACE: u32 = 0x1033_88b4;
const GRIP: [u32; 3] = [0x1033_8888, 0x1033_9e50, 0x100b_8330];
const GRIP_SOUND: u32 = 0x1033_98a0;
/// The throw: angles, place; scale, matrix, part.
const THROW_ANGLES: u32 = 0x1033_8a04;
const THROW_PLACE: u32 = 0x1033_8830;
const THROW: [u32; 3] = [0x1033_885c, 0x1033_9d04, 0x100b_8230];
/// The target in the air: its place, angles, scale and matrix; how it turns and the matrix that holds it.
const FLIGHT: [u32; 4] = [0x1033_87ac, 0x1033_89ac, 0x1033_87d8, 0x1033_9bb8];
const SPIN: u32 = 0x1033_89d8;
const HELD: u32 = 0x1033_9a6c;
/// What trails it as it falls: scale, angles, matrix, part.
const TRAIL: [u32; 4] = [0x1033_8780, 0x1033_8980, 0x1033_9920, 0x100b_8530];

/// 0201's job (10007d90): the foe's.
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    // A state that says so goes on into the next in the same frame.
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                if !begins(c, d) {
                    return;
                }
                10
            }
            10 => {
                let slot = c.u32(c.u32(d + TARGET) + SLOT) as u8;
                let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
                c.vec_init(TO, Class::Vec, c.eg.layout.file.roots[0], [at[0], at[1] - 0.1, at[2], at[3]]);
                faces(c, FOE, TO + node::VALUE);
                11
            }
            11 => {
                let to = c.vec(TO + node::VALUE);
                goes_after(c, FOE, 0xba, to, 44.0, 11);
                0x32
            }
            0x32 if done(c, FOE) => {
                motion(c, FOE, 0xbb);
                c.set_u32(d + COUNT, 0);
                0x33
            }
            0x33 if 1 < c.u32(d + COUNT) as i32 => {
                grips(c, d);
                0x14
            }
            0x14 => 0x15,
            0x15 if 0x10 < c.u32(d + COUNT) as i32 => {
                throws(c, d);
                0x16
            }
            0x16 if done(c, FOE) => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                goes_home(c, FOE, 0xbc);
                0x1f
            }
            0x1f if done(c, FOE) => {
                motion(c, FOE, 0xbd);
                0x20
            }
            0x20 if done(c, FOE) => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.unlink(FOE);
                c.chr_end(FOE);
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

/// The battle's characters, the target among them, the foe's own; the target's ground; the shake (still).
fn begins(c: &mut Ctx, d: u32) -> bool {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.characters_init(CHARACTERS, root, 0x10);
    let slot = u32::from(c.u8(f.targets));
    let mut characters = (0..c.u32(CHARACTERS + 0x4dc)).map(|k| CHARACTERS + 0x1c + 0x98 * k);
    let Some(target) = characters.find(|&n| c.u32(n + SLOT) == slot) else {
        c.gap("its first target is none of the battle's characters");
        return false;
    };
    c.set_u32(d + TARGET, target);
    let attacker = c.u32(f.attacker);
    c.chr_init(FOE, root, attacker, 0);
    let [place, scale, matrix] = LANDING;
    let at = c.on_ground(c.u32(target + HANDLE));
    c.vec_init(place, Class::Vec, root, at);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(FOE, d + ANGLES + node::VALUE);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 1.4]);
    c.std_mat_init(matrix, root, f.parts_mat, place, d + ANGLES, scale);
    c.set_u8(matrix + mat::ORDER, 1);
    ground_seen(c, d + GROUND, place, d + ANGLES, f32::from_bits(0x409c_cccd));
    shake_init(c, SHAKE, f.roots[1]);
    true
}

/// The foe has its target: a part about it, its motion 0x38.
fn grips(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let target = c.u32(d + TARGET);
    c.node_init(GRIP_ANGLES, Class::IVec, root);
    c.facing_angles(FOE, GRIP_ANGLES + node::VALUE);
    let at = c.centre_place(c.u32(target + SLOT) as u8, 0.5);
    c.vec_init(GRIP_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.foe_part(GRIP, GRIP_PLACE, GRIP_ANGLES, 2.2, 1);
    c.se_init(GRIP_SOUND, root, f.parts_mat, GRIP_PLACE, f.oef2, 0);
    c.sound_starts(GRIP_SOUND);
    motion(c, target, 0x38);
}

/// The target thrown up; one that keeps its place struck there and then.
fn throws(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let target = c.u32(d + TARGET);
    let slot = c.u32(target + SLOT) as u8;
    if c.h.api.as_deref().is_some_and(|a| a.fixed_body(slot)) {
        c.all_hits_land();
        c.unlink(SHAKE);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.screen_offset(0, 0);
        }
        return;
    }
    on_its_ground(c, target, THROW_PLACE);
    c.node_init(THROW_ANGLES, Class::IVec, f.roots[0]);
    c.facing_angles(FOE, THROW_ANGLES + node::VALUE);
    c.foe_part(THROW, THROW_PLACE, THROW_ANGLES, 3.0, 2);
    shakes(c, SHAKE, 10.0, false);
    flight_begins(c, target);
    let first = c.u8(f.targets);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.body_hits(first, 0);
    }
}

/// 100076e0: the characters drawn apart, the target held by a matrix that rises, turns and falls.
fn flight_begins(c: &mut Ctx, target: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(FLIES, FLIES_JOB, FLIES);
    c.set_u32(FLIES + TARGET, target);
    let actor = c.u16(target + FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(target + SLOT) as u8, c.u32(target + HANDLE));
    if let Some(api) = c.h.api.as_deref_mut() {
        if actor {
            api.chr_set_motion(handle, 0x10);
        } else {
            api.effect_motion(slot, 0x10);
        }
    }
    let flags = c.u16(target + FLAGS) | 0x120 | if actor { 0x200 } else { 0 };
    c.set_u16(target + FLAGS, flags);
    c.set_u32(target + MOTION, 0x10);
    for k in 0..c.u32(CHARACTERS + 0x4dc) {
        c.draw_apart(CHARACTERS + 0x1c + 0x98 * k);
    }
    c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
    c.set_u32(DRAW + 0x1c, CHARACTERS);
    c.set_u32(DRAW + 0x20, u32::from(APART));
    c.set_u32(DRAW + 0x24, 0);
    let [place, angles, scale, matrix] = FLIGHT;
    let api = c.h.api.as_deref();
    let at = api.map_or([0.0; 3], |a| a.chr_position(handle));
    let size =
        api.map_or([0.0; 3], |a| if actor { a.body_scale(handle) } else { a.chr_scale(handle, slot, true) });
    let model = api.map_or(0.0, |a| a.data_scale(handle));
    let up = api.map_or(0.0, |a| a.home_height(slot));
    let tall = api.map_or(0.0, |a| a.chr_height(slot));
    c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.node_init(angles, Class::IVec, root);
    c.facing_angles(target, angles + node::VALUE);
    c.vec_init(scale, Class::Vec, root, [size[0], size[1], size[2], model * 0.001]);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    c.ivec_init(SPIN, root, [0; 3]);
    c.std_mat_init(HELD, root, matrix, f.parts_place, SPIN, f.parts_scale);
    c.set_u8(HELD + mat::ORDER, 4);
    c.chr_hold_by(target, HELD);
    c.set_f32(FLIES + STOOD, at[1]);
    c.set_f32(FLIES + LANDS_AT, at[1] - up - tall * 0.2);
    c.set_f32(FLIES + SPEED, 25.0);
    c.set_f32(FLIES + SLOWS, 0.05);
    c.set_f32(FLIES + RISE, 1.0);
    c.set_u32(FLIES + STATE, 0);
    c.set_f32(place + 0x20, at[1] - 25.0);
}

/// The thrown target's job (100070d0).
pub fn job_flies(c: &mut Ctx, task: u32, d: u32) {
    let height = FLIGHT[0] + 0x20;
    let (over, round) = (SPIN + 0x1c, SPIN + 0x20);
    let state = c.u32(d + STATE);
    let frames = c.u32(d + FRAMES) as i32;
    let turns = |c: &mut Ctx| {
        let v = c.u32(round).wrapping_add(0x2000);
        c.set_u32(round, v);
    };
    match state {
        0 => {
            let left = c.f32(d + RISE) - c.f32(d + SLOWS);
            c.set_f32(d + RISE, left);
            turns(c);
            c.set_u32(over, ((1.0 - left) * -32768.0) as i32 as u32);
            let y = c.f32(height) - left * c.f32(d + SPEED);
            c.set_f32(height, y);
            if left < 0.0 {
                c.set_u32(over, 0xffff_8000);
                c.set_u32(d + STATE, 1);
                c.set_u32(d + FRAMES, 1);
                c.set_f32(d + SPEED, 0.0);
                return;
            }
        }
        1 | 2 => {
            if state == 1 && 9 < frames {
                let f = c.eg.layout.file;
                let [scale, angles, matrix, part] = TRAIL;
                c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
                c.ivec_init(angles, f.roots[0], [0; 3]);
                c.std_mat_init(matrix, f.roots[0], f.parts_mat, FLIGHT[0], angles, scale);
                c.part_in(part, matrix, 3);
                c.set_u32(d + STATE, 2);
            }
            let speed = c.f32(d + SPEED);
            let y = c.f32(height) - speed;
            c.set_f32(height, y);
            c.set_f32(d + SPEED, speed - 0.4);
            turns(c);
            if c.f32(d + LANDS_AT) <= y {
                lands(c, d);
                c.set_u32(d + FRAMES, 0);
                c.set_u32(d + STATE, OVER);
            }
        }
        OVER if 0x27 < frames => {
            c.set_ints(SPIN + node::VALUE, [0, 0, 0, c.u32(SPIN + 0x28)]);
            let stood = c.f32(d + STOOD);
            c.set_f32(height, stood);
            let slot = c.u32(c.u32(d + TARGET) + SLOT) as u8;
            let attacker = c.u32(c.eg.layout.file.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_speed(slot, 0x100);
                api.effect_motion(slot, 0x38);
                api.set_damage_all(attacker, i32::from(slot), 2);
            }
            c.set_u32(d + STATE, OVER + 1);
            c.set_u32(d + FRAMES, 0);
        }
        s if s == OVER + 1 && 0x17 < frames => {
            let flags = c.u32(DRAW + 0x24) | 1;
            c.set_u32(DRAW + 0x24, flags);
            c.item_remove(task);
        }
        _ => {}
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
}

/// It lands on its head: the part and the sounds there, itself still, the screen shaken.
fn lands(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    c.part_in(LANDING_PART, LANDING[2], 0);
    let slot = c.u32(c.u32(d + TARGET) + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_speed(slot, 0);
    }
    shakes(c, SHAKE, 20.0, true);
    for (n, index) in [(LANDING_SOUND, 1), (d + LANDED_SOUND, 2)] {
        c.se_init(n, f.roots[0], LANDING[2], f.parts_place, f.oef2, index);
        c.sound_starts(n);
    }
}
