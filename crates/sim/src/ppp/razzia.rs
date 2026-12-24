//! 0512 Razzia: Sandy's two arms light up, she dashes at her target and cuts it crosswise; each arm draws a trail.
//!
//! Decompile: work/magic/ego/own_512.c.

use super::ego::{Class, Ctx, mat, node, sub4};
use super::ego_files::on_the_ground;
use super::ego_walk::*;
use super::rcef::{cross, vu0_normalize};
use super::{RenderCall, ShapeDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, mul};

pub const TASK: u32 = 0x100c_72b0;
pub const JOB: u32 = 0x1000_9620;
/// The first task's: its state, the frames since it began, the frames it waits.
const STATE: u32 = 0x18;
const FRAMES: u32 = 0x4c;
const WAITS: u32 = 0x50;
/// The other tasks' frames to wait (the arms' and the dash's, and the attacker's motions', count the first; the rest the second).
const FIRST: u32 = 0x1c;
const SECOND: u32 = 0x20;
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// The first task's: the targets and the first's character, the attacker's.
const TARGETS: u32 = 0x5c;
const TARGET: u32 = 0x78;
const ATTACKER: u32 = 0x54c;
/// The attacker's place, scale, angles and matrix; the target's; the attacker's arms.
const PLACE: u32 = 0x5e4;
const SCALE: u32 = 0x610;
const ANGLES: u32 = 0x694;
const MATRIX: u32 = 0x6c0;
const TARGET_PLACE: u32 = 0x63c;
const TARGET_SCALE: u32 = 0x668;
const TARGET_MATRIX: u32 = 0x80c;
const ARMS: [(u32, u32); 2] = [(0x958, 0x58), (0xaac, 0x8c)];
const SOUND: u32 = 0xc00;
const COLOURS: u32 = 0x1034_a1c0;

/// Its tasks, in its memory: the attacker's motions, each arm's light and trail, the dash, the two cuts, the hit.
const MOVES: u32 = 0xc38;
pub const MOVES_JOB: u32 = 0x1000_7420;
const LIGHTS: [u32; 2] = [0xcc0, 0xfc0];
pub const LIGHTS_JOB: u32 = 0x1000_7660;
const TRAILS: [u32; 2] = [0x12c0, 0x15c4];
pub const TRAILS_JOB: u32 = 0x1000_7a40;
const DASHES: u32 = 0x18d0;
pub const DASHES_JOB: u32 = 0x1000_88b0;
const CUTS: [u32; 2] = [0x1bc0, 0x2120];
pub const CUTS_JOB: u32 = 0x1000_8b60;
const HITS: u32 = 0x2680;
pub const HITS_JOB: u32 = 0x1000_8fc0;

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

/// 100073e0: sound `index` of the file's at a place, begun.
fn sound(c: &mut Ctx, n: u32, place: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, place, f.oef2, index);
    c.sound_starts(n);
}

/// 0512's job (10009620).
pub fn job(c: &mut Ctx, task: u32, d: u32) {
    // A state that says so goes on into the next in the same frame.
    loop {
        match c.u32(d + STATE) {
            0 => {
                begins(c, d);
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                for k in 0..2 {
                    lights(c, d + LIGHTS[k], d + ARMS[k].0, k as i32);
                }
                c.set_u32(d + STATE, 11);
                c.set_u32(d + MOVES + STATE, 0);
                c.set_u32(d + WAITS, 0x2d);
            }
            11 if !waits(c, d + WAITS) => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                let floats = !on_the_ground(c, c.u32(d + TARGET + SLOT) as u8);
                for k in 0..2 {
                    trails(c, d + TRAILS[k], d + ARMS[k].0, k as i32);
                }
                dashes(c, d + DASHES, d + MATRIX);
                for k in 0..2 {
                    cuts(c, d + CUTS[k], d + MATRIX, d + TARGET_PLACE, k as i32, floats);
                }
                hits(c, d + HITS, d + TARGET, d + ATTACKER, floats);
                c.set_u32(d + STATE, 0x1f);
                c.set_u32(d + MOVES + STATE, OVER);
                c.set_u32(d + WAITS, 0x3c);
            }
            0x1f if !waits(c, d + WAITS) => {
                c.set_u32(d + WAITS, 0);
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.02, 1.0);
                c.set_u32(d + STATE, OVER);
                continue;
            }
            // (The attacker's motions need not be over: the bits looked at are in the numbers of their last states too.)
            OVER if c.u32(d + MOVES + STATE) & GONE != 0 => c.item_remove(task),
            _ => {}
        }
        break;
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    counted(c, d + WAITS);
}

