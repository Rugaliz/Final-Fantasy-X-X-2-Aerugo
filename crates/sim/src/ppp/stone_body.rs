//! 0297 (kino0300, after the battle on Mushroom Rock; the Ego toolkit, [`super::ego`]): the body of actor 0x14 turns to
//! stone from its feet up, then crumbles away. The body's materials are swapped for the file's own effect
//! ([`super::Surface`]), which takes the stone's height and the grain it is gone by. Decompile: work/decomp/magic0297.

use super::ego::{Class, Ctx, W, mat, node, turn};
use super::ultima::flash;

/// The file's objects.
const TASK: u32 = 0x1031_6680;
const JOB: u32 = 0x1000_7520;
const CHARACTER: u32 = 0x1031_66c0;
const CHARACTER_MAT: u32 = 0x1031_6320;
const STONE: u32 = 0x1031_6560;
const FLASH: u32 = 0x1031_6840;
const FEET: u32 = 0x1031_6780;
const SOUND: u32 = 0x1031_6800;
/// The parts' placing: the body's facing and the matrix at its feet; the point over it, the two scales and matrices.
const FACING: u32 = 0x1031_6520;
const FEET_MAT: u32 = 0x1031_6b38;
const POINT: u32 = 0x1031_64d8;
const SCALES: [u32; 2] = [0x1031_6480, 0x1031_64ac];
const MATS: [u32; 2] = [0x1031_68a0, 0x1031_69ec];
const PARTS: [u32; 2] = [0x1009_5ff0, 0x1009_60f0];

/// The actor, and its motions: struck, turning, crumbled.
const ACTOR: u32 = 0x14;
const MOTIONS: [u32; 3] = [0x1075_1051, 0x1075_1053, 0x1075_1054];

/// The task's state and frame.
const STATE: u32 = 0x18;
const FRAME: u32 = 0x28;

/// EgoChrOvr: a body's surface.
mod surface {
    /// The surface's texture words, the character and its matrix.
    pub const TEXTURE: u32 = 0x80;
    pub const CHARACTER: u32 = 0x88;
    pub const MATRIX: u32 = 0x8c;
    /// Its height, the depth of its edge, the height it goes to and by a frame (in the model's own units).
    pub const HEIGHT: u32 = 0x94;
    pub const EDGE: u32 = 0x98;
    pub const TO: u32 = 0x9c;
    pub const BY: u32 = 0xa0;
    /// The grain (of 1) still whole, and what it loses a frame.
    pub const WHOLE: u32 = 0xa4;
    pub const LOSS: u32 = 0xa8;
    /// What it does ([`TAKES_TEXTURE`] …), the grain's soft edge (of 256), its frames.
    pub const DOES: u32 = 0xb4;
    pub const SOFT: u32 = 0xb8;
    pub const LEFT: u32 = 0xba;
}
/// (1: it has a palette of its own, which only the PS2's packets read.)
const HAS_PALETTE: u16 = 1;
const TAKES_TEXTURE: u16 = 2;
const RISES: u16 = 4;
const CRUMBLES: u16 = 8;
/// The surface's mode of 0xd5c.
const MODE: u32 = 2;
/// The grain's range while nothing crumbles.
const NOT_CRUMBLING: f32 = -99999.0;

/// The start (10007e30): the parts' matrix, the task tag, the roots, the file; its task.
pub fn start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.parts_mat_init();
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    c.file_init_for(2);
    c.task_add(TASK, JOB, TASK);
    for at in [STATE, FRAME, 0x1c] {
        c.set_u32(TASK + at, 0);
    }
}

/// The stop (10008020): the body hidden (+0x180) and put far away, its own materials back.
pub fn stop(c: &mut Ctx) {
    let body = c.u32(CHARACTER + 0x54);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.put_away(body);
        api.clear_bone_params();
    }
}

/// The task's job (10007520); false: `job` is not it.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    if job != JOB {
        return false;
    }
    loop {
        match c.u32(d + STATE) {
            0 => {
                set_up(c);
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                c.chr_motion(CHARACTER, MOTIONS[0]);
                super::ultima::flash_white(c, FLASH);
                let ends = c.u16(FLASH + flash::ENDS) | 1;
                c.set_u16(FLASH + flash::ENDS, ends);
                c.set_u32(d + STATE, 11);
            }
            11 if waits(c) => {
                c.chr_motion(CHARACTER, MOTIONS[1]);
                c.set_u32(d + FRAME, 0);
                c.set_u32(d + STATE, 20);
                continue;
            }
            20 if 20 <= c.u32(d + FRAME) as i32 => {
                turn_starts(c);
                c.set_u32(d + STATE, 21);
                c.set_u32(d + FRAME, 0);
            }
            21 if 125 <= c.u32(d + FRAME) as i32 => {
                crumble_starts(c);
                c.set_u32(d + STATE, 22);
            }
            22 if waits(c) => {
                c.chr_motion(CHARACTER, MOTIONS[2]);
                c.set_u32(d + STATE, 23);
            }
            23 if 210 <= c.u32(d + FRAME) as i32 => {
                c.set_u32(d + STATE, 10000);
                continue;
            }
            10000 => {
                c.chr_end(CHARACTER);
                c.item_remove(task);
            }
            _ => {}
        }
        let frame = c.u32(d + FRAME).wrapping_add(1);
        c.set_u32(d + FRAME, frame);
        return true;
    }
}

