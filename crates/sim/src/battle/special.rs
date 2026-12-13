//! Special battle 1, the sea (7056(1): the S.S. Liki's deck, slik02_00): the ship's sway (DAT 11360a4, the
//! 0x870 bytes 79de60 takes) that MsBattleSpecial (79d430) moves each frame, and MsTransSpPos's turn by it
//! (79e1b0). Yn_PSimTest and MsBattleSpecialInit are empty on PC (919f30, 91ade0).

use super::records::Fields;
use super::{Battle, FieldCall};
use crate::chr::elements::{self, Mat};

type Vec4 = [f32; 4];

/// The sway block (DAT 11360a4) of special battle 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Sea {
    /// +0x800: the sea's turn (x 0, y the middle part's turn, z the roll, w 1); user_malloc's, unset until the
    /// first frame.
    pub turn: Option<Vec4>,
    /// +0x814..: the three parts' drift (the step / 100 over (8 − n) · 32 each frame).
    pub drift: [f32; 3],
    /// +0x820: the sway the roll follows.
    pub sway: f32,
    /// +0x824..: the three parts' turns (a quarter of the way to the drift each frame).
    pub part_turns: [f32; 3],
    /// +0x830: the roll.
    pub roll: f32,
    /// +0x834: the slow turn of all parts (0.0004 a frame).
    pub heading: f32,
    /// +0x838: the roll's speed.
    pub speed: f32,
    /// +0x83c: last frame's speed.
    pub last_speed: f32,
    /// +0x840: last frame's difference between the roll and the step's target.
    pub last_difference: f32,
    /// +0x844: how far the deck is raised (the bob; MsTransSpPos takes it off a place's height).
    pub bob: f32,
    /// +0x848: the bob's phase.
    pub bob_phase: f32,
    /// +0x84c: the wave's phase.
    pub wave_phase: f32,
    /// +0x850: last frame's step (the monster's heading in hundredths of a radian from 1.569738).
    pub last_step: i32,
    /// +0x854: the speed's sign changes at the same step (at most 1).
    pub swings: i32,
    /// +0x858: frames until the next wave.
    pub wave_wait: i32,
    /// +0x85c: the wave's frames left.
    pub wave_frames: i32,
    /// +0x860: the wave's length (set with +0x85c, read only while that is above 0).
    pub wave_length: i32,
    /// +0x864: the stern's turn.
    pub stern: f32,
}

impl Sea {
    /// 79de60 with mode 1: the fields it clears, +0x838 0.002 (0x3b03126f).
    pub fn new() -> Self {
        Self {
            turn: None,
            drift: [0.0; 3],
            sway: 0.0,
            part_turns: [0.0; 3],
            roll: 0.0,
            heading: 0.0,
            speed: f32::from_bits(0x3b03_126f),
            last_speed: 0.0,
            last_difference: 0.0,
            bob: 0.0,
            bob_phase: 0.0,
            wave_phase: 0.0,
            last_step: 0,
            swings: 0,
            wave_wait: 0,
            wave_frames: 0,
            wave_length: 0,
            stern: 0.0,
        }
    }
}

impl Default for Sea {
    fn default() -> Self {
        Self::new()
    }
}

/// The map objects the sea's three parts are.
const PARTS: std::ops::Range<u16> = 0x1c..0x1f;
/// The event slik0200, on the S.S. Liki's deck.
const LIKI_EVENT: u16 = 0x3d;

/// 79de60 (7056) with mode 1: the block set up, then the map's animated objects 0x1c..0x1e stopped
/// (yiDisposeAnimDObj(n, −1)).
pub fn start(b: &mut Battle) {
    b.globals.sea = Some(Sea::new());
    b.field_calls.extend(PARTS.map(FieldCall::MapObjectStop));
}

/// The runtime's double sine / cosine of a single (_CIsin / _CIcos), rounded to single.
fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

fn cos(x: f32) -> f32 {
    f64::from(x).cos() as f32
}

fn near(from: f32, to: f32) -> f32 {
    super::natives::near_angle(from, to)
}

/// What one frame of the sway gives the renderer (MsBattleSpecial's outputs: the sea's turn, its object's
/// lean and the map objects' turns).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeaFrame {
    /// The lean of the sea's object (6 less 200 × the difference's change, at least 0).
    pub lean: f32,
    /// Map objects 0x1c..0x1e's turns (x 0, y, z the roll).
    pub part_turns: [Vec4; 3],
    /// Map object 2's turn about X (the stern, MsNearRag from 0).
    pub stern_turn: f32,
}

