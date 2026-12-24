//! 0387 Total Annihilation: Omega Weapon rains threads of light on its targets, then missiles with their smoke, and at last two
//! beams that meet in the middle of them.
//!
//! Decompile: work/magic/ego/own_387.c. Each volley is a task of its own, and so is each thread, missile and beam in it.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::random;
use super::ego_files::random_unit;
use super::ego_threads::*;
use super::ego_walk::*;
use super::rcef::{cross, vu0_normalize};
use super::{FieldSprite, RenderCall, ShapeFieldDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul};

pub const TASK: u32 = 0x100a_9d90;
pub const JOB: u32 = 0x1000_d320;
const MOVES_JOB: u32 = 0x1000_88d0;
const RAIN_JOB: u32 = 0x1000_9170;
const RAY_JOB: u32 = 0x1000_8b10;
const VOLLEY_JOB: u32 = 0x1000_b640;
const MISSILE_JOB: u32 = 0x1000_ab90;
const SMOKE_JOB: u32 = 0x1000_9c20;
const HITS_JOB: u32 = 0x1000_bc90;
const BEAMS_JOB: u32 = 0x1000_c980;
const BEAM_JOB: u32 = 0x1000_c4a0;
const BEAM_THREADS_JOB: u32 = 0x1000_bf10;

/// Runs the job at `job`, if it is one of this file's.
pub fn run_job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        JOB => job_scene(c, task, d),
        MOVES_JOB => job_moves(c, task, d),
        RAIN_JOB => job_rain(c, task, d),
        RAY_JOB => job_ray(c, task, d),
        VOLLEY_JOB => job_volley(c, task, d),
        MISSILE_JOB => job_missile(c, task, d),
        SMOKE_JOB => job_smoke(c, task, d),
        HITS_JOB => job_hits(c, task, d),
        BEAMS_JOB => job_beams(c, task, d),
        BEAM_JOB => job_beam(c, task, d),
        BEAM_THREADS_JOB => job_beam_threads(c, task, d),
        _ => return false,
    }
    true
}

/// Every task's: its state, and what a volley (20000) and one of its own (0x2000) are in once over.
const STATE: u32 = 0x18;
const OVER: u32 = 10000;
const GONE: u32 = 20000;
const FREE: u32 = 0x2000;
const ENDS: u32 = 0x1000;
/// The frames most of them wait.
const WAITS: u32 = 0x1c;

/// The attacker's character and the scene's colours.
const ATTACKER: u32 = 0x1038_5920;
const COLOURS: u32 = 0x1038_59c0;

/// The scene's: its frames so far, a wait; the targets, the shake, its first sound and the element it comes from; its tasks.
const FRAMES: u32 = 0x1c;
const ENDS_IN: u32 = 0x20;
const TARGETS: u32 = 0x24;
const SHAKE: u32 = 0x514;
const SOUND: u32 = 0x548;
const MOUTH: u32 = 0x580;
const MOVES: u32 = 0x5c4;
const RAIN: u32 = 0x610;
const VOLLEY: u32 = 0xa4c0;
const HITS: u32 = 0x1_2d20;
const BEAMS: u32 = 0x1_2d70;
/// The attacker's elements its fire comes from.
const MOUTH_ELEMENT: u32 = 0x70;
const BEAMS_ELEMENT: u32 = 0x6f;
/// The point on a target that is aimed at.
const AIMED_AT: u32 = 0x11;

/// The motions of the attacker: it opens fire, goes on, starts the beams and rests.
const OPENS: u32 = 0xba;
const FIRES: u32 = 0xbb;
const BEAMS_OUT: u32 = 0xbc;
const RESTS: u32 = 0xbe;
const MOVES_FRAMES: u32 = 0x34;
const MOVES_CHR: u32 = 0x3c;

/// A target set's: how many, the first character's place among them and their distance.
const TGTS_COUNT: u32 = 0x4dc;
const TGTS_FIRST: u32 = 0x1c;
const TGTS_SIZE: u32 = 0x98;
/// The motions a hit target makes, one at random.
const STRUCK: [i32; 2] = [14, 13];

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

fn counted(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn next(c: &mut Ctx, d: u32, state: u32, waits: u32) {
    c.set_u32(d + STATE, state);
    c.set_u32(d + WAITS, waits);
}

fn attacker(c: &Ctx) -> u8 {
    c.u32(c.eg.layout.file.attacker) as u8
}

fn count(c: &Ctx, tgts: u32) -> u32 {
    c.u32(tgts + TGTS_COUNT)
}

/// Target `k`'s character.
fn target(tgts: u32, k: u32) -> u32 {
    tgts + TGTS_FIRST + k * TGTS_SIZE
}

fn slot(c: &Ctx, chr: u32) -> u8 {
    c.u32(chr + SLOT) as u8
}

fn aimed_at(c: &Ctx, chr: u32) -> [f32; 4] {
    let handle = c.u32(chr + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, AIMED_AT));
    [at[0], at[1], at[2], 1.0]
}

/// A target flinches.
fn flinches(c: &mut Ctx, chr: u32) {
    let motion = STRUCK[(random(c) & 1) as usize];
    let slot = slot(c, chr);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.damage_motion(slot, motion, 1);
    }
}

/// Hits of the command land on a target.
fn lands(c: &mut Ctx, chr: u32, flags: u32) {
    let (from, to) = (attacker(c), i32::from(slot(c, chr)));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(from, to, flags);
    }
}

/// A place in a node's world matrix.
fn placed(c: &Ctx, matrix: u32, at: [f32; 4]) -> [f32; 4] {
    apply4(&c.mat(matrix + mat::WORLD), at)
}

fn scale_init(c: &mut Ctx, n: u32, size: f32) {
    let root = c.eg.layout.file.roots[0];
    c.vec_init(n, Class::Vec, root, [1.0, 1.0, 1.0, size]);
}

/// Three angles.
fn angles_init(c: &mut Ctx, n: u32, class: Class, parent: u32, angles: [u32; 3]) {
    c.node_init(n, class, parent);
    for (k, v) in angles.into_iter().enumerate() {
        c.set_u32(n + node::VALUE + 4 * k as u32, v);
    }
}

/// A matrix under the parts'.
fn stands(c: &mut Ctx, n: u32, place: u32, angles: u32, scale: u32) {
    let f = c.eg.layout.file;
    c.std_mat_init(n, f.roots[0], f.parts_mat, place, angles, scale);
}

/// A place on an element of a body.
fn on_element(c: &mut Ctx, n: u32, handle: u32, element: u32) {
    let root = c.eg.layout.file.roots[0];
    c.vec_init(n, Class::BonePos, root, [0.0, 0.0, 0.0, 1.0]);
    c.set_vec(n + 0x2c, [0.0; 4]);
    c.set_u32(n + 0x3c, handle);
    c.set_u32(n + 0x40, element);
}

fn unlinks(c: &mut Ctx, d: u32, nodes: &[u32]) {
    for n in nodes {
        c.unlink(d + n);
    }
}

fn gone(c: &mut Ctx, task: u32, d: u32, state: u32) {
    c.item_remove(task);
    c.set_u32(d + STATE, state);
}

/// The scene (1000d320): the volleys one after the other, by its frames.
fn job_scene(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        begins(c, d);
        c.set_u32(d + STATE, 10);
    }
    let frames = c.u32(d + FRAMES) as i32;
    if c.u32(d + STATE) == 11 && 0x33 < frames {
        c.set_u32(d + STATE, 30);
    }
    if c.u32(d + STATE) == 30 && 0x65 < frames {
        volley_starts(c, d + VOLLEY, d + TARGETS, d + SHAKE);
        hits_start(c, d + HITS, d + TARGETS);
        c.set_u32(d + STATE, 20);
    }
    if c.u32(d + STATE) == 21 && !waits(c, d + ENDS_IN) {
        colours_to(c, COLOURS, 1.0);
        c.colour_ramp_end(COLOURS, 0.02, 1.0);
        c.set_u32(d + STATE, OVER);
    }
    match c.u32(d + STATE) {
        10 if 0x27 < frames => {
            rain_starts(c, d + RAIN, d + TARGETS, d + MOUTH);
            c.set_u32(d + STATE, 11);
        }
        20 if 0x129 < frames => {
            let at = middle_of_targets(c);
            beams_start(c, d + BEAMS, at, d + TARGETS, d + SHAKE);
            c.set_u32(d + STATE, 21);
            c.set_u32(d + ENDS_IN, 0x28);
        }
        OVER if c.u32(d + MOVES + STATE) == GONE => {
            c.unlink(d + SHAKE);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.screen_offset(0, 0);
            }
            unlinks(c, d, &[TARGETS]);
            c.unlink(ATTACKER);
            c.chr_end(ATTACKER);
            c.item_remove(task);
        }
        _ => {}
    }
    c.set_u32(d + FRAMES, (frames as u32).wrapping_add(1));
    counted(c, d + ENDS_IN);
}

