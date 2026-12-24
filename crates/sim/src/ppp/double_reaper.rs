//! 0273 Double Reaper: one of the pair spins the party up into the air, the other cuts them there.
//!
//! Decompile: work/decomp/magic0273.

use super::ego::{Class, Ctx, add4, heading_of, node, sub4};
use super::ego_files::random_unit;
use super::ego_foes::{APART, ground_seen};

pub const TASK: u32 = 0x1034_3a20;
pub const JOB: u32 = 0x1000_81e0;
const CUTS: u32 = 0x1034_4c60;
pub const CUTS_JOB: u32 = 0x1000_7a60;
/// A task for each target, in the first's memory: when it lands again.
const LANDS: u32 = 0x34;
const LANDS_SIZE: u32 = 0x9c;
pub const LANDS_JOB: u32 = 0x1000_7920;

/// A task's state and the frames it counts; how many targets there are, their characters (the list of them).
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;
const TARGETS: u32 = 0x30;
const LIST: u32 = 0x34;
const OVER: u32 = 10000;
/// The first task's: the targets' characters; what is seen of the map.
const HIT: u32 = 0x208;
const GROUND: u32 = 0x248;

/// The battle's characters, drawn apart; the pair (slots 0x15 and 0x14).
const CHARACTERS: u32 = 0x1034_34a0;
const DRAW: u32 = 0x1034_3460;
const SPINNER: u32 = 0x1034_40e0;
const CUTTER: u32 = 0x1034_4178;
/// The frame's blur (see [`blur_run`]).
const BLUR: u32 = 0x1034_43a0;
const SHAKE: u32 = 0x1034_4c20;
/// The middle of the targets on the ground; as the spinner faces.
const MIDDLE: u32 = 0x1034_31c4;
const ANGLES: u32 = 0x1034_3360;
/// The spinner sets off: place; scale, matrix, part; its sound.
const OFF_PLACE: u32 = 0x1034_3198;
const OFF: [u32; 3] = [0x1034_316c, 0x1034_458c, 0x100c_2af0];
const OFF_SOUND: u32 = 0x1034_4400;
/// The spin: scale, matrix, part.
const SPIN: [u32; 3] = [0x1034_3140, 0x1034_4440, 0x100c_29f0];
/// The cut: place, angles; scale, matrix, part.
const CUT_PLACE: u32 = 0x1034_31f0;
const CUT_ANGLES: u32 = 0x1034_338c;
const CUT: [u32; 3] = [0x1034_321c, 0x1034_46d8, 0x100c_2bf0];
/// Each target's: angles, place, scale (0x2c each), matrix, part.
const EACH: [u32; 5] = [0x1034_33b8, 0x1034_3248, 0x1034_32cc, 0x1034_4824, 0x100c_2cf0];

/// A character's: its slot and body, its flags; where it goes from and to, for how long; its rise.
const SLOT: u32 = 0x50;
const HANDLE: u32 = 0x54;
const MOTION: u32 = 0x60;
const FLAGS: u32 = 0x90;

/// 0273's job (100081e0): the spinner's.
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    // A state that says so goes on into the next in the same frame.
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                begins(c, d);
                10
            }
            10 => {
                motion(c, SPINNER, 0xb8);
                faces(c, SPINNER, MIDDLE + node::VALUE);
                c.task_add(CUTS, CUTS_JOB, CUTS);
                let targets = c.u32(d + TARGETS);
                c.set_u32(CUTS + TARGETS, targets);
                c.set_u32(CUTS + LIST, d + HIT);
                c.set_u32(CUTS + STATE, 0);
                11
            }
            11 if done(c, SPINNER) => {
                let middle = c.vec(MIDDLE + node::VALUE);
                goes(c, SPINNER, 0xb9, middle, 20.0);
                on_its_ground(c, SPINNER, OFF_PLACE);
                c.foe_part(OFF, OFF_PLACE, ANGLES, 1.0, 0);
                sound(c, OFF_SOUND, MIDDLE, 0);
                12
            }
            12 if done(c, SPINNER) => {
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                motion(c, SPINNER, 0xba);
                for (at, v) in [(0x1c, 10.0), (0x20, 10.0), (0x2c, 1.0)] {
                    c.set_f32(BLUR + at, v);
                }
                for (at, frames) in blur::PHASES.into_iter().zip([10, 40, 10]) {
                    c.set_u16(BLUR + at, frames);
                }
                c.set_u8(BLUR + 0x2a, 0x40);
                let flags = c.u8(BLUR + blur::FLAGS) | 3;
                c.set_u8(BLUR + blur::FLAGS, flags);
                c.set_u32(d + COUNT, 0);
                0x15
            }
            0x15 if 4 < c.u32(d + COUNT) as i32 => {
                spins(c, d);
                0x16
            }
            0x16 => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                goes_home(c, SPINNER, 0xbb);
                0x1f
            }
            0x1f if done(c, SPINNER) => {
                motion(c, SPINNER, 0xbc);
                0x20
            }
            0x20 if done(c, SPINNER) => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.unlink(SPINNER);
                c.chr_end(SPINNER);
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    counted(c, d);
}

