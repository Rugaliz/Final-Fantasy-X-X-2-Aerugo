//! Anima's Summon, a foe's (0533) and the player's (0152): a chain goes down into the ground before the summoner, Anima's shape comes up out of it on the chain, two more
//! chains pull it, and it stands there as itself.
//!
//! Decompile: work/magic/ego/own_533.c and own_152.c, the same file but for a few views, the summoner's two gestures, and her picture
//! laid over the scene as the aeon comes ([`second_view_job`]). The player's file keeps what the two scripts share 0x10c0 further on;
//! that memory starts blank in both, so here both keep it at the foe's places. Two scripts: what happens (its data is `d`), and the camera, which the first tells what to
//! show ([`VIEW`]). The short summoning (0601, own_601.c) is the end alone: the aeon with what it hangs on already. What rises is a body of the effect's own, drawn by [`RISES`].

use super::ego::{Class, Ctx, EgoFile, mat, node};
use super::ego_events::random;
use super::ego_files::{FRAME_TIME, facing_units, random_unit};
use super::ego_walk::{FLAGS, HANDLE, SLOT, colours_to};
use super::summon_scene::{self, Trails, blur, camera};
use super::{relocate, sdk};

pub const FILE: EgoFile = EgoFile {
    oef2: 0x1000_fe20,
    table: 0x1000_f708,
    env: 0x1014_4ab4,
    heap: 0x1014_4af0,
    heap_size: 0x10_0000,
    group: 0,
    stream: u32::MAX,
    tag: 0x103c_5b20,
    roots: [0x103c_52a0, 0x103c_5ca0],
    parts_mat: 0x103c_59c0,
    frame: 0x103c_6fec,
    held: 0x1014_2104,
    state: 0x1014_2108,
    id: 0x103c_5b34,
    screen: 0x103c_74e0,
    view: 0x103c_74a0,
    view_copy: 0x103c_7520,
    fog: 0x103c_7590,
    light: 0x103c_7560,
    lights: [0x103c_7560, 0x103c_7570, 0x103c_7580],
    parts_place: 0x103c_52c0,
    parts_angles: 0x103c_6520,
    parts_scale: 0x103c_5380,
    attacker: 0x103c_644c,
    target_count: 0x103c_6180,
    targets: 0x103c_71b0,
    places: 0x103c_5440,
    ground: 0x103c_5100,
    task: 0,
    job: 0,
};

/// The player's: its own tables, heap and scripts' data, the rest at the foe's places.
pub const PLAYER_FILE: EgoFile = EgoFile {
    oef2: 0x1001_0e20,
    table: 0x1001_0708,
    env: 0x1014_58f8,
    heap: 0x1014_5930,
    held: 0x1014_2f44,
    state: 0x1014_2f48,
    ..FILE
};

/// The short summoning's (its memory ends before the others').
pub const SHORT_FILE: EgoFile = EgoFile { oef2: 0x1000_de20, table: 0x1000_d708, ..PLAYER_FILE };
/// The end of what the files keep.
pub const MEMORY_END: u32 = 0x103c_8000;

fn players(c: &Ctx) -> bool {
    matches!(c.e.magic, 152 | 601)
}

fn brief(c: &Ctx) -> bool {
    c.e.magic == 601
}

/// The file's second table: its sounds, the model that climbs, its vibrations.
fn sounds_table(c: &Ctx) -> u32 {
    match c.e.magic {
        152 => 0x100e_5c40,
        601 => 0x100e_2e00,
        _ => 0x100e_4e00,
    }
}
/// The camera's tag and roots.
const CAMERA_TAG: u32 = 0x103c_51c0;
const CAMERA_ROOTS: [u32; 2] = [0x103c_6160, 0x103c_5f60];

/// The aeon: its body, where it stands (kept, and as a node), a matrix there, 600 over it; its own place, scale and angles and their
/// matrix, the point on its element; how it faces, a matrix of that.
const AEON: u32 = 0x103c_617c;
const PLACE_KEPT: u32 = 0x103c_5ef0;
const PLACE: u32 = 0x103c_5260;
const HERE: u32 = 0x103c_61a0;
const OVER_IT: u32 = 0x103c_64a0;
const AEON_PLACE: u32 = 0x103c_6f40;
const AEON_SCALE: u32 = 0x103c_6f80;
const AEON_ANGLES: u32 = 0x103c_6fc0;
const AEON_MAT: u32 = 0x103c_6de0;
const HEAD: u32 = 0x103c_7160;
const HEAD_ELEMENT: u32 = 0x6b;
const FACING: u32 = 0x103c_51e0;
const FACES: u32 = 0x103c_6000;
/// The summoner: its body, its character, its place before the aeon and the matrix it is drawn by.
const SUMMONER_BODY: u32 = 0x103c_71a4;
const SUMMONER: u32 = 0x103c_55c0;
const SUMMONER_PLACE: u32 = 0x103c_5540;
const SUMMONER_SCALE: u32 = 0x103c_6460;
const SUMMONER_ANGLES: u32 = 0x103c_7460;
const SUMMONER_MAT: u32 = 0x103c_5b40;
/// What rises: its spin and scale, how high it is, where that puts it, its matrix, its body; the matrix it hangs on at last.
const SPIN: u32 = 0x103c_5220;
const RISING_SCALE: u32 = 0x103c_5580;
const RISE: u32 = 0x103c_64e0;
const RISEN: u32 = 0x103c_5120;
const RISES: u32 = 0x103c_6300;
const RISING: u32 = 0x103c_59b8;
const HANGS: u32 = 0x103c_7000;
/// The chains: their bodies, the matrices they are drawn by, and where each comes from.
const CHAINS: [u32; 2] = [0x103c_6490, 0x103c_6494];
const CHAIN_MATS: [u32; 2] = [0x103c_71c0, 0x103c_730c];
const CHAIN_FROM: [u32; 2] = [0x103c_5720, 0x103c_586c];
/// The models of what rises and of a chain; the motions: it hangs in the ground, is pulled, stands, comes; a chain's two; the aeon's
/// two.
const RISING_MODEL: u16 = 0x300f;
const CHAIN_MODEL: u16 = 0x3010;
const HANGING: u32 = 0xb0;
const PULLED: u32 = 0xb1;
const COMES: u32 = 0xb2;
const UP: u32 = 0xb3;
const CHAIN_OUT: u32 = 0xb0;
const CHAIN_PULLS: u32 = 0xb1;
const AEON_OUT: u32 = 0xc9;
const AEON_STANDS: u32 = 0xc8;

const TRAILS: Trails = Trails {
    out: 0x103c_5160,
    sum: 0x103c_6d60,
    point: 0x103c_53c0,
    stack: 0x103c_5f80,
    buffer: 0x103c_6560,
    trail: 0x103c_5f00,
};

/// The scene's colours, the blur about the aeon's head, the camera's matrix; the view the camera script is at.
const COLOURS: u32 = 0x103c_5660;
const HEAD_BLUR: u32 = 0x103c_5300;
const CAMERA: u32 = 0x103c_4f00;
const VIEW: u32 = 0x103c_52bc;
const OVER: u32 = 10000;

/// The sounds.
const FIRST_SOUND: u32 = 0x103c_5cc0;
const DOWN_SOUND: u32 = 0x103c_5e10;
const OUT_SOUNDS: [u32; 2] = [0x103c_5e48, 0x103c_5cf8];
const HANGS_SOUND: u32 = 0x103c_5d30;
const PULL_SOUNDS: [u32; 2] = [0x103c_5d68, 0x103c_5e80];
const LAST_SOUNDS: [u32; 2] = [0x103c_5da0, 0x103c_5eb8];
const STANDS_SOUND: u32 = 0x103c_5dd8;

