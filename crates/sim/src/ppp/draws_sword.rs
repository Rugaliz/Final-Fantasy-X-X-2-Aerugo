//! 0585 Draws sword: Braska's Final Aeon pulls the sword out of itself. Eight of the map's fires come up one after the other; the
//! scene's lights flare, then turn dark and red; its body glows, light at the hand, blood flung off the blade once it is out.
//!
//! Decompile: work/decomp/magic0585.

use super::ego::{Class, Ctx, node, sub4};
use super::ego_walk::scale_of;
use super::omnis_death::sprite_frame;
use super::power_wave::glow_at;
use super::rcef::vu0_normalize;
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, mul};

pub const TASK: u32 = 0x1008_8e90;
pub const JOB: u32 = 0x1000_8450;
/// The jobs of its other tasks: a fire, the last ones, the glow, the lights, the drops.
const FIRE_JOB: u32 = 0x1000_7990;
const LAST_FIRES_JOB: u32 = 0x1000_7a90;
const GLOW_JOB: u32 = 0x1000_7bd0;
const LIGHTS_JOB: u32 = 0x1000_7e30;
const DROPS_JOB: u32 = 0x1000_7170;

/// The map's effects that wait until this file calls them.
const WAITING: [i32; 10] = [0x15, 0x16, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26];
/// A fire's (pairs at 1000c618): how it comes up, and how it burns from then on.
const FIRES: u32 = 8;
const COMES_UP: i32 = 0x33;
const BURNS: i32 = 0x1f;
const LAST_COMES_UP: i32 = 0x32;
const LAST_BURN: [i32; 2] = [0x15, 0x16];

const STATE: u32 = 0x18;
const OVER: u32 = 10000;
const GONE: u32 = 20000;
const HANDLE: u32 = 0x54;

/// The main task: its frames, a count; the attacker, its place, scale and angles; the light's place, size and angles about
/// it; the two matrices; the light, two sounds, the drops, the glow, the lights, the fires.
const FRAMES: u32 = 0x1c;
const LEFT: u32 = 0x20;
const CHR: u32 = 0x24;
const PLACE: u32 = 0xbc;
const SCALE: u32 = 0xe8;
const LIGHT_PLACE: u32 = 0x114;
const LIGHT_SCALE: u32 = 0x140;
const ANGLES: u32 = 0x16c;
const LIGHT_ANGLES: u32 = 0x198;
const MATRIX: u32 = 0x1c4;
const LIGHT_MATRIX: u32 = 0x310;
const LIGHT: u32 = 0x460;
const FIRST_SOUND: u32 = 0x560;
const SOUND: u32 = 0x598;
const DROPS: u32 = 0x5d0;
const GLOW: u32 = 0x1450;
const LIGHTS: u32 = 0x1548;
const FIRE: u32 = 0x1624;
const FIRE_SIZE: u32 = 0x44;
const LAST_FIRES: u32 = 0x1844;
/// A fire's task: its count, which it is; the last ones' sound.
const FIRE_LEFT: u32 = 0x34;
const FIRE_NUMBER: u32 = 0x3c;
const LAST_SOUND: u32 = 0x3c;

const DRAWS: u32 = 0xda;
/// The battle's lists of the party and of everyone else.
const PARTY: u32 = 9;
const OTHERS: u32 = 0xb;
/// The blade: the element, and how far along it its point is.
const BLADE: u32 = 0xfa;
const POINT: [f32; 4] = [0.0, 10.0, 0.0, 1.0];
/// The texture page of the shapes that are to darken.
const DARKENS: u32 = 0x3700;

