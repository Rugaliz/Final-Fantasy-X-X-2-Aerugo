//! 0577 Ultimate Jecht Shot: a light in the chest of Braska's Final Aeon opens into space, rings about it; out there the aeon catches
//! a meteor in its hands and hurls it down on the party, where it breaks into its twenty pieces and bursts. The camera is the file's own all the way.
//!
//! Decompile: work/decomp/magic0577.

use super::ego::{Class, Ctx, EgoFile, add4, mat, node, sub4, turn};
use super::ego_camera as cam;
use super::ego_events::{flash_init, random};
use super::ego_walk::{HANDLE, SLOT, bone_mat_init, middle_of_targets, part_fades_in, scale_of};
use super::quake::rigid_inverse;
use super::rcef::vu0_normalize;
use super::summon_scene::blur;
use super::triumphant_grasp::{carry, carry_init};
use super::ultima::flash;
use crate::chr::elements::{apply4, mul};

pub const FILE: EgoFile = EgoFile {
    oef2: 0x1001_1e80,
    table: 0x1001_1738,
    env: 0x101f_0fc4,
    heap: 0x101f_1000,
    heap_size: 0x10_0000,
    group: 0,
    stream: u32::MAX,
    tag: 0x1047_13a0,
    roots: [0x1047_10a0, 0x1047_13c0],
    parts_mat: 0x1047_1240,
    frame: 0x1047_154c,
    held: 0x101e_cec4,
    state: 0x101e_cec8,
    id: 0x1047_13b4,
    screen: 0x1047_1560,
    view: 0x1047_15c0,
    view_copy: 0x1047_1680,
    fog: 0,
    light: 0,
    lights: [0; 3],
    parts_place: 0x1047_1600,
    parts_angles: 0x1047_1520,
    parts_scale: 0x1047_1640,
    attacker: 0x1047_1460,
    target_count: 0x1047_1444,
    targets: 0x1047_15b0,
    places: 0x1047_1140,
    ground: 0x1047_1070,
    task: 0,
    job: 0,
};
/// The table its sounds and textures are in (the particles are in the other).
const SOUNDS: u32 = 0x1011_0540;
/// A tag no task is ever in, and the root of the camera's nodes, which run before the picture is drawn.
const EMPTY_TAG: u32 = 0x1047_1080;
const CAMERA_ROOT: u32 = 0x1047_13e0;

/// The attacker's character, the shake and the blur; where the camera looks and where the meteor is, kept for the others.
const ATTACKER: u32 = 0x1047_1480;
const SHAKE: u32 = 0x1047_1400;
const BLUR: u32 = 0x1047_10c0;
const LOOKED_AT: u32 = 0x1047_1060;
const METEOR_AT: u32 = 0x1047_1450;

const SCENE: u32 = 0x101e_ced0;
const SCENE_JOB: u32 = 0x1000_c750;
const CAMERA: u32 = 0x101f_0700;
const CAMERA_JOB: u32 = 0x1000_91d0;
const LIGHT_JOB: u32 = 0x1000_a6c0;
const STRUCK_JOB: u32 = 0x1000_aac0;
const MOVES_JOB: u32 = 0x1000_ac90;
const PIECE_JOB: u32 = 0x1000_b190;
const METEOR_JOB: u32 = 0x1000_b530;

const OVER: u32 = 10000;
const GONE: u32 = 20000;
/// The meteor's model.
const METEOR_MODEL: u16 = 0x301e;
/// The Yu Pagodas' slots.
const PAGODAS: [u8; 2] = [0x15, 0x16];
/// A part's flags: not run; at its end.
const PART_FLAGS: u32 = 0xe8;
const PART_WAITS: u32 = 2;
const PART_ENDED: u32 = 4;
/// The w of a vector node's value.
const W: u32 = node::VALUE + 0xc;

mod scene {
    pub const STATE: u32 = 0x18;
    pub const FRAMES: u32 = 0x1c;
    pub const LEFT: u32 = 0x20;
    pub const TARGETS: u32 = 0x24;
    /// The light's place and size.
    pub const PLACE: u32 = 0x518;
    pub const SIZE: u32 = 0x544;
    /// The size of the lights of its eyes, later of the last one.
    pub const EYE_SIZE: u32 = 0x570;
    /// The attacker's place, scale, angles and matrix.
    pub const STANDS: u32 = 0x59c;
    pub const SCALE: u32 = 0x5c8;
    pub const ANGLES: u32 = 0x5f4;
    pub const MATRIX: u32 = 0x1034;
    /// Its head and its hand.
    pub const HEAD: u32 = 0x620;
    pub const HAND: u32 = 0x774;
    /// Its eyes: points on the head, matrices, parts.
    pub const EYES: [u32; 2] = [0x8c8, 0x908];
    pub const EYE_MATRICES: [u32; 2] = [0xc50, 0xd9c];
    pub const EYE_PARTS: [u32; 2] = [0x950, 0xa50];
    pub const LIGHT_PART: u32 = 0xb50;
    pub const LIGHT_MATRIX: u32 = 0xee8;
    pub const COLOURS: u32 = 0x1180;
    pub const FLASH: u32 = 0x1268;
    pub const SOUNDS: [u32; 2] = [0x12c4, 0x12fc];
    pub const MOVES: u32 = 0x1338;
    pub const METEOR: u32 = 0x1390;
    pub const CHEST: u32 = 0x3290;
    pub const STRUCK: u32 = 0x37a0;
}
/// The targets' node: its characters, how many.
const TARGET: u32 = 0x1c;
const TARGET_SIZE: u32 = 0x98;
const TARGET_COUNT: u32 = 0x4dc;

mod shot {
    pub const STATE: u32 = 0x18;
    pub const LEFT: u32 = 0x1c;
    /// How fast it turns.
    pub const TURNS: u32 = 0x20;
    pub const TURNS_ABOUT: u32 = 0x24;
    /// What its state counts with; where it goes and the way there.
    pub const A: u32 = 0x28;
    pub const B: u32 = 0x2c;
    pub const C: u32 = 0x30;
    pub const TO: u32 = 0x34;
    pub const WAY: u32 = 0x44;
    pub const CAMERA: u32 = 0x54;
    /// The camera's place and angles about the attacker, its matrix.
    pub const PLACE: u32 = 0x18c;
    pub const ANGLES: u32 = 0x23c;
    pub const MATRIX: u32 = 0x294;
    /// The attacker's place, angles and matrix.
    pub const STANDS: u32 = 0x1b8;
    pub const FACES: u32 = 0x268;
    pub const ATTACKER: u32 = 0x3e0;
    /// The light before the lens: its size, place, matrix, part.
    pub const LENS_SIZE: u32 = 0x1e4;
    pub const LENS_PLACE: u32 = 0x210;
    pub const LENS_MATRIX: u32 = 0x52c;
    pub const LENS_PART: u32 = 0x700;
    /// The points looked at (of the attacker's matrix) and from (of the camera's).
    pub const FOCUS: u32 = 0x678;
    pub const EYE: u32 = 0x6b8;
    pub const SOUND: u32 = 0x800;
}

mod meteor {
    /// The matrix from the world into its model as it breaks.
    pub const INTO: u32 = 0;
    pub const FROM: u32 = 0x40;
    pub const WAY: u32 = 0x50;
    pub const STATE: u32 = 0x60;
    pub const LEFT: u32 = 0x64;
    /// How far along the way it is and how big, how fast each goes, and how much faster each frame; its whole sizes.
    pub const ALONG: u32 = 0x68;
    pub const GROWN: u32 = 0x6c;
    pub const FAST: u32 = 0x70;
    pub const GROWS: u32 = 0x74;
    pub const SIZES: [u32; 2] = [0x78, 0x7c];
    pub const FASTER: u32 = 0x80;
    pub const GROWS_MORE: u32 = 0x84;
    /// The attacker's hand.
    pub const HAND: u32 = 0x88;
    pub const TASK: u32 = 0x90;
    pub const BODY: u32 = 0xa8;
    /// The meteor's middle as a point of its matrix; its size, angles, how they turn, its matrix.
    pub const MIDDLE: u32 = 0x140;
    pub const SIZE: u32 = 0x180;
    pub const ANGLES: u32 = 0x288;
    pub const SPIN: u32 = 0x2e0;
    pub const MATRIX: u32 = 0x30c;
    /// The fire about it: place, size, angles, two matrices, part.
    pub const FIRE_PLACE: u32 = 0x1ac;
    pub const FIRE_SIZE: u32 = 0x1d8;
    pub const FIRE_ANGLES: u32 = 0x2b4;
    pub const FIRE_ABOUT: u32 = 0x4bc;
    pub const FIRE_MATRIX: u32 = 0x608;
    pub const FIRE_PART: u32 = 0x9f0;
    /// The light as it is caught and hurled: place, size, matrix, part.
    pub const THROW_PLACE: u32 = 0x204;
    pub const THROW_SIZE: u32 = 0x230;
    pub const THROW_MATRIX: u32 = 0x754;
    pub const THROW_PART: u32 = 0xaf0;
    /// The light in its middle: size, matrix, part; its sound.
    pub const GLOW_SIZE: u32 = 0x25c;
    pub const GLOW_MATRIX: u32 = 0x8a0;
    pub const GLOW_PART: u32 = 0xbf0;
    pub const SOUND: u32 = 0xcf0;
    pub const PIECES: u32 = 0xd2c;
}

/// The meteor's pieces: the element each is on, its model part (100116e8, 10011df0).
const PIECES: u32 = 20;
const PIECE_ELEMENTS: u32 = 0x1001_16e8;
const PIECE_PARTS: u32 = 0x1001_1df0;
mod piece {
    pub const SIZE: u32 = 0xe4;
    pub const LEFT: u32 = 0x18;
    pub const WHICH: u32 = 0x1c;
    pub const STATE: u32 = 0x20;
    /// How fast it still is, its strength.
    pub const SPEED: u32 = 0x24;
    pub const ALPHA: u32 = 0x28;
    pub const BODY: u32 = 0x2c;
    pub const INTO: u32 = 0x30;
    /// Its matrix in the world, and in the model.
    pub const WORLD: u32 = 0x34;
    pub const DRIVEN: u32 = 0x74;
    pub const WAY: u32 = 0xb4;
    pub const ANGLES: u32 = 0xc4;
    pub const TURNS: u32 = 0xd4;
}