/// The attacker and its targets; the scene darker by half; the sound at the attacker's mouth; its motions on their way.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let from = c.u32(f.attacker);
    c.chr_init(ATTACKER, f.roots[0], from, 0);
    c.tgts_init(d + TARGETS, f.roots[0], from, 0, 0);
    shake_init(c, d + SHAKE, f.roots[1]);
    c.colour_init(COLOURS, f.roots[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 0.03);
    let handle = c.u32(ATTACKER + HANDLE);
    on_element(c, d + MOUTH, handle, MOUTH_ELEMENT);
    sound(c, d + SOUND, d + MOUTH, 0);
    let moves = d + MOVES;
    c.task_add(moves, MOVES_JOB, moves);
    c.set_u32(moves + MOVES_CHR, ATTACKER);
    c.set_u32(moves + 0x30, 0);
    c.set_u32(moves + STATE, 0);
}

/// The attacker's motions (100088d0), one after the other; the second is cut after 88 frames.
fn job_moves(c: &mut Ctx, task: u32, d: u32) {
    let slot = slot(c, c.u32(d + MOVES_CHR));
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let frames = c.u32(d + MOVES_FRAMES) as i32;
    let state = c.u32(d + STATE);
    let plays = match state {
        0 => Some(OPENS),
        1 if done => {
            c.set_u32(d + MOVES_FRAMES, 0);
            Some(FIRES)
        }
        2 if 0x58 < frames => Some(BEAMS_OUT),
        11 if done => Some(RESTS),
        0x15 if done => {
            gone(c, task, d, GONE);
            None
        }
        _ => None,
    };
    if let Some(motion) = plays {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(slot, motion);
        }
        let then = match state {
            2 => 11,
            11 => 0x15,
            _ => state + 1,
        };
        c.set_u32(d + STATE, then);
    }
    let frames = c.u32(d + MOVES_FRAMES).wrapping_add(1);
    c.set_u32(d + MOVES_FRAMES, frames);
}

/// The rain of threads: its rays (eight at a time), how many it has sent, the frames it goes on, whether the great one is still to
/// come; the matrix at the attacker's mouth as it faces; the muzzles, one on each side: place, angles, scale, matrix, light; what
/// each target gives the rays to go to, and its place.
mod rain {
    pub const RAYS: u32 = 0x40;
    pub const RAY_SIZE: u32 = 0x12c0;
    pub const RAYS_COUNT: u32 = 8;
    pub const LEFT: u32 = 0x20;
    pub const SENT: u32 = 0x24;
    pub const GREAT: u32 = 0x28;
    pub const TARGETS: u32 = 0x30;
    pub const FACING: u32 = 0x9698;
    pub const MATRIX: u32 = 0x9a90;
    pub const MUZZLES: [[u32; 5]; 2] =
        [[0x971c, 0x9640, 0x96c4, 0x97f8, 0x9be0], [0x9748, 0x966c, 0x96f0, 0x9944, 0x9ce0]];
    /// Each muzzle's side, and how it is turned.
    pub const SIDES: [(f32, u32); 2] = [(64.0, 0x400), (-64.0, 0xffff_fc00)];
    pub const PLACES: u32 = 0x9774;
    pub const PLACE_SIZE: u32 = 0x2c;
    pub const AIMS: u32 = 0x9de0;
    pub const AIM_SIZE: u32 = 0x44;
    /// The great ray goes in the last frames.
    pub const GREAT_IN: i32 = 0x14;
    pub const AIM: [f32; 3] = [50.0, 0.0, 10.0];
    pub const MUZZLE_PART: u32 = 4;
}

/// 10009820: the muzzles light up.
fn rain_starts(c: &mut Ctx, d: u32, tgts: u32, mouth: u32) {
    let f = c.eg.layout.file;
    c.task_add(d, RAIN_JOB, d);
    c.node_init(d + rain::FACING, Class::IVec, f.roots[0]);
    c.facing_angles(ATTACKER, d + rain::FACING + node::VALUE);
    stands(c, d + rain::MATRIX, mouth, d + rain::FACING, f.parts_scale);
    for ([place, angles, scale, matrix, part], (side, turn)) in rain::MUZZLES.into_iter().zip(rain::SIDES) {
        c.vec_init(d + place, Class::Vec, f.roots[0], [side, -33.0, 0.0, 1.0]);
        angles_init(c, d + angles, Class::IVec, f.roots[0], [0xffff_f900, 0, turn]);
        scale_init(c, d + scale, f32::from_bits(0x3e61_47ae));
        c.std_mat_init(d + matrix, f.roots[0], d + rain::MATRIX, d + place, d + angles, d + scale);
        c.part_in(d + part, d + matrix, rain::MUZZLE_PART);
    }
    for k in 0..rain::RAYS_COUNT {
        c.set_u32(d + rain::RAYS + k * rain::RAY_SIZE + STATE, FREE);
    }
    c.set_u32(d + rain::TARGETS, tgts);
    c.set_u32(d + rain::SENT, 0);
    next(c, d, 0, 0x14);
}

/// Its job (10009170): a ray every two to seven frames from each muzzle in turn, at a target at random; near the end a great one at
/// the middle target, whose hits land.
fn job_rain(c: &mut Ctx, task: u32, d: u32) {
    let tgts = c.u32(d + rain::TARGETS);
    if c.u32(d + STATE) == 0 && !waits(c, d + WAITS) {
        let root = c.eg.layout.file.roots[0];
        for k in 0..count(c, tgts) {
            let (place, aim) = (d + rain::PLACES + k * rain::PLACE_SIZE, d + rain::AIMS + k * rain::AIM_SIZE);
            let at = aimed_at(c, target(tgts, k));
            c.vec_init(place, Class::Vec, root, at);
            aim_init(c, aim, place, rain::AIM);
        }
        next(c, d, 11, 0);
        c.set_u32(d + rain::GREAT, 1);
        c.set_u32(d + rain::LEFT, 0x38);
    }
    let sent = c.u32(d + rain::SENT);
    let ray = d + rain::RAYS + (sent & 7) * rain::RAY_SIZE;
    if c.u32(d + STATE) == 11 && !waits(c, d + WAITS) && c.u32(ray + STATE) == FREE {
        let left = c.u32(d + rain::LEFT) as i32;
        let great = c.u32(d + rain::GREAT) != 0 && left <= rain::GREAT_IN;
        let any = random(c);
        let (at, size) = if great {
            (count(c, tgts) / 2, 1.5)
        } else {
            ((any as i32 % count(c, tgts) as i32) as u32, random_unit(c) + 0.2 - 0.99)
        };
        let side = (sent & 1) as usize;
        let from = [0.0, random_unit(c) * 300.0 - 250.0, 0.0, 1.0];
        let from = placed(c, d + rain::MUZZLES[side][3], from);
        let turned = ((any & 0x3fff) as i32 * (side as i32 * 2 - 1)) as u32;
        let aim = d + rain::AIMS + at * rain::AIM_SIZE;
        ray_starts(c, ray, from, size, [aim, turned, target(tgts, at), u32::from(great), tgts]);
        if great {
            c.set_u32(d + rain::GREAT, 0);
        }
        c.set_u32(d + rain::SENT, sent.wrapping_add(1));
        if 0 < left {
            let after = random(c) as i32 % 6 + 2;
            c.set_u32(d + WAITS, after as u32);
        } else {
            c.set_u32(d + STATE, OVER);
        }
    }
    if c.u32(d + STATE) == OVER {
        let dark = rain::MUZZLES.iter().all(|m| part_over(c, d + m[4]));
        let free =
            (0..rain::RAYS_COUNT).all(|k| c.u32(d + rain::RAYS + k * rain::RAY_SIZE + STATE) & FREE != 0);
        if dark && free {
            for k in 0..count(c, tgts) {
                unlinks(c, d, &[rain::PLACES + k * rain::PLACE_SIZE, rain::AIMS + k * rain::AIM_SIZE]);
            }
            for [place, angles, scale, matrix, _] in rain::MUZZLES {
                unlinks(c, d, &[place, scale, angles, matrix]);
            }
            unlinks(c, d, &[rain::FACING, rain::MATRIX]);
            gone(c, task, d, GONE);
        }
    }
    counted(c, d + rain::LEFT);
    counted(c, d + WAITS);
}

