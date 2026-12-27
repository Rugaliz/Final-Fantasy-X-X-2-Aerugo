//! Ixion's Summon, the player's (0070) and a foe's (0570): the summoner beside a light on the ground, the aeon up out of it in a shower
//! of the glass it breaks through, its horn alight, and out into the battle.
//!
//! The short summoning (0597) is the end alone: the aeon beside the summoner, its horn alight.
//!
//! Decompile: work/magic/ego/own_70.c, own_570.c and own_597.c. Two scripts: what happens (its data is `d`), and the camera, which the first tells
//! what to show ([`VIEW`]). The foe's file is the player's with less in it (the summoner has no gestures, the staff no light, no
//! threads); its memory starts blank where the player's keeps its nodes, so here both keep them at the player's places.

use super::ego::{Class, Ctx, EgoFile, add4, mat, node};
use super::ego_camera as cam;
use super::ego_events::{piece_draw, random, scatter, scatter_more};
use super::ego_files::{FRAME_TIME, random_unit};
use super::ego_foes::APART;
use super::ego_threads::{self as threads, CastNodes};
use super::ego_walk::{FLAGS, HANDLE, SLOT, colours_to};
use super::summon_scene::blur;
use super::ultima::{flash, flash_init};
use super::{relocate, sdk};
use crate::chr::elements::{IDENTITY, apply4};

pub const FILE: EgoFile = EgoFile {
    oef2: 0x1001_1150,
    table: 0x1001_0738,
    env: 0x1010_2ba4,
    heap: 0x1010_2be0,
    heap_size: 0x10_0000,
    group: 0,
    stream: 5,
    tag: 0x1038_39e0,
    roots: [0x1038_3360, 0x1038_3a80],
    parts_mat: 0x1038_3880,
    frame: 0x100f_df4c,
    held: 0x100f_df44,
    state: 0x100f_df48,
    id: 0x1038_39f4,
    screen: 0x1038_9320,
    view: 0x1038_9380,
    view_copy: 0x1038_93c0,
    fog: 0x1038_9430,
    light: 0x1038_9400,
    lights: [0x1038_9400, 0x1038_9410, 0x1038_9420],
    parts_place: 0x1038_33a0,
    parts_angles: 0x1038_8f40,
    parts_scale: 0x1038_34e0,
    attacker: 0x1038_4ce0,
    target_count: 0x1038_4cdc,
    targets: 0x1038_9360,
    places: 0x1038_3580,
    ground: 0x1038_2d78,
    task: 0,
    job: 0,
};

pub const FOES_FILE: EgoFile = EgoFile { table: 0x1001_0740, ..FILE };
pub const SHORT_FILE: EgoFile = EgoFile { oef2: 0x1000_f140, table: 0x1000_e738, stream: 2, ..FILE };
/// The end of what the player's file keeps, past the foe's own memory.
pub const MEMORY_END: u32 = 0x1038_a000;

fn players(c: &Ctx) -> bool {
    c.e.magic == 70
}

fn short(c: &Ctx) -> bool {
    c.e.magic == 597
}

/// The camera's tag and roots.
const CAMERA_TAG: u32 = 0x1038_31e0;
const CAMERA_ROOTS: [u32; 2] = [0x1038_4cc0, 0x1038_3c40];

/// The summoner: its character, its place on the ground with how it faces and the matrix of that; its own place there, scale, angles
/// and the matrix it is drawn by; a point above it.
const SUMMONER: u32 = 0x1038_3680;
const GROUND: u32 = 0x1038_2f9c;
const GROUND_ANGLES: u32 = 0x1038_3240;
const GROUND_MAT: u32 = 0x1038_4104;
const SUMMONER_PLACE: u32 = 0x1038_92e0;
const SUMMONER_SCALE: u32 = 0x1038_3200;
const SUMMONER_ANGLES: u32 = 0x1038_3320;
const SUMMONER_MAT: u32 = 0x1038_4d00;
const OVER_SUMMONER: u32 = 0x1038_2e40;
/// The aeon: its character, place, scale, angles and matrix on the summoner's ground; where the ground breaks; its horn (the element's
/// matrix, a point on it).
const AEON: u32 = 0x1038_3718;
const AEON_PLACE: u32 = 0x1038_304c;
const AEON_SCALE: u32 = 0x1038_3078;
const AEON_ANGLES: u32 = 0x1038_32c4;
const AEON_MAT: u32 = 0x1038_4250;
const BREAKS: u32 = 0x1038_2dc0;
const HORN_MAT: u32 = 0x1038_90d4;
const HORN: u32 = 0x1038_2e00;
const HORN_ELEMENT: u32 = 0x72;
/// The summoner's staff: its head, its matrix, a point out of it.
const STAFF: u32 = 0x1038_3c00;
const STAFF_POINT: u32 = 0xe;
const STAFF_MAT: u32 = 0x1038_8f80;
const STAFF_OUT: u32 = 0x1038_2d80;
/// Where the summoner's own light is: its place, scale, matrix.
const LIGHT: [u32; 3] = [0x1038_2ec0, 0x1038_2eec, 0x1038_3d20];
/// The light on the ground (place, scale, matrix); what comes up out of it (place, angles, scale, matrix).
const ON_GROUND: [u32; 3] = [0x1038_2f18, 0x1038_2f44, 0x1038_3e6c];
const UP: [u32; 4] = [0x1038_2fc8, 0x1038_326c, 0x1038_2ff4, 0x1038_439c];
/// The light behind the summoner (angles, scale, matrix), the staff's (scale, matrix), the one before the summoner (place, scale,
/// matrix), the horn's (scale, matrix), the hooves' (places, scale, matrices).
const BEHIND: [u32; 3] = [0x1038_3298, 0x1038_2f70, 0x1038_3fb8];
const STAFFS: [u32; 2] = [0x1038_30a4, 0x1038_44e8];
const BEFORE: [u32; 3] = [0x1038_3180, 0x1038_31ac, 0x1038_4b64];
const HORNS: [u32; 2] = [0x1038_3154, 0x1038_4a18];
const HOOVES: [u32; 3] = [0x1038_30d0, 0x1038_3020, 0x1038_4780];
const HOOF_ELEMENTS: [u32; 2] = [0xfc, 0x122];
/// The light's way from the staff to where the ground breaks; the threads after it, their two targets and their pool.
const GOES: u32 = 0x1038_8ee0;
const GONE: u32 = GOES + 0x40;
const THREADS: u32 = 0x100f_e9c0;
const THREAD_TARGETS: [u32; 2] = [0x1038_9240, 0x1038_9284];
const THREAD_POOL: u32 = 0x100f_ea20;
const THREAD_VALUES: u32 = 0x1001_10b0;
/// The parts.
const fn part(n: u32) -> u32 {
    0x100f_e0b0 + 0x100 * n
}
/// The sounds.
const fn sound(n: u32) -> u32 {
    0x1038_3aa0 + 0x38 * n
}
/// The characters drawn after the parts so far; the scene's colours; two flashes; the blurs: of the whole picture, about the light, about
/// the camera's point; what flies off the horn.
const DRAW: u32 = 0x1038_3380;
const COLOURS: u32 = 0x1038_37c0;
const FLASHES: [u32; 2] = [0x1038_3c60, 0x1038_3cbc];
const BLUR: u32 = 0x1038_3a00;
const LIGHT_BLUR: u32 = 0x1038_33e0;
const CAMERA_BLUR: u32 = 0x1038_3458;
const FLIES: u32 = 0x1038_4e60;
/// The camera; the matrix it goes round in (place, angles), the point there it looks from.
const CAMERA: u32 = 0x1038_2c40;
const ROUND: u32 = 0x1038_3128;
const ROUND_ANGLES: u32 = 0x1038_32f0;
const ROUND_MAT: u32 = 0x1038_4634;
const ROUND_EYE: u32 = 0x1038_2e80;

const EVENT: u32 = 0x1038_3520;
const EVENT_JOB: u32 = 0x1000_b6e0;
const SHOTS: u32 = 0x1038_3a40;
const SHOTS_JOB: u32 = 0x1000_9e30;
/// What the camera shows: its script's state.
const VIEW: u32 = SHOTS + shot::STATE;
const OVER: u32 = 10000;

/// The event's data: its state, two speeds, its frames and those of the state.
mod event {
    pub const STATE: u32 = 0x18;
    pub const SPEED: u32 = 0x20;
    pub const RISES: u32 = 0x24;
    pub const ALL: u32 = 0x2c;
    pub const FRAMES: u32 = 0x30;
}

/// The camera script's: its state, a speed, its frames and those of the state, how fast it turns.
mod shot {
    pub const STATE: u32 = 0x18;
    pub const SPEED: u32 = 0x1c;
    pub const ALL: u32 = 0x34;
    pub const FRAMES: u32 = 0x38;
    pub const TURNS: u32 = 0x3c;
}

/// EgdBlur: how strong it is, its size, a byte's worth of nothing.
const BLUR_STRENGTH: u32 = 0x1c;
const BLUR_SIZE: u32 = 0x20;