mod moves {
    pub const HOME: u32 = 0;
    pub const TASK: u32 = 0x10;
    pub const STATE: u32 = 0x28;
    pub const LEFT: u32 = 0x2c;
    /// Its turn, how fast that goes, the angle it starts from; how fast it comes forward and down.
    pub const TURN: u32 = 0x30;
    pub const TURNS: u32 = 0x34;
    pub const ANGLE: u32 = 0x38;
    pub const FORWARD: u32 = 0x40;
    pub const DOWN: u32 = 0x44;
    pub const BODY: u32 = 0x48;
    pub const MATRIX: u32 = 0x4c;
}

mod struck {
    pub const SIZE: u32 = 0x24;
    pub const LEFT: u32 = 0x18;
    pub const STATE: u32 = 0x1c;
    pub const BODY: u32 = 0x20;
}

mod chest {
    pub const LEFT: u32 = 0x18;
    pub const STATE: u32 = 0x1c;
    pub const SIZES: [u32; 2] = [0x20, 0x4c];
    pub const MATRICES: [u32; 2] = [0x78, 0x1c4];
    pub const PARTS: [u32; 2] = [0x310, 0x410];
}

/// EgoBgValL's: the colours' multipliers and the fog's, each now, where to and the way; what the fog and the background were; the
/// background's own way over them; how fast, how far along; the flags.
mod dark {
    pub const MUL: u32 = 0x1c;
    pub const MUL_TO: u32 = 0x2c;
    pub const MUL_WAY: u32 = 0x3c;
    pub const FOG: u32 = 0x4c;
    pub const FOG_TO: u32 = 0x5c;
    pub const FOG_WAY: u32 = 0x6c;
    pub const FOG_WAS: u32 = 0x7c;
    pub const BACK: u32 = 0x8c;
    pub const BACK_WAY: u32 = 0x9c;
    pub const BACK_FROM: u32 = 0xac;
    pub const BACK_WAS: u32 = 0xbc;
    pub const STEP: u32 = 0xcc;
    pub const ALONG: u32 = 0xd0;
    pub const END: u32 = 0xd4;
    pub const LIMIT: u32 = 0xd8;
    pub const BACK_ALONG: u32 = 0xdc;
    pub const BACK_STEP: u32 = 0xe0;
    pub const FLAGS: u32 = 0xe4;
    pub const EASED: u32 = 1;
    pub const LIT: u32 = 2;
    pub const ENDS: u32 = 4;
    pub const OWN_BACK: u32 = 8;
    pub const BACK_RETURNS: u32 = 0x10;
}

// The file's entries.

/// The start (1000d8f0).
pub fn start(c: &mut Ctx, id: u32) {
    let f = FILE;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.tag_init_at(EMPTY_TAG);
    c.root_init(f.roots[0], true);
    c.root_init(CAMERA_ROOT, true);
    c.root_init(f.roots[1], false);
    let attacker = c.u32(f.attacker);
    c.chr_init(ATTACKER, f.roots[0], attacker, 0);
    c.node_init(SHAKE, Class::Shake, f.roots[0]);
    c.set_u8(SHAKE + 0x40, 0);
    c.set_f32(SHAKE + 0x34, 0.0);

    c.node_init(BLUR, Class::EgdBlur2, f.roots[1]);
    c.set_u32(BLUR + blur::MATRIX, f.parts_mat);
    c.set_u32(BLUR + blur::ABOUT, f.parts_place);
    c.set_u8(BLUR + blur::HELD, 0);
    c.set_u32(BLUR + blur::FLAGS, blur::EASED);
    for at in [blur::COLOUR, blur::COLOUR_TO] {
        c.set_vec(BLUR + at, [128.0, 128.0, 128.0, 0.0]);
    }
    c.set_f32(BLUR + blur::SIZE, 1.0);
    c.set_f32(BLUR + blur::SIZE_TO, 1.0);

    c.file_init();
    super::relocate::oef2_set(&mut c.e.space, SOUNDS);
    let cues = super::sdk::EffectSound::sequences(&c.e.space, SOUNDS, 0, 1000);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.sounds_cue(&cues, 2);
    }
    // (0x6c and 0x10: the meteor's motions and model read before they are needed.)
    c.task_add(CAMERA, CAMERA_JOB, CAMERA);
    c.set_u32(CAMERA + shot::STATE, 0);
    c.task_add(SCENE, SCENE_JOB, SCENE);
    c.set_u32(SCENE + scene::FRAMES, 0);
    c.set_u32(SCENE + scene::STATE, 0);
}

/// The stop (1000dbb0).
pub fn stop(c: &mut Ctx) {
    c.unlink(ATTACKER);
    c.chr_end(ATTACKER);
    c.unlink(SHAKE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(0, 0);
    }
}

/// The run entry (1000dc90): once ready, the camera's nodes.
pub fn ready(c: &mut Ctx) {
    super::ego_files::ready_at_once(c);
    if c.u32(FILE.state) < 4 {
        return;
    }
    let frame = next_frame(c);
    c.task_tag_run(EMPTY_TAG);
    c.run_node(CAMERA_ROOT, frame);
    c.orgs_follow();
}

fn next_frame(c: &mut Ctx) -> u8 {
    let frame = c.u8(FILE.frame).wrapping_add(1);
    c.set_u8(FILE.frame, frame);
    frame
}

/// The draw entry (1000dd60).
pub fn draw(c: &mut Ctx) {
    let f = FILE;
    if c.u32(f.state) < 4 {
        return;
    }
    let frame = next_frame(c);
    c.camera_matrices();
    c.task_tag_run(f.tag);
    for n in [f.parts_mat, f.roots[0], f.roots[1]] {
        c.run_node(n, frame);
    }
    c.orgs_follow();
    let idle = c.u32(EMPTY_TAG + 0x10) & c.u32(f.tag + 0x10) & 1 != 0;
    if idle && c.u16(f.roots[1] + node::COUNT) == 0 {
        let id = c.u32(f.id);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_done(id);
        }
    }
}

/// The tasks' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        SCENE_JOB => scene_job(c, task, d),
        CAMERA_JOB => {
            while camera_step(c, task, d) {}
            let at = c.vec(d + shot::FOCUS + node::VALUE);
            c.set_vec(LOOKED_AT, at);
            adds(c, d + shot::LEFT, -1);
        }
        LIGHT_JOB => {
            light_step(c, task, d);
            adds(c, d + chest::LEFT, -1);
        }
        STRUCK_JOB => {
            struck_step(c, task, d);
            adds(c, d + struck::LEFT, -1);
        }
        MOVES_JOB => {
            while moves_step(c, task, d) {}
            adds(c, d + moves::LEFT, -1);
        }
        PIECE_JOB => {
            piece_flies(c, task, d);
            adds(c, d + piece::LEFT, -1);
        }
        METEOR_JOB => {
            while meteor_step(c, task, d) {}
            adds(c, d + meteor::LEFT, -1);
        }
        _ => return false,
    }
    true
}

// What the tasks share.

fn int(c: &Ctx, at: u32) -> i32 {
    c.u32(at) as i32
}

fn adds(c: &mut Ctx, at: u32, by: i32) -> i32 {
    let v = int(c, at).wrapping_add(by);
    c.set_u32(at, v as u32);
    v
}

fn adds_f(c: &mut Ctx, at: u32, by: f32) -> f32 {
    let v = by + c.f32(at);
    c.set_f32(at, v);
    v
}

fn times(c: &mut Ctx, at: u32, by: f32) -> f32 {
    let v = c.f32(at) * by;
    c.set_f32(at, v);
    v
}

fn set_xyz(c: &mut Ctx, at: u32, v: [f32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_f32(at + 4 * k as u32, v);
    }
}

fn set_angles(c: &mut Ctx, n: u32, v: [i32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_u32(n + node::VALUE + 4 * k as u32, v as u32);
    }
}

fn size_is(c: &mut Ctx, n: u32, size: f32) {
    c.set_vec(n + node::VALUE, [1.0, 1.0, 1.0, size]);
}

/// A part over, unless it is.
fn part_goes(c: &mut Ctx, part: u32) {
    if c.u32(part + PART_FLAGS) & PART_ENDED == 0 {
        c.part_free(part);
    }
}

fn part_again(c: &mut Ctx, part: u32, matrix: u32, record: u32) {
    part_goes(c, part);
    c.part_in(part, matrix, record);
}

/// Sound `index` at `place`, now: as loud wherever it is, or (`there`) heard from there.
fn sound(c: &mut Ctx, n: u32, place: u32, index: u32, there: bool) {
    c.se_init(n, FILE.roots[0], FILE.parts_mat, place, SOUNDS, index);
    if !there {
        let flags = c.u32(n + 0x2c) | 6;
        c.set_u32(n + 0x2c, flags);
    }
    c.sound_starts(n);
}

/// How the screen shakes over its frames.
#[derive(Clone, Copy)]
enum Shakes {
    Alike,
    More,
    Less,
}

/// The screen shaken (100065b0): across by the first of `by` and up to the second more, down by the others.
fn shakes(c: &mut Ctx, by: [f32; 4], frames: f32, how: Shakes) {
    let flags = c.u8(SHAKE + 0x40) | 1;
    c.set_u8(SHAKE + 0x40, flags);
    c.set_vec(SHAKE + 0x1c, by);
    c.set_f32(SHAKE + 0x30, frames);
    c.set_f32(SHAKE + 0x2c, frames);
    let (level, falls) = match how {
        Shakes::Alike => (1.0, 0.0),
        Shakes::More => (1.0, 1.0),
        Shakes::Less => (0.0, -1.0),
    };
    c.set_f32(SHAKE + 0x38, level);
    c.set_f32(SHAKE + 0x3c, falls);
}

