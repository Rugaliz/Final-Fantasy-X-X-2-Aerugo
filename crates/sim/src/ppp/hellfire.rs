//! Hellfire, Ifrit's Overdrive (0307): fire gathers in Ifrit's hands and streams into a ball of it, the targets are
//! lifted and circle over it, Ifrit leaps above them and throws the fire into them, lands, tears a rock out of the
//! ground (eighteen pieces drawn by the effect itself) and hurls it up, where it bursts; the targets fall back with
//! their hits. Ifrit's body is held by a matrix of the effect's, the targets' by one each. 0605 is its short version (a
//! known command with short animations): from Ifrit's landing on, the targets already in the air. Decompiles:
//! work/decomp/magic0307 and magic0605. Belgemine's Ifrit has files of its own ([`foe`]).

mod foe;

pub(super) use foe::FoeStep;

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host, rigid_inverse};
use super::overdrives::{Fade, MotionSeq, OverdriveState, Shake, held_body_matrix, move_held, turned, wrap};
use super::sdk::{EffectSound, Frame, TaskEnd};
use super::sins_pull::{About, BlurRamp, Zoom};
use super::timeline::{Script, SpritePool};
use super::vfx::WorldToTexture;
use super::{ModelDraw, RenderCall, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z};
use std::f32::consts::PI;

/// What differs between the two files.
#[derive(Debug, PartialEq)]
struct HellfireFile {
    short: bool,
    script: u32,
    /// The file's sounds, pad shakes and later textures (its particles lie in another OEF2 file).
    sounds: u32,
    /// The rock's first image record; the shapes of its dust and of the flames in the particle group.
    first_piece: u32,
    dust: u32,
    flame: u32,
    /// The part records of the circle, the fire in the hands and its streams, and of Ifrit's landing.
    circle: u32,
    hand: u32,
    stream: u32,
    foot: u32,
    /// The part records of the pillar's end, the burst and a target's landing.
    pillar_end: u32,
    burst: u32,
    landing: u32,
    /// The last view's point, put at the targets' middle.
    last_view: u32,
    /// Belgemine's Ifrit's.
    foe: Option<foe::FoeFile>,
}

const FULL: HellfireFile = HellfireFile {
    short: false,
    script: 0x1001_0dc0,
    sounds: 0x1001_1920,
    first_piece: 0x1a,
    dust: 2,
    flame: 0,
    circle: 7,
    hand: 0xb,
    stream: 1,
    foot: 2,
    pillar_end: 4,
    burst: 0,
    landing: 0xd,
    last_view: 0x1001_0fb8,
    foe: None,
};
const SHORT: HellfireFile = HellfireFile {
    short: true,
    script: 0x1000_d240,
    sounds: 0x1000_e010,
    first_piece: 0xd,
    dust: 5,
    flame: 0,
    circle: 0,
    hand: 0,
    stream: 0,
    foot: 0,
    pillar_end: 6,
    burst: 4,
    landing: 5,
    last_view: 0x1000_d400,
    foe: None,
};

fn hellfire_file(magic: u32) -> Option<&'static HellfireFile> {
    match magic {
        307 => Some(&FULL),
        605 => Some(&SHORT),
        563 => Some(&foe::FULL),
        612 => Some(&foe::SHORT),
        _ => None,
    }
}

/// The second OEF2 of file `magic`, when it is one of them.
pub(super) fn sounds(magic: u32) -> Option<u32> {
    hellfire_file(magic).map(|f| f.sounds)
}

const SPRITES: usize = 0x200;

/// The parts the timeline names: where they lie in the file's part block.
const PART_BURST: u32 = 0x101a_1b20;
const PART_LANDING: u32 = 0x101a_1d80;
const PART_PILLAR: u32 = 0x101a_1eb0;
const PART_PILLAR_END: u32 = 0x101a_1fe0;
const PART_BLAST: u32 = 0x101a_2110;
const PART_LIFT: u32 = 0x101a_2240;
const PART_CIRCLE: u32 = 0x101a_2370;
const PART_CHARGE: u32 = 0x101a_24a0;
const PART_THROWN: u32 = 0x101a_25d0;
const PART_GROUND: u32 = 0x101a_2960;

/// Ifrit's elements: the hands, the feet the dust follows, the mouth.
const HANDS: [u32; 2] = [0x11, 0x37];
const FEET: [u32; 2] = [0x92, 0xa3];
const MOUTH: u32 = 0x5c;

/// The rock's pieces: how many, their size.
const PIECES: usize = 18;
const PIECE_SIZE: f32 = 0.045;
/// The colour they are drawn in and the render state of a new entry.
const PIECE_COLOUR: [u8; 4] = [0x4c, 0x4c, 0x4c, 0x80];
const PIECE_CREATE: u32 = 0x248;

/// The texture page the map is drawn into, and the corners it is seen between.
const MAP_PAGE: u32 = 0x3900;
const MAP_ASKED: WorldToTexture = WorldToTexture {
    page: MAP_PAGE,
    matrix: IDENTITY,
    from: [-4.9, 0.0, -4.9, 1.0],
    to: [4.8, 0.0, 4.8, 1.0],
    asked: 0,
};

/// The heights of the camera way that differ on some battles' grounds.
const CAMERA_HEIGHTS: [u32; 5] = [0x1001_00d4, 0x1001_00e0, 0x1001_00ec, 0x1001_00f8, 0x1001_0104];

/// The functions its timeline calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellfireStep {
    /// The scene's focus and the light going down (10002940).
    Dim,
    /// Ifrit's jump starts (10002990), goes on (100029f0, each frame), comes from above (10002a30).
    Jump,
    Move,
    JumpAbove,
    /// The circle on the ground (10002aa0), the fire in the hands (10002b70) and its streams (10003350).
    Circle,
    HandFire,
    Streams,
    /// The burst that lifts the targets (100034c0) and their lift (10003c70).
    Burst,
    LiftTargets,
    /// Ifrit above the targets (100040d0), the fire at its mouth (10004720), thrown (100050f0).
    Above,
    Charge,
    Throw,
    /// The pillar of fire hidden (10005220), shown (10005230), its end (10005270).
    HidePillar,
    ShowPillar,
    EndPillar,
    /// Ifrit's landing (100055e0), the rock torn out (10006bc0) and gone (10006e50).
    Land,
    TearRock,
    RockGone,
    /// The last view (100079b0), the targets' fall (10007000), the embers over them (10007440, each frame), the
    /// light back (10007980).
    LastView,
    DropTargets,
    Embers,
    LightBack,
}

impl HellfireStep {
    pub(super) fn of(addr: u32) -> Option<HellfireStep> {
        use HellfireStep::*;
        Some(match addr {
            0x1000_2940 | 0x1000_8290 => Dim,
            0x1000_2990 => Jump,
            0x1000_29f0 => Move,
            0x1000_2a30 => JumpAbove,
            0x1000_2aa0 => Circle,
            0x1000_2b70 => HandFire,
            0x1000_3350 => Streams,
            0x1000_34c0 => Burst,
            0x1000_3c70 | 0x1000_87f0 => LiftTargets,
            0x1000_40d0 => Above,
            0x1000_4720 => Charge,
            0x1000_50f0 => Throw,
            0x1000_5220 => HidePillar,
            0x1000_5230 => ShowPillar,
            0x1000_5270 | 0x1000_8c30 => EndPillar,
            0x1000_55e0 | 0x1000_8ca0 => Land,
            0x1000_6bc0 | 0x1000_a100 => TearRock,
            0x1000_6e50 | 0x1000_a390 => RockGone,
            0x1000_79b0 | 0x1000_af20 => LastView,
            0x1000_7000 | 0x1000_a540 => DropTargets,
            0x1000_7440 | 0x1000_a980 => Embers,
            0x1000_7980 | 0x1000_aef0 => LightBack,
            _ => return None,
        })
    }
}

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellfireJob {
    /// The timeline, Ifrit's motions and the camera (10001510); the parts and the end (100015a0).
    Scene,
    Parts,
    /// The streams from the hands (10002be0), the lifted targets (10003770), the thrown fire (1000b030).
    Streams,
    Targets,
    Thrown,
    /// The dust at the hands after the landing (10005310), under the rock (10005a50), the rock (10006b80).
    HandDust,
    RockDust,
    Rock,
}