/// MsBattleSpecial's sway for one frame (79d4c4..79daf0), from the monster's heading `angle` (slot 0x17's place,
/// MsVectorRect2Polar then MsNearRag from 0; 1.569738 without it) and the two random numbers it would draw
/// (stream 3) when a wave starts.
pub fn sway(sea: &mut Sea, angle: f32, mut random: impl FnMut() -> u32) -> SeaFrame {
    let d = f64::from;
    // __ftol2: truncated.
    let step = ((d(angle) - 1.569738) * 100.0) as i32;
    let damping = (d((5 - sea.swings) as f32) / 5.0) as f32;
    let step_f = step as f32;
    let target = (d(step_f) * 0.001953125) as f32;
    // The difference keeps the angle when the roll is on the target.
    let mut difference = angle;
    if sea.roll > target {
        sea.speed = (d(sea.speed) - 0.00013) as f32;
        difference = (d(sea.roll) - d(target)) as f32;
    } else if sea.roll < target {
        sea.speed = (d(sea.speed) + 0.00013) as f32;
        difference = (d(target) - d(sea.roll)) as f32;
    }
    let speed = (d(sea.speed) * 0.96) as f32;
    sea.speed = speed;
    if sea.last_step == step {
        let crossed = (sea.last_speed < 0.0 && 0.0 < speed) || (0.0 < sea.last_speed && speed < 0.0);
        if crossed && sea.swings < 1 {
            sea.swings += 1;
        }
    } else {
        sea.swings = 0;
    }
    sea.speed = (d(speed) * d(damping)) as f32;
    sea.sway = (d(sea.speed) + d(sea.sway)) as f32;
    let toward = near(sea.roll, sea.sway);
    sea.roll = ((d(toward) - d(sea.roll)) * 0.0625 + d(sea.roll)) as f32;
    sea.roll = near(0.0, sea.roll);
    sea.wave_wait -= 1;
    sea.last_step = step;
    sea.last_speed = sea.speed;
    if sea.wave_wait < 0 {
        sea.wave_wait = (random() & 0x1f) as i32 + 0x78;
        let length = (random() & 7) as i32 + 0x14;
        sea.wave_phase = 0.0;
        sea.wave_length = length;
        sea.wave_frames = length;
    }
    sea.wave_phase = (d(sea.wave_phase) + 3.14) as f32;
    sea.heading = near(0.0, (d(sea.heading) + 0.0004) as f32);
    sea.bob_phase = (d(sea.bob_phase) + 0.04) as f32;
    let base = ((d(sin(sea.bob_phase)) + 1.0) * 3.0) as f32;
    sea.bob = base;
    if sea.wave_frames > 0 {
        sea.wave_frames -= 1;
        let left = sea.wave_frames;
        let swell = (d(cos(sea.wave_phase)) + 1.0) * f64::from(left) / f64::from(sea.wave_length);
        sea.bob = (swell * 0.0625 + d(base)) as f32;
    }
    let pace = d(step_f) / 100.0;
    let mut part_turns = [[0.0; 4]; 3];
    for n in 0..3 {
        let share = ((8 - n as i32) * 0x20) as f32;
        sea.drift[n] = (pace / d(share) + d(sea.drift[n])) as f32;
        let toward = near(sea.part_turns[n], sea.drift[n]);
        sea.part_turns[n] = ((d(toward) - d(sea.part_turns[n])) * 0.25 + d(sea.part_turns[n])) as f32;
        sea.part_turns[n] = near(0.0, sea.part_turns[n]);
        let y = near(0.0, (d(sea.heading) + d(sea.part_turns[n])) as f32);
        part_turns[n] = [0.0, y, sea.roll, 1.0];
    }
    let change = (d(sea.last_difference) - d(difference)) as f32;
    sea.last_difference = difference;
    let lean = (6.0 - d(change.abs()) * 200.0) as f32;
    let lean = if lean < 0.0 { 0.0 } else { lean };
    sea.turn = Some([0.0, sea.part_turns[1], sea.roll, 1.0]);
    // The stern turns by the lean (kept as it is; map object 2 takes it brought near 0).
    sea.stern = (d(sea.stern) - d(lean) * 0.03) as f32;
    let stern_turn = near(0.0, sea.stern);
    SeaFrame { lean, part_turns, stern_turn }
}