/// The blur goes from one strength to another by `step` of the way a frame.
fn blurs(c: &mut Ctx, strengths: [f32; 2], step: f32) {
    let n = BLUR;
    c.set_f32(n + blur::COLOUR + 0xc, strengths[0]);
    c.set_f32(n + blur::COLOUR_TO + 0xc, strengths[1]);
    let way = sub4(c.vec(n + blur::COLOUR_TO), c.vec(n + blur::COLOUR));
    c.set_vec(n + blur::COLOUR_WAY, way);
    let way = c.f32(n + blur::SIZE_TO) - c.f32(n + blur::SIZE);
    c.set_f32(n + blur::SIZE_WAY, way);
    for (at, step) in blur::FAST.into_iter().zip([step, 1.0]) {
        c.set_f32(n + at, step);
        c.set_f32(n + at + 4, 0.0);
    }
    let flags = c.u32(n + blur::FLAGS) & !blur::EASED | blur::ON;
    c.set_u32(n + blur::FLAGS, flags);
}

fn blur_sizes(c: &mut Ctx, sizes: [f32; 2]) {
    c.set_f32(BLUR + blur::SIZE, sizes[0]);
    c.set_f32(BLUR + blur::SIZE_TO, sizes[1]);
}

/// A character shown or hidden.
fn shown(c: &mut Ctx, chr: u32, on: bool) {
    let other = c.u16(chr + super::ego_walk::FLAGS) & 1 != 0;
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    if let Some(api) = c.h.api.as_deref_mut() {
        if other {
            api.hide_effect(handle, !on);
        } else {
            api.set_visible(slot, 2, u8::from(on));
        }
    }
}

fn plays(c: &mut Ctx, chr: u32, motion: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, motion);
    }
}

fn motion_over(c: &Ctx, chr: u32) -> bool {
    let slot = c.u32(chr + SLOT) as u8;
    c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0)
}

fn shadows(c: &mut Ctx, on: bool) {
    if let Some(m) = c.h.et.as_deref_mut() {
        m.shadow_switch_set(on);
    }
}

// The light over the whole map (EgoBgValL).

/// Its construction (10001d20): the background's and the fog's colours kept, nothing changed yet.
fn dark_init(c: &mut Ctx, n: u32) {
    c.node_init(n, Class::BgValL, FILE.roots[1]);
    let (back, fog) = c.h.api.as_deref().map_or(([0; 4], [0; 4]), |a| (a.back_colour(), a.fog_colour()));
    c.set_ints(n + dark::BACK_WAS, back.map(|v| v as u32));
    c.set_vec(n + dark::FOG_WAS, fog.map(|v| v as f32));
    for at in [dark::MUL, dark::MUL_TO, dark::FOG, dark::FOG_TO] {
        c.set_vec(n + at, [1.0; 4]);
    }
    for at in [dark::MUL_WAY, dark::FOG_WAY] {
        c.set_vec(n + at, [0.0; 4]);
    }
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_colour_mul([1.0; 4]);
        api.display_set(4);
    }
    c.set_u32(n + dark::FLAGS, dark::EASED);
    c.set_f32(n + dark::END, 1.0);
    c.set_f32(n + dark::LIMIT, f32::from_bits(0x3ba3_d70a));
    c.set_f32(n + dark::ALONG, 1.0);
}

/// Its run (10001fc0), its children run.
pub fn dark_run(c: &mut Ctx, n: u32) {
    let step = c.f32(n + dark::STEP);
    let ways = [(dark::MUL, dark::MUL_TO, dark::MUL_WAY), (dark::FOG, dark::FOG_TO, dark::FOG_WAY)];
    if c.u32(n + dark::FLAGS) & dark::EASED == 0 {
        let along = step + c.f32(n + dark::ALONG);
        c.set_f32(n + dark::ALONG, if along < 1.0 { along } else { 1.0 });
        for (now, to, way) in ways {
            let v = if along < 1.0 {
                let (now, way) = (c.vec(n + now), c.vec(n + way));
                std::array::from_fn(|k| way[k] * step + now[k])
            } else {
                c.vec(n + to)
            };
            c.set_vec(n + now, v);
        }
    } else {
        for (now, to, _) in ways {
            let (v, to) = (c.vec(n + now), c.vec(n + to));
            c.set_vec(n + now, std::array::from_fn(|k| (to[k] - v[k]) * step + v[k]));
        }
        let along = c.f32(n + dark::ALONG);
        c.set_f32(n + dark::ALONG, (1.0 - along) * step + along);
    }
    let mul = c.vec(n + dark::MUL);
    let was = c.ints(n + dark::BACK_WAS);
    let back = std::array::from_fn(|k| (was[k] as i32 as f32 * mul[k]) as i32);
    let (fog, fog_was) = (c.vec(n + dark::FOG), c.vec(n + dark::FOG_WAS));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_colour_mul(mul);
        api.set_back_colour(back);
        api.set_fog_colour(std::array::from_fn(|k| (fog_was[k] * fog[k]) as i32));
    }
    let flags = c.u32(n + dark::FLAGS);
    if flags & dark::OWN_BACK != 0 {
        let mut along = c.f32(n + dark::BACK_STEP) + c.f32(n + dark::BACK_ALONG);
        if 1.0 <= along {
            along = 1.0;
            if flags & dark::BACK_RETURNS != 0 {
                c.set_u32(n + dark::FLAGS, flags & !dark::OWN_BACK);
            }
        }
        c.set_f32(n + dark::BACK_ALONG, along);
        let (from, way) = (c.vec(n + dark::BACK), c.vec(n + dark::BACK_WAY));
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_back_colour(std::array::from_fn(|k| (way[k] * along + from[k]) as i32));
        }
    }
    let limit = c.f32(n + dark::LIMIT);
    let flags = c.u32(n + dark::FLAGS);
    if flags & dark::LIT == 0 {
        if mul[..3].iter().all(|v| limit <= *v) {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.display_set(1);
            }
            c.set_u32(n + dark::FLAGS, flags | dark::LIT);
        }
    } else if mul[..3].iter().all(|v| *v < limit) {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.display_clear(1);
        }
        c.set_u32(n + dark::FLAGS, flags & !dark::LIT);
    }
    if c.u32(n + dark::FLAGS) & dark::ENDS != 0 && c.f32(n + dark::END) <= c.f32(n + dark::ALONG) {
        dark_end(c, n);
    }
}

/// Its end (10001ed0): everything as it was.
fn dark_end(c: &mut Ctx, n: u32) {
    c.unlink(n);
    let back = c.ints(n + dark::BACK_WAS).map(|v| v as i32);
    let fog = c.vec(n + dark::FOG_WAS).map(|v| v as i32);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_back_colour(back);
        api.set_colour_mul([1.0; 4]);
        api.display_clear(4);
        api.display_set(1);
        api.set_fog_colour(fog);
    }
}

/// 100025f0, not eased: from what they are to where they go, `step` of the way a frame; then its end.
fn dark_ends(c: &mut Ctx, n: u32, step: f32) {
    c.set_f32(n + dark::STEP, step);
    c.set_f32(n + dark::ALONG, 0.0);
    dark_ways(c, n);
    let flags = c.u32(n + dark::FLAGS) & !dark::EASED | dark::ENDS;
    c.set_u32(n + dark::FLAGS, flags);
    c.set_f32(n + dark::END, 1.0);
}

fn dark_ways(c: &mut Ctx, n: u32) {
    for (now, to, way) in [(dark::MUL, dark::MUL_TO, dark::MUL_WAY), (dark::FOG, dark::FOG_TO, dark::FOG_WAY)]
    {
        let v = sub4(c.vec(n + to), c.vec(n + now));
        c.set_vec(n + way, v);
    }
}

/// 10002480: the background's colour goes to `to` (none: back to what it was before it first did), `step` of the way a frame.
fn background_goes(c: &mut Ctx, n: u32, to: Option<[f32; 4]>, step: f32) {
    let flags = c.u32(n + dark::FLAGS);
    let now = if flags & dark::OWN_BACK == 0 {
        let (was, mul) = (c.ints(n + dark::BACK_WAS), c.vec(n + dark::MUL));
        let now = std::array::from_fn(|k| was[k] as i32 as f32 * mul[k]);
        c.set_vec(n + dark::BACK_FROM, now);
        now
    } else {
        add4(c.vec(n + dark::BACK), c.vec(n + dark::BACK_WAY))
    };
    c.set_vec(n + dark::BACK, now);
    let to_there = to.unwrap_or_else(|| c.vec(n + dark::BACK_FROM));
    c.set_vec(n + dark::BACK_WAY, sub4(to_there, now));
    let returns = if to.is_none() { dark::BACK_RETURNS } else { 0 };
    c.set_f32(n + dark::BACK_ALONG, 0.0);
    c.set_f32(n + dark::BACK_STEP, step);
    c.set_u32(n + dark::FLAGS, flags | returns | dark::OWN_BACK);
}

// The scene.

fn scene_job(c: &mut Ctx, task: u32, d: u32) {
    while scene_step(c, d) {}
    let over = c.u32(d + scene::STATE) == OVER + 1
        && c.u32(d + scene::MOVES + moves::STATE) == GONE
        && c.u32(d + scene::METEOR + meteor::STATE) == GONE
        && c.u32(d + scene::EYE_PARTS[0] + PART_FLAGS) & PART_ENDED != 0;
    if over {
        let targets = d + scene::TARGETS;
        c.unlink(targets);
        for k in 0..c.u32(targets + TARGET_COUNT) {
            let chr = targets + TARGET + TARGET_SIZE * k;
            c.unlink(chr);
            c.chr_end(chr);
        }
        c.item_remove(task);
        shadows(c, true);
        c.unlink(BLUR);
    }
    if (0x3c..OVER).contains(&c.u32(d + scene::STATE)) {
        let at = c.vec(LOOKED_AT);
        c.set_vec(d + scene::PLACE + node::VALUE, at);
    }
    adds(c, d + scene::FRAMES, 1);
    adds(c, d + scene::LEFT, -1);
}

