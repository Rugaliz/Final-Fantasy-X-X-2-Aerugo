//! 0649 Power Wave: the two Yu Pagodas gather light, send threads of it into the one they stand by, and it glows.
//!
//! Decompile: work/magic/ego/own_649.c.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::flash_init;
use super::ego_walk::*;
use super::programs::threads::{self, Cast};
use super::ultima::flash;
use super::{RenderCall, SpecularDraw, SpecularParameters, relocate};
use crate::chr::elements::{IDENTITY, mul};

pub const TASK: u32 = 0x100b_1f90;
pub const JOB: u32 = 0x1000_7da0;
const STATE: u32 = 0x18;
/// The frames a task waits: the first one's, the threads'; the pagodas'; the glow's.
const WAITS: u32 = 0x20;
const PAGODA_WAITS: u32 = 0x1c;
const GLOW_WAITS: u32 = 0x34;
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// The pagodas' records.
const PAGODA_IDS: [u32; 2] = [0x10ad, 0x10ae];
/// The battle's list both are in.
const LIST: u32 = 0xb;

/// The first task's: the one they wave at and the pagodas (character; place, angles, scale, matrix); where on each pagoda the
/// threads go; the flash; the sound.
const TARGET: [u32; 5] = [0x24, 0x244, 0x34c, 0x270, 0x3d0];
const PAGODAS: [[u32; 5]; 2] = [[0xbc, 0x29c, 0x378, 0x2f4, 0x51c], [0x154, 0x2c8, 0x3a4, 0x320, 0x668]];
const HEARTS: [u32; 2] = [0x1ec, 0x218];
const FLASH: u32 = 0x7b4;
const SOUND: u32 = 0x9c8c;

/// Its tasks, in its memory: each pagoda, the threads to each, the glow.
const GATHERS: [u32; 2] = [0x810, 0xde0];
pub const GATHERS_JOB: u32 = 0x1000_7060;
const THREADS: [u32; 2] = [0x13b0, 0x5780];
pub const THREADS_JOB: u32 = 0x1000_7380;
const GLOWS: u32 = 0x9b50;
pub const GLOWS_JOB: u32 = 0x1000_7b30;

/// The file's tables: the parts of each pagoda (where it gathers, at its heart), the part where the threads end, and the
/// threads' values (their two colours, how much of a new heading they take).
const PAGODA_PARTS: u32 = 0x1000_cb20;
const END_PARTS: u32 = 0x1000_cbd0;
const VALUES: u32 = 0x1000_cb30;
const VALUES_SIZE: u32 = 0x50;
const FOLLOWS: u32 = 0x24;

fn counted(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

fn gone(c: &mut Ctx, task: u32, d: u32) {
    c.item_remove(task);
    c.set_u32(d + STATE, GONE);
}

/// 0649's job (10007da0).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    let waited = !waits(c, d + WAITS);
    let next = |c: &mut Ctx, state: u32, waits: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + WAITS, waits);
    };
    let mut state = c.u32(d + STATE);
    if state == 13 && waited {
        state = OVER;
        c.set_u32(d + STATE, state);
    }
    match state {
        0 => {
            begins(c, d);
            next(c, 1, 0xf);
        }
        1 if waited => {
            flashes(c, d + FLASH);
            next(c, 11, 0x26);
        }
        11 if waited => {
            for k in 0..2 {
                sends(
                    c,
                    d + THREADS[k],
                    d + TARGET[0],
                    d + PAGODAS[0][0],
                    k as u32,
                    [d + HEARTS[k], d + PAGODAS[k][4]],
                );
            }
            next(c, 12, 0x28);
        }
        12 if waited => {
            glows(c, d + GLOWS, d + TARGET[0], d + TARGET[4]);
            next(c, 13, 0x3c);
        }
        OVER => {
            let tasks = [THREADS[1], THREADS[0], GATHERS[1], GATHERS[0]];
            if tasks.into_iter().fold(GONE, |bits, t| bits & c.u32(d + t + STATE)) != 0 {
                for [chr, ..] in PAGODAS {
                    c.unlink(d + chr);
                    c.chr_end(d + chr);
                }
                c.item_remove(task);
            }
        }
        _ => {}
    }
    counted(c, d + WAITS);
}

