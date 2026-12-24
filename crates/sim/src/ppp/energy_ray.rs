//! Effect 150, Energy Ray (Valefor's first Overdrive; on the Ego toolkit, [`super::ego`]): Valefor rises and turns
//! to the enemies, a light gathers at its beak, then a beam runs along the ground before them and leaves a glowing
//! trail that bursts at ten places. Its own classes are the camera, the turn toward a point, the beam's path
//! and the beam. Its own code is the script of the scene, the bursts, the beam's end and the camera's script.
//!
//! The big bodies (Sin's fin on the S.S. Liki, the two fins and Sin itself) are hit where the beam meets their mesh
//! instead of on the ground.
//!
//! The short version (0603) starts with Valefor already up and turned, and the beam at once.

use super::ego::{Class, Ctx, EgoFile, W, add4, heading_of, mat, node, sub4, turn};
use super::ego_files::{FRAME_TIME, facing_units, random_unit};
use super::rcef::{cross, vu0_normalize};
use super::{ModelDraw, RenderCall, ShapeDraw, relocate};
use crate::chr::elements::{Mat, apply4, mul};

/// The file's globals (its start's own shape, so the generator reads none). Those of 0150 at 0x1053d000 to e030 lie
/// 0x1000 lower here, in the buffer before them nothing uses, so that 0603's shorter memory holds the same places.
pub const FILE: EgoFile = EgoFile {
    oef2: 0x1001_1da0,
    table: 0x1001_1740,
    env: 0x102b_0f6c,
    heap: 0x102b_cfa0,
    heap_size: 0x8_0000,
    group: 0,
    stream: 4,
    tag: 0x1053_c760,
    roots: [0x1053_c300, 0x1053_c780],
    parts_mat: 0x1053_cea0,
    frame: 0x1053_cbe0,
    held: 0x100c_57e8,
    state: 0x100c_57ec,
    id: 0x1053_c774,
    screen: 0x1053_cc40,
    view: 0x1053_ce60,
    view_copy: 0x1053_ce00,
    fog: 0x1053_d020,
    light: 0x1053_cff0,
    lights: [0x1053_cff0, 0x1053_d000, 0x1053_d010],
    parts_place: 0x1053_c360,
    parts_angles: 0x1053_cb60,
    parts_scale: 0x1053_c3a0,
    attacker: 0x1053_ca94,
    target_count: 0x1053_c93c,
    targets: 0x1053_cc90,
    places: 0x1053_c3e0,
    ground: 0x1053_ce40,
    task: 0,
    job: 0,
};

/// The short version's: only its data lies elsewhere.
pub const SHORT_FILE: EgoFile = EgoFile { oef2: 0x1001_1d80, table: 0x1001_1720, ..FILE };
const SHORT: u32 = 603;

fn short(c: &Ctx) -> bool {
    c.eg.layout.magic == SHORT
}

/// The camera's tag and roots (run with the scripts, before the frame's camera is made).
const CAMERA_TAG: u32 = 0x1053_c2e0;
const CAMERA_ROOTS: [u32; 2] = [0x1053_c920, 0x1053_c8e0];

/// The attacker: its place, that place on the ground, its body, its rising place, its turn, scale and matrix,
/// the matrix on its beak's element and a point before it.
const ATTACKER_PLACE: u32 = 0x1053_cbf0;
const ON_GROUND: u32 = 0x1053_cb20;
const ATTACKER_BODY: u32 = 0x1053_c91c;
const BODY_PLACE: u32 = 0x1053_cae0;
const BODY_ANGLES: u32 = 0x1053_caa0;
const BODY_SCALE: u32 = 0x1053_c2a0;
const BODY_MAT: u32 = 0x1053_cca0;
const BEAK_MAT: u32 = 0x1053_c940;
const BEAK_POINT: u32 = 0x1053_cba0;
const BEAK_ELEMENT: u32 = 0x10;

/// The targets' middle, the way to it, the first target's id and what kind of target it is.
const MIDDLE: u32 = 0x1053_cc00;
const TO_MIDDLE: u32 = 0x1053_c7a0;
const TARGET_ID: u32 = 0x1053_c280;
const TARGET_KIND: u32 = 0x1053_c2f4;
/// The target kinds: hit on the ground, a big body hit on its mesh, a Sinscale (as the ground, the camera higher).
const KIND_GROUND: u32 = 0;
const KIND_BODY: u32 = 1;
const KIND_SCALE: u32 = 2;

/// Where the beam starts to run, its way along, and the point it aims at now.
const RUN_START: u32 = 0x1053_c390;
const RUN_WAY: u32 = 0x1053_cc80;
const AIM: u32 = 0x1053_c320;

/// The scene's script: its task (the data itself) and the fields and nodes in it.
const SCENE: u32 = 0x100c_57f0;
const SCENE_JOB: u32 = 0x1000_ccf0;
mod scene {
    pub const TIME: u32 = 0x18;
    pub const STATE: u32 = 0x1c;
    /// The body's turn toward the middle, and its first ease.
    pub const LOOK: u32 = 0x20;
    pub const LOOK_EASE: u32 = LOOK + super::look::EASES;
    /// The gathering light: its turn toward the middle, scale, angles, matrix and part.
    pub const GATHER_LOOK: u32 = 0x70;
    pub const GATHER_SCALE: u32 = 0xc0;
    pub const GATHER_ANGLES: u32 = 0xec;
    pub const GATHER_MAT: u32 = 0x118;
    pub const GATHER_PART: u32 = 0x270;
    /// The dust under the rise: scale, matrix, part.
    pub const DUST_SCALE: u32 = 0x370;
    pub const DUST_MAT: u32 = 0x39c;
    pub const DUST_PART: u32 = 0x4f0;
    /// The rise's speed (four floats).
    pub const RISE: u32 = 0x5f0;
    pub const BEAM: u32 = 0x600;
}
const SCENE_SOUNDS: [u32; 5] = [0x1053_c7c0, 0x1053_c7f8, 0x1053_c830, 0x1053_c868, 0x1053_c8a0];
/// The summoner's and the first target's characters.
const SUMMONER: u32 = 0x1053_c4e0;
const TARGET: u32 = 0x1053_c578;

/// The beam's data: the points of its path (its first 0x400 bytes), its two tasks, its nodes and the bursts'.
const BURST_JOB: u32 = 0x1000_b210;
const BEAM_END_JOB: u32 = 0x1000_b5a0;
mod beam {
    pub const BURST_TASK: u32 = 0x400;
    pub const END_TASK: u32 = 0x418;
    pub const PATH: u32 = 0x430;
    pub const LASER: u32 = 0x530;
    /// Ten bursts: scales, matrices, parts, places.
    pub const BURST_SCALE: u32 = 0xe80;
    pub const BURST_MAT: u32 = 0x1038;
    pub const BURST_PART: u32 = 0x1d30;
    pub const BURST_PLACE: u32 = 0x2730;
    /// The aim's scale, angles, matrix.
    pub const AIM_SCALE: u32 = 0x28e8;
    pub const AIM_ANGLES: u32 = 0x2914;
    pub const AIM_MAT: u32 = 0x2940;
    pub const SPINS: u32 = 0x2bd8;
    pub const BURSTS_ON: u32 = 0x2be4;
    pub const END_STATE: u32 = 0x2be8;
    pub const BURST: u32 = 0x2bec;
    pub const BURST_TIME: u32 = 0x2bf0;
    pub const BURST_NEXT: u32 = 0x2bf4;
    pub const END_TIME: u32 = 0x2bf8;
}

/// EgoLzrMv, the path: a ring of points (x, y, z, w: 0.98 falling once laid, 1 for one that met nothing), the ten
/// points the bursts take, how far along the run is.
mod path {
    pub const BUFFER: u32 = 0x1c;
    pub const CAPACITY: u32 = 0x20;
    pub const ENTRY: u32 = 0x22;
    pub const NEXT: u32 = 0x24;
    pub const KEPT: u32 = 0x26;
    pub const OLDEST: u32 = 0x28;
    pub const BURST_POINTS: u32 = 0x2c;
    /// The way the beam goes (unit).
    pub const WAY: u32 = 0xcc;
    pub const AIM_MAT: u32 = 0xdc;
    pub const SOURCE_MAT: u32 = 0xe0;
    pub const ALONG: u32 = 0xe4;
    pub const TIME: u32 = 0xe8;
    pub const BURST_COUNT: u32 = 0xec;
    pub const LAYING: u32 = 0xee;
    pub const TARGET_CHR: u32 = 0xf0;
    pub const TARGET_ID: u32 = 0xf4;
    pub const MET: u32 = 0xf8;
}

/// EgoLzr, the beam: 64 sparks (places, speeds with the strength in w, their sprite's frame and time), what it draws
/// from, its strengths.
mod laser {
    pub const SPARK_PLACE: u32 = 0x1c;
    pub const SPARK_SPEED: u32 = 0x41c;
    pub const SPARK_SPRITE: u32 = 0x81c;
    pub const PARTS_MAT: u32 = 0x91c;
    pub const PATH: u32 = 0x920;
    pub const SOURCE_MAT: u32 = 0x924;
    pub const SHAPE: u32 = 0x928;
    pub const MODEL: u32 = 0x92c;
    pub const STRENGTH: u32 = 0x930;
    pub const TRAIL_STRENGTH: u32 = 0x934;
    pub const SPARK_WAIT: u32 = 0x938;
    pub const SPARKS_MADE: u32 = 0x939;
    /// Whether the beam and its fan are drawn at the frame's end (there the handles of the calls).
    pub const BEAM_ON: u32 = 0x93c;
    pub const FAN_ON: u32 = 0x940;
    pub const ON_BODY: u32 = 0x944;
    pub const TRAIL_COLOURS: u32 = 0x948;
}

/// The keys of the beam's render entries beside its own address.
const GLOW_KEY: u32 = 0x5d4_0043;
const TRAIL_KEY: u32 = 0x12_d644;
const BEAM_KEY: u32 = 0x54_c55f;
const FAN_KEY: u32 = 0x7dea;
/// The models made each frame.
const BEAM_MODEL: u32 = 0x102b_0f98;
const TRAIL_MODEL: u32 = 0x102b_4f98;
const FAN_MODEL: u32 = 0x102b_8f98;
/// The draw flag of a model whose quads' vertices are floats.
const FLOAT_VERTICES: u32 = 0x400;