const X: u32 = node::VALUE;
const Y: u32 = node::VALUE + 4;
const Z: u32 = node::VALUE + 8;
/// An EgoRtPos2's own point and its matrix.
const POINT: u32 = 0x2c;
const BY: u32 = 0x3c;
/// An EgoChrDraw's draw situation; a part's frames before it starts, its flags (1 << 1: still) and its pieces' own functions; an
/// EgoMoveVec's start and how far it is.
const SITUATION: u32 = 0x1c;
const PART_FLAGS: u32 = 0xe8;
const PART_WAITS: u32 = 0xec;
const PART_PIECES: u32 = 0xe0;
const MOVE_START: u32 = 0x2c;
const MOVE_WAY: u32 = 0x44;

/// The start (1000d000).
pub fn start(c: &mut Ctx, id: u32) {
    let f = FILE;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.tag_init_at(CAMERA_TAG);
    c.root_init(f.roots[0], true);
    c.root_init(CAMERA_ROOTS[0], true);
    c.root_init(f.roots[1], false);
    c.root_init(CAMERA_ROOTS[1], false);
    c.file_init();
    for k in 0..PIECES {
        c.set_u8(FLIGHTS + k * FLIGHT + flight::STATE, 0);
    }
    let aeon = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_visible(aeon, 1, 1);
        api.set_visible(aeon, 2, 0);
    }
    c.task_add(EVENT, EVENT_JOB, EVENT);
    c.task_add_to(CAMERA_TAG, SHOTS, SHOTS_JOB, SHOTS);
    if short(c) {
        return c.set_u32(VIEW, 900);
    }
    c.set_u32(VIEW, 0x96);
    aeons_situation(c, APART);
}

/// The stop (1000d3c0).
pub fn stop(c: &mut Ctx) {
    aeons_situation(c, 0);
}

fn aeons_situation(c: &mut Ctx, situation: u8) {
    let aeon = c.u32(FILE.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        let handle = api.chr_handle(aeon);
        api.set_draw_situation(handle, situation);
    }
}

pub fn ready(c: &mut Ctx) {
    c.set_u32(PIECE, 0);
    c.run_with_camera(CAMERA_TAG, CAMERA_ROOTS);
}

pub fn draw(c: &mut Ctx) {
    c.draw_with_camera(CAMERA_TAG, |_| ());
}

pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        EVENT_JOB => event_job(c, task, d),
        SHOTS_JOB => shots_job(c, task, d),
        _ => return false,
    }
    true
}

/// EgoChrDraw's run: the characters set apart drawn at this point of the effects.
pub fn characters_draw(c: &mut Ctx, n: u32) {
    let situation = c.u8(n + SITUATION);
    if let Some(m) = c.h.et.as_deref_mut() {
        m.characters_apart(true);
    }
    c.e.render.push(super::RenderCall::Situation(situation));
}

// The nodes' tools.

fn vec_at(c: &mut Ctx, n: u32, v: [f32; 4]) {
    c.vec_init(n, Class::Vec, FILE.roots[0], v);
}

fn scale_at(c: &mut Ctx, n: u32, by: f32) {
    vec_at(c, n, [1.0, 1.0, 1.0, by]);
}

/// A matrix turned about x first.
fn mat_at(c: &mut Ctx, n: u32, parent: u32, [place, angles, scale]: [u32; 3]) {
    c.std_mat_init(n, FILE.roots[0], parent, place, angles, scale);
    c.set_u8(n + mat::ORDER, 1);
}

fn point_at(c: &mut Ctx, n: u32, root: u32, by: u32, p: [f32; 3]) {
    c.node_init(n, Class::RtPos2, root);
    c.set_vec(n + POINT, [p[0], p[1], p[2], 1.0]);
    c.set_u32(n + BY, by);
}

fn bone_at(c: &mut Ctx, n: u32, handle: u32, element: u32) {
    let f = FILE;
    c.bone_mat_init(n, f.roots[0], [f.parts_place, f.parts_angles, f.parts_scale], handle, element);
}

fn set_xyz(c: &mut Ctx, n: u32, v: [f32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_f32(n + node::VALUE + 4 * k as u32, v);
    }
}

fn set_angles(c: &mut Ctx, n: u32, v: [u32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_u32(n + node::VALUE + 4 * k as u32, v);
    }
}

fn add(c: &mut Ctx, at: u32, by: f32) {
    let v = c.f32(at) + by;
    c.set_f32(at, v);
}

/// A point (or with 0 a way) on the summoner's ground.
fn on_ground(c: &Ctx, [x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    apply4(&c.mat(GROUND_MAT + mat::WORLD), [x, y, z, w])
}

fn plays(c: &mut Ctx, slot: u8, motion: u32) {
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot, motion);
    }
}

fn summoner(c: &Ctx) -> u8 {
    c.u8(FILE.targets)
}

/// Whether the summoner's motion is over.
fn stands(c: &Ctx) -> bool {
    c.h.api.as_deref().is_some_and(|a| a.motion_check(summoner(c)) != 0)
}

/// 10009520: a character's motion, played again once the body's ends.
fn plays_on(c: &mut Ctx, chr: u32, motion: u32) {
    let slot = c.u32(chr + SLOT) as u8;
    plays(c, slot, motion);
    c.set_u32(chr + super::ego_walk::MOTION, motion);
    let flags = c.u16(chr + FLAGS) | 0x100;
    c.set_u16(chr + FLAGS, flags);
}

/// Its next motion begins at once.
fn no_blend(c: &mut Ctx, chr: u32) {
    let handle = c.u32(chr + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_motion_blend(handle, 0);
    }
}

fn goes_to(c: &mut Ctx, chr: u32, p: [f32; 4]) {
    let slot = c.u32(chr + SLOT) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_place(slot, p);
    }
}

/// 100095b0: where a character is, on the ground.
fn stands_at(c: &Ctx, chr: u32) -> [f32; 3] {
    let handle = c.u32(chr + HANDLE);
    c.h.api.as_deref().map_or([0.0; 3], |a| {
        let p = a.chr_position(handle);
        [p[0], a.chr_ground(handle), p[2]]
    })
}

/// 100046e0: a character's scale, by its model's size.
fn size_of(c: &Ctx, chr: u32) -> [f32; 4] {
    let (slot, handle) = (c.u32(chr + SLOT) as u8, c.u32(chr + HANDLE));
    c.h.api.as_deref().map_or([0.0; 4], |a| {
        let s = a.chr_scale(handle, slot, true);
        [s[0], s[1], s[2], a.data_scale(handle) * f32::from_bits(0x3a83_126f)]
    })
}

fn staff(c: &Ctx) -> u32 {
    c.h.api.as_deref().map_or(0, |a| a.weapon_handle(summoner(c), 0))
}

fn sounds(c: &mut Ctx, n: u32, matrix: u32, place: u32, flags: u32) {
    let f = c.eg.layout.file;
    c.se_init(sound(n), f.roots[0], matrix, place, f.oef2, n);
    let flags = c.u32(sound(n) + 0x2c) | flags;
    c.set_u32(sound(n) + 0x2c, flags);
    c.set_u32(sound(n) + 0x30, 0);
}

fn vibrates(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

/// A flash from a colour to another, once, `step` of its way a frame.
fn flashes(c: &mut Ctx, n: u32, from: f32, to: [f32; 2], step: f32) {
    c.set_vec(n + flash::NOW, [from, from, from, 128.0]);
    c.set_vec(n + flash::TO, [to[0], to[0], to[0], to[1]]);
    let (d, e) = (to[0] - from, to[1] - 128.0);
    c.set_vec(n + flash::WAY, [d, d, d, e]);
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, step);
    c.set_f32(n + flash::ALONG, 0.0);
}

/// 100099a0: it goes away after that.
fn flash_ends(c: &mut Ctx, n: u32) {
    let flags = c.u16(n + flash::ENDS) | 1;
    c.set_u16(n + flash::ENDS, flags);
}

/// 100092a0: a blur about a point.
fn blur_init(c: &mut Ctx, n: u32, about: u32) {
    c.node_init(n, Class::EgdBlur2, FILE.roots[1]);
    c.set_u32(n + blur::MATRIX, FILE.parts_mat);
    c.set_u32(n + blur::ABOUT, about);
    c.set_u8(n + blur::HELD, 0);
    c.set_u32(n + blur::FLAGS, blur::EASED);
}

/// 10009310: a blur on its way from what it is to what it is told, that much of the way a frame (its colour, its size).
fn blur_goes(c: &mut Ctx, n: u32, colour: f32, size: f32) {
    let flags = c.u32(n + blur::FLAGS) & !blur::EASED | blur::ON;
    c.set_u32(n + blur::FLAGS, flags);
    let (now, to) = (c.vec(n + blur::COLOUR), c.vec(n + blur::COLOUR_TO));
    c.set_vec(n + blur::COLOUR_WAY, super::ego::sub4(to, now));
    for (at, v) in blur::FAST.into_iter().zip([colour, size]) {
        c.set_f32(n + at, v);
        c.set_f32(n + at + 4, 0.0);
    }
    let way = c.f32(n + blur::SIZE_TO) - c.f32(n + blur::SIZE);
    c.set_f32(n + blur::SIZE_WAY, way);
}

/// The blur's colours and sizes, now and to come.
fn blur_is(c: &mut Ctx, n: u32, [now, to]: [[f32; 2]; 2], sizes: [f32; 2]) {
    c.set_vec(n + blur::COLOUR, [now[0], now[0], now[0], now[1]]);
    c.set_vec(n + blur::COLOUR_TO, [to[0], to[0], to[0], to[1]]);
    c.set_f32(n + blur::SIZE, sizes[0]);
    c.set_f32(n + blur::SIZE_TO, sizes[1]);
}