/// The glow's task: how far its texture goes a frame each way, the count, how much further each frame; the character; the
/// node.
mod glow {
    pub const GOES: [u32; 2] = [0x30, 0x38];
    pub const LEFT: u32 = 0x34;
    pub const FASTER: [u32; 2] = [0x3c, 0x40];
    pub const CHR: u32 = 0x44;
    pub const NODE: u32 = 0x48;
    pub const COLOUR: u32 = NODE + 0x78;
    pub const STRENGTH: u32 = NODE + 0x7b;
    pub const GONE: [u32; 2] = [NODE + 0x98, NODE + 0x9c];
    pub const FLAGS: u32 = NODE + 0xa4;
    pub const TEXTURE: u32 = 10;
}

/// The lights' task: the ambient, the third, the first and the second light's colours, each as it is and how far it is to go; the third's
/// direction, as it is and to be; how much of the ambient's and of the rest's way is gone; the task, its state, a count,
/// the flares left.
mod lights {
    pub const AMBIENT: u32 = 0;
    pub const THIRD: u32 = 0x30;
    pub const TURN: u32 = 0x50;
    pub const TURNS_TO: u32 = 0x60;
    pub const FIRST: u32 = 0x70;
    pub const SECOND: u32 = 0x90;
    pub const FLARE: u32 = 0xb0;
    pub const REST: u32 = 0xb4;
    pub const TASK: u32 = 0xb8;
    pub const STATE: u32 = 0xd0;
    pub const LEFT: u32 = 0xd4;
    pub const FLARES: u32 = 0xd8;
}

/// The drops: the point of the blade last frame; 96 of them: their places, ways (the fourth: the size), turns and frames; the
/// shape, the task, its state, a count, how many there are, the character.
mod drops {
    pub const PLACES: u32 = 0x10;
    pub const WAYS: u32 = 0x610;
    pub const TURNS: u32 = 0xc10;
    pub const FRAMES: u32 = 0xcd0;
    pub const SHAPE: u32 = 0xe50;
    pub const TASK: u32 = 0xe54;
    pub const STATE: u32 = 0xe6c;
    pub const LEFT: u32 = 0xe70;
    pub const COUNT: u32 = 0xe74;
    pub const CHR: u32 = 0xe78;
    pub const MOST: u32 = 0x60;
}

/// The file's jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        JOB => draws(c, task, d),
        FIRE_JOB | LAST_FIRES_JOB => fire(c, task, d, job == LAST_FIRES_JOB),
        GLOW_JOB => glows(c, task, d),
        LIGHTS_JOB => lights_turn(c, task, d),
        DROPS_JOB => drops_fly(c, task, d),
        _ => return false,
    }
    true
}

/// 10008bc0's end: the map's effects it will call off until then.
pub fn start(c: &mut Ctx) {
    if let Some(api) = c.h.api.as_deref_mut() {
        WAITING.into_iter().for_each(|id| api.map_effects_off(id));
    }
}