/// EgoLookAng: the points looked from and to, the angles added, the part of the way turned a frame (three each).
mod look {
    pub const FROM: u32 = 0x2c;
    pub const TO: u32 = 0x30;
    pub const OFFSETS: u32 = 0x34;
    pub const EASES: u32 = 0x40;
}

/// EgoCamera: the eye; its own matrix (place, scale, angles) with the eye's point in it; the node looked at; the
/// camera; its switches (1: the eye as set and the node looked at, 2 with it: a point looked at).
mod camera {
    pub const EYE: u32 = 0x1c;
    pub const MAT: u32 = 0x2c;
    pub const PLACE: u32 = 0x178;
    pub const SCALE: u32 = 0x1a4;
    pub const ANGLES: u32 = 0x1d0;
    pub const EYE_IN_MAT: u32 = 0x1fc;
    pub const FOCUS_NODE: u32 = 0x228;
    pub const FOCUS_POINT: u32 = 0x22c;
    pub const HANDLE: u32 = 0x23c;
    pub const SWITCHES: u32 = 0x240;
}

/// The camera script: its task and job, time, state, the camera, the blur, the colour ramps, the node looked at late
/// in the scene and the numbers it moves by.
const CAMERA_TASK: u32 = 0x1053_c900;
const CAMERA_JOB: u32 = 0x1000_bac0;
const CAMERA_TIME: u32 = 0x1053_c34c;
const CAMERA_STATE: u32 = 0x1053_c350;
const CAMERA: u32 = 0x1053_c020;
const BLUR: u32 = 0x1053_c720;
const BLUR_STRENGTH: u32 = BLUR + 0x1c;
const BLUR_SIZE: u32 = BLUR + 0x20;
const COLOURS: u32 = 0x1053_c620;
const COLOURS_HELD: u32 = 0x1053_ca98;
const FOCUS: u32 = 0x1053_c6e0;
const CLOSING_FRAME: u32 = 0x1053_c000;
const FOCUS_SPEED: u32 = 0x1053_c270;
const ROLL_LEFT: u32 = 0x1053_cb4c;
const FOCUS_RISE: u32 = 0x1053_cb0c;
const SHAKE: u32 = 0x1053_c70c;
const FLASH: u32 = 0x1053_c8d8;
const FLASH_HELD: u32 = 0x1053_c918;

/// The values a colour ramp ends at.
pub(super) const COLOUR_ENDS: [u32; 7] = [0x2c, 0x30, 0x34, 0x5c, 0x60, 0x64, 0x68];

fn scale3(v: [f32; 4], k: f32) -> [f32; 4] {
    v.map(|x| x * k)
}

fn row(m: &Mat, i: usize) -> [f32; 4] {
    std::array::from_fn(|k| m[i * 4 + k])
}

/// The first target's body as it stood when the beam started, for where the beam meets it.
#[derive(Debug, Clone, PartialEq)]
pub struct HitMesh {
    mesh: crate::chr::solid::Standing,
    /// Each shown part's bone (its matrix read as the body moves).
    bones: Vec<u16>,
}

impl HitMesh {
    /// Where a ray meets the mesh, in the body's own space: from `from` along `way`, the first triangle it meets
    /// within the way (`last`: the last one instead, however far). A triangle behind the start counts too, as the
    /// file's test has it.
    fn meet(
        &self,
        bone: impl Fn(u16) -> Option<Mat>,
        from: [f32; 4],
        way: [f32; 4],
        last: bool,
    ) -> Option<[f32; 4]> {
        let dot = |a: [f32; 4], b: [f32; 4]| (a[2] * b[2] + a[0] * b[0]) + a[1] * b[1];
        let (way, from) = ([way[0], way[1], way[2], 0.0], [from[0], from[1], from[2], 1.0]);
        let mut best = if last { 1.0f32 } else { -1.0 };
        let mut found = None;
        for (part, &b) in self.mesh.parts.iter().zip(&self.bones) {
            let Some(mut m) = bone(b) else { continue };
            for c in &mut m[12..15] {
                *c *= 1000.0;
            }
            let back = super::driver::rigid_inverse(&m);
            let (way, from) = (apply4(&back, way), apply4(&back, from));
            for t in part.runs.iter().flatten() {
                let v = t.vertices.map(|i| part.vertices.get(usize::from(i)).copied().unwrap_or([0.0; 4]));
                let sides = [sub4(v[1], v[0]), sub4(v[2], v[1]), sub4(v[0], v[2])];
                let normal = cross(sides[0], sides[1]);
                let far = (dot(normal, from) - dot(normal, v[0])) / dot(normal, way);
                let at = sub4(from, scale3(way, far));
                let inside = [(0, 1), (1, 2), (2, 0)]
                    .iter()
                    .all(|&(side, corner)| 0.0 <= dot(normal, cross(sides[side], sub4(at, v[corner]))));
                if inside && if last { far <= best } else { best < far } {
                    best = far;
                    found = Some(apply4(&m, at));
                }
            }
        }
        found
    }
}

/// The start: the targets, the tags and roots, the attacker's and the middle's nodes, the beam's run by the kind
/// of target, the file, the scene's script, the camera's.
pub fn start(c: &mut Ctx, id: u32) {
    let f = FILE;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.tag_init_at(CAMERA_TAG);
    let root = f.roots[0];
    c.root_init(root, true);
    c.root_init(CAMERA_ROOTS[0], true);
    c.root_init(f.roots[1], false);
    c.root_init(CAMERA_ROOTS[1], false);

    let attacker = c.u32(f.attacker) as u8;
    let ground = c.f32(f.ground);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(attacker));
    let place = [p[0], p[1], p[2], 1.0];
    c.set_vec(ATTACKER_PLACE, place);
    c.vec_init(ON_GROUND, Class::Vec, root, [place[0], ground, place[2], 1.0]);
    let body = c.h.api.as_deref().map_or(0, |x| x.chr_handle(attacker));
    c.set_u32(ATTACKER_BODY, body);
    let mut middle = targets_middle(c, place);
    c.vec_init(MIDDLE, Class::Vec, root, middle);
    let facing = c.h.api.as_deref().and_then(|x| x.facing(attacker));
    let Some(facing) = facing else { return c.gap("0x964: the attacker has no body") };
    c.ivec_init(BODY_ANGLES, root, [0, facing_units(facing), 0]);
    let at = c.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(body));
    c.vec_init(BODY_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    let (s, size) = c.h.api.as_deref().map_or(([0.0; 3], 0.0), |x| (x.body_scale(body), x.data_scale(body)));
    c.vec_init(BODY_SCALE, Class::Vec, root, [s[0], s[1], s[2], size]);
    c.std_mat_init(BODY_MAT, root, f.parts_mat, BODY_PLACE, BODY_ANGLES, BODY_SCALE);
    let d = c.descriptor(Class::ChrMat);
    c.set_u32(BODY_MAT, d);
    c.set_u8(BODY_MAT + mat::ORDER, 1);
    let frame = c.u8(f.frame);
    c.run_node(BODY_MAT, frame);
    c.bone_mat_init(BEAK_MAT, root, [f.parts_place, f.parts_angles, f.parts_scale], body, BEAK_ELEMENT);
    c.node_init(BEAK_POINT, Class::RtPos2, root);
    c.set_vec(BEAK_POINT + 0x2c, [-0.3, -0.2, 0.0, 1.0]);
    c.set_u32(BEAK_POINT + 0x3c, BEAK_MAT);

    let to_middle = sub4(middle, place);
    c.set_vec(TO_MIDDLE, to_middle);
    c.node_init(AIM, Class::Vec, root);
    let u = vu0_normalize(to_middle);
    let side = [u[2], -u[0]];
    let target = c.u8(f.targets);
    let monster = c.h.api.as_deref().map_or(0, |x| x.chr_id(target));
    c.set_u32(TARGET_ID, monster);
    let (kind, from, to) = match monster {
        0x106b => (KIND_SCALE, 90.0, 120.0),
        0x1071 => match c.h.api.as_deref().map_or(0, |x| x.record_u8(target, STANCE)) {
            0 => {
                middle[1] -= 160.0;
                (KIND_BODY, 220.0, 10.0)
            }
            2 => {
                middle[1] -= 120.0;
                (KIND_BODY, 220.0, 10.0)
            }
            _ => (KIND_BODY, 90.0, 120.0),
        },
        0x1088 => (KIND_BODY, 300.0, 200.0),
        0x1089 => (KIND_BODY, -200.0, -300.0),
        0x108c => (KIND_BODY, 90.0, 120.0),
        _ => (KIND_GROUND, 90.0, 120.0),
    };
    c.set_u32(TARGET_KIND, kind);
    c.set_vec(MIDDLE + node::VALUE, middle);
    // (The ground's height is added to the start's, and the way made level.)
    let run_start = add4(middle, [side[0] * from, ground, side[1] * from, 0.0]);
    c.set_vec(RUN_START, run_start);
    let run_end = sub4(middle, [side[0] * to, ground, side[1] * to, 0.0]);
    let way = sub4(run_end, run_start);
    c.set_vec(RUN_WAY, [way[0], 0.0, way[2], way[3]]);

    c.file_init_for(2);
    scene_init(c);
    camera_task_init(c);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_chr_clip(body, false);
    }
}

/// The record's bytes the file reads: which of its stances a monster is in, and whether it can be aimed at.
const STANCE: usize = 0x420;
const AIMED_AT: usize = 0xdda;

/// The middle of the targets that can be aimed at, from the attacker's place `from`.
pub(super) fn targets_middle(c: &mut Ctx, from: [f32; 4]) -> [f32; 4] {
    let f = c.eg.layout.file;
    let mut sum = [0.0f32; 3];
    let mut count = 0;
    for i in 0..c.u32(f.target_count) {
        let t = c.u8(f.targets + i);
        let Some(api) = c.h.api.as_deref() else { break };
        if api.record_u8(t, AIMED_AT) == 0 {
            continue;
        }
        let p = api.home_place(t);
        count += 1;
        for k in 0..3 {
            sum[k] += p[k] - from[k];
        }
    }
    let part = 1.0 / count as f32;
    [from[0] + part * sum[0], from[1] + part * sum[1], from[2] + part * sum[2], 1.0]
}

/// The stop: the attacker clipped by the camera again.
pub fn stop(c: &mut Ctx) {
    let body = c.u32(ATTACKER_BODY);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_chr_clip(body, true);
    }
}