/// The blur about the camera's point: how strong it is to be, and from what if it starts anew.
fn blur_strength(c: &mut Ctx, from: Option<f32>, to: f32) {
    if let Some(from) = from {
        c.set_f32(CAMERA_BLUR + blur::COLOUR + 0xc, from);
    }
    c.set_f32(CAMERA_BLUR + blur::COLOUR_TO + 0xc, to);
}

/// The battles the player's files know.
fn label(c: &Ctx) -> u32 {
    if players(c) || short(c) { c.h.api.as_deref().map_or(0, |a| a.battle_label()) } else { 0 }
}

// What happens.

fn event_job(c: &mut Ctx, task: u32, d: u32) {
    if short(c) {
        while short_step(c, task, d) {}
    } else {
        while event_step(c, task, d) {}
    }
    for at in [event::ALL, event::FRAMES] {
        let n = c.u32(d + at).wrapping_add(1);
        c.set_u32(d + at, n);
    }
}

/// One state; whether the next one runs in the same frame.
fn event_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let players = players(c);
    let state = c.u32(d + event::STATE);
    let frames = c.u32(d + event::FRAMES) as i32;
    let aeon = c.u32(f.attacker) as u8;
    let him = summoner(c);
    let goes = |c: &mut Ctx, state: u32| c.set_u32(d + event::STATE, state);
    let again = |c: &mut Ctx| c.set_u32(d + event::FRAMES, 0);
    // (The foe's waits by the frame where the player's waits for the summoner's motion.)
    let [light, light_scale, light_mat] = LIGHT;
    let [ground, ground_scale, ground_mat] = ON_GROUND;
    match state {
        0 => {
            vibrates(c, 0);
            point_at(c, BREAKS, f.roots[0], GROUND_MAT, [0.0, -50.0, 70.0]);
            sounds(c, 0, f.parts_mat, f.parts_place, 7);
            c.colour_init(COLOURS, f.roots[1]);
            goes(c, 10);
            return true;
        }
        10 => {
            colours_to(c, COLOURS, 0.5);
            c.colour_ramp(COLOURS, 0.02);
            goes(c, 0xb);
        }
        0xb => {
            if !players {
                again(c);
            }
            goes(c, 0xc);
        }
        0xc if if players { stands(c) } else { 9 < frames } => {
            if players {
                plays(c, him, 0xd9);
            }
            aeon_comes(c, aeon);
            place_light(c);
            scale_at(c, light_scale, f32::from_bits(0x3e33_3333));
            mat_at(c, light_mat, f.parts_mat, [light, GROUND_ANGLES, light_scale]);
            c.part_in(part(0), light_mat, 0);
            again(c);
            goes(c, 0x1e);
        }
        0x14 => {
            plays_on(c, SUMMONER, 0xde);
            c.set_u32(VIEW, 0xaa);
            again(c);
            goes(c, 0x15);
        }
        0x15 if 2 <= frames => {
            for n in [1, 3] {
                let flags = c.u32(part(n) + PART_FLAGS) | 2;
                c.set_u32(part(n) + PART_FLAGS, flags);
            }
            goes(c, 0x16);
        }
        0x16 if 0x58 < frames => {
            c.set_u32(VIEW, 1000);
            goes(c, 100);
        }
        // The light on the ground.
        0x1e if 0x4f < frames => {
            c.set_u32(VIEW, 0xa0);
            let handle = c.u32(SUMMONER + HANDLE);
            let p = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
            vec_at(c, ground, [p[0], p[1] - 3.0, p[2], 1.0]);
            scale_at(c, ground_scale, f32::from_bits(0x3eb3_3333));
            mat_at(c, ground_mat, f.parts_mat, [ground, GROUND_ANGLES, ground_scale]);
            c.part_in(part(1), ground_mat, 1);
            sounds(c, 1, ground_mat, f.parts_place, 1);
            again(c);
            goes(c, 0x1f);
        }
        0x1f if 0x4f < frames => {
            if players {
                plays(c, him, 0xda);
            }
            goes(c, 0x20);
        }
        0x20 if 0x59 < frames => {
            blur_init(c, LIGHT_BLUR, light);
            blur_is(c, LIGHT_BLUR, [[64.0, 0.0], [128.0, 64.0]], [1.0, 0.9]);
            blur_goes(c, LIGHT_BLUR, 0.05, 0.05);
            goes(c, 0x3c);
        }
        // (The file's second textures, 0x4e4, are the renderer's.)
        0x28 if !players => {
            goes(c, 0x29);
            return true;
        }
        0x28 if 1.0 <= c.f32(GONE) => {
            threads_to_the_horn(c);
            goes(c, 0x29);
        }
        0x29 if !players => {
            again(c);
            goes(c, 0x46);
            return true;
        }
        0x29 if stands(c) => {
            plays(c, him, 0xdd);
            again(c);
            goes(c, 0x46);
        }
        0x32 if !players => {
            again(c);
            goes(c, 0x28);
            return true;
        }
        0x32 if 0x14 <= frames => {
            c.set_u32(VIEW, 0x19a);
            goes(c, 0x33);
        }
        0x33 if 0x1e <= frames => {
            if c.eg.layout.magic == 70 {
                c.textures_loaded(10, 0xb);
            }
            plays(c, him, 0xdc);
            again(c);
            goes(c, 0x34);
        }
        0x34 if 0x20 < frames => {
            light_leaves_the_staff(c);
            c.set_u32(VIEW, 400);
            goes(c, 0x28);
        }
        0x3c | 0x3d => {
            if state == 0x3c && 0x74 < frames {
                flash_init(c, FLASHES[0]);
                flashes(c, FLASHES[0], 0.0, [255.0, 128.0], 0.125);
                goes(c, 0x3d);
                again(c);
                if !players {
                    return false;
                }
            }
            if players {
                if stands(c) {
                    plays(c, him, 0xdb);
                    let state = c.u32(d + event::STATE);
                    goes(c, state + 1);
                }
            } else if state == 0x3d && 7 <= frames {
                bone_at(c, HORN_MAT, c.u32(AEON + HANDLE), HORN_ELEMENT);
                point_at(c, HORN, f.roots[0], HORN_MAT, [0.5, 5.0, 0.0]);
                breaks_out(c);
                breaks_there(c);
                c.part_in(part(8), ground_mat, 4);
                c.set_u32(VIEW, 700);
                goes(c, 0x3e);
            }
        }
        0x3e if 7 < frames => {
            let step = if players { f32::from_bits(0x3d63_8e39) } else { 0.05 };
            flashes(c, FLASHES[0], 255.0, [0.0, 128.0], step);
            let flags = c.u32(LIGHT_BLUR + blur::FLAGS) & !blur::ON;
            c.set_u32(LIGHT_BLUR + blur::FLAGS, flags);
            if players {
                c.set_u32(VIEW, 0xb4);
                light_on_the_staff(c);
            } else {
                sounds(c, 2, f.parts_mat, BREAKS, 1);
                part_goes(c, part(0));
            }
            again(c);
            goes(c, 0x32);
        }
        // The aeon can be seen in what flies.
        0x46 if if players { 0x28 } else { 0x22 } <= frames => {
            if players {
                c.set_u32(VIEW, 700);
            }
            let body = c.u32(AEON + HANDLE);
            if let Some(m) = c.h.et.as_deref_mut() {
                m.bind_effects_on(body);
            }
            if players {
                vibrates(c, 1);
                sounds(c, 2, f.parts_mat, BREAKS, 1);
            }
            goes(c, 0x47);
        }
        0x47 if !players || 0x36 <= frames => {
            let body = c.u32(AEON + HANDLE);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_visible(aeon, 2, 1);
                api.chr_bit13(body, false);
            }
            if players {
                let [scale, matrix] = HORNS;
                scale_at(c, scale, f32::from_bits(0x3d75_c290));
                mat_at(c, matrix, f.parts_mat, [HORN, GROUND_ANGLES, scale]);
                c.part_in(part(7), matrix, 9);
            }
            c.set_f32(d + event::SPEED, 1.0);
            c.set_f32(d + event::RISES, 0.01);
            goes(c, 0x48);
        }
        0x48 | 0x49 => {
            if state == 0x48 && (!players || 0x6f < frames) {
                goes(c, 0x49);
            }
            let speed = c.f32(d + event::SPEED) * 0.95;
            c.set_f32(d + event::SPEED, speed);
            add(c, AEON_PLACE + Z, -speed);
            if 0x73 < frames {
                again(c);
                goes(c, if players { 0x14 } else { 100 });
            }
        }
        0x50 => {
            let p = stands_at(c, SUMMONER);
            set_xyz(c, AEON_PLACE, [p[0], p[1] - 60.0, p[2] + 160.0]);
            c.set_u32(AEON_ANGLES + X, 0);
            c.set_u32(VIEW, 800);
            again(c);
            goes(c, 0x51);
        }
        0x51 => {
            add(c, AEON_PLACE + Z, -6.0);
            if stands(c) {
                goes(c, 0x5a);
            }
        }
        // Out of it, before the summoner.
        0x5a => {
            c.set_u32(VIEW, 900);
            vibrates(c, if players { 2 } else { 1 });
            goes(c, 0x5b);
        }
        0x5b => {
            lands(c, aeon, him);
            again(c);
            goes(c, 0x5c);
        }
        0x5c if 0x1f < frames => {
            hooves(c);
            again(c);
            goes(c, 0x5d);
        }
        0x5d if 0x35 <= frames => {
            sounds(c, 5, light_mat, f.parts_place, 1);
            goes(c, 0x5e);
        }
        0x5e if 0x3c <= frames => {
            c.set_u32(light_mat + mat::PLACE_NODE, HORN);
            c.set_f32(HORN + POINT + 4, 2.5);
            c.set_vec(light_scale + node::VALUE, [1.0, 1.0, 1.0, f32::from_bits(0x3dfa_e147)]);
            c.part_in(part(0), light_mat, 8);
            sounds(c, 4, light_mat, f.parts_place, 1);
            goes(c, 0x5f);
        }
        0x5f if 100 <= frames => {
            colours_to(c, COLOURS, 1.0);
            c.colour_ramp_end(COLOURS, 0.05, 1.0);
            goes(c, 0x60);
        }
        0x60 if 0x7c < frames => {
            again(c);
            c.set_u32(VIEW, OVER);
            goes(c, OVER + 2);
        }
        100 => {
            if !players {
                c.set_u32(VIEW, 1000);
            }
            again(c);
            goes(c, 0x65);
        }
        0x65 if 1 <= frames => {
            steps_back(c, him);
            for n in [1, 3] {
                let flags = c.u32(part(n) + PART_FLAGS) & !2;
                c.set_u32(part(n) + PART_FLAGS, flags);
            }
            plays(c, aeon, 0xb1);
            goes(c, 0x66);
        }
        0x66 if 0xc <= frames => {
            flies_init(c);
            flashes(c, FLASHES[0], 180.0, [0.0, 128.0], f32::from_bits(0x3d08_8889));
            flash_ends(c, FLASHES[0]);
            sounds(c, 3, f.parts_mat, BREAKS, 1);
            goes(c, 0x67);
        }
        0x67 if 0xc <= frames => {
            c.set_f32(d + event::SPEED, 2.0);
            c.set_f32(d + event::RISES, -0.5);
            again(c);
            goes(c, 0x68);
        }
        0x68 => {
            let (rises, speed) = (c.f32(d + event::RISES), c.f32(d + event::SPEED));
            add(c, AEON_PLACE + Y, rises);
            add(c, AEON_PLACE + Z, -speed);
            if 0x1e <= frames {
                goes(c, 0x5a);
                return true;
            }
        }
        0x2712 => {
            ends(c);
            c.item_remove(task);
            goes(c, 20000);
        }
        _ => {}
    }
    false
}