/// Its parts' callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellfireCall {
    /// The part at Ifrit's element `value` (10002b30).
    Hand,
    /// The part before the mouth for its first 0x3b frames (100045b0); then drifting off (100045e0).
    Mouth,
    Drift,
    /// The blast's embers (10004890), the pillar growing (10004da0), the burst facing the camera (100063e0).
    BlastEmbers,
    Grow,
    FaceCamera,
    /// A target back on the ground, with its hits (10006f10).
    TargetDown,
}

/// A stream of fire from a hand: its part, the four points of its way, how far along it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Stream {
    part: usize,
    points: [[f32; 4]; 4],
    along: f32,
    left: i32,
}

/// A target in the air.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Lifted {
    velocity: f32,
    pull: f32,
    turn: [f32; 3],
    place: [f32; 4],
    scale: f32,
    /// Where it is about the middle, how fast that turns, and its distance from and to.
    around: f32,
    spin: f32,
    radius: (f32, f32),
    frames: i32,
    delay: i32,
    slow: bool,
    /// About the middle (else where it is: the fall).
    circling: bool,
    down: bool,
}

/// The fire Ifrit throws: its part, where to, its step a frame, whether it has begun to move.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Thrown {
    part: usize,
    to: [f32; 4],
    step: [f32; 4],
    moving: bool,
}

/// A piece of the rock: the middle of its model, its turns and shift and how they change.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Piece {
    middle: [f32; 4],
    turn: [f32; 3],
    spin: [f32; 3],
    shift: [f32; 3],
    velocity: [f32; 3],
    pull: [f32; 3],
}

/// What the rock does: held over Ifrit, on its way up, apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RockState {
    #[default]
    Held,
    Hurled,
    Apart,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rock {
    there: bool,
    state: RockState,
    left: i32,
    yaw: f32,
    pitch: f32,
    matrix: Mat,
    place: [f32; 3],
    velocity: [f32; 3],
    pull: [f32; 3],
    /// The dust's counts: its frames, and those between its puffs.
    dust: [i32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hellfire {
    file: &'static HellfireFile,
    /// The camera's own timeline and the frames run (Belgemine's Ifrit's).
    camera_script: Script,
    frames: i32,
    pub(super) rig: CameraRig,
    /// The matrix Ifrit is held by, its turns, its speed up and down and how that changes.
    held: Mat,
    turn: [f32; 3],
    velocity: f32,
    pull: f32,
    yaw: f32,
    /// Where Ifrit stands, the middle the targets circle about (on the ground, and 130 above), where Ifrit throws
    /// from and to beyond, where it lands.
    ground: [f32; 4],
    middle: [f32; 4],
    above: [f32; 4],
    perch: [f32; 4],
    release: [f32; 4],
    landing: [f32; 4],
    streams: Vec<Stream>,
    targets: Vec<Lifted>,
    thrown: Option<Thrown>,
    /// The mouth's fire: its step, how far it has drifted, the frames before it leaves.
    drift: ([f32; 4], [f32; 3], i32),
    hand_dust: [i32; 2],
    pieces: [Piece; PIECES],
    rock: Rock,
    /// Every target is down again; the scene is over.
    all_down: bool,
    over: bool,
}

/// The pitch and yaw of the way `d`.
fn way(d: [f32; 3]) -> (f32, f32) {
    let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
    let pitch = f64::from(d[1]).atan2(level) as f32;
    (pitch, turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32))
}

/// The point `ahead` along `yaw` from `p`.
fn ahead(p: [f32; 4], yaw: f32, ahead: f32) -> [f32; 4] {
    let v = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), [0.0, 0.0, ahead, 1.0]);
    [p[0] + v[0], p[1] + v[1], p[2] + v[2], 1.0]
}

/// The rows of `m` scaled by `k`.
fn scaled(mut m: Mat, k: f32) -> Mat {
    for row in 0..3 {
        for v in &mut m[row * 4..row * 4 + 3] {
            *v *= k;
        }
    }
    m
}

pub(super) fn fade(from: [u8; 4], to: [u8; 4], delay: i32, frames: i32, hold: i32) -> Fade {
    Fade { from, to, delay, left: frames, frames, hold, blend: 0x48 }
}

pub(super) fn add_fade(t: &mut Toolkit, od: &mut OverdriveState, f: Fade) {
    od.fades.push(f);
    t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
}

/// A ramp of the motion blur (to `frame`'s tasks: also from a part's callback).
pub(super) fn add_blur(frame: &mut Frame<Job, Callback>, od: &mut OverdriveState, ramp: [i32; 4]) {
    let [from, to, delay, frames] = ramp;
    od.blurs.push(BlurRamp { from, to, delay, left: frames, frames, flags: 0 });
    frame.tasks.add(1, Job::Blur(od.blurs.len() - 1));
}

fn add_shake(t: &mut Toolkit, od: &mut OverdriveState, way: [f32; 3], step: f32, delay: i32, frames: i32) {
    od.shakes.push(Shake { x: way, y: way, t: 0.0, step, delay, frames, flags: 3 });
    t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
}

fn add_zoom(t: &mut Toolkit, od: &mut OverdriveState, delay: i32, frames: i32) {
    od.zoom = Some(Zoom {
        colour: [0x80, 0x80, 0x80, 0x40],
        curve: [0.0, 0.05, 0.0],
        frames,
        left: frames,
        fades: 8,
        delay,
        size: [0; 2],
        about: Some(About::Camera),
    });
    t.frame.tasks.add(0, Job::PullZoom);
}

fn job(t: &mut Toolkit, j: HellfireJob) {
    t.frame.tasks.add(0, Job::Hellfire(j));
}

/// The timeline, the sprites and the parts of a file set up.
fn hellfire_tasks(t: &mut Toolkit, od: &mut OverdriveState, s: Hellfire) {
    od.script = Script { pc: s.file.script, ..Script::default() };
    od.motions = MotionSeq { done: true, ..MotionSeq::default() };
    od.sprites = Some(SpritePool::with_size(SPRITES));
    od.hellfire = Some(Box::new(s));
    t.frame.tasks.add(1, Job::Hellfire(HellfireJob::Scene));
    t.frame.tasks.add(0, Job::Sprites);
    t.frame.tasks.add(2, Job::Hellfire(HellfireJob::Parts));
}

/// The place the map is seen from for the rock's texture: `beside` from `at`, Ifrit's turn, a tenth of the size.
fn map_place(at: [f32; 4], yaw: f32, beside: [f32; 4]) -> Mat {
    let v = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), wrap(yaw - 1.221_730_6)), beside);
    let mut place = rot_y(&IDENTITY, wrap(yaw - 1.745_329_3));
    for k in 0..3 {
        place[12 + k] = (at[k] + v[k]) * 0.1;
    }
    place
}

impl Hellfire {
    /// The state at the start: Ifrit at `ground` turned `yaw`, the camera seen from there.
    fn new(
        file: &'static HellfireFile,
        api: &mut dyn super::sdk::EffectApi,
        t: &Toolkit,
        pieces: [Piece; PIECES],
        yaw: f32,
        ground: [f32; 4],
    ) -> Hellfire {
        let mut rig = CameraRig::start(api, t.frame.targets.actor);
        let mut seen = rot_y(&IDENTITY, yaw);
        seen[12..16].copy_from_slice(&ground);
        rig.set_local(seen);
        Hellfire {
            file,
            camera_script: Script::default(),
            frames: 0,
            rig,
            held: IDENTITY,
            turn: [0.0, yaw, 0.0],
            velocity: 0.0,
            pull: 0.0,
            yaw,
            ground,
            middle: [0.0; 4],
            above: [0.0; 4],
            perch: [0.0; 4],
            release: [0.0; 4],
            landing: [0.0; 4],
            streams: Vec::new(),
            targets: vec![Lifted::default(); t.frame.targets.slots.len()],
            thrown: None,
            drift: ([0.0; 4], [0.0; 3], 0),
            hand_dust: [0; 2],
            pieces,
            rock: Rock {
                there: false,
                state: RockState::Held,
                left: 0,
                yaw: 0.0,
                pitch: 0.0,
                matrix: IDENTITY,
                place: [0.0; 3],
                velocity: [0.0; 3],
                pull: [0.0; 3],
                dust: [0; 2],
            },
            all_down: false,
            over: false,
        }
    }

    /// Ifrit's matrix made again for its turns (10009820 and the turns), at `at`.
    fn hold(&mut self, api: &dyn super::sdk::EffectApi, attacker: u32, at: [f32; 4]) {
        self.held = held_body_matrix(api, attacker, self.turn);
        self.held[12..16].copy_from_slice(&at);
    }