/// What happens (1000c750): one state; whether the next one runs in the same frame.
fn scene_step(c: &mut Ctx, d: u32) -> bool {
    let f = FILE;
    let [root, _] = f.roots;
    let state = c.u32(d + scene::STATE);
    let waits = 0 < int(c, d + scene::LEFT);
    let next = |c: &mut Ctx, left: i32| {
        c.set_u32(d + scene::STATE, state + 1);
        c.set_u32(d + scene::LEFT, left as u32);
    };
    let goes = |c: &mut Ctx, state: u32| c.set_u32(d + scene::STATE, state);
    let [size, place] = [scene::SIZE, scene::PLACE].map(|at| d + at);
    let (colours, flashes) = (d + scene::COLOURS, d + scene::FLASH);
    let (matrix, light, light_matrix) = (d + scene::MATRIX, d + scene::LIGHT_PART, d + scene::LIGHT_MATRIX);
    let [eye, _] = scene::EYE_PARTS.map(|at| d + at);
    let [eye_matrix, _] = scene::EYE_MATRICES.map(|at| d + at);
    match state {
        0 => {
            let attacker = c.u32(f.attacker);
            c.tgts_init(d + scene::TARGETS, root, attacker, 0, 0);
            let handle = c.u32(ATTACKER + HANDLE);
            let p = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
            c.vec_init(d + scene::STANDS, Class::Vec, root, [p[0], p[1], p[2], 1.0]);
            c.ivec_init(d + scene::ANGLES, root, [0, 0x1_0000, 0]);
            scale_of(c, ATTACKER, d + scene::SCALE);
            c.std_mat_init(matrix, root, f.parts_mat, d + scene::STANDS, d + scene::ANGLES, d + scene::SCALE);
            c.chr_hold_by(ATTACKER, matrix);
            bone_mat_init(c, d + scene::HAND, handle, 0x46);
            flash_init(c, flashes);
            moves_begin(c, d + scene::MOVES, ATTACKER, matrix);
            goes(c, 10);
            sound(c, d + scene::SOUNDS[0], f.parts_place, 0, false);
        }
        10 => {
            let handle = c.u32(ATTACKER + HANDLE);
            bone_mat_init(c, d + scene::HEAD, handle, 0xc);
            for (n, side) in scene::EYES.into_iter().zip([-0.4, 0.4]) {
                point_on(c, d + n, root, d + scene::HEAD, [1.65, -0.14, side]);
            }
            c.vec_init(d + scene::EYE_SIZE, Class::Vec, root, [1.0, 1.0, 1.0, 0.05]);
            for k in 0..2 {
                let [at, matrix, part] = [scene::EYES[k], scene::EYE_MATRICES[k], scene::EYE_PARTS[k]];
                c.std_mat_init(d + matrix, root, f.parts_mat, d + at, f.parts_angles, d + scene::EYE_SIZE);
                c.part_in(d + part, d + matrix, 6);
            }
            goes(c, 0x14);
            return true;
        }
        0x14 => {
            next(c, 0x6e);
            return true;
        }
        0x15 if !waits => {
            c.vec_init(place, Class::Vec, root, [-15.0, 19.7, -57.0, 1.0]);
            c.vec_init(size, Class::Vec, root, [1.0, 1.0, 1.0, 6.0]);
            c.std_mat_init(light_matrix, root, matrix, place, f.parts_angles, size);
            c.part_in(light, light_matrix, 7);
            dark_init(c, colours);
            shakes(c, [1.0, 1.0, 4.0, 4.0], 15.0, Shakes::Less);
            goes(c, 0x28);
            return true;
        }
        0x28 => {
            next(c, 0x3c);
            return true;
        }
        0x29 => goes(c, 0x2a),
        0x2a if !waits => {
            c.set_vec(place + node::VALUE, [5.0, -30.0, -3.0, 1.0]);
            chest_opens(c, d + scene::CHEST, matrix, place);
            goes(c, 0x1e);
            return true;
        }
        0x1e => {
            next(c, 0xb1);
            return true;
        }
        0x1f if !waits => {
            c.set_vec(flashes + flash::NOW, [0.0; 4]);
            c.set_vec(flashes + flash::TO, [255.0; 4]);
            flash_goes(c, flashes, 0.2);
            next(c, 4);
        }
        0x20 if !waits => {
            if let Some(api) = c.h.api.as_deref_mut() {
                for slot in PAGODAS {
                    api.set_visible(slot, 2, 0);
                }
            }
            c.set_vec(flashes + flash::TO, [0.0; 4]);
            super::ego_events::flash_ends(c, flashes);
            flash_goes(c, flashes, f32::from_bits(0x3d88_8889));
            // Everything black at once.
            c.set_vec(colours + dark::FOG_TO, [0.0; 4]);
            set_xyz(c, colours + dark::MUL_TO, [0.0; 3]);
            let flags = c.u32(colours + dark::FLAGS) & !dark::EASED;
            c.set_u32(colours + dark::FLAGS, flags);
            c.set_f32(colours + dark::STEP, 1.0);
            c.set_f32(colours + dark::ALONG, 0.0);
            dark_ways(c, colours);
            size_is(c, size, f32::from_bits(0x3eb8_51ec));
            c.set_u32(light_matrix + mat::PARENT, f.parts_mat);
            c.set_u32(light_matrix + mat::PLACE_NODE, f.parts_place);
            part_again(c, light, light_matrix, 3);
            meteor_begins(c, d + scene::METEOR, d + scene::HAND, matrix);
            goes(c, 0x32);
            return true;
        }
        0x32 if 0xa9 < c.u32(CAMERA + shot::STATE) => {
            let flags = c.u32(light + PART_FLAGS) | PART_WAITS;
            c.set_u32(light + PART_FLAGS, flags);
            goes(c, 0x33);
        }
        0x33 if 0x199 < c.u32(CAMERA + shot::STATE) => {
            let flags = c.u32(light + PART_FLAGS) & !PART_WAITS;
            c.set_u32(light + PART_FLAGS, flags);
            goes(c, 0x3c);
            return true;
        }
        0x3c => {
            next(c, 0x7d);
            return true;
        }
        0x3d if int(c, d + scene::LEFT) < 0xb => goes(c, 0x3e),
        0x3e if !waits => {
            let middle = middle_of_targets(c);
            c.set_vec(place + node::VALUE, middle);
            size_is(c, size, f32::from_bits(0x3ce5_6041));
            c.set_u32(light_matrix + mat::PLACE_NODE, place);
            part_again(c, light, light_matrix, 8);
            c.textures_loaded(0x15, 0x19);
            background_goes(c, colours, Some([200.0, 200.0, 200.0, 128.0]), f32::from_bits(0x3ca3_d70a));
            for k in 0..target_count(c, d) {
                struck_begins(c, d + scene::STRUCK + struck::SIZE * k, target(d, k));
            }
            next(c, 0x5a);
        }
        0x3f if !waits => {
            background_goes(c, colours, None, 1.0);
            size_is(c, d + scene::EYE_SIZE, f32::from_bits(0x3d8f_5c29));
            c.set_u32(eye_matrix + mat::PLACE_NODE, place);
            times(c, d + scene::EYE_SIZE + W, f32::from_bits(0x3f38_51eb));
            part_again(c, eye, eye_matrix, 0xc);
            shapes_blend(c, Reblend::After);
            sound(c, d + scene::SOUNDS[1], f.parts_place, 3, false);
            for k in 0..target_count(c, d) {
                c.set_u32(d + scene::STRUCK + struck::SIZE * k + struck::STATE, 0x32);
            }
            next(c, 0x3e);
        }
        0x40 if !waits => {
            part_goes(c, eye);
            c.textures_loaded(0, 1);
            goes(c, 0x41);
        }
        0x41 => {
            c.set_f32(d + scene::EYE_SIZE + W, 0.05);
            c.part_in(eye, eye_matrix, 0);
            shapes_halved(c);
            for k in 0..target_count(c, d) {
                c.set_u32(d + scene::STRUCK + struck::SIZE * k + struck::STATE, OVER);
            }
            next(c, 0x5a);
        }
        0x42 if !waits => {
            goes(c, OVER);
            return true;
        }
        OVER => {
            c.set_vec(colours + dark::FOG_TO, [1.0; 4]);
            c.set_vec(colours + dark::MUL_TO, [1.0; 4]);
            dark_ends(c, colours, 0.05);
            goes(c, OVER + 1);
        }
        _ => {}
    }
    false
}

fn target_count(c: &Ctx, d: u32) -> u32 {
    c.u32(d + scene::TARGETS + TARGET_COUNT)
}

fn target(d: u32, k: u32) -> u32 {
    d + scene::TARGETS + TARGET + TARGET_SIZE * k
}

/// The flash goes from what it is to where it goes, once, `step` of the way a frame.
fn flash_goes(c: &mut Ctx, n: u32, step: f32) {
    let way = sub4(c.vec(n + flash::TO), c.vec(n + flash::NOW));
    c.set_vec(n + flash::WAY, way);
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, step);
    c.set_f32(n + flash::ALONG, 0.0);
}

/// An EgoRtPos2 (10008fe0): the point `at` of matrix `by`.
fn point_on(c: &mut Ctx, n: u32, root: u32, by: u32, at: [f32; 3]) {
    c.node_init(n, Class::RtPos2, root);
    set_xyz(c, n + 0x2c, at);
    c.set_f32(n + 0x38, 1.0);
    c.set_u32(n + 0x3c, by);
}

// The shapes' own changes: the textures loaded later are laid out another way.

#[derive(Clone, Copy, PartialEq)]
enum Reblend {
    /// 1000de80: the light's shapes, as it opens.
    Chest,
    /// 1000e050: those of what is left, each of their quads.
    After,
}

/// The group's shapes on `page`s, each one's start.
fn shapes_on(c: &Ctx, pages: &[u32]) -> Vec<u32> {
    let group = c.eg.group;
    let list = c.u32(group + 0x18);
    let mut on = Vec::new();
    for k in 0..u32::from(c.u16(group + 0xa)) {
        let shape = c.u32(list + 4 * k);
        if shape == 0 {
            continue;
        }
        for i in 0..(c.u16(shape + 6) as i16).max(0) as u32 {
            let at = shape.wrapping_add_signed(i32::from(c.u16(shape + 0x10 + 8 * i) as i16));
            if pages.contains(&(c.u32(at + 0x10) & 0x3fff)) {
                on.push(at);
            }
        }
    }
    on
}