/// A ray: whether it is the great one, its target's character and all of them; the thread's pool and emitter; the place it leaves
/// from, scale, angles, matrix and light; what bursts where it lands: place, scale, matrix, part.
mod ray {
    pub const GREAT: u32 = 0x1c;
    pub const LEFT: u32 = 0x20;
    pub const CHR: u32 = 0x28;
    pub const TARGETS: u32 = 0x2c;
    pub const POOL: u32 = 0x30;
    pub const CAST: u32 = 0x1260;
    pub const FROM: u32 = 0xce0;
    pub const SCALE: u32 = 0xd0c;
    pub const ANGLES: u32 = 0xd90;
    pub const MATRIX: u32 = 0xdbc;
    pub const LIGHT: u32 = 0x1060;
    pub const BURST: [u32; 4] = [0xd38, 0xd64, 0xf08, 0x1160];
    pub const VALUES: u32 = 0x1001_16e0;
    /// It runs out at its target, drawn from its tip.
    pub const FLAGS: u8 = 0x2c;
    pub const LIGHT_PART: u32 = 2;
    pub const BURST_PART: u32 = 3;
}

/// 10008e80.
fn ray_starts(c: &mut Ctx, d: u32, from: [f32; 4], size: f32, [aim, turned, chr, great, tgts]: [u32; 5]) {
    let root = c.eg.layout.file.roots[0];
    c.task_add(d, RAY_JOB, d);
    c.vec_init(d + ray::FROM, Class::Vec, root, [from[0], from[1], from[2], 1.0]);
    angles_init(c, d + ray::ANGLES, Class::IVec, root, [0, turned, 0]);
    scale_init(c, d + ray::SCALE, size * 0.7);
    stands(c, d + ray::MATRIX, d + ray::FROM, d + ray::ANGLES, d + ray::SCALE);
    c.part_in(d + ray::LIGHT, d + ray::MATRIX, ray::LIGHT_PART);
    let nodes = CastNodes {
        from: d + ray::FROM,
        by: d + ray::MATRIX,
        target: aim,
        pool: d + ray::POOL,
        values: ray::VALUES,
    };
    cast_init(c, d + ray::CAST, nodes, [1, 0x20], ray::FLAGS);
    c.set_u32(d + ray::TARGETS, tgts);
    c.set_u32(d + ray::GREAT, great);
    c.set_u32(d + ray::CHR, chr);
    c.set_u32(d + STATE, 0);
}

/// Its job (10008b10).
fn job_ray(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 0x10);
    }
    let [place, scale, matrix, part] = ray::BURST.map(|n| d + n);
    match c.u32(d + STATE) {
        0x10 => {
            if let Some(at) = cast_arrived(c, d + ray::CAST) {
                let f = c.eg.layout.file;
                c.vec_init(place, Class::Vec, f.roots[0], [at[0], at[1], at[2], 1.0]);
                let size = c.vec(d + ray::SCALE + node::VALUE);
                c.vec_init(scale, Class::Vec, f.roots[0], [size[0], size[1], size[2], size[3] * 0.65]);
                stands(c, matrix, place, f.parts_angles, scale);
                c.part_in(part, matrix, ray::BURST_PART);
                if c.u32(d + ray::GREAT) == 0 {
                    flinches(c, c.u32(d + ray::CHR));
                } else {
                    let tgts = c.u32(d + ray::TARGETS);
                    for k in 0..count(c, tgts) {
                        flinches(c, target(tgts, k));
                        lands(c, target(tgts, k), 6);
                    }
                }
                c.set_u32(d + STATE, ENDS);
            }
        }
        ENDS if part_over(c, part) && part_over(c, d + ray::LIGHT) => {
            for n in [place, scale, matrix] {
                c.unlink(n);
            }
            cast_end(c, d + ray::CAST);
            unlinks(c, d, &[ray::FROM, ray::SCALE, ray::ANGLES, ray::MATRIX]);
            gone(c, task, d, FREE);
        }
        _ => {}
    }
    counted(c, d + ray::LEFT);
}

/// How the command's hits are shared out: how many are left, each target's, each one's share of all.
struct Shares {
    left: u32,
    each: u32,
    share: u32,
}

/// Each target's hits but two, which the great ray and the beams land.
fn shares_init(c: &mut Ctx, s: &Shares, tgts: u32) {
    let from = attacker(c);
    let mut all = 0i32;
    for k in 0..count(c, tgts) {
        let to = slot(c, target(tgts, k));
        let hits = c.h.api.as_deref().map_or(0, |a| a.damage_info(from, to)[0]) - 2;
        c.set_u32(s.each + 4 * k, hits as u32);
        all += hits;
    }
    c.set_u32(s.left, all as u32);
    shares_set(c, s, tgts, all);
}

fn shares_set(c: &mut Ctx, s: &Shares, tgts: u32, all: i32) {
    for k in 0..count(c, tgts) {
        let v = c.u32(s.each + 4 * k) as i32 as f32 / all as f32;
        c.set_f32(s.share + 4 * k, v);
    }
}

/// One of the targets, the likelier the more hits it has left.
fn one_of(c: &mut Ctx, s: &Shares, tgts: u32) -> u32 {
    let mut along = random_unit(c) - 0.99;
    let last = count(c, tgts).wrapping_sub(1);
    let mut k = 0;
    while (k as i32) < last as i32 {
        let share = c.f32(s.share + 4 * k);
        if along < share {
            break;
        }
        k += 1;
        along -= share;
    }
    k
}

/// A hit of target `k`'s used up.
fn one_less(c: &mut Ctx, s: &Shares, tgts: u32, k: u32) {
    counted(c, s.each + 4 * k);
    let all = c.u32(s.left) as i32;
    shares_set(c, s, tgts, all);
}

/// The hits of the missiles (1000be10): their time apart.
mod hits {
    pub const EVERY: u32 = 0x20;
    pub const TARGETS: u32 = 0x40;
    pub fn shares(d: u32) -> super::Shares {
        super::Shares { left: d + 0x24, each: d + 0x28, share: d + 0x34 }
    }
    /// The frames they are spread over.
    pub const FRAMES: i32 = 0x70;
}

fn hits_start(c: &mut Ctx, d: u32, tgts: u32) {
    c.task_add(d, HITS_JOB, d);
    shares_init(c, &hits::shares(d), tgts);
    c.set_u32(d + hits::TARGETS, tgts);
    c.set_u32(d + STATE, 0);
}

/// Their job (1000bc90): from a second and a half on, evenly.
fn job_hits(c: &mut Ctx, task: u32, d: u32) {
    let s = hits::shares(d);
    if c.u32(d + STATE) == 0 {
        next(c, d, 1, 0x5a);
    }
    if c.u32(d + STATE) == 1 && !waits(c, d + WAITS) {
        let left = c.u32(s.left) as i32;
        match hits::FRAMES.checked_div(left) {
            Some(every) => c.set_u32(d + hits::EVERY, every as u32),
            None => c.gap("Total Annihilation with two hits a target (the file then divides by none)"),
        }
        next(c, d, 11, 0);
    }
    if c.u32(d + STATE) == 11 && !waits(c, d + WAITS) {
        let tgts = c.u32(d + hits::TARGETS);
        let k = one_of(c, &s, tgts);
        lands(c, target(tgts, k), 6);
        counted(c, s.left);
        if waits(c, s.left) {
            one_less(c, &s, tgts, k);
            let every = c.u32(d + hits::EVERY);
            c.set_u32(d + WAITS, every);
        } else {
            gone(c, task, d, GONE);
        }
    }
    counted(c, d + WAITS);
}