/// The body waits on its motion (10002a60: 0x50 for an actor's).
fn waits(c: &Ctx) -> bool {
    let body = c.u32(CHARACTER + 0x54);
    c.h.api.as_deref().is_some_and(|x| x.wait_motion(body) != 0)
}

/// State 0: the character with its matrix and feet, the surface (its materials swapped), the flash, the sound.
fn set_up(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    c.chr_init(CHARACTER, root, ACTOR, 1);
    c.set_u32(CHARACTER + 0x6c, 1);
    let body = c.u32(CHARACTER + 0x54);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_bit13(body, true);
    }
    c.node_init(CHARACTER_MAT, Class::ChrMat2, root);
    c.set_u32(CHARACTER_MAT + mat::PARENT, f.parts_mat);
    for at in [mat::PLACE_NODE, mat::SCALE_NODE, mat::ANGLE_NODE] {
        c.set_u32(CHARACTER_MAT + at, 0);
    }
    c.set_u32(CHARACTER_MAT + mat::HANDLE, CHARACTER);
    c.set_u8(CHARACTER_MAT + mat::ORDER, 0);
    c.node_init(STONE, Class::ChrOvr, parts);
    c.set_u16(STONE + surface::LEFT, 1800);
    c.set_u32(STONE + surface::CHARACTER, CHARACTER);
    c.set_u32(STONE + surface::MATRIX, CHARACTER_MAT);
    c.set_f32(STONE + surface::HEIGHT, 20000.0);
    c.set_f32(STONE + surface::EDGE, 0.0);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_surface(body, MODE);
        api.set_texture_base(body, false, -1, 0x3c00);
        api.set_texture_base(body, true, -1, 12000);
    }
    log::trace!("effect 297: the copy of the body's PS2 models (803360) is read by nothing in the remaster");
    let words = super::relocate::oef2_get(&c.e.space, f.oef2, 2, 6);
    for at in [0, 4] {
        let v = c.u32(words + at);
        c.set_u32(STONE + surface::TEXTURE + at, v);
    }
    c.set_u16(STONE + surface::DOES, TAKES_TEXTURE | HAS_PALETTE);
    c.node_init(FLASH, Class::Flash, parts);
    for at in [flash::ALONG, flash::STEP, flash::COUNT] {
        c.set_u32(FLASH + at, 0);
    }
    c.set_u16(FLASH + flash::ENDS, 0);
    c.set_u16(FLASH + flash::BLEND, 0x48);
    c.chr_pos2_init(FEET, root, CHARACTER);
    c.set_u8(FEET + 0x40, 0);
    c.se_init(SOUND, root, f.parts_mat, FEET, f.oef2, 0);
    c.set_u32(SOUND + 0x30, 0);
    c.set_u32(SOUND + 0x2c, 1);
}

/// State 20's end: part 0 (twice its size) over the body, turned as it is; the stone comes up from under its feet.
fn turn_starts(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.node_init(FACING, Class::IVec, root);
    c.facing_angles(CHARACTER, FACING + node::VALUE);
    c.std_mat_init(FEET_MAT, root, f.parts_mat, FEET, FACING, f.parts_scale);
    c.vec_init(POINT, Class::Vec, root, [0.0, -10.0, -10.0, 1.0]);
    c.vec_init(SCALES[0], Class::Vec, root, [1.0, 1.0, 1.0, 2.0]);
    part(c, 0);
    for (at, v) in
        [(surface::EDGE, 100.0), (surface::HEIGHT, 200.0), (surface::TO, -2000.0), (surface::BY, -4.0)]
    {
        c.set_f32(STONE + at, v);
    }
    does(c, RISES);
}

/// State 21's end: part 1 (about a third of its size) at the same point; the stone crumbles in 120 frames.
fn crumble_starts(c: &mut Ctx) {
    let root = c.eg.layout.file.roots[0];
    c.vec_init(SCALES[1], Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3ea6_6666)]);
    part(c, 1);
    c.set_f32(STONE + surface::WHOLE, 1.0);
    c.set_u16(STONE + surface::SOFT, 16);
    c.set_f32(STONE + surface::LOSS, f32::from_bits(0x3c08_8889));
    does(c, CRUMBLES);
}

fn does(c: &mut Ctx, more: u16) {
    let v = c.u16(STONE + surface::DOES) | more;
    c.set_u16(STONE + surface::DOES, v);
}