/// The run entry: the ready sequence, then every frame the camera's script and nodes.
pub fn ready(c: &mut Ctx) {
    let f = FILE;
    super::ego_files::ready_at_once(c);
    if c.u32(f.state) < 4 {
        return;
    }
    let frame = c.u8(f.frame).wrapping_add(1);
    c.set_u8(f.frame, frame);
    c.task_tag_run(CAMERA_TAG);
    for n in CAMERA_ROOTS {
        c.run(&mut W { node: n, frame, ran: false });
    }
    c.orgs_follow();
}

/// The draw entry: the camera's matrices, the tasks, the parts' matrix and the roots, then what is drawn at the
/// frame's end; done once neither tag has a task and no part is left.
pub fn draw(c: &mut Ctx) {
    let f = FILE;
    if c.u32(f.state) < 4 {
        return;
    }
    c.camera_matrices();
    let frame = c.u8(f.frame);
    c.task_tag_run(f.tag);
    for n in [f.parts_mat, f.roots[0], f.roots[1]] {
        c.run(&mut W { node: n, frame, ran: false });
    }
    c.orgs_follow();
    let laser = SCENE + scene::BEAM + beam::LASER;
    if c.u32(laser + laser::BEAM_ON) != 0 {
        beam_draw(c, laser);
    }
    if c.u32(laser + laser::FAN_ON) != 0 {
        fan_draw(c, laser);
    }
    let both = c.u32(CAMERA_TAG + 0x10) & c.u32(f.tag + 0x10) & 1 != 0;
    if both && c.u16(f.roots[1] + node::COUNT) == 0 {
        let id = c.u32(f.id);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_done(id);
        }
    }
}

/// The file's task jobs; false for another's.
pub fn job(c: &mut Ctx, job: u32, task: u32, data: u32) -> bool {
    match job {
        SCENE_JOB if short(c) => short_scene_run(c, task, data),
        SCENE_JOB => scene_run(c, task, data),
        BURST_JOB => bursts(c, task, data),
        BEAM_END_JOB => beam_end(c, task, data),
        CAMERA_JOB => camera_script(c, task),
        _ => return false,
    }
    true
}

/// A sound of the file in place `index`, started at once.
fn sound(c: &mut Ctx, matrix: u32, place: u32, index: u32) {
    let n = SCENE_SOUNDS[index as usize];
    let oef2 = c.eg.layout.file.oef2;
    c.se_init(n, FILE.roots[0], matrix, place, oef2, index);
    let f = c.u32(n + 0x2c) | 1;
    c.set_u32(n + 0x2c, f);
    c.set_u32(n + 0x30, 0);
}

fn part(c: &mut Ctx, n: u32, matrix: u32, record: u32) {
    let group = c.eg.group;
    c.part_init(n, FILE.roots[1], matrix, group, FILE.env, record);
}

/// A turn of `parent` (an angle node) from one point toward another.
fn look_init(c: &mut Ctx, n: u32, parent: u32, from: u32, to: u32, offsets: [u32; 3], eases: [f32; 3]) {
    c.node_init(n, Class::LookAng, parent);
    c.set_u32(n + look::FROM, from);
    c.set_u32(n + look::TO, to);
    for k in 0..3 {
        c.set_u32(n + look::OFFSETS + 4 * k as u32, offsets[k]);
        c.set_f32(n + look::EASES + 4 * k as u32, eases[k]);
    }
}

/// The scene's task: Valefor's turn toward the middle (still), its rise, the summoner's and the target's characters.
fn scene_init(c: &mut Ctx) {
    let root = FILE.roots[0];
    c.task_add(SCENE, SCENE_JOB, SCENE);
    c.set_u8(SCENE + scene::STATE, 0);
    let ease = if short(c) { 0.1 } else { 0.0 };
    let look = SCENE + scene::LOOK;
    look_init(c, look, BODY_ANGLES, MIDDLE, BODY_PLACE, [0xffff_e000, 0, 0], [0.0, ease, 0.0]);
    c.set_f32(SCENE + scene::RISE, 0.0);
    c.set_f32(SCENE + scene::RISE + 4, -3.0);
    let summoner = if short(c) { 1 } else { summoner(c) };
    c.chr_init(SUMMONER, root, u32::from(summoner), 0);
    let target = u32::from(c.u8(FILE.targets));
    c.chr_init(TARGET, root, target, 0);
}

/// The attacker's summoner's slot (1 for none).
fn summoner(c: &Ctx) -> u8 {
    let attacker = c.u32(FILE.attacker) as u8;
    match c.h.api.as_deref().map_or(0xff, |x| x.summoner(attacker)) {
        0xff => 1,
        s => s,
    }
}

/// The scene's script: the pad shaken, the dust, the rise (it moves on from the wait for the dust too), the light
/// gathering at the beak, the beam, and the end with the attacker's motion.
fn scene_run(c: &mut Ctx, task: u32, d: u32) {
    let f = FILE;
    let t = c.f32(d + scene::TIME) + FRAME_TIME;
    c.set_f32(d + scene::TIME, t);
    let mut state = c.u8(d + scene::STATE);
    if state == 0 {
        let table = match (c.u32(TARGET_KIND), c.u32(TARGET_ID)) {
            (KIND_BODY, 0x1071) => 1,
            (KIND_BODY, _) => 2,
            _ => 0,
        };
        let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, table);
        let bytes = super::sdk::vibration_bytes(&c.e.space, table, 0);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.vibration(7, 0, bytes);
        }
        c.set_f32(d + scene::TIME, 0.0);
        state = 1;
        c.set_u8(d + scene::STATE, state);
    }
    let t = c.f32(d + scene::TIME);
    if state == 1 {
        if t < 0.6 {
            return;
        }
        state = 2;
        c.set_u8(d + scene::STATE, state);
    }
    if state == 2 && 0.75 < t {
        c.vec_init(d + scene::DUST_SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 0.6]);
        let m = d + scene::DUST_MAT;
        c.std_mat_init(m, f.roots[0], f.parts_mat, ON_GROUND, f.parts_angles, d + scene::DUST_SCALE);
        part(c, d + scene::DUST_PART, m, 3);
        c.set_u8(d + scene::STATE, 3);
        sound(c, m, f.parts_place, 0);
    }
    if matches!(state, 2 | 3) {
        let at = add4(c.vec(BODY_PLACE + node::VALUE), c.vec(d + scene::RISE));
        c.set_vec(BODY_PLACE + node::VALUE, at);
        let speed = c.f32(d + scene::RISE + 4) + 0.120_000_005;
        c.set_f32(d + scene::RISE + 4, speed);
        if speed < 0.0 {
            return;
        }
        c.set_f32(d + scene::LOOK_EASE, 0.1);
        state = 4;
        c.set_u8(d + scene::STATE, state);
    }
    match state {
        4 if 1.75 <= t => {
            let root = f.roots[0];
            let angles = d + scene::GATHER_ANGLES;
            c.node_init(angles, Class::IVec, root);
            c.vec_init(
                d + scene::GATHER_SCALE,
                Class::Vec,
                root,
                [1.0, 1.0, 1.0, f32::from_bits(0x3e05_1eb8)],
            );
            let m = d + scene::GATHER_MAT;
            c.std_mat_init(m, root, f.parts_mat, BEAK_POINT, angles, d + scene::GATHER_SCALE);
            c.set_u8(m + mat::ORDER, 1);
            part(c, d + scene::GATHER_PART, m, 0);
            look_init(c, d + scene::GATHER_LOOK, angles, MIDDLE, BEAK_POINT, [0; 3], [1.0; 3]);
            sound(c, m, f.parts_place, 1);
            c.set_u8(d + scene::STATE, 5);
        }
        5 if 4.5 <= t => {
            let m = d + scene::GATHER_MAT;
            beam_start(c, d + scene::BEAM, m);
            sound(c, m, f.parts_place, 2);
            c.set_u8(d + scene::STATE, 6);
        }
        6 => {
            let attacker = c.u32(f.attacker) as u8;
            if c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) == 0 {
                return;
            }
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(attacker, 0);
            }
            for n in [SUMMONER, TARGET] {
                c.unlink(n);
                c.chr_end(n);
            }
            c.item_remove(task);
        }
        _ => {}
    }
}

/// The short version's script (1000c840): the pad shaken, Valefor up at once, the beam the next frame, the end.
fn short_scene_run(c: &mut Ctx, task: u32, d: u32) {
    let f = FILE;
    let t = c.f32(d + scene::TIME) + FRAME_TIME;
    c.set_f32(d + scene::TIME, t);
    let m = d + scene::GATHER_MAT;
    match c.u8(d + scene::STATE) {
        0 => {
            let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
            let bytes = super::sdk::vibration_bytes(&c.e.space, table, 0);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.vibration(7, 1, bytes);
            }
            c.set_f32(d + scene::TIME, 0.0);
            let root = f.roots[0];
            c.vec_init(d + scene::DUST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.6]);
            let (dust, size) = (d + scene::DUST_MAT, d + scene::DUST_SCALE);
            c.std_mat_init(dust, root, f.parts_mat, ON_GROUND, f.parts_angles, size);
            let y = c.f32(BODY_PLACE + node::VALUE + 4) - 76.0;
            c.set_f32(BODY_PLACE + node::VALUE + 4, y);
            c.set_f32(d + scene::LOOK_EASE, 0.1);
            let angles = d + scene::GATHER_ANGLES;
            c.node_init(angles, Class::IVec, root);
            let size = [1.0, 1.0, 1.0, f32::from_bits(0x3e05_1eb8)];
            c.vec_init(d + scene::GATHER_SCALE, Class::Vec, root, size);
            c.std_mat_init(m, root, f.parts_mat, BEAK_POINT, angles, d + scene::GATHER_SCALE);
            c.set_u8(m + mat::ORDER, 1);
            look_init(c, d + scene::GATHER_LOOK, angles, MIDDLE, BEAK_POINT, [0; 3], [1.0; 3]);
            c.set_u8(d + scene::STATE, 5);
        }
        5 => {
            beam_start(c, d + scene::BEAM, m);
            sound(c, m, f.parts_place, 2);
            c.set_u8(d + scene::STATE, 6);
        }
        6 => {
            for n in [SUMMONER, TARGET] {
                c.unlink(n);
                c.chr_end(n);
            }
            c.item_remove(task);
        }
        _ => {}
    }
}