/// The missiles' volley: how long it goes on, how many it has sent, the targets, the shake, where they leave from in its matrix;
/// the missiles (sixteen at a time); the attacker's facing, the place on it, the matrix; the sound.
mod volley {
    pub const LEFT: u32 = 0x20;
    pub const SENT: u32 = 0x24;
    pub fn shares(d: u32) -> super::Shares {
        super::Shares { left: d + 0x28, each: d + 0x2c, share: d + 0x38 }
    }
    pub const CHR: u32 = 0x44;
    pub const TARGETS: u32 = 0x48;
    pub const SHAKE: u32 = 0x4c;
    pub const FROM: u32 = 0x50;
    pub const MISSILES: u32 = 0x60;
    pub const MISSILE_SIZE: u32 = 0x860;
    pub const MISSILES_COUNT: u32 = 16;
    pub const FACING: u32 = 0x8660;
    pub const PLACE: u32 = 0x868c;
    pub const MATRIX: u32 = 0x86d0;
    pub const SOUND: u32 = 0x881c;
}

/// 1000ba40.
fn volley_starts(c: &mut Ctx, d: u32, tgts: u32, shake: u32) {
    let f = c.eg.layout.file;
    c.task_add(d, VOLLEY_JOB, d);
    let handle = c.u32(ATTACKER + HANDLE);
    on_element(c, d + volley::PLACE, handle, MOUTH_ELEMENT);
    c.node_init(d + volley::FACING, Class::IVec, f.roots[0]);
    c.facing_angles(ATTACKER, d + volley::FACING + node::VALUE);
    stands(c, d + volley::MATRIX, d + volley::PLACE, d + volley::FACING, f.parts_scale);
    c.set_vec(d + volley::FROM, [0.0, 20.0, 30.0, 1.0]);
    for k in 0..volley::MISSILES_COUNT {
        c.set_u32(d + volley::MISSILES + k * volley::MISSILE_SIZE + STATE, FREE);
    }
    shares_init(c, &volley::shares(d), tgts);
    c.set_u32(d + volley::SHAKE, shake);
    c.set_u32(d + volley::TARGETS, tgts);
    c.set_u32(d + volley::CHR, ATTACKER);
    c.set_u32(d + volley::SENT, 0);
    next(c, d, 0, 0x14);
}

/// Its job (1000b640): a missile every four to eleven frames, on one side and the other; as many as there are hits by the hits
/// each target has left, any more at random.
fn job_volley(c: &mut Ctx, task: u32, d: u32) {
    let s = volley::shares(d);
    if c.u32(d + STATE) == 0 && !waits(c, d + WAITS) {
        let f = c.eg.layout.file;
        let n = d + volley::SOUND;
        c.se_init(n, f.roots[0], f.parts_mat, f.parts_place, f.oef2, 1);
        c.sound_starts(n);
        // (Heard wherever it is.)
        let flags = c.u32(n + 0x2c) | 6;
        c.set_u32(n + 0x2c, flags);
        c.set_u32(d + volley::LEFT, 0x70);
        next(c, d, 11, 0);
    }
    let sent = c.u32(d + volley::SENT);
    let missile = d + volley::MISSILES + (sent & 15) * volley::MISSILE_SIZE;
    if c.u32(d + STATE) == 11 && !waits(c, d + WAITS) && c.u32(missile + STATE) == FREE {
        let tgts = c.u32(d + volley::TARGETS);
        let any = random(c) as i32;
        let hits = waits(c, s.left);
        let k = if hits {
            let k = one_of(c, &s, tgts);
            counted(c, s.left);
            k
        } else {
            (any % count(c, tgts) as i32) as u32
        };
        let from = placed(c, d + volley::MATRIX, c.vec(d + volley::FROM));
        random_unit(c);
        let side = ((sent & 1) * 2).wrapping_sub(1);
        let shake = c.u32(d + volley::SHAKE);
        missile_starts(c, missile, from, [side, target(tgts, k), d + volley::MATRIX, shake]);
        c.set_u32(d + volley::SENT, sent.wrapping_add(1));
        if waits(c, d + volley::LEFT) {
            if hits {
                one_less(c, &s, tgts, k);
            }
            let after = random(c) as i32 % 8 + 4;
            c.set_u32(d + WAITS, after as u32);
        } else {
            c.set_u32(d + STATE, OVER);
        }
    }
    if c.u32(d + STATE) == OVER {
        let mut missiles =
            (0..volley::MISSILES_COUNT).map(|k| d + volley::MISSILES + k * volley::MISSILE_SIZE);
        if missiles.all(|m| c.u32(m + STATE) & FREE != 0) {
            unlinks(c, d, &[volley::PLACE, volley::FACING, volley::MATRIX]);
            gone(c, task, d, GONE);
        }
    }
    counted(c, d + volley::LEFT);
    counted(c, d + WAITS);
}

/// A missile: which side it leaves by, how fast it goes (before that, how far it falls), how much of its heading it keeps, its
/// target's character, the shake, where that is; its place, its speed added to it, its fall added to that; its heading; how it
/// rolls and by how much; its scale and matrix; the burst, the model, its smoke's task.
mod missile {
    pub const SIDE: u32 = 0x20;
    pub const FAST: u32 = 0x24;
    pub const KEEPS: u32 = 0x28;
    pub const CHR: u32 = 0x2c;
    pub const SHAKE: u32 = 0x30;
    pub const TO: u32 = 0x34;
    pub const PLACE: u32 = 0x44;
    pub const SCALE: u32 = 0x70;
    pub const SPEED: u32 = 0x9c;
    pub const FALL: u32 = 0xc8;
    pub const ROLL: u32 = 0xf4;
    pub const ROLLS: u32 = 0x120;
    pub const MATRIX: u32 = 0x14c;
    pub const HEADING: u32 = 0x298;
    pub const BURST: u32 = 0x3f0;
    pub const MODEL: u32 = 0x4f0;
    pub const SMOKE: u32 = 0x520;
    pub const SIZE: f32 = f32::from_bits(0x39b2_4207);
    pub const BURST_PART: u32 = 5;
}

/// 1000b1a0: a missile thrown out of the attacker.
fn missile_starts(c: &mut Ctx, d: u32, from: [f32; 4], [side, chr, by, shake]: [u32; 4]) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(d, MISSILE_JOB, d);
    c.vec_init(d + missile::PLACE, Class::Vec, root, from);
    let x = random_unit(c) * 4.0 * 2.0 - 12.0;
    let y = (random_unit(c) - 0.99) * 1.3 + 0.7;
    let z = (random_unit(c) - 0.99) * 5.0 - 2.0;
    let speed = placed(c, by, [x, y, z, 0.0]);
    c.vec_init(d + missile::SPEED, Class::AddVec, d + missile::PLACE, speed);
    c.vec_init(d + missile::FALL, Class::AddVec, d + missile::SPEED, [0.0, 0.1, 0.0, 0.0]);
    heading_init(c, d + missile::HEADING, d + missile::PLACE, d + missile::SPEED);
    angles_init(c, d + missile::ROLL, Class::IVec, root, [0x8000, 0, 0]);
    angles_init(c, d + missile::ROLLS, Class::AddIVec, d + missile::ROLL, [0xffff_fc00, 0, 0]);
    scale_init(c, d + missile::SCALE, missile::SIZE);
    let matrix = d + missile::MATRIX;
    c.std_mat_init(matrix, root, d + missile::HEADING, f.parts_place, d + missile::ROLL, d + missile::SCALE);
    let model = relocate::oef2_get(&c.e.space, f.oef2, 4, 0);
    c.omd_init(d + missile::MODEL, f.roots[1], matrix, model, 0x8080_8080);
    c.set_u32(d + missile::SHAKE, shake);
    c.set_u32(d + missile::CHR, chr);
    c.set_u32(d + missile::SIDE, side);
    c.set_u32(d + STATE, 0);
}

fn long(v: [f32; 4]) -> f32 {
    f64::from(v[1] * v[1] + v[0] * v[0] + v[2] * v[2]).sqrt() as f32
}