/// The three of them, where they are; the pagodas set to work; the sound.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let (attacker, target) = (c.u32(f.attacker), u32::from(c.u8(f.targets)));
    let id = |c: &Ctx, slot: u8| c.h.api.as_deref().map_or(0, |a| a.chr_id(slot));
    let first = usize::from(id(c, attacker as u8) != PAGODA_IDS[0]);
    c.chr_init(d + PAGODAS[first][0], root, attacker, 0);
    c.chr_init(d + TARGET[0], root, target, 0);
    let list = c.h.api.as_deref().map(|a| a.battle_list(LIST)).unwrap_or_default();
    let other = list.into_iter().find(|&s| id(c, s) == PAGODA_IDS[1 - first]);
    if other.is_none() {
        c.gap("Power Wave with one pagoda (the file then takes what lies past the battle's list)");
    }
    c.chr_init(d + PAGODAS[1 - first][0], root, other.map_or(0xff, u32::from), 0);
    for [chr, place, angles, scale, matrix] in [TARGET, PAGODAS[0], PAGODAS[1]].map(|n| n.map(|n| d + n)) {
        let handle = c.u32(chr + HANDLE);
        let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
        c.node_init(angles, Class::IVec, root);
        c.facing_angles(chr, angles + node::VALUE);
        scale_of(c, chr, scale);
        c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    }
    for (heart, x) in HEARTS.into_iter().zip([12.0, -12.0]) {
        c.vec_init(d + heart, Class::Vec, root, [x, -5.0, 0.0, 1.0]);
    }
    for k in 0..2 {
        let g = d + GATHERS[k];
        c.task_add(g, GATHERS_JOB, g);
        for (at, v) in [
            (gather::HEART, d + HEARTS[k]),
            (gather::WHICH, k as u32),
            (STATE, 0),
            (gather::STANDS, d + PAGODAS[k][4]),
            (gather::CHR, d + PAGODAS[k][0]),
        ] {
            c.set_u32(g + at, v);
        }
    }
    let n = d + SOUND;
    c.se_init(n, root, d + TARGET[4], f.parts_place, f.oef2, 0);
    c.sound_starts(n);
}

/// The picture white for a moment, a quarter of it, and gone in twenty frames.
fn flashes(c: &mut Ctx, n: u32) {
    flash_init(c, n);
    let (now, to) = ([255.0, 255.0, 255.0, 64.0], [0.0; 4]);
    c.set_vec(n + flash::NOW, now);
    c.set_vec(n + flash::TO, to);
    c.set_vec(n + flash::WAY, now.map(|v| 0.0 - v));
    c.set_u16(n + flash::ENDS, 1);
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, f32::from_bits(0x3d4c_cccd));
    c.set_f32(n + flash::ALONG, 0.0);
}

/// A pagoda's: which it is, its character, its heart, the matrix it stands in; what gathers over it and what is at its heart,
/// each scale, matrix, part (the first's place too).
mod gather {
    pub const WHICH: u32 = 0x20;
    pub const CHR: u32 = 0x24;
    pub const HEART: u32 = 0x80;
    pub const STANDS: u32 = 0x3cc;
    pub const OVER_IT: [u32; 4] = [0x28, 0x54, 0x134, 0x3d0];
    pub const IN_IT: [u32; 3] = [0x84, 0x280, 0x4d0];
}