    /// The matrix and place the rock's pieces are drawn by, at their size.
    fn rock_matrix(&self) -> Mat {
        let mut m = scaled(self.rock.matrix, PIECE_SIZE);
        m[12..15].copy_from_slice(&self.rock.place);
        m
    }
}

impl Effect {
    /// 100013f0 (at the start): the attacker faces the battle's middle.
    pub(super) fn hellfire_start(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(t.frame.targets.attacker_handle);
        let c = api.battle_centre();
        let (_, yaw) = way([c[0] - p[0], 0.0, c[2] - p[2]]);
        api.face(t.frame.targets.attacker, wrap(1.570_796_4 - yaw));
    }

    /// 10007a30 with 100015e0, 10001d20, 10002010 and 10002430.
    pub(super) fn hellfire_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = hellfire_file(self.magic) else { return };
        let attacker = t.frame.targets.attacker_handle;
        let pieces = self.rock_pieces(file);
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(attacker);
        let c = api.battle_centre();
        let centre = [c[0], c[1], c[2], 1.0];
        let (_, yaw) = way([c[0] - p[0], 0.0, c[2] - p[2]]);
        let ground = ahead(centre, yaw, f32::from_bits(0x423e_955c));
        let mut middle = ahead(centre, yaw, -30.0);
        middle[1] = api.chr_ground(attacker);
        let above = [middle[0], middle[1] - 130.0, middle[2], middle[3]];
        let mut perch = ahead(centre, yaw, 10.0);
        perch[1] -= 50.0;
        let landing = ahead(centre, yaw, -20.0);