fn counts_down(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn at_zero(c: &Ctx, at: u32) -> bool {
    (c.u32(at) as i32) < 1
}

fn map_effects_on(c: &mut Ctx, id: i32) {
    if let Some(api) = c.h.api.as_deref_mut() {
        api.map_effects_on(id);
    }
}

/// 10008450: the main job.
fn draws(c: &mut Ctx, task: u32, d: u32) {
    let slot = c.u32(c.eg.layout.file.attacker) as u8;
    let chr = d + CHR;
    loop {
        let state = c.u32(d + STATE);
        match state {
            0 => {
                begins(c, d);
                c.set_u32(d + STATE, 0x28);
            }
            0x28..=0x2f if state == 0x28 || at_zero(c, d + LEFT) => {
                let k = state - 0x28;
                fire_comes(c, d + FIRE + k * FIRE_SIZE, k);
                c.set_u32(d + STATE, state + 1);
                c.set_u32(d + LEFT, if state == 0x2f { 0x32 } else { 0x1e });
                break;
            }
            0x30 if at_zero(c, d + LEFT) => {
                last_fires_come(c, d + LAST_FIRES);
                c.set_u32(d + LEFT, 0x46);
                c.set_u32(d + STATE, 10);
            }
            10 if at_zero(c, d + LEFT) => {
                glow_comes(c, d + GLOW, chr);
                lights_begin(c, d + LIGHTS);
                party_shown(c, false);
                motion_now(c, slot, DRAWS);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + LEFT, 100);
                break;
            }
            11 if at_zero(c, d + LEFT) => {
                let f = c.eg.layout.file;
                c.se_init(d + SOUND, f.roots[0], d + LIGHT_MATRIX, f.parts_place, f.oef2, 2);
                c.sound_starts(d + SOUND);
                darkens(c);
                c.part_in(d + LIGHT, d + LIGHT_MATRIX, 0);
                drops_begin(c, d + DROPS, chr);
                c.set_u32(d + STATE, 12);
                c.set_u32(d + LEFT, 0x78);
                break;
            }
            12 if at_zero(c, d + LEFT) => c.set_u32(d + STATE, OVER),
            OVER => {
                if c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0) {
                    c.set_u32(d + DROPS + drops::STATE, OVER);
                    party_shown(c, true);
                    others_lit(c, false);
                    c.unlink(chr);
                    c.chr_end(chr);
                    c.item_remove(task);
                }
                break;
            }
            _ => break,
        }
    }
    let frames = c.u32(d + FRAMES).wrapping_add(1);
    c.set_u32(d + FRAMES, frames);
    counts_down(c, d + LEFT);
}

fn motion_now(c: &mut Ctx, slot: u8, n: u32) {
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, n);
    }
}

fn party_shown(c: &mut Ctx, shown: bool) {
    if let Some(api) = c.h.api.as_deref_mut() {
        for slot in api.battle_list(PARTY) {
            api.set_visible(slot, 2, u8::from(shown));
        }
    }
}

/// The normals of everyone's in the list worked out anew each frame, or not.
fn others_lit(c: &mut Ctx, on: bool) {
    if let Some(api) = c.h.api.as_deref_mut() {
        for slot in api.battle_list(OTHERS) {
            let body = api.chr_handle(slot);
            api.set_calc_norm(body, on);
        }
    }
}

/// The main job's first state.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let chr = d + CHR;
    let attacker = c.u32(f.attacker);
    c.chr_init(chr, root, attacker, 0);
    let body = c.u32(chr + HANDLE);
    let [x, y, z] = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(body));
    c.vec_init(d + PLACE, Class::Vec, root, [x, y, z, 1.0]);
    c.node_init(d + ANGLES, Class::IVec, root);
    c.facing_angles(chr, d + ANGLES + node::VALUE);
    scale_of(c, chr, d + SCALE);
    c.std_mat_init(d + MATRIX, root, f.parts_mat, d + PLACE, d + ANGLES, d + SCALE);
    c.vec_init(d + LIGHT_PLACE, Class::Vec, root, [0.0, -30.0, 5.0, 1.0]);
    c.node_init(d + LIGHT_ANGLES, Class::IVec, root);
    c.set_ints(d + LIGHT_ANGLES + node::VALUE, [0; 4]);
    c.vec_init(d + LIGHT_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 8.0]);
    plain_sound(c, d + FIRST_SOUND, 0);
    let (place, angles, scale) = (d + LIGHT_PLACE, d + LIGHT_ANGLES, d + LIGHT_SCALE);
    c.std_mat_init(d + LIGHT_MATRIX, root, d + MATRIX, place, angles, scale);
    others_lit(c, true);
}

/// A sound of the file's that is not anywhere, now.
fn plain_sound(c: &mut Ctx, n: u32, index: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], f.parts_mat, f.parts_place, f.oef2, index);
    let flags = c.u32(n + 0x2c) | 6;
    c.set_u32(n + 0x2c, flags);
    c.sound_starts(n);
}

