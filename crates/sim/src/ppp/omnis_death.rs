//! 0645: the end of Seymour's last shape. His four discs shake where they stand, sink, tilt and fade, sprites coming off each;
//! light after light bursts from himself; then the last one, a white screen, and he is gone.
//!
//! Decompile: work/decomp/magic0645.

use super::ego::{Class, Ctx, node};
use super::ego_events::{flash_ends, flash_from, flash_init};
use super::ego_walk::{done, motion, scale_of};
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4};

pub const TASK: u32 = 0x1006_92f0;
pub const JOB: u32 = 0x1000_7c60;
/// The jobs of its other tasks: himself, the lights, a light, the discs, a disc, a disc's sprites.
const MOTIONS_JOB: u32 = 0x1000_7b20;
const LIGHTS_JOB: u32 = 0x1000_79a0;
const LIGHT_JOB: u32 = 0x1000_7780;
const DISCS_JOB: u32 = 0x1000_72c0;
const DISC_JOB: u32 = 0x1000_6f50;
const CLOUD_JOB: u32 = 0x1000_6990;

const STATE: u32 = 0x18;
const LEFT: u32 = 0x1c;
const OVER: u32 = 10000;
const GONE: u32 = 20000;
const HANDLE: u32 = 0x54;
/// How a character node's end treats its motion.
const ENDS_HOW: u32 = 0x6c;
const PART_FLAGS: u32 = 0xe8;

/// The main task: the lights, the motions, the discs; himself and after him the discs' characters; the last light's place,
/// size, matrix and part; the flash; the sound.
const LIGHTS: u32 = 0x20;
const MOTIONS: u32 = 0x5e0;
const DISCS: u32 = 0x604;
const CHRS: u32 = 0x5880;
const CHR_SIZE: u32 = 0x98;
const LAST_PLACE: u32 = 0x5c54;
const LAST_SCALE: u32 = 0x5c80;
const LAST_MATRIX: u32 = 0x6090;
const LAST_PART: u32 = 0x62e0;
const FLASH: u32 = 0x6520;
const SOUND: u32 = 0x657c;
/// The slots of the battle he and his discs have.
const SLOTS: u32 = 0x14;
const DISC_COUNT: u32 = 4;
/// His motions: struck, and as he goes.
const STRUCK: u32 = 0x4a;
const GOES: u32 = 0x4b;
/// The bits of his effect level that go at the beginning.
const LEVEL_GOES: u32 = 0x30;
const FADE: i16 = 0x5a;

/// The lights: their place, state and count, how many came; two that take turns, each a task.
mod lights {
    pub const TASK: u32 = 0x10;
    pub const STATE: u32 = 0x28;
    pub const LEFT: u32 = 0x2c;
    pub const COUNT: u32 = 0x30;
    pub const CHR: u32 = 0x34;
    pub const LIGHT: u32 = 0x40;
    pub const LIGHT_SIZE: u32 = 0x2c0;
}

/// A light: matrix, place, size, part.
mod light {
    pub const MATRIX: u32 = 0x1c;
    pub const PLACE: u32 = 0x168;
    pub const SCALE: u32 = 0x194;
    pub const PART: u32 = 0x1c0;
}

/// What sinks, a disc or all of them: how fast and how much faster, where it stands, its place, its angles or its size; the
/// matrix of all of them and the discs; a disc's matrix, sprites and character.
mod sinks {
    pub const SPEED: u32 = 0x20;
    pub const FASTER: u32 = 0x24;
    pub const HOME: u32 = 0x28;
    pub const PLACE: u32 = 0x30;
    pub const TURN: u32 = 0x5c;
    pub const MATRIX: u32 = 0x88;
    pub const DISC: u32 = 0x105c;
    pub const DISC_SIZE: u32 = 0x1088;
    pub const CHRS: u32 = 0x1058;
    pub const DISC_MATRIX: u32 = 0xb4;
    pub const CLOUD: u32 = 0x200;
    pub const DISC_CHR: u32 = 0x1084;
}

/// A disc's sprites, 96 in a ring: their places, ways (the fourth: the size) and frames; the shape, the task, its state and
/// count, how many came, how much of them there is, whether they go, the character.
mod cloud {
    pub const PLACES: u32 = 0x10;
    pub const WAYS: u32 = 0x610;
    pub const FRAMES: u32 = 0xcd0;
    pub const SHAPE: u32 = 0xe50;
    pub const TASK: u32 = 0xe54;
    pub const STATE: u32 = 0xe6c;
    pub const LEFT: u32 = 0xe70;
    pub const COUNT: u32 = 0xe74;
    pub const THERE: u32 = 0xe78;
    pub const GOES: u32 = 0xe7c;
    pub const CHR: u32 = 0xe80;
    pub const RING: u32 = 0x60;
}