/// The event script's task and data, and the camera script's (both in one); the player's camera has the second view's after its own.
const EVENT_TASK: u32 = 0x1014_4a00;
const EVENT_JOB: u32 = 0x1000_9520;
const EVENT: u32 = 0x1014_2110;
const CAMERA_TASK: u32 = 0x103c_4b60;
const CAMERA_JOB: u32 = 0x1000_8490;
const PLAYERS_EVENT_TASK: u32 = 0x1014_5840;
const PLAYERS_EVENT: u32 = 0x1014_2f50;
const PLAYERS_CAMERA_TASK: u32 = 0x103c_48e0;
const SECOND_VIEW_JOB: u32 = 0x1000_8440;

/// The event's: how its rise quickens (added to it, and to that), its spin; the ground where it comes: place, scale, matrix, light;
/// each chain's place, how it sinks, angles; the end it holds: place, scale, matrices, lights; the sparks along the chains; its state,
/// two times, a count, its frames.
mod event {
    pub const FASTER: u32 = 0x0;
    pub const FASTER_YET: u32 = 0x2c;
    pub const SPINS: u32 = 0x58;
    pub const GROUND: [u32; 4] = [0xd1c, 0xd48, 0xbd0, 0xad0];
    pub const CHAIN_PLACES: u32 = 0x9c4;
    pub const CHAIN_SINKS: u32 = 0xa1c;
    pub const CHAIN_ANGLES: u32 = 0xa74;
    pub const END_PLACE: u32 = 0x1218;
    pub const END_SCALE: u32 = 0x1244;
    pub const END_MATS: u32 = 0xf80;
    pub const END_LIGHTS: u32 = 0xd80;
    pub const SPARK_PLACES: u32 = 0x24d0;
    pub const SPARK_SCALES: u32 = 0x2630;
    pub const SPARK_ANGLES: u32 = 0x2790;
    pub const SPARK_MATS: u32 = 0x1a70;
    pub const SPARK_PARTS: u32 = 0x1270;
    pub const SPARKS: u32 = 8;
    pub const STATE: u32 = 0x2908;
    pub const SINCE: u32 = 0x290c;
    pub const TIME: u32 = 0x2910;
    pub const COUNT: u32 = 0x2914;
    pub const FRAMES: u32 = 0x2918;
}

/// The camera script's: a time, its frames, how hard the picture shakes, what is left of a move; the matrix behind the aeon's head; the
/// eye's matrix and angles and how those turn; the eye and the focus; the blur of the whole picture (strength, size).
mod shot {
    pub const TIME: u32 = 0x1c;
    pub const FRAMES: u32 = 0x20;
    pub const SHAKES: u32 = 0x24;
    pub const LEFT: u32 = 0x28;
    pub const OWN_MAT: u32 = 0x2c;
    pub const EYE_MAT: u32 = 0x178;
    pub const EYE_ANGLES: u32 = 0x2c4;
    pub const EYE_TURNS: u32 = 0x2f0;
    pub const EYE: u32 = 0x31c;
    pub const FOCUS: u32 = 0x348;
    pub const BLUR: u32 = 0x374;
    pub const BLUR_STRENGTH: u32 = 0x390;
    pub const BLUR_SIZE: u32 = 0x394;
    pub const BLUR_HELD: u32 = 0x398;
}

/// The second view's: what is left of its state, the state, the camera's handle; the eye and the focus, points in a matrix that turns
/// about the summoner: its place, scale and angles.
mod second {
    pub const TASK: u32 = 0x39c;
    pub const LEFT: u32 = 0x18;
    pub const STATE: u32 = 0x1c;
    pub const HANDLE: u32 = 0x20;
    pub const EYE: u32 = 0x30;
    pub const FOCUS: u32 = 0x70;
    pub const PLACE: u32 = 0xb0;
    pub const SCALE: u32 = 0xdc;
    pub const ANGLES: u32 = 0x108;
    pub const MATRIX: u32 = 0x134;
    /// An EgoRtPos2's own point and its matrix.
    pub const POINT: u32 = 0x2c;
    pub const BY: u32 = 0x3c;
    pub const FRAMES: u32 = 0x28;
}

const Y: u32 = node::VALUE + 4;
const Z: u32 = node::VALUE + 8;
const W: u32 = node::VALUE + 0xc;

/// The start (1000b290).
pub fn start(c: &mut Ctx, id: u32) {
    let f = FILE;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.file_init();
    let table = sounds_table(c);
    relocate::oef2_set(&mut c.e.space, table);
    let cues = sdk::EffectSound::sequences(&c.e.space, table, 0, 1000);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.sounds_cue(&cues, 2);
    }
    let first = if brief(c) { 1 } else { 6 };
    streams(c, first, 0);
    streams(c, first + 1, 1);
    c.tag_init();
    c.tag_init_at(CAMERA_TAG);
    let root = f.roots[0];
    c.root_init(root, true);
    c.root_init(CAMERA_ROOTS[0], true);
    c.root_init(f.roots[1], false);
    c.root_init(CAMERA_ROOTS[1], false);

    let (aeon, summoner) = (c.u32(f.attacker) as u8, c.u8(f.targets));
    let p = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(aeon));
    let place = [p[0], p[1], p[2], 1.0];
    c.set_vec(PLACE_KEPT, place);
    c.vec_init(OVER_IT, Class::Vec, root, [place[0], place[1] - 600.0, place[2], 1.0]);
    c.vec_init(PLACE, Class::Vec, root, place);
    c.std_mat_init(HERE, root, f.parts_mat, PLACE, f.parts_angles, f.parts_scale);
    let body = c.h.api.as_deref().map_or(0, |a| a.chr_handle(aeon));
    c.set_u32(AEON, body);
    c.vec_init(AEON_PLACE, Class::Vec, root, place);
    let scale = |c: &Ctx, slot: u8| {
        let s = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_scale(0, slot, true));
        [s[0], s[1], s[2], f32::from_bits(0x3a83_126f)]
    };
    let size = scale(c, aeon);
    c.vec_init(AEON_SCALE, Class::Vec, root, size);
    let facing = c.h.api.as_deref().and_then(|a| a.facing(aeon)).unwrap_or_default();
    c.ivec_init(AEON_ANGLES, root, [0, facing_units(facing), 0]);
    c.std_mat_init(AEON_MAT, root, f.parts_mat, AEON_PLACE, AEON_ANGLES, AEON_SCALE);
    c.set_u8(AEON_MAT + mat::ORDER, 1);
    c.vec_init(HEAD, Class::BonePos, root, [0.0, 0.0, 0.0, 1.0]);
    c.set_vec(HEAD + 0x2c, [0.0; 4]);
    c.set_u32(HEAD + 0x3c, body);
    c.set_u32(HEAD + 0x40, HEAD_ELEMENT);
    c.ivec_init(FACING, root, [0, facing_units(facing), 0]);
    c.std_mat_init(FACES, root, f.parts_mat, PLACE, FACING, f.parts_scale);

    let body = c.h.api.as_deref().map_or(0, |a| a.chr_handle(summoner));
    c.set_u32(SUMMONER_BODY, body);
    c.vec_init(SUMMONER_PLACE, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
    let v = scale(c, summoner);
    c.vec_init(SUMMONER_SCALE, Class::Vec, root, v);
    c.ivec_init(SUMMONER_ANGLES, root, [0; 3]);
    c.std_mat_init(SUMMONER_MAT, root, FACES, SUMMONER_PLACE, SUMMONER_ANGLES, SUMMONER_SCALE);
    c.set_u8(SUMMONER_MAT + mat::ORDER, 1);

    c.ivec_init(SPIN, root, [0; 3]);
    c.vec_init(RISING_SCALE, Class::Vec, root, [size[0], size[1], size[2], size[3] * 4.0]);
    c.vec_init(RISE, Class::Vec, root, [0.0, size[1] * -350.0, 0.0, 0.0]);
    c.node_init(RISEN, Class::SumVec, root);
    c.set_u32(RISEN + 0x2c, RISE);
    c.set_u32(RISEN + 0x30, OVER_IT);
    c.std_mat_init(RISES, root, f.parts_mat, RISEN, SPIN, RISING_SCALE);
    c.set_u8(RISES + mat::ORDER, 1);
    // (0xad8: the PS2's own clear of its picture.)
    if let Some(api) = c.h.api.as_deref_mut() {
        api.special_camera_pause(1);
    }
    let (task, event, camera) = if players(c) {
        (PLAYERS_EVENT_TASK, PLAYERS_EVENT, PLAYERS_CAMERA_TASK)
    } else {
        (EVENT_TASK, EVENT, CAMERA_TASK)
    };
    c.task_add(task, EVENT_JOB, event);
    c.task_add_to(CAMERA_TAG, camera, CAMERA_JOB, camera);
    c.set_u32(VIEW, 0);
    if brief(c) {
        c.chr_init(SUMMONER, root, u32::from(summoner), 0);
        c.set_u32(VIEW, 0x3c);
    }
}