/// 10008fd0: every frame of the file's shapes that shows one picture is black from here on, blended as it is.
fn darkens(c: &mut Ctx) {
    let group = c.eg.group;
    let list = c.u32(group + 0x18);
    for k in 0..u32::from(c.u16(group + 10)) {
        let shape = c.u32(list + 4 * k);
        if shape == 0 {
            continue;
        }
        for frame in 0..(c.u16(shape + 6) as i16).max(0) as u32 {
            let sprites = shape.wrapping_add(c.u16(shape + 0x10 + 8 * frame) as i16 as i32 as u32);
            if c.u32(sprites + 0x10) & 0x3fff != DARKENS {
                continue;
            }
            let mut at = sprites.wrapping_add(c.u32(sprites + 4));
            for _ in 0..(c.u16(sprites + 2) as i16).max(0) {
                c.set_u16(at, 0);
                c.set_u8(at + 2, 0);
                c.set_u8(at + 4, 0x44);
                at += 8;
            }
        }
    }
}

/// 10007a20: a fire comes up.
fn fire_comes(c: &mut Ctx, t: u32, k: u32) {
    debug_assert!(k < FIRES);
    c.task_add(t, FIRE_JOB, t);
    map_effects_on(c, COMES_UP + k as i32);
    c.set_u32(t + FIRE_NUMBER, k);
    c.set_u32(t + STATE, 0);
}

/// 10007b20: the last two.
fn last_fires_come(c: &mut Ctx, t: u32) {
    c.task_add(t, LAST_FIRES_JOB, t);
    map_effects_on(c, LAST_COMES_UP);
    plain_sound(c, t + LAST_SOUND, 1);
    c.set_u32(t + STATE, 0);
}

/// 10007990, 10007a90: it burns once it is up.
fn fire(c: &mut Ctx, task: u32, t: u32, last: bool) {
    if c.u32(t + STATE) == 0 {
        c.set_u32(t + FIRE_LEFT, if last { 0x14 } else { 0x77 });
        c.set_u32(t + STATE, 1);
    }
    if c.u32(t + STATE) == 1 && at_zero(c, t + FIRE_LEFT) {
        if last {
            LAST_BURN.into_iter().for_each(|id| map_effects_on(c, id));
        } else {
            let k = c.u32(t + FIRE_NUMBER) as i32;
            map_effects_on(c, BURNS + k);
        }
        c.item_remove(task);
        c.set_u32(t + STATE, GONE);
    }
    counts_down(c, t + FIRE_LEFT);
}

/// 10007d40: the body's glow, not there yet.
fn glow_comes(c: &mut Ctx, g: u32, chr: u32) {
    c.task_add(g, GLOW_JOB, g);
    glow_at(c, g + glow::NODE, chr, 0, glow::TEXTURE);
    c.set_u32(g + glow::CHR, chr);
    c.set_u32(g + glow::COLOUR, 0x008c_2040);
    c.set_u32(g + glow::GOES[0], 0);
    c.set_u32(g + STATE, 0);
}