        let beside = [f32::from_bits(0x41bb_779b), 0.0, f32::from_bits(0xc0f2_9924), 1.0];
        api.world_to_texture(WorldToTexture {
            page: MAP_PAGE,
            matrix: rigid_inverse(&map_place(ground, yaw, beside)),
            ..MAP_ASKED
        });
        let mut s = Hellfire::new(file, api, t, pieces, yaw, ground);
        (s.middle, s.above, s.perch, s.landing) = (middle, above, perch, landing);
        s.hold(api, attacker, ground);
        api.set_org(attacker, Some(s.held));
        api.display_set(4);
        let label = api.battle_label();
        let raise = if file.short {
            [0.0; 5]
        } else if matches!(label, 0x24e_0004 | 0x24e_0006) || label >> 16 == 0x1eb {
            [10.0; 5]
        } else if label >> 16 == 0x24e {
            [-10.0, -5.0, 0.0, 5.0, 10.0]
        } else {
            [0.0; 5]
        };
        for (at, by) in CAMERA_HEIGHTS.into_iter().zip(raise).filter(|(_, by)| *by != 0.0) {
            self.space.set_f32(at, self.space.f32(at) + by);
        }
        hellfire_tasks(t, od, s);
    }

    /// The model of the rock's piece `k`.
    fn piece_model(&self, file: &HellfireFile, k: usize) -> u32 {
        let images = self.space.u32(self.group + 0x14);
        self.space.u32(images + (file.first_piece + k as u32) * 0x20 + 0x1c)
    }

    /// 10002010: each piece's middle, that of its faces'.
    fn rock_pieces(&self, file: &HellfireFile) -> [Piece; PIECES] {
        std::array::from_fn(|k| {
            let model = self.piece_model(file, k);
            let m = &self.space;
            let vertices = model.wrapping_add(m.u32(model + 8));
            let faces = i32::from(m.u16(model + 0x10) as i16);
            let mut packet = model.wrapping_add(m.u32(model + 4));
            let mut left = faces;
            let mut sum = [0.0f32; 3];
            while left > 0 {
                let n = i32::from(m.u16(packet + 2) as i16);
                // (Textured triangles and quads: where their corners' numbers start, the record's size.)
                let (at, corners, size) = match m.u8(packet + 1) {
                    2 => (0xc, 3u32, 0x20),
                    6 => (0x10, 4, 0x28),
                    kind => {
                        log::error!("GAP: effect {}: a rock's piece with faces of kind {kind}", self.magic);
                        break;
                    }
                };
                let mut face = packet + 0x10;
                for _ in 0..n {
                    for (c, total) in sum.iter_mut().enumerate() {
                        let mut v = 0.0f32;
                        for corner in (0..corners).rev() {
                            let i = u32::from(m.u16(face + at + 2 * corner));
                            v += f32::from(m.u16(vertices + i * 6 + 2 * c as u32) as i16);
                        }
                        *total += v / corners as f32;
                    }
                    face += size;
                }
                left -= n;
                packet = face;
            }
            if faces > 0 {
                sum = sum.map(|v| v / faces as f32);
            }
            Piece { middle: [sum[0], sum[1], sum[2], 1.0], ..Piece::default() }
        })
    }

    /// One of its tasks.
    pub(super) fn hellfire_job(&mut self, t: &mut Toolkit, h: &mut Host, j: HellfireJob) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let end = if j == HellfireJob::Scene {
            self.hellfire_scene(t, &mut od, h)
        } else if let Some(mut s) = od.hellfire.take() {
            let end = match j {
                HellfireJob::Scene => TaskEnd::Keep,
                HellfireJob::Parts => self.hellfire_parts(t, &mut od, &mut s, h),
                HellfireJob::Streams => self.fire_streams(t, &mut od, &mut s, h),
                HellfireJob::Targets => self.lifted_targets(t, &mut s, h),
                HellfireJob::Thrown => self.thrown_fire(t, &mut od, &mut s, h),
                HellfireJob::HandDust => self.hand_dust(t, &mut od, &mut s, h),
                HellfireJob::RockDust => self.rock_dust(t, &mut od, &mut s, h),
                HellfireJob::Rock => self.rock_step(t, &mut od, &mut s, h),
            };
            od.hellfire = Some(s);
            end
        } else {
            TaskEnd::Free
        };
        t.overdrive = Some(od);
        end
    }

    /// 10001510: the timeline; while it goes on Ifrit's motions and the camera; after it the end once every target is
    /// down.
    fn hellfire_scene(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> TaskEnd {
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, od, h);
        if od.hellfire.as_ref().is_some_and(|s| s.file.foe.is_some()) {
            self.foe_camera_script(t, od, h);
        }
        if !ended {
            self.step_motions(t, od, h);
        }
        let Some(s) = od.hellfire.as_mut() else { return TaskEnd::Free };
        // (The engine reads the matrix where it is.)
        if let Some(api) = h.api.as_deref_mut() {
            move_held(api, t.frame.targets.attacker_handle, s.held);
        }
        if !ended {
            self.rig_step(&mut s.rig, h);
        } else if s.all_down || s.file.foe.is_some() {
            s.over = true;
            return TaskEnd::Free;
        }
        TaskEnd::Keep
    }

    /// 100015a0: the parts; with none left and the scene over, the effect is done.
    fn hellfire_parts(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        if s.file.foe.is_some() {
            foe::ask_map(s, h);
        }
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::Hellfire(c) => e.hellfire_callback(f, od, s, h, i, c),
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if none && s.over {
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_done(t.id);
            }
            if let Some(pool) = od.sprites.as_ref() {
                self.release_sprite_pool(pool);
            }
        }
        TaskEnd::Keep
    }

    /// Ifrit's element `n` (0x3b4), w 1.
    fn ifrit_element(&self, attacker: u32, h: &Host, n: u32) -> Option<[f32; 4]> {
        let p = h.api.as_deref()?.element_place(attacker, n);
        if p.is_none() {
            log::error!("GAP: effect {}: the attacker's element {n:#x} is not placed yet", self.magic);
        }
        p.map(|p| [p[0], p[1], p[2], 1.0])
    }

    /// 100044c0: before Ifrit's mouth.
    fn before_mouth(&self, attacker: u32, s: &Hellfire, h: &Host) -> Option<[f32; 4]> {
        let p = self.ifrit_element(attacker, h, MOUTH)?;
        let v = apply4(&rot_y(&rot_x(&IDENTITY, s.turn[0]), s.turn[1]), [0.0, -2.0, -2.0, 1.0]);
        Some([p[0] + v[0], p[1] + v[1], p[2] + v[2], 1.0])
    }

    fn hellfire_callback(
        &mut self,
        f: &mut Frame<Job, Callback>,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
        i: usize,
        c: HellfireCall,
    ) {
        let attacker = f.targets.attacker_handle;
        match c {
            HellfireCall::Hand => {
                if let Some(p) = self.ifrit_element(attacker, h, f.parts[i].value) {
                    f.parts[i].offset = p;
                }
            }
            HellfireCall::Mouth => {
                if f.parts[i].frames >= 0x3b {
                    f.parts[i].each_frame = None;
                } else if let Some(p) = self.before_mouth(attacker, s, h) {
                    f.parts[i].offset = p;
                }
            }
            HellfireCall::Drift => {
                let (step, drifted, left) = &mut s.drift;
                let mut size = 0.05;
                let held = *left > 0;
                if held {
                    let k = *left as f32 / 43.0;
                    size = (1.0 - k) * 0.05 + k * 0.0;
                    *left -= 1;
                    if *left == 0 {
                        *step = step.map(|v| v * 10.0);
                        add_blur(f, od, [0x3c, 0, 0, 0x14]);
                    }
                }
                for k in 0..3 {
                    drifted[k] += step[k];
                }
                let drifted = *drifted;
                if held && let Some(p) = self.before_mouth(attacker, s, h) {
                    f.parts[i].offset = p;
                }
                f.parts[i].part.place[8..12].fill(size);
                for (v, d) in f.parts[i].offset.iter_mut().zip(drifted) {
                    *v += d;
                }
            }
            HellfireCall::BlastEmbers => {
                if f.parts[i].frames > 0x14 {
                    f.parts[i].each_frame = None;
                    return;
                }
                let (at, few) = (f.parts[i].offset, f.parts[i].frames < 0xb);
                if let Some(mut pool) = od.sprites.take() {
                    self.blast_embers(&mut pool, at, few, h);
                    od.sprites = Some(pool);
                }
            }
            HellfireCall::Grow => {
                if f.parts[i].frames > 0x50 {
                    f.parts[i].each_frame = None;
                }
                let size = f.parts[i].part.place[8] + 0.000_675_000_1;
                f.parts[i].part.place[8..12].fill(size);
            }
            HellfireCall::FaceCamera => f.parts[i].matrix = rigid_inverse(&h.view),
            HellfireCall::TargetDown => {
                let n = f.parts[i].value;
                let Some(&slot) = f.targets.slots.get(n as usize) else { return };
                let sound =
                    EffectSound::of(&self.space, relocate::oef2_get(&self.space, s.file.sounds, 6, 3));
                let Some(api) = h.api.as_deref_mut() else { return };
                api.set_damage_all(f.targets.attacker, i32::from(slot), 2);
                api.hold_body(slot, false);
                api.damage_motion(slot, 6, 1);
                api.set_footsteps(slot, 1);
                let one = &mut s.targets[n as usize];
                api.sound_play(sound, one.place, 0x100);
                one.down = true;
            }
        }
    }

    /// Part `record` started at `at` (1000cdf0).
    #[allow(clippy::too_many_arguments)]
    fn fire_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        addr: u32,
        record: u32,
        scale: f32,
        delay: i32,
        at: [f32; 4],
        turn: [f32; 2],
    ) -> usize {
        let mut p = self.start_sdk_part(h, record, scale, 0, None::<Callback>);
        p.addr = addr;
        p.delay = delay;
        p.offset = at;
        p.turn = [turn[0], turn[1], 0.0];
        // (The slot's last part, over by now, is not the one the timeline names.)
        if addr != 0 {
            for old in t.frame.parts.iter_mut().filter(|q| q.addr == addr) {
                old.addr = 0;
            }
        }
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        i
    }

    /// The part the timeline names freed, when it is in the list.
    fn free_named(&mut self, t: &mut Toolkit, h: &mut Host, addr: u32) {
        if let Some(i) = t.frame.parts.iter().position(|p| p.addr == addr) {
            let mut frame = std::mem::take(&mut t.frame);
            self.free_sdk_part(&mut frame, h, i);
            t.frame = frame;
        }
    }

    /// One of the functions its timeline calls.
    pub(super) fn hellfire_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: HellfireStep,
    ) {
        let Some(mut s) = od.hellfire.take() else { return };
        self.hellfire_call(t, od, &mut s, h, step);
        od.hellfire = Some(s);
    }

    fn hellfire_call(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
        step: HellfireStep,
    ) {
        let attacker = t.frame.targets.attacker_handle;
        match step {
            HellfireStep::Dim => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_focus(0, 0x1_0000);
                    api.set_focus(1, 0x2_0000);
                }
                self.add_light(t, 1.0, 0.5, if s.file.short { 0x14 } else { 0x1e }, 0);
            }
            HellfireStep::Jump => (s.velocity, s.pull) = (-6.0, 0.1),
            HellfireStep::Move => {
                s.velocity += s.pull;
                s.held[13] += s.velocity;
            }
            HellfireStep::JumpAbove => {
                (s.velocity, s.pull) = (-2.0, f32::from_bits(0x3d88_8880));
                s.held[13] = s.ground[1] - 60.0;
            }
            HellfireStep::Circle => {
                let at = [s.ground[0], s.ground[1] - 1.0, s.ground[2], s.ground[3]];
                self.fire_part(t, h, PART_CIRCLE, s.file.circle, 0.12, 0, at, [0.0, s.yaw]);
            }
            HellfireStep::HandFire => {
                for hand in HANDS {
                    let zero = [0.0, 0.0, 0.0, 1.0];
                    let i = self.fire_part(t, h, 0, s.file.hand, 0.05, 0, zero, [0.0; 2]);
                    t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::Hand));
                    t.frame.parts[i].value = hand;
                }
            }
            HellfireStep::Streams => {
                s.streams.clear();
                let mut to = s.middle;
                if s.file.foe.is_some() {
                    to[1] -= 30.0;
                }
                for (hand, bend) in HANDS.into_iter().zip([90.0, -90.0]) {
                    let Some(from) = self.ifrit_element(attacker, h, hand) else { continue };
                    let part = self.fire_part(t, h, 0, s.file.stream, 0.05, 0, from, [0.0; 2]);
                    s.streams.push(Stream {
                        part,
                        points: stream_points(from, to, bend),
                        along: 0.0,
                        left: 0x1e,
                    });
                }
                job(t, HellfireJob::Streams);
                add_blur(&mut t.frame, od, [0x3c, 0, 2, 0xe]);
            }
            HellfireStep::Burst => {
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 0, 0x18, 0));
                add_blur(&mut t.frame, od, [100, 0, 3, 100]);
                add_shake(t, od, [4.0, 2.0, 0.0], f32::from_bits(0x3caa_aaab), 0, 0x30);
                let m = s.middle;
                let at = [m[0], m[1] - 10.0, m[2], m[3]];
                self.fire_part(t, h, PART_LIFT, 6, 0.2, 0, at, [0.0, s.yaw]);
                let at = [m[0], m[1] - 1.0, m[2], m[3]];
                self.fire_part(t, h, PART_GROUND, 0xc, self.file_f32(0x1000_f468), 1, at, [0.0, s.yaw]);
            }
            HellfireStep::LiftTargets => self.lift_targets(t, s, h),
            HellfireStep::Above => {
                s.turn = [f32::from_bits(0xbed6_7750), s.yaw, 0.0];
                let Some(api) = h.api.as_deref_mut() else { return };
                s.hold(api, attacker, s.perch);
                s.held[13] -= 110.0;
                let v = apply4(
                    &rot_y(&rot_x(&rot_z(&IDENTITY, 0.0), s.turn[0]), s.turn[1]),
                    [0.0, 0.0, 120.0, 1.0],
                );
                s.release = [s.perch[0] + v[0], s.perch[1] + v[1], s.perch[2] + v[2], 1.0];
                (s.velocity, s.pull) = (0.5, 0.01);
                api.blur(0x28);
            }
            HellfireStep::Charge => {
                let turn = [s.turn[0], s.turn[1]];
                let zero = [0.0, 0.0, 0.0, 1.0];
                let i = self.fire_part(t, h, PART_CHARGE, 8, 0.04, 0, zero, turn);
                t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::Mouth));
                let i = self.fire_part(t, h, PART_THROWN, 9, 0.0, 0xf, zero, turn);
                t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::Drift));
                s.drift = (apply4(&s.held, [0.0, 0.0, -125.0, 0.0]), [0.0; 3], 0x2b);
                add_blur(&mut t.frame, od, [0x28, 0x3c, 0, 0x2b]);
            }
            HellfireStep::Throw => {
                // 1000ae00: 12 a frame to the middle over the targets, turned its way.
                let part = self.fire_part(t, h, 0, 9, 0.06, 0, s.release, [s.turn[0], s.turn[1]]);
                let (from, to) = (s.release, s.above);
                let (pitch, yaw) = way([to[0] - from[0], to[1] - from[1], to[2] - from[2]]);
                let step = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, -THROW_SPEED, 0.0]);
                t.frame.parts[part].turn = [pitch, yaw, 0.0];
                s.thrown = Some(Thrown { part, to, step, moving: false });
                job(t, HellfireJob::Thrown);
                for one in &mut s.targets {
                    one.scale = 0.75;
                }
            }
            HellfireStep::HidePillar | HellfireStep::ShowPillar => {
                let Some(p) = t.frame.parts.iter_mut().find(|p| p.addr == PART_PILLAR) else {
                    return log::error!("GAP: effect {}: no pillar of fire to hide or show", self.magic);
                };
                if step == HellfireStep::HidePillar {
                    p.flags |= 1;
                } else {
                    p.flags &= !1;
                    if s.file.foe.is_none() {
                        p.part.place[8..12].fill(0.18);
                    }
                }
            }
            HellfireStep::EndPillar => {
                if !s.file.short {
                    self.free_named(t, h, PART_PILLAR);
                }
                self.fire_part(t, h, PART_PILLAR_END, s.file.pillar_end, 0.18, 0, s.above, [0.0, s.yaw]);
            }
            HellfireStep::Land => {
                s.turn = [0.0, wrap(s.yaw - 0.523_598_8), 0.0];
                let Some(api) = h.api.as_deref_mut() else { return };
                s.hold(api, attacker, s.landing);
                if s.file.short {
                    add_shake(t, od, [1.5, 0.0, 1.0], f32::from_bits(0x3c22_37c3), 0x28, 0x65);
                    return add_zoom(t, od, 0x28, 0x50);
                }
                let at = [s.landing[0], s.landing[1] - 1.0, s.landing[2], s.landing[3]];
                let i = self.fire_part(t, h, PART_LANDING, s.file.foot, 0.12, 0x11, at, [0.0, s.turn[1]]);
                t.frame.parts[i].origin[0] = 10.0;
                t.frame.parts[i].origin[2] = 30.0;
                add_shake(t, od, [2.0, 1.0, 0.0], 0.0625, 0xf, 0x10);
                add_shake(t, od, [1.5, 0.0, 1.0], f32::from_bits(0x3c22_37c3), 0x7c, 0x65);
                add_zoom(t, od, 0x7c, 0x50);
                s.hand_dust = [0xa, 0x2e];
                job(t, HellfireJob::HandDust);
            }
            HellfireStep::TearRock => {
                for p in &mut s.pieces {
                    *p = Piece { middle: p.middle, ..Piece::default() };
                }
                s.rock.there = true;
                s.rock.state = RockState::Held;
                s.rock.left = 0x5b;
                s.rock.yaw = wrap(s.turn[1] - 1.221_730_6);
                s.rock.pitch = 0.0;
                s.rock.dust = [0; 2];
                job(t, HellfireJob::Rock);
                job(t, HellfireJob::RockDust);
            }
            HellfireStep::RockGone => {
                if s.rock.there {
                    s.rock.there = false;
                    for k in 0..PIECES {
                        let object = self.piece_model(s.file, k);
                        self.render.push(RenderCall::Destroy { object, ref_index: 0 });
                    }
                }
                self.free_named(t, h, PART_BURST);
            }
            HellfireStep::LastView => {
                let Some(middle) = targets_middle(t, h) else { return };
                let mut seen = rot_y(&IDENTITY, s.yaw);
                seen[12..16].copy_from_slice(&s.ground);
                let at = apply4(&rigid_inverse(&seen), middle);
                self.space.set_f32(s.file.last_view, at[0]);
                self.space.set_f32(s.file.last_view + 8, at[2]);
            }
            HellfireStep::DropTargets => self.drop_targets(t, od, s, h),
            HellfireStep::Embers => {
                let Some(middle) = targets_middle(t, h) else { return };
                if let Some(mut pool) = od.sprites.take() {
                    let shapes = if s.file.short {
                        [1, 0].map(|n| relocate::oef2_get(&self.space, self.layout.oef2, 9, n))
                    } else {
                        [0, 1].map(|n| self.fire_shape(n))
                    };
                    self.last_embers(&mut pool, shapes, middle, s.above[1], h);
                    od.sprites = Some(pool);
                }
            }
            HellfireStep::LightBack => self.add_light(t, 0.5, 1.0, 0x1e, 0),
        }
    }

    /// 10003c70: every target held and sent up, circling in from where it stands to at most 35 from the middle. (The short
    /// version's, 100087f0, have them up there already.)
    fn lift_targets(&mut self, t: &mut Toolkit, s: &mut Hellfire, h: &mut Host) {
        let f = t.frame.targets.clone();
        let mut farthest = 0.0f32;
        for (i, &slot) in f.slots.iter().enumerate() {
            let handle = f.handle(i as i32);
            let Some(api) = h.api.as_deref() else { return };
            let p = api.chr_position(handle);
            let (over, facing) = (p[1] - api.chr_ground(handle), api.chr_facing(handle));
            let spread = self.reel_random(h, 5.0);
            let up = (over + spread + 130.0) / 59.0;
            let (dx, dz) = (p[0] - s.middle[0], p[2] - s.middle[2]);
            let radius = f64::from(0.0 + dx * dx + dz * dz).sqrt() as f32;
            farthest = farthest.max(radius);
            s.targets[i] = Lifted {
                velocity: up * -2.0,
                pull: (up * 2.0) / 59.0,
                turn: [0.0, turned(facing), 0.0],
                place: [p[0], p[1], p[2], 1.0],
                scale: 1.0,
                around: way([dx, 0.0, dz]).1,
                spin: 0.034_906_585,
                radius: (radius, radius),
                frames: 0x3c,
                delay: 8,
                slow: false,
                circling: true,
                down: false,
            };
            if s.file.short {
                let one = &mut s.targets[i];
                one.place[1] += self.reel_random(h, 5.0) - 130.0;
                (one.velocity, one.pull, one.scale) = (0.0, 0.0, 0.75);
                (one.frames, one.delay, one.slow) = (0, 0, true);
            }
            if let Some(api) = h.api.as_deref_mut() {
                api.hold_body(slot, true);
                api.set_footsteps(slot, 0);
            }
        }
        if 35.0 < farthest {
            for one in &mut s.targets {
                one.radius.1 *= 35.0 / farthest;
            }
        }
        job(t, HellfireJob::Targets);
    }

    /// 10003770: the targets in the air, until each is down again.
    fn lifted_targets(&mut self, t: &mut Toolkit, s: &mut Hellfire, h: &mut Host) -> TaskEnd {
        if s.over {
            return TaskEnd::Free;
        }
        let mut all = true;
        for i in 0..s.targets.len() {
            let mut one = s.targets[i];
            all &= one.down;
            if one.delay > 0 {
                s.targets[i].delay -= 1;
                continue;
            }
            let radius = if one.frames < 1 {
                one.radius.1
            } else {
                let k = one.frames as f32 / 60.0;
                one.velocity += one.pull;
                one.place[1] += one.velocity;
                one.frames -= 1;
                one.around = wrap(one.spin + one.around);
                (1.0 - k) * one.radius.1 + one.radius.0 * k
            };
            if !one.circling {
                one.turn = one.turn.map(|v| wrap(v + 0.314_159_27));
            } else if one.slow {
                one.turn[0] = wrap(one.turn[0] + 0.003_141_593);
                one.turn[1] = wrap(one.turn[1] + 0.015_707_964);
            } else {
                let more = f32::from_bits(0x3c80_adfd);
                one.turn[0] = wrap(self.reel_unit(h, more) + 0.015_707_964 + one.turn[0]);
                one.turn[1] = wrap(self.reel_random(h, more) + 0.094_247_78 + one.turn[1]);
            }
            let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
            let handle = t.frame.targets.handle(i as i32);
            let mut m = scaled(held_body_matrix(api, handle, one.turn), one.scale);
            let at = if one.circling {
                let v = apply4(&rot_y(&IDENTITY, one.around), [0.0, 0.0, -radius, 1.0]);
                [s.middle[0] + v[0], s.middle[2] + v[2]]
            } else {
                [one.place[0], one.place[2]]
            };
            m[12..16].copy_from_slice(&[at[0], one.place[1], at[1], 1.0]);
            move_held(api, handle, m);
            s.targets[i] = one;
        }
        if all {
            s.all_down = true;
        }
        TaskEnd::Keep
    }

    /// 10007000: every target 200 higher over its own place, falling one after the other; Ifrit let go, the summoner
    /// shown.
    fn drop_targets(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut Hellfire, h: &mut Host) {
        let f = t.frame.targets.clone();
        let mut delay = 0x20;
        for i in 0..f.slots.len() {
            let handle = f.handle(i as i32);
            let Some(api) = h.api.as_deref() else { return };
            let (p, ground) = (api.chr_position(handle), api.chr_ground(handle));
            let one = &mut s.targets[i];
            let y = one.place[1] - 200.0;
            *one = Lifted {
                velocity: -((y - ground) * 0.0625),
                pull: 0.0,
                turn: [0.0; 3],
                place: [p[0], y, p[2], one.place[3]],
                scale: 1.0,
                radius: (0.0, 0.0),
                frames: 0x10,
                delay,
                circling: false,
                down: false,
                ..*one
            };
            let mut m = held_body_matrix(api, handle, [0.0; 3]);
            m[12..15].copy_from_slice(&one.place[..3]);
            m[15] = 1.0;
            if let Some(api) = h.api.as_deref_mut() {
                move_held(api, handle, m);
            }
            let at = [p[0], ground - 2.0, p[2], 1.0];
            let k = self.fire_part(t, h, 0, s.file.landing, 0.1, delay + 0x10, at, [0.0; 2]);
            t.frame.parts[k].at_frame = Some(Callback::Hellfire(HellfireCall::TargetDown));
            t.frame.parts[k].value = i as u32;
            add_shake(t, od, [2.0, 1.0, 0.0], 0.1, delay + 0x10, 10);
            delay += 1 + h.crt.rand() % 10;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        api.hold_body(f.attacker, false);
        if od.motions.mode == 0 {
            api.end_motion(f.attacker, 0);
        }
        od.motions.done = true;
        show_summoner(api, f.attacker, 1);
    }

    /// 10002be0: the two streams along their ways, shedding embers; gone after 30 frames.
    fn fire_streams(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        let mut over = false;
        for k in 0..s.streams.len() {
            let one = &mut s.streams[k];
            one.along = (one.along + f32::from_bits(0x3d08_8889)).min(1.0);
            let at = stream_point(&one.points, one.along);
            let (part, left) = (one.part, one.left);
            t.frame.parts[part].offset = at;
            if left == 0 {
                let mut frame = std::mem::take(&mut t.frame);
                self.free_sdk_part(&mut frame, h, part);
                t.frame = frame;
                over = true;
            } else {
                one.left -= 1;
            }
            let shape = self.fire_shape(s.file.flame);
            let Some(mut pool) = od.sprites.take() else { continue };
            for _ in 0..4 {
                let Some(i) = pool.take() else { break };
                let mut e = pool.sprites[i];
                start_sprite(&mut e, shape, at);
                for c in 0..3 {
                    e.position[c] += self.reel_random(h, 8.0);
                }
                e.velocity = std::array::from_fn(|_| self.reel_random(h, 1.0));
                e.angle = self.reel_random(h, PI);
                e.acceleration = [0.0, -0.1, 0.0];
                e.scale = (self.reel_random(h, 0.2) + 1.0) * 0.08;
                e.grow_to = 0.0;
                e.grow_frames = 0x10;
                e.life = 0x10;
                e.fade_frames = 0;
                pool.sprites[i] = e;
            }
            od.sprites = Some(pool);
        }
        if over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// The address of the particle group's shape `n`.
    fn fire_shape(&self, n: u32) -> u32 {
        self.space.u32(self.space.u32(self.group + 0x18) + 4 * n)
    }

    /// 10004890: embers thrown out of the blast, and with `few` two bigger flames.
    fn blast_embers(&mut self, pool: &mut SpritePool, at: [f32; 4], few: bool, h: &mut Host) {
        for (count, shape, flame) in [(8, 0, false), (if few { 2 } else { 0 }, 5, true)] {
            let shape = self.fire_shape(shape);
            for _ in 0..count {
                let Some(i) = pool.take() else { break };
                let mut e = pool.sprites[i];
                start_sprite(&mut e, shape, at);
                e.position[1] += self.reel_random(h, 100.0);
                let m = rot_y(&IDENTITY, self.reel_random(h, PI));
                let away = if flame { self.reel_unit(h, 40.0) + 30.0 } else { self.reel_random(h, 80.0) };
                let v = apply4(&m, [0.0, 0.0, away, 1.0]);
                e.position[0] += v[0];
                e.position[2] += v[2];
                let (out, stray) = if flame { (0.03, 0.2) } else { (0.01, 0.3) };
                e.velocity[0] = v[0] * out + self.reel_random(h, stray);
                e.velocity[1] = self.reel_random(h, stray);
                e.velocity[2] = v[2] * out + self.reel_random(h, stray);
                e.angle = self.reel_random(h, PI);
                e.acceleration = [0.0, if flame { 0.02 } else { 0.05 }, 0.0];
                e.scale = (self.reel_random(h, 0.2) + 1.0) * if flame { 0.5 } else { 0.15 };
                if flame {
                    (e.life, e.fade_frames, e.faded) = (0x18, 0xc, -0xc);
                } else {
                    (e.grow_to, e.grow_frames) = (0.5, 0x40);
                    (e.life, e.fade_frames) = (0x40, 0x40);
                }
                e.colour_to[3] = 0;
                pool.sprites[i] = e;
            }
        }
    }

    /// 1000b030: the thrown fire's frame; where it is going, the blast (10004de0).
    fn thrown_fire(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        let Some(one) = s.thrown.as_mut() else { return TaskEnd::Free };
        let pos = t.frame.parts[one.part].offset;
        let next = if one.moving { std::array::from_fn(|c| pos[c] + one.step[c]) } else { pos };
        let d: [f32; 3] = std::array::from_fn(|c| next[c] - one.to[c]);
        let far = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        if far > THROW_SPEED {
            if one.moving {
                t.frame.parts[one.part].offset = next;
            }
            one.moving = true;
            return TaskEnd::Keep;
        }
        let (part, to) = (one.part, one.to);
        s.thrown = None;
        t.frame.parts[part].offset = [to[0], to[1], to[2], 1.0];
        add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0xff, 0x20, 0x20, 0], 0, 0x14, 0));
        add_blur(&mut t.frame, od, [100, 0, 3, 100]);
        add_shake(t, od, [4.0, 2.0, 0.0], f32::from_bits(0x3caa_aaab), 0, 0x30);
        self.free_named(t, h, PART_GROUND);
        let i = self.fire_part(t, h, PART_BLAST, 5, self.file_f32(0x1000_f470), 0, to, [0.0, s.yaw]);
        t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::BlastEmbers));
        let i = self.fire_part(t, h, PART_PILLAR, 3, self.file_f32(0x1000_f464), 0, to, [0.0, s.yaw]);
        t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::Grow));
        for one in &mut s.targets {
            one.slow = true;
        }
        let mut frame = std::mem::take(&mut t.frame);
        self.free_sdk_part(&mut frame, h, part);
        t.frame = frame;
        TaskEnd::Free
    }

    /// 10005310: after the landing, dust from each hand that is on the ground.
    fn hand_dust(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        let [delay, left] = &mut s.hand_dust;
        if *delay > 0 {
            *delay -= 1;
            return TaskEnd::Keep;
        }
        *left -= 1;
        if *left < 1 {
            return TaskEnd::Free;
        }
        let attacker = t.frame.targets.attacker_handle;
        let Some(ground) = h.api.as_deref().map(|a| a.chr_ground(attacker) - 2.0) else {
            return TaskEnd::Keep;
        };
        let shape = self.fire_shape(s.file.dust);
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
        for hand in HANDS {
            let Some(at) = self.ifrit_element(attacker, h, hand) else { continue };
            if ground > at[1] {
                continue;
            }
            let Some(i) = pool.take() else { break };
            let mut e = pool.sprites[i];
            start_sprite(&mut e, shape, at);
            e.position[0] += self.reel_random(h, 1.0);
            e.position[1] = ground - 1.0;
            e.position[2] += self.reel_random(h, 1.0);
            e.velocity[0] = self.reel_random(h, 0.15);
            e.velocity[1] = self.reel_random(h, 0.04) - 0.08;
            e.velocity[2] = self.reel_random(h, 0.15);
            e.angle = self.reel_random(h, PI);
            e.acceleration = [0.0, 0.0001, 0.0];
            e.scale = (self.reel_random(h, 0.2) + 1.0) * 0.35;
            (e.life, e.fade_frames) = (0x20, 0x20);
            e.colour_to[3] = 0;
            pool.sprites[i] = e;
        }
        od.sprites = Some(pool);
        TaskEnd::Keep
    }

    /// A puff of the rock's dust: its speeds, its size's spread added, never under the ground.
    fn rock_puff(&mut self, e: &mut super::timeline::Sprite, ground: f32, even: bool, h: &mut Host) {
        e.velocity[0] = self.reel_random(h, 0.2);
        e.velocity[1] = self.reel_random(h, 0.1) - 0.3;
        e.velocity[2] = self.reel_random(h, 0.2);
        e.angle = self.reel_random(h, PI);
        e.acceleration = [0.0, 0.0001, 0.0];
        let more = if even { self.reel_unit(h, 0.5) } else { self.reel_random(h, 0.2) };
        e.scale = (more + 1.0) * 0.35;
        (e.life, e.fade_frames, e.faded) = (0x20, 0x10, -0x10);
        e.colour_from[3] = 0x40;
        e.colour_to[3] = 0;
        if ground - 1.0 < e.position[1] {
            e.position[1] = (ground - 1.0) - 1.0;
        }
    }

    /// 10005a50: dust from every piece of the rock, every 16th frame, at the end every second.
    fn rock_dust(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        s.rock.dust[0] += 1;
        let every = if s.rock.dust[1] < 0x5a { 0xf } else { 1 };
        if s.rock.dust[0] & every == 0
            && let Some(ground) = h.api.as_deref().map(|a| a.chr_ground(t.frame.targets.attacker_handle))
            && let Some(mut pool) = od.sprites.take()
        {
            let shape = self.fire_shape(s.file.dust);
            let m = s.rock_matrix();
            for k in 0..PIECES {
                let Some(i) = pool.take() else { continue };
                let mut e = pool.sprites[i];
                start_sprite(&mut e, shape, apply4(&m, s.pieces[k].middle));
                e.position[0] += self.reel_random(h, 10.0);
                e.position[1] += self.reel_random(h, 4.0) - 5.0;
                e.position[2] += self.reel_random(h, 10.0);
                self.rock_puff(&mut e, ground, true, h);
                pool.sprites[i] = e;
            }
            od.sprites = Some(pool);
        }
        s.rock.dust[1] += 1;
        if s.rock.dust[1] > 0x5f { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 10006b80: the rock's frame, then its pieces drawn.
    fn rock_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut Hellfire,
        h: &mut Host,
    ) -> TaskEnd {
        if !s.rock.there {
            return TaskEnd::Free;
        }
        match s.rock.state {
            RockState::Held => self.rock_held(t, od, s, h),
            RockState::Hurled => self.rock_hurled(t, od, s, h),
            RockState::Apart => {
                for p in &mut s.pieces {
                    for c in 0..3 {
                        p.velocity[c] += p.pull[c];
                        p.shift[c] += p.velocity[c];
                        p.turn[c] = wrap(p.spin[c] + p.turn[c]);
                    }
                }
            }
        }
        self.draw_rock(s, h);
        TaskEnd::Keep
    }

    /// 10005da0: the rock in Ifrit's hands, tilting, dust at a foot; then up toward the targets.
    fn rock_held(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut Hellfire, h: &mut Host) {
        let attacker = t.frame.targets.attacker_handle;
        let hands = HANDS.map(|n| self.ifrit_element(attacker, h, n));
        let r = &mut s.rock;
        if let [Some(a), Some(b)] = hands {
            r.place = std::array::from_fn(|c| b[c] + (a[c] - b[c]));
            r.place[1] -= 3.0;
        }
        r.pitch = wrap(r.pitch + 0.001_745_329_4);
        let own = rot_y(&rot_x(&rot_z(&IDENTITY, 0.0), 0.0), r.yaw);
        r.matrix = mul(&own, &rot_x(&IDENTITY, r.pitch));
        let v = apply4(&r.matrix, [0.0, 0.0, -40.0, 1.0]);
        for (p, v) in r.place.iter_mut().zip(v) {
            *p += v;
        }
        let ground = h.api.as_deref().map_or(0.0, |a| a.chr_ground(attacker));
        // (Belgemine's Ifrit's has a puff at each foot.)
        let feet = if s.file.foe.is_some() { &FEET[..] } else { &FEET[..1] };
        if let Some(mut pool) = od.sprites.take() {
            for &foot in feet {
                let Some(foot) = self.ifrit_element(attacker, h, foot) else { continue };
                let Some(i) = pool.take() else { break };
                let mut e = pool.sprites[i];
                let m = rot_y(&IDENTITY, self.reel_random(h, PI));
                let v = apply4(&m, [0.0, 0.0, self.reel_random(h, 10.0), 1.0]);
                start_sprite(&mut e, self.fire_shape(s.file.dust), foot);
                e.position[0] += v[0];
                e.position[1] += self.reel_random(h, 1.0);
                e.position[2] += v[2];
                self.rock_puff(&mut e, ground, false, h);
                pool.sprites[i] = e;
            }
            od.sprites = Some(pool);
        }
        let r = &mut s.rock;
        r.left -= 1;
        if r.left == 0 {
            let mut to = s.above;
            if s.file.foe.is_some() {
                to[1] -= 20.0;
            }
            let d: [f32; 3] = std::array::from_fn(|c| (to[c] - r.place[c]) / 29.0);
            r.velocity = d.map(|v| v * 2.0);
            r.pull = d.map(|v| (v * -2.0) / 29.0);
            if s.file.foe.is_some() {
                r.velocity[1] -= 5.517_241_5;
                r.pull[1] += 0.394_088_7;
            }
            r.left = 0x1e;
            r.state = RockState::Hurled;
        }
    }

    /// 10006450: the rock on its way up; there it bursts.
    fn rock_hurled(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut Hellfire, h: &mut Host) {
        // (How it tilts on its way, how its pieces are thrown.)
        let (tilt, out_by, spread, up_by) =
            if s.file.foe.is_some() { (0xbdb2_b8c3, 0.12, 1.0, 6.0) } else { (0xbdfa_35de, 0.05, 0.5, 2.0) };
        let r = &mut s.rock;
        for c in 0..3 {
            r.velocity[c] += r.pull[c];
            r.place[c] += r.velocity[c];
        }
        r.matrix = mul(&r.matrix, &rot_x(&IDENTITY, f32::from_bits(tilt)));
        r.left -= 1;
        if r.left != 0 {
            return;
        }
        r.state = RockState::Apart;
        let matrix = r.matrix;
        for k in 0..PIECES {
            let v = apply4(&matrix, s.pieces[k].middle);
            let out: [f32; 3] = std::array::from_fn(|c| v[c] * PIECE_SIZE);
            let up = self.reel_random(h, spread) - up_by;
            let p = &mut s.pieces[k];
            p.shift = out.map(|v| v * 0.2);
            p.velocity = [out[0] * out_by, up, out[2] * out_by];
            p.pull = [out[0] * 0.001, 0.3, out[2] * 0.001];
            p.spin = std::array::from_fn(|_| self.reel_random(h, f32::from_bits(0x3db2_b8c3)));
        }
        let i = self.fire_part(t, h, PART_BURST, s.file.burst, 0.2, 0, s.above, [0.0; 2]);
        t.frame.parts[i].each_frame = Some(Callback::Hellfire(HellfireCall::FaceCamera));
        t.frame.parts[i].mode = 2;
        add_fade(t, od, fade([0, 0, 0, 0], [0xff, 0xff, 0xff, 0x80], 0x1d, 10, 4));
        add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0; 4], 0x2b, 0x3c, 0));
        if let Some(api) = h.api.as_deref_mut() {
            for &slot in &t.frame.targets.slots {
                api.damage_motion(slot, 6, 1);
            }
        }
        add_zoom(t, od, 0, 0x28);
    }

    /// 100026b0: the pieces, each turned about its own middle, through the model renderer.
    fn draw_rock(&mut self, s: &Hellfire, h: &Host) {
        let whole = s.rock.matrix;
        for (k, p) in s.pieces.iter().enumerate() {
            let own = rot_y(&rot_x(&rot_z(&IDENTITY, p.turn[2]), p.turn[0]), p.turn[1]);
            let m = mul(&whole, &own);
            let (turned, still) = (apply4(&m, p.middle), apply4(&whole, p.middle));
            let mut m = scaled(m, PIECE_SIZE);
            for c in 0..3 {
                m[12 + c] = p.shift[c] + ((still[c] - turned[c]) * PIECE_SIZE + s.rock.place[c]);
            }
            let model = self.piece_model(s.file, k);
            self.render.push(RenderCall::Model(Box::new(ModelDraw {
                object: model,
                ref_index: 0,
                record: 0,
                model,
                flags: 0x20c,
                blend: 0,
                texture_word: 0,
                offsets: (0, 0),
                colour: PIECE_COLOUR,
                matrix: mul(&h.view, &m),
                work: 0,
                work_matrix: None,
                vertices: 0,
                second: 0,
                part_word: 0,
                create: PIECE_CREATE,
                semi: true,
                finish: false,
                fade: None,
                lights: None,
            })));
        }
    }

    /// 10007440: three embers a frame rising around the targets, and three sparks.
    fn last_embers(
        &mut self,
        pool: &mut SpritePool,
        shapes: [u32; 2],
        middle: [f32; 4],
        above: f32,
        h: &mut Host,
    ) {
        for _ in 0..3 {
            for (k, shape) in shapes.into_iter().enumerate() {
                let spark = k == 1;
                let Some(i) = pool.take() else { return };
                let mut e = pool.sprites[i];
                start_sprite(&mut e, shape, middle);
                let m = rot_y(&IDENTITY, self.reel_random(h, PI));
                let near = self.reel_random(h, 100.0);
                let away = self.reel_random(h, 50.0) + near;
                let v = apply4(&m, [0.0, 0.0, away, 1.0]);
                e.position[0] += self.reel_random(h, 50.0);
                e.position[1] = ((above - self.reel_unit(h, 10.0)) + 30.0) - 50.0;
                e.position[2] += self.reel_random(h, 50.0);
                let (out, stray) = if spark { (0.01, 0.3) } else { (0.005, 0.1) };
                e.velocity[0] = v[0] * out + self.reel_random(h, stray);
                e.velocity[1] = if spark { self.reel_random(h, 0.15) } else { self.reel_unit(h, 1.0) };
                e.velocity[2] = v[2] * out + self.reel_random(h, stray);
                e.angle = self.reel_random(h, PI);
                e.acceleration = [0.0, if spark { 0.035 } else { 0.01 }, 0.0];
                e.fade_frames = 0;
                if spark {
                    e.scale = (self.reel_random(h, 0.4) + 1.0) * 0.02;
                    e.life = 0x50;
                    e.colour_to[..3].fill(0x28);
                    e.spin = self.reel_random(h, f32::from_bits(0x3f20_d97c));
                } else {
                    e.scale = (self.reel_random(h, 0.2) + 1.0) * 0.1;
                    (e.grow_to, e.grow_frames, e.life) = (0.0, 0x62, 0x62);
                }
                pool.sprites[i] = e;
            }
        }
    }

    /// The timeline's camera opcodes.
    pub(super) fn hellfire_camera(&self, od: &mut OverdriveState, op: u16, pc: u32) -> Option<u32> {
        od.hellfire.as_mut().and_then(|s| self.rig_opcode(&mut s.rig, op, pc))
    }
}