/// The pair, where they are; the scene goes dark, the sound begins, the attacker moves.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    vibration(c, 0);
    let attacker = c.u32(f.attacker);
    c.chr_init(d + ATTACKER, root, attacker, 0);
    c.tgts_init(d + TARGETS, root, attacker, 0, 0);
    let handle = c.u32(d + ATTACKER + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    c.vec_init(d + PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    scale_of(c, d + ATTACKER, d + SCALE);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(d + ATTACKER, d + ANGLES + node::VALUE);
    c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
    for (n, element) in ARMS {
        let n = d + n;
        c.node_init(n, Class::BoneMat, root);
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
    let floats = !on_the_ground(c, c.u32(d + TARGET + SLOT) as u8);
    let at = struck_at(c, d + TARGET, floats);
    c.vec_init(d + TARGET_PLACE, Class::Vec, root, at);
    scale_of(c, d + TARGET, d + TARGET_SCALE);
    c.std_mat_init(d + TARGET_MATRIX, root, f.parts_mat, d + TARGET_PLACE, d + ANGLES, d + TARGET_SCALE);
    c.colour_init(COLOURS, f.roots[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 0.03);
    sound(c, d + SOUND, d + PLACE, 0);
    let moves = d + MOVES;
    c.task_add(moves, MOVES_JOB, moves);
    c.set_u32(moves + 0x20, d + ATTACKER);
    c.set_u32(moves + STATE, 0);
}

/// A character's point 0x11, or the ground under it.
fn struck_at(c: &Ctx, chr: u32, floats: bool) -> [f32; 4] {
    let handle = c.u32(chr + HANDLE);
    c.h.api.as_deref().map_or([0.0; 4], |a| {
        let p = a.chr_point(handle, 0x11);
        [p[0], if floats { p[1] } else { a.chr_ground(handle) }, p[2], 1.0]
    })
}

/// The attacker's job (10007420): it readies itself and holds; told to, it strikes, and lands with a sound.
pub fn job_moves(c: &mut Ctx, task: u32, d: u32) {
    const LANDED: u32 = 0x24;
    const LANDING: u32 = 0x50;
    let chr = c.u32(d + 0x20);
    let slot = c.u32(chr + SLOT) as u8;
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let state = c.u32(d + STATE);
    let motion = match state {
        0 => Some(0xb8),
        1 if done => Some(0xb9),
        OVER => Some(0xba),
        0x2711 if !waits(c, d + FIRST) => {
            let handle = c.u32(chr + HANDLE);
            let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
            let root = c.eg.layout.file.roots[0];
            c.vec_init(d + LANDED, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
            sound(c, d + LANDING, d + LANDED, 2);
            None
        }
        0x2712 if done => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            gone(c, task, d);
            return counted(c, d + FIRST);
        }
        _ => return counted(c, d + FIRST),
    };
    if let (Some(n), Some(api)) = (motion, c.h.api.as_deref_mut()) {
        api.effect_motion(slot, n);
    }
    c.set_u32(d + STATE, state + 1);
    if state == OVER {
        c.set_u32(d + FIRST, 0x40);
    }
    counted(c, d + FIRST);
}

/// An arm's light: place, angles, scale, matrix, part.
const LIGHT: [u32; 5] = [0x170, 0x1c8, 0x19c, 0x24, 0x200];

/// 10007830: the light on arm `k` (the second's the other way round, and first).
fn lights(c: &mut Ctx, d: u32, arm: u32, k: i32) {
    let root = c.eg.layout.file.roots[0];
    let [place, angles, scale, matrix, _] = LIGHT.map(|n| d + n);
    c.task_add(d, LIGHTS_JOB, d);
    c.vec_init(place, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
    c.node_init(angles, Class::IVec, root);
    for (at, v) in [(0, 0), (4, 0), (8, 0x4000)] {
        c.set_u32(angles + node::VALUE + at, v);
    }
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0 - k as f32 * 2.0, 0.2]);
    c.std_mat_init(matrix, root, arm, place, angles, scale);
    c.set_u32(d + SECOND, (10 - 10 * k) as u32);
    c.set_u32(d + STATE, 0);
}

/// Its job (10007660): it shines for a while, then fades.
pub fn job_lights(c: &mut Ctx, task: u32, d: u32) {
    let [place, angles, scale, matrix, part] = LIGHT.map(|n| d + n);
    let mut state = c.u32(d + STATE);
    if state == 0 {
        state = 1;
        c.set_u32(d + STATE, state);
        c.set_u32(d + FIRST, 0xc);
    }
    if state == 3 && part_faded(c, part) {
        state = OVER;
    }
    match state {
        1 if !waits(c, d + FIRST) => {
            c.part_in(part, matrix, 0);
            c.set_u32(d + STATE, 2);
            let stays = c.u32(d + SECOND).wrapping_add(0x1e);
            c.set_u32(d + FIRST, stays);
        }
        2 if !waits(c, d + FIRST) => {
            part_fades(c, part);
            c.set_u32(d + STATE, 3);
        }
        OVER => {
            c.part_free(part);
            c.part_end(part);
            for n in [matrix, scale, place, angles] {
                c.unlink(n);
            }
            gone(c, task, d);
        }
        _ => {}
    }
    counted(c, d + FIRST);
}

/// An arm's trail: how old it is (its sprites' frames go by it), how many places it has had, how strong it still is, the
/// sprites' shape, the arm's matrix, the last sixteen places (the newest first, round and round).
mod trail {
    pub const AGE: u32 = 0x1c;
    pub const PLACES: u32 = 0x24;
    pub const STRENGTH: u32 = 0x28;
    pub const SHAPE: u32 = 0x2c;
    pub const ARM: u32 = 0x30;
    pub const RING: u32 = 0x34;
    pub const KEPT: u32 = 16;
    /// The sprites, and how far one is from the next at first; how much closer (and smaller) each is than the one before.
    pub const SPRITES: u32 = 64;
    pub const APART: f32 = f32::from_bits(0x3e99_999a);
    pub const LESS: f32 = f32::from_bits(0x3b82_0821);
    /// The nodes it has beside: place, scale, angles, matrix (nothing is drawn by them).
    pub const NODES: [u32; 4] = [0x134, 0x160, 0x18c, 0x1b8];
    pub const DONE: u32 = 0x1000;
}

/// 10008670: the trail of arm `k`, the second's first.
fn trails(c: &mut Ctx, d: u32, arm: u32, k: i32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let [place, scale, angles, matrix] = trail::NODES.map(|n| d + n);
    c.task_add(d, TRAILS_JOB, d);
    let at = c.vec(arm + mat::WORLD_PLACE);
    c.vec_init(place, Class::Vec, root, at);
    let s = c.vec(c.u32(arm + mat::SCALE_NODE) + node::VALUE);
    c.vec_init(scale, Class::Vec, root, [s[0], s[1], s[2], s[3] * 350.0]);
    let a = c.ints(c.u32(arm + mat::ANGLE_NODE) + node::VALUE);
    c.node_init(angles, Class::IVec, root);
    for (k, v) in [a[0].wrapping_add(0x8000), a[1], a[2]].into_iter().enumerate() {
        c.set_u32(angles + node::VALUE + 4 * k as u32, v);
    }
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    c.set_u32(d + trail::ARM, arm);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, 0);
    c.set_u32(d + trail::SHAPE, shape);
    c.set_u32(d + STATE, 0);
    c.set_u32(d + SECOND, (15 - 15 * k) as u32);
}

/// Its job (10007a40): twenty frames whole, then fading over fifteen.
pub fn job_trails(c: &mut Ctx, task: u32, d: u32) {
    let arm = c.u32(d + trail::ARM);
    let frame = c.u8(c.eg.layout.file.frame);
    c.run_node(arm, frame);
    match c.u32(d + STATE) {
        0 if !waits(c, d + SECOND) => {
            c.set_u32(d + STATE, 1);
            c.set_f32(d + trail::STRENGTH, 1.0);
            c.set_u32(d + trail::AGE, 0);
            c.set_u32(d + trail::PLACES, 0);
            c.set_u32(d + SECOND, 0x14);
        }
        1 => {
            let mut strength = 1.0;
            if !waits(c, d + SECOND) {
                strength = c.f32(d + trail::STRENGTH) - f32::from_bits(0x3d88_8889);
                c.set_f32(d + trail::STRENGTH, strength);
            }
            if 0.0 < strength {
                trail_draw(c, d, arm, strength);
            } else {
                for k in 0..=trail::SPRITES {
                    c.e.render.push(RenderCall::Destroy { object: d, ref_index: k });
                }
                for n in trail::NODES {
                    c.unlink(d + n);
                }
                c.item_remove(task);
                c.set_u32(d + STATE, 2 * trail::DONE);
            }
        }
        _ => {}
    }
    counted(c, d + SECOND);
}

/// The trail through the arm's places, from where it is now back: sprites facing the camera, ever closer together, smaller
/// and redder.
fn trail_draw(c: &mut Ctx, d: u32, arm: u32, strength: f32) {
    use trail::{APART, KEPT, LESS, SPRITES};
    let places = c.u32(d + trail::PLACES);
    let newest = KEPT - 1 - places % KEPT;
    let now = c.vec(arm + mat::WORLD_PLACE);
    c.set_vec(d + trail::RING + 0x10 * newest, now);
    c.set_u32(d + trail::PLACES, places + 1);
    if places + 1 < 2 {
        return;
    }
    let f = c.eg.layout.file;
    let (view, screen) = (c.mat(f.view), c.mat(f.screen));
    let mut base = c.mat(f.parts_mat + mat::WORLD);
    for k in [0, 5, 10] {
        base[k] *= 0.2;
    }
    let shape = c.u32(d + trail::SHAPE);
    let lasts = c.u16(shape + 0x12) as i16 as i32 as u32;
    let frames = c.u16(shape + 6) as i16 as i32 as u32;
    if lasts == 0 || frames == 0 {
        return c.gap("a trail's shape without frames");
    }
    let mut colour = [128.0, 110.0, 60.0, strength * 64.0];
    let less = sub4(colour, [128.0, 0.0, 0.0, 0.0]).map(|v| v / (SPRITES - 1) as f32);
    let ring = |c: &Ctx, k: u32| c.vec(d + trail::RING + 0x10 * k);
    let after = |k: u32| if k == KEPT - 1 { 0 } else { k + 1 };
    let length = |v: [f32; 4]| f64::from(v[1] * v[1] + v[0] * v[0] + v[2] * v[2]).sqrt() as f32;
    // The places are all there once the ring is full; before that the first ever is the last of it.
    let end = if KEPT < places + 1 { newest } else { 0 };
    let mut next = after(newest);
    let mut from = ring(c, newest);
    let mut to = ring(c, next);
    let mut way = sub4(to, from);
    let mut long = length(way);
    let (mut size, mut apart) = (APART, APART);
    let (mut along, mut left) = (APART, long);
    let mut at = from;
    let (age, mut seed) = (c.u32(d + trail::AGE), 0u32);
    'sprites: for k in (1..=SPRITES).rev() {
        seed = seed.wrapping_mul(0x80d).wrapping_add(7) & 0xffff;
        let frame = seed.wrapping_add(age) / lasts % frames;
        let mut m = IDENTITY;
        for row in 0..2 {
            for n in 0..3 {
                m[4 * row + n] = base[4 * row + n] * size;
            }
        }
        m[12..].copy_from_slice(&apply4(&view, at));
        let m = mul(&screen, &m);
        let pieces = shape.wrapping_add(c.u16(shape + 0x10 + 8 * frame) as i16 as i32 as u32);
        let blend = c.u8(pieces.wrapping_add(c.u32(pieces + 4)) + 4);
        c.e.render.push(RenderCall::Shape(Box::new(ShapeDraw {
            object: d,
            ref_index: k,
            entry: 0,
            shape,
            frame,
            flags: 0x80,
            colour: colour.map(|v| v as i32 as u8),
            matrix: m,
            work_matrix: Some(m),
            create: Some(super::programs::blend_state(blend)),
            path3: false,
            age: 0,
        })));
        colour = sub4(colour, less);
        size -= LESS;
        apart -= LESS;
        if apart <= 0.0 {
            break;
        }
        while left < apart {
            next = after(next);
            if next == end {
                break 'sprites;
            }
            from = to;
            to = ring(c, next);
            way = sub4(to, from);
            along -= long;
            long = length(way);
            left += long;
        }
        let part = along / long;
        along += apart;
        left -= apart;
        at = std::array::from_fn(|n| from[n] + way[n] * part);
    }
    let age = age.wrapping_add(0x200);
    c.set_u32(d + trail::AGE, age);
}