/// One state of the short summoning's script (0597's 1000a0a0); whether the next one runs in the same frame.
fn short_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let frames = c.u32(d + event::FRAMES) as i32;
    let aeon = c.u32(f.attacker) as u8;
    let next = |c: &mut Ctx| {
        let state = c.u32(d + event::STATE) + 1;
        c.set_u32(d + event::STATE, state);
    };
    let again = |c: &mut Ctx| c.set_u32(d + event::FRAMES, 0);
    let [_, light_scale, light_mat] = LIGHT;
    match c.u32(d + event::STATE) {
        0 => {
            point_at(c, BREAKS, f.roots[0], GROUND_MAT, [0.0, -50.0, 70.0]);
            again(c);
            next(c);
        }
        1 if 1 < frames => c.set_u32(d + event::STATE, 0x5a),
        0x5a => {
            vibrates(c, 2);
            stands_out(c, aeon);
            next(c);
        }
        0x5b => {
            before_the_summoner(c, aeon);
            again(c);
            next(c);
        }
        0x5c if 0x1f < frames => {
            hooves(c);
            again(c);
            next(c);
        }
        0x5d if 0x32 <= frames => {
            horn_blurs(c);
            next(c);
        }
        0x5e if 0x35 <= frames => {
            scale_at(c, light_scale, f32::from_bits(0x3dfa_e147));
            c.std_mat_init(light_mat, f.roots[0], f.parts_mat, HORN, f.parts_angles, light_scale);
            c.set_f32(HORN + POINT + 4, 2.5);
            sounds(c, 2, light_mat, f.parts_place, 1);
            next(c);
        }
        0x5f if 0x3c <= frames => {
            c.part_in(part(0), light_mat, 8);
            sounds(c, 0, light_mat, f.parts_place, 1);
            next(c);
        }
        0x60 if 100 <= frames => {
            colours_to(c, COLOURS, 1.0);
            c.colour_ramp_end(COLOURS, 0.05, 1.0);
            next(c);
        }
        0x61 if 0x7c < frames => {
            again(c);
            c.set_u32(VIEW, OVER);
            c.set_u32(d + event::STATE, OVER + 2);
        }
        0x2712 => {
            c.unlink(CAMERA_BLUR);
            let ended = c.u32(part(0) + PART_FLAGS) & 4 != 0;
            if !ended {
                part_goes(c, part(0));
            }
            go_home(c);
            c.item_remove(task);
            c.set_u32(d + event::STATE, 20000);
        }
        _ => {}
    }
    false
}

/// 0597's: the aeon there to be seen, where the full summoning has it come out; the blur the camera is to make.
fn stands_out(c: &mut Ctx, aeon: u8) {
    let f = FILE;
    let root = f.roots[0];
    let p = c.vec(BREAKS + POINT);
    vec_at(c, AEON_PLACE, [p[0], p[1] + 5.0, p[2] + 45.0, 1.0]);
    c.ivec_init(AEON_ANGLES, root, [0xffff_e800, 0, 0]);
    c.node_init(AEON_SCALE, Class::Vec, root);
    c.std_mat_init(AEON_MAT, root, GROUND_MAT, AEON_PLACE, AEON_ANGLES, AEON_SCALE);
    c.chr_init(AEON, root, u32::from(aeon), 0);
    c.chr_hold_by(AEON, AEON_MAT);
    plays_on(c, AEON, 0xb0);
    let size = size_of(c, AEON);
    c.set_vec(AEON_SCALE + node::VALUE, size);
    let body = c.u32(AEON + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_visible(aeon, 2, 1);
        api.chr_bit13(body, false);
        // 0xe68 with 0: not in this frame's picture yet.
        api.drawn_by_effects(body);
    }
    if let Some(m) = c.h.et.as_deref_mut() {
        m.bind_effects_on(body);
    }
    bone_at(c, HORN_MAT, body, HORN_ELEMENT);
    point_at(c, HORN, root, HORN_MAT, [0.5, 5.0, 0.0]);
    sounds(c, 1, HORN_MAT, f.parts_place, 1);
    blur_init(c, CAMERA_BLUR, f.parts_place);
    blur_is(c, CAMERA_BLUR, [[128.0, 0.0], [128.0, 0.0]], [1.0; 2]);
    blur_goes(c, CAMERA_BLUR, 1.0, 1.0);
}

/// The aeon, hidden, on the summoner's ground, where it is to come out.
fn aeon_comes(c: &mut Ctx, aeon: u8) {
    let f = FILE;
    let root = f.roots[0];
    let p = c.vec(BREAKS + POINT);
    vec_at(c, AEON_PLACE, [p[0], p[1] + 5.0, p[2] + 45.0, 1.0]);
    c.ivec_init(AEON_ANGLES, root, [0xffff_e800, 0, 0]);
    c.node_init(AEON_SCALE, Class::Vec, root);
    c.std_mat_init(AEON_MAT, root, GROUND_MAT, AEON_PLACE, AEON_ANGLES, AEON_SCALE);
    c.chr_init(AEON, root, u32::from(aeon), 0);
    c.chr_hold_by(AEON, AEON_MAT);
    c.draw_apart(AEON);
    let body = c.u32(AEON + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_bit13(body, true);
    }
    plays_on(c, AEON, 0xb0);
    let size = size_of(c, AEON);
    c.set_vec(AEON_SCALE + node::VALUE, size);
}

/// The light at the summoner's breast, the player's half a step aside.
fn place_light(c: &mut Ctx) {
    let slot = c.u32(SUMMONER + SLOT) as u8;
    let p = c.centre_place(slot, 0.5);
    let aside = if players(c) { -0.5 } else { 0.0 };
    let mut m = c.mat(GROUND_MAT + mat::WORLD);
    m[12..].copy_from_slice(&c.vec(FILE.parts_place + node::VALUE));
    let by = apply4(&m, [aside, 0.0, 0.0, 1.0]);
    vec_at(c, LIGHT[0], [by[0] + p[0], p[1] - 5.0, by[2] + p[2], 1.0]);
}

/// A part let go.
fn part_goes(c: &mut Ctx, n: u32) {
    if c.class(n).is_some() {
        c.part_free(n);
    }
}

/// The player's: the light goes from the summoner's breast to the staff, another before the summoner.
fn light_on_the_staff(c: &mut Ctx) {
    let f = FILE;
    let [place, scale, matrix] = BEFORE;
    vec_at(c, place, [0.0, 0.0, -5.0, 1.0]);
    scale_at(c, scale, 0.05);
    mat_at(c, matrix, GROUND_MAT, [place, f.parts_angles, scale]);
    c.part_in(part(8), matrix, 10);
    let held = staff(c);
    c.node_init(STAFF, Class::Optpos, f.roots[0]);
    c.set_f32(STAFF + node::VALUE + 0xc, 1.0);
    c.set_u32(STAFF + 0x2c, held);
    c.set_u32(STAFF + 0x30, STAFF_POINT);
    part_goes(c, part(0));
    c.set_u32(LIGHT[2] + mat::PLACE_NODE, STAFF);
    c.set_f32(LIGHT[1] + node::VALUE + 0xc, f32::from_bits(0x3ccc_cccd));
    c.part_in(part(0), LIGHT[2], 2);
}