/// The file's jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        JOB => ends(c, task, d),
        MOTIONS_JOB => motions(c, task, d),
        LIGHTS_JOB => lights_come(c, task, d),
        LIGHT_JOB => light_goes(c, task, d),
        DISCS_JOB => sink(c, task, d, true),
        DISC_JOB => sink(c, task, d, false),
        CLOUD_JOB => cloud_drifts(c, task, d),
        _ => return false,
    }
    true
}

fn counts_down(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn at_zero(c: &Ctx, at: u32) -> bool {
    (c.u32(at) as i32) < 1
}

/// 0x4cc less 0.99 (0.01 to 1.01), taken from a half.
fn off_middle(c: &mut Ctx) -> f32 {
    0.5 - some(c)
}

fn some(c: &mut Ctx) -> f32 {
    f32::from_bits((random(c) & 0x7f_ffff) + 0x3f80_0000) - 0.99
}

fn random(c: &mut Ctx) -> u32 {
    c.h.api.as_deref_mut().map_or(0, |a| a.effect_random())
}

/// 10007c60: the main job.
fn ends(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let him = d + CHRS;
    loop {
        match c.u32(d + STATE) {
            0 => {
                begins(c, d);
                c.set_u32(d + LEFT, 0x1e);
                c.set_u32(d + STATE, 0x14);
            }
            0x14 if at_zero(c, d + LEFT) => {
                c.set_u32(d + LEFT, 0x82);
                c.set_u32(d + STATE, 10);
            }
            10 if at_zero(c, d + LEFT) => {
                c.vec_init(d + LAST_SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 0.3]);
                let (place, scale) = (d + LAST_PLACE, d + LAST_SCALE);
                c.std_mat_init(d + LAST_MATRIX, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
                c.part_in(d + LAST_PART, d + LAST_MATRIX, 0);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + LEFT, 0xdc);
                c.set_u32(d + LIGHTS + lights::STATE, OVER);
                c.set_u32(d + MOTIONS + STATE, OVER);
                break;
            }
            11 if c.u32(d + LEFT) == 0 => {
                let body = c.u32(him + HANDLE);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.screen_fade(FADE, false, true);
                    api.set_chr_effect_level(body, 0);
                }
                c.set_u32(d + STATE, 12);
                c.set_u32(d + LEFT, 0x3c);
                break;
            }
            12 if c.u32(d + LEFT) == 0 => {
                if c.u32(d + LAST_PART + PART_FLAGS) & 4 == 0 {
                    c.part_free(d + LAST_PART);
                }
                c.set_u32(d + STATE, OVER);
            }
            OVER => {
                c.chr_fade(him, 1.0, 0);
                c.unlink(him);
                c.chr_end(him);
                c.item_remove(task);
                break;
            }
            _ => break,
        }
    }
    counts_down(c, d + LEFT);
}

/// The main job's first state.
fn begins(c: &mut Ctx, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let him = d + CHRS;
    for k in 0..=DISC_COUNT {
        c.chr_init(him + CHR_SIZE * k, root, SLOTS + k, 0);
    }
    c.set_u32(him + ENDS_HOW, 1);
    let body = c.u32(him + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        let level = api.chr_effect_level(body);
        api.set_chr_effect_level(body, level & !LEVEL_GOES);
    }

    let m = d + MOTIONS;
    c.task_add(m, MOTIONS_JOB, m);
    motion(c, him, STRUCK);
    c.set_u32(m + 0x20, him);
    c.set_u32(m + STATE, 0);

    let l = d + LIGHTS;
    c.task_add(l + lights::TASK, LIGHTS_JOB, l);
    for k in 0..2 {
        c.set_u32(l + lights::LIGHT + k * lights::LIGHT_SIZE + STATE, GONE);
    }
    let stands = c.h.api.as_deref().and_then(|a| a.chr_root(body)).unwrap_or(IDENTITY);
    c.set_vec(l, apply4(&stands, [0.0, 0.0, -0.0, 1.0]));
    c.set_u32(l + lights::CHR, him);
    for at in [lights::COUNT, lights::LEFT, lights::STATE] {
        c.set_u32(l + at, 0);
    }

    discs(c, d + DISCS, him + CHR_SIZE);

    flash_init(c, d + FLASH);
    flash_from(c, d + FLASH, 255.0, 0.025);
    flash_ends(c, d + FLASH);
    c.vec_init(d + LAST_PLACE, Class::Vec, root, apply4(&stands, [0.0, 0.0, -1000.0, 1.0]));
    c.se_init(d + SOUND, root, f.parts_mat, d + LAST_PLACE, f.oef2, 0);
    c.sound_starts(d + SOUND);
}