/// Where the ship's launcher stands (map objects 0x14 and 0x15), and the point of it the ropes are held at (before
/// its turn); where map objects 0x18..0x1a stand.
const LAUNCHER: Vec4 = [63.0, -60.0, 267.0, 1.0];
const LAUNCHER_ROPES: Vec4 = [0.0, -13.3, -12.0, 1.0];
const OTHER_LAUNCHER: Vec4 = [-61.0, -60.0, 267.0, 1.0];

/// MsBattleSpecial (79d430) for special battle 1: the sway from slot 0x17's heading, then what it moves: the ropes'
/// ends (Yn_PSimSetPos: one at slot 0x17's option point 0xe, the other at the launcher), the sea's place, turn and
/// flow, the map's objects (MsAtelGetCameraID) and the bodies' origin matrices.
pub fn frame(b: &mut Battle) {
    let Some(mut sea) = b.globals.sea.take() else { return };
    // 1.569738 (the float at b54cd0) without slot 0x17's body.
    let mut angle = 1.569_738_f32;
    let place = b.bodies.get(0x17).map(|body| body.chr.pos());
    if let Some(p) = place {
        let [x, y, z, _] = super::places::option_point(b, 0x17, 0xe);
        b.field_calls.push(FieldCall::RopeEnd(1, [x, y, z]));
        let (heading, _, _) = super::places::polar([p[0], p[1], p[2], 1.0], None);
        angle = near(0.0, heading);
    } else {
        // Without the body the frame's launcher place is never written: map objects 0x14 / 0x15 and the ropes'
        // end there read unset stack memory.
        super::natives::gap_once(b, "special battle 1's frame without slot 0x17's body reads unset memory");
    }
    let random = &mut b.random;
    let moved = sway(&mut sea, angle, || random.next(3));
    if let Some(turn) = sea.turn {
        b.field_calls.extend(map_moves(&moved, turn, place.is_some().then_some(angle), b.event));
    }
    origin_matrices(b, &sea);
    b.globals.sea = Some(sea);
}

/// What the frame hands the map (79d9f0..79dd50): the objects' turns and places, the sea's. `angle`: slot 0x17's
/// heading, none without its body.
fn map_moves(moved: &SeaFrame, turn: Vec4, angle: Option<f32>, event: Option<u16>) -> Vec<FieldCall> {
    let d = f64::from;
    const ORIGIN: Vec4 = [0.0, 0.0, 0.0, 1.0];
    let half_turn = [0.0, std::f32::consts::PI, 0.0, 1.0];
    let object = |object: u16, rotation: Vec4, place: Vec4| FieldCall::MapObject { object, rotation, place };
    let mut calls = Vec::new();
    for (part, mut rotation) in PARTS.zip(moved.part_turns) {
        // In the S.S. Liki's event (slik0200: DAT 12fbc40, the event's number) the third part keeps its heading.
        if event == Some(LIKI_EVENT) && part == PARTS.end - 1 {
            rotation[1] = 0.0;
        }
        calls.push(object(part, rotation, ORIGIN));
    }
    let flow = |share: f32| (d(-share) * d(moved.lean)) as f32;
    calls.push(FieldCall::SeaPlace([0.0; 3]));
    calls.push(FieldCall::SeaTurn([turn[0], turn[1], turn[2]]));
    calls.push(FieldCall::SeaFlow([flow(sin(turn[1])), flow(cos(turn[1]))]));
    calls.push(object(2, [moved.stern_turn, 0.0, 0.0, 1.0], [0.0, -20.0, -140.0, 1.0]));
    if let Some(angle) = angle {
        calls.push(object(0x15, half_turn, LAUNCHER));
        let aim = near(0.0, (-d(std::f32::consts::FRAC_PI_2) - d(angle)) as f32);
        calls.push(object(0x14, [0.0, aim, 0.0, 1.0], LAUNCHER));
        calls.push(FieldCall::RopeEnd(0, launcher_ropes(aim)));
    }
    calls.extend((0x18..=0x1a).map(|other| object(other, half_turn, OTHER_LAUNCHER)));
    calls
}

/// The launcher's end of the ropes with the launcher turned to `aim`: its point turned back (7c3480, 7c3790 and
/// 7c3170 by the less of its rotation's y, z and x), at its place (MsAddPoint).
fn launcher_ropes(aim: f32) -> [f32; 3] {
    let mut m = turn_y(&elements::IDENTITY, -aim);
    m = turn_z(&m, -0.0);
    m = turn_x(&m, -0.0);
    let p = transform(&m, LAUNCHER_ROPES);
    std::array::from_fn(|k| (f64::from(p[k]) + f64::from(LAUNCHER[k])) as f32)
}