/// Its job (1000ab90): it turns over, falls a way, lights its engine and goes for its target, a quarter more toward it each frame.
fn job_missile(c: &mut Ctx, task: u32, d: u32) {
    let speed = d + missile::SPEED + node::VALUE;
    let rolls = d + missile::ROLLS + node::VALUE;
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
    }
    if c.u32(d + STATE) == 1 && c.u32(d + missile::ROLL + node::VALUE) as i32 <= 0x4000 {
        c.set_u32(rolls, 0);
        let side = c.u32(d + missile::SIDE);
        c.set_u32(rolls + 4, side << 13);
        c.set_f32(d + missile::FALL + node::VALUE + 4, -0.25);
        let falls = random_unit(c) - 0.5;
        c.set_f32(d + missile::FAST, falls);
        c.set_u32(d + STATE, 0x11);
    }
    if c.u32(d + STATE) == 0x11 && c.f32(speed + 4) < -c.f32(d + missile::FAST) {
        lights_engine(c, d);
        c.set_u32(d + STATE, 0x21);
        counted(c, d + WAITS);
        return;
    }
    if c.u32(d + STATE) == 0x21 && !homes(c, d) {
        c.set_u32(d + STATE, 0x50);
    }
    if c.u32(d + STATE) == 0x51 && !waits(c, d + WAITS) {
        c.set_u32(d + missile::SMOKE + STATE, ENDS);
        c.set_u32(d + STATE, ENDS);
    }
    match c.u32(d + STATE) {
        0x50 => {
            bursts(c, d);
            next(c, d, 0x51, 0x14);
        }
        ENDS if part_over(c, d + missile::BURST) && c.u32(d + missile::SMOKE + STATE) & FREE != 0 => {
            unlinks(
                c,
                d,
                &[missile::MATRIX, missile::ROLL, missile::SCALE, missile::HEADING, missile::PLACE],
            );
            gone(c, task, d, FREE);
        }
        _ => {}
    }
    counted(c, d + WAITS);
}

/// Its target's place taken, a push the way it points, its smoke from now on.
fn lights_engine(c: &mut Ctx, d: u32) {
    let speed = d + missile::SPEED + node::VALUE;
    let to = aimed_at(c, c.u32(d + missile::CHR));
    c.set_vec(d + missile::TO, to);
    let size = c.f32(d + missile::SCALE + node::VALUE + 0xc);
    let push = placed(c, d + missile::MATRIX, [0.0, -12.0 / size, 0.0, 0.0]);
    let v = c.vec(speed);
    c.set_f32(speed, v[0] + push[0]);
    c.set_f32(speed + 8, v[2] + push[2]);
    let v = c.vec(speed);
    let fast = f64::from(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f32;
    c.set_f32(d + missile::FAST, fast);
    c.set_f32(d + missile::KEEPS, 1.0);
    smoke_starts(c, d + missile::SMOKE, d + missile::MATRIX);
}

/// It goes for its target, faster and faster; false: it is there, or past it.
fn homes(c: &mut Ctx, d: u32) -> bool {
    let speed = d + missile::SPEED + node::VALUE;
    let fast = c.f32(d + missile::FAST) + 0.7;
    c.set_f32(d + missile::FAST, fast);
    let (to, at) = (c.vec(d + missile::TO), c.vec(d + missile::PLACE + node::VALUE));
    let way = std::array::from_fn(|k| to[k] - at[k]);
    let far = long(way);
    let way = vu0_normalize(way);
    let goes = vu0_normalize(c.vec(speed));
    let ahead = way[0] * goes[0] + way[1] * goes[1] + way[2] * goes[2];
    if ahead < 0.0 || far <= 15.0 {
        return false;
    }
    let keeps = c.f32(d + missile::KEEPS);
    c.set_f32(d + missile::KEEPS, keeps * 0.75);
    c.set_f32(d + missile::HEADING + way::TURNS, 1.0 - keeps);
    let turned = vu0_normalize(std::array::from_fn(|k| goes[k] * 0.75 + way[k] * 0.25));
    for k in 0..3 {
        c.set_f32(speed + 4 * k as u32, turned[k] * fast);
    }
    true
}

/// The missile gone, a burst in its place, the screen shaken the more the greater it is.
fn bursts(c: &mut Ctx, d: u32) {
    c.omd_end(d + missile::MODEL);
    let model = c.u32(d + missile::MODEL + 0x20);
    c.e.render.push(RenderCall::Destroy { object: model, ref_index: 0 });
    c.unlink(d + missile::FALL);
    c.set_vec(d + missile::SPEED + node::VALUE, [0.0; 4]);
    c.unlink(d + missile::ROLLS);
    let size = d + missile::SCALE + node::VALUE + 0xc;
    let by = ((random_unit(c) - 0.99) * 0.8 + 0.4) * 1000.0 * c.f32(size);
    c.set_f32(size, by);
    c.part_in(d + missile::BURST, d + missile::MATRIX, missile::BURST_PART);
    let shake = c.u32(d + missile::SHAKE);
    let down = by * 3.0;
    shakes_by(c, shake, [by, down - by, down, by * 7.0 - down], 20.0, false);
}

/// This file's EgoMovMat (10004b80): a matrix that turns to where a speed goes, not at all until told. Its last word is that speed.
fn heading_init(c: &mut Ctx, n: u32, place: u32, speed: u32) {
    let scale = c.eg.layout.file.parts_scale;
    way_init(c, n, place, scale, speed);
    c.set_f32(n + way::TURNS, 0.0);
}

/// Its run (10004ca0), its children run.
pub fn heading_run(c: &mut Ctx, n: u32, frame: u8) {
    let (place, speed) = (c.u32(n + mat::PLACE_NODE), c.u32(n + way::to(387)));
    c.run_node(place, frame);
    c.run_node(speed, frame);
    let ahead = vu0_normalize(c.vec(speed + node::VALUE)).map(|v| v * -1.0);
    let rows = [0x00, 0x10, 0x20].map(|r| n + mat::ROWS + r);
    let (turns, was) = (c.f32(n + way::TURNS), c.vec(rows[2]));
    let ahead = vu0_normalize(std::array::from_fn(|k| ahead[k] * turns + (1.0 - turns) * was[k]));
    let across = cross([0.0, 1.0, 0.0, 1.0], ahead);
    for (at, row) in rows.into_iter().zip([across, cross(ahead, across), ahead]) {
        c.set_vec(at, row);
    }
    let m = c.mat(n + mat::ROWS);
    c.set_mat(n + mat::WORLD, &m);
    let at = c.vec(place + node::VALUE);
    c.set_vec(n + mat::WORLD_PLACE, at);
}

/// A missile's smoke: how many places it has kept, its shape, the missile's matrix, the last four places; the puff it starts with:
/// place, scale, angles, matrix, part.
mod smoke {
    pub const KEPT: u32 = 0x20;
    pub const SHAPE: u32 = 0x24;
    pub const BY: u32 = 0x28;
    pub const RING: u32 = 0x2c;
    pub const PUFF: [u32; 5] = [0x6c, 0x98, 0xc4, 0xf0, 0x240];
    pub const PUFF_PART: u32 = 7;
    /// How many copies of the shape there are at most, and what they lose from one to the next, in strength and size; the colour
    /// they have and the one they go to over fifteen of them; their size.
    pub const COPIES: usize = 16;
    pub const LESS: f32 = f32::from_bits(0x3d3f_258c);
    pub const COLOUR: [f32; 4] = [128.0, 110.0, 60.0, 64.0];
    pub const COLOUR_TO: [f32; 4] = [128.0, 0.0, 0.0, 0.0];
    pub const SIZE: f32 = 0.2;
}

/// 1000a8e0.
fn smoke_starts(c: &mut Ctx, d: u32, by: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, angles, matrix, part] = smoke::PUFF.map(|n| d + n);
    c.task_add(d, SMOKE_JOB, d);
    let at = c.vec(by + mat::WORLD_PLACE);
    c.vec_init(place, Class::Vec, root, at);
    let size = c.vec(c.u32(by + mat::SCALE_NODE) + node::VALUE);
    c.vec_init(scale, Class::Vec, root, [size[0], size[1], size[2], size[3] * 350.0]);
    let turned = c.ints(c.u32(by + mat::ANGLE_NODE) + node::VALUE);
    angles_init(c, angles, Class::IVec, root, [turned[0].wrapping_add(0x8000), turned[1], turned[2]]);
    stands(c, matrix, place, angles, scale);
    c.part_in(part, matrix, smoke::PUFF_PART);
    c.set_u32(d + smoke::BY, by);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, 0);
    c.set_u32(d + smoke::SHAPE, shape);
    c.set_u32(d + STATE, 0);
}