fn shapes_blend(c: &mut Ctx, how: Reblend) {
    let (page, to) = if how == Reblend::Chest { (0x3580, 0x44) } else { (0x3700, 0x42) };
    for at in shapes_on(c, &[page]) {
        let quads = if how == Reblend::Chest { 1 } else { (c.u16(at + 2) as i16).max(0) as u32 };
        let first = at.wrapping_add(c.u32(at + 4)) + 4;
        for k in 0..quads {
            if c.u8(first + 8 * k) == 0x48 {
                c.set_u8(first + 8 * k, to);
            }
        }
    }
}

/// 1000df10: the last textures are twice as high: the corners' heights halved, the second one's in the lower half.
fn shapes_halved(c: &mut Ctx) {
    for at in shapes_on(c, &[0x34c0, 0x3cc0]) {
        let lower = c.u32(at + 0x10) & 0x3fff == 0x3cc0;
        let (first, each) = if c.u8(at) & 8 == 0 { (0x2a, 0x10) } else { (0x32, 0x18) };
        for k in 0..(c.u16(at + 2) as i16).max(0) as u32 {
            let v = at + first + each * k;
            let (y, high) = (c.u16(v) as i16 >> 1, c.u16(v + 4) as i16 >> 1);
            c.set_u16(v + 4, high as u16);
            c.set_u16(v, if lower { y.wrapping_add(0x800) } else { y } as u16);
        }
    }
}

// The light in its chest.

/// 1000a870: the light at `place` in the attacker's matrix.
fn chest_opens(c: &mut Ctx, d: u32, matrix: u32, place: u32) {
    let f = FILE;
    let ([size, _], [here, _], [part, _]) = (chest::SIZES, chest::MATRICES, chest::PARTS);
    c.task_add(d, LIGHT_JOB, d);
    c.vec_init(d + size, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 10.5]);
    c.std_mat_init(d + here, f.roots[0], matrix, place, f.parts_angles, d + size);
    c.part_in(d + part, d + here, 5);
    shapes_blend(c, Reblend::Chest);
    blur_sizes(c, [0.95; 2]);
    blurs(c, [0.0, 40.0], f32::from_bits(0x3d08_8889));
    c.set_u32(BLUR + blur::ABOUT, f.parts_place);
    c.set_u32(BLUR + blur::MATRIX, d + here);
    c.set_u32(d + chest::STATE, 0);
}

/// Its job (1000a6c0): it is there, then shrinks and bursts.
fn light_step(c: &mut Ctx, task: u32, d: u32) {
    let f = FILE;
    let state = c.u32(d + chest::STATE);
    let ([size, after], [here, there], [part, burst]) = (chest::SIZES, chest::MATRICES, chest::PARTS);
    match state {
        0 => {
            c.set_u32(d + chest::LEFT, 0xb0);
            c.set_u32(d + chest::STATE, 1);
        }
        1 if int(c, d + chest::LEFT) < 1 => c.set_u32(d + chest::STATE, 2),
        2 if times(c, d + size + W, 0.5) <= 1.0 => c.set_u32(d + chest::STATE, 10),
        10 => {
            c.textures_loaded(0xb, 0x14);
            let [matrix, place] = [mat::PARENT, mat::PLACE_NODE].map(|at| c.u32(d + here + at));
            c.vec_init(d + after, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 15.75]);
            c.std_mat_init(d + there, f.roots[0], matrix, place, f.parts_angles, d + after);
            c.part_in(d + burst, d + there, 4);
            c.set_u32(d + chest::STATE, 12);
        }
        12 | OVER => {
            c.set_u32(d + chest::STATE, OVER);
            let ended = [part, burst].iter().all(|p| c.u32(d + p + PART_FLAGS) & PART_ENDED != 0);
            if ended {
                c.item_remove(task);
                c.set_u32(d + chest::STATE, GONE);
            }
        }
        _ => {}
    }
}

// The targets.

/// 1000ac20.
fn struck_begins(c: &mut Ctx, d: u32, chr: u32) {
    c.task_add(d, STRUCK_JOB, d);
    plays(c, chr, 0x40);
    c.set_u32(d + struck::BODY, chr);
    c.set_u32(d + struck::STATE, 0);
}

/// A struck target's job (1000aac0): its motions, twice over, and the hit.
fn struck_step(c: &mut Ctx, task: u32, d: u32) {
    let chr = c.u32(d + struck::BODY);
    let slot = c.u32(chr + SLOT) as u8;
    let state = c.u32(d + struck::STATE);
    let next = |c: &mut Ctx| c.set_u32(d + struck::STATE, state + 1);
    match state {
        0 | 0x33 if motion_over(c, chr) => {
            plays(c, chr, 0x18);
            next(c);
        }
        1 | 0x34 if motion_over(c, chr) => {
            plays(c, chr, 0x19);
            next(c);
        }
        0x32 => {
            plays(c, chr, 0x40);
            next(c);
        }
        OVER | 10001 => {
            if state == OVER {
                let attacker = c.u32(FILE.attacker) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, i32::from(slot), 2);
                    api.damage_motion(slot, 0xf, 1);
                }
                next(c);
            }
            if motion_over(c, chr) {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(slot, 0);
                    api.end_motion(slot, 5);
                }
                c.item_remove(task);
                c.set_u32(d + struck::STATE, GONE);
            }
        }
        _ => {}
    }
}

// What the attacker does.

/// 1000b130.
fn moves_begin(c: &mut Ctx, d: u32, chr: u32, matrix: u32) {
    c.task_add(d + moves::TASK, MOVES_JOB, d);
    c.set_u32(d + moves::MATRIX, matrix);
    c.set_u32(d + moves::TURN, 0);
    c.set_u32(d + moves::BODY, chr);
    c.set_u32(d + moves::STATE, 0);
}

/// The attacker's job (1000ac90): it is gone, comes at the meteor turning over, catches it, hurls it, and is back in its place.
fn moves_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let state = c.u32(d + moves::STATE);
    let (chr, matrix) = (c.u32(d + moves::BODY), c.u32(d + moves::MATRIX));
    let place = c.u32(matrix + mat::PLACE_NODE) + node::VALUE;
    let angle = c.u32(matrix + mat::ANGLE_NODE) + node::VALUE + 4;
    let waits = 0 < int(c, d + moves::LEFT);
    let next = |c: &mut Ctx| c.set_u32(d + moves::STATE, state + 1);
    let goes = |c: &mut Ctx, state: u32| {
        c.set_u32(d + moves::STATE, state);
        true
    };
    match state {
        0 => {
            let home = c.vec(place);
            c.set_vec(d + moves::HOME, home);
            c.set_u32(d + moves::LEFT, 0x1e);
            next(c);
            return true;
        }
        1 if !waits => {
            plays(c, chr, 0xe2);
            next(c);
        }
        2 if motion_over(c, chr) => return goes(c, 0x1e),
        0x1e => {
            plays(c, chr, 0xe3);
            c.set_u32(d + moves::LEFT, 0x82);
            next(c);
        }
        0x1f if !waits => {
            plays(c, chr, 0xe4);
            next(c);
        }
        0x20 if motion_over(c, chr) => {
            shown(c, chr, false);
            return goes(c, 10);
        }
        10 => {
            c.set_u32(d + moves::LEFT, 0x4b);
            next(c);
            return true;
        }
        0xb if !waits => {
            adds_f(c, place + 4, 42.5);
            shown(c, chr, true);
            plays(c, chr, 0xe5);
            c.set_u32(d + moves::TURN, 0x1_0000);
            c.set_u32(d + moves::TURNS, -0xe00i32 as u32);
            let from = c.u32(angle);
            c.set_u32(d + moves::ANGLE, from);
            c.set_f32(d + moves::FORWARD, 2000.0);
            c.set_f32(d + moves::DOWN, 1000.0);
            c.set_u32(d + moves::LEFT, 0x28);
            next(c);
        }
        0xc if !waits => {
            let turns = int(c, d + moves::TURNS);
            let turn = adds(c, d + moves::TURN, turns);
            c.set_u32(d + moves::TURNS, (turns as f32 * 0.95) as i32 as u32);
            let by = [0.0, c.f32(d + moves::DOWN), c.f32(d + moves::FORWARD), 0.0];
            let by = apply4(&c.mat(matrix + mat::WORLD), by);
            let at = add4(c.vec(place), by);
            c.set_vec(place, at);
            times(c, d + moves::FORWARD, 0.7);
            times(c, d + moves::DOWN, 0.7);
            if turn <= 0 {
                c.set_u32(d + moves::TURNS, 0x28);
                c.set_u32(d + moves::LEFT, 0x28);
                c.set_u32(d + moves::TURN, 0);
                let from = c.u32(d + moves::ANGLE);
                c.set_u32(angle, from);
                next(c);
            }
        }
        0xd => {
            let by = 0x3_0000 / int(c, d + moves::TURNS);
            let turn = adds(c, d + moves::TURN, by);
            let from = int(c, d + moves::ANGLE);
            c.set_u32(angle, from.wrapping_add(turn) as u32);
            if !waits {
                next(c);
            }
        }
        0xe if motion_over(c, chr) => {
            shown(c, chr, false);
            return goes(c, OVER);
        }
        OVER => {
            let home = c.vec(d + moves::HOME);
            c.set_vec(place, home);
            c.set_u32(d + moves::LEFT, 0x104);
            next(c);
        }
        10001 if !waits => {
            plays(c, chr, 0xe6);
            next(c);
        }
        10002 if motion_over(c, chr) => {
            c.chr_let_go(chr);
            let slot = c.u32(chr + SLOT) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            c.item_remove(task);
            c.set_u32(d + moves::STATE, GONE);
        }
        _ => {}
    }
    false
}

// The meteor.