/// 10007460: the discs, about the middle of the four.
fn discs(c: &mut Ctx, p: u32, chrs: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(p, DISCS_JOB, p);
    let mut middle = [0.0f32; 3];
    for k in 0..DISC_COUNT {
        let at = place_of(c, chrs + CHR_SIZE * k);
        (0..3).for_each(|i| middle[i] += at[i]);
    }
    let [x, y, z] = middle.map(|v| v * 0.25);
    c.vec_init(p + sinks::PLACE, Class::Vec, root, [x, y, z, 1.0]);
    c.node_init(p + sinks::TURN, Class::IVec, root);
    c.facing_angles(chrs, p + sinks::TURN + node::VALUE);
    let matrix = p + sinks::MATRIX;
    c.std_mat_init(matrix, root, f.parts_mat, p + sinks::PLACE, p + sinks::TURN, f.parts_scale);
    let frame = c.u8(f.frame);
    c.run_node(matrix, frame);
    for k in 0..DISC_COUNT {
        disc(c, p + sinks::DISC + sinks::DISC_SIZE * k, chrs + CHR_SIZE * k, matrix);
    }
    c.set_f32(p + sinks::HOME, x);
    c.set_f32(p + sinks::HOME + 4, z);
    c.set_u32(p + sinks::CHRS, chrs);
    c.set_u32(p + STATE, 0);
}

fn place_of(c: &Ctx, chr: u32) -> [f32; 3] {
    c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(c.u32(chr + HANDLE)))
}

/// 100070d0: a disc, held by a matrix in that of them all.
fn disc(c: &mut Ctx, q: u32, chr: u32, all: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(q, DISC_JOB, q);
    let [x, y, z] = place_of(c, chr);
    let into = super::driver::rigid_inverse(&c.mat(all + super::ego::mat::WORLD));
    let at = apply4(&into, [x, y, z, 1.0]);
    c.vec_init(q + sinks::PLACE, Class::Vec, root, at);
    scale_of(c, chr, q + sinks::TURN);
    let matrix = q + sinks::DISC_MATRIX;
    c.std_mat_init(matrix, root, all, q + sinks::PLACE, f.parts_angles, q + sinks::TURN);
    c.chr_hold_by(chr, matrix);

    let s = q + sinks::CLOUD;
    c.task_add(s + cloud::TASK, CLOUD_JOB, s);
    c.set_u32(s + cloud::GOES, 0);
    let shape = relocate::oef2_get(&c.e.space, f.oef2, 9, 0);
    c.set_u32(s + cloud::CHR, chr);
    c.set_u32(s + cloud::SHAPE, shape);
    c.set_u32(s + cloud::STATE, 0);

    c.set_f32(q + sinks::HOME, at[0]);
    c.set_f32(q + sinks::HOME + 4, at[2]);
    c.set_u32(q + sinks::DISC_CHR, chr);
    c.set_u32(q + STATE, 0);
}