/// Part `k` of the group at the point over the feet, with its own scale.
fn part(c: &mut Ctx, k: usize) {
    let f = c.eg.layout.file;
    c.std_mat_init(MATS[k], f.roots[0], FEET_MAT, POINT, f.parts_angles, SCALES[k]);
    let group = c.eg.group;
    c.part_init(PARTS[k], f.roots[1], MATS[k], group, f.env, k as u32);
}

/// EgoChrMat2's run (10002f70), its children run: a character's own matrix, from its facing and its place, the turn's
/// rows by 0.001.
pub(super) fn character_mat_run(c: &mut Ctx, w: &W) {
    let n = w.node;
    let chr = c.u32(n + mat::HANDLE);
    c.run_node(chr, w.frame);
    c.facing_angles(chr, n + mat::ANGLES);
    let angles = std::array::from_fn(|k| c.u32(n + mat::ANGLES + 4 * k as u32));
    let Some(turned) = turn(c.u8(n + mat::ORDER), angles) else {
        return c.gap("a character's matrix with an order past the table's");
    };
    c.set_mat(n + mat::TURN, &turned);
    let small = f32::from_bits(0x3a83_126f);
    for row in 0..3 {
        let v = std::array::from_fn(|k| turned[4 * row + k] * small);
        c.set_vec(n + mat::ROWS + 0x10 * row as u32, v);
    }
    let body = c.u32(chr + 0x54);
    let at = c.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(body));
    c.set_vec(n + mat::PLACE, [at[0], at[1], at[2], 1.0]);
    c.set_vec(n + mat::SCALE, [1.0, 1.0, 1.0, 1000.0]);
    c.set_mat(n + mat::WORLD_TURN, &turned);
    let m = c.mat(n + mat::ROWS);
    c.set_mat(n + mat::WORLD, &m);
}

/// EgoChrOvr's run (100034f0), its children run: its height goes on, the grain goes; the surface's values and texture
/// on the body's materials. Over with its frames, or once nothing is whole.
pub(super) fn surface_run(c: &mut Ctx, n: u32) {
    let held = c.held();
    let chr = c.u32(n + surface::CHARACTER);
    let body = c.u32(chr + 0x54);
    if !held {
        let left = c.u16(n + surface::LEFT);
        c.set_u16(n + surface::LEFT, left.wrapping_sub(1));
        if left == 0 {
            c.unlink(n);
            return surface_bases_back(c, body);
        }
        if c.u16(n + surface::DOES) & RISES != 0 {
            let (by, to) = (c.f32(n + surface::BY), c.f32(n + surface::TO));
            let now = by + c.f32(n + surface::HEIGHT);
            c.set_f32(n + surface::HEIGHT, now);
            let past = if by <= 0.0 { now < to } else { to < now };
            if past {
                let v = c.u16(n + surface::DOES) & !RISES;
                c.set_u16(n + surface::DOES, v);
                c.set_f32(n + surface::HEIGHT, to);
            }
        }
    }
    let mut grain = [NOT_CRUMBLING; 2];
    if c.u16(n + surface::DOES) & CRUMBLES != 0 {
        if !held {
            let whole = c.f32(n + surface::WHOLE) - c.f32(n + surface::LOSS);
            c.set_f32(n + surface::WHOLE, whole);
        }
        // (The palette's 256 alphas it writes are the PS2's; with none of them left above 0 it is over.)
        let from = (c.f32(n + surface::WHOLE) * 256.0) as i32;
        let soft = i32::from(c.u16(n + surface::SOFT));
        if from.max(0) == 0 && from + soft <= 0 {
            c.unlink(n);
            return surface_bases_back(c, body);
        }
        grain = [from as f32, soft as f32];
    }
    let page = c.u32(n + surface::TEXTURE) & 0x3fff;
    let (height, edge) = (c.f32(n + surface::HEIGHT), c.f32(n + surface::EDGE));
    let magic = c.e.magic;
    let Some(api) = c.h.api.as_deref_mut() else { return };
    let size = api.data_scale(body);
    let height = height * size * 10.0;
    let top = edge * size * 10.0 + height;
    api.set_bone_param(body, "vec0", [top / 1000.0, height / 1000.0, grain[0], grain[1]]);
    api.set_surface_texture(body, magic, "stoneSampler", page);
}

/// The body's PS2 texture records back at their own bases.
pub(super) fn surface_bases_back(c: &mut Ctx, body: u32) {
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_texture_base(body, false, -1, -1);
        api.set_texture_base(body, true, -1, -1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_file_loads_with_its_two_parts_and_its_stone() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0297.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let mut e = Effect::load(297, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let f = e.ego.as_ref().unwrap().layout.file;
        super::super::relocate::oef2_set(&mut e.space, f.oef2);
        let words = super::super::relocate::oef2_get(&e.space, f.oef2, 2, 6);
        // (Its texture folder holds it as 13312_19_….)
        assert_ne!(e.space.u32(words) & 0x3fff, 0);
        assert_eq!(e.space.u32(words) >> 20 & 0x3f, 0x13);
    }
}