/// 1000c320: the meteor far above and behind, not seen yet.
fn meteor_begins(c: &mut Ctx, d: u32, hand: u32, matrix: u32) {
    let root = FILE.roots[0];
    let [body, angles, spin, size, carried] =
        [meteor::BODY, meteor::ANGLES, meteor::SPIN, meteor::SIZE, meteor::MATRIX].map(|at| d + at);
    c.task_add(d + meteor::TASK, METEOR_JOB, d);
    let handle = c.h.api.as_deref_mut().map_or(0, |a| a.effect_body(METEOR_MODEL));
    c.node_init(body, Class::Chr, root);
    c.set_u32(body + HANDLE, handle);
    c.set_u16(body + super::ego_walk::FLAGS, 0x81);
    c.chr_fade(body, 0.0, 0);
    let a = c.ints(c.u32(matrix + mat::ANGLE_NODE) + node::VALUE);
    c.ivec_init(angles, root, [a[0].wrapping_sub(0x2000), a[1].wrapping_add(0x4000), a[2]]);
    c.ivec_init(spin, angles, [0, 0, -0x800i32 as u32]);
    let class = c.descriptor(Class::AddIVec);
    c.set_u32(spin + node::CLASS, class);
    c.vec_init(size, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3b83_126f)]);
    carry_init(c, carried, angles, size, body);
    c.set_u8(carried + mat::ORDER, 4);
    let world = c.mat(matrix + mat::WORLD);
    let to = apply4(&world, [0.0, -75_000.0, -25_000.0, 1.0]);
    let from = apply4(&world, [0.0, -600_000.0, -450_000.0, 1.0]);
    // (The way between the two is kept as well; nothing reads it.)
    c.set_vec(d + meteor::WAY, to);
    c.set_vec(d + meteor::FROM, from);
    c.set_vec(carried + carry::PLACE, from);
    c.set_vec(METEOR_AT, from);
    c.chr_hold_by(body, carried);
    c.set_u32(d + meteor::HAND, hand);
    c.set_u32(d + meteor::STATE, 0);
}

/// It goes over to another matrix, its size `size` in that one.
fn meteor_goes_with(c: &mut Ctx, d: u32, to: u32, size: f32) {
    let n = d + meteor::MATRIX;
    c.set_u32(n + carry::TO, to);
    c.set_u8(n + carry::GOES, 1);
    c.set_f32(n + carry::NEXT_SIZE, size);
}

/// The meteor's job (1000b530): it comes near and grows, is caught in the attacker's hand, hurled at the targets, and breaks.
fn meteor_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let root = f.roots[0];
    let state = c.u32(d + meteor::STATE);
    let left = int(c, d + meteor::LEFT);
    let next = |c: &mut Ctx| c.set_u32(d + meteor::STATE, state + 1);
    let goes = |c: &mut Ctx, state: u32| {
        c.set_u32(d + meteor::STATE, state);
        true
    };
    let n = d + meteor::MATRIX;
    let place = n + carry::PLACE;
    let (middle, burst, glow) = (d + meteor::MIDDLE, d + meteor::THROW_PART, d + meteor::GLOW_PART);
    let [size, fire_size] = [meteor::SIZE, meteor::FIRE_SIZE].map(|at| d + at + W);
    let along_the_way = |c: &mut Ctx, along: f32, from: bool| {
        // (On its way in, the way is from there to here; when hurled it is the way itself.)
        let (start, way) = (c.vec(d + meteor::FROM), c.vec(d + meteor::WAY));
        let way = if from { sub4(way, start) } else { way };
        let v = way.map(|v| v * along);
        let v = if from { [v[0], v[1], v[2], 0.0] } else { v };
        c.set_vec(place, add4(start, v));
    };
    match state {
        0 => {
            c.set_u32(d + meteor::LEFT, 0x43);
            next(c);
            return true;
        }
        1 if left < 1 => {
            point_on(c, middle, root, n, [0.0; 3]);
            let a = c.ints(d + meteor::ANGLES + node::VALUE);
            c.ivec_init(d + meteor::FIRE_ANGLES, root, [a[0], a[1].wrapping_add(0x4000), a[2]]);
            let about = d + meteor::FIRE_ABOUT;
            c.std_mat_init(about, root, f.parts_mat, middle, d + meteor::FIRE_ANGLES, f.parts_scale);
            let order = c.u8(n + mat::ORDER);
            c.set_u8(about + mat::ORDER, order);
            c.vec_init(d + meteor::GLOW_SIZE, Class::Vec, root, [1.0, 1.0, 1.0, 0.1]);
            let matrix = d + meteor::GLOW_MATRIX;
            c.std_mat_init(matrix, root, f.parts_mat, middle, f.parts_angles, d + meteor::GLOW_SIZE);
            c.part_in(glow, matrix, 2);
            sound(c, d + meteor::SOUND, middle, 1, true);
            c.set_u32(d + meteor::LEFT, 0x1e);
            next(c);
        }
        2 if left < 1 => return goes(c, 0x14),
        0x14 => {
            c.vec_init(d + meteor::FIRE_PLACE, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
            c.vec_init(d + meteor::FIRE_SIZE, Class::Vec, root, [1.0, 1.0, 1.0, 0.5]);
            let (matrix, about) = (d + meteor::FIRE_MATRIX, d + meteor::FIRE_ABOUT);
            let place = d + meteor::FIRE_PLACE;
            c.std_mat_init(matrix, root, about, place, f.parts_angles, d + meteor::FIRE_SIZE);
            let order = c.u8(about + mat::ORDER);
            c.set_u8(matrix + mat::ORDER, order);
            c.part_in(d + meteor::FIRE_PART, matrix, 1);
            c.chr_fade(d + meteor::BODY, 1.0, 10);
            for (kept, at) in meteor::SIZES.into_iter().zip([size, fire_size]) {
                let whole = c.f32(at);
                c.set_f32(d + kept, whole);
                c.set_f32(at, 0.0);
            }
            for at in [
                meteor::ALONG,
                meteor::FAST,
                meteor::FASTER,
                meteor::GROWN,
                meteor::GROWS,
                meteor::GROWS_MORE,
            ] {
                c.set_f32(d + at, 0.0);
            }
            next(c);
            return true;
        }
        0x15 => {
            let faster = adds_f(c, d + meteor::FASTER, f32::from_bits(0x3727_c5ac));
            let fast = adds_f(c, d + meteor::FAST, faster);
            let along = adds_f(c, d + meteor::ALONG, fast);
            along_the_way(c, along, true);
            let at = c.vec(place);
            c.set_vec(METEOR_AT, at);
            let more = adds_f(c, d + meteor::GROWS_MORE, f32::from_bits(0x3827_c5ac));
            let grows = adds_f(c, d + meteor::GROWS, more);
            if 1.0 <= adds_f(c, d + meteor::GROWN, grows) {
                c.set_f32(d + meteor::GROWN, 1.0);
                next(c);
            }
            let grown = c.f32(d + meteor::GROWN);
            for (kept, at) in meteor::SIZES.into_iter().zip([size, fire_size]) {
                let whole = c.f32(d + kept);
                c.set_f32(at, whole * grown);
            }
        }
        0x16 => {
            let fast = c.f32(d + meteor::FAST);
            let along = adds_f(c, d + meteor::ALONG, fast);
            along_the_way(c, along, true);
            let at = c.vec(place);
            c.set_vec(METEOR_AT, at);
            if 1.0 <= along {
                part_fades_in(c, d + meteor::FIRE_PART, [1.0, 1.0, 1.0, 0.0], 10);
                let there = c.vec(d + meteor::WAY);
                c.set_vec(place, there);
                return goes(c, 0x32);
            }
        }
        // It is caught: from now on it goes with the hand.
        0x32 => {
            let hand = c.u32(d + meteor::HAND);
            meteor_goes_with(c, d, hand, 0.25);
            let before = apply4(&c.mat(d + meteor::FIRE_MATRIX + mat::WORLD), [0.0, 0.0, -100.0, 0.0]);
            let at = add4(c.vec(middle + node::VALUE), before);
            c.vec_init(d + meteor::THROW_PLACE, Class::Vec, root, at);
            c.vec_init(d + meteor::THROW_SIZE, Class::Vec, root, [1.0, 1.0, 1.0, 0.1]);
            let [matrix, place, angles, size] =
                [meteor::THROW_MATRIX, meteor::THROW_PLACE, meteor::FIRE_ANGLES, meteor::THROW_SIZE]
                    .map(|at| d + at);
            c.std_mat_init(matrix, root, f.parts_mat, place, angles, size);
            c.part_in(burst, matrix, 10);
            shakes(c, [3.0, 5.0, 3.0, 5.0], 15.0, Shakes::Alike);
            c.set_u32(d + meteor::LEFT, 0x1e);
            next(c);
            return true;
        }
        0x33 | 0x34 => {
            if state == 0x33 && left < 0xb {
                part_goes(c, d + meteor::FIRE_PART);
                size_is(c, d + meteor::GLOW_SIZE, 0.1);
                part_again(c, glow, d + meteor::GLOW_MATRIX, 0xb);
                next(c);
            }
            let spin = d + meteor::SPIN + node::VALUE + 8;
            let slower = (int(c, spin) as f32 * f32::from_bits(0x3f6e_147b)) as i32;
            c.set_u32(spin, slower as u32);
            if -0x20 <= slower {
                c.set_u32(spin, 0);
                adds(c, d + meteor::STATE, 1);
            }
        }
        0x35 if left < 1 => return goes(c, 0x1e),
        0x1e => {
            c.set_u32(d + meteor::LEFT, 0x1f);
            next(c);
            return true;
        }
        0x1f if left < 0xb => {
            part_fades_in(c, glow, [1.0, 1.0, 1.0, 0.0], 10);
            next(c);
        }
        0x20 if left < 1 => {
            part_goes(c, glow);
            return goes(c, 10);
        }
        // It is hurled away.
        10 => {
            meteor_goes_with(c, d, f.parts_mat, 1.0);
            let frame = c.u8(f.frame);
            c.run_node(n, frame);
            let at = c.vec(middle + node::VALUE);
            c.set_vec(d + meteor::THROW_PLACE + node::VALUE, at);
            size_is(c, d + meteor::THROW_SIZE, 0.1);
            set_angles(c, d + meteor::FIRE_ANGLES, [0x3000, 0x1000, 0]);
            let matrix = d + meteor::THROW_MATRIX;
            c.set_u8(matrix + mat::ORDER, 1);
            part_again(c, burst, matrix, 9);
            let from = c.vec(place);
            c.set_vec(d + meteor::FROM, from);
            let way = sub4(middle_of_targets(c), from);
            c.set_vec(d + meteor::WAY, way);
            c.set_f32(d + meteor::ALONG, 0.0);
            next(c);
        }
        0xb => {
            let along = adds_f(c, d + meteor::ALONG, 0.1);
            along_the_way(c, along, false);
            c.set_f32(place + 0xc, 1.0);
            if 0.9 <= along {
                along_the_way(c, 1.0, false);
                c.set_f32(place + 0xc, 1.0);
                return goes(c, 0x3c);
            }
        }
        0x3c => {
            part_goes(c, burst);
            meteor_breaks(c, d);
            shakes(c, [2.0, 3.0, 6.0, 8.0], 20.0, Shakes::Less);
            next(c);
            return true;
        }
        0x3d => {
            let all = (0..PIECES)
                .fold(GONE, |all, k| all & c.u32(d + meteor::PIECES + piece::SIZE * k + piece::STATE));
            if all != 0 {
                return goes(c, OVER);
            }
        }
        OVER => {
            for at in
                [meteor::GLOW_MATRIX, meteor::FIRE_MATRIX, meteor::FIRE_ABOUT, meteor::MIDDLE, meteor::MATRIX]
            {
                c.unlink(d + at);
            }
            let body = d + meteor::BODY;
            let handle = c.u32(body + HANDLE);
            for k in 0..PIECES {
                part_strength(c, handle, k, 1.0);
            }
            c.unlink(body);
            c.chr_end(body);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.free_effect_body(handle);
            }
            c.item_remove(task);
            c.set_u32(d + meteor::STATE, GONE);
        }
        _ => {}
    }
    false
}