/// The other's job (10007a60).
pub fn job_cuts(c: &mut Ctx, task: u32, d: u32) {
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                let root = c.eg.layout.file.roots[0];
                c.chr_init(CUTTER, root, 0x14, 0);
                c.set_u32(d + COUNT, 0);
                0x3c
            }
            0x3c if 0x1d < c.u32(d + COUNT) as i32 => 0x3d,
            0x3d => {
                motion(c, CUTTER, 0x68);
                faces(c, CUTTER, MIDDLE + node::VALUE);
                0x3e
            }
            0x3e if done(c, CUTTER) => {
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                let middle = c.vec(MIDDLE + node::VALUE);
                goes(c, CUTTER, 0xb0, middle, 50.0);
                11
            }
            11 if done(c, CUTTER) => {
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                motion(c, CUTTER, 0xb1);
                c.set_u32(d + COUNT, 0);
                0x15
            }
            0x15 if 4 < c.u32(d + COUNT) as i32 => {
                cuts(c, d);
                0x16
            }
            0x16 if done(c, CUTTER) => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                goes_home(c, CUTTER, 0xb2);
                0x1f
            }
            0x1f if done(c, CUTTER) => {
                motion(c, CUTTER, 0xb3);
                0x20
            }
            0x20 if done(c, CUTTER) => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                let flags = c.u32(DRAW + 0x24) | 1;
                c.set_u32(DRAW + 0x24, flags);
                c.unlink(CUTTER);
                c.chr_end(CUTTER);
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    counted(c, d);
}

/// A target's job (10007920): the sound of its landing where it lands, as loud as its share of them.
pub fn job_lands(c: &mut Ctx, task: u32, d: u32) {
    const PLACE: u32 = 0x70;
    const SOUND: u32 = 0x38;
    let chr = c.u32(d + LIST);
    if c.u32(d + STATE) == 0 && c.u16(chr + FLAGS) & 0x400 != 0 {
        let at = c.on_ground(c.u32(chr + HANDLE));
        let root = c.eg.layout.file.roots[0];
        c.node_init(d + PLACE, Class::Vec, root);
        for (k, v) in at.into_iter().enumerate().take(3) {
            c.set_f32(d + PLACE + node::VALUE + 4 * k as u32, v);
        }
        sound(c, d + SOUND, d + PLACE, 1);
        let volume = c.u32(d + SOUND + 0x28) as i32 / c.u32(d + TARGETS) as i32;
        c.set_u32(d + SOUND + 0x28, volume as u32);
        c.item_remove(task);
    }
    counted(c, d);
}

fn counted(c: &mut Ctx, d: u32) {
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

/// The characters drawn apart, the targets among them, the pair's first, the shake and the blur (still); where it is.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.characters_init(CHARACTERS, root, 0x10);
    let attacker = c.u32(f.attacker) as u8;
    let (list, count) = c.target_list(attacker);
    let mut hit = 0;
    for k in 0..c.u32(CHARACTERS + 0x4dc) {
        let chr = CHARACTERS + 0x1c + 0x98 * k;
        c.draw_apart(chr);
        // (The file looks at the list's entry with the character's own number alone.)
        if count != 0 && c.u32(chr + SLOT) == u32::from(c.u8(list + k)) {
            c.set_u32(d + HIT + 4 * hit, chr);
            hit += 1;
        }
    }
    c.set_u32(d + TARGETS, hit);
    c.chr_init(SPINNER, root, 0x15, 0);
    c.node_init(SHAKE, Class::Shake, root);
    c.set_u8(SHAKE + 0x30, 0);
    c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
    c.set_u32(DRAW + 0x1c, CHARACTERS);
    c.set_u32(DRAW + 0x20, u32::from(APART));
    c.set_u32(DRAW + 0x24, 0);
    c.node_init(BLUR, Class::EgdBlur, f.roots[1]);
    let mut middle = middle_of_targets(c);
    middle[1] = c.f32(f.ground);
    c.vec_init(MIDDLE, Class::Vec, root, middle);
    c.node_init(ANGLES, Class::IVec, root);
    c.facing_angles(SPINNER, ANGLES + node::VALUE);
    ground_seen(c, d + GROUND, MIDDLE, ANGLES);
}