/// 100072c0, 10006f50 for one disc: it shakes; after a second it fades within 180 frames' time and 64 more; all of them
/// together sink and tilt meanwhile.
fn sink(c: &mut Ctx, task: u32, p: u32, all: bool) {
    for (k, home) in [(0, 0), (8, 4)] {
        let at = off_middle(c) * 3.0 + c.f32(p + sinks::HOME + home);
        c.set_f32(p + sinks::PLACE + node::VALUE + k, at);
    }
    loop {
        match c.u32(p + STATE) {
            0 => {
                c.set_u32(p + STATE, 1);
                c.set_u32(p + LEFT, 0x1e);
                break;
            }
            1 if at_zero(c, p + LEFT) => c.set_u32(p + STATE, 0x14),
            0x14 => {
                c.set_f32(p + sinks::FASTER, 0.005);
                c.set_f32(p + sinks::SPEED, 0.05);
                c.set_u32(p + LEFT, 0xb4);
                c.set_u32(p + STATE, 0x15);
            }
            state @ (0x15 | 0x16) => {
                if state == 0x15 && at_zero(c, p + LEFT) {
                    // (All of them: the first one's character once more; nothing of theirs heeds the word set after.)
                    let chr = c.u32(p + if all { sinks::CHRS } else { sinks::DISC_CHR });
                    c.chr_fade(chr, 0.0, 0x40);
                    c.set_u32(p + STATE, 0x16);
                    if !all {
                        c.set_u32(p + sinks::CLOUD + cloud::GOES, 1);
                    }
                    c.set_u32(p + LEFT, 0x40);
                } else if state == 0x15 && !all {
                    break;
                }
                if all {
                    let speed = c.f32(p + sinks::FASTER) + c.f32(p + sinks::SPEED);
                    c.set_f32(p + sinks::SPEED, speed);
                    let tilt = p + sinks::TURN + node::VALUE + 8;
                    let v = c.u32(tilt).wrapping_add(0x20);
                    c.set_u32(tilt, v);
                    let y = p + sinks::PLACE + node::VALUE + 4;
                    let v = c.f32(y) + speed;
                    c.set_f32(y, v);
                }
                if !at_zero(c, p + LEFT) {
                    break;
                }
                c.set_u32(p + STATE, OVER);
            }
            OVER => {
                c.item_remove(task);
                c.set_u32(p + STATE, GONE);
                break;
            }
            _ => break,
        }
    }
    counts_down(c, p + LEFT);
}

/// 10007b20: his motions: once struck, he goes.
fn motions(c: &mut Ctx, task: u32, m: u32) {
    match c.u32(m + STATE) {
        0 => {
            let him = c.u32(m + 0x20);
            if done(c, him) {
                motion(c, him, GOES);
                c.set_u32(m + STATE, 1);
            }
        }
        OVER => {
            c.item_remove(task);
            c.set_u32(m + STATE, GONE);
        }
        _ => {}
    }
    counts_down(c, m + LEFT);
}

/// 100079a0: a light every 55 frames, two at most at once.
fn lights_come(c: &mut Ctx, task: u32, l: u32) {
    match c.u32(l + lights::STATE) {
        0 => {
            c.set_u32(l + lights::STATE, 10);
            c.set_u32(l + lights::LEFT, 0x28);
        }
        10 if at_zero(c, l + lights::LEFT) => {
            let n = c.u32(l + lights::COUNT);
            let t = l + lights::LIGHT + (n & 1) * lights::LIGHT_SIZE;
            if c.u32(t + STATE) == GONE {
                light_comes(c, t, l);
                c.set_u32(l + lights::COUNT, n + 1);
                c.set_u32(l + lights::LEFT, 0x37);
            }
        }
        OVER => {
            c.item_remove(task);
            c.set_u32(l + lights::STATE, GONE);
        }
        _ => {}
    }
    counts_down(c, l + lights::LEFT);
}

/// 100077e0.
fn light_comes(c: &mut Ctx, t: u32, place: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(t, LIGHT_JOB, t);
    let [x, y, z, _] = c.vec(place);
    c.vec_init(t + light::PLACE, Class::Vec, root, [x, y, z, 1.0]);
    c.vec_init(t + light::SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.2]);
    let (at, scale) = (t + light::PLACE, t + light::SCALE);
    c.std_mat_init(t + light::MATRIX, root, f.parts_mat, at, f.parts_angles, scale);
    c.part_in(t + light::PART, t + light::MATRIX, 1);
    c.set_u32(t + STATE, 0);
}

/// 10007780: a light goes with its part.
fn light_goes(c: &mut Ctx, task: u32, t: u32) {
    if c.u32(t + STATE) == 0 && c.u32(t + light::PART + PART_FLAGS) & 4 != 0 {
        for n in [light::PLACE, light::SCALE, light::MATRIX] {
            c.unlink(t + n);
        }
        c.item_remove(task);
        c.set_u32(t + STATE, GONE);
    }
}

/// 10006990: a sprite more each frame about the disc until they are to go, then all of them fainter.
fn cloud_drifts(c: &mut Ctx, task: u32, s: u32) {
    if c.u32(s + cloud::STATE) == 0 {
        c.set_u32(s + cloud::LEFT, 0x14);
        c.set_u32(s + cloud::STATE, 1);
    }
    if c.u32(s + cloud::STATE) == 1 && at_zero(c, s + cloud::LEFT) {
        c.set_u32(s + cloud::THERE, 0xff);
        c.set_u32(s + cloud::STATE, 10);
    }
    if c.u32(s + cloud::STATE) == 10 {
        if 0 < c.u32(s + cloud::THERE) as i32 {
            sprite_comes(c, s);
            sprites_drawn(c, s);
        } else {
            c.item_remove(task);
            c.set_u32(s + cloud::STATE, GONE);
        }
    }
    counts_down(c, s + cloud::LEFT);
}