/// The player's: the light flies off the staff to where the ground is to break, two threads after it.
fn light_leaves_the_staff(c: &mut Ctx) {
    let f = FILE;
    let head = c.vec(STAFF + node::VALUE);
    c.set_vec(LIGHT[0] + node::VALUE, head);
    let small = f32::from_bits(0x3d75_c28f);
    let [angles, scale, matrix] = BEHIND;
    scale_at(c, scale, small);
    let a = c.ints(GROUND_ANGLES + node::VALUE);
    c.ivec_init(angles, f.roots[0], [a[0], a[1].wrapping_add(0x8000), a[2]]);
    mat_at(c, matrix, f.parts_mat, [LIGHT[0], angles, scale]);
    c.part_in(part(2), matrix, 6);
    let [scale, matrix] = STAFFS;
    scale_at(c, scale, small);
    mat_at(c, matrix, f.parts_mat, [STAFF, f.parts_angles, scale]);
    c.part_in(part(4), matrix, 3);
    c.move_vec_init(GOES, f.roots[0], BREAKS);
    let from = c.vec(LIGHT[2] + mat::WORLD_PLACE);
    c.set_vec(GOES + MOVE_START, from);
    c.set_f32(GOES + MOVE_WAY, f32::from_bits(0x3eb3_3333));
    c.set_u32(LIGHT[2] + mat::PLACE_NODE, GOES);
    breaks_out(c);
    let held = staff(c);
    bone_at(c, STAFF_MAT, held, 0);
    threads::aim_init(c, THREAD_TARGETS[0], GOES, [30.0, 1.0, 2.0]);
    let nodes = CastNodes {
        from: STAFF,
        by: STAFF_MAT,
        target: THREAD_TARGETS[0],
        pool: THREAD_POOL,
        values: THREAD_VALUES,
    };
    threads::cast_init(c, THREADS, nodes, [2, 0x80], threads::AS_IT_GOES);
}

/// What is to come up through the ground: the characters drawn after it, its pieces each their own way.
fn breaks_out(c: &mut Ctx) {
    let f = FILE;
    c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
    c.set_u8(DRAW + SITUATION, APART);
    if let Some(m) = c.h.et.as_deref_mut() {
        m.characters_apart(true);
    }
    let [place, angles, scale, matrix] = UP;
    vec_at(c, place, [0.0, 0.0, 5.0, 1.0]);
    c.ivec_init(angles, f.roots[0], [0x4000, 0, 0]);
    scale_at(c, scale, f32::from_bits(0x3f8a_3d71));
    mat_at(c, matrix, ON_GROUND[2], [place, angles, scale]);
    c.part_in(part(3), matrix, 7);
    c.set_u32(part(3) + PART_PIECES, 1);
    c.set_u32(part(3) + PART_WAITS, 0x21);
}

/// The light on the ground is where it breaks now.
fn breaks_there(c: &mut Ctx) {
    let [_, scale, matrix] = ON_GROUND;
    c.set_u32(matrix + mat::PLACE_NODE, BREAKS);
    c.set_u32(matrix + mat::ANGLE_NODE, GROUND_ANGLES);
    c.set_f32(scale + node::VALUE + 0xc, f32::from_bits(0x3e01_0625));
    let frame = c.u8(FILE.frame);
    c.run_node(matrix, frame);
}

/// The player's: the light is there; the threads go on to the aeon's horn.
fn threads_to_the_horn(c: &mut Ctx) {
    let f = FILE;
    part_goes(c, part(0));
    bone_at(c, HORN_MAT, c.u32(AEON + HANDLE), HORN_ELEMENT);
    point_at(c, HORN, f.roots[0], HORN_MAT, [0.5, 5.0, 0.0]);
    point_at(c, STAFF_OUT, f.roots[0], STAFF_MAT, [50.0, 0.0, 0.0]);
    threads::aim_init(c, THREAD_TARGETS[1], STAFF_OUT, [120.0, 0.5, 60.0]);
    threads::aim_next(c, THREAD_TARGETS[1], THREAD_TARGETS[0]);
    threads::aim_moves(c, THREAD_TARGETS[0], HORN);
    threads::cast_aims(c, THREADS, THREAD_TARGETS[1]);
    breaks_there(c);
    c.part_in(part(1), ON_GROUND[2], 4);
}

/// The aeon out of the ground, over the summoner: what was there is gone.
fn lands(c: &mut Ctx, aeon: u8, him: u8) {
    for n in [1, 7, 4] {
        part_goes(c, part(n));
    }
    if players(c) {
        threads::cast_end(c, THREADS);
        set_xyz(c, SUMMONER_PLACE, [0.0, 0.0, 30.0]);
        plays(c, him, 0xdf);
        no_blend(c, SUMMONER);
        let body = c.u32(SUMMONER + HANDLE);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.cloth_reset(body);
        }
    } else {
        let p = on_ground(c, [0.0, 0.0, 30.0], 1.0);
        goes_to(c, SUMMONER, p);
        no_blend(c, SUMMONER);
    }
    before_the_summoner(c, aeon);
}

fn before_the_summoner(c: &mut Ctx, aeon: u8) {
    c.set_vec(AEON_PLACE + node::VALUE, [-10.0, 0.0, -60.0, 1.0]);
    c.set_u32(AEON_ANGLES + X, 0);
    plays(c, aeon, 0xb3);
    no_blend(c, AEON);
}

/// The summoner out of its way.
fn steps_back(c: &mut Ctx, him: u8) {
    if players(c) {
        set_xyz(c, SUMMONER_PLACE, [0.0, -50.0, -50.0]);
        plays(c, him, 0xdf);
        return;
    }
    let mut p = on_ground(c, [0.0, 0.0, -50.0], 1.0);
    p[1] -= 50.0;
    let slot = c.u32(SUMMONER + SLOT) as u8;
    let was = c.h.api.as_deref_mut().map_or(0, |a| a.set_gravity(slot, 0));
    c.set_u32(SUMMONER + 0x64, was as u32);
    goes_to(c, SUMMONER, p);
}

/// A light under each of its fore hooves.
fn hooves(c: &mut Ctx) {
    let f = FILE;
    let [places, scale, matrices] = HOOVES;
    scale_at(c, scale, 0.05);
    let body = c.u32(AEON + HANDLE);
    for (k, element) in HOOF_ELEMENTS.into_iter().enumerate() {
        let k = k as u32;
        let (place, matrix) = (places + 0x2c * k, matrices + 0x14c * k);
        let Some(p) = c.h.api.as_deref().and_then(|a| a.element_place(body, element)) else {
            c.gap("0x3b4: the aeon has no matrix for its hoof yet");
            continue;
        };
        vec_at(c, place, [p[0], p[1], p[2], 1.0]);
        mat_at(c, matrix, f.parts_mat, [place, f.parts_angles, scale]);
        c.part_in(part(5 + k), matrix, 5);
    }
}

/// The end: both characters back in the battle where they belong.
fn ends(c: &mut Ctx) {
    part_goes(c, part(0));
    c.unlink(DRAW);
    c.unlink(LIGHT_BLUR);
    go_home(c);
}

/// Both characters back where they stand in the battle.
fn go_home(c: &mut Ctx) {
    c.set_u32(AEON + 0x68, 0);
    for chr in [SUMMONER, AEON] {
        let slot = c.u32(chr + SLOT) as u8;
        let home = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
        goes_to(c, chr, home);
        c.unlink(chr);
        c.chr_end(chr);
    }
}

// The pieces of what comes up.

/// How many there may be (the definitions of the part's record), which is next this frame, and each one's flight.
const PIECES: u32 = 0x57;
const PIECE: u32 = 0x1038_3578;
const FLIGHTS: u32 = 0x1010_1b50;
const FLIGHT: u32 = 0x30;
/// What a piece's program draws by.
const PIECE_WORK: u32 = 0x1010_2ba0;

mod flight {
    /// Its way a frame, how that changes, its frames, its state, its spin.
    pub const WAY: u32 = 0x0;
    pub const FALLS: u32 = 0x10;
    pub const FRAMES: u32 = 0x20;
    pub const STATE: u32 = 0x22;
    pub const SPINS: u32 = 0x24;
}

/// A piece's place, the way it leaves by, its angles, and its program's work.
mod piece {
    pub const PLACE: u32 = 0xa0;
    pub const WAY: u32 = 0xb0;
    pub const ANGLES: u32 = 0xd0;
    pub const WORK: u32 = 0x148;
}

/// The objects of the part at `n` after its step (0x280 with 10009b40 for every definition).
pub fn pieces(c: &mut Ctx, n: u32) {
    let mut next = c.u32(n + 0x60 + 0x30);
    while next != 0 {
        let object = next;
        next = c.u32(object);
        if u32::from(c.u8(c.u32(object + 8) + 0xe)) < PIECES {
            piece_flies(c, object);
        }
    }
}