/// 100071c0: the middle of the targets the command chose (0xab0), about the parts' place.
fn middle_of_targets(c: &Ctx) -> [f32; 4] {
    let f = c.eg.layout.file;
    let about = c.vec(f.parts_place + node::VALUE);
    let Some(api) = c.h.api.as_deref() else { return about };
    let (mut sum, mut chosen) = ([0.0; 4], 0);
    for k in 0..c.u32(f.target_count) {
        let slot = c.u8(f.targets + k);
        if api.chosen(slot) {
            sum = add4(sub4(api.home_place(slot), about), sum);
            chosen += 1;
        }
    }
    let part = 1.0 / chosen as f32;
    let at: [f32; 4] = std::array::from_fn(|k| about[k] + part * sum[k]);
    [at[0], at[1], at[2], 1.0]
}

/// The party thrown up; the screen shakes.
fn spins(c: &mut Ctx, d: u32) {
    c.foe_part(SPIN, MIDDLE, ANGLES, 0.08, 1);
    let targets = c.u32(d + TARGETS);
    for k in 0..targets {
        let chr = c.u32(d + HIT + 4 * k);
        thrown(c, chr);
        let task = d + LANDS + LANDS_SIZE * k;
        c.task_add(task, LANDS_JOB, task);
        c.set_u32(task + LIST, chr);
        c.set_u32(task + TARGETS, targets);
        c.set_u32(task + STATE, 0);
    }
    for (at, v) in [(0x1c, 0.0), (0x20, 1.0), (0x24, 0.3), (0x28, 9.7), (0x2c, 20.0)] {
        c.set_f32(SHAKE + at, v);
    }
    let flags = c.u8(SHAKE + 0x30) | 3;
    c.set_u8(SHAKE + 0x30, flags);
}

/// 10007390 and 10002a30: a character falls about (motion 0x48, then 0x49 over and over) and is thrown up, to land once.
fn thrown(c: &mut Ctx, chr: u32) {
    let actor = c.u16(chr + FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    let Some(api) = c.h.api.as_deref_mut() else { return };
    let mut gravity = 0;
    if actor {
        api.chr_set_motion(handle, 0x48);
    } else {
        api.effect_motion(slot, 0x48);
        gravity = api.set_gravity(slot, 0);
    }
    c.set_u32(chr + MOTION, 0x49);
    let mut flags = c.u16(chr + FLAGS) | 0x120;
    if actor {
        flags |= 0x200;
    } else {
        for (at, v) in [(0x78, 20.0), (0x7c, 0.065), (0x80, 20.0), (0x84, 0.4), (0x88, 0.25)] {
            c.set_f32(chr + at, v);
        }
        c.set_u16(chr + 0x92, 1);
        c.set_u32(chr + 0x64, gravity as u32);
        flags |= 0x40;
    }
    c.set_u16(chr + FLAGS, flags & !0x400);
}

/// The cut across the place it stands at, and one through every target.
fn cuts(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    on_its_ground(c, CUTTER, CUT_PLACE);
    c.node_init(CUT_ANGLES, Class::IVec, root);
    c.facing_angles(CUTTER, CUT_ANGLES + node::VALUE);
    let y = c.u32(CUT_ANGLES + 0x20).wrapping_add(0x8000);
    c.set_u32(CUT_ANGLES + 0x20, y);
    c.foe_part(CUT, CUT_PLACE, CUT_ANGLES, 2.0, 3);
    let (targets, list) = (c.u32(d + TARGETS), c.u32(d + LIST));
    for k in 0..targets {
        let chr = c.u32(list + 4 * k);
        let [angles, place, scale, matrix, part] = EACH;
        let (angles, place, scale) = (angles + 0x2c * k, place + 0x2c * k, scale + 0x2c * k);
        c.node_init(angles, Class::IVec, root);
        c.toward_angles(chr, angles + node::VALUE, CUT_PLACE + node::VALUE);
        c.node_init(place, Class::Vec, root);
        if c.u16(chr + FLAGS) & 1 == 0 {
            let mut at = c.centre_place(c.u32(chr + SLOT) as u8, 0.5);
            at[1] += 10.0;
            c.set_vec(place + node::VALUE, at);
        }
        c.foe_part([scale, matrix + 0x14c * k, part + 0x100 * k], place, angles, 1.5, 2);
    }
    let attacker = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, -5, 2);
    }
    for k in 0..targets {
        let chr = c.u32(list + 4 * k);
        let flags = c.u16(chr + FLAGS) & !0x100;
        c.set_u16(chr + FLAGS, flags);
        let slot = c.u32(chr + SLOT) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.damage_motion(slot, 0xf, 1);
        }
    }
}