/// The dash's: place, angles, scale, matrix, part.
const DASH: [u32; 5] = [0x16c, 0x1c4, 0x198, 0x20, 0x1f0];

/// 10008980: the air she leaves behind her.
fn dashes(c: &mut Ctx, d: u32, from: u32) {
    let root = c.eg.layout.file.roots[0];
    let [place, angles, scale, matrix, _] = DASH.map(|n| d + n);
    c.task_add(d, DASHES_JOB, d);
    c.vec_init(place, Class::Vec, root, [0.0, -15.0, 0.0, 1.0]);
    c.node_init(angles, Class::IVec, root);
    for k in 0..3 {
        c.set_u32(angles + node::VALUE + 4 * k, 0);
    }
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 300.0]);
    c.std_mat_init(matrix, root, from, place, angles, scale);
    c.set_u32(d + STATE, 0);
}

/// Its job (100088b0).
pub fn job_dashes(c: &mut Ctx, task: u32, d: u32) {
    let [.., matrix, part] = DASH.map(|n| d + n);
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
        c.set_u32(d + FIRST, 8);
    }
    match c.u32(d + STATE) {
        1 if !waits(c, d + FIRST) => {
            c.part_in(part, matrix, 5);
            c.set_u32(d + STATE, 2);
        }
        2 if part_over(c, part) => gone(c, task, d),
        _ => {}
    }
    counted(c, d + FIRST);
}