/// A pagoda's job (10007060).
pub fn job_gathers(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let slot = c.u32(c.u32(d + gather::CHR) + SLOT) as u8;
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let waited = !waits(c, d + PAGODA_WAITS);
    let which = c.u32(d + gather::WHICH);
    let stands = c.u32(d + gather::STANDS);
    let plays = |c: &mut Ctx, n: u32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(slot, n);
        }
    };
    let next = |c: &mut Ctx, state: u32, waits: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + PAGODA_WAITS, waits);
    };
    match c.u32(d + STATE) {
        0 => {
            plays(c, 0xb2);
            c.set_u32(d + STATE, 1);
        }
        1 if done => {
            plays(c, 0xb3);
            let [place, scale, matrix, part] = gather::OVER_IT.map(|n| d + n);
            let x = (which as i32 as f32 * 2.0 - 1.0) * -12.0;
            c.vec_init(place, Class::Vec, root, [x, 25.0, -4.0, 1.0]);
            c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 130.0]);
            c.std_mat_init(matrix, root, stands, place, f.parts_angles, scale);
            let index = c.u32(PAGODA_PARTS + 8 * which);
            c.part_in(part, matrix, index);
            next(c, 2, 0x28);
        }
        2 if waited => {
            let [scale, matrix, part] = gather::IN_IT.map(|n| d + n);
            c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 600.0]);
            let heart = c.u32(d + gather::HEART);
            c.std_mat_init(matrix, root, stands, heart, f.parts_angles, scale);
            let index = c.u32(PAGODA_PARTS + 8 * which + 4);
            c.part_in(part, matrix, index);
            next(c, 11, 0x6e);
        }
        11 if waited => {
            plays(c, 0xb4);
            c.set_u32(d + STATE, 0x15);
            c.set_u32(d + gather::WHICH, 0);
        }
        0x15 if done => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            gone(c, task, d);
        }
        _ => {}
    }
    counted(c, d + PAGODA_WAITS);
}

/// The threads' task: how strong they still are, a wait more, which pagoda they go to; the target's point, the angles they leave
/// it by, a scale, the matrix of those, the part there; the pagoda's heart in the world; the emitter, its target, its pool.
mod wave {
    pub const STRENGTH: u32 = 0x1c;
    pub const MORE: u32 = 0x24;
    pub const WHICH: u32 = 0x28;
    pub const POINT: u32 = 0x34;
    pub const SCALE: u32 = 0x9c;
    pub const ANGLES: u32 = 0x120;
    pub const HEART: u32 = 0x14c;
    pub const MATRIX: u32 = 0x180;
    pub const PART: u32 = 0x420;
    pub const CAST: u32 = 0x620;
    pub const TARGET: u32 = 0x6e0;
    pub const POOL: u32 = 0x730;
}

/// An EgoThCst's: its colour, the emitter's threads and flags; its values, the node it leaves from, the matrix it leaves by, its
/// target, its pool, whether a thread is still to be sent.
mod cast {
    pub const COLOUR: u32 = 0x1c;
    pub const THREADS: u32 = 0x30;
    pub const FLAGS: u32 = 0x34;
    pub const VALUES: u32 = 0x40;
    pub const FROM: u32 = 0x44;
    pub const BY: u32 = 0x48;
    pub const TARGET: u32 = 0x4c;
    pub const POOL: u32 = 0x50;
    pub const SENDS: u32 = 0x54;
    /// A thread's heading a unit, its start where the node is.
    pub const AS_IT_GOES: u8 = 0x18;
}

/// An EgoThTgt's beside its place (a target as the threads read it): its reach, pull, core and the next one; the node it is at,
/// the next target's node.
mod aim {
    pub const REACH: u32 = 0x2c;
    pub const PULL: u32 = 0x30;
    pub const CORE: u32 = 0x34;
    pub const NEXT: u32 = 0x38;
    pub const AT: u32 = 0x3c;
    pub const NEXT_NODE: u32 = 0x40;
}