/// 10003310: a character's motion is over.
fn done(c: &Ctx, chr: u32) -> bool {
    let actor = c.u16(chr + FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    c.h.api.as_deref().is_none_or(|a| if actor { a.wait_motion(handle) } else { a.motion_check(slot) } != 0)
}

/// 10007320: a character plays its motion `n`, its end watched for.
fn motion(c: &mut Ctx, chr: u32, n: u32) {
    if c.u16(chr + FLAGS) & 1 != 0 {
        return c.chr_motion(chr, n);
    }
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, n);
    }
    c.set_u32(chr + MOTION, n);
    let flags = c.u16(chr + FLAGS) | 0x100;
    c.set_u16(chr + FLAGS, flags);
}

/// 10007430: a slot's character turned to the place at `to`.
fn faces(c: &mut Ctx, chr: u32, to: u32) {
    if c.u16(chr + FLAGS) & 1 != 0 {
        return;
    }
    let (slot, handle, to) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE), c.vec(to));
    if let Some(api) = c.h.api.as_deref_mut() {
        let heading = heading_of(sub4(api.home_place_now(slot), to));
        if handle != 0 {
            api.set_chr_facing(handle, heading);
        }
    }
}

/// 10002b70: a slot's character plays its motion `n` and goes to `to` while it does, `short` of it.
fn goes(c: &mut Ctx, chr: u32, n: u32, to: [f32; 4], short: f32) {
    if c.u16(chr + FLAGS) & 1 != 0 {
        return;
    }
    let slot = c.u32(chr + SLOT) as u8;
    let Some(api) = c.h.api.as_deref_mut() else { return };
    let frames = api.effect_motion(slot, n);
    let from = api.home_place_now(slot);
    c.set_u32(chr + 0x5c, frames as u32);
    c.set_f32(chr + 0x70, frames as f32);
    c.set_vec(chr + 0x1c, from);
    let d = sub4(to, from);
    let long = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
    let part = (long - short) / long;
    c.set_vec(chr + 0x2c, add4(from, d.map(|v| v * part)));
    let flags = c.u16(chr + FLAGS) & !8 | 4;
    c.set_u16(chr + FLAGS, flags);
}

/// It goes back to its place in the battle.
fn goes_home(c: &mut Ctx, chr: u32, n: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    let home = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
    goes(c, chr, n, home, 0.0);
}

/// A place node a little over the ground a character stands on.
fn on_its_ground(c: &mut Ctx, chr: u32, place: u32) {
    let at = c.on_ground(c.u32(chr + HANDLE));
    let root = c.eg.layout.file.roots[0];
    c.vec_init(place, Class::Vec, root, [at[0], at[1] - 0.1, at[2], 1.0]);
}

/// 10007730: sound `index` of the file's at a place, begun.
fn sound(c: &mut Ctx, n: u32, place: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, place, f.oef2, index);
    c.sound_starts(n);
}

mod blur {
    /// The frames it comes, stays and goes for.
    pub const PHASES: [u32; 3] = [0x26, 0x24, 0x28];
    /// Bit 0 while it is on, bit 1: it takes itself out of its list once over.
    pub const FLAGS: u32 = 0x2b;
}

/// EgdBlur's run in this file (100012c0), its children run: its frames counted. (What it draws, GS packets by its strength, goes
/// to op_ot_add (0x914), empty in the remaster; but the effect is over only once it is out of its list.)
pub fn blur_run(c: &mut Ctx, n: u32) {
    let flags = c.u8(n + blur::FLAGS);
    if flags & 1 == 0 {
        return;
    }
    for at in blur::PHASES {
        let left = c.u16(n + at);
        if left != 0 {
            return c.set_u16(n + at, left - 1);
        }
    }
    c.set_u8(n + blur::FLAGS, flags & !1);
    if flags & 2 != 0 {
        c.unlink(n);
    }
}

/// EgoShake's run (10004d40), its children run: the screen shaken each frame, across by up to its first two values and down by up
/// to the other two, until its frames are over; then still.
pub fn shake_run(c: &mut Ctx, n: u32) {
    let flags = c.u8(n + 0x30);
    if flags & 1 == 0 {
        return;
    }
    let left = c.f32(n + 0x2c);
    c.set_f32(n + 0x2c, left - 1.0);
    let by = if left == 0.0 {
        c.set_u8(n + 0x30, flags & !1);
        if flags & 2 == 0 {
            return;
        }
        c.unlink(n);
        [0.0; 2]
    } else {
        let k = random_unit(c) - 0.99;
        [0x1c, 0x24].map(|at| {
            let side = 1 - (super::ego_events::random(c) & 2) as i32;
            (c.f32(n + at + 4) * k + c.f32(n + at)) * side as f32
        })
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(by[0].to_bits(), by[1].to_bits());
    }
}