/// A cut's: how long it stays, how high the target is over the attacker, whether the target floats; the two ways (at the
/// target's height, on the ground), their scale, their places, their parts.
const CUT_STAYS: u32 = 0x24;
const CUT_UP: u32 = 0x28;
const CUT_FLOATS: u32 = 0x1c;
const CUT_WAYS: [u32; 2] = [0x2c, 0x184];
const CUT_PLACES: [u32; 2] = [0x2dc, 0x334];
const CUT_SCALE: u32 = 0x308;
const CUT_PARTS: [u32; 2] = [0x360, 0x460];
/// A part's: the frames before it begins, the last of its colours.
const PART_DELAY: u32 = 0xec;
const PART_ALPHA: u32 = 0xd6;

/// 10008cc0: cut `k`, from one side of the attacker or the other to the target.
fn cuts(c: &mut Ctx, d: u32, from: u32, to: u32, k: i32, floats: bool) {
    let root = c.eg.layout.file.roots[0];
    let side = (1 - 2 * k) as f32;
    c.task_add(d, CUTS_JOB, d);
    let world = c.mat(from + mat::WORLD);
    let at = apply4(&world, [side * 1500.0, 0.0, -1500.0, 1.0]);
    let up = if floats { 10.0 } else { 0.0 };
    c.vec_init(d + CUT_PLACES[1], Class::Vec, root, at);
    c.vec_init(d + CUT_PLACES[0], Class::Vec, root, [at[0], at[1] - up, at[2], at[3]]);
    c.vec_init(d + CUT_SCALE, Class::Vec, root, [side * f32::from_bits(0x3f51_eb85), 0.4, -0.5, 1.0]);
    for (n, way) in CUT_WAYS.into_iter().enumerate() {
        way_init(c, d + way, d + CUT_PLACES[n], d + CUT_SCALE, to, n == 1);
    }
    c.set_u32(d + CUT_FLOATS, u32::from(floats));
    c.set_u32(d + CUT_STAYS, (10 - 10 * k) as u32);
    let high = c.f32(to + node::VALUE + 4) - c.f32(from + mat::WORLD_PLACE + 4);
    c.set_f32(d + CUT_UP, high);
    c.set_u32(d + SECOND, (21 - 11 * k) as u32);
    c.set_u32(d + STATE, 0);
}