/// 7c3790 / 7c3170 / 7c3480: `m` turned in the plane of rows `a`, `b` of every column (Z: 0, 1; X: 1, 2; Y:
/// 0, 2): a·c and a·s rounded to single first, then a' = b·(−s) + a·c, b' = b·c + a·s, each rounded.
fn turn(m: &Mat, angle: f32, a: usize, b: usize) -> Mat {
    let d = f64::from;
    let (c, s) = (d(cos(angle)), d(sin(angle)));
    let mut o = *m;
    for k in 0..4 {
        let (x, y) = (d(m[k * 4 + a]), d(m[k * 4 + b]));
        let (xc, xs) = ((x * c) as f32, (x * s) as f32);
        o[k * 4 + a] = (y * -s + d(xc)) as f32;
        o[k * 4 + b] = (y * c + d(xs)) as f32;
    }
    o
}

/// 7c3790: about Z.
fn turn_z(m: &Mat, angle: f32) -> Mat {
    turn(m, angle, 0, 1)
}

/// 7c3170: about X.
fn turn_x(m: &Mat, angle: f32) -> Mat {
    turn(m, angle, 1, 2)
}

/// 7c3480: about Y (x' = z·(−s) + x·c, z' = z·c + x·s).
pub(crate) fn turn_y(m: &Mat, angle: f32) -> Mat {
    turn(m, angle, 0, 2)
}

/// 79e030's matrix for one body: the place `p` turned about Z by the sea's z then X by its x; the scale ·
/// 0.01 turned by the facing + π/2 (7c3480), the sea's z and x, at that place.
pub fn body_origin(turn: Vec4, p: [f32; 3], facing: f32, scale: [f32; 3]) -> Mat {
    let mut m = turn_z(&elements::IDENTITY, turn[2]);
    m = turn_x(&m, turn[0]);
    // The place's w is unset stack memory; it only meets the turn's zero translation.
    let place = transform(&m, [p[0], p[1], p[2], 0.0]);
    let mut org = elements::IDENTITY;
    org[0] = (f64::from(scale[0]) * 0.01) as f32;
    org[5] = (f64::from(scale[1]) * 0.01) as f32;
    org[10] = (0.01 * f64::from(scale[2])) as f32;
    let facing = (f64::from(facing) + f64::from(std::f32::consts::FRAC_PI_2)) as f32;
    org = turn_y(&org, facing);
    org = turn_z(&org, turn[2]);
    org = turn_x(&org, turn[0]);
    org[12] = place[0];
    org[13] = place[1];
    org[14] = place[2];
    org
}

/// 79e030: each record slot's body (0..0x1e; none with +0x32 or +0x12) stands on the sea: its place turned
/// about Z by the sea's z then X by its x, and its origin matrix (Ch_SetOrgMatrix, the block's +n · 0x40) the
/// record's scale (+0x3a0..+0x3a8 · 0.01), turned by its facing + π/2 (7c3480), the sea's z and x, at that
/// place.
pub fn origin_matrices(b: &mut Battle, sea: &Sea) {
    let Some(turn) = sea.turn else { return };
    for slot in 0..super::records::FULL_SLOTS {
        let rec = b.records.get(slot);
        if rec.u8_at(0x32) != 0 || rec.u8_at(0x12) != 0 {
            continue;
        }
        let scale = [rec.f32_at(0x3a0), rec.f32_at(0x3a4), rec.f32_at(0x3a8)];
        let Some(body) = b.bodies.get(slot) else { continue };
        let p = body.chr.pos();
        let facing = body.chr.f32(crate::chr::FACING);
        let org = body_origin(turn, p, facing, scale);
        if let Some(body) = b.bodies.get_mut(slot) {
            body.org = Some(org);
        }
    }
}

/// 7c1550: `p` through `m`, each column's sum rounded to single at every step (x, then y, z and w added).
pub fn transform(m: &Mat, p: Vec4) -> Vec4 {
    let d = f64::from;
    let col = |k: usize| {
        let x = (d(p[0]) * d(m[k])) as f32;
        let y = (d(p[1]) * d(m[4 + k]) + d(x)) as f32;
        let z = (d(p[2]) * d(m[8 + k]) + d(y)) as f32;
        (d(p[3]) * d(m[12 + k]) + d(z)) as f32
    };
    [col(0), col(1), col(2), col(3)]
}