/// The beam starts (its data at `o`) from matrix `source`: the tasks of its bursts and its end, the aim, its path
/// and itself, three spins of the aim.
fn beam_start(c: &mut Ctx, o: u32, source: u32) {
    let f = FILE;
    let root = f.roots[0];
    c.task_add(o + beam::BURST_TASK, BURST_JOB, o);
    c.set_u32(o + beam::BURSTS_ON, 1);
    c.task_add(o + beam::END_TASK, BEAM_END_JOB, o);
    c.set_u32(o + beam::END_STATE, 0);
    c.vec_init(o + beam::AIM_SCALE, Class::Vec, root, [1.0; 4]);
    c.node_init(o + beam::AIM_ANGLES, Class::IVec, root);
    let aim = o + beam::AIM_MAT;
    c.std_mat_init(aim, root, f.parts_mat, AIM, o + beam::AIM_ANGLES, o + beam::AIM_SCALE);
    path_init(c, o + beam::PATH, o, source, aim);
    let from = c.vec(RUN_START);
    c.set_vec(AIM + node::VALUE, from);
    laser_init(c, o + beam::LASER, o + beam::PATH, source);
    for k in 0..3 {
        let r = c.h.api.as_deref_mut().map_or(0, |x| x.effect_random()) as i32;
        c.set_u32(o + beam::SPINS + 4 * k, (((r % 0x14) * 0x4000) / 0x5a) as u32);
    }
    c.set_f32(o + beam::END_TIME, 0.0);
    c.set_f32(o + beam::BURST_TIME, 0.0);
    c.set_f32(o + beam::BURST_NEXT, 1.6);
}

/// EgoLzrMv's construction: no points yet; a big body's mesh taken as it stands.
fn path_init(c: &mut Ctx, n: u32, buffer: u32, source: u32, aim: u32) {
    c.node_init(n, Class::LzrMv, FILE.roots[0]);
    c.set_u32(n + path::BUFFER, buffer);
    c.set_u16(n + path::CAPACITY, 0x40);
    c.set_u16(n + path::ENTRY, 0x10);
    for at in [path::NEXT, path::KEPT, path::OLDEST, path::BURST_COUNT] {
        c.set_u16(n + at, 0);
    }
    c.set_u32(n + path::SOURCE_MAT, source);
    c.set_u32(n + path::AIM_MAT, aim);
    c.set_f32(n + path::ALONG, 0.0);
    c.set_f32(n + path::TIME, 0.0);
    c.set_u16(n + path::LAYING, 1);
    c.set_u32(n + path::TARGET_CHR, TARGET);
    let (slot, body) = (c.u32(TARGET + 0x50) as u8, c.u32(TARGET + 0x54));
    let id = c.h.api.as_deref().map_or(0, |x| x.chr_id(slot));
    c.set_u32(n + path::TARGET_ID, id);
    c.eg.hit_mesh = None;
    if !on_mesh(id) {
        return;
    }
    c.eg.hit_mesh = c.h.api.as_deref().and_then(|x| {
        let parts = x.model_parts(body)?;
        let bones = parts.iter().filter(|(_, hidden)| !hidden).map(|&(bone, _)| bone).collect();
        Some(Box::new(HitMesh { mesh: x.standing_mesh(body)?, bones }))
    });
    if c.eg.hit_mesh.is_none() {
        c.gap("0x5a8: the mesh of the body the beam is to meet");
    }
}

/// The monsters the beam meets on their mesh.
fn on_mesh(id: u32) -> bool {
    matches!(id, 0x1071 | 0x1088 | 0x1089 | 0x108c)
}

/// The points kept, oldest first, as two runs of the ring (address, count).
fn runs(c: &Ctx, n: u32) -> [(u32, u32); 2] {
    let (base, size) = (c.u32(n + path::BUFFER), u32::from(c.u16(n + path::ENTRY)));
    let capacity = u32::from(c.u16(n + path::CAPACITY));
    let (kept, oldest) = (u32::from(c.u16(n + path::KEPT)), u32::from(c.u16(n + path::OLDEST)));
    let first = base + oldest * size;
    if capacity < kept + oldest {
        let run = capacity - oldest;
        [(first, run), (base, kept - run)]
    } else {
        [(first, kept), (base + kept * size, 0)]
    }
}

/// The newest point's address.
fn newest(c: &Ctx, n: u32) -> u32 {
    let [_, (at, count)] = runs(c, n);
    (at + count * 0x10).wrapping_sub(0x10)
}

/// A point put in the ring.
fn path_push(c: &mut Ctx, n: u32, p: [f32; 4]) {
    let capacity = c.u16(n + path::CAPACITY);
    let next = c.u16(n + path::NEXT);
    let at = c.u32(n + path::BUFFER) + u32::from(next) * u32::from(c.u16(n + path::ENTRY));
    c.set_vec(at, p);
    let next = if next + 1 == capacity { 0 } else { next + 1 };
    c.set_u16(n + path::NEXT, next);
    let kept = c.u16(n + path::KEPT);
    if kept < capacity {
        c.set_u16(n + path::KEPT, kept + 1);
    } else {
        c.set_u16(n + path::OLDEST, next);
    }
}

/// EgoLzrMv's run: unless held, a new point of the path while it is laid (off the spinning aim, farther the longer it
/// runs; put on the ground, or where the beam through it meets the body), the ten points the bursts take, every laid point fading, the run
/// quickening.
pub fn path_run(c: &mut Ctx, n: u32, frame: u8) {
    let aim = c.u32(n + path::AIM_MAT);
    let source = c.u32(n + path::SOURCE_MAT);
    c.run_node(aim, frame);
    c.run_node(source, frame);
    if c.held() {
        return;
    }
    if c.u16(n + path::LAYING) != 0 {
        let along = c.f32(n + path::ALONG);
        let aim_at = apply4(&c.mat(aim + mat::WORLD), [10.0, along * 30.0, 0.0, 1.0]);
        let from = c.vec(source + mat::WORLD_PLACE);
        let id = c.u32(n + path::TARGET_ID);
        let (p, met) = if on_mesh(id) {
            path_on_body(c, n, aim_at, from, id == 0x1089)
        } else {
            ([aim_at[0], c.f32(FILE.ground), aim_at[2], LAID], true)
        };
        c.set_u32(n + path::MET, u32::from(met));
        path_push(c, n, p);
        let way = vu0_normalize(sub4(p, from));
        c.set_vec(n + path::WAY, [way[0], way[1], way[2], 1.0]);
        let count = c.u16(n + path::BURST_COUNT);
        if count < 10 && f32::from(count) * 0.1 <= along {
            let at = n + path::BURST_POINTS + u32::from(count) * 0x10;
            c.set_vec(at, [p[0], p[1], p[2], if met { 1.0 } else { 0.0 }]);
            c.set_u16(n + path::BURST_COUNT, count + 1);
        }
    }
    for (at, count) in runs(c, n) {
        for i in 0..count {
            let w = at + i * 0x10 + 0xc;
            let v = c.f32(w);
            if v <= LAID {
                c.set_f32(w, if v - 0.03 < 0.0 { 0.0 } else { v - 0.03 });
            }
        }
    }
    let t = c.f32(n + path::TIME) + FRAME_TIME;
    c.set_f32(n + path::TIME, t);
    c.set_f32(n + path::ALONG, t * t);
}

/// A point's w when it is laid; the higher 1 of a point that met nothing keeps it out of the trail.
const LAID: f32 = 0.98;

/// Where the beam from `source` to `aim_at` meets the target's body: through that point and as far again; the end of
/// that way when it meets nothing.
fn path_on_body(c: &Ctx, n: u32, aim_at: [f32; 4], source: [f32; 4], last: bool) -> ([f32; 4], bool) {
    let body = c.u32(c.u32(n + path::TARGET_CHR) + 0x54);
    let Some(api) = c.h.api.as_deref() else { return (aim_at, false) };
    let Some(world) = api.chr_root(body) else { return (aim_at, false) };
    // (The transposed turn stands for the inverse: this takes the size out again.)
    let size = api.body_scale(body)[0] * 100.0 * (1.0 / api.data_scale(body));
    let back = super::driver::rigid_inverse(&world);
    let through = scale3(apply4(&back, aim_at), size);
    let from = scale3(apply4(&back, source), size);
    let through = [through[0], through[1], through[2], 1.0];
    let way = scale3(sub4(through, from), 2.0);
    let bone = |b: u16| api.element_raw(body, u32::from(b));
    if let Some(at) = c.eg.hit_mesh.as_ref().and_then(|m| m.meet(bone, from, way, last)) {
        let p = apply4(&world, [at[0], at[1], at[2], 1.0]);
        return ([p[0], p[1], p[2], LAID], true);
    }
    let end = add4(from, way);
    let p = apply4(&world, [end[0], end[1], end[2], 1.0]);
    let p = add4(source, sub4(p, source));
    ([p[0], p[1], p[2], 1.0], false)
}

/// EgoLzr's construction: its path, the sparks' shape and the glow's model, full strength, drawn at the frame's end.
fn laser_init(c: &mut Ctx, n: u32, path: u32, source: u32) {
    let f = FILE;
    c.node_init(n, Class::Lzr, f.roots[1]);
    c.set_u32(n + laser::PARTS_MAT, f.parts_mat);
    c.set_u32(n + laser::PATH, path);
    c.set_u32(n + laser::SOURCE_MAT, source);
    let shape = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 9, 0);
    let model = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 4, 0);
    c.set_u32(n + laser::SHAPE, shape);
    c.set_u32(n + laser::MODEL, model);
    c.set_u16(n + laser::SPARK_WAIT, 0);
    c.set_f32(n + laser::STRENGTH, 1.0);
    c.set_f32(n + laser::TRAIL_STRENGTH, 1.0);
    c.set_u32(n + laser::BEAM_ON, 1);
    c.set_u32(n + laser::FAN_ON, 1);
    let on_body = c.u32(TARGET_KIND) == KIND_BODY;
    c.set_u32(n + laser::ON_BODY, u32::from(on_body));
    let colours = if on_body { [0x80_80f0, 0x20_2020] } else { [0x28, 0x32] };
    c.set_u32(n + laser::TRAIL_COLOURS, colours[0]);
    c.set_u32(n + laser::TRAIL_COLOURS + 4, colours[1]);
}

