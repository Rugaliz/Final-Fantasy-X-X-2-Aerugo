//! What the foes' Ego files have their characters do by themselves (their functions beside the toolkit's classes: the numbers are
//! 0273's), and the screen's shake.

use super::ego::{Class, Ctx, add4, heading_of, mat, node, sub4};
use super::ego_events::random;
use super::ego_files::random_unit;
use super::rcef::{cross, vu0_normalize};
use super::relocate;
use crate::chr::elements::IDENTITY;

/// A character's: its slot and body, the motion it was given, its flags.
pub const SLOT: u32 = 0x50;
pub const HANDLE: u32 = 0x54;
pub const MOTION: u32 = 0x60;
pub const FLAGS: u32 = 0x90;
/// A part's flags: its colour on its way (1), its end (4).
const PART_FLAGS: u32 = 0xe8;
/// A shake's flags: on; out of its list once over.
const SHAKE_FLAGS: u32 = 0x30;

/// 10003310: a character's motion is over.
pub fn done(c: &Ctx, chr: u32) -> bool {
    let actor = c.u16(chr + FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    c.h.api.as_deref().is_none_or(|a| if actor { a.wait_motion(handle) } else { a.motion_check(slot) } != 0)
}

/// 10007320: a character plays its motion `n`, its end watched for.
pub fn motion(c: &mut Ctx, chr: u32, n: u32) {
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

/// 100073c0 in 0203: a character plays its motion `n`, then `then` over and over.
pub fn motion_then(c: &mut Ctx, chr: u32, n: u32, then: u32) {
    let actor = c.u16(chr + FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    if let Some(api) = c.h.api.as_deref_mut() {
        if actor {
            api.chr_set_motion(handle, n);
        } else {
            api.effect_motion(slot, n);
        }
    }
    c.set_u32(chr + MOTION, then);
    let flags = c.u16(chr + FLAGS) | 0x120 | if actor { 0x200 } else { 0 };
    c.set_u16(chr + FLAGS, flags);
}

/// 10007430: a slot's character turned to the place at `to`.
pub fn faces(c: &mut Ctx, chr: u32, to: u32) {
    if c.u16(chr + FLAGS) & 1 != 0 {
        return;
    }
    let (slot, handle, to) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE), c.vec(to));
    if let Some(api) = c.h.api.as_deref_mut() {
        let heading = heading_of(sub4(to, api.home_place_now(slot)));
        if handle != 0 {
            api.set_chr_facing(handle, heading);
        }
    }
}

/// 10002b70: a slot's character plays its motion `n` and goes to `to` while it does, `short` of it.
pub fn goes(c: &mut Ctx, chr: u32, n: u32, to: [f32; 4], short: f32) {
    goes_after(c, chr, n, to, short, 0);
}

/// 100026e0 in 0201: the same, setting off `wait` frames into the motion.
pub fn goes_after(c: &mut Ctx, chr: u32, n: u32, to: [f32; 4], short: f32, wait: i32) {
    if wait != 0 {
        c.set_u16(chr + 0x94, wait as u16);
    }
    if c.u16(chr + FLAGS) & 1 != 0 {
        return;
    }
    let slot = c.u32(chr + SLOT) as u8;
    let Some(api) = c.h.api.as_deref_mut() else { return };
    let frames = api.effect_motion(slot, n) - wait;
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
pub fn goes_home(c: &mut Ctx, chr: u32, n: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    let home = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
    goes(c, chr, n, home, 0.0);
}

/// A place node a little over the ground a character stands on.
pub fn on_its_ground(c: &mut Ctx, chr: u32, place: u32) {
    let at = c.on_ground(c.u32(chr + HANDLE));
    let root = c.eg.layout.file.roots[0];
    c.vec_init(place, Class::Vec, root, [at[0], at[1] - 0.1, at[2], 1.0]);
}

/// An EgoShake (10007580 in 0273): still.
pub fn shake_init(c: &mut Ctx, n: u32, parent: u32) {
    c.node_init(n, Class::Shake, parent);
    c.set_u8(n + SHAKE_FLAGS, 0);
}

/// The shake the foes' files start: up and down alone, for `frames`; `goes`: then out of its list.
pub fn shakes(c: &mut Ctx, n: u32, frames: f32, goes: bool) {
    shakes_by(c, n, [0.0, 1.0, 0.3, 9.7], frames, goes);
}

/// The same, across by the first of `by` and up to the second more, down by the others.
pub fn shakes_by(c: &mut Ctx, n: u32, by: [f32; 4], frames: f32, goes: bool) {
    c.set_vec(n + 0x1c, by);
    c.set_f32(n + 0x2c, frames);
    let flags = c.u8(n + SHAKE_FLAGS) | if goes { 3 } else { 1 };
    c.set_u8(n + SHAKE_FLAGS, flags);
}

/// EgoShake's run (10004d40), its children run: the screen shaken each frame, across by up to its first two values and down by up
/// to the other two, until its frames are over; then still.
pub fn shake_run(c: &mut Ctx, n: u32) {
    let flags = c.u8(n + SHAKE_FLAGS);
    if flags & 1 == 0 {
        return;
    }
    let left = c.f32(n + 0x2c);
    c.set_f32(n + 0x2c, left - 1.0);
    let by = if left == 0.0 {
        c.set_u8(n + SHAKE_FLAGS, flags & !1);
        if flags & 2 == 0 {
            return;
        }
        c.unlink(n);
        [0.0; 2]
    } else {
        let k = random_unit(c) - 0.99;
        [0x1c, 0x24].map(|at| {
            let side = 1 - (random(c) & 2) as i32;
            (c.f32(n + at + 4) * k + c.f32(n + at)) * side as f32
        })
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(by[0].to_bits(), by[1].to_bits());
    }
}

/// EgoShake's run in 0513 (10004510), its children run: the same, and all of it by a level (+0x34) that goes from +0x38 − +0x3c to
/// +0x38 as its frames (+0x2c of +0x30) go; its flags at +0x40.
pub fn fading_shake_run(c: &mut Ctx, n: u32) {
    let flags = c.u8(n + 0x40);
    if flags & 1 == 0 {
        return;
    }
    let left = c.f32(n + 0x2c);
    c.set_f32(n + 0x2c, left - 1.0);
    let by = if left == 0.0 {
        c.set_u8(n + 0x40, flags & !1);
        if flags & 2 == 0 {
            return;
        }
        c.unlink(n);
        [0.0; 2]
    } else {
        let k = random_unit(c) - 0.99;
        let by = [0x1c, 0x24].map(|at| {
            let side = 1 - (random(c) & 2) as i32;
            (c.f32(n + at + 4) * k + c.f32(n + at)) * side as f32
        });
        let level = c.f32(n + 0x38) - c.f32(n + 0x2c) / c.f32(n + 0x30) * c.f32(n + 0x3c);
        c.set_f32(n + 0x34, level);
        by.map(|v| level * v)
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(by[0].to_bits(), by[1].to_bits());
    }
}

/// 100071c0: the middle of the targets the command chose (0xab0), about the parts' place.
pub fn middle_of_targets(c: &Ctx) -> [f32; 4] {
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

/// 10002630: a character's scale, w its model's size / 1000.
pub fn scale_of(c: &mut Ctx, chr: u32, n: u32) {
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    let (s, size) =
        c.h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_scale(0, slot, true), a.data_scale(handle)));
    let root = c.eg.layout.file.roots[0];
    c.vec_init(n, Class::Vec, root, [s[0], s[1], s[2], size * 0.001]);
}

/// 0x4c8: entry `n` of the file's vibrations on the pads' channel 7.
pub fn vibration(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = super::sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

/// The scene's colours (an EgoBgVal at `n`) on their way to `to`.
pub fn colours_to(c: &mut Ctx, n: u32, to: f32) {
    for k in 0..3 {
        c.set_f32(n + 0x2c + 4 * k, to);
    }
    c.set_vec(n + 0x5c, [to; 4]);
}

/// A part fades in twenty frames: its colour goes to white with nothing of it left.
pub fn part_fades(c: &mut Ctx, part: u32) {
    part_fades_to(c, part, [1.0, 1.0, 1.0, 0.0]);
}

/// 100075d0 in 0512: a part's colour goes in twenty frames from what it is to `to`.
pub fn part_fades_to(c: &mut Ctx, part: u32, to: [f32; 4]) {
    part_fades_in(c, part, to, 20);
}

/// The same in so many frames (10008a70 in 0387).
pub fn part_fades_in(c: &mut Ctx, part: u32, to: [f32; 4], frames: u16) {
    for k in 0..4 {
        let v = f32::from(c.u16(part + 0xd0 + 2 * k)) / 4096.0;
        c.set_f32(part + 0x2c + 4 * k, v);
    }
    c.set_vec(part + 0x3c, to);
    let flags = c.u32(part + PART_FLAGS) | 1;
    c.set_u32(part + PART_FLAGS, flags);
    c.set_u32(part + 0xe4, u32::from(frames) << 16 | u32::from(frames));
}

/// Whether a part's colour has gone all the way.
pub fn part_faded(c: &Ctx, part: u32) -> bool {
    c.u32(part + PART_FLAGS) & 1 == 0
}

/// Whether a part has come to its end.
pub fn part_over(c: &Ctx, part: u32) -> bool {
    c.u32(part + PART_FLAGS) & 4 != 0
}

/// An EgoMovMat's beside a matrix node's: how fast it turns (of 1) and the place it looks to. 0512's own is as long as the way
/// there, and level if told; where it looks to comes after that.
pub mod way {
    pub const TURNS: u32 = 0x14c;
    pub const LEVEL: u32 = 0x150;
    pub fn to(magic: u32) -> u32 {
        if magic == 512 { 0x154 } else { 0x150 }
    }
}

/// EgoMovMat's construction (10003550 in 0482; 10003680 in 0512).
pub fn way_init(c: &mut Ctx, n: u32, place: u32, scale: u32, to: u32) {
    let f = c.eg.layout.file;
    c.node_init(n, Class::MovMat, f.roots[0]);
    for (at, v) in [
        (mat::PLACE_NODE, place),
        (mat::SCALE_NODE, scale),
        (mat::ANGLE_NODE, f.parts_angles),
        (mat::PARENT, f.parts_mat),
        (way::to(c.eg.layout.magic), to),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_u8(n + mat::ORDER, 0);
    c.set_f32(n + way::TURNS, 1.0);
    c.set_vec(n + mat::WORLD + 0x10, [0.0, 1.0, 0.0, 0.0]);
    for k in 0..3 {
        c.set_u32(n + mat::ANGLES + 4 * k, 0);
    }
    for at in [mat::TURN, mat::WORLD_TURN, mat::ROWS] {
        c.set_mat(n + at, &IDENTITY);
    }
    let s = c.vec(f.parts_scale + node::VALUE);
    c.set_vec(n + mat::SCALE, s);
}

/// EgoMovMat's run (10003670 in 0482; 100037a0 in 0512), its children run: a matrix that looks from its place to another.
pub fn way_run(c: &mut Ctx, n: u32, frame: u8) {
    let long = c.eg.layout.magic == 512;
    let [place, to, scale] =
        [mat::PLACE_NODE, way::to(c.eg.layout.magic), mat::SCALE_NODE].map(|at| c.u32(n + at));
    for node in [place, to, scale] {
        c.run_node(node, frame);
    }
    let v = sub4(c.vec(to + node::VALUE), c.vec(place + node::VALUE));
    let mut stretch = f64::from(v[1] * v[1] + v[0] * v[0] + v[2] * v[2]).sqrt() as f32;
    let mut ahead = vu0_normalize(v);
    if long && c.u32(n + way::LEVEL) != 0 {
        stretch *= f64::from(ahead[2] * ahead[2] + ahead[0] * ahead[0]).sqrt() as f32;
        ahead[1] = 0.0;
        ahead = vu0_normalize(ahead);
    }
    let rows = [0x00, 0x10, 0x20].map(|r| n + mat::ROWS + r);
    let (turns, was) = (c.f32(n + way::TURNS), c.vec(rows[2]));
    let ahead = vu0_normalize(std::array::from_fn(|k| was[k] * (1.0 - turns) + -ahead[k] * turns));
    let across = cross([0.0, 1.0, 0.0, 1.0], ahead);
    let up = cross(ahead, across);
    let s = c.vec(scale + node::VALUE);
    c.set_vec(n + mat::SCALE, s);
    let deep = if long { s[2] * s[3] * stretch * f32::from_bits(0x3d4c_cccd) } else { s[2] * s[3] };
    let by = [s[0] * s[3], s[1] * s[3], deep];
    for (k, row) in [across, up, ahead].into_iter().enumerate() {
        c.set_vec(rows[k], row.map(|v| v * by[k]));
    }
    let m = c.mat(n + mat::ROWS);
    c.set_mat(n + mat::WORLD, &m);
    let at = c.vec(place + node::VALUE);
    c.set_vec(n + mat::WORLD_PLACE, at);
}

/// An EgoBoneMat's construction (100025a0 in 0512): a matrix on `element` of a body, with nothing of its own.
pub fn bone_mat_init(c: &mut Ctx, n: u32, handle: u32, element: u32) {
    let f = c.eg.layout.file;
    c.node_init(n, Class::BoneMat, f.roots[0]);
    for (at, v) in [
        (mat::PLACE_NODE, f.parts_place),
        (mat::ANGLE_NODE, f.parts_angles),
        (mat::SCALE_NODE, f.parts_scale),
        (mat::PARENT, 0),
        (mat::HANDLE, handle),
        (mat::ELEMENT, element),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_u8(n + mat::ORDER, 0);
}

/// 100073e0 in 0512: sound `index` of the file's at a place, begun.
pub fn sound(c: &mut Ctx, n: u32, place: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, place, f.oef2, index);
    c.sound_starts(n);
}