/// 10007bd0: it comes, its texture slower and faster, and goes.
fn glows(c: &mut Ctx, task: u32, g: u32) {
    let faster = |c: &mut Ctx, by: [i32; 2]| {
        for (at, v) in glow::FASTER.into_iter().zip(by) {
            c.set_u32(g + at, v as u32);
        }
    };
    let next = |c: &mut Ctx, by: [i32; 2], frames: u32| {
        let state = c.u32(g + STATE) + 1;
        c.set_u32(g + STATE, state);
        faster(c, by);
        c.set_u32(g + glow::LEFT, frames);
    };
    let strength = |c: &mut Ctx, by: u8| {
        let v = c.u8(g + glow::STRENGTH).wrapping_add(by);
        c.set_u8(g + glow::STRENGTH, v);
        v
    };
    if c.u32(g + STATE) == 0 {
        c.set_u32(g + STATE, 1);
        c.set_u32(g + glow::GOES[0], 200_000);
        c.set_u32(g + glow::GOES[1], 0);
        faster(c, [20000, 2000]);
    }
    match c.u32(g + STATE) {
        1 => {
            if strength(c, 4) == 0x50 {
                next(c, [-5000, -500], 0x3c);
            }
        }
        2 if at_zero(c, g + glow::LEFT) => next(c, [10000, 1000], 0x1e),
        3 if at_zero(c, g + glow::LEFT) => next(c, [0, 0], 0xf0),
        4 if at_zero(c, g + glow::LEFT) => c.set_u32(g + STATE, 5),
        5 => {
            if strength(c, 4u8.wrapping_neg()) == 0 {
                let flags = c.u32(g + glow::FLAGS) | 0x10;
                c.set_u32(g + glow::FLAGS, flags);
                c.set_u32(g + STATE, 11);
                c.set_u32(g + glow::LEFT, 2);
            }
        }
        11 if at_zero(c, g + glow::LEFT) => {
            c.item_remove(task);
            c.set_u32(g + STATE, GONE);
        }
        _ => {}
    }
    for k in 0..2 {
        let goes = c.u32(g + glow::GOES[k]);
        let gone = c.u32(g + glow::GONE[k]).wrapping_sub(goes);
        c.set_u32(g + glow::GONE[k], gone);
        let goes = goes.wrapping_add(c.u32(g + glow::FASTER[k]));
        c.set_u32(g + glow::GOES[k], goes);
    }
    counts_down(c, g + glow::LEFT);
}

/// 10008250.
fn lights_begin(c: &mut Ctx, l: u32) {
    c.task_add(l + lights::TASK, LIGHTS_JOB, l);
    for (n, at, to) in [
        (3, lights::AMBIENT, [0.3; 4]),
        (2, lights::THIRD, [0.45, 0.15, 0.1, 1.0]),
        (1, lights::SECOND, [0.0, 0.0, 0.0, 1.0]),
        (0, lights::FIRST, [0.0, 0.0, 0.0, 1.0]),
    ] {
        let now = c.h.api.as_deref().map_or([0.0; 4], |a| a.light_colour(n));
        c.set_vec(l + at, now);
        c.set_vec(l + at + if at == lights::AMBIENT { 0x20 } else { 0x10 }, sub4(to, now));
    }
    let now = c.h.api.as_deref().map_or([0.0; 4], |a| a.light_dir(2));
    c.set_vec(l + lights::TURN, vu0_normalize(now));
    c.set_vec(l + lights::TURNS_TO, vu0_normalize([0.5, -1.0, 0.0, 1.0]));
    for at in [lights::FLARE, lights::REST, lights::STATE] {
        c.set_u32(l + at, 0);
    }
}