/// A model made this frame drawn semi-transparent as it is.
fn made_model(
    object: u32,
    key: u32,
    model: u32,
    flags: u32,
    blend: u8,
    matrix: Mat,
    work: Option<Mat>,
) -> RenderCall {
    RenderCall::Model(Box::new(ModelDraw {
        object,
        ref_index: key,
        record: 0,
        model,
        flags,
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour: [0x80; 4],
        matrix,
        work: 0,
        work_matrix: work,
        vertices: 0,
        second: 0,
        part_word: 0,
        create: super::programs::blend_state(blend),
        semi: true,
        finish: false,
        fade: None,
        lights: None,
    }))
}

/// A made model's head: its vertices from +0x28, one packet of `quads` untextured quads after them; the packet's
/// address.
fn model_head(c: &mut Ctx, model: u32, vertices: u32, room: u32, blend: u8, quads: u32) -> u32 {
    c.set_u32(model, 0);
    c.set_u32(model + 4, 0x28 + room * 0x10);
    c.set_u32(model + 8, 0x28);
    c.set_u32(model + 0xc, 0);
    c.set_u16(model + 0x10, 1);
    c.set_u16(model + 0x12, vertices as u16);
    c.set_u32(model + 0x14, u32::from(blend) << 16);
    c.set_u32(model + 0x1c, 0);
    let packet = model + 0x28 + room * 0x10;
    c.set_u32(packet, quads << 16 | 0x400);
    c.set_u32(packet + 8, 0);
    c.set_u32(packet + 0xc, 0);
    packet
}

/// One quad of a packet: its four colours and corners.
fn quad(c: &mut Ctx, packet: u32, i: u32, colours: [u32; 4], corners: [u32; 4]) {
    let at = packet + 0x10 + i * 0x18;
    for k in 0..4 {
        c.set_u32(at + 4 * k as u32, colours[k]);
        c.set_u16(at + 0x10 + 2 * k as u32, corners[k] as u16);
    }
}

/// EgoLzr's run: the glow where the beam lands, the trail on the ground, the sparks thrown up there.
pub fn laser_run(c: &mut Ctx, n: u32, frame: u8) {
    let f = FILE;
    let (parts, path, source) =
        (c.u32(n + laser::PARTS_MAT), c.u32(n + laser::PATH), c.u32(n + laser::SOURCE_MAT));
    for m in [parts, path, source] {
        c.run_node(m, frame);
    }
    let strength = c.f32(n + laser::STRENGTH);
    let at = c.vec(newest(c, path));
    let at = [at[0], at[1], at[2], 1.0];
    let world = c.mat(parts + mat::WORLD);
    let view = c.mat(f.view);
    let met = c.u32(path + path::MET) != 0;
    if met {
        glow_draw(c, n, at, &world, &view, strength);
    }
    if 1 < c.u16(path + path::KEPT) {
        trail_draw(c, n, path, &mul(&view, &world));
    }
    if met {
        sparks_run(c, n, path, at, strength, &mul(&view, &world));
    }
}

/// The glow: its model at the beam's end, turned at random every frame.
fn glow_draw(c: &mut Ctx, n: u32, at: [f32; 4], world: &Mat, view: &Mat, strength: f32) {
    let mut random = || c.h.api.as_deref_mut().map_or(0, |x| x.effect_random());
    // (The third angle is one the file never sets.)
    let angles = [random(), random(), 0];
    let Some(turned) = turn(0, angles) else { return };
    let mut m = mul(&turned, world);
    for v in &mut m[..12] {
        *v *= f32::from_bits(0x39d1_b717);
    }
    m[12..].copy_from_slice(&at);
    let m = mul(view, &m);
    let model = c.u32(n + laser::MODEL);
    let head = c.u8(model);
    let blend = c.u8(model + 0x16);
    c.e.render.push(RenderCall::Model(Box::new(ModelDraw {
        object: n,
        ref_index: GLOW_KEY,
        record: 0,
        model,
        flags: u32::from(head & 1) << 7 | if head & 2 == 0 { 0x10 } else { 0 },
        blend,
        texture_word: 0,
        offsets: (0, 0),
        colour: [0x80, 0x80, 0x80, (strength * 128.0) as i32 as u8],
        matrix: m,
        work: 0,
        work_matrix: Some(m),
        vertices: 0,
        second: 0,
        part_word: 0,
        create: super::programs::blend_state(blend),
        semi: false,
        finish: false,
        fade: None,
        lights: None,
    })));
}

/// The trail: a strip on the ground along the points, wider as they fade, two quads a step between points that lie on
/// something.
fn trail_draw(c: &mut Ctx, n: u32, path: u32, placed: &Mat) {
    let kept = u32::from(c.u16(path + path::KEPT));
    let [(first, count), (second, more)] = runs(c, path);
    if count < 2 {
        // (The original never leaves its loop here; its run of points ends long before the ring is full.)
        return c.gap("a trail whose ring's first run has one point");
    }
    // Where each point is; after the last, what follows it in the ring gives the last one's direction.
    let points: Vec<[f32; 4]> = (0..count)
        .map(|i| first + i * 0x10)
        .chain((0..=more).map(|i| second + i * 0x10))
        .map(|at| c.vec(at))
        .collect();
    let packet = model_head(c, TRAIL_MODEL, kept * 3, kept * 3, 0x44, 0);
    let bright =
        ((c.f32(n + laser::TRAIL_STRENGTH) * 100.0) as i32 as u32) << 24 | c.u32(n + laser::TRAIL_COLOURS);
    let dark = c.u32(n + laser::TRAIL_COLOURS + 4);
    let mut quads = 0;
    for i in 0..kept as usize {
        let (p, next) = (points[i], points[i + 1]);
        let (x, z) = (next[0] - p[0], next[2] - p[2]);
        let len = f64::from(z * z + x * x).sqrt() as f32;
        let wide = 1.0 - p[3];
        let (x, z) = ((z / len) * 0.5 * 4.0, (x / len) * -0.5 * 4.0);
        let y = p[1] - 0.1;
        let v = TRAIL_MODEL + 0x28 + i as u32 * 0x30;
        c.set_vec(v, [p[0], y, p[2], p[3]]);
        c.set_vec(v + 0x10, [x * wide + p[0], y, z * wide + p[2], 1.0]);
        c.set_vec(v + 0x20, [p[0] - x * wide, y, p[2] - z * wide, 1.0]);
        if 0 < i && points[i - 1][3] <= LAID && p[3] <= LAID {
            let k = i as u32 * 3;
            let colours = [bright, dark, bright, dark];
            quad(c, packet, quads, colours, [k - 3, k - 2, k, k + 1]);
            quad(c, packet, quads + 1, colours, [k - 3, k - 1, k, k + 2]);
            quads += 2;
        }
    }
    if quads == 0 {
        return;
    }
    c.set_u16(packet + 2, quads as u16);
    // On a body: sorted a little nearer.
    let near = (c.u32(n + laser::ON_BODY) != 0).then(|| {
        let mut m = *placed;
        m[14] -= 10.0;
        m
    });
    let draw = made_model(n, TRAIL_KEY, TRAIL_MODEL, FLOAT_VERTICES | 4, 0x44, *placed, near);
    c.e.render.push(draw);
}

/// The sparks: one to four new ones a frame at the beam's end, thrown up (back along the beam from a body), each
/// drawn larger as it fades.
fn sparks_run(c: &mut Ctx, n: u32, path: u32, at: [f32; 4], strength: f32, placed: &Mat) {
    let held = c.held();
    let on_body = c.u32(n + laser::ON_BODY) != 0;
    if !held {
        let wait = c.u8(n + laser::SPARK_WAIT).wrapping_sub(1);
        c.set_u8(n + laser::SPARK_WAIT, wait);
    }
    if (c.u8(n + laser::SPARK_WAIT) as i8) < 1 {
        let count = (c.h.api.as_deref_mut().map_or(0, |x| x.effect_random()) & 3) + 1;
        for _ in 0..count {
            let made = c.u8(n + laser::SPARKS_MADE);
            let i = u32::from(made & 0x3f);
            c.set_u32(n + laser::SPARK_SPRITE + i * 4, 0);
            c.set_vec(n + laser::SPARK_PLACE + i * 0x10, at);
            let speed = if on_body {
                let way = c.vec(path + path::WAY);
                let mut v = scale3(way, -((random_unit(c) - 0.99) * 5.0 + 3.0));
                for x in &mut v[..3] {
                    *x += (random_unit(c) - 1.49) * 3.0;
                }
                [v[0], v[1], v[2], strength]
            } else {
                let x = (0.1 - (random_unit(c) - 0.99) * 0.2) * 0.1;
                let z = (0.1 - (random_unit(c) - 0.99) * 0.2) * 0.1;
                let y = -((random_unit(c) - 0.99) * 8.0 + 1.0);
                [x, y, z, strength]
            };
            c.set_vec(n + laser::SPARK_SPEED + i * 0x10, speed);
            c.set_u8(n + laser::SPARKS_MADE, made.wrapping_add(1));
            c.set_u8(n + laser::SPARK_WAIT, 1);
        }
    }
    let shape = c.u32(n + laser::SHAPE);
    for i in 0..u32::from(c.u8(n + laser::SPARKS_MADE)).min(0x40) {
        let speed_at = n + laser::SPARK_SPEED + i * 0x10;
        let v = c.vec(speed_at);
        let alpha = (v[3] * 255.0) as i32 as u8;
        if alpha == 0 {
            continue;
        }
        let place_at = n + laser::SPARK_PLACE + i * 0x10;
        let p = c.vec(place_at);
        let size = (1.0 - v[3]) * 0.04 + 0.015;
        let q = apply4(placed, p);
        let mut m = [0.0; 16];
        (m[0], m[5], m[10]) = (size, size, size);
        m[12..].copy_from_slice(&q);
        spark_draw(c, n + laser::SPARK_SPRITE + i * 4, shape, m, alpha);
        if held {
            continue;
        }
        c.set_vec(place_at, [p[0] + v[0], p[1] + v[1], p[2] + v[2], p[3]]);
        // (On a body the x speed is set to this number and not slowed by it: the file's own slip.)
        let slowed = if on_body { [0.7225, v[1] * 0.85, v[2] * 0.85] } else { [v[0], v[1] * 0.85, v[2]] };
        c.set_vec(speed_at, [slowed[0], slowed[1], slowed[2], v[3] * 0.75]);
    }
}