/// 10007710: threads from the target's point 0x11 to pagoda `k`'s heart.
fn sends(c: &mut Ctx, d: u32, target: u32, first: u32, k: u32, [heart, stands]: [u32; 2]) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(d, THREADS_JOB, d);
    let handle = c.u32(target + HANDLE);
    c.node_init(d + wave::POINT, Class::Optpos, root);
    c.set_f32(d + wave::POINT + 0x28, 1.0);
    c.set_u32(d + wave::POINT + 0x2c, handle);
    c.set_u32(d + wave::POINT + 0x30, 0x11);
    c.node_init(d + wave::ANGLES, Class::IVec, root);
    c.facing_angles(target, d + wave::ANGLES + node::VALUE);
    let y = d + wave::ANGLES + node::VALUE + 4;
    let turned = c.u32(y).wrapping_add(k * 0x6000).wrapping_sub(0x3000);
    c.set_u32(y, turned);
    let slot = c.u32(target + SLOT) as u8;
    let wide = c.h.api.as_deref().map_or(0.0, |a| a.reach(slot));
    c.vec_init(d + wave::SCALE, Class::Vec, root, [1.0, 1.0, 1.0, wide * 0.1 * 0.4]);
    c.std_mat_init(d + wave::MATRIX, root, f.parts_mat, d + wave::POINT, d + wave::ANGLES, d + wave::SCALE);
    c.set_u8(d + wave::MATRIX + mat::ORDER, 1);
    if k != 0 {
        let index = c.u32(END_PARTS + 4 * k);
        c.part_in(d + wave::PART, d + wave::MATRIX, index);
    }
    c.node_init(d + wave::HEART, Class::RtPos, root);
    c.set_u32(d + wave::HEART + 0x2c, heart);
    c.set_u32(d + wave::HEART + 0x30, stands);
    let aim = d + wave::TARGET;
    c.node_init(aim, Class::ThTgt, root);
    c.set_u32(aim + aim::AT, d + wave::HEART);
    c.set_u32(aim + aim::NEXT_NODE, 0);
    for (at, v) in [(aim::REACH, 100.0), (aim::PULL, 1.0), (aim::CORE, 5.0)] {
        c.set_f32(aim + at, v);
    }
    let n = d + wave::CAST;
    c.node_init(n, Class::ThCst, f.roots[1]);
    for (at, v) in [
        (cast::TARGET, aim),
        (cast::FROM, d + wave::POINT),
        (cast::BY, d + wave::MATRIX),
        (cast::POOL, d + wave::POOL),
        (cast::VALUES, VALUES + VALUES_SIZE * k),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_vec(n + cast::COLOUR, [1.0; 4]);
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::cast_init(r, emitter, 2, 0x40));
    c.set_u8(n + cast::FLAGS, cast::AS_IT_GOES);
    c.set_u8(n + cast::SENDS, 1);
    for (at, v) in [(0x30, target), (wave::WHICH, k), (0x2c, first), (STATE, 0)] {
        c.set_u32(d + at, v);
    }
}

fn emitter(c: &Ctx, n: u32) -> Cast {
    Cast {
        threads: n + cast::THREADS,
        // (The threads' module counts the values from 0x10 before the first of them.)
        values: c.u32(n + cast::VALUES) - 0x10,
        pool: c.u32(n + cast::POOL),
        target: c.u32(n + cast::TARGET) + node::VALUE,
    }
}

/// Their job (10007380): they straighten, stay a while and fade over nineteen frames.
pub fn job_threads(c: &mut Ctx, task: u32, d: u32) {
    let values = VALUES + VALUES_SIZE * c.u32(d + wave::WHICH);
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
        c.set_u32(d + WAITS, 5);
    }
    let waited = !waits(c, d + WAITS);
    match c.u32(d + STATE) {
        1 if waited => {
            let follows = c.f32(values + FOLLOWS) + f32::from_bits(0x3d4c_cccd);
            c.set_f32(values + FOLLOWS, follows);
            if 0.7 <= follows {
                c.set_u32(d + STATE, 11);
                c.set_u32(d + wave::MORE, 1);
                c.set_u32(d + WAITS, 0x1e);
            }
        }
        11 if waited => {
            let more = c.u32(d + wave::MORE);
            if more != 0 {
                c.set_u32(d + wave::MORE, more - 1);
                c.set_u32(d + WAITS, 0xf);
            } else {
                c.set_u32(d + STATE, 0x29);
                c.set_u32(d + WAITS, 0xe);
            }
        }
        0x29 if waited => {
            c.set_f32(d + wave::STRENGTH, 1.0);
            c.set_u32(d + STATE, 0x2a);
            fades(c, task, d, values);
        }
        0x2a => fades(c, task, d, values),
        _ => {}
    }
    counted(c, d + WAITS);
}

/// The two colours a little less each frame, and less by more each time; then the threads are gone.
fn fades(c: &mut Ctx, task: u32, d: u32, values: u32) {
    let strength = c.f32(d + wave::STRENGTH) - f32::from_bits(0x3d4c_cccd);
    c.set_f32(d + wave::STRENGTH, strength);
    if 0.0 < strength {
        for k in 0..8 {
            let v = f32::from(c.u8(values + k)) * strength;
            c.set_u8(values + k, v as i32 as u8);
        }
        return;
    }
    let n = d + wave::CAST;
    c.unlink(n);
    c.e.render.push(RenderCall::Destroy { object: n, ref_index: 0 });
    gone(c, task, d);
}

