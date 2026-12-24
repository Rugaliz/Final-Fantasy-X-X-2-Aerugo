//! What the foes' Ego files have their characters do by themselves (their functions beside the toolkit's classes: the numbers are
//! 0273's), and the screen's shake.

use super::ego::{Class, Ctx, add4, heading_of, sub4};
use super::ego_events::random;
use super::ego_files::random_unit;

/// A character's: its slot and body, the motion it was given, its flags.
pub const SLOT: u32 = 0x50;
pub const HANDLE: u32 = 0x54;
pub const MOTION: u32 = 0x60;
pub const FLAGS: u32 = 0x90;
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

/// 10007430: a slot's character turned to the place at `to`.
pub fn faces(c: &mut Ctx, chr: u32, to: u32) {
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
    for (at, v) in [(0x1c, 0.0), (0x20, 1.0), (0x24, 0.3), (0x28, 9.7), (0x2c, frames)] {
        c.set_f32(n + at, v);
    }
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