/// One spark's sprite (its frame and time at `sprite`) drawn, then moved on a frame, over and over.
fn spark_draw(c: &mut Ctx, sprite: u32, shape: u32, m: Mat, alpha: u8) {
    let frames = c.u16(shape + 6);
    let frame = c.u16(sprite);
    if frames <= frame {
        c.e.render.push(RenderCall::Destroy { object: sprite, ref_index: 0 });
        return;
    }
    let entry = shape + 0x10 + u32::from(frame) * 8;
    let pieces = shape.wrapping_add(c.u16(entry) as i16 as i32 as u32);
    let blend = match c.u8(pieces.wrapping_add(c.u32(pieces + 4)) + 4) {
        0 => 0x48,
        b => b,
    };
    c.e.render.push(RenderCall::Shape(Box::new(ShapeDraw {
        object: sprite,
        ref_index: 0,
        entry: 0,
        shape,
        frame: u32::from(frame),
        flags: 0x80,
        colour: [0x80, 0x80, 0x80, alpha],
        matrix: m,
        work_matrix: Some(m),
        create: Some(super::programs::blend_state(blend)),
        path3: false,
        age: 0,
    })));
    let time = c.u16(sprite + 2).wrapping_add(0x100);
    let lasts = c.u16(entry + 2);
    c.set_u16(sprite + 2, time);
    if i32::from(lasts as i16) <= i32::from(time) {
        c.set_u16(sprite + 2, time.wrapping_sub(lasts));
        c.set_u16(sprite, frame + 1);
        if frames <= frame + 1 {
            c.set_u32(sprite, 0);
        }
    }
}

/// The beam's and the sparks' render entries given back.
fn laser_free(c: &mut Ctx, n: u32) {
    let made = u32::from(c.u8(n + laser::SPARKS_MADE)).min(0x40);
    for ref_index in [GLOW_KEY, TRAIL_KEY] {
        c.e.render.push(RenderCall::Destroy { object: n, ref_index });
    }
    for i in 0..made {
        c.e.render.push(RenderCall::Destroy { object: n + laser::SPARK_SPRITE + i * 4, ref_index: 0 });
    }
}

/// The beam at the frame's end: five lines from the source, its width at random every frame, that meet at the path's
/// newest point; its entry given back once it has no strength.
fn beam_draw(c: &mut Ctx, n: u32) {
    let strength = c.f32(n + laser::STRENGTH);
    if strength <= 0.0 {
        c.set_u32(n + laser::BEAM_ON, 0);
        c.e.render.push(RenderCall::Destroy { object: n, ref_index: BEAM_KEY });
        return;
    }
    let to = c.vec(newest(c, c.u32(n + laser::PATH)));
    let from = c.vec(c.u32(n + laser::SOURCE_MAT) + mat::WORLD_PLACE);
    let world = c.mat(c.u32(n + laser::PARTS_MAT) + mat::WORLD);
    let placed = mul(&c.mat(FILE.view), &world);
    let width = (random_unit(c) - 1.0) * 0.3 + 0.1;
    let (from, to) = ([from[0], from[1], from[2], 1.0], [to[0], to[1], to[2], 1.0]);
    let way = sub4(to, from);
    let u = vu0_normalize(way);
    let inner = [u[1] * width, -(u[0] * width), 0.0, 0.0];
    let outer = [inner[0] * width * 5.0, inner[1] * width * 5.0, 0.0, 0.0];
    let end = add4(way, from);
    let packet = model_head(c, BEAM_MODEL, 10, 10, 0x48, 4);
    let start = [add4(from, outer), add4(from, inner), from, sub4(from, inner), sub4(from, outer)];
    // (All five lines end at the first one's end.)
    let lines = start.into_iter().chain([add4(end, outer); 5]);
    for (i, v) in lines.enumerate() {
        c.set_vec(BEAM_MODEL + 0x28 + i as u32 * 0x10, [v[0], v[1], v[2], 1.0]);
    }
    let bytes = |v: [f32; 4]| u32::from_le_bytes(v.map(|x| (x * 255.0) as i32 as u8));
    let edge = bytes([0.0, 0.125, 0.5, 0.0]);
    let mid = bytes([0.5, 0.125, 0.0, strength * 0.1875]);
    let core = bytes([0.9375, 0.5, 0.5, strength]);
    for (i, (a, b)) in [(edge, mid), (mid, core), (core, mid), (mid, edge)].into_iter().enumerate() {
        let i = i as u32;
        quad(c, packet, i, [a, b, a, b], [i, i + 1, i + 5, i + 6]);
    }
    let flags = 0x2000 | FLOAT_VERTICES | 4;
    let draw = made_model(n, BEAM_KEY, BEAM_MODEL, flags, 0x48, placed, Some(placed));
    c.e.render.push(draw);
}

/// The fan at the frame's end: from the source over the last sixteen points of the path, fainter toward the older.
fn fan_draw(c: &mut Ctx, n: u32) {
    let strength = c.f32(n + laser::STRENGTH);
    if strength <= 0.0 {
        c.set_u32(n + laser::FAN_ON, 0);
        c.e.render.push(RenderCall::Destroy { object: n, ref_index: FAN_KEY });
        return;
    }
    let path = c.u32(n + laser::PATH);
    let count = u32::from(c.u16(path + path::KEPT)).min(0x10);
    if count < 2 {
        return;
    }
    let from = c.vec(c.u32(n + laser::SOURCE_MAT) + mat::WORLD_PLACE);
    let world = c.mat(c.u32(n + laser::PARTS_MAT) + mat::WORLD);
    let placed = mul(&c.mat(FILE.view), &world);
    let [(first, a), (second, b)] = runs(c, path);
    let newest_first: Vec<u32> = (0..b)
        .rev()
        .map(|i| second + i * 0x10)
        .chain((0..a).rev().map(|i| first + i * 0x10))
        .take(count as usize)
        .collect();
    let packet = model_head(c, FAN_MODEL, count, 0x11, 0x48, count - 1);
    c.set_vec(FAN_MODEL + 0x28, from);
    for (i, &at) in newest_first.iter().enumerate() {
        let p = c.vec(at);
        c.set_vec(FAN_MODEL + 0x38 + i as u32 * 0x10, [p[0], p[1], p[2], 1.0]);
    }
    let step = 64.0 / count as f32;
    let rim = |left: u32| {
        let alpha = (step * left as f32 * strength).round_ties_even() as i32 as u32;
        alpha << 24 | 0xff_0000
    };
    for i in 1..count {
        let left = count - i;
        quad(c, packet, i - 1, [0xff_0000, rim(left + 1), 0xff_0000, rim(left)], [0, i, 0, i + 1]);
    }
    let flags = 0x2000 | FLOAT_VERTICES | 4;
    let draw = made_model(n, FAN_KEY, FAN_MODEL, flags, 0x48, placed, Some(placed));
    c.e.render.push(draw);
}

/// The bursts' task: from 1.6 seconds on, ten bursts a tenth of a second apart at the path's points; from the sixth
/// the hits land; the trail fades once they start.
fn bursts(c: &mut Ctx, task: u32, o: u32) {
    if c.held() {
        return;
    }
    let f = FILE;
    let i = c.u32(o + beam::BURST);
    if i != 0 {
        let at = o + beam::LASER + laser::TRAIL_STRENGTH;
        let v = c.f32(at) - 0.04;
        c.set_f32(at, if v < 0.0 { 0.0 } else { v });
    }
    if c.u32(o + beam::BURSTS_ON) != 1 {
        return;
    }
    let t = c.f32(o + beam::BURST_TIME) + FRAME_TIME;
    c.set_f32(o + beam::BURST_TIME, t);
    if t < c.f32(o + beam::BURST_NEXT) {
        return;
    }
    if 4 < i {
        let attacker = c.u32(f.attacker) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
    }
    let p = c.vec(o + beam::PATH + path::BURST_POINTS + i * 0x10);
    if 0.0 < p[3] {
        let on_body = c.u32(TARGET_KIND) == KIND_BODY;
        let place = o + beam::BURST_PLACE + i * 0x2c;
        let y = if on_body { p[1] } else { p[1] - 1.0 };
        c.vec_init(place, Class::Vec, f.roots[0], [p[0], y, p[2], 1.0]);
        let scale = o + beam::BURST_SCALE + i * 0x2c;
        let r = random_unit(c) - 1.0;
        let size = if on_body { r * 0.4 + 0.2 } else { r * 0.2 + 0.1 };
        c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
        let m = o + beam::BURST_MAT + i * 0x14c;
        c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
        part(c, o + beam::BURST_PART + i * 0x100, m, if on_body { 4 } else { 1 });
    }
    if i == 0 {
        sound(c, f.parts_mat, MIDDLE, 3);
        sound(c, f.parts_mat, MIDDLE, 4);
    }
    c.set_u32(o + beam::BURST, i + 1);
    if 9 < i + 1 {
        c.item_remove(task);
    }
    let next = c.f32(o + beam::BURST_NEXT) + 0.1;
    c.set_f32(o + beam::BURST_NEXT, next);
}

/// The beam's end: the aim moved along the run and spun; past three quarters of it the beam fades, then no more points
/// are laid; two seconds later it is gone.
fn beam_end(c: &mut Ctx, task: u32, o: u32) {
    if c.held() {
        return;
    }
    for k in 0..3 {
        let at = o + beam::AIM_ANGLES + node::VALUE + 4 * k;
        let v = c.u32(at).wrapping_add(c.u32(o + beam::SPINS + 4 * k));
        c.set_u32(at, v);
    }
    let along = c.f32(o + beam::PATH + path::ALONG);
    let by = scale3(c.vec(RUN_WAY), along);
    let at = add4(c.vec(RUN_START), [by[0], by[1], by[2], 0.0]);
    c.set_vec(AIM + node::VALUE, at);
    let laser = o + beam::LASER;
    match c.u32(o + beam::END_STATE) {
        0 => {
            if 0.75 < along {
                let v = c.f32(laser + laser::STRENGTH) - 0.15;
                c.set_f32(laser + laser::STRENGTH, v);
            }
            if c.f32(laser + laser::STRENGTH) < 0.0 {
                c.set_u16(o + beam::PATH + path::LAYING, 0);
                c.set_f32(laser + laser::STRENGTH, 0.0);
                c.set_f32(o + beam::END_TIME, 0.0);
                c.set_u32(o + beam::END_STATE, 2);
            }
        }
        2 => {
            let t = c.f32(o + beam::END_TIME) + FRAME_TIME;
            c.set_f32(o + beam::END_TIME, t);
            if 2.0 <= t {
                c.unlink(laser);
                laser_free(c, laser);
                c.item_remove(task);
            }
        }
        _ => {}
    }
}