/// The stop (1000c0e0): the effect's own bodies let go, the aeon and its summoner drawn where they are again.
pub fn stop(c: &mut Ctx) {
    let own = [RISING, CHAINS[0], CHAINS[1]].map(|n| c.u32(n));
    let held = [AEON, SUMMONER_BODY].map(|n| c.u32(n));
    let aeon = c.u32(FILE.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        for body in own.into_iter().filter(|&b| b != 0) {
            api.free_effect_body(body);
        }
        for body in held {
            api.set_org(body, None);
        }
        api.motion_flag(aeon);
        api.end_motion(aeon, 0);
    }
    c.eg.orgs.clear();
}

pub fn ready(c: &mut Ctx) {
    c.run_with_camera(CAMERA_TAG, CAMERA_ROOTS);
}

pub fn draw(c: &mut Ctx) {
    c.draw_with_camera(CAMERA_TAG, |_| ());
}

pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        EVENT_JOB => event_job(c, task, d),
        CAMERA_JOB => camera_job(c, task, d),
        SECOND_VIEW_JOB => second_view_job(c, task, d),
        _ => return false,
    }
    true
}

/// Sound `index` stood by as the effect's stream `n`.
fn streams(c: &mut Ctx, index: u32, n: i32) {
    let record = relocate::oef2_get(&c.e.space, sounds_table(c), 6, index);
    let sound = sdk::EffectSound::of(&c.e.space, record);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.sound_stream(sound, n);
    }
}

/// Sound `index` in a matrix, heard wherever it is. (The file waits here until its sounds are read; the port's always are.)
fn sounds(c: &mut Ctx, n: u32, matrix: u32, index: u32) {
    let (f, table) = (FILE, sounds_table(c));
    c.se_init(n, f.roots[0], matrix, f.parts_place, table, index);
    c.set_u32(n + 0x2c, 7);
    c.set_u32(n + 0x30, 0);
}

fn vibrates(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, sounds_table(c), 5, 0);
    let bytes = sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

/// A body plays its motion `n` at once (100094..: 0x94 and 0xa78).
fn plays(c: &mut Ctx, body: u32, n: u32) {
    let handle = c.u32(body);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.own_body_motion(handle, n);
        api.chr_motion_blend(handle, 0);
    }
}

/// A body drawn by the matrix at `at`.
fn drawn_by(c: &mut Ctx, body: u32, at: u32) {
    let handle = c.u32(body);
    let m = c.mat(at);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_org(handle, Some(m));
    }
    c.eg.orgs.retain(|o| o.0 != handle);
    c.eg.orgs.push((handle, at));
}

/// A body of the effect's own, kept at `at`, without a shadow.
fn own_body(c: &mut Ctx, at: u32, model: u16) {
    let handle = c.h.api.as_deref_mut().map_or(0, |api| {
        let handle = api.effect_body(model);
        api.set_shadow_type(handle, 0);
        api.chr_motion_stop(handle);
        api.set_chr_clip(handle, false);
        handle
    });
    c.set_u32(at, handle);
}

fn set_xyz(c: &mut Ctx, n: u32, v: [f32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_f32(n + node::VALUE + 4 * k as u32, v);
    }
}

fn add(c: &mut Ctx, at: u32, by: f32) {
    let v = c.f32(at);
    c.set_f32(at, v + by);
}

/// How the rise quickens from now on, and at what it starts.
fn rises_by(c: &mut Ctx, d: u32, now: f32, more: f32) {
    c.set_f32(d + event::FASTER_YET + Y, more);
    c.set_f32(d + event::FASTER + Y, now);
}

/// The ground's light: part `index`, in place of the one there.
fn ground_light(c: &mut Ctx, d: u32, index: u32) {
    let [_, _, matrix, part] = event::GROUND.map(|n| d + n);
    c.part_in(part, matrix, index);
}

/// What happens (10009520).
fn event_job(c: &mut Ctx, task: u32, d: u32) {
    let frames = c.u32(d + event::FRAMES).wrapping_add(1);
    c.set_u32(d + event::FRAMES, frames);
    for at in [event::SINCE, event::TIME] {
        add(c, d + at, FRAME_TIME);
    }
    // (A state that goes on to the next in the same frame.)
    while event_step(c, task, d) {}
}