/// 10007e30: three flares, then the scene dark and red for 240 frames, and back.
fn lights_turn(c: &mut Ctx, task: u32, l: u32) {
    let by = |c: &mut Ctx, at: u32, by: f32| {
        let v = c.f32(l + at) + by;
        c.set_f32(l + at, v);
        v
    };
    loop {
        match c.u32(l + lights::STATE) {
            0 => {
                c.set_u32(l + lights::STATE, 1);
                c.set_u32(l + lights::FLARES, 2);
            }
            1 => {
                if 1.0 <= by(c, lights::FLARE, 0.2) {
                    c.set_u32(l + lights::STATE, 2);
                    c.set_f32(l + lights::FLARE, 1.0);
                }
                break;
            }
            2 => {
                if 0.0 < by(c, lights::FLARE, -0.05) {
                    break;
                }
                c.set_f32(l + lights::FLARE, 0.0);
                let left = c.u32(l + lights::FLARES);
                c.set_u32(l + lights::FLARES, left.wrapping_sub(1));
                if left != 0 {
                    c.set_u32(l + lights::STATE, 1);
                    break;
                }
                c.set_u32(l + lights::STATE, 0x33);
            }
            0x33 => {
                by(c, lights::FLARE, 0.02);
                if by(c, lights::REST, 0.02) < 1.0 {
                    break;
                }
                c.set_f32(l + lights::FLARE, 1.0);
                c.set_f32(l + lights::REST, 1.0);
                c.set_u32(l + lights::LEFT, 0xf0);
                c.set_u32(l + lights::STATE, 11);
            }
            11 if at_zero(c, l + lights::LEFT) => c.set_u32(l + lights::STATE, OVER),
            OVER => {
                by(c, lights::FLARE, -0.02);
                if by(c, lights::REST, -0.02) <= 0.0 {
                    c.set_f32(l + lights::FLARE, 0.0);
                    c.set_f32(l + lights::REST, 0.0);
                    c.item_remove(task);
                    c.set_u32(l + lights::STATE, GONE);
                }
                break;
            }
            _ => break,
        }
    }
    let (flare, rest) = (c.f32(l + lights::FLARE), c.f32(l + lights::REST));
    for (n, at, far, k) in [
        (3, lights::AMBIENT, 0x20, flare),
        (2, lights::THIRD, 0x10, rest),
        (1, lights::SECOND, 0x10, rest),
        (0, lights::FIRST, 0x10, rest),
    ] {
        let (from, way) = (c.vec(l + at), c.vec(l + at + far));
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_light_colour3(n, std::array::from_fn(|i| way[i] * k + from[i]));
        }
    }
    let (from, to) = (c.vec(l + lights::TURN), c.vec(l + lights::TURNS_TO));
    let turned = std::array::from_fn(|i| to[i] * rest + from[i] * (1.0 - rest));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_light_dir(2, vu0_normalize(turned));
    }
    counts_down(c, l + lights::LEFT);
}

/// The blade's point.
fn point(c: &Ctx, chr: u32) -> [f32; 4] {
    let body = c.u32(chr + HANDLE);
    let blade = c.h.api.as_deref().and_then(|a| Some(mul(&a.chr_root(body)?, &a.element_base(body, BLADE)?)));
    match blade {
        Some(m) => apply4(&m, POINT),
        None => {
            log::error!("GAP: effect 585: the attacker has no blade yet");
            [0.0, 0.0, 0.0, 1.0]
        }
    }
}

/// 100078a0.
fn drops_begin(c: &mut Ctx, s: u32, chr: u32) {
    let f = c.eg.layout.file;
    c.task_add(s + drops::TASK, DROPS_JOB, s);
    let at = point(c, chr);
    c.set_vec(s, at);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, 0);
    c.set_u32(s + drops::CHR, chr);
    c.set_u32(s + drops::SHAPE, shape);
    c.set_u32(s + drops::STATE, 0);
}

/// 10007170: once the blade is out, five to eight drops a frame along the way its point went, until there are 96.
fn drops_fly(c: &mut Ctx, task: u32, s: u32) {
    let chr = c.u32(s + drops::CHR);
    let at = point(c, chr);
    if c.u32(s + drops::STATE) == 0 {
        c.set_u32(s + drops::STATE, 1);
        c.set_u32(s + drops::LEFT, 0xf2);
    }
    if c.u32(s + drops::STATE) == 1 && at_zero(c, s + drops::LEFT) {
        c.set_u32(s + drops::STATE, 10);
    }
    match c.u32(s + drops::STATE) {
        10 => {
            drops_come(c, s, at);
            drops_drawn(c, s);
        }
        OVER => {
            let shape = c.u32(s + drops::SHAPE);
            for k in 0..c.u32(s + drops::COUNT) {
                let index = s + drops::FRAMES + 4 * k;
                c.e.render.push(RenderCall::SpriteRelease { index, shape });
            }
            c.item_remove(task);
            c.set_u32(s + drops::STATE, GONE);
        }
        _ => {}
    }
    c.set_vec(s, at);
    counts_down(c, s + drops::LEFT);
}