/// EgoThTgt's run (10006830), its children run: where its node is, and the next target.
pub fn aim_run(c: &mut Ctx, n: u32, frame: u8) {
    let (at, next) = (c.u32(n + aim::AT), c.u32(n + aim::NEXT_NODE));
    c.run_node(at, frame);
    if next != 0 {
        c.run_node(next, frame);
    }
    c.set_u32(n + aim::NEXT, if next == 0 { 0 } else { next + node::VALUE });
    for k in (0..12).step_by(4) {
        let v = c.u32(at + node::VALUE + k);
        c.set_u32(n + node::VALUE + k, v);
    }
}

/// EgoThCst's run (10006540), its children run: a thread sent out if one is to be; its threads step (not while the frames are
/// held) and are drawn.
pub fn cast_run(c: &mut Ctx, n: u32) {
    let by = c.vec(c.u32(n + cast::BY) + mat::WORLD + 0x20);
    let heading = super::rcef::vu0_normalize(by.map(|v| v * -1.0));
    let heading = [heading[0], heading[1], heading[2], 1.0];
    let from = c.vec(c.u32(n + cast::FROM) + node::VALUE);
    let emitter = emitter(c, n);
    let sends = c.u8(n + cast::SENDS);
    let colour = c.vec(n + cast::COLOUR);
    c.set_u8(n + cast::SENDS, sends & !1);
    let held = c.held();
    let f = c.eg.layout.file;
    let clip = mul(&c.mat(f.screen), &c.mat(f.view_copy));
    c.threads_with(|r| {
        if sends & 1 != 0 {
            threads::cast_add(r, emitter, from, heading);
        }
        if !held {
            threads::threads_step(r, emitter, from, heading);
        }
        threads::cast_draw(r, emitter, n, colour, clip, !held);
    });
}

/// The glow's: how fast its texture goes over the body and how that grows (both ways), the character, the glow itself.
const GOES: [u32; 2] = [0x30, 0x38];
const GOES_ON: [u32; 2] = [0x3c, 0x40];
const GLOW_CHR: u32 = 0x44;
const GLOW: u32 = 0x48;

/// An EgoChrOvr's: its matrix, the character, a matrix, its texture; its colour (red first) and strength, how far its texture has
/// gone, its flags, the frames until it is seen.
mod glow {
    pub const MATRIX: u32 = 0x1c;
    pub const CHR: u32 = 0x68;
    pub const BY: u32 = 0x6c;
    pub const TEXTURE: u32 = 0x70;
    pub const MESH: u32 = 0x74;
    pub const COLOUR: u32 = 0x78;
    pub const STRENGTH: u32 = 0x7b;
    pub const NEAR: u32 = 0x7c;
    pub const FLAT: u32 = 0x80;
    pub const GONE: [u32; 2] = [0x98, 0x9c];
    pub const FLAGS: u32 = 0xa4;
    pub const DELAY: u32 = 0xaa;
    pub const ENDS: u32 = 0x10;
}