/// One state; whether the next one runs in the same frame.
fn event_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let f = FILE;
    let root = f.roots[0];
    let state = c.u32(d + event::STATE);
    let frames = c.u32(d + event::FRAMES) as i32;
    let time = c.f32(d + event::TIME);
    let [ground, ground_scale, ground_mat, ground_part] = event::GROUND.map(|n| d + n);
    let goes = |c: &mut Ctx, state: u32| c.set_u32(d + event::STATE, state);
    let short = c.h.api.as_deref().is_some_and(|a| a.hide_switch());
    match state {
        0 if brief(c) => {
            is_there(c, d);
            goes(c, 0x39);
            return true;
        }
        0 => {
            vibrates(c, u32::from(short));
            goes(c, 100);
            return true;
        }
        100 => {
            sounds(c, FIRST_SOUND, SUMMONER_MAT, 1);
            c.set_u32(d + event::FRAMES, 0);
            goes(c, 0x65);
        }
        0x65 if 0x3c <= frames => {
            c.set_f32(d + event::SINCE, 0.0);
            goes(c, 0x5a);
            return true;
        }
        // The ground lights up where it will come.
        0x5a => {
            summoner_shows(c, false);
            set_xyz(c, SUMMONER_PLACE, [100.0, 0.0, -50.0]);
            let at = c.vec(OVER_IT + node::VALUE);
            c.vec_init(ground, Class::Vec, root, at);
            c.vec_init(ground_scale, Class::Vec, root, [1.0, 1.0, 1.0, 0.9]);
            c.std_mat_init(ground_mat, root, f.parts_mat, ground, f.parts_angles, ground_scale);
            ground_light(c, d, 4);
            let heard = if players(c) { f.parts_mat } else { ground_mat };
            sounds(c, DOWN_SOUND, heard, 6);
            goes(c, 0x5b);
            c.set_u32(VIEW, 0x5a);
            return true;
        }
        0x5b if 2.2 <= c.f32(d + event::SINCE) => {
            comes(c, d);
            goes(c, 0x14);
            return true;
        }
        0x14 => {
            let at = [d + event::COUNT, d + event::TIME];
            let table = sounds_table(c);
            summon_scene::model_climbs(c, d, at, RISES, table);
            if 0x2c < frames {
                at_the_summoner(c);
                c.set_f32(d + event::TIME, 0.0);
                c.set_u32(d + event::FRAMES, 0);
                for k in 0..4 {
                    c.omd_end(d + 0x924 + k * 0x28);
                }
                TRAILS.end(c);
                goes(c, 0x1e);
            }
        }
        0x1e => goes(c, 0x1f),
        0x1f if 7 <= frames => {
            c.set_f32(RISE + Y, 0.0);
            rises_by(c, d, 0.0, 0.0);
            let at = c.vec(PLACE_KEPT);
            c.set_vec(ground + node::VALUE, at);
            c.set_f32(ground_scale + W, 0.2);
            add(c, ground + Y, -7.5);
            c.part_free(ground_part);
            ground_light(c, d, 1);
            sounds(c, OUT_SOUNDS[0], ground_mat, 7);
            streams(c, 8, 0);
            sounds(c, OUT_SOUNDS[1], ground_mat, 2);
            goes(c, 0x20);
            c.set_u32(VIEW, 100);
        }
        0x20 => {
            let spin = d + event::SPINS + Y;
            let turns = c.u32(spin);
            if 0 <= turns as i32 {
                c.set_u32(spin, turns.wrapping_sub(0x40));
                return false;
            }
            if frames == 0x77 {
                hangs(c, d);
            }
            if frames < 0x78 {
                return false;
            }
            if c.u32(ground_part + 0xe8) & 4 == 0 {
                c.part_free(ground_part);
            }
            sounds(c, HANGS_SOUND, ground_mat, 3);
            c.set_f32(d + event::TIME, 0.0);
            goes(c, 0x28);
            return true;
        }
        0x28 if 1.3 <= time => {
            chains_out(c, d);
            c.set_u32(VIEW, 0x1e);
            goes(c, 0x32);
            return true;
        }
        0x32 => {
            let chain = c.u32(CHAINS[0]);
            if c.h.api.as_deref().is_some_and(|a| a.wait_motion(chain) != 0) {
                return false;
            }
            if short {
                goes(c, 0x36);
            } else {
                c.set_u32(d + event::FRAMES, 0);
                goes(c, 0x33);
            }
        }
        0x33 => {
            if frames == 1 {
                c.set_u32(VIEW, 0x28);
                chain_pulls(c, d, 1);
            }
            if 2 <= frames {
                falls_back(c);
                c.part_free(ground_part);
                ground_light(c, d, 3);
                c.set_f32(d + event::TIME, 0.0);
                c.set_u32(d + event::COUNT, event::SPARKS);
                sounds(c, PULL_SOUNDS[0], ground_mat, 5);
                sounds(c, PULL_SOUNDS[1], ground_mat, 8);
                streams(c, 9, 1);
                c.set_u32(d + event::FRAMES, 0);
                goes(c, 0x34);
                return true;
            }
        }
        0x34 => {
            sparks(c, d, true);
            if 0x1e <= frames {
                falls_back(c);
                c.set_u32(VIEW, 0x32);
                chain_pulls(c, d, 0);
                c.set_f32(d + event::TIME, 0.0);
                c.set_u32(d + event::COUNT, event::SPARKS);
                c.set_u32(d + event::FRAMES, 0);
                goes(c, 0x35);
                return true;
            }
        }
        0x35 => {
            sparks(c, d, false);
            if 0x1e <= frames {
                goes(c, 0x36);
                return true;
            }
        }
        // The aeon itself.
        0x36 => {
            c.set_u32(VIEW, 0x3c);
            let aeon = c.u32(f.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_visible(aeon, 2, 1);
            }
            plays(c, AEON, AEON_OUT);
            drawn_by(c, AEON, AEON_MAT + mat::ROWS);
            for chain in CHAINS {
                let handle = c.u32(chain);
                c.eg.orgs.retain(|o| o.0 != handle);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.free_effect_body(handle);
                }
                c.set_u32(chain, 0);
            }
            c.set_f32(d + event::TIME, 0.0);
            c.set_u32(d + event::FRAMES, 0);
            goes(c, 0x37);
        }
        0x37 => {
            for k in 0..2 {
                c.unlink(d + event::END_MATS + k * 0x14c);
                c.part_free(d + event::END_LIGHTS + k * 0x100);
            }
            if !short {
                for k in 0..event::SPARKS {
                    c.unlink(d + event::SPARK_MATS + k * 0x14c);
                    c.part_free(d + event::SPARK_PARTS + k * 0x100);
                }
            }
            c.set_f32(ground_scale + W, f32::from_bits(0x3eb3_3333));
            add(c, ground + Y, -2.0);
            c.part_free(ground_part);
            ground_light(c, d, 2);
            hangs_on_the_aeon(c, d);
            sounds(c, LAST_SOUNDS[0], ground_mat, 4);
            sounds(c, LAST_SOUNDS[1], ground_mat, 9);
            streams(c, 0, 0);
            log::trace!(
                "Ego effect {}: texture 0xc of the first table cued (0x378) is the renderer's",
                c.e.magic
            );
            c.set_u32(d + event::FRAMES, 0);
            c.set_f32(d + event::TIME, 0.0);
            goes(c, 0x39);
            return true;
        }
        0x39 if 1.2 <= time => {
            goes(c, 0x3a);
            c.set_u32(VIEW, 0x46);
            return true;
        }
        0x3a if f32::from_bits(0x408e_6666) <= time => {
            c.set_f32(d + event::FASTER + Z, f32::from_bits(0xbecc_cccd));
            c.set_f32(d + event::FASTER + Y, -1.0);
            goes(c, 0x46);
        }
        0x46 => {
            let aeon = c.u32(AEON);
            if let Some(m) = c.h.et.as_deref_mut() {
                m.bind_effects_on(aeon);
            }
            goes(c, 0x47);
            c.set_u32(VIEW, 0x50);
            c.set_f32(d + event::TIME, 0.0);
        }
        0x47 if 0xb2 <= frames => {
            c.set_u32(VIEW, 0x6e);
            plays(c, AEON, AEON_STANDS);
            if brief(c) {
                sounds(c, STANDS_SOUND, ground_mat, 2);
            } else {
                sounds(c, STANDS_SOUND, f.parts_mat, 0);
            }
            goes(c, 0x50);
            c.set_u32(d + event::FRAMES, 0);
        }
        0x50 if 0x7e <= frames => {
            goes(c, OVER + 1);
            c.set_u32(VIEW, OVER);
            let aeon = c.u32(AEON);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.chr_motion_stop(aeon);
            }
            c.unlink(SUMMONER);
            c.chr_end(SUMMONER);
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

/// 0601's start (10008f50's states 0x36 to 0x38): what rises with the aeon out of the ground already, its light, hung on it.
fn is_there(c: &mut Ctx, d: u32) {
    let f = FILE;
    let root = f.roots[0];
    let [ground, ground_scale, ground_mat, _] = event::GROUND.map(|n| d + n);
    own_body(c, RISING, RISING_MODEL);
    drawn_by(c, RISING, RISES + mat::WORLD);
    // (Hidden while its matrix is given, 0x404.)
    set_xyz(c, SUMMONER_PLACE, [100.0, 0.0, -50.0]);
    plays(c, RISING, COMES);
    c.vec_init(d + event::FASTER, Class::AddVec, RISE, [0.0, 3.0, 0.0, 0.0]);
    let aeon = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_visible(aeon, 2, 1);
    }
    plays(c, AEON, AEON_OUT);
    drawn_by(c, AEON, AEON_MAT + mat::ROWS);
    let size = c.f32(AEON_SCALE + W);
    c.set_f32(AEON_SCALE + W, size * 4.0);
    let p = c.vec(PLACE_KEPT);
    c.vec_init(ground, Class::Vec, root, [p[0], p[1] - 3.5, p[2], p[3]]);
    c.vec_init(ground_scale, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3eb3_3333)]);
    c.std_mat_init(ground_mat, root, f.parts_mat, ground, f.parts_angles, ground_scale);
    ground_light(c, d, 2);
    hangs_on_the_aeon(c, d);
    sounds(c, LAST_SOUNDS[0], ground_mat, 0);
    sounds(c, LAST_SOUNDS[1], ground_mat, 1);
    c.set_u32(d + event::FRAMES, 0);
    c.set_f32(d + event::TIME, 0.0);
}