fn random(c: &mut Ctx) -> u32 {
    c.h.api.as_deref_mut().map_or(0, |a| a.effect_random())
}

/// 0x4cc less 0.99.
fn some(c: &mut Ctx) -> f32 {
    f32::from_bits((random(c) & 0x7f_ffff) + 0x3f80_0000) - 0.99
}

fn drops_come(c: &mut Ctx, s: u32, at: [f32; 4]) {
    let more = (random(c) & 3) + 5;
    let n = c.u32(s + drops::COUNT);
    if drops::MOST < n + more {
        return;
    }
    let step = sub4(c.vec(s), at).map(|v| v * (1.0 / more as f32));
    c.set_u32(s + drops::COUNT, n + more);
    for (k, j) in (n..n + more).zip((1..=more).rev()) {
        c.set_u16(s + drops::FRAMES + 4 * k, 0);
        let size = some(c);
        let time = random(c) as u16;
        c.set_u16(s + drops::FRAMES + 4 * k + 2, time);
        // (Its way is the blade's own length, not the blade's in the world: straight down whatever way the blade is.)
        let mut way = [0.0; 4];
        for i in 0..3 {
            way[i] = (some(c) * 0.5 + 0.8) * (POINT[i] * size) * 0.7 * 0.25;
        }
        way[3] = (size * 0.75 + 0.15) * 1.6 * 0.5;
        c.set_vec(s + drops::WAYS + 0x10 * k, way);
        let back: [f32; 3] = std::array::from_fn(|i| at[i] + step[i] * j as f32);
        c.set_vec(s + drops::PLACES + 0x10 * k, [back[0], back[1], back[2], 1.0]);
        c.set_u16(s + drops::TURNS + 2 * k, time);
    }
}

fn drops_drawn(c: &mut Ctx, s: u32) {
    let shape = c.u32(s + drops::SHAPE);
    let view = c.h.view;
    let sine = crate::traced_tables::sine();
    for k in 0..c.u32(s + drops::COUNT) {
        let (place, way) = (s + drops::PLACES + 0x10 * k, s + drops::WAYS + 0x10 * k);
        let (at, [x, y, z, size]) = (c.vec(place), c.vec(way));
        let turn = u32::from(c.u16(s + drops::TURNS + 2 * k));
        let sin = sine[(turn >> 4) as usize];
        let cos = sine[(turn.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
        let mut matrix = IDENTITY;
        matrix[0] = size * cos;
        matrix[1] = size * sin;
        matrix[4] = 0.0 - size * sin;
        matrix[5] = size * cos;
        matrix[10] = size;
        matrix[12..16].copy_from_slice(&apply4(&view, at));
        let index = s + drops::FRAMES + 4 * k;
        if let Some((frame, create)) = sprite_frame(c, index, shape) {
            c.e.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index,
                shape,
                frame,
                param_flags: 0x80_0000,
                // (Taken away from the picture: red.)
                colour: [0, 0x80, 0x80, 0x80],
                matrix,
                work_matrix: Some(matrix),
                create,
            })));
        }
        c.set_vec(place, [at[0] + x, at[1] + y, at[2] + z, at[3]]);
        c.set_vec(way, [x, y + 0.03, z, size]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;
    use super::*;

    #[test]
    fn the_file_loads_and_its_fires_are_in_pairs() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0585.dll")).unwrap();
        let e = Effect::load(585, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for k in 0..FIRES {
            assert_eq!(e.space.u32(0x1000_c618 + 8 * k) as i32, COMES_UP + k as i32);
            assert_eq!(e.space.u32(0x1000_c61c + 8 * k) as i32, BURNS + k as i32);
        }
        assert!(0 < e.space.u16(relocate::oef2_get(&e.space, e.layout.oef2, 9, 0) + 6) as i16);
        assert_ne!(relocate::oef2_get(&e.space, e.layout.oef2, 2, glow::TEXTURE), 0);
    }
}