/// 10007cb0: the one they wave at glows. (10002fa0 makes a copy of the body's PS2 mesh, which the remaster never draws.)
fn glows(c: &mut Ctx, d: u32, chr: u32, by: u32) {
    let f = c.eg.layout.file;
    c.task_add(d, GLOWS_JOB, d);
    let texture = relocate::oef2_get(&c.e.space, f.oef2, 2, 2);
    let n = d + GLOW;
    c.node_init(n, Class::ChrOvr, f.roots[1]);
    c.set_mat(n + glow::MATRIX, &IDENTITY);
    for (at, v) in [
        (glow::CHR, chr),
        (glow::BY, by),
        (glow::TEXTURE, texture),
        (glow::MESH, 0),
        (glow::FLAGS, 2),
        (glow::COLOUR, 0x0080_2080),
        (glow::NEAR, 20000.0f32.to_bits()),
        (glow::FLAT, 0),
        (glow::GONE[0], 0),
        (glow::GONE[1], 0),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_u16(n + glow::DELAY, 1);
    c.set_u32(d + GLOW_CHR, chr);
    c.set_u32(d + GOES[0], 0);
    c.set_u32(d + STATE, 0);
}

/// Its job (10007b30): it comes, the body itself brighter by far, stays and goes.
pub fn job_glows(c: &mut Ctx, task: u32, d: u32) {
    let handle = c.u32(c.u32(d + GLOW_CHR) + HANDLE);
    let brightens = |c: &mut Ctx, by: f32, frames: i32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.shade_rgb(handle, [by; 3], frames);
        }
    };
    let strength = d + GLOW + glow::STRENGTH;
    if c.u32(d + STATE) == 0 {
        for (at, v) in GOES.into_iter().zip([-40000i32, 80000]).chain(GOES_ON.into_iter().zip([0, 0])) {
            c.set_u32(d + at, v as u32);
        }
        brightens(c, 3.0, 0x3c);
        c.set_u32(d + STATE, 1);
    }
    match c.u32(d + STATE) {
        1 => {
            let v = c.u8(strength).wrapping_add(4);
            c.set_u8(strength, v);
            if v == 0x40 {
                c.set_u32(d + STATE, 2);
                c.set_u32(d + GLOW_WAITS, 0x28);
            }
        }
        2 if !waits(c, d + GLOW_WAITS) => {
            brightens(c, 1.0, 0x28);
            c.set_u32(d + STATE, 3);
        }
        3 => {
            let v = c.u8(strength).wrapping_sub(4);
            c.set_u8(strength, v);
            if v == 0 {
                let flags = c.u16(d + GLOW + glow::FLAGS) | glow::ENDS as u16;
                c.set_u16(d + GLOW + glow::FLAGS, flags);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + GLOW_WAITS, 2);
            }
        }
        11 if !waits(c, d + GLOW_WAITS) => gone(c, task, d),
        _ => {}
    }
    for k in 0..2 {
        let goes = c.u32(d + GOES[k]);
        let at = d + GLOW + glow::GONE[k];
        let on = c.u32(at).wrapping_add(goes);
        c.set_u32(at, on);
        let faster = goes.wrapping_add(c.u32(d + GOES_ON[k]));
        c.set_u32(d + GOES[k], faster);
    }
    counted(c, d + GLOW_WAITS);
}

/// EgoChrOvr's run (10003110), its children run: the body drawn once more, with its texture going over it (0xdbc: its specular
/// slot of mode 0).
pub fn glow_run(c: &mut Ctx, n: u32) {
    let delay = c.u16(n + glow::DELAY) as i16;
    c.set_u16(n + glow::DELAY, delay.wrapping_sub(1) as u16);
    if 0 < delay {
        return;
    }
    if c.u8(n + glow::STRENGTH) != 0 {
        let handle = c.u32(c.u32(n + glow::CHR) + HANDLE);
        let words = c.u32(n + glow::TEXTURE);
        let texture = super::vfx::Texture::from_words(c.u32(words), c.u32(words + 4));
        let (w, h) = (texture.width, texture.height);
        let colour: [f32; 4] =
            std::array::from_fn(|k| f32::from(c.u8(n + glow::COLOUR + k as u32)) * 0.007_812_5);
        let [u, v] = glow::GONE.map(|at| c.u32(n + at) as i32);
        let matrix = c.mat(n + glow::MATRIX);
        if let Some(body) = c.h.api.as_deref().and_then(|a| a.body_key(handle)) {
            c.e.render.push(RenderCall::Specular(Box::new(SpecularDraw {
                last: true,
                body,
                mode: 0,
                texture,
                parameters: SpecularParameters {
                    uv_offset: [crate::et::own::scroll(u, w), crate::et::own::scroll(v, h)],
                    float1: colour[3],
                    matrix,
                    vector1: Some(colour),
                    vector2: [w as f32, h as f32, 1.0, 0.0],
                },
            })));
        }
    }
    if c.u32(n + glow::FLAGS) & glow::ENDS != 0 {
        c.unlink(n);
    }
}