/// The summoner into the picture, or out of it.
fn summoner_shows(c: &mut Ctx, shown: bool) {
    let actor = c.u32(SUMMONER + FLAGS) & 1 != 0;
    let (slot, body) = (c.u32(SUMMONER + SLOT) as u8, c.u32(SUMMONER + HANDLE));
    if let Some(api) = c.h.api.as_deref_mut() {
        if actor {
            api.hide_effect(body, !shown);
        } else {
            api.set_visible(slot, 2, u8::from(shown));
        }
    }
}

/// The summoner plays a motion.
fn summoner_moves(c: &mut Ctx, motion: u32) {
    let summoner = c.u8(FILE.targets);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(summoner, motion);
    }
}

/// It comes down spinning, faster and faster, two trails about it.
fn comes(c: &mut Ctx, d: u32) {
    own_body(c, RISING, RISING_MODEL);
    drawn_by(c, RISING, RISES + mat::WORLD);
    // (Hidden while its matrix is given, 0x404.)
    plays(c, RISING, COMES);
    c.node_init(d + event::SPINS, Class::AddIVec, SPIN);
    for (k, v) in [0, 0x400, 0].into_iter().enumerate() {
        c.set_u32(d + event::SPINS + node::VALUE + 4 * k as u32, v);
    }
    c.vec_init(d + event::FASTER, Class::AddVec, RISE, [0.0, 3.0, 0.0, 0.0]);
    let more = [0.0, f32::from_bits(0x3ee6_6667), 0.0, 0.0];
    c.vec_init(d + event::FASTER_YET, Class::AddVec, d + event::FASTER, more);
    TRAILS.init(c, [RISEN, RISES]);
    c.set_u32(d + event::COUNT, 0);
    c.set_u32(d + event::FRAMES, 0);
    c.set_f32(d + event::TIME, 0.0);
}

/// 200 over the ground where the aeon is to be.
fn at_the_summoner(c: &mut Ctx) {
    let f = FILE;
    let p = c.vec(f.parts_place + node::VALUE);
    set_xyz(c, RISE, [p[0], p[1] - 200.0, p[2]]);
    c.set_u32(RISEN + 0x30, f.parts_place);
    c.set_u32(RISES + mat::PARENT, HERE);
    c.set_u32(VIEW, 10);
    plays(c, RISING, UP);
}

/// It hangs in the ground; everyone but the aeon and its summoner out of the picture (the player's: the other side).
fn hangs(c: &mut Ctx, d: u32) {
    c.set_u32(VIEW, 0x14);
    c.unlink(d + event::SPINS);
    let by = c.f32(AEON_SCALE + Y) * 150.0;
    add(c, RISE + Y, -by);
    rises_by(c, d, 0.0, f32::from_bits(0xbc44_9ba6));
    plays(c, RISING, HANGING);
    let (aeon, summoner) = (c.u32(FILE.attacker) as u8, c.u8(FILE.targets));
    let players = players(c);
    if let Some(api) = c.h.api.as_deref_mut() {
        let list = api.battle_list(if players { 0xb } else { 0x10 });
        for slot in list.into_iter().filter(|&s| players || s != aeon && s != summoner) {
            api.set_visible(slot, 2, 0);
        }
    }
}

/// Two chains out of the ground, a quarter turn apart, a light at the end of each.
fn chains_out(c: &mut Ctx, d: u32) {
    let f = FILE;
    let root = f.roots[0];
    let [ground, ground_scale, ..] = event::GROUND.map(|n| d + n);
    c.unlink(d + event::FASTER_YET);
    c.set_f32(d + event::FASTER + Y, f32::from_bits(0xbf33_3333));
    let one = c.vec(f.parts_scale + node::VALUE);
    c.set_vec(ground_scale + node::VALUE, [one[0], one[1], one[2], 0.15]);
    add(c, ground + Y, 6.0);
    if players(c) && in_battle(c, 0x018b_0046) {
        add(c, ground + Y, -0.5);
    }
    ground_light(c, d, 6);
    let size = c.f32(AEON_SCALE + W);
    c.set_f32(AEON_SCALE + W, size * 4.0);
    c.vec_init(d + event::END_PLACE, Class::Vec, root, [0.0, -0.1, 205.0, 1.0]);
    c.vec_init(d + event::END_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.1]);
    for k in 0..2 {
        let chain = k as usize;
        let [place, sinks, angles] =
            [event::CHAIN_PLACES, event::CHAIN_SINKS, event::CHAIN_ANGLES].map(|n| d + n + k * 0x2c);
        own_body(c, CHAINS[chain], CHAIN_MODEL);
        let at = c.vec(PLACE_KEPT);
        c.vec_init(place, Class::Vec, root, at);
        c.node_init(sinks, Class::AddVec, place);
        set_xyz(c, sinks, [0.0, f32::from_bits(0xbe4c_cccd), 0.0]);
        let facing = c.u32(AEON_ANGLES + Y);
        c.ivec_init(angles, root, [0, facing.wrapping_sub(k * 0x4000).wrapping_add(0xa000), 0]);
        c.std_mat_init(CHAIN_MATS[chain], root, f.parts_mat, place, angles, AEON_SCALE);
        c.set_u8(CHAIN_MATS[chain] + mat::ORDER, 1);
        drawn_by(c, CHAINS[chain], CHAIN_MATS[chain] + mat::ROWS);
        plays(c, CHAINS[chain], CHAIN_OUT);
        c.std_mat_init(CHAIN_FROM[chain], root, f.parts_mat, PLACE, angles, f.parts_scale);
        let end = d + event::END_MATS + k * 0x14c;
        let nodes = [d + event::END_PLACE, f.parts_angles, d + event::END_SCALE];
        c.std_mat_init(end, root, CHAIN_FROM[chain], nodes[0], nodes[1], nodes[2]);
        c.part_in(d + event::END_LIGHTS + k * 0x100, end, 3);
    }
}

fn in_battle(c: &Ctx, label: u32) -> bool {
    c.h.api.as_deref().is_some_and(|a| a.battle_label() == label)
}

/// Chain `k` back where it came out, and pulling.
fn chain_pulls(c: &mut Ctx, d: u32, k: usize) {
    let at = c.vec(PLACE_KEPT);
    c.set_vec(d + event::CHAIN_PLACES + k as u32 * 0x2c + node::VALUE, at);
    plays(c, CHAINS[k], CHAIN_PULLS);
}

/// What rises as low again as it hung.
fn falls_back(c: &mut Ctx) {
    let y = c.f32(AEON_SCALE + Y) * -150.0;
    c.set_f32(RISE + Y, y);
}

/// Sparks along the chain that pulls, one every tenth of a second from its far end in: eight new ones along the second chain, then the
/// same along the first.
fn sparks(c: &mut Ctx, d: u32, new: bool) {
    let left = c.u32(d + event::COUNT);
    if left as i32 <= 0 || c.f32(d + event::TIME) < 0.1 {
        return;
    }
    let f = FILE;
    let root = f.roots[0];
    let k = left - 1;
    c.set_f32(d + event::TIME, 0.0);
    c.set_u32(d + event::COUNT, k);
    let [place, scale, angles] =
        [event::SPARK_PLACES, event::SPARK_SCALES, event::SPARK_ANGLES].map(|n| d + n + k * 0x2c);
    let (matrix, part) = (d + event::SPARK_MATS + k * 0x14c, d + event::SPARK_PARTS + k * 0x100);
    let at = [0.0, 0.0, k as f32 * 18.0 + 70.0, 1.0];
    let one = c.vec(f.parts_scale + node::VALUE);
    let size = (random_unit(c) - 0.99) * 0.05 + 0.05;
    let turned = [0, random(c) & 0xffff, 0];
    if new {
        c.vec_init(place, Class::Vec, root, at);
        c.vec_init(scale, Class::Vec, root, [one[0], one[1], one[2], size]);
        c.ivec_init(angles, root, turned);
        c.std_mat_init(matrix, root, CHAIN_FROM[1], place, angles, scale);
        c.set_u8(matrix + mat::ORDER, 1);
    } else {
        c.set_vec(place + node::VALUE, at);
        c.set_vec(scale + node::VALUE, [one[0], one[1], one[2], size]);
        for (i, v) in turned.into_iter().enumerate() {
            c.set_u32(angles + node::VALUE + 4 * i as u32, v);
        }
        c.set_u32(matrix + mat::PARENT, CHAIN_FROM[0]);
        c.part_free(part);
    }
    c.part_in(part, matrix, 0);
}