/// Its job (10009c20): the missile's last places kept, and copies of its shape along them.
fn job_smoke(c: &mut Ctx, task: u32, d: u32) {
    let by = c.u32(d + smoke::BY);
    let frame = c.u8(c.eg.layout.file.frame);
    c.run_node(by, frame);
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + smoke::KEPT, 0);
        c.set_u32(d + STATE, 1);
    }
    let [place, scale, angles, matrix, part] = smoke::PUFF;
    match c.u32(d + STATE) {
        1 => {
            let kept = c.u32(d + smoke::KEPT);
            let newest = 3 - (kept & 3);
            let at = c.vec(by + mat::WORLD_PLACE);
            c.set_vec(d + smoke::RING + newest * 0x10, at);
            c.set_u32(d + smoke::KEPT, kept + 1);
            if 1 < kept + 1 {
                smoke_draw(c, d, newest);
            }
        }
        ENDS if part_over(c, d + part) => {
            unlinks(c, d, &[matrix, angles, scale, place]);
            c.e.render.push(RenderCall::Destroy { object: d, ref_index: 0 });
            gone(c, task, d, FREE);
        }
        _ => {}
    }
}

/// The copies' places along the missile's last places, from the newest: one a unit back, each next one less far, as they shrink.
fn along(ring: [[f32; 4]; 4], newest: usize, kept: u32) -> Vec<[f32; 4]> {
    let sub = |a: [f32; 4], b: [f32; 4]| -> [f32; 4] { std::array::from_fn(|k| a[k] - b[k]) };
    // (The oldest one kept.)
    let end = if 4 < kept { newest } else { 0 };
    let mut from = ring[newest];
    let mut out = vec![from];
    let mut at = (newest + 1) & 3;
    let mut to = ring[at];
    let mut way = sub(to, from);
    let mut far = long(way);
    let (mut reached, mut into, mut step) = (far, 1.0f32, 1.0f32);
    for _ in 1..smoke::COPIES {
        step -= smoke::LESS;
        if step <= 0.0 {
            break;
        }
        while reached < step {
            at = (at + 1) & 3;
            if at == end {
                return out;
            }
            from = to;
            to = ring[at];
            way = sub(to, from);
            into -= far;
            far = long(way);
            reached += far;
        }
        let part = into / far;
        reached -= step;
        into += step;
        out.push(std::array::from_fn(|k| from[k] + way[k] * part));
    }
    out
}

fn smoke_draw(c: &mut Ctx, d: u32, newest: u32) {
    let f = c.eg.layout.file;
    let ring = std::array::from_fn(|k| c.vec(d + smoke::RING + 0x10 * k as u32));
    let places = along(ring, newest as usize, c.u32(d + smoke::KEPT));
    let mut base = c.mat(f.parts_mat + mat::WORLD);
    for k in [0, 5, 10] {
        base[k] *= smoke::SIZE;
    }
    let view = c.mat(f.view);
    let less: [f32; 4] = {
        let by = 1.0 / 15.0f32;
        std::array::from_fn(|k| by * (smoke::COLOUR[k] - smoke::COLOUR_TO[k]))
    };
    let (mut colour, mut size) = (smoke::COLOUR, 1.0f32);
    let sprites = places.into_iter().enumerate().map(|(n, at)| {
        if n != 0 {
            colour = std::array::from_fn(|k| colour[k] - less[k]);
            size -= smoke::LESS;
        }
        let mut matrix: Mat = IDENTITY;
        for k in [0, 1, 2, 4, 5, 6] {
            matrix[k] = base[k] * size;
        }
        matrix[12..16].copy_from_slice(&apply4(&view, at));
        FieldSprite {
            frame: 0,
            colour: colour.map(|v| v as i32 as u8),
            matrix,
            work_matrix: None,
            slot: n as u32,
            age: 0,
        }
    });
    let sprites = sprites.collect();
    let shape = c.u32(d + smoke::SHAPE);
    let first = shape.wrapping_add(c.u16(shape + 0x10) as i16 as i32 as u32);
    let blend = c.u8(first.wrapping_add(c.u32(first + 4)) + 4);
    c.e.render.push(RenderCall::ShapeField(Box::new(ShapeFieldDraw {
        object: d,
        ref_index: 0,
        shape,
        flags: 0x80,
        create: super::programs::blend_state(blend),
        sprites,
    })));
}

/// The two beams that meet: which burst comes next, the shake, the targets; the middle, the attacker's facing, the two's own
/// angles, the matrix there; the bursts, one after the other: place, scale, matrix, part; the sound; the element the threads leave
/// by; the beams' tasks.
mod beams {
    pub const NEXT: u32 = 0x20;
    pub const SHAKE: u32 = 0x24;
    pub const TARGETS: u32 = 0x28;
    pub const MIDDLE: u32 = 0x2c;
    pub const FACING: u32 = 0x160;
    pub const ASIDE: u32 = 0x18c;
    pub const MATRIX: u32 = 0x1b8;
    pub const PLACES: u32 = 0x58;
    pub const SCALES: u32 = 0xdc;
    pub const MATRICES: u32 = 0x304;
    pub const PARTS: u32 = 0x840;
    pub const ELEMENT: u32 = 0x6e8;
    pub const SOUND: u32 = 0xb40;
    pub const BOTH: [u32; 2] = [0xb80, 0x4b90];
    /// Where each one's line begins on the ground, and where its threads leave the element.
    pub const LINES: [[f32; 3]; 2] = [[-60.0, 0.0, 30.0], [-60.0, 0.0, -30.0]];
    pub const LEAVES: [[f32; 3]; 2] = [[9.5, 1.0, -10.5], [-9.5, 1.0, -10.5]];
    /// The bursts along the line, and the frames before each.
    pub const BURSTS: [f32; 3] = [-40.0, 10.0, 60.0];
    pub const BEFORE: [u32; 3] = [17, 9, 9];
}

/// 1000d000.
fn beams_start(c: &mut Ctx, d: u32, middle: [f32; 4], tgts: u32, shake: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(d, BEAMS_JOB, d);
    c.vec_init(d + beams::MIDDLE, Class::Vec, root, middle);
    c.node_init(d + beams::FACING, Class::IVec, root);
    c.facing_angles(ATTACKER, d + beams::FACING + node::VALUE);
    stands(c, d + beams::MATRIX, d + beams::MIDDLE, d + beams::FACING, f.parts_scale);
    angles_init(c, d + beams::ASIDE, Class::IVec, root, [0, 0x4000, 0]);
    let handle = c.u32(ATTACKER + HANDLE);
    bone_mat_init(c, d + beams::ELEMENT, handle, BEAMS_ELEMENT);
    for k in 0..2 {
        beam_starts(c, d + beams::BOTH[k], d + beams::MATRIX, d + beams::ELEMENT);
        let [x, y, z] = beams::LINES[k];
        let n = d + beams::BOTH[k] + beam::LINE;
        for (at, v) in [(line::AT, x), (line::AT + 4, y), (line::AT + 8, z), (line::GOES, 20.0)] {
            c.set_f32(n + at, v);
        }
        for (i, v) in beams::LEAVES[k].into_iter().enumerate() {
            c.set_f32(d + beams::BOTH[k] + beam::THREADS + cords::FROM + 0x2c + 4 * i as u32, v);
        }
    }
    c.set_u32(d + beams::TARGETS, tgts);
    c.set_u32(d + beams::SHAKE, shake);
    c.set_u32(d + STATE, 0);
}