/// EgoLookAng's run: the angles from its one point to its other (up or down, then around), its offsets added, the
/// parent's angles moved that way by its eases.
pub fn look_run(c: &mut Ctx, n: u32, frame: u8) {
    let parent = c.u32(n + node::PARENT);
    let (from, to) = (c.u32(n + look::FROM), c.u32(n + look::TO));
    c.run_node(from, frame);
    c.run_node(to, frame);
    let d = sub4(c.vec(from + node::VALUE), c.vec(to + node::VALUE));
    let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt() as f32;
    let units = |a: f32| ((a * 32768.0) / std::f32::consts::PI) as i32;
    let angles = [units(heading_of([level, 0.0, d[1], 0.0])), units(4.712_389 - heading_of(d)), 0i32];
    for k in (0..3).rev() {
        let at = 4 * k as u32;
        let to = angles[k].wrapping_add(c.u32(n + look::OFFSETS + at) as i32);
        let now = c.u32(parent + node::VALUE + at) as i32;
        let mut by = i32::from(to as i16) - i32::from(now as i16);
        if by > 0x8000 {
            by -= 0x1_0000;
        } else if by < -0x8000 {
            by += 0x1_0000;
        }
        let step = (c.f32(n + look::EASES + at) * by as f32) as i32;
        c.set_u32(parent + node::VALUE + at, now.wrapping_add(step) as u32);
    }
}

/// The camera's task (in its own tag), the blur and the colour ramps.
fn camera_task_init(c: &mut Ctx) {
    let root = FILE.roots[1];
    c.task_add_to(CAMERA_TAG, CAMERA_TASK, CAMERA_JOB, 0);
    c.set_u32(CAMERA_STATE, 0);
    c.node_init(BLUR, Class::EgdBlur, root);
    c.set_u8(BLUR_STRENGTH, 1);
    c.set_u32(COLOURS_HELD, 1);
    c.colour_init(COLOURS, root);
    if short(c) {
        for at in COLOUR_ENDS {
            c.set_f32(COLOURS + at, 0.5);
        }
        c.colour_ramp(COLOURS, 1.0);
    }
}

/// EgoCamera's construction: its matrix under the parts' with its own nodes, the effects' camera taken and stopped.
fn camera_init(c: &mut Ctx) {
    let n = CAMERA;
    c.node_init(n, Class::Camera, CAMERA_ROOTS[0]);
    c.set_u32(n + camera::FOCUS_NODE, 0);
    c.set_u8(n + camera::SWITCHES, 0);
    c.vec_init(n + camera::PLACE, Class::Vec, n, [0.0, 0.0, 0.0, 1.0]);
    c.vec_init(n + camera::SCALE, Class::Vec, n, [1.0; 4]);
    c.vec_init(n + camera::EYE_IN_MAT, Class::Vec, n, [0.0, 0.0, 0.0, 1.0]);
    c.ivec_init(n + camera::ANGLES, n, [0; 3]);
    let nodes = [n + camera::PLACE, n + camera::ANGLES, n + camera::SCALE];
    c.std_mat_init(n + camera::MAT, n, FILE.parts_mat, nodes[0], nodes[1], nodes[2]);
    let handle = c.h.api.as_deref_mut().map_or(0, |x| {
        x.special_camera_pause(1);
        let handle = x.camera_get(1, 0, 7);
        x.camera_move_stop(handle, 0);
        x.camera_move_stop(handle, 1);
        handle
    });
    c.set_u32(n + camera::HANDLE, handle);
}

/// EgoCamera's run: the eye and what it looks at given to the camera.
pub fn camera_run(c: &mut Ctx, n: u32, frame: u8) {
    let switches = c.u8(n + camera::SWITCHES);
    let handle = c.u32(n + camera::HANDLE);
    let focus = if switches & 1 == 0 {
        let world = c.mat(n + camera::MAT + mat::WORLD);
        let eye = apply4(&world, c.vec(n + camera::EYE_IN_MAT + node::VALUE));
        c.set_vec(n + camera::EYE, eye);
        Some(row(&world, 3))
    } else if switches & 2 == 0 {
        let to = c.u32(n + camera::FOCUS_NODE);
        (to != 0).then(|| {
            c.run_node(to, frame);
            c.vec(to + node::VALUE)
        })
    } else {
        Some(c.vec(n + camera::FOCUS_POINT))
    };
    let eye = c.vec(n + camera::EYE);
    if let Some(api) = c.h.api.as_deref_mut() {
        if let Some(focus) = focus {
            api.camera_set_vec(handle, 0, focus);
        }
        api.camera_set_vec(handle, 1, eye);
    }
}

fn camera_call(c: &mut Ctx, f: impl FnOnce(&mut dyn super::sdk::EffectApi, u32)) {
    let handle = c.u32(CAMERA + camera::HANDLE);
    if let Some(api) = c.h.api.as_deref_mut() {
        f(api, handle);
    }
}

/// The eye as set, looking at a node; the camera's own matrix back on the parts'.
fn camera_on(c: &mut Ctx, focus: u32) {
    let s = c.u8(CAMERA + camera::SWITCHES) | 1;
    c.set_u8(CAMERA + camera::SWITCHES, s);
    c.set_u32(CAMERA + camera::MAT + mat::PARENT, FILE.parts_mat);
    c.set_f32(CAMERA + camera::SCALE + 0x28, 1.0);
    c.set_u32(CAMERA + camera::FOCUS_NODE, focus);
}

/// The camera's script: Valefor from below with its summoner beside it, around it as the light gathers, the last frames
/// close to its beak, then along the beam's run until it is over.
fn camera_script(c: &mut Ctx, task: u32) {
    let t = c.f32(CAMERA_TIME) + FRAME_TIME;
    c.set_f32(CAMERA_TIME, t);
    let angles = CAMERA + camera::ANGLES + node::VALUE;
    let turn_by = |c: &mut Ctx, x: i32, y: i32| {
        let v = [c.u32(angles).wrapping_add_signed(x), c.u32(angles + 4).wrapping_add_signed(y)];
        c.set_u32(angles, v[0]);
        c.set_u32(angles + 4, v[1]);
    };
    let distance = CAMERA + camera::SCALE + 0x28;
    let short = short(c);
    let mut state = c.u32(CAMERA_STATE);
    if state == 0 {
        camera_init(c);
        camera_call(c, |api, h| api.camera_set_distance(h, 600.0));
        let (body, attacker) = (c.u32(ATTACKER_BODY), c.u32(FILE.attacker) as u8);
        let world = c.mat(BODY_MAT + mat::ROWS);
        c.eg.orgs.push((body, BODY_MAT + mat::ROWS));
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_org(body, Some(world));
            if !short {
                api.effect_motion(attacker, 0xb9);
            }
        }
        state = 1;
        // (The short version begins where the full one's beam does.)
        if short {
            c.set_f32(CAMERA_TIME, 4.5);
            camera_to_run(c, task, 4.5);
            return;
        }
    }
    match state {
        1 => {
            camera_below(c);
            c.set_u32(CAMERA_STATE, 2);
        }
        2 => {
            let x = c.f32(CAMERA + camera::EYE) + 0.1;
            c.set_f32(CAMERA + camera::EYE, x);
            if 1.3 <= t {
                c.set_u32(CAMERA_STATE, 3);
            }
        }
        3 | 4 => {
            if state == 3 {
                for at in COLOUR_ENDS {
                    c.set_f32(COLOURS + at, 0.5);
                }
                c.colour_ramp(COLOURS, 0.02);
                let z = (1.0 / c.f32(BODY_SCALE + 0x28)) * -90_000.0;
                c.set_f32(CAMERA + camera::EYE_IN_MAT + 0x24, z);
                let s = c.u8(CAMERA + camera::SWITCHES) & 0xfc;
                c.set_u8(CAMERA + camera::SWITCHES, s);
                c.set_u32(CAMERA + camera::MAT + mat::PARENT, BODY_MAT);
                c.set_f32(CAMERA + camera::PLACE + 0x20, -12.0);
                c.set_u32(angles, 0x1c78);
                c.set_u32(angles + 4, 0x400);
                c.set_f32(distance, CLOSE);
                c.set_u32(CLOSING_FRAME, 0);
                let slot = c.u32(SUMMONER + 0x50) as u8;
                if c.u16(SUMMONER + 0x90) & 1 == 0
                    && let Some(api) = c.h.api.as_deref_mut()
                {
                    let home = api.home_place(slot);
                    api.set_place(slot, home);
                }
                c.set_u32(CAMERA_STATE, 4);
            }
            let v = c.f32(distance) - 0.0015;
            c.set_f32(distance, v);
            turn_by(c, -0x82, -100);
            let x = c.f32(CAMERA + camera::PLACE + node::VALUE) - 0.09;
            c.set_f32(CAMERA + camera::PLACE + node::VALUE, x);
            if 4.5 <= t {
                c.set_u32(CAMERA_STATE, 5);
                c.set_u8(BLUR_STRENGTH, 0x40);
                c.set_f32(BLUR_SIZE, 0.9);
            }
        }
        5 => {
            turn_by(c, -100, -100);
            let i = c.u32(CLOSING_FRAME) as i32;
            c.set_f32(distance, i as f32 * 0.030_000_001 + CLOSE);
            c.set_u32(CLOSING_FRAME, (i + 1) as u32);
            if i < 12 {
                return;
            }
            camera_to_run(c, task, t);
        }
        6 => camera_along(c, task, t, false),
        101 => camera_along(c, task, t, true),
        _ => {}
    }
}

/// The view of the beam's run taken: on a big body its first frame runs at once.
fn camera_to_run(c: &mut Ctx, task: u32, t: f32) {
    if c.u32(TARGET_KIND) == KIND_BODY {
        camera_at_body(c);
        c.set_u32(CAMERA_STATE, 101);
        camera_along(c, task, t, true);
    } else {
        camera_at_run(c);
        c.set_u32(CAMERA_STATE, 6);
    }
}