/// What rose hangs from the aeon's own head now.
fn hangs_on_the_aeon(c: &mut Ctx, d: u32) {
    let f = FILE;
    c.std_mat_init(HANGS, f.roots[0], f.parts_mat, HEAD, AEON_ANGLES, f.parts_scale);
    c.set_u32(RISES + mat::PARENT, HANGS);
    c.set_u32(SPIN + Y, 0);
    c.set_f32(d + event::FASTER + Y, 0.0);
    let s = c.vec(AEON_SCALE + node::VALUE);
    set_xyz(c, RISE, [s[0] * 2.0, s[1] * -317.0, s[2] * 15.0]);
    c.set_u32(RISEN + 0x30, f.parts_place);
    plays(c, RISING, PULLED);
}

/// The camera's tools: a view is a point in a matrix it looks from, and one it looks to.
fn looks(c: &mut Ctx, d: u32, to: (u32, [f32; 3]), from: (u32, [f32; 3])) {
    c.set_u32(CAMERA + camera::FOCUS_MATRIX, to.0);
    set_xyz(c, d + shot::FOCUS, to.1);
    c.set_u32(CAMERA + camera::EYE_MATRIX, from.0);
    set_xyz(c, d + shot::EYE, from.1);
}

fn camera_does(c: &mut Ctx, f: impl FnOnce(&mut dyn sdk::EffectApi, u32)) {
    let handle = c.u32(CAMERA + camera::HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        f(api, handle);
    }
}

fn shakes(c: &mut Ctx, by: f32) {
    if let Some(api) = c.h.api.as_deref_mut() {
        api.screen_offset(by.to_bits(), by.to_bits());
    }
}

/// Where the eye is as it comes nearer: `LEFT` of the way still to go.
fn nears(c: &mut Ctx, d: u32, keeps: f32) {
    let left = c.f32(d + shot::LEFT);
    c.set_f32(d + shot::EYE + Y, -40.0 - (1.0 - left) * 20.0);
    c.set_f32(d + shot::EYE + Z, (1.0 - left) * 40.0 + 30.0);
    c.set_f32(d + shot::LEFT, left * keeps);
}

/// The blur about the aeon's head on its way to a strength, and maybe a size, by `fast` of it a frame.
fn head_blurs(c: &mut Ctx, strength: f32, size: Option<f32>, fast: f32) {
    let flags = c.u32(HEAD_BLUR + blur::FLAGS) | blur::ON | blur::EASED;
    c.set_u32(HEAD_BLUR + blur::FLAGS, flags);
    c.set_f32(HEAD_BLUR + blur::COLOUR_TO + 0xc, strength);
    if let Some(size) = size {
        c.set_f32(HEAD_BLUR + blur::SIZE_TO, size);
    }
    for at in blur::FAST {
        c.set_f32(HEAD_BLUR + at, fast);
    }
}

const WHITE: [f32; 3] = [128.0; 3];