/// Their job (1000c980): both under way, three bursts along the line they burn, then the last hits.
fn job_beams(c: &mut Ctx, task: u32, d: u32) {
    let tgts = c.u32(d + beams::TARGETS);
    let states = beams::BOTH.map(|n| c.u32(d + n + STATE));
    if c.u32(d + STATE) == 0x10 {
        c.set_u32(d + beams::NEXT, 0);
        next(c, d, 0x11, beams::BEFORE[0]);
    }
    if c.u32(d + STATE) == 0x12 && !waits(c, d + WAITS) {
        for k in 0..count(c, tgts) {
            lands(c, target(tgts, k), 0);
        }
        c.set_u32(d + STATE, ENDS);
    }
    match c.u32(d + STATE) {
        0 if states.iter().all(|&s| 0x10 < s) => c.set_u32(d + STATE, 0x10),
        0x11 if !waits(c, d + WAITS) => {
            burst_on_line(c, d);
            let k = c.u32(d + beams::NEXT) + 1;
            c.set_u32(d + beams::NEXT, k);
            if 2 < k {
                next(c, d, 0x12, 5);
            } else {
                for k in 0..count(c, tgts) {
                    flinches(c, target(tgts, k));
                }
                c.set_u32(d + WAITS, beams::BEFORE[k as usize]);
            }
        }
        ENDS if states[0] & states[1] & FREE != 0 => {
            unlinks(c, d, &[beams::ELEMENT, beams::ASIDE, beams::MATRIX, beams::MIDDLE, beams::FACING]);
            gone(c, task, d, FREE);
        }
        _ => {}
    }
    counted(c, d + WAITS);
}

fn burst_on_line(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let k = c.u32(d + beams::NEXT);
    let [place, scale] = [beams::PLACES, beams::SCALES].map(|n| d + n + k * 0x2c);
    let at = placed(c, d + beams::MATRIX, [beams::BURSTS[k as usize], 0.0, 0.0, 1.0]);
    c.vec_init(place, Class::Vec, f.roots[0], at);
    let size = if k < 2 { (random_unit(c) * 0.3 + 0.0) * 0.8 } else { f32::from_bits(0x3ef5_c290) };
    scale_init(c, scale, size);
    let matrix = d + beams::MATRICES + k * 0x14c;
    stands(c, matrix, place, f.parts_angles, scale);
    c.part_in(d + beams::PARTS + k * 0x100, matrix, 0);
    let (across, down) = (size * 3.0, size * 12.0);
    let shake = c.u32(d + beams::SHAKE);
    shakes_by(c, shake, [across, size * 8.0 - across, down, size * 20.0 - down], 25.0, false);
    if k == 0 {
        sound(c, d + beams::SOUND, d + beams::MIDDLE, 2);
    }
}

/// One beam: a second wait; the line's points, the light on its tip: scale, matrix, part; the line, what flies up from it, its
/// tip; the threads' task.
mod beam {
    pub const LINE_WAITS: u32 = 0x20;
    pub const POINTS: u32 = 0x38;
    pub const LIGHT: [u32; 3] = [0x438, 0x464, 0x5b0];
    pub const LIGHT_PART: u32 = 1;
    pub const LINE: u32 = 0x6b0;
    pub const SPARKS: u32 = 0x730;
    pub const TIP: u32 = 0xb2c;
    pub const THREADS: u32 = 0xba0;
}

/// An EgoLzrMv's, a line drawn over the ground: the ring of points (the first, how many it holds, a point's size; where the next
/// goes, how many there are, the oldest); where it is, how it goes in a frame, its angles, how they turn in a frame, the matrix it
/// is in, its width, whether it goes on, whether it can.
mod line {
    pub const POINTS: u32 = 0x1c;
    pub const HOLDS: u32 = 0x20;
    pub const POINT_SIZE: u32 = 0x22;
    pub const PUT: u32 = 0x24;
    pub const COUNT: u32 = 0x26;
    pub const OLDEST: u32 = 0x28;
    pub const AT: u32 = 0x2c;
    pub const GOES: u32 = 0x3c;
    pub const ANGLES: u32 = 0x4c;
    pub const TURNS: u32 = 0x5c;
    pub const MATRIX: u32 = 0x6c;
    pub const WIDTH: u32 = 0x70;
    pub const ON: u32 = 0x7a;
    pub const CAN: u32 = 0x7c;
    /// The points it lays a frame.
    pub const EACH: u32 = 4;
}

/// 1000c6e0.
fn beam_starts(c: &mut Ctx, d: u32, matrix: u32, element: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(d, BEAM_JOB, d);
    let n = d + beam::LINE;
    c.node_init(n, Class::LzrMv, root);
    for (at, v) in [
        (line::POINTS, d + beam::POINTS),
        (line::HOLDS, 0x10_0040),
        (line::PUT, 0),
        (line::OLDEST, 0),
        (line::MATRIX, matrix),
        (0x74, 0),
        (0x78, 0),
        (line::CAN, 0x1_0001),
    ] {
        c.set_u32(n + at, v);
    }
    for k in 0..3 {
        c.set_u32(n + line::ANGLES + 4 * k, 0);
    }
    c.set_f32(n + line::AT + 0xc, 1.0);
    c.set_f32(n + line::WIDTH, 1.0);
    let sides = random(c);
    for (k, side) in [sides & 2, sides >> 1 & 2].into_iter().enumerate() {
        let turn = ((random(c) & 0x1000) + 0x1800) as i32 * (1 - side as i32);
        c.set_u32(n + line::TURNS + 4 * k as u32, turn as u32);
    }
    c.set_u32(n + line::TURNS + 8, 0);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, 1);
    let s = d + beam::SPARKS;
    c.node_init(s, Class::Lzr, f.roots[1]);
    c.set_u8(s + sparks::WANTED, 0);
    c.set_f32(s + 0x3e0, 1.0);
    c.set_f32(s + 0x3e4, 1.0);
    for (at, v) in [(0x3f0, 0), (0x3f4, 0), (sparks::COUNT, 0), (sparks::LINE, n), (0x3ec, shape)] {
        c.set_u32(s + at, v);
    }
    let tip = d + beam::TIP;
    c.node_init(tip, Class::LinePos, root);
    c.set_u32(tip + 0x2c, n);
    c.set_u32(tip + 0x30, 0);
    let [scale, light, _] = beam::LIGHT.map(|n| d + n);
    scale_init(c, scale, 0.5);
    stands(c, light, tip, f.parts_angles, scale);
    cords_start(c, d + beam::THREADS, tip, element);
    c.set_u32(d + STATE, 0);
}

/// Its job (1000c4a0): a light at its tip once its threads are down, the line drawn from there, until the threads are over.
fn job_beam(c: &mut Ctx, task: u32, d: u32) {
    let threads = c.u32(d + beam::THREADS + STATE);
    let [scale, light, part] = beam::LIGHT.map(|n| d + n);
    let on = d + beam::LINE + line::ON;
    let wanted = d + beam::SPARKS + sparks::WANTED;
    if c.u32(d + STATE) == 0 && 0x50 <= threads {
        c.part_in(part, light, beam::LIGHT_PART);
        next(c, d, 0x11, 8);
    }
    if c.u32(d + STATE) == 0x11 && !waits(c, d + WAITS) {
        c.set_u16(on, 1);
        next(c, d, 0x41, 0);
        c.set_u32(d + beam::LINE_WAITS, 4);
    }
    if c.u32(d + STATE) == 0x44 && !waits(c, d + WAITS) {
        c.set_u32(d + STATE, ENDS);
    }
    match c.u32(d + STATE) {
        first @ 0x41..=0x43 => {
            if first == 0x41 && 0x7f < threads {
                part_fades_in(c, part, [1.0, 1.0, 1.0, 0.0], 8);
                c.set_u32(d + STATE, 0x42);
            }
            if first != 0x43 && 0x41 < c.u32(d + STATE) && (c.u16(part + 0xe4) as i16) < 1 {
                c.set_u16(on, 0);
                let state = c.u32(d + STATE) + 1;
                c.set_u32(d + STATE, state);
            }
            if !waits(c, d + beam::LINE_WAITS) {
                if !waits(c, d + WAITS) {
                    let more = c.u8(wanted).wrapping_add(3);
                    c.set_u8(wanted, more);
                    c.set_u32(d + WAITS, 2);
                }
                if 0x2f < c.u8(wanted) {
                    let state = c.u32(d + STATE) + 1;
                    next(c, d, state, 10);
                }
            }
        }
        ENDS if threads & FREE != 0 && part_over(c, part) => {
            c.unlink(light);
            c.unlink(scale);
            unlinks(c, d, &[beam::TIP, beam::SPARKS, beam::LINE]);
            gone(c, task, d, FREE);
        }
        _ => {}
    }
    counted(c, d + WAITS);
    counted(c, d + beam::LINE_WAITS);
}