/// Its job (10008b60).
pub fn job_cuts(c: &mut Ctx, task: u32, d: u32) {
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
    }
    match c.u32(d + STATE) {
        1 if !waits(c, d + SECOND) => {
            let [high, low] = CUT_PARTS.map(|n| d + n);
            if c.u32(d + CUT_FLOATS) == 0 {
                c.part_in(high, d + CUT_WAYS[0], 3);
            } else {
                c.part_in(high, d + CUT_WAYS[0], 4);
                c.part_in(low, d + CUT_WAYS[1], 6);
                c.set_u32(low + PART_DELAY, 1);
                let up = c.f32(d + CUT_UP);
                shadow(c, low, up, -30.0);
            }
            c.set_u32(d + STATE, 2);
            let stays = c.u32(d + CUT_STAYS).wrapping_add(0x1e);
            c.set_u32(d + SECOND, stays);
        }
        2 if !waits(c, d + SECOND) => c.set_u32(d + STATE, 3),
        3 | OVER => gone(c, task, d),
        _ => {}
    }
    counted(c, d + SECOND);
}

/// What is seen on the ground of a cut `up` over it: nothing any more from `none` on.
fn shadow(c: &mut Ctx, part: u32, up: f32, none: f32) {
    let alpha = 1.0 - up / none;
    let alpha = if alpha < 0.0 { 0.0 } else { alpha };
    c.set_u16(part + PART_ALPHA, (alpha * 4096.0) as i32 as u16);
}