/// The camera's script (10008490).
fn camera_job(c: &mut Ctx, task: u32, d: u32) {
    let frames = c.u32(d + shot::FRAMES).wrapping_add(1);
    c.set_u32(d + shot::FRAMES, frames);
    add(c, d + 0x18, FRAME_TIME);
    add(c, d + shot::TIME, FRAME_TIME);
    let time = c.f32(d + shot::TIME);
    let view = c.u32(VIEW);
    let (focus_y, eye_y) = (d + shot::FOCUS + Y, d + shot::EYE + Y);
    let ease = CAMERA + camera::EASE;
    let next = |c: &mut Ctx, view: u32| c.set_u32(VIEW, view + 1);
    if brief(c) && matches!(view, 0x3c | 0x3d) {
        if view == 0x3c {
            brief_starts(c, d);
        } else {
            camera_blurs(c, d);
        }
        return next(c, view);
    }
    match view {
        OVER => {
            c.unlink(HEAD_BLUR);
            c.unlink(d + shot::BLUR);
            c.item_remove(task);
        }
        0 => {
            camera_starts(c, d);
            c.set_u32(d + shot::FRAMES, 0);
            next(c, view);
        }
        1 => {
            add(c, focus_y, 50.0);
            add(c, d + shot::EYE + Z, -600.0);
            if 0x28 <= frames {
                c.set_u32(CAMERA + camera::FOCUS_MATRIX, SUMMONER_MAT);
                let y = c.f32(OVER_IT + Y) * 1000.0;
                c.set_f32(focus_y, y);
                c.set_f32(ease, f32::from_bits(0x3b44_9ba6));
                next(c, view);
            }
        }
        0x51 => next(c, view),
        10 | 0xb => {
            if view == 10 {
                if let Some(api) = c.h.api.as_deref_mut() {
                    let groups = api.map_groups() | 4;
                    api.set_map_groups(groups);
                }
                let y = c.u32(d + shot::EYE_ANGLES + Y).wrapping_sub(0x4000);
                c.set_u32(d + shot::EYE_ANGLES + Y, y);
                c.set_u32(CAMERA + camera::FOCUS_MATRIX, FACES);
                set_xyz(c, d + shot::FOCUS, [0.0, -5.0, 0.0]);
                c.set_f32(d + shot::EYE + node::VALUE, 0.0);
                c.set_f32(ease, 1.0);
                camera_does(c, |api, handle| {
                    api.camera_set_distance(handle, 330.0);
                    api.camera_set_roll(handle, 0.0);
                });
                c.set_f32(d + shot::LEFT, 1.0);
                c.set_f32(d + shot::SHAKES, 30.0);
                c.set_f32(d + shot::TIME, 0.0);
                c.set_f32(d + shot::BLUR_SIZE, 1.0);
                c.set_u8(d + shot::BLUR_STRENGTH, 0x55);
            }
            let root = d + shot::EYE_ANGLES;
            c.node_init(d + shot::EYE_TURNS, Class::AddIVec, root);
            for k in 0..3 {
                c.set_u32(d + shot::EYE_TURNS + node::VALUE + 4 * k, 0);
            }
            c.set_u32(CAMERA + camera::EYE_MATRIX, d + shot::EYE_MAT);
            next(c, 0xb);
            nears(c, d, 0.85);
        }
        0x14 => {
            camera_does(c, |api, handle| api.camera_set_distance(handle, 650.0));
            looks(c, d, (HERE, [0.0, -50.0, 0.0]), (HERE, [0.0, -55.0, 70.0]));
            c.set_f32(ease, 1.0);
            c.set_u8(d + shot::BLUR_STRENGTH, 0x70);
            c.set_u32(d + shot::BLUR_HELD, 1);
            next(c, view);
        }
        0x1e => {
            looks(c, d, (HERE, [0.0, -10.0, 0.0]), (AEON_MAT, [0.0, -7500.0, -45000.0]));
            c.set_f32(ease, 1.0);
            c.set_u8(d + shot::BLUR_STRENGTH, 1);
            c.set_u32(d + shot::BLUR_HELD, 0);
            c.set_f32(d + shot::LEFT, 20.0);
            camera_does(c, |api, handle| {
                api.camera_screen_offset(handle, 20.0, 0.0);
                api.camera_set_distance(handle, 850.0);
            });
            next(c, view);
        }
        0x1f => {
            let left = c.f32(d + shot::LEFT) - 0.5;
            c.set_f32(d + shot::LEFT, left);
            camera_does(c, |api, handle| api.camera_screen_offset(handle, left, 0.0));
        }
        0x28 => {
            looks(c, d, (CHAIN_FROM[1], [-100.0, 0.0, 120.0]), (CHAIN_FROM[1], [30.0, -10.0, 160.0]));
            c.set_f32(ease, 1.0);
            c.set_u32(d + shot::BLUR_HELD, 0);
            shakes(c, 0.0);
            next(c, view);
        }
        0x29 | 0x33 => add(c, d + shot::FOCUS + Z, -4.0),
        0x32 => {
            looks(c, d, (CHAIN_FROM[0], [100.0, 0.0, 100.0]), (CHAIN_FROM[0], [-30.0, -10.0, 160.0]));
            c.set_f32(ease, 1.0);
            next(c, view);
        }
        0x3c | 0x3d => {
            if view == 0x3c {
                vibrates(c, 2);
            }
            behind_its_head(c, d);
            next(c, 0x3d);
        }
        0x3e => {
            add(c, focus_y, -0.5);
            next(c, view);
        }
        0x3f | 0x40 => {
            if view == 0x3f {
                c.set_u32(HEAD_BLUR + blur::HELD, 0);
                let [r, g, b] = WHITE;
                c.set_vec(HEAD_BLUR + blur::COLOUR, [r, g, b, 0.0]);
                c.set_vec(HEAD_BLUR + blur::COLOUR_TO, [r, g, b, 0.0]);
                c.set_f32(HEAD_BLUR + blur::SIZE, 1.0);
                head_blurs(c, 78.0, Some(f32::from_bits(0x3f79_999a)), 0.05);
                next(c, view);
                add(c, focus_y, -0.5);
            }
            add(c, focus_y, -0.5);
        }
        0x46 => {
            let own = d + shot::OWN_MAT;
            c.set_u32(own + mat::PARENT, FILE.parts_mat);
            c.set_u32(own + mat::PLACE_NODE, HEAD);
            c.set_f32(focus_y, 0.0);
            set_xyz(c, d + shot::EYE, [30.0, -20.0, -80.0]);
            c.set_f32(d + shot::TIME, 0.0);
            next(c, view);
        }
        0x47 if 2.0 <= time => {
            if players(c) {
                summoner_shows(c, true);
                summoner_moves(c, 0xb8);
                second_view_starts(c, d + second::TASK);
            }
            next(c, view);
        }
        0x50 => {
            for k in 0..3 {
                c.set_f32(HEAD_BLUR + blur::COLOUR_TO + 4 * k, WHITE[k as usize]);
            }
            head_blurs(c, 0.0, None, 0.05);
            next(c, view);
        }
        0x5a => {
            c.set_u8(d + shot::BLUR_STRENGTH, 1);
            camera_does(c, |api, handle| api.camera_set_distance(handle, 650.0));
            looks(c, d, (RISES, [0.0, 90000.0, 0.0]), (HERE, [35.0, -520.0, 35.0]));
            c.set_f32(ease, 1.0);
            next(c, view);
        }
        0x5b => {
            let flags = c.u32(COLOURS + 0xac) | 1;
            c.set_u32(COLOURS + 0xac, flags);
            colours_to(c, COLOURS, 0.5);
            c.set_f32(COLOURS + 0x9c, 0.02);
            c.set_f32(COLOURS + 0xa0, 0.0);
            c.set_f32(ease, 0.2);
            c.set_f32(d + shot::TIME, 0.0);
            camera_does(c, |api, handle| api.camera_set_roll(handle, f32::from_bits(0x3ef1_463b)));
            c.set_f32(d + shot::BLUR_SIZE, f32::from_bits(0x3f73_3333));
            next(c, view);
        }
        0x5c => {
            add(c, eye_y, 2.2);
            if 2.0 <= time {
                c.set_u8(d + shot::BLUR_STRENGTH, ((time - 2.0) * 37.0) as i32 as u8);
                if 3.0 <= time {
                    next(c, view);
                }
            }
        }
        100 | 0x65 => {
            if view == 100 {
                // (In one battle it faces the other way.)
                if !players(c) && in_battle(c, 0x24b_0005) {
                    c.set_u32(d + shot::EYE_ANGLES + Y, 0);
                }
                next(c, view);
            }
            nears(c, d, 0.9);
            turns_more(c, d);
            let strength = c.u8(d + shot::BLUR_STRENGTH);
            if 2 < strength {
                let by = (random_unit(c) - f32::from_bits(0x3fbe_b852)) * c.f32(d + shot::SHAKES);
                shakes(c, by);
                c.set_u8(d + shot::BLUR_STRENGTH, (f32::from(strength) * 0.98) as i32 as u8);
                let less = c.f32(d + shot::SHAKES) * 0.9;
                c.set_f32(d + shot::SHAKES, less);
                return;
            }
            shakes(c, 0.0);
            c.set_u8(d + shot::BLUR_STRENGTH, 1);
            next(c, 0x65);
            if 0x7f < turns_more(c, d) {
                next(c, 0x66);
            }
        }
        0x66 if 0x7f < turns_more(c, d) => next(c, view),
        0x6e => {
            camera_does(c, |api, handle| api.camera_set_distance(handle, 1024.0));
            shakes(c, 0.0);
            looks(c, d, (HERE, [0.0, -70.0, 0.0]), (FACES, [50.0, -150.0, -100.0]));
            c.set_f32(ease, 0.1);
            colours_to(c, COLOURS, 1.0);
            c.colour_ramp_end(COLOURS, 0.01, 1.0);
            next(c, view);
        }
        0x6f | 0x70 => {
            if view == 0x6f {
                c.set_f32(HEAD_BLUR + blur::COLOUR + 0xc, 32.0);
                for k in 0..3 {
                    c.set_f32(HEAD_BLUR + blur::COLOUR_TO + 4 * k, WHITE[k as usize]);
                }
                c.set_f32(HEAD_BLUR + blur::SIZE, f32::from_bits(0x3f59_999a));
                head_blurs(c, 60.0, Some(f32::from_bits(0x3f78_51ec)), 0.1);
                if brief(c) {
                    c.set_u8(d + shot::BLUR_STRENGTH, 0);
                }
                c.set_u32(d + shot::FRAMES, 0);
                next(c, view);
            } else if 0x4a < frames {
                head_blurs(c, 0.0, Some(0.9), f32::from_bits(0x3d88_8889));
                c.set_u32(d + shot::FRAMES, 0);
                next(c, view);
            }
        }
        _ => {}
    }
}

/// The eye turns about the aeon a little faster each frame; by how much now.
fn turns_more(c: &mut Ctx, d: u32) -> i32 {
    let at = d + shot::EYE_TURNS + Y;
    let v = c.u32(at).wrapping_add(1);
    c.set_u32(at, v);
    v as i32
}

/// The camera, the blurs and the scene's colours (black at first); the summoner alone in the picture, before a sky far away.
fn camera_starts(c: &mut Ctx, d: u32) {
    let f = FILE;
    let colours_root = CAMERA_ROOTS[1];
    let (aeon, summoner) = (c.u32(f.attacker) as u8, u32::from(c.u8(f.targets)));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_speed(aeon, 0x100);
    }
    camera_taken(c, d);
    camera_blurs(c, d);
    if let Some(api) = c.h.api.as_deref_mut() {
        let groups = api.map_groups() & !4;
        api.set_map_groups(groups);
    }
    c.colour_init(COLOURS, colours_root);
    let [focus, eye] = if players(c) { [-12000.0, -5000.0] } else { [-15000.0, -7000.0] };
    looks(c, d, (SUMMONER_MAT, [0.0, focus, 0.0]), (SUMMONER_MAT, [4000.0, eye, -10000.0]));
    colours_to(c, COLOURS, 0.0);
    c.colour_ramp(COLOURS, 0.02);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_visible(aeon, 1, 1);
        api.set_visible(aeon, 2, 0);
        api.shadow_part(aeon, 0);
    }
    c.chr_init(SUMMONER, f.roots[0], summoner, 0);
    summoner_held(c);
    let body = c.u32(SUMMONER + HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.cloth_reset(body);
    }
    if players(c) {
        summoner_moves(c, 0xb9);
    }
}