/// 0x510, as a float of one.
fn any(c: &mut Ctx) -> f32 {
    f32::from_bits((random(c) & 0x7f_ffff) + 0x3f80_0000) - 1.0
}

/// 10009b40: a piece stays for a while, then goes off the way it faces, falling back and spinning.
fn piece_flies(c: &mut Ctx, object: u32) {
    let k = c.u32(PIECE);
    let at = FLIGHTS + k * FLIGHT;
    match c.u8(at + flight::STATE) {
        0 => {
            c.set_u32(object + piece::WORK, PIECE_WORK);
            c.set_u8(at + flight::STATE, 1);
        }
        1 => {
            let w = c.vec(object + piece::WAY);
            let len = f64::from(w[0] * w[0] + 0.0 + w[1] * w[1] + w[2] * w[2]).sqrt() as f32;
            let one = 1.0 / len;
            let falls = 3.0 + any(c) * 10.0;
            let speed = f32::from_bits(0x3fe6_6667) + any(c) * 12.0;
            let way = [one * w[0] * speed, w[1] * one * speed - falls, w[2] * one * speed];
            let spin = random(c);
            let more = spin >> 30 & 3;
            for i in 0..3u32 {
                c.set_f32(at + flight::WAY + 4 * i, way[i as usize]);
                c.set_u32(at + flight::SPINS + 4 * i, ((spin >> (10 * i) & 0x3ff) << more) << 2);
            }
            c.set_vec(at + flight::FALLS, [0.0, 0.0, -0.9, 0.0]);
            c.set_u16(at + flight::FRAMES, 0);
            c.set_u8(at + flight::STATE, 2);
        }
        state @ (2 | 3) => {
            let stays = if players(c) { 0x72 } else { 0x60 };
            if state == 3 || stays <= c.u16(at + flight::FRAMES) {
                c.set_u8(at + flight::STATE, 3);
                for i in (0..12).step_by(4) {
                    let way = c.f32(at + flight::FALLS + i) + c.f32(at + flight::WAY + i);
                    c.set_f32(at + flight::WAY + i, way);
                    let place = way + c.f32(object + piece::PLACE + i);
                    c.set_f32(object + piece::PLACE + i, place);
                    let angle = c.u32(object + piece::ANGLES + i).wrapping_add(c.u32(at + flight::SPINS + i));
                    c.set_u32(object + piece::ANGLES + i, angle);
                }
            }
        }
        _ => {}
    }
    let frames = c.u16(at + flight::FRAMES).wrapping_add(1);
    c.set_u16(at + flight::FRAMES, frames);
    c.set_u32(PIECE, k + 1);
}

// What flies where the aeon comes out.

/// This file's EgoAncBld beside what 0388's has: where they come from, the way they are blown (backwards), the two shapes, its age, the
/// sparks drawn last frame.
mod burst {
    pub const FROM: u32 = 0x38;
    pub const WAY: u32 = 0x48;
    pub const SHAPES: u32 = 0x58;
    pub const AGE: u32 = 0x60;
    pub const DRAWN: u32 = 0x64;
    pub const SPARKS: u32 = 0x6c;
    pub const SPARK: u16 = 0x40;
    pub const MOST: u16 = 0x100;
}

/// A spark: its shape's frame and time, its way a frame, size, shape, colour (the alpha its life), how far it is out, its angle,
/// whether it lives.
pub(super) mod spark {
    pub const FRAME: u32 = 0x10;
    pub const TIME: u32 = 0x12;
    pub const WAY: u32 = 0x14;
    pub const SIZE: u32 = 0x20;
    pub const SHAPE: u32 = 0x24;
    pub const COLOUR: u32 = 0x28;
    pub const LIFE: u32 = 0x2b;
    pub const OUT: u32 = 0x2c;
    pub const ANGLE: u32 = 0x30;
    pub const LIVES: u32 = 0x34;
}

fn flies_init(c: &mut Ctx) {
    let n = FLIES;
    c.node_init(n, Class::AncBld, FILE.roots[1]);
    c.set_u32(n + scatter::FIRST, n + burst::SPARKS);
    c.set_u16(n + scatter::HOLDS, burst::MOST);
    c.set_u16(n + scatter::SIZE, burst::SPARK);
    for at in [scatter::NEXT, scatter::LIVE, scatter::OLDEST] {
        c.set_u16(n + at, 0);
    }
    let from = c.vec(BREAKS + node::VALUE);
    c.set_vec(n + burst::FROM, from);
    let way = c.vec(GROUND_MAT + mat::WORLD + 0x20);
    c.set_vec(n + burst::WAY, way);
    c.set_f32(n + burst::AGE, 0.0);
    c.set_f32(n + burst::DRAWN + 4, 0.0);
    let shape = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 9, 0);
    for k in 0..2 {
        c.set_u32(n + burst::SHAPES + 4 * k, shape);
    }
}

/// EgoAncBld's run in this file (100018e0), its children run: for half a second 16 to 47 more sparks a frame about the place, blown
/// back; all of them drawn, growing, fading, slowing and rising. It goes once a frame drew none.
pub fn flies_run(c: &mut Ctx, n: u32) {
    if c.f32(n + burst::AGE) < 0.5 {
        sparks_fly(c, n);
    } else if c.u32(n + burst::DRAWN) == 0 {
        c.unlink(n);
        for p in sparks(c, n) {
            c.e.render.push(super::RenderCall::Destroy { object: p + spark::FRAME, ref_index: 0 });
        }
        return;
    }
    let list = sparks(c, n);
    let drawn = sparks_drawn(c, list, n + burst::SHAPES);
    c.set_u32(n + burst::DRAWN, drawn);
    add(c, n + burst::AGE, FRAME_TIME);
}