/// An EgoMovMat's beside a matrix node's: how fast it turns (of 1), whether it stays level, the place it looks to.
mod way {
    pub const TURNS: u32 = 0x14c;
    pub const LEVEL: u32 = 0x150;
    pub const TO: u32 = 0x154;
}

/// EgoMovMat's construction (10003680).
fn way_init(c: &mut Ctx, n: u32, place: u32, scale: u32, to: u32, level: bool) {
    let f = c.eg.layout.file;
    c.node_init(n, Class::MovMat, f.roots[0]);
    for (at, v) in [
        (mat::PLACE_NODE, place),
        (mat::SCALE_NODE, scale),
        (mat::ANGLE_NODE, f.parts_angles),
        (mat::PARENT, f.parts_mat),
        (way::TO, to),
        (way::LEVEL, u32::from(level)),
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

/// EgoMovMat's run (100037a0), its children run: a matrix that looks from its place to another and is as long as the way.
pub fn way_run(c: &mut Ctx, n: u32, frame: u8) {
    let [place, to, scale] = [mat::PLACE_NODE, way::TO, mat::SCALE_NODE].map(|at| c.u32(n + at));
    for node in [place, to, scale] {
        c.run_node(node, frame);
    }
    let v = sub4(c.vec(to + node::VALUE), c.vec(place + node::VALUE));
    let mut long = f64::from(v[1] * v[1] + v[0] * v[0] + v[2] * v[2]).sqrt() as f32;
    let mut v = vu0_normalize(v);
    if c.u32(n + way::LEVEL) != 0 {
        long *= f64::from(v[2] * v[2] + v[0] * v[0]).sqrt() as f32;
        v[1] = 0.0;
        v = vu0_normalize(v);
    }
    let rows = [0x00, 0x10, 0x20].map(|r| n + mat::ROWS + r);
    let (turns, was) = (c.f32(n + way::TURNS), c.vec(rows[2]));
    let ahead = vu0_normalize(std::array::from_fn(|k| was[k] * (1.0 - turns) + -v[k] * turns));
    let across = cross([0.0, 1.0, 0.0, 1.0], ahead);
    let up = cross(ahead, across);
    let s = c.vec(scale + node::VALUE);
    c.set_vec(n + mat::SCALE, s);
    let by = [s[0] * s[3], s[1] * s[3], s[2] * s[3] * long * f32::from_bits(0x3d4c_cccd)];
    for (k, row) in [across, up, ahead].into_iter().enumerate() {
        c.set_vec(rows[k], row.map(|v| v * by[k]));
    }
    let m = c.mat(n + mat::ROWS);
    c.set_mat(n + mat::WORLD, &m);
    let at = c.vec(place + node::VALUE);
    c.set_vec(n + mat::WORLD_PLACE, at);
}

/// The hit's: whether the target floats, its sound; at the target and on the ground under it: place, scale, matrix, part; the
/// angles.
const HIT_FLOATS: u32 = 0x1c;
const HIT_SOUND: u32 = 0x5a0;
const HIT: [[u32; 4]; 2] = [[0x2bc, 0x2e8, 0x24, 0x3a0], [0x314, 0x340, 0x170, 0x4a0]];
const HIT_ANGLES: u32 = 0x36c;

/// 10009150: the hit made ready.
fn hits(c: &mut Ctx, d: u32, target: u32, attacker: u32, floats: bool) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let slot = c.u32(target + SLOT) as u8;
    c.task_add(d, HITS_JOB, d);
    let wide =
        c.h.api.as_deref().map_or(0.0, |a| a.reach(slot)).clamp(10.0, 18.0) * f32::from_bits(0x3dac_0832);
    for (k, floats) in [floats, false].into_iter().enumerate() {
        let [place, scale, matrix, _] = HIT[k].map(|n| d + n);
        let mut at = struck_at(c, target, floats);
        at[1] -= 0.2;
        c.vec_init(place, Class::Vec, root, at);
        if k == 0 {
            c.node_init(d + HIT_ANGLES, Class::IVec, root);
            c.facing_angles(attacker, d + HIT_ANGLES + node::VALUE);
        }
        c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, wide]);
        c.std_mat_init(matrix, root, f.parts_mat, place, d + HIT_ANGLES, scale);
    }
    c.set_u32(d + HIT_FLOATS, u32::from(floats));
    c.set_u32(d + STATE, 0);
}

/// Its job (10008fc0): thirty-five frames on, the target struck.
pub fn job_hits(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let [part, low] = [0, 1].map(|k| d + HIT[k][3]);
    let floats = c.u32(d + HIT_FLOATS) != 0;
    match c.u32(d + STATE) {
        0 => {
            c.set_u32(d + STATE, 1);
            c.set_u32(d + SECOND, 0x23);
        }
        1 if !waits(c, d + SECOND) => {
            sound(c, d + HIT_SOUND, d + HIT[0][0], 1);
            if floats {
                c.part_in(part, d + HIT[0][2], 2);
                c.part_in(low, d + HIT[1][2], 7);
                let up = c.f32(d + HIT[0][0] + node::VALUE + 4) - c.f32(d + HIT[1][0] + node::VALUE + 4);
                shadow(c, low, up, -65.0);
            } else {
                c.part_in(part, d + HIT[0][2], 1);
            }
            let (attacker, target) = (c.u32(f.attacker) as u8, i32::from(c.u8(f.targets)));
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, target, 0);
            }
            c.set_u32(d + STATE, 2);
        }
        2 if part_over(c, part) && (!floats || part_over(c, low)) => gone(c, task, d),
        _ => {}
    }
    counted(c, d + SECOND);
}