/// 0x54: how much of the meteor's `k`-th piece is seen.
fn part_strength(c: &mut Ctx, handle: u32, k: u32, alpha: f32) {
    let part = c.u32(PIECE_PARTS + 4 * k) as i32;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_part_alpha(handle, part, alpha);
    }
}

/// Its pieces let go (1000b3a0), each away from its middle and a little up.
fn meteor_breaks(c: &mut Ctx, d: u32) {
    let handle = c.u32(d + meteor::BODY + HANDLE);
    let Some(stands) = c.h.api.as_deref().and_then(|a| a.chr_root(handle)) else {
        return c.gap("0x348: the meteor's matrix before its first batch");
    };
    // (Its rows are its turn by its size, 1 / 250; by that size's square they are the turn over it, whose
    // turned round is the way back.)
    let rows = std::array::from_fn(|k| if k < 12 { stands[k] * 62_500.0 } else { stands[k] });
    c.set_mat(d + meteor::INTO, &rigid_inverse(&rows));
    let middle = c.vec(d + meteor::MATRIX + carry::PLACE);
    for k in 0..PIECES {
        let p = d + meteor::PIECES + piece::SIZE * k;
        c.task_add(p, PIECE_JOB, p);
        let element = c.u32(PIECE_ELEMENTS + 4 * k);
        match c.h.api.as_deref().and_then(|a| a.element_base(handle, element)) {
            Some(own) => c.set_mat(p + piece::WORLD, &mul(&stands, &own)),
            None => c.gap("0x3b0: the matrix of a piece of the meteor"),
        }
        let way = vu0_normalize(sub4(c.vec(p + piece::WORLD + 0x30), middle)).map(|v| v * 5.0);
        c.set_vec(p + piece::WAY, [way[0], way[1] - 2.0, way[2], 0.0]);
        c.set_ints(p + piece::ANGLES, [0; 4].map(|v: u32| v));
        for i in 0..3 {
            let by = (random(c) & 0x7ff) as i32 - 0x400;
            c.set_u32(p + piece::TURNS + 4 * i, by as u32);
        }
        c.set_u32(p + piece::INTO, d + meteor::INTO);
        c.set_f32(p + piece::SPEED, 1.0);
        c.set_u32(p + piece::WHICH, k);
        c.set_u32(p + piece::BODY, d + meteor::BODY);
        c.set_u32(p + piece::STATE, 0);
    }
}

/// A piece's job (1000b190): it flies, turning and falling, and goes away.
fn piece_flies(c: &mut Ctx, task: u32, p: u32) {
    let which = c.u32(p + piece::WHICH);
    let handle = c.u32(c.u32(p + piece::BODY) + HANDLE);
    if c.u32(p + piece::STATE) == 0 {
        let left = random(c) as i32 % 0x14 + 0x28;
        c.set_u32(p + piece::STATE, 1);
        c.set_u32(p + piece::LEFT, left as u32);
    }
    match c.u32(p + piece::STATE) {
        1 if int(c, p + piece::LEFT) < 1 => {
            c.set_u32(p + piece::STATE, 2);
            c.set_f32(p + piece::ALPHA, 1.0);
        }
        2 => {
            if adds_f(c, p + piece::ALPHA, -0.05) <= 0.0 {
                c.set_f32(p + piece::ALPHA, 0.0);
                c.set_u32(p + piece::STATE, OVER);
            }
            let alpha = c.f32(p + piece::ALPHA);
            part_strength(c, handle, which, alpha);
        }
        OVER => {
            c.item_remove(task);
            c.set_u32(p + piece::STATE, GONE);
        }
        _ => {}
    }
    adds_f(c, p + piece::WAY + 4, 0.2);
    let speed = c.f32(p + piece::SPEED);
    let way = c.vec(p + piece::WAY).map(|v| v * speed);
    let at = add4(c.vec(p + piece::WORLD + 0x30), way);
    c.set_vec(p + piece::WORLD + 0x30, at);
    let angles = [0, 4, 8].map(|k| {
        let by = (int(c, p + piece::TURNS + k) as f32 * speed) as i32;
        adds(c, p + piece::ANGLES + k, by) as u32
    });
    if 0.3 <= speed {
        c.set_f32(p + piece::SPEED, speed * 0.95);
    }
    let Some(turned) = turn(1, angles) else { return c.gap("an order of turns") };
    let world = mul(&c.mat(p + piece::WORLD), &turned);
    let driven = mul(&c.mat(c.u32(p + piece::INTO)), &world);
    c.set_mat(p + piece::DRIVEN, &driven);
    let element = c.u32(PIECE_ELEMENTS + 4 * which);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.drive_element(handle, element, &driven);
    }
}

// The camera.

/// Where it stands about the attacker and how it is turned, and how far before that the eye is.
fn stands(c: &mut Ctx, d: u32, place: [f32; 3], angles: [i32; 3], eye: [f32; 3]) {
    set_xyz(c, d + shot::PLACE + node::VALUE, place);
    set_angles(c, d + shot::ANGLES, angles);
    set_xyz(c, d + shot::EYE + 0x2c, eye);
}

fn looks_at(c: &mut Ctx, d: u32, at: [f32; 3]) {
    set_xyz(c, d + shot::FOCUS + 0x2c, at);
}

/// It looks at the meteor from a little beside it.
fn looks_at_the_meteor(c: &mut Ctx, d: u32) {
    let by = apply4(&c.mat(d + shot::MATRIX + mat::WORLD), [0.0, 100.0, -20.0, 0.0]);
    let at = add4(c.vec(METEOR_AT), by);
    c.set_vec(d + shot::FOCUS + 0x2c, at);
}

/// The nodes the camera hangs on.
fn camera_begins(c: &mut Ctx, d: u32) {
    let (f, root) = (FILE, CAMERA_ROOT);
    let handle = c.u32(ATTACKER + HANDLE);
    let p = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    let [here, faces, attacker, place, angles, matrix, focus, eye, camera] = [
        shot::STANDS,
        shot::FACES,
        shot::ATTACKER,
        shot::PLACE,
        shot::ANGLES,
        shot::MATRIX,
        shot::FOCUS,
        shot::EYE,
        shot::CAMERA,
    ]
    .map(|at| d + at);
    c.vec_init(here, Class::Vec, root, [p[0], p[1], p[2], 1.0]);
    c.ivec_init(faces, root, [0, 0x1_0000, 0]);
    c.std_mat_init(attacker, root, f.parts_mat, here, faces, f.parts_scale);
    c.vec_init(place, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
    c.ivec_init(angles, root, [0; 3]);
    c.std_mat_init(matrix, root, attacker, place, angles, f.parts_scale);
    c.set_u8(matrix + mat::ORDER, 4);
    point_on(c, focus, root, attacker, [0.0; 3]);
    point_on(c, eye, root, matrix, [0.0; 3]);
    cam::init_beside(c, camera, root, 600.0);
    c.set_u8(camera + cam::EYE_MODE, 0);
    c.set_u8(camera + cam::FOCUS_MODE, 0);
    c.set_f32(camera + cam::EYE_EASE, 0.0);
    c.set_f32(camera + cam::FOCUS_EASE, 0.0);
    c.set_u32(camera + cam::FOCUS_NODE, focus);
    c.set_u32(camera + cam::EYE_NODE, eye);
}

/// It leans over, at once.
fn camera_rolls(c: &mut Ctx, d: u32, roll: f32, turn: u16) {
    let n = d + shot::CAMERA;
    c.set_f32(n + cam::ROLL_FROM, roll);
    c.set_f32(n + cam::ROLL, roll);
    c.set_u16(n + cam::TURNS + 4, turn);
    c.set_f32(n + cam::LEFT + 8, 0.0);
}

/// The light before the lens, where the eye will be.
fn lens_light(c: &mut Ctx, d: u32) {
    let (f, root) = (FILE, CAMERA_ROOT);
    let [place, size, matrix, part, eye] =
        [shot::LENS_PLACE, shot::LENS_SIZE, shot::LENS_MATRIX, shot::LENS_PART, shot::EYE].map(|at| d + at);
    let frame = c.u8(f.frame).wrapping_add(1);
    c.run_node(eye, frame);
    let at = c.vec(eye + node::VALUE);
    c.vec_init(place, Class::Vec, root, at);
    c.vec_init(size, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3e8f_5c29)]);
    c.std_mat_init(matrix, root, f.parts_mat, place, f.parts_angles, size);
    c.part_in(part, matrix, 3);
}