/// MsTransSpPos (79e1b0) in special battle 1: the height less the bob (+0x844), then turned by the sea's turn:
/// way 0 about Z by its z then X by its x, else back (X by −x, Z by −z). None before the first frame (unset
/// memory).
pub fn trans(sea: &Sea, way: i32, p: &mut Vec4) -> bool {
    let Some(turn) = sea.turn else { return false };
    let mut m = elements::IDENTITY;
    p[1] = (f64::from(p[1]) - f64::from(sea.bob)) as f32;
    if way == 0 {
        m = turn_z(&m, turn[2]);
        m = turn_x(&m, turn[0]);
    } else {
        m = turn_x(&m, -turn[0]);
        m = turn_z(&m, -turn[2]);
    }
    *p = transform(&m, *p);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_values() {
        let s = Sea::new();
        assert_eq!(s.speed, 0.002);
        assert!(s.turn.is_none());
    }

    #[test]
    fn first_frame_on_the_rest_heading() {
        // The monster straight on 1.569738: step 0, target 0; the roll is on it (difference keeps the angle).
        let mut s = Sea::new();
        let mut draws = vec![5u32, 3u32].into_iter();
        let f = sway(&mut s, 1.569_738_f32, || draws.next().unwrap());
        // speed 0.002 · 0.96 · 5/5.
        assert_eq!(s.speed, (0.002f32 as f64 * 0.96) as f32);
        assert_eq!(s.last_step, 0);
        // The first frame starts a wave: wait (5 & 0x1f) + 0x78, length (3 & 7) + 0x14, one frame used.
        assert_eq!(s.wave_wait, 0x7d);
        assert_eq!(s.wave_length, 0x17);
        assert_eq!(s.wave_frames, 0x16);
        assert_eq!(s.wave_phase, 3.14);
        assert_eq!(s.heading, 0.0004);
        assert_eq!(s.bob_phase, 0.04);
        assert_eq!(s.drift, [0.0; 3]);
        // The difference was the angle; last 0: the change is the angle, the lean 6 − 1.569738·200 → 0.
        assert_eq!(f.lean, 0.0);
        assert_eq!(s.last_difference, 1.569_738_f32);
        assert_eq!(s.turn, Some([0.0, 0.0, s.roll, 1.0]));
    }

    #[test]
    fn step_from_the_heading() {
        // 2.0: step trunc((2 − 1.569738) · 100) = 43, target 43 / 512; the roll below it: speed up.
        let mut s = Sea::new();
        sway(&mut s, 2.0, || 0);
        assert_eq!(s.last_step, 43);
        let speed = ((0.002f32 as f64 + 0.00013) as f32 as f64 * 0.96) as f32;
        assert_eq!(s.speed, speed);
        assert_eq!(s.drift[0], (0.43f64 / 256.0) as f32);
        assert_eq!(s.drift[2], (0.43f64 / 192.0) as f32);
    }

    /// 12 frames against MsBattleSpecial run offline (re/tools/emu/sea_sway.py; work/decomp/special/sea_sway_emu.jsonl).
    #[test]
    fn frames_match_the_original() {
        let headings = [1.569738f32, 2.0, 2.0, 1.2, 1.2, -3.0, 2.9, 2.9, 0.5, 0.5, 0.5, 0.5];
        let mut draws = [5u32, 3, 7, 1, 2, 2].into_iter();
        // roll, sway, speed, bob, last difference, part turns, drift, stern; last step, swings, wave wait / frames; lean args.
        let want: [([f64; 8], [f64; 3], [f64; 3], [i32; 4], [f64; 2], [f64; 3]); 12] = [
            (
                [
                    0.00012000000424450263,
                    0.0019200000679120421,
                    0.0019200000679120421,
                    3.1199679374694824,
                    1.5697380304336548,
                    0.00039999998989515007,
                    3.140000104904175,
                    0.0,
                ],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0, 0, 125, 22],
                [-0.0, -0.0],
                [0.00039999998989515007, 0.00039999998989515007, 0.00039999998989515007],
            ),
            (
                [
                    0.00035550002939999104,
                    0.0038880002684891224,
                    0.0019680000841617584,
                    3.353874444961548,
                    0.08386437594890594,
                    0.0007999999797903001,
                    6.28000020980835,
                    0.0,
                ],
                [0.0004199218819849193, 0.0004799107264261693, 0.0005598958232440054],
                [0.0016796875279396772, 0.001919642905704677, 0.0022395832929760218],
                [43, 0, 124, 21],
                [-0.0, -0.0],
                [0.0012199218617752194, 0.001279910677112639, 0.0013598958030343056],
            ),
            (
                [
                    0.000702161283697933,
                    0.0059020803309977055,
                    0.002014080062508583,
                    3.3591372966766357,
                    0.08362887799739838,
                    0.0011999999405816197,
                    9.420000076293945,
                    -0.17858701944351196,
                ],
                [0.0011547851609066129, 0.0013197545194998384, 0.0015397134702652693],
                [0.0033593750558793545, 0.003839285811409354, 0.0044791665859520435],
                [43, 0, 123, 20],
                [-0.007856365293264389, -5.952895164489746],
                [0.0023547851014882326, 0.002519754460081458, 0.002739713527262211],
            ),
            (
                [
                    0.0011402009986341,
                    0.007710797246545553,
                    0.0018087169155478477,
                    3.581214427947998,
                    0.0710146576166153,
                    0.0015999999595806003,
                    12.5600004196167,
                    -0.28290170431137085,
                ],
                [0.0013543701497837901, 0.001547851599752903, 0.0018058267887681723],
                [0.001953125, 0.0022321429569274187, 0.0026041665114462376],
                [-36, 0, 122, 19],
                [-0.005382119212299585, -3.477151870727539],
                [0.0029543701093643904, 0.003147851675748825, 0.0034058266319334507],
            ),
            (
                [
                    0.001651586266234517,
                    0.009322365745902061,
                    0.0016115682665258646,
                    3.5960097312927246,
                    0.07145269960165024,
                    0.001999999862164259,
                    15.700000762939453,
                    -0.4602734446525574,
                ],
                [0.0011525488225743175, 0.0013171816244721413, 0.0015366522129625082],
                [0.0005468750023283064, 0.0006250001024454832, 0.0007291664951480925],
                [-36, 0, 121, 18],
                [-0.007787691429257393, -5.912386417388916],
                [0.0031525488011538982, 0.0033171814866364002, 0.003536652075126767],
            ),
            (
                [
                    0.0022199039813131094,
                    0.0107446713373065,
                    0.001422305591404438,
                    3.80549693107605,
                    0.8922765851020813,
                    0.0023999998811632395,
                    18.84000015258789,
                    -0.4602734446525574,
                ],
                [-0.003451824188232422, -0.003945350646972656, -0.004602909088134766],
                [-0.017265625298023224, -0.019732141867280006, -0.023020833730697632],
                [-456, 0, 120, 17],
                [0.0, -0.0],
                [-0.0010519027709960938, -0.0015454292297363281, -0.0022029876708984375],
            ),
            (
                [
                    0.002845840295776725,
                    0.012234884314239025,
                    0.0014902133261784911,
                    3.8290696144104004,
                    0.25754570960998535,
                    0.00279999990016222,
                    21.979999542236328,
                    -0.4602734446525574,
                ],
                [-0.005606174468994141, -0.006407737731933594, -0.007475376129150391],
                [-0.012070313096046448, -0.013794641941785812, -0.016093749552965164],
                [133, 0, 119, 16],
                [0.0, -0.0],
                [-0.0028061866760253906, -0.0036077499389648438, -0.004675388336181641],
            ),
            (
                [
                    0.003529868321493268,
                    0.01379028894007206,
                    0.0015554047422483563,
                    4.0252180099487305,
                    0.2569197714328766,
                    0.0031999999191612005,
                    25.119998931884766,
                    -0.6365178227424622,
                ],
                [-0.005923271179199219, -0.006770133972167969, -0.007898330688476562],
                [-0.006875000428408384, -0.007857142016291618, -0.009166666306555271],
                [133, 0, 118, 15],
                [0.03977296128869057, -5.874677658081055],
                [-0.002723217010498047, -0.003570079803466797, -0.004698276519775391],
            ),
            (
                [
                    0.004256668966263533,
                    0.015158677473664284,
                    0.001368388650007546,
                    4.056826591491699,
                    0.2105611115694046,
                    0.003599999938160181,
                    28.259998321533203,
                    -0.6365178227424622,
                ],
                [-0.0071964263916015625, -0.008224964141845703, -0.009595394134521484],
                [-0.011015625670552254, -0.012589285150170326, -0.014687499962747097],
                [-106, 0, 117, 14],
                [0.0, -0.0],
                [-0.0035963058471679688, -0.004624843597412109, -0.005995273590087891],
            ),
            (
                [
                    0.00501234782859683,
                    0.016347531229257584,
                    0.0011888531735166907,
                    4.238902568817139,
                    0.21128791570663452,
                    0.003999999724328518,
                    31.39999771118164,
                    -0.8121569752693176,
                ],
                [-0.009186267852783203, -0.010499000549316406, -0.012248516082763672],
                [-0.015156250447034836, -0.017321428284049034, -0.02020833268761635],
                [-106, 0, 116, 13],
                [0.06146673113107681, -5.854316234588623],
                [-0.0051860809326171875, -0.006498813629150391, -0.008248329162597656],
            ),
            (
                [
                    0.00578432809561491,
                    0.017364030703902245,
                    0.0010164991253986955,
                    4.277822971343994,
                    0.21204359829425812,
                    0.004399999510496855,
                    34.53999710083008,
                    -0.987622857093811,
                ],
                [-0.011713981628417969, -0.013387680053710938, -0.01561880111694336],
                [-0.019296875223517418, -0.022053571417927742, -0.025729166343808174],
                [-106, 0, 115, 12],
                [0.07830037921667099, -5.848339557647705],
                [-0.007314205169677734, -0.008987903594970703, -0.011219024658203125],
            ),
            (
                [
                    0.006561249494552612,
                    0.01821506954729557,
                    0.0008510391344316304,
                    4.445114612579346,
                    0.21281558275222778,
                    0.004799999296665192,
                    37.679996490478516,
                    -1.162990927696228,
                ],
                [-0.014645099639892578, -0.01673746109008789, -0.01952648162841797],
                [-0.0234375, -0.02678571455180645, -0.03125],
                [-106, 0, 114, 11],
                [0.0978359803557396, -5.844784259796143],
                [-0.009845256805419922, -0.011937618255615234, -0.014726638793945312],
            ),
        ];
        let mut s = Sea::new();
        for (n, (h, w)) in headings.iter().zip(want.iter()).enumerate() {
            let f = sway(&mut s, *h, || draws.next().unwrap());
            let got = [s.roll, s.sway, s.speed, s.bob, s.last_difference, s.heading, s.wave_phase, s.stern];
            for k in 0..8 {
                assert_eq!(got[k], w.0[k] as f32, "frame {n} value {k}");
            }
            for k in 0..3 {
                assert_eq!(s.part_turns[k], w.1[k] as f32, "frame {n} part {k}");
                assert_eq!(f.part_turns[k][2], s.roll);
                assert_eq!(s.drift[k], w.2[k] as f32, "frame {n} drift {k}");
                assert_eq!(f.part_turns[k][1], w.5[k] as f32, "frame {n} map object {k}");
            }
            assert_eq!([s.last_step, s.swings, s.wave_wait, s.wave_frames], w.3, "frame {n}");
            // yiSetRotTransDObj(−sin(y) · lean, −cos(y) · lean), y the middle part's turn.
            let y = s.turn.unwrap()[1];
            let lean_args =
                [(-(f64::from(y).sin() as f32) * f.lean), (-(f64::from(y).cos() as f32) * f.lean)];
            assert_eq!(lean_args, [w.4[0] as f32, w.4[1] as f32], "frame {n} lean");
        }
    }

    /// What five frames hand the map, against MsBattleSpecial run offline (re/tools/emu/sea_moves.py) in another event
    /// and in slik0200: every call's numbers, hashed frame on frame.
    #[test]
    fn map_moves_match_the_original() {
        let want = [
            (
                0u16,
                [
                    0x2ec0093a088e0252,
                    0xb2ca87f68fbb1cc2,
                    0x6caf6d7bfa9bac7d,
                    0xddef25c46a04de60,
                    0x3736eb7d5f0d5513,
                ],
            ),
            (
                LIKI_EVENT,
                [
                    0xac7bd2e40baceece,
                    0xbf36e142641f933d,
                    0x95e4dc8638730c16,
                    0xe2208d947119783f,
                    0x433590ae33e40a54,
                ],
            ),
        ];
        for (event, want) in want {
            let mut sea = Sea::new();
            let mut draws = [5u32, 3, 7, 1].into_iter();
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for (heading, want) in [2.0f32, 2.0, 1.2, -3.0, 0.579_212_1].into_iter().zip(want) {
                let angle = near(0.0, heading);
                let moved = sway(&mut sea, angle, || draws.next().unwrap());
                for call in map_moves(&moved, sea.turn.unwrap(), Some(angle), Some(event)) {
                    let (head, values) = match call {
                        FieldCall::MapObject { object, rotation, place } => {
                            (vec![1, u32::from(object)], [rotation, place].concat())
                        }
                        FieldCall::RopeEnd(end, p) => (vec![2, end as u32], p.to_vec()),
                        FieldCall::SeaPlace(p) => (vec![3], p.to_vec()),
                        FieldCall::SeaTurn(p) => (vec![4], p.to_vec()),
                        FieldCall::SeaFlow(p) => (vec![5], p.to_vec()),
                        _ => unreachable!(),
                    };
                    let bits = values.into_iter().map(|v| if v == 0.0 { 0 } else { v.to_bits() });
                    for v in head.into_iter().chain(bits) {
                        hash = (hash ^ u64::from(v)).wrapping_mul(0x100_0000_01b3);
                    }
                }
                assert_eq!(hash, want, "event {event:#x} heading {heading}");
            }
        }
    }

    /// MsTransSpPos run offline (re/tools/emu/sea_trans.py).
    #[test]
    fn trans_matches_the_original() {
        let cases: [(i32, f32, f32, f32, Vec4, [f64; 4]); 3] = [
            (
                0,
                0.3,
                0.7,
                1.25,
                [10.0, -4.0, 7.0, 1.0],
                [11.03056526184082, 0.24972596764564514, 7.404510974884033, 1.0],
            ),
            (
                1,
                0.3,
                0.7,
                1.25,
                [10.0, -4.0, 7.0, 1.0],
                [5.749993324279785, -8.696070671081543, 8.238836288452148, 1.0],
            ),
            (
                0,
                0.0,
                0.00352987,
                3.8,
                [-61.0, -60.0, 267.0, 1.0],
                [-60.7744140625, -64.01492309570312, 267.0, 1.0],
            ),
        ];
        for (way, x, z, bob, p, want) in cases {
            let mut s = Sea::new();
            s.turn = Some([x, 0.0, z, 1.0]);
            s.bob = bob;
            let mut q = p;
            assert!(trans(&s, way, &mut q));
            assert_eq!(q, want.map(|v| v as f32), "way {way}");
        }
    }

    /// 79e030 run offline (re/tools/emu/sea_bodies.py).
    #[test]
    fn body_origin_matches_the_original() {
        let cases: [(Vec4, [f32; 3], f32, [f32; 3], [f64; 16]); 2] = [
            (
                [0.0, 0.0, 0.0035, 1.0],
                [12.5, -1.0, 30.25],
                0.7,
                [100.0, 100.0, 100.0],
                [
                    -0.6442137360572815,
                    -0.0022547573316842318,
                    0.7648422122001648,
                    0.0,
                    -0.0034999928902834654,
                    0.9999938607215881,
                    0.0,
                    0.0,
                    -0.7648375034332275,
                    -0.0026769423857331276,
                    -0.6442176699638367,
                    0.0,
                    12.503423690795898,
                    -0.9562439322471619,
                    30.25,
                    1.0,
                ],
            ),
            (
                [0.21, 0.0, -0.4, 1.0],
                [-7.0, 3.0, 11.0],
                -2.5,
                [95.0, 110.0, 100.0],
                [
                    0.5236678719520569,
                    -0.057883210480213165,
                    -0.7905197143554688,
                    0.0,
                    0.4283601641654968,
                    0.9909088015556335,
                    0.21120472252368927,
                    0.0,
                    0.7379021048545837,
                    -0.42988353967666626,
                    0.5202889442443848,
                    0.0,
                    -5.279171943664551,
                    3.0754613876342773,
                    11.902599334716797,
                    1.0,
                ],
            ),
        ];
        for (turn, p, facing, scale, want) in cases {
            assert_eq!(body_origin(turn, p, facing, scale), want.map(|v| v as f32));
        }
    }

    #[test]
    fn trans_takes_the_bob_and_turns() {
        let mut s = Sea::new();
        let mut p = [1.0, 2.0, 3.0, 1.0];
        assert!(!trans(&s, 0, &mut p));
        s.turn = Some([0.0, 0.0, 0.0, 1.0]);
        s.bob = 0.5;
        assert!(trans(&s, 0, &mut p));
        assert_eq!(p, [1.0, 1.5, 3.0, 1.0]);
        // A quarter turn about Z: x to y.
        s.bob = 0.0;
        s.turn = Some([0.0, 0.0, std::f32::consts::FRAC_PI_2, 1.0]);
        let mut q = [1.0, 0.0, 0.0, 1.0];
        trans(&s, 0, &mut q);
        assert!((q[1] - 1.0).abs() < 1e-6 && q[0].abs() < 1e-6);
        let mut back = q;
        trans(&s, 1, &mut back);
        assert!((back[0] - 1.0).abs() < 1e-6 && back[1].abs() < 1e-6);
    }
}