/// Sparks drawn by the shapes at `shapes`, each then growing, fading, slowing and rising; how many there were.
pub(super) fn sparks_drawn(c: &mut Ctx, list: Vec<u32>, shapes: u32) -> u32 {
    let view = c.mat(c.eg.layout.file.view);
    let sine = crate::traced_tables::sine();
    let mut drawn = 0;
    for p in list {
        if c.u8(p + spark::LIVES) == 0 || c.u8(p + spark::LIFE) == 0 {
            continue;
        }
        let out = c.f32(p + spark::OUT);
        let size = c.f32(p + spark::SIZE) * out;
        let angle = c.u32(p + spark::ANGLE);
        let sin = sine[(angle >> 4 & 0xfff) as usize];
        let cos = sine[(angle.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
        let mut m = IDENTITY;
        (m[0], m[1]) = (cos * size, sin * size);
        (m[4], m[5]) = (-(sin * size), cos * size);
        m[10] = size;
        m[12..].copy_from_slice(&apply4(&view, c.vec(p)));
        if out < 4.0 {
            c.set_f32(p + spark::OUT, (out + 0.2).min(4.0));
        }
        let shape = c.u32(shapes + 4 * c.u32(p + spark::SHAPE));
        let lives = piece_draw(c, p, shape, m, false);
        c.set_u8(p + spark::LIVES, u8::from(lives));
        let life = c.u8(p + spark::LIFE).wrapping_sub(4);
        c.set_u8(p + spark::LIFE, life);
        for k in (0..12).step_by(4) {
            let way = c.f32(p + spark::WAY + k);
            add(c, p + k, way);
            c.set_f32(p + spark::WAY + k, if k == 4 { way - 0.03 } else { way * 0.92 });
        }
        drawn += 1;
    }
    drawn
}

/// The live sparks of the ring, the oldest first.
pub(super) fn sparks(c: &Ctx, n: u32) -> Vec<u32> {
    let run = |k: usize| {
        let first = c.u32(n + scatter::RUNS[k]);
        (0..u32::from(c.u16(n + scatter::COUNTS[k]))).map(move |i| first + u32::from(burst::SPARK) * i)
    };
    run(0).chain(run(1)).collect()
}

fn sparks_fly(c: &mut Ctx, n: u32) {
    let count = (random(c) & 0x1f) as u16 + 0x10;
    let made = scatter_more(c, n, count);
    let (from, blown) = (c.vec(n + burst::FROM), c.vec(n + burst::WAY));
    for (first, count) in made {
        for i in 0..u32::from(count) {
            let p = first + u32::from(burst::SPARK) * i;
            c.set_u32(p + spark::FRAME, 0);
            let k = random_unit(c) - 0.99;
            let r = random(c) as u16;
            // One in four is another colour.
            let other = r & 3 == 0;
            c.set_u16(p + spark::TIME, r);
            c.set_u32(p + spark::ANGLE, u32::from(r));
            c.set_u32(p + spark::SHAPE, u32::from(other));
            c.set_u32(p + spark::COLOUR, if other { 0x8080_8080 } else { 0x4080_8080 });
            c.set_u8(p + spark::LIVES, 1);
            c.set_f32(p + spark::OUT, 0.0);
            c.set_f32(p + spark::SIZE, k * 0.05 + 0.005);
            c.set_vec(p, from);
            for axis in 0..3u32 {
                let by = 15.0 - (random_unit(c) - 0.99) * 30.0;
                add(c, p + 4 * axis, by);
                c.set_f32(p + spark::WAY + 4 * axis, blown[axis as usize] * -7.0 * k);
            }
        }
    }
}

// The camera.

fn shots_job(c: &mut Ctx, task: u32, d: u32) {
    while shots_step(c, task, d) {}
    for at in [shot::ALL, shot::FRAMES] {
        let n = c.u32(d + at).wrapping_add(1);
        c.set_u32(d + at, n);
    }
}

/// The eye goes round in a matrix of its own from now on: about where, how turned, from which point there.
fn goes_round(c: &mut Ctx, about: [f32; 3], angles: [u32; 3], from: [f32; 3]) {
    set_xyz(c, ROUND, about);
    set_angles(c, ROUND_ANGLES, angles);
    round_from(c, from);
}

fn round_from(c: &mut Ctx, from: [f32; 3]) {
    c.set_vec(ROUND_EYE + POINT, [from[0], from[1], from[2], 1.0]);
    c.set_u8(CAMERA + cam::EYE_MODE, 0);
    c.set_f32(CAMERA + cam::EYE_EASE, 0.0);
    c.set_u32(CAMERA + cam::EYE_NODE, ROUND_EYE);
}

/// The camera's focus glides to a point on the ground.
fn glides(c: &mut Ctx, to: [f32; 3], time: f32) {
    let to = on_ground(c, to, 1.0);
    cam::focus_glides(c, CAMERA, to, time);
}

/// Where the ground breaks, as a point on it.
fn breaks_at(c: &Ctx) -> [f32; 3] {
    let p = c.vec(BREAKS + POINT);
    [p[0], p[1], p[2]]
}

/// One state; whether the next one runs in the same frame.
fn shots_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let state = c.u32(d + shot::STATE);
    let frames = c.u32(d + shot::FRAMES) as i32;
    let speed = c.f32(d + shot::SPEED);
    let goes = |c: &mut Ctx, state: u32| c.set_u32(d + shot::STATE, state);
    let again = |c: &mut Ctx| c.set_u32(d + shot::FRAMES, 0);
    let (x, y, z) = (ROUND_EYE + POINT, ROUND_EYE + POINT + 4, ROUND_EYE + POINT + 8);
    match state {
        0 | 0xb4 | 800 => goes(c, state + 1),
        0x96 => {
            begins(c);
            goes(c, 0x97);
            again(c);
            return true;
        }
        0x97 => {
            let to = on_ground(c, [0.0, -1.0, -50.0], 1.0);
            cam::eye_goes(c, CAMERA, to, f32::from_bits(0x3f7c_28f6));
            c.node_init(BLUR, Class::EgdBlur, f.roots[1]);
            c.set_f32(BLUR + BLUR_SIZE, 1.0);
            c.set_u32(BLUR + BLUR_SIZE + 4, 0);
            c.set_u8(BLUR + BLUR_STRENGTH, 0);
            if players(c) {
                let frame = c.u8(f.frame);
                c.run_node(CAMERA, frame);
            }
            goes(c, 0x98);
            again(c);
        }
        0x98 => {
            let strength = ((0x46 - frames) as f32 / 70.0 * 110.0) as i32 as u8;
            c.set_u8(BLUR + BLUR_STRENGTH, strength);
            if strength == 0 {
                goes(c, 0x99);
            }
        }
        0xa0 => {
            again(c);
            goes(c, 0xa1);
        }
        0xa1 if 0x18 < frames => {
            flash_init(c, FLASHES[1]);
            flashes(c, FLASHES[1], 255.0, [255.0, 0.0], f32::from_bits(0x3d08_8889));
            flash_ends(c, FLASHES[1]);
            let to = on_ground(c, [-45.0, -30.0, -43.0], 1.0);
            cam::eye_goes(c, CAMERA, to, 0.0);
            goes(c, 200);
        }
        0xaa..=0xac => {
            if state == 0xaa {
                glides(c, [0.0, -14.0, 0.0], 0.01);
                goes_round(c, [0.0, -14.0, 0.0], [0x1400, 0x1000, 0], [0.0, 0.0, 50.0]);
                c.set_u8(ROUND_MAT + mat::ORDER, 3);
                c.set_f32(d + shot::SPEED, -100.0);
            }
            goes(c, 0xac);
            let angle = c.u32(ROUND_ANGLES + Y).wrapping_add(0x60);
            c.set_u32(ROUND_ANGLES + Y, angle);
            let shift = c.f32(d + shot::SPEED);
            cam::shift_is(c, CAMERA, [shift, 0.0, 0.0]);
            c.set_f32(d + shot::SPEED, (shift + 3.0) - 1.0);
            add(c, z, -0.45);
        }
        200 => {
            let root = CAMERA_ROOTS[0];
            c.ivec_init(ROUND_ANGLES, root, [0, 0x6000, 0]);
            c.vec_init(ROUND, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
            c.std_mat_init(ROUND_MAT, root, GROUND_MAT, ROUND, ROUND_ANGLES, f.parts_scale);
            c.set_u8(ROUND_MAT + mat::ORDER, 2);
            point_at(c, ROUND_EYE, root, ROUND_MAT, [0.0, -10.0, 120.0]);
            c.set_u32(CAMERA + cam::EYE_NODE, ROUND_EYE);
            cam::turns(c, CAMERA, [0, 0, 0xe000], [0.0, 0.0, 0.98], false);
            cam::shifts(c, CAMERA, [160.0, 0.0], [0.98, 0.0]);
            goes(c, 0xc9);
            c.set_f32(d + shot::SPEED, 3.0);
        }
        0xc9 => {
            add(c, z, -speed);
            c.set_f32(d + shot::SPEED, speed * 0.975);
            if c.f32(z) <= 23.0 {
                c.set_f32(z, 23.0);
                goes(c, 0xca);
            }
        }
        400..=0x192 => {
            let frames = if state == 400 { 0 } else { frames };
            if state == 400 {
                again(c);
                goes(c, 0x191);
            }
            if state != 0x192 && 3 < frames {
                blur_strength(c, None, 0.0);
                blur_goes(c, CAMERA_BLUR, 0.05, 1.0);
                goes(c, 0x192);
            }
            away_and_round(c, d);
            let turn = c.u32(d + shot::TURNS);
            let up = c.u32(ROUND_ANGLES + X);
            if -0x800 < up as i32 {
                c.set_u32(ROUND_ANGLES + X, up.wrapping_sub(turn));
            }
            let about = c.u32(ROUND_ANGLES + Y);
            if (about as i32) < 0x5800 {
                c.set_u32(ROUND_ANGLES + Y, about.wrapping_add(turn));
            }
        }
        0x19a => {
            blur_init(c, CAMERA_BLUR, f.parts_place);
            blur_is(c, CAMERA_BLUR, [[128.0, 0.0], [128.0, 90.0]], [1.0; 2]);
            blur_goes(c, CAMERA_BLUR, 0.1, 1.0);
            goes(c, 0x19b);
            again(c);
        }
        0x19b if 9 < frames => {
            cam::shifts(c, CAMERA, [-200.0, -20.0], [0.98; 2]);
            cam::turns(c, CAMERA, [0, 0, 0x2000], [0.0, 0.0, f32::from_bits(0x3ccc_cccd)], true);
            c.set_u8(CAMERA + cam::EYE_MODE, 0);
            c.set_f32(CAMERA + cam::EYE_EASE, 0.0);
            goes(c, 0x19c);
        }
        0x19c | 0x19d => {
            if state == 0x19c && 0x18 < frames {
                c.set_f32(d + shot::SPEED, 0.0);
                c.set_u32(d + shot::TURNS, 0x10);
                goes(c, 0x19d);
            }
            away_and_round(c, d);
            let angle = c.u32(ROUND_ANGLES + Y).wrapping_add(c.u32(d + shot::TURNS));
            c.set_u32(ROUND_ANGLES + Y, angle);
        }
        700 => {
            if !players(c) {
                cam::shifts(c, CAMERA, [-200.0, -20.0], [0.0; 2]);
                cam::turns(c, CAMERA, [0, 0, 0x2000], [0.0; 3], true);
            }
            still(c);
            c.set_f32(BLUR + BLUR_SIZE, 1.0);
            c.set_u8(BLUR + BLUR_STRENGTH, 0);
            let to = add4(on_ground(c, [30.0, -9.0, -25.0], 0.0), c.vec(BREAKS + node::VALUE));
            cam::eye_goes(c, CAMERA, to, 0.0);
            c.set_u32(CAMERA + cam::EYE_NODE, 0);
            c.set_u32(CAMERA + cam::FOCUS_NODE, 0);
            let at = add4(on_ground(c, [0.0, 2.5, 0.0], 0.0), c.vec(HORN + node::VALUE));
            cam::looks_at(c, CAMERA, at);
            cam::shift_is(c, CAMERA, [60.0, -10.0, 0.0]);
            goes(c, 0x2bd);
        }
        0x2be => {
            let to = add4(on_ground(c, [10.0, 0.0, -70.0], 0.0), c.vec(BREAKS + node::VALUE));
            cam::eye_goes(c, CAMERA, to, 0.95);
            cam::distance_goes(c, CAMERA, 400.0, 0.95);
            goes(c, 0x2bf);
        }
        0x2c0 => goes(c, 0x2c1),
        900 => {
            if short(c) {
                short_begins(c);
            } else if !players(c) {
                blur_init(c, CAMERA_BLUR, f.parts_place);
                blur_is(c, CAMERA_BLUR, [[128.0, 0.0], [128.0, 0.0]], [1.0; 2]);
            }
            if !short(c) {
                blur_strength(c, None, 0.0);
                blur_goes(c, CAMERA_BLUR, 1.0, 1.0);
            }
            glides(c, [-2.0, -20.0, -70.0], 0.01);
            goes_round(c, [-7.0, -10.0, -70.0], [0; 3], [0.0, 0.0, 130.0]);
            cam::shifts(c, CAMERA, [0.0; 2], [0.0; 2]);
            cam::distance_goes(c, CAMERA, 400.0, 0.0);
            goes(c, 0x385);
            again(c);
            return short(c);
        }
        0x385 => {
            add(c, z, -1.2);
            if 0x45 < frames {
                glides(c, [-12.0, -25.0, -70.0], 0.01);
                cam::distance_goes(c, CAMERA, 800.0, 0.0);
                goes_round(c, [0.0, -5.0, -70.0], [0, 0x4400, 0], [0.0, 0.0, 35.0]);
                let tilted = f32::from_bits(0xbe49_0fdb);
                c.set_f32(CAMERA + cam::ROLL_FROM, tilted);
                c.set_f32(CAMERA + cam::ROLL, tilted);
                c.set_u16(CAMERA + cam::TURNS + 4, 0xf800);
                c.set_f32(CAMERA + cam::LEFT + 8, 0.0);
                // (0597's comes from what happens, a little earlier.)
                if !short(c) {
                    horn_blurs(c);
                }
                goes(c, 0x386);
                c.set_f32(d + shot::SPEED, 0.0);
                again(c);
            }
        }
        0x386 => {
            add(c, z, speed);
            c.set_f32(d + shot::SPEED, speed + 0.1);
            if 0x13 < frames {
                glides(c, [-7.0, -40.0, -70.0], 1.0);
                goes(c, 0x387);
            }
        }
        0x387 if 0x40 < frames => {
            glides(c, [-7.0, -20.0, -70.0], 0.4);
            blur_strength(c, None, 0.0);
            blur_goes(c, CAMERA_BLUR, 0.05, 1.0);
            goes(c, 0x388);
        }
        1000 => {
            still(c);
            c.set_u32(CAMERA + cam::FOCUS_NODE, 0);
            let to = breaks_at(c);
            let at = on_ground(c, to, 1.0);
            cam::looks_at(c, CAMERA, at);
            c.set_u8(CAMERA + cam::FOCUS_MODE, 0);
            c.set_f32(CAMERA + cam::FOCUS_EASE, 0.0);
            goes_round(c, to, [0; 3], [15.0, -7.5, -22.5]);
            cam::shift_is(c, CAMERA, [160.0, 0.0, 0.0]);
            goes(c, 0x3e9);
            again(c);
            c.set_f32(d + shot::SPEED, 0.05);
        }
        0x3e9..=0x3ec => {
            let mut now = state.max(0x3ea);
            goes(c, now);
            if now == 0x3ea && 9 < frames {
                blur_strength(c, Some(0.0), 80.0);
                blur_goes(c, CAMERA_BLUR, 0.05, 1.0);
                now = 0x3eb;
            }
            if state != 0x3ec {
                let faster = c.f32(d + shot::SPEED) + 1.0;
                c.set_f32(d + shot::SPEED, faster);
                for (at, by) in [(x, 2.0), (y, 1.5), (z, -2.5)] {
                    add(c, at, by);
                }
                if 0x1d < frames {
                    now += 1;
                }
            }
            goes(c, now);
            let to = breaks_at(c);
            let to = [to[0], to[1] - c.f32(d + shot::SPEED), to[2] + 2.0];
            let at = on_ground(c, to, 1.0);
            cam::looks_at(c, CAMERA, at);
        }
        OVER => {
            let nodes = [CAMERA, CAMERA_BLUR, BLUR];
            for &n in if short(c) { &nodes[..1] } else { &nodes[..] } {
                c.unlink(n);
            }
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

/// The picture drawn to the horn.
fn horn_blurs(c: &mut Ctx) {
    blur_strength(c, Some(0.0), 80.0);
    c.set_f32(CAMERA_BLUR + blur::SIZE, 1.0);
    c.set_f32(CAMERA_BLUR + blur::SIZE_TO, 0.95);
    c.set_u32(CAMERA_BLUR + blur::ABOUT, HORN);
    blur_goes(c, CAMERA_BLUR, f32::from_bits(0x3cb6_0b61), 1.0);
}

/// 0597's: the summoner in the battle's middle and out of the light's way, the matrix the eye goes round in, the scene dim.
fn short_begins(c: &mut Ctx) {
    let f = FILE;
    let root = CAMERA_ROOTS[0];
    begins(c);
    set_xyz(c, SUMMONER_PLACE, [0.0, 0.0, 30.0]);
    let him = summoner(c);
    plays(c, him, 0xdf);
    no_blend(c, SUMMONER);
    c.set_u32(CAMERA + cam::FOCUS_NODE, 0);
    c.ivec_init(ROUND_ANGLES, root, [0; 3]);
    c.vec_init(ROUND, Class::Vec, root, [-7.0, -10.0, -70.0, 1.0]);
    c.std_mat_init(ROUND_MAT, root, GROUND_MAT, ROUND, ROUND_ANGLES, f.parts_scale);
    c.set_u8(ROUND_MAT + mat::ORDER, 2);
    point_at(c, ROUND_EYE, root, ROUND_MAT, [0.0, 0.0, 130.0]);
    c.colour_init(COLOURS, CAMERA_ROOTS[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 1.0);
}

/// The eye no more turned by the camera itself.
fn still(c: &mut Ctx) {
    let flags = c.u32(CAMERA + cam::FLAGS) & 0xffff_fff5 | 1;
    c.set_u32(CAMERA + cam::FLAGS, flags);
}

/// The eye faster and faster away, to 30, and round.
fn away_and_round(c: &mut Ctx, d: u32) {
    let speed = c.f32(d + shot::SPEED) + 0.05;
    c.set_f32(d + shot::SPEED, speed);
    let z = ROUND_EYE + POINT + 8;
    if c.f32(z) < 30.0 {
        add(c, z, speed);
    }
    let turn = c.u32(d + shot::TURNS).wrapping_add(8);
    c.set_u32(d + shot::TURNS, turn);
}

/// The summoner in the battle's middle, alone in the picture; the camera close before it.
fn begins(c: &mut Ctx) {
    let f = FILE;
    let root = CAMERA_ROOTS[0];
    let frame = c.u8(f.frame);
    let (aeon, him) = (c.u32(f.attacker) as u8, summoner(c));
    c.chr_init(SUMMONER, root, u32::from(him), 0);
    let label = label(c);
    let mut p = c.h.api.as_deref().map_or([0.0; 4], |a| a.battle_centre());
    match label {
        0x0237_0000 => p[2] -= 135.0,
        0x0235_0000 | 0x0236_0000 => {
            p[0] -= 40.0;
            p[2] += 60.0;
        }
        0x0238_0000 => p[0] -= 40.0,
        _ => {}
    }
    goes_to(c, SUMMONER, p);
    let body = c.u32(SUMMONER + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_chr_facing(body, 0.0);
    }
    c.run_node(SUMMONER, frame);
    let p = stands_at(c, SUMMONER);
    c.vec_init(GROUND, Class::Vec, root, [p[0], p[1], p[2], 1.0]);
    c.node_init(GROUND_ANGLES, Class::IVec, root);
    c.facing_angles(SUMMONER, GROUND_ANGLES + node::VALUE);
    if label == 0x0237_0000 {
        let angle = c.u32(GROUND_ANGLES + Y).wrapping_sub(0x4000);
        c.set_u32(GROUND_ANGLES + Y, angle);
    }
    c.std_mat_init(GROUND_MAT, root, f.parts_mat, GROUND, GROUND_ANGLES, f.parts_scale);
    c.run_node(GROUND_MAT, frame);
    c.vec_init(SUMMONER_PLACE, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
    let size = size_of(c, SUMMONER);
    c.vec_init(SUMMONER_SCALE, Class::Vec, root, size);
    c.ivec_init(SUMMONER_ANGLES, root, [0; 3]);
    let nodes = [SUMMONER_PLACE, SUMMONER_ANGLES, SUMMONER_SCALE];
    c.std_mat_init(SUMMONER_MAT, root, GROUND_MAT, nodes[0], nodes[1], nodes[2]);
    c.run_node(SUMMONER_MAT, frame);
    c.chr_hold_by(SUMMONER, SUMMONER_MAT);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.cloth_reset(body);
    }
    if players(c) {
        plays(c, him, 0xd8);
        no_blend(c, SUMMONER);
    }
    point_at(c, OVER_SUMMONER, root, GROUND_MAT, [0.0, -14.0, 0.0]);
    cam::init(c, CAMERA, root, 700.0);
    let from = on_ground(c, [0.0, -16.0, -4.0], 1.0);
    cam::eye_goes(c, CAMERA, from, 0.0);
    c.set_vec(CAMERA + cam::EYE, from);
    c.set_u32(CAMERA + cam::FOCUS_NODE, OVER_SUMMONER);
    cam::shift_is(c, CAMERA, [10.0, 0.0, 0.0]);
    if label != 0x0237_0000
        && let Some(api) = c.h.api.as_deref_mut()
    {
        for slot in api.battle_list(0x10).into_iter().filter(|&s| s != him && s != aeon) {
            api.set_visible(slot, 2, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ppp::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [70, 570, 597] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