/// The camera's job (100091d0): one state; whether the next one runs in the same frame.
fn camera_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let state = c.u32(d + shot::STATE);
    let waits = 0 < int(c, d + shot::LEFT);
    let next = |c: &mut Ctx| c.set_u32(d + shot::STATE, state + 1);
    let goes = |c: &mut Ctx, state: u32| {
        c.set_u32(d + shot::STATE, state);
        true
    };
    let [a, b, k] = [shot::A, shot::B, shot::C].map(|at| d + at);
    let left = |c: &mut Ctx, frames: u32| c.set_u32(d + shot::LEFT, frames);
    let eye = d + shot::EYE + 0x34;
    let angles = d + shot::ANGLES + node::VALUE;
    let place = d + shot::PLACE + node::VALUE;
    let camera = d + shot::CAMERA;
    // (How far up and round it turns at most.)
    let turns = |c: &mut Ctx, up: i32, round: i32| {
        if 0x2dff < adds(c, angles, up) {
            c.set_u32(angles, 0x2e00);
        }
        if adds(c, angles + 4, round) < 0x601 {
            c.set_u32(angles + 4, 0x600);
        }
    };
    match state {
        0 => {
            shadows(c, false);
            camera_begins(c, d);
            return goes(c, 100);
        }
        100 => {
            stands(c, d, [-0.0, -25.0, -12.0], [0x3400, -0x1000, 0], [0.0, 0.0, -40.0]);
            looks_at(c, d, [-0.0, -25.0, -12.0]);
            c.set_f32(a, -40.0);
            c.set_f32(b, -30.0);
            c.set_f32(k, 2048.0);
            c.set_u32(BLUR + blur::ABOUT, d + shot::FOCUS);
            blur_sizes(c, [0.8, 0.9]);
            blurs(c, [0.0, 70.0], 0.1);
            left(c, 0x1d);
            next(c);
            return true;
        }
        0x65 => {
            let at = c.f32(a) + c.f32(b);
            c.set_f32(eye, at);
            let round = ((2048.0 - c.f32(k)) - 4096.0) as i32;
            c.set_u32(angles + 4, round as u32);
            times(c, b, 0.9);
            times(c, k, 0.9);
            if !waits {
                return goes(c, 0x96);
            }
        }
        // Its chest, from below.
        0x96 => {
            blurs(c, [0.0; 2], 1.0);
            stands(c, d, [-15.0, 25.7, -57.0], [-0x400, -0x3000, 0], [0.0, 0.0, -124.0]);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.switch_focus(true);
                api.set_focus(0, 0x5000);
                api.set_focus(1, 0x1_d000);
            }
            camera_rolls(c, d, f32::from_bits(0x3e16_cbe4), 0x600);
            left(c, 0x8c);
            next(c);
            return true;
        }
        0x97 => {
            adds(c, angles + 4, 0x10);
            if !waits {
                return goes(c, 0xa0);
            }
        }
        // Before its chest, then away from it.
        0xa0 => {
            camera_rolls(c, d, 0.0, 0);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.switch_focus(false);
            }
            c.set_f32(a, -20.0);
            stands(c, d, [5.0, -30.0, -3.0], [-0x400, 0, 0], [0.0, 0.0, -20.0]);
            looks_at(c, d, [5.0, -30.0, -3.0]);
            c.set_f32(b, -80.0);
            left(c, 0xb4);
            next(c);
            return true;
        }
        0xa1 => {
            adds(c, angles + 4, -8);
            let at = (-80.0 - c.f32(b)) + c.f32(a);
            c.set_f32(eye, at);
            times(c, b, 0.97);
            if !waits {
                left(c, 0x46);
                c.set_f32(a, at);
                c.set_f32(b, 250.0);
                next(c);
            }
        }
        0xa2 => {
            adds(c, angles + 4, -0x40);
            let still = times(c, b, 0.95);
            let at = c.f32(a) - (250.0 - still);
            c.set_f32(eye, at);
            if !waits {
                return goes(c, 0xaa);
            }
        }
        // In space, the meteor.
        0xaa => {
            cam::distance_goes(c, camera, 300.0, 0.0);
            blur_sizes(c, [1.0; 2]);
            blurs(c, [60.0, 0.0], 1.0);
            let at = c.vec(METEOR_AT);
            c.set_vec(place, at);
            set_angles(c, d + shot::ANGLES, [-0x2400, 0, 0]);
            set_xyz(c, d + shot::EYE + 0x2c, [50.0, -50.0, 500.0]);
            lens_light(c, d);
            left(c, 0x32);
            next(c);
            return true;
        }
        0xab => {
            if !waits {
                shakes(c, [4.0; 4], 35.0, Shakes::More);
                left(c, 0x46);
                next(c);
            }
            looks_at_the_meteor(c, d);
        }
        0xac | 0xad => {
            if state == 0xac && int(c, d + shot::LEFT) < 0x29 {
                shakes(c, [4.0; 4], 30.0, Shakes::Less);
                next(c);
            }
            looks_at_the_meteor(c, d);
            if !waits {
                return goes(c, 0x19a);
            }
        }
        // Behind the attacker, high up, as it comes.
        0x19a => {
            cam::distance_goes(c, camera, 380.0, 0.0);
            c.set_f32(a, -50.0);
            stands(c, d, [0.0, -250.0, 0.0], [0x1000, 0x1000, 0], [0.0, 0.0, -50.0]);
            looks_at(c, d, [0.0, -250.0, 0.0]);
            c.set_f32(b, -3.0);
            left(c, 0x28);
            sound(c, d + shot::SOUND, f.parts_place, 2, false);
            next(c);
            return true;
        }
        0x19b | 0x19c => {
            if state == 0x19b && int(c, d + shot::LEFT) < 0x28 {
                part_goes(c, d + shot::LENS_PART);
                c.set_u32(d + shot::STATE, 0x19c);
            }
            let by = c.f32(b);
            let at = adds_f(c, a, by);
            times(c, b, 0.98);
            c.set_f32(eye, at);
            if !waits {
                cam::distance_goes(c, camera, 600.0, 0.95);
                adds(c, d + shot::STATE, 1);
                c.set_u32(d + shot::TURNS, 0);
                c.set_u32(d + shot::TURNS_ABOUT, 0);
                left(c, 0x28);
            }
        }
        0x19d => {
            let by = c.f32(b);
            let at = adds_f(c, a, by);
            times(c, b, 0.98);
            c.set_f32(eye, at);
            let up = adds(c, d + shot::TURNS, 0x10);
            let round = adds(c, d + shot::TURNS_ABOUT, 4);
            turns(c, up, -round);
            if !waits {
                c.set_f32(b, 250.0);
                c.set_f32(k, -250.0);
                left(c, 0x1e);
                next(c);
            }
        }
        0x19e => {
            turns(c, 0x100, -0x40);
            let still = times(c, k, 0.9);
            let at = c.f32(a) - (c.f32(b) + still);
            c.set_f32(eye, at);
            if !waits {
                return goes(c, 500);
            }
        }
        // Down with it to the targets.
        500 => {
            let by = apply4(&c.mat(d + shot::MATRIX + mat::WORLD), [0.0, 0.0, -280.0, 0.0]);
            for at in [place, d + shot::FOCUS + 0x2c] {
                let v = add4(c.vec(at), by);
                c.set_vec(at, v);
            }
            adds_f(c, eye, 280.0);
            let to = sub4(middle_of_targets(c), c.vec(d + shot::ATTACKER + mat::WORLD_PLACE));
            c.set_vec(d + shot::TO, [to[0], to[1], to[2], 1.0]);
            let way = sub4(c.vec(place), c.vec(d + shot::TO));
            c.set_vec(d + shot::WAY, way);
            c.set_f32(a, 1.0);
            left(c, 0x122);
            c.set_u32(d + shot::TURNS, 0);
            next(c);
            return true;
        }
        0x1f5 | 0x1f6 => {
            if state == 0x1f5 {
                if adds_f(c, a, -0.005) <= 0.0 {
                    c.set_f32(a, 0.0);
                    next(c);
                }
                let still = c.f32(a);
                let at = add4(c.vec(d + shot::TO), c.vec(d + shot::WAY).map(|v| v * still));
                c.set_vec(place, at);
                c.set_vec(d + shot::FOCUS + 0x2c, at);
            }
            let round = adds(c, d + shot::TURNS, 3).min(0x80);
            c.set_u32(d + shot::TURNS, round as u32);
            adds(c, angles + 4, round);
            if !waits {
                return goes(c, 600);
            }
        }
        // The attacker back in its place.
        600 => {
            blurs(c, [0.0; 2], 1.0);
            stands(c, d, [0.0, -80.0, 0.0], [0, 0x3600, -0x2400], [0.0, 0.0, -200.0]);
            looks_at(c, d, [0.0, -80.0, 0.0]);
            shown(c, ATTACKER, true);
            left(c, 0x5a);
            next(c);
            return true;
        }
        0x259 if !waits => return goes(c, OVER),
        OVER => {
            left(c, 0);
            next(c);
            return true;
        }
        10001 if !waits => {
            c.unlink(camera);
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;
    use super::*;

    #[test]
    fn the_file_loads_and_every_piece_has_its_part() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0577.dll")).unwrap();
        let e = Effect::load(577, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let mut parts: Vec<u32> = (0..PIECES).map(|k| e.space.u32(PIECE_PARTS + 4 * k)).collect();
        parts.sort_unstable();
        assert_eq!(parts, (0..PIECES).collect::<Vec<_>>());
        let elements: Vec<u32> = (0..PIECES).map(|k| e.space.u32(PIECE_ELEMENTS + 4 * k)).collect();
        assert_eq!((elements[0], elements[19]), (57, 6));
    }
}