/// A beam's threads, two of them: their pool and emitter, the point they leave by, the matrix there (scale, angles, matrix) and its
/// light, what they go to.
mod cords {
    pub const POOL: u32 = 0x20;
    pub const SCALE: u32 = 0x30d0;
    pub const ANGLES: u32 = 0x30fc;
    pub const MATRIX: u32 = 0x3128;
    pub const FROM: u32 = 0x3274;
    pub const CAST: u32 = 0x32c0;
    pub const AIM: u32 = 0x3320;
    pub const LIGHT: u32 = 0x3370;
    pub const LIGHT_PART: u32 = 1;
    pub const VALUES: u32 = 0x1001_1d80;
    pub const TO: [f32; 3] = [100.0, 1.0, 5.0];
}

/// 1000c150.
fn cords_start(c: &mut Ctx, d: u32, tip: u32, element: u32) {
    let root = c.eg.layout.file.roots[0];
    c.task_add(d, BEAM_THREADS_JOB, d);
    aim_init(c, d + cords::AIM, tip, cords::TO);
    c.node_init(d + cords::FROM, Class::RtPos2, root);
    c.set_vec(d + cords::FROM + 0x2c, [0.0, 0.0, 0.0, 1.0]);
    c.set_u32(d + cords::FROM + 0x3c, element);
    angles_init(c, d + cords::ANGLES, Class::IVec, root, [0; 3]);
    scale_init(c, d + cords::SCALE, 0.4);
    stands(c, d + cords::MATRIX, d + cords::FROM, d + cords::ANGLES, d + cords::SCALE);
    c.part_in(d + cords::LIGHT, d + cords::MATRIX, cords::LIGHT_PART);
    let nodes = CastNodes {
        from: d + cords::FROM,
        by: element,
        target: d + cords::AIM,
        pool: d + cords::POOL,
        values: cords::VALUES,
    };
    cast_init(c, d + cords::CAST, nodes, [2, 0x80], AS_IT_GOES);
    c.set_u32(d + STATE, 0);
}

/// Their job (1000bf10): down at the line's tip, ten frames more, then they fade.
fn job_beam_threads(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 0x10);
    }
    if c.u32(d + STATE) == 0x10 && cast_arrived(c, d + cords::CAST).is_some() {
        next(c, d, 0x51, 10);
    }
    if c.u32(d + STATE) == 0x51 && !waits(c, d + WAITS) {
        part_fades_in(c, d + cords::LIGHT, [1.0, 1.0, 1.0, 0.0], 8);
        next(c, d, 0x81, 8);
    }
    if c.u32(d + STATE) == 0x81 {
        let strength = cast_strength(d + cords::CAST);
        let v = c.f32(strength) - 0.125;
        c.set_f32(strength, v);
        if !waits(c, d + WAITS) {
            c.set_u32(d + STATE, ENDS);
        }
    }
    if c.u32(d + STATE) == ENDS && part_over(c, d + cords::LIGHT) {
        cast_end(c, d + cords::CAST);
        unlinks(c, d, &[cords::FROM, cords::MATRIX, cords::SCALE, cords::ANGLES, cords::AIM]);
        gone(c, task, d, FREE);
    }
    counted(c, d + WAITS);
}

/// Where the line is, `out` across from its middle and turned by its angles, on the ground.
fn on_line(c: &Ctx, n: u32, out: f32) -> [f32; 3] {
    let angles = c.ints(n + line::ANGLES);
    let mut m = super::ego::turn(0, [angles[0], angles[1], angles[2]]).unwrap_or(IDENTITY);
    m[12..16].copy_from_slice(&c.vec(n + line::AT));
    let m = mul(&c.mat(c.u32(n + line::MATRIX) + mat::WORLD), &m);
    let p = apply4(&m, [5.0, out, 0.0, 1.0]);
    [p[0], c.f32(c.eg.layout.file.ground), p[2]]
}

/// EgoLzrMv's run (10004940), its children run: four more points a frame, the oldest given up for them.
pub fn line_run(c: &mut Ctx, n: u32, frame: u8) {
    c.run_node(c.u32(n + line::MATRIX), frame);
    if c.f32(n + line::WIDTH) < 0.0 {
        c.set_f32(n + line::WIDTH, 0.0);
    }
    if c.u16(n + line::ON) == 0 || c.held() || c.u16(n + line::CAN) == 0 {
        return;
    }
    let (holds, size) = (u32::from(c.u16(n + line::HOLDS)), u32::from(c.u16(n + line::POINT_SIZE)));
    let goes: [f32; 3] = std::array::from_fn(|k| c.f32(n + line::GOES + 4 * k as u32) * 0.25);
    let turns: [i32; 3] = std::array::from_fn(|k| c.u32(n + line::TURNS + 4 * k as u32) as i32 / 4);
    let mut put = u32::from(c.u16(n + line::PUT));
    for _ in 0..line::EACH {
        let [x, y, z] = on_line(c, n, 15.0);
        let width = c.f32(n + line::WIDTH);
        c.set_vec(c.u32(n + line::POINTS) + put * size, [x, y, z, width]);
        put = (put + 1) % holds;
        for k in 0..3 {
            let at = n + 4 * k as u32;
            let v = c.f32(at + line::AT) + goes[k];
            c.set_f32(at + line::AT, v);
            let v = (c.u32(at + line::ANGLES) as i32).wrapping_add(turns[k]);
            c.set_u32(at + line::ANGLES, v as u32);
        }
    }
    c.set_u16(n + line::PUT, put as u16);
    let count = u32::from(c.u16(n + line::COUNT));
    if count < holds {
        c.set_u16(n + line::COUNT, (count + line::EACH).min(holds) as u16);
    } else {
        c.set_u16(n + line::OLDEST, put as u16);
    }
}

/// EgoLinePos's run (10003680), its children run: the line's newest point, or where it will begin.
pub fn tip_run(c: &mut Ctx, n: u32, frame: u8) {
    let of = c.u32(n + 0x2c);
    c.run_node(of, frame);
    let count = u32::from(c.u16(of + line::COUNT));
    let at = if count == 0 {
        on_line(c, of, 10.0)
    } else {
        let holds = u32::from(c.u16(of + line::HOLDS));
        let newest = (u32::from(c.u16(of + line::OLDEST)) + count - 1) % holds;
        let p = c.vec(c.u32(of + line::POINTS) + newest * u32::from(c.u16(of + line::POINT_SIZE)));
        [p[0], p[1], p[2]]
    };
    c.set_vec(n + node::VALUE, [at[0], at[1], at[2], 1.0]);
}

/// An EgoLzr's: its line, how many sparks it should have (in a byte), how many it has.
mod sparks {
    pub const LINE: u32 = 0x3dc;
    pub const WANTED: u32 = 0x3e8;
    pub const COUNT: u32 = 0x3f8;
    pub const MOST: u32 = 0x30;
}

/// EgoLzr's run (100037a0), its children run. The strip it lays on the ground goes to the PS2's own path (0x4d0: a6b710), and its
/// sparks are only worked out: neither is seen in the remaster. What is left of them is the four numbers each new one draws.
pub fn sparks_run(c: &mut Ctx, n: u32, frame: u8) {
    c.run_node(c.u32(n + sparks::LINE), frame);
    let (wanted, count) = (u32::from(c.u8(n + sparks::WANTED)), c.u32(n + sparks::COUNT));
    if count < wanted && wanted < sparks::MOST {
        for _ in 0..(wanted - count) * 4 {
            random(c);
        }
        c.set_u32(n + sparks::COUNT, wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smoke_keeps_to_the_way_the_missile_came() {
        // Four places two apart, the newest first in the ring's second slot.
        let at = |x: f32| [x, 0.0, 0.0, 1.0];
        let ring = [at(2.0), at(8.0), at(6.0), at(4.0)];
        let places = along(ring, 1, 8);
        assert_eq!(places[0], at(8.0));
        assert!(places.windows(2).all(|w| w[1][0] < w[0][0] && w[0][0] - w[1][0] <= 1.0));
        // (Each lies as far on as the size of the one before it, but its own is what the way has less: the last one may be past the
        // oldest place, by less than a unit.)
        assert!(places.iter().all(|p| 1.0 < p[0]) && places.iter().any(|p| p[0] < 3.0));
        // With two places kept there is no more than the way between them.
        let ring = [at(0.0), at(0.0), at(8.0), at(6.5)];
        assert_eq!(along(ring, 2, 2).len(), 2);
    }
}