/// A sprite somewhere on the disc, its way at random, its shape's first frame.
fn sprite_comes(c: &mut Ctx, s: u32) {
    let n = c.u32(s + cloud::COUNT);
    c.set_u32(s + cloud::COUNT, n + 1);
    let k = n % cloud::RING;
    let size = some(c);
    // (Its first frame's time so far is a random number too: most begin a few frames in, a frame of the shape a frame.)
    let time = random(c) as u16;
    c.set_u16(s + cloud::FRAMES + 4 * k, 0);
    c.set_u16(s + cloud::FRAMES + 4 * k + 2, time);
    let (x, y) = (off_middle(c) * 8.0 * 1000.0, off_middle(c) * 8.0 * 1000.0);
    let body = c.u32(c.u32(s + cloud::CHR) + HANDLE);
    let stands = c.h.api.as_deref().and_then(|a| a.chr_root(body)).unwrap_or(IDENTITY);
    c.set_vec(s + cloud::PLACES + 0x10 * k, apply4(&stands, [x, y, 0.0, 1.0]));
    let way = [off_middle(c), off_middle(c), off_middle(c), (size * 0.75 + 0.15) * 1.6 * 0.5];
    c.set_vec(s + cloud::WAYS + 0x10 * k, way);
}

fn sprites_drawn(c: &mut Ctx, s: u32) {
    let shape = c.u32(s + cloud::SHAPE);
    let there = c.u32(s + cloud::THERE);
    let view = c.h.view;
    for k in 0..c.u32(s + cloud::COUNT).min(cloud::RING) {
        let (place, way) = (s + cloud::PLACES + 0x10 * k, s + cloud::WAYS + 0x10 * k);
        let (at, [x, y, z, size]) = (c.vec(place), c.vec(way));
        let mut matrix = IDENTITY;
        for i in [0, 5, 10] {
            matrix[i] = size;
        }
        matrix[12..16].copy_from_slice(&apply4(&view, at));
        let mut nearer = matrix;
        nearer[14] -= 20.0;
        if let Some((frame, create)) = sprite_frame(c, s + cloud::FRAMES + 4 * k, shape) {
            c.e.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: s + cloud::FRAMES + 4 * k,
                shape,
                frame,
                param_flags: 0x80_0000,
                colour: [0x80, 0x80, 0x80, there as u8],
                matrix,
                work_matrix: Some(nearer),
                create,
            })));
        }
        c.set_vec(place, [at[0] + x, at[1] + y, at[2], at[3]]);
        c.set_vec(way, [x, y - 0.05, z, size]);
    }
    if c.u32(s + cloud::GOES) != 0 {
        c.set_u32(s + cloud::THERE, there.wrapping_sub(4));
    }
}

/// 10006800: the frame of its shape a sprite shows and the blend it is drawn with, none past the last; its time on.
pub(super) fn sprite_frame(c: &mut Ctx, state: u32, shape: u32) -> Option<(u16, u32)> {
    let frame = c.u16(state);
    if c.u16(shape + 6) as i16 as i32 <= i32::from(frame) {
        c.e.render.push(RenderCall::SpriteRelease { index: state, shape });
        return None;
    }
    let record = shape + (u32::from(frame) + 2) * 8;
    let sprites = shape.wrapping_add(c.u16(record) as i16 as i32 as u32);
    let blend = match c.u8(sprites.wrapping_add(c.u32(sprites + 4)) + 4) {
        0 => 0x48,
        b => b,
    };
    let time = c.u16(state + 2).wrapping_add(0x100);
    let lasts = i32::from(c.u16(record + 2) as i16);
    if lasts <= i32::from(time) {
        c.set_u16(state, frame + 1);
        c.set_u16(state + 2, time.wrapping_sub(lasts as u16));
    } else {
        c.set_u16(state + 2, time);
    }
    Some((frame, super::programs::blend_state(blend) | 1))
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;
    use super::*;

    #[test]
    fn the_file_loads_with_its_sprites_shape() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0645.dll")).unwrap();
        let e = Effect::load(645, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let shape = relocate::oef2_get(&e.space, e.layout.oef2, 9, 0);
        assert!(0 < e.space.u16(shape + 6) as i16);
    }
}