/// How fast the thrown fire goes, and how near it counts as there.
const THROW_SPEED: f32 = 12.0;

/// A sprite just taken: `shape` from its first frame at `at`.
fn start_sprite(e: &mut super::timeline::Sprite, shape: u32, at: [f32; 4]) {
    e.shape = shape;
    e.animating = true;
    e.frame = -1;
    e.frame_time = 0x200;
    e.position = at;
    e.damping = 1.0;
}

/// 10003000: the four points of a way from `from` to `to` bent `bend` to the side after its first third and as far to
/// the other before its last.
fn stream_points(from: [f32; 4], to: [f32; 4], bend: f32) -> [[f32; 4]; 4] {
    let d: [f32; 3] = std::array::from_fn(|c| to[c] - from[c]);
    let (pitch, yaw) = way(d);
    let side = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [bend, 0.0, 0.0, 1.0]);
    let third = d.map(|v| v / 3.0);
    let mut first = [1.0; 4];
    let mut second = [1.0; 4];
    for c in 0..3 {
        first[c] = from[c] + third[c] + side[c];
        second[c] = (third[c] * 2.0 + from[c]) - side[c];
    }
    [from, first, second, to]
}

/// The point `along` a stream's way (a cubic curve through its ends).
fn stream_point(p: &[[f32; 4]; 4], along: f32) -> [f32; 4] {
    let r = 1.0 - along;
    let square = along * along;
    let mut out = [1.0; 4];
    for (c, v) in out.iter_mut().take(3).enumerate() {
        *v = r * along * r * 3.0 * p[1][c]
            + r * r * r * p[0][c]
            + square * r * 3.0 * p[2][c]
            + square * along * p[3][c];
    }
    out
}