/// The camera's matrix, its eye and focus, the effect's camera taken from the battle.
fn camera_taken(c: &mut Ctx, d: u32) {
    let f = FILE;
    let camera_root = CAMERA_ROOTS[0];
    c.ivec_init(d + shot::EYE_ANGLES, camera_root, [0; 3]);
    let eye_mat = d + shot::EYE_MAT;
    c.std_mat_init(eye_mat, camera_root, FACES, f.parts_place, d + shot::EYE_ANGLES, f.parts_scale);
    c.set_u8(eye_mat + mat::ORDER, 1);
    for n in [shot::EYE, shot::FOCUS] {
        c.node_init(d + n, Class::Vec, camera_root);
        c.set_f32(d + n + W, 1.0);
    }
    let (focus, eye) = ([RISES, d + shot::FOCUS], [f.parts_mat, d + shot::EYE]);
    summon_scene::camera_mat_init(c, CAMERA, camera_root, focus, eye);
    let handle = c.h.api.as_deref_mut().map_or(0, |api| {
        api.special_camera_pause(1);
        let handle = api.camera_get(1, 0, 7);
        api.camera_move_stop(handle, 0);
        api.camera_move_stop(handle, 1);
        handle
    });
    c.set_u32(CAMERA + camera::HANDLE, handle);
    c.set_f32(CAMERA + camera::EASE, 1.0);
    camera_does(c, |api, handle| api.camera_set_distance(handle, 900.0));
}

/// The blur of the whole picture and the one about the aeon's head.
fn camera_blurs(c: &mut Ctx, d: u32) {
    let f = FILE;
    c.node_init(d + shot::BLUR, Class::EgdBlur, f.roots[1]);
    c.set_u32(d + shot::BLUR_HELD, 0);
    c.set_f32(d + shot::BLUR_SIZE, 1.0);
    c.set_u8(d + shot::BLUR_STRENGTH, 0x30);
    c.node_init(HEAD_BLUR, Class::EgdBlur2, f.roots[1]);
    for (at, v) in
        [(blur::MATRIX, f.parts_mat), (blur::ABOUT, HEAD), (blur::HELD, 0), (blur::FLAGS, blur::EASED)]
    {
        c.set_u32(HEAD_BLUR + at, v);
    }
}

/// The summoner drawn by a matrix of the effect's.
fn summoner_held(c: &mut Ctx) {
    drawn_by(c, SUMMONER + HANDLE, SUMMONER_MAT + mat::WORLD);
    let flags = c.u16(SUMMONER + FLAGS) | 0x10;
    c.set_u16(SUMMONER + FLAGS, flags);
    c.set_u32(SUMMONER + 0x4c, SUMMONER_MAT);
}

/// The camera behind the aeon's head.
fn behind_its_head(c: &mut Ctx, d: u32) {
    let f = FILE;
    let own = d + shot::OWN_MAT;
    c.std_mat_init(own, CAMERA_ROOTS[0], HERE, f.parts_place, AEON_ANGLES, f.parts_scale);
    c.set_u32(d + shot::EYE_MAT + mat::ANGLE_NODE, AEON_ANGLES);
    let eye = match players(c) {
        false => [30.0, -70.0, -150.0],
        true if in_battle(c, 0x0205_0000) => [30.0, -90.0, -70.0],
        true => [30.0, -70.0, -200.0],
    };
    looks(c, d, (own, [0.0, 30.0, 0.0]), (FACES, eye));
    c.set_f32(CAMERA + camera::EASE, 1.0);
}

/// 0601's: the camera behind the aeon's head at once, the scene dim, the foes out of the picture.
fn brief_starts(c: &mut Ctx, d: u32) {
    let f = FILE;
    let aeon = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_speed(aeon, 0x100);
    }
    vibrates(c, 2);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_visible(aeon, 1, 1);
        api.set_visible(aeon, 2, 0);
        api.shadow_part(aeon, 0);
    }
    summoner_held(c);
    camera_taken(c, d);
    c.colour_init(COLOURS, CAMERA_ROOTS[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 1.0);
    behind_its_head(c, d);
    if let Some(api) = c.h.api.as_deref_mut() {
        for slot in api.battle_list(0xb) {
            api.set_visible(slot, 2, 0);
        }
    }
}

/// The whole picture's two rectangles.
const WHOLE: [i32; 4] = [0, 0, 512, 416];

/// 10008580: a camera of its own on the second screen slot, before the picture's one, that turns about the summoner.
fn second_view_starts(c: &mut Ctx, d: u32) {
    let root = CAMERA_ROOTS[0];
    c.task_add(d, SECOND_VIEW_JOB, d);
    let handle = c.h.api.as_deref_mut().map_or(0, |api| {
        let handle = api.camera_open(1, 1, 7);
        for slot in 0..2 {
            api.screen_slot(slot, true, slot as u8);
        }
        for slot in 0..2 {
            api.screen_rectangles(slot, WHOLE, slot);
        }
        api.screen_trail(0x28, 0x14);
        handle
    });
    c.set_u32(d + second::HANDLE, handle);
    let [place, scale, angles, matrix] =
        [second::PLACE, second::SCALE, second::ANGLES, second::MATRIX].map(|n| d + n);
    c.vec_init(place, Class::Vec, root, [1.0, -15.0, 0.0, 1.0]);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, 1000.0]);
    c.ivec_init(angles, root, [0x1000, 0xffff_f000, 0]);
    c.std_mat_init(matrix, root, SUMMONER_MAT, place, angles, scale);
    c.set_u8(matrix + mat::ORDER, 0);
    for (n, z) in [(second::EYE, -10.0), (second::FOCUS, 0.0)] {
        c.node_init(d + n, Class::RtPos2, root);
        c.set_vec(d + n + second::POINT, [0.0, 0.0, z, 1.0]);
        c.set_u32(d + n + second::BY, matrix);
    }
    c.set_u32(d + second::STATE, 0);
}

/// 10008440: it turns, its focus slipping aside, and is taken away again.
fn second_view_job(c: &mut Ctx, task: u32, d: u32) {
    let left = |c: &Ctx| c.u32(d + second::LEFT) as i32;
    let state = |c: &Ctx| c.u32(d + second::STATE);
    if state(c) == 0 {
        c.set_u32(d + second::STATE, 1);
        c.set_u32(d + second::LEFT, second::FRAMES);
    }
    if state(c) == 1 && left(c) <= 0 {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.screen_trail(0, 0x1e);
        }
        c.set_u32(d + second::STATE, OVER + 1);
        c.set_u32(d + second::LEFT, second::FRAMES);
    }
    let handle = c.u32(d + second::HANDLE);
    if state(c) == OVER + 1 && left(c) <= 0 {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.screen_slot(0, true, 0);
            api.screen_slot(1, false, 1);
            api.camera_free(handle);
        }
        c.item_remove(task);
        return;
    }
    let (eye, focus) = (c.vec(d + second::EYE + node::VALUE), c.vec(d + second::FOCUS + node::VALUE));
    if let Some(api) = c.h.api.as_deref_mut() {
        api.camera_set_vec(handle, 1, eye);
        api.camera_set_vec(handle, 0, focus);
    }
    let turned = c.u32(d + second::ANGLES + Y).wrapping_add(0x90);
    c.set_u32(d + second::ANGLES + Y, turned);
    add(c, d + second::FOCUS + second::POINT, -0.04);
    let n = c.u32(d + second::LEFT).wrapping_sub(1);
    c.set_u32(d + second::LEFT, n);
}

#[cfg(test)]
mod tests {
    use crate::ppp::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [533, 152, 601] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