/// How near the eye is as it goes around (of the way in its matrix).
const CLOSE: f32 = 0.425;

/// The battle areas whose ground needs the eye elsewhere (the label's high half).
const AREA_LOW: u32 = 0xd4_0000;
const AREA_FAR: u32 = 0x247_0000;
const AREA_BACK: u32 = 0x24a_0000;

/// The first view: from the ground before the attacker up at it, its summoner put before it too.
fn camera_below(c: &mut Ctx) {
    let size = 1.0 / c.f32(BODY_SCALE + 0x28);
    let s = c.u8(CAMERA + camera::SWITCHES) | 1;
    c.set_u8(CAMERA + camera::SWITCHES, s);
    c.set_u32(CAMERA + camera::FOCUS_NODE, BODY_PLACE);
    let world = c.mat(BODY_MAT + mat::WORLD);
    let mut eye = apply4(&world, [size * 40_000.0, 0.0, size * -50_000.0, 1.0]);
    let slot = summoner(c);
    let attacker = c.u32(FILE.attacker) as u8;
    let ground = |c: &Ctx, slot: u8| {
        c.h.api.as_deref().map_or(0.0, |x| match x.chr_handle(slot) {
            0 => 0.0,
            h => x.chr_ground(h),
        })
    };
    eye[1] = ground(c, attacker) - 8.0;
    if c.h.api.as_deref().map_or(0, |x| x.battle_label()) == AREA_LOW {
        eye[1] -= 20.0;
    }
    c.set_vec(CAMERA + camera::EYE, eye);
    let mut at = apply4(&world, [size * 20_000.0, 0.0, size * -25_000.0, 1.0]);
    at[1] = ground(c, slot);
    let (slot, body) = (c.u32(SUMMONER + 0x50) as u8, c.u32(SUMMONER + 0x54));
    let own = c.u16(SUMMONER + 0x90) & 1 == 0;
    if let Some(api) = c.h.api.as_deref_mut() {
        if own {
            api.set_place(slot, at);
        }
        api.cloth_reset(body);
    }
}

/// The view of the run on the ground: from behind its start, looking along it.
fn camera_at_run(c: &mut Ctx) {
    let ground = c.f32(FILE.ground);
    let u = vu0_normalize(c.vec(TO_MIDDLE));
    let start = c.vec(RUN_START);
    c.vec_init(FOCUS, Class::Vec, CAMERA_ROOTS[0], [start[0], ground, start[2], start[3]]);
    camera_call(c, |api, h| api.camera_set_distance(h, 600.0));
    camera_on(c, FOCUS);
    let mut eye = [start[0] - u[0] * 90.0, ground - 15.0, start[2] - u[2] * 90.0, start[3]];
    let (back, up) = match c.h.api.as_deref().map_or(0, |x| x.battle_label()) {
        AREA_FAR => (60.0, 200.0),
        AREA_BACK => (30.0, 100.0),
        _ => (0.0, 0.0),
    };
    eye = [eye[0] - u[0] * back, eye[1] - up, eye[2] - u[2] * back, eye[3]];
    if c.u32(TARGET_KIND) == KIND_SCALE {
        eye[1] -= 20.0;
    }
    c.set_vec(CAMERA + camera::EYE, eye);
    let speed = scale3(vu0_normalize(c.vec(RUN_WAY)), 20.0);
    c.set_vec(FOCUS_SPEED, speed);
    c.set_f32(ROLL_LEFT, ROLL);
    c.set_f32(FOCUS_RISE, 1.0);
    c.set_f32(SHAKE, 30.0);
    c.set_f32(FLASH, 0.5);
    c.set_f32(FLASH_HELD, 0.5);
}

/// The roll the camera ends at on the ground, and the one it has before a big body.
const ROLL: f32 = 0.314_159_27;
const BODY_ROLL: f32 = f32::from_bits(0x3e71_463b);

/// The view of a big body: from before it, by which one it is.
fn camera_at_body(c: &mut Ctx) {
    let u = vu0_normalize(c.vec(TO_MIDDLE));
    let middle = c.vec(MIDDLE + node::VALUE);
    c.vec_init(FOCUS, Class::Vec, CAMERA_ROOTS[0], middle);
    camera_call(c, |api, h| api.camera_set_distance(h, 800.0));
    camera_on(c, FOCUS);
    let target = c.u8(FILE.targets);
    // Back from the middle, up, to the side; the focus' first way along the run and its speed.
    let (back, up, side, ahead, speed) = match c.u32(TARGET_ID) {
        0x1088 => (-170.0, 40.0, -100.0, 80.0, 5.0),
        0x1089 => (-150.0, 40.0, 100.0, -80.0, -5.0),
        0x108c => (-300.0, 40.0, -100.0, 80.0, 5.0),
        _ => match c.h.api.as_deref().map_or(0, |x| x.record_u8(target, STANCE)) {
            0 => (-600.0, 40.0, 130.0, 100.0, 4.0),
            2 => (-600.0, -50.0, 130.0, 100.0, 4.0),
            _ => (-600.0, 80.0, -50.0, 80.0, 4.0),
        },
    };
    let eye = [u[0] * back + middle[0], middle[1] - up, u[2] * back + middle[2], middle[3]];
    let eye = add4(eye, scale3([u[2], 0.0, -u[0], 0.0], side));
    c.set_vec(CAMERA + camera::EYE, eye);
    let way = vu0_normalize(c.vec(RUN_WAY));
    let focus = FOCUS + node::VALUE;
    c.set_f32(focus, way[0] * ahead + middle[0]);
    c.set_f32(focus + 8, way[2] * ahead + middle[2]);
    c.set_vec(FOCUS_SPEED, scale3(way, speed));
    camera_call(c, |api, h| api.camera_set_roll(h, BODY_ROLL));
    c.set_f32(FOCUS_RISE, 1.0);
    c.set_f32(SHAKE, 60.0);
    c.set_f32(FLASH, 0.5);
    c.set_f32(FLASH_HELD, 0.5);
}

/// The view along the run: the point looked at goes on slower and slower; as the bursts start the scene's colours come
/// back, with a flash and a shake; then the script ends.
fn camera_along(c: &mut Ctx, task: u32, t: f32, on_body: bool) {
    let focus = FOCUS + node::VALUE;
    let speed = c.vec(FOCUS_SPEED);
    let by = if on_body { [-speed[0], -speed[2]] } else { [speed[0], speed[2]] };
    let at = [c.f32(focus) + by[0], c.f32(focus + 8) + by[1]];
    c.set_f32(focus, at[0]);
    c.set_f32(focus + 8, at[1]);
    c.set_u8(BLUR_STRENGTH, 0);
    c.set_f32(BLUR_SIZE, 1.0);
    c.set_vec(FOCUS_SPEED, scale3(speed, if on_body { 0.95 } else { 0.75 }));
    if !on_body {
        let left = c.f32(ROLL_LEFT);
        camera_call(c, |api, h| api.camera_set_roll(h, ROLL - left));
        c.set_f32(ROLL_LEFT, left * 0.9);
    }
    if 6.3 <= t {
        if c.u32(COLOURS_HELD) != 0 {
            for at in COLOUR_ENDS {
                c.set_f32(COLOURS + at, 1.0);
            }
            c.colour_ramp_end(COLOURS, 0.02, 1.0);
            c.set_u32(COLOURS_HELD, 0);
        }
        let flash = (c.f32(FLASH_HELD) + c.f32(FLASH)) * 120.0;
        c.set_u8(BLUR_STRENGTH, flash as i32 as u8);
        let shake = (random_unit(c) - 1.49) * c.f32(SHAKE);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.screen_offset(0, shake.to_bits());
        }
        for at in [SHAKE, FLASH] {
            let v = c.f32(at) * 0.9;
            c.set_f32(at, v);
        }
    }
    if 6.7 <= t {
        let rise = c.f32(FOCUS_RISE);
        let y = c.f32(focus + 4) - rise;
        c.set_f32(focus + 4, y);
        c.set_f32(FOCUS_RISE, rise * 0.9);
    }
    if (if on_body { 7.0 } else { 7.5 }) <= t {
        let v = c.f32(FLASH_HELD) * 0.78;
        c.set_f32(FLASH_HELD, v);
    }
    if (if on_body { 7.5 } else { 8.0 }) <= t {
        c.unlink(BLUR);
        c.item_remove(task);
    }
}

/// EgdBlur's run in this file: the radial blur about a point a little below the screen's middle.
pub fn blur_run(c: &mut Ctx, n: u32) {
    let (strength, size) = (c.u8(n + 0x1c), c.f32(n + 0x20));
    if strength == 0 || size <= 0.0 {
        return;
    }
    let Some(m) = c.h.et.as_deref_mut() else { return };
    m.blur_effect(0);
    let centre = [f32::from_bits(0x3eff_8000), f32::from_bits(0x3f3b_6276), 0.0, 0.0];
    m.blur_params([1.0, 1.0, 1.0, f32::from(strength) * 0.007_812_5], [1.0 / size, 1.0 / size], centre);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chr::elements::IDENTITY;
    use crate::chr::solid::{Standing, StandingPart, Triangle};

    /// Two walls across x at 2 and 6: the ray meets the near one, the last one with `last`, and none beside them.
    #[test]
    fn a_ray_meets_the_first_wall() {
        let wall = |x: f32| [[x, -5.0, -5.0, 1.0], [x, 5.0, -5.0, 1.0], [x, 0.0, 9.0, 1.0]];
        let triangle = |k: u16| Triangle { vertices: [k, k + 1, k + 2], uvs: [[0.0; 2]; 3] };
        let mesh = Standing {
            texture: "".into(),
            parts: vec![StandingPart {
                bone: IDENTITY,
                vertices: wall(2.0).into_iter().chain(wall(6.0)).collect(),
                runs: vec![vec![triangle(0), triangle(3)]],
            }],
        };
        let hit = HitMesh { mesh, bones: vec![0] };
        let (from, way) = ([0.0, 0.0, 0.0, 1.0], [10.0, 0.0, 0.0, 0.0]);
        let bone = |_| Some(IDENTITY);
        assert_eq!(hit.meet(bone, from, way, false).map(|p| p[0]), Some(2.0));
        assert_eq!(hit.meet(bone, from, way, true).map(|p| p[0]), Some(6.0));
        assert_eq!(hit.meet(bone, [0.0, 50.0, 0.0, 1.0], way, false), None);
    }
}