/// 10009410: the middle of the targets' places.
pub(super) fn targets_middle(t: &Toolkit, h: &Host) -> Option<[f32; 4]> {
    let api = h.api.as_deref()?;
    let n = t.frame.targets.slots.len();
    let mut sum = [0.0f32; 3];
    for i in 0..n {
        let p = api.chr_position(t.frame.targets.handle(i as i32));
        for c in 0..3 {
            sum[c] += p[c];
        }
    }
    let k = n as f32;
    Some([sum[0] / k, sum[1] / k, sum[2] / k, 1.0])
}

/// 10009610 (the timelines' opcode 45): the summoner (the party's second slot) shown or not; for a monster's effect, the
/// monsters but itself.
pub(super) fn show_summoner(api: &mut dyn super::sdk::EffectApi, attacker: u8, on: u8) {
    if !(0x14..0x1c).contains(&attacker) {
        return api.set_visible(1, 2, on);
    }
    for slot in api.battle_list(0xb) {
        if slot != attacker {
            api.set_visible(slot, 2, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_go_from_end_to_end() {
        let (from, to) = ([1.0, 2.0, 3.0, 1.0], [-20.0, 0.0, 40.0, 1.0]);
        let points = stream_points(from, to, 90.0);
        assert_eq!(stream_point(&points, 0.0), from);
        assert_eq!(stream_point(&points, 1.0), to);
        let other = stream_points(from, to, -90.0);
        let middle: [f32; 3] = std::array::from_fn(|c| points[1][c] + other[1][c] - 2.0 * from[c]);
        let third: [f32; 3] = std::array::from_fn(|c| (to[c] - from[c]) / 3.0 * 2.0);
        assert!((0..3).all(|c| (middle[c] - third[c]).abs() < 1e-3), "{middle:?} {third:?}");
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, file, records, calls) in [(307, &FULL, 0xe, 27), (605, &SHORT, 7, 11)] {
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!((0..records).all(|k| e.space.u32(list + 4 * k) != 0));
            // Every function of the timeline is known, along its jumps.
            let (mut at, mut called) = (file.script, 0);
            for _ in 0..400 {
                let op = e.space.u16(at);
                let f = e.space.u32(at + 4);
                at += match op {
                    0 | 16 | 23 => 4,
                    1 => {
                        at = f;
                        continue;
                    }
                    7 | 9 => {
                        assert!(f == 0 || HellfireStep::of(f).is_some(), "{f:#x}");
                        called += 1;
                        8
                    }
                    18 | 19 | 21 | 24..=27 | 45 => 8,
                    13 | 15 | 17 | 35 | 50 => 12,
                    30 | 31 => 16,
                    28 | 29 => 20,
                    12 => break,
                    _ => panic!("opcode {op} at {at:#x}"),
                };
            }
            assert_eq!(called, calls);
            // The pieces of the rock have faces, about a middle of their own.
            let pieces = e.rock_pieces(file);
            assert!(pieces.iter().all(|p| p.middle[3] == 1.0 && p.middle[..3].iter().any(|v| *v != 0.0)));
            if !file.short {
                assert_eq!(
                    [0x1000_f464, 0x1000_f468, 0x1000_f46c, 0x1000_f470].map(|a| e.space.f32(a)),
                    [0.108_000_01, 0.11, 0.12, 0.120_000_005]
                );
            }
        }
    }
}
