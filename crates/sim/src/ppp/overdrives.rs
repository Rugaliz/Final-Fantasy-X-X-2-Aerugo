//! The overdrive effect programs: toolkit drivers ([`super::battle_magic`]) that also play a timeline script
//! (the 53-opcode interpreter they share with the other timeline files) and the attacker's motion sequence.
//!
//! What these files add to the toolkit:
//! - the timeline (kind-1 task): its script in the file, a frame callback and a per-frame callback; the script
//!   calls the file's own functions (by their address in the file, [`Handler`] here);
//! - the motion sequence (timeline opcodes 13 / 14): a list in the file of (motion, then) pairs the attacker
//!   plays — each motion through MsEffectSetMotion, then a wait, the motion's end, or the effect motion's end
//!   (MsEffectEndMotion) — run beside the timeline; the effect is over when both are;
//! - shake ramps (kind 1: the screen offsets the run pass hands over), screen fades, frame-final callbacks
//!   (op_func_final_set kind 0x20, run after the draw);
//! - the effect pause (DAT 12fbbbb) while the overdrive's input window is up.
//!
//! Ported: Dragon Fang (magic_0395), Shooting Star (magic_0394), Banishing Blade (magic_0396), Tornado
//! (magic_0397), Spiral Cut (magic_0390).

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::sdk::{SoundSeq, TaskEnd};
use super::timeline::{Script, ScriptState};

/// The overdrive files ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overdrive {
    DragonFang,
    ShootingStar,
    BanishingBlade,
    Tornado,
    SpiralCut,
}

/// Where an overdrive file keeps what its code reads: its timeline script and constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverdriveLayout {
    pub kind: Overdrive,
    pub script: u32,
    /// The window dim's alpha scale (a float of the file).
    pub dim_scale: u32,
}

/// The file's own functions its script names (op 7 runs one, op 8 hands it the frames, op 9 sets it as the
/// per-frame callback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handler {
    /// Dragon Fang (magic_0395).
    AfterImageOn,
    WindowArm,
    WindowWait,
    WindowEnd,
    FinalStrike,
    Rumble,
    Strikes,
    AfterImageOff,
    /// Shooting Star (magic_0394).
    Approach,
    Leap,
    Strike,
    Return,
    /// Banishing Blade (magic_0396).
    Charge,
    Flash,
    Glow,
    Slash,
    Blades,
    FinishSound,
    /// Tornado (magic_0397).
    PartyOut,
    Gather,
    TurnToTarget,
    Whirl,
    WhirlCurve,
    Lift,
    NoLimit,
    LimitBurst,
    LimitFlash,
    LimitEnd,
    Drop,
    PartyIn,
    PartyBack,
    /// Spiral Cut (magic_0390).
    SpiralLeap,
    LeapStep,
    SpiralStrike,
}

/// A frame-final callback a file registers (op_func_final_set kind 0x20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    /// Dragon Fang's dim while its window is up (10003ef0).
    WindowDim,
}

impl Overdrive {
    /// The handler at `addr` of the file.
    fn handler(self, addr: u32) -> Option<Handler> {
        use Handler::*;
        Some(match (self, addr) {
            (Overdrive::DragonFang, 0x1000_4340) => AfterImageOn,
            (Overdrive::DragonFang, 0x1000_3fc0) => WindowArm,
            (Overdrive::DragonFang, 0x1000_4000) => WindowWait,
            (Overdrive::DragonFang, 0x1000_40b0) => WindowEnd,
            (Overdrive::DragonFang, 0x1000_4950) => FinalStrike,
            (Overdrive::DragonFang, 0x1000_4110) => Rumble,
            (Overdrive::DragonFang, 0x1000_4380) => Strikes,
            (Overdrive::DragonFang, 0x1000_4920) => AfterImageOff,
            (Overdrive::ShootingStar, 0x1000_4b10) => AfterImageOn,
            (Overdrive::ShootingStar, 0x1000_4b80) => Approach,
            (Overdrive::ShootingStar, 0x1000_46b0) => WindowArm,
            (Overdrive::ShootingStar, 0x1000_46f0) => WindowWait,
            (Overdrive::ShootingStar, 0x1000_47a0) => WindowEnd,
            (Overdrive::ShootingStar, 0x1000_50d0) => Leap,
            (Overdrive::ShootingStar, 0x1000_5640) => Strike,
            (Overdrive::ShootingStar, 0x1000_5ad0) => Return,
            (Overdrive::ShootingStar, 0x1000_4b50) => AfterImageOff,
            (Overdrive::BanishingBlade, 0x1000_4d20) => AfterImageOn,
            (Overdrive::BanishingBlade, 0x1000_49a0) => WindowArm,
            (Overdrive::BanishingBlade, 0x1000_49e0) => WindowWait,
            (Overdrive::BanishingBlade, 0x1000_4a90) => WindowEnd,
            (Overdrive::BanishingBlade, 0x1000_4d90) => Charge,
            (Overdrive::BanishingBlade, 0x1000_4e60) => Flash,
            (Overdrive::BanishingBlade, 0x1000_5170) => Glow,
            (Overdrive::BanishingBlade, 0x1000_5200) => Slash,
            (Overdrive::BanishingBlade, 0x1000_7d50) => Blades,
            (Overdrive::BanishingBlade, 0x1000_4e20) => FinishSound,
            (Overdrive::BanishingBlade, 0x1000_4d60) => AfterImageOff,
            (Overdrive::Tornado, 0x1000_44f0) => AfterImageOn,
            (Overdrive::Tornado, 0x1000_63f0) => PartyOut,
            (Overdrive::Tornado, 0x1000_4790) => Gather,
            (Overdrive::Tornado, 0x1000_4560) => TurnToTarget,
            (Overdrive::Tornado, 0x1000_4530) => AfterImageOff,
            (Overdrive::Tornado, 0x1000_4830) => Whirl,
            (Overdrive::Tornado, 0x1000_4a80) => WhirlCurve,
            (Overdrive::Tornado, 0x1000_5020) => Lift,
            (Overdrive::Tornado, 0x1000_4100) => WindowArm,
            (Overdrive::Tornado, 0x1000_4140) => WindowWait,
            (Overdrive::Tornado, 0x1000_41f0) => WindowEnd,
            (Overdrive::Tornado, 0x1000_63e0) => NoLimit,
            (Overdrive::Tornado, 0x1000_6070) => LimitBurst,
            (Overdrive::Tornado, 0x1000_6240) => LimitFlash,
            (Overdrive::Tornado, 0x1000_6390) => LimitEnd,
            (Overdrive::Tornado, 0x1000_58d0) => Drop,
            (Overdrive::Tornado, 0x1000_6450) => PartyIn,
            (Overdrive::Tornado, 0x1000_64b0) => PartyBack,
            (Overdrive::SpiralCut, 0x1000_15b0) => AfterImageOn,
            (Overdrive::SpiralCut, 0x1000_1750) => SpiralLeap,
            (Overdrive::SpiralCut, 0x1000_1be0) => LeapStep,
            (Overdrive::SpiralCut, 0x1000_1ef0) => SpiralStrike,
            (Overdrive::SpiralCut, 0x1000_2100) => AfterImageOff,
            _ => return None,
        })
    }
}

/// The overdrive file for magic file `magic`, when ported, with its toolkit layout.
pub fn layout(
    magic: u32,
) -> Option<(OverdriveLayout, super::battle_magic::ToolkitLayout, super::driver::Layout)> {
    use super::battle_magic::{Kind, ToolkitLayout};
    use super::driver::Layout;
    Some(match magic {
        395 => (
            OverdriveLayout { kind: Overdrive::DragonFang, script: 0x1000_86a8, dim_scale: 0x1000_729c },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0x1000_72a8,
                sounds: 0x1000_8724,
                own_sounds: 0x1000_8180,
                point_ids: 0x1000_8020,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0x1000_72b4,
                light_high: 0x1000_72b0,
            },
            Layout { oef2: 0x1000_9430, table: 0x1000_81a8, work: 0x100d_3b50, work_size: 0x4_0000 },
        ),
        394 => (
            OverdriveLayout { kind: Overdrive::ShootingStar, script: 0x1000_9598, dim_scale: 0x1000_8230 },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0x1000_8248,
                sounds: 0x1000_9638,
                own_sounds: 0x1000_9170,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_ab60, table: 0x1000_91b0, work: 0x1008_7350, work_size: 0x4_0000 },
        ),
        396 => (
            OverdriveLayout { kind: Overdrive::BanishingBlade, script: 0x1000_b788, dim_scale: 0x1000_a2fc },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0,
                sounds: 0,
                own_sounds: 0,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_cd90, table: 0x1000_b170, work: 0x100e_05c0, work_size: 0x4_0000 },
        ),
        390 => (
            OverdriveLayout { kind: Overdrive::SpiralCut, script: 0x1000_86e0, dim_scale: 0x1000_7308 },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0,
                sounds: 0,
                own_sounds: 0x1000_803c,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_9740, table: 0x1000_80a0, work: 0x100c_2b80, work_size: 0x4_0000 },
        ),
        397 => (
            OverdriveLayout { kind: Overdrive::Tornado, script: 0x1000_96f0, dim_scale: 0x1000_82b8 },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0,
                sounds: 0,
                own_sounds: 0,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_b670, table: 0x1000_91a0, work: 0x1010_1c50, work_size: 0x4_0000 },
        ),
        _ => return None,
    })
}

/// The motion sequence (the file's 0x20-byte block, opcodes 13 / 14): the list, the target it plays on (−1 the
/// attacker), its slot and handle, the entry at, whether it is done, the wait (and the count of waits ended), and
/// how it plays (0 the effect motion, 1 / 2 the character engine's own).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MotionSeq {
    pub list: u32,
    pub target: i32,
    pub slot: u8,
    pub handle: u32,
    pub at: i32,
    pub done: bool,
    pub wait: i16,
    pub count: i16,
    pub mode: u16,
}

/// A shake ramp (10002b90): a quadratic curve from `x[0]` through `x[1]` to `x[2]` (and `y` the same) as `t`
/// goes up by `step` a frame, for `frames` after `delay`; flags 1 / 2 scale x / y by the VU random, 4 keeps it
/// at the end, 0x8000 ended.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shake {
    pub x: [f32; 3],
    pub y: [f32; 3],
    pub t: f32,
    pub step: f32,
    pub delay: i32,
    pub frames: i32,
    pub flags: u16,
}

/// A screen fade ramp (10002a10): from one colour to another over `frames` after `delay`, `hold` frames more at
/// the end, the blend function.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fade {
    pub from: [u8; 4],
    pub to: [u8; 4],
    pub delay: i32,
    pub left: i32,
    pub frames: i32,
    pub hold: i32,
    pub blend: u16,
}

/// An overdrive driver's state beside the toolkit's.
#[derive(Debug, Clone, PartialEq)]
pub struct OverdriveState {
    pub layout: OverdriveLayout,
    pub script: Script,
    pub motions: MotionSeq,
    pub shakes: Vec<Shake>,
    pub fades: Vec<Fade>,
    pub finals: Vec<Final>,
    /// The attacker's place and its facing as the set-up read them (+0x10a0, +0x1524 of the driver block).
    pub place: [f32; 4],
    pub facing: f32,
    /// The after-image's handle (+0x152c), the end (+0x1530).
    pub after_image: u32,
    pub ended: bool,
    /// The window: its state, the frame count, the pause set (Dragon Fang: 1027d094, 100d3aa0, 100d3ae8),
    /// whether the technique's limit was reached (1027d0a0).
    pub window: u8,
    pub counter: i32,
    pub paused: bool,
    pub limit: bool,
    /// Shooting Star: where the leap lands (+0xb40), where it starts and returns to (+0xb50), the curve's frame
    /// count (+0xc88), the thrown target's flight, the dust sprites.
    pub dest: [f32; 4],
    pub home: [f32; 4],
    pub count: i32,
    pub flight: Flight,
    pub sprites: Option<super::timeline::SpritePool>,
    /// Banishing Blade's blades.
    pub blades: Vec<Blade>,
    /// Tornado: where it whirls (+0x1900: the first target's point 0x10 in the battles listed at 10009130, else
    /// the monsters' centre; at the attacker's height), the facing toward it (+0x23f8), the attacker's turn's
    /// frames left (+0x23fc, 16), the whirl's start and frames left (+0x1910, +0x2400), its part and the limit's
    /// burst part, the lifted targets and whether their spin goes on.
    pub centre: [f32; 4],
    pub aim: f32,
    pub turn_count: i32,
    pub whirl_from: [f32; 4],
    pub whirl_count: i32,
    pub whirl_part: Option<usize>,
    pub burst_part: Option<usize>,
    pub lifts: Vec<Lift>,
    pub lifting: bool,
    /// Spiral Cut: the leap's arc height (+0xc64) and the gravity mode kept over it (+0xc74).
    pub arc: f32,
    pub gravity: i32,
}

/// A target the Tornado lifts (its 0xac-byte entry at +0x1e90): its place (+0x70; y rising by the velocity,
/// +0x44, which the acceleration, +0x54, changes), its turns (+0x60) and scales (+0x80), where it is around the
/// centre (+0x90) and how fast that turns (+0x94, by +0x98 a frame, at least −0.1257), the radius from and to
/// (+0x9c, +0xa0) over the frames left (+0xa4, of 500), the frames before it moves (+0xa8), and its matrix's
/// place (+0x30) the effect holds the body by.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lift {
    pub slot: u8,
    pub place: [f32; 4],
    pub velocity: f32,
    pub acceleration: f32,
    pub turn: [f32; 3],
    pub scale: [f32; 3],
    pub around: f32,
    pub spin: f32,
    pub spin_step: f32,
    pub radius: (f32, f32),
    pub count: i32,
    pub delay: i32,
    pub at: [f32; 4],
}

/// A Banishing Blade blade (its 0x540-byte block): its part, its path (seven points at +0x488, the last
/// repeated), the frames before it flies (+0x528) and the flight's frames left (+0x52c, 50; −1 once a trailing
/// blade has struck), how it ends (+0x530: 0 / 1 / 2 the strike's record 4 / 5 / 3; 2 trails), whether its
/// strike lands the hits (+0x534), the trail's length (+0x484, 64, two less a frame after the strike).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Blade {
    pub part: usize,
    pub points: [[f32; 4]; 8],
    pub delay: i32,
    pub count: i32,
    pub mode: i32,
    pub hits: bool,
    pub trail: i32,
}

/// A blade as 10005740 / 10006eb0 set it up: its record and scale, its start beside the attacker (x, z before
/// the turn), its end's offset across from the first target (x), the bend of its path (x across, the second and
/// third points' rise), how it ends and whether it lands the hits.
struct BladePlan {
    record: u32,
    scale: u32,
    start: (f32, f32),
    across: f32,
    bend: f32,
    rise: (f32, f32),
    mode: i32,
    hits: bool,
}

/// A thrown target's flight (Shooting Star 100053e0): its place, velocity and acceleration, its turns (X and Y
/// spin on), the frames left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flight {
    pub slot: u8,
    pub place: [f32; 4],
    pub velocity: [f32; 4],
    pub acceleration: [f32; 4],
    pub turn: [f32; 3],
    pub frames: i32,
}

impl OverdriveState {
    pub fn new(layout: OverdriveLayout) -> OverdriveState {
        OverdriveState {
            layout,
            script: Script::default(),
            motions: MotionSeq::default(),
            shakes: Vec::new(),
            fades: Vec::new(),
            finals: Vec::new(),
            place: [0.0; 4],
            facing: 0.0,
            after_image: u32::MAX,
            ended: false,
            window: 0,
            counter: 0,
            paused: false,
            limit: false,
            dest: [0.0; 4],
            home: [0.0; 4],
            count: 0,
            flight: Flight::default(),
            sprites: None,
            blades: Vec::new(),
            centre: [0.0; 4],
            aim: 0.0,
            turn_count: 0,
            whirl_from: [0.0; 4],
            whirl_count: 0,
            whirl_part: None,
            burst_part: None,
            lifts: Vec::new(),
            lifting: false,
            arc: 0.0,
            gravity: 0,
        }
    }
}

/// A turn wrapped into ±π.
fn wrap(v: f32) -> f32 {
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

/// `v` turned about Y by `facing` (the matrix the files build: unit, rot X 0, rot Y).
fn turned_by(facing: f32, v: [f32; 4]) -> [f32; 4] {
    use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
    let m = rot_y(&rot_x(&IDENTITY, 0.0), facing);
    apply4(&m, v)
}

/// The leap and return curves (a quartic from `from` toward `to`, the curve's weights k1 and k2 on the middle
/// terms and k3 on the fourth): r·t·r²·4·d·k0 + r⁴·d + t²·r²·4·d·k1 + t²·r·t·4·d·k2 + from.
fn curve(t: f32, from: f32, to: f32, k: [f32; 3]) -> f32 {
    let r = 1.0 - t;
    let d = to - from;
    let rr = r * r;
    let tt = t * t;
    r * t * rr * 4.0 * d * k[0]
        + rr * rr * d
        + tt * rr * 4.0 * d * k[1]
        + tt * r * t * 4.0 * d * k[2]
        + tt * tt * 0.0
        + from
}

/// 4.712389 − a facing, wrapped into ±π.
fn turned(f: f32) -> f32 {
    let v = 4.712_389 - f;
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

impl Effect {
    /// The overdrive's set-up after its ready answer (Dragon Fang 10004bc0): the attacker's place and facing,
    /// the timeline at its script, the colour transform on, the timeline task (kind 1) and the parts task (kind 2).
    pub(super) fn overdrive_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(mut od) = t.overdrive.take() else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let handle = t.frame.targets.attacker_handle;
        let p = api.chr_position(handle);
        od.place = [p[0], p[1], p[2], 1.0];
        od.facing = turned(api.chr_facing(handle));
        od.after_image = u32::MAX;
        od.ended = false;
        od.motions.done = true;
        od.script = Script { pc: od.layout.script, ..Script::default() };
        api.display_set(4);
        match od.layout.kind {
            Overdrive::DragonFang => {
                t.kept.fog_limit = api.fog_limit();
                t.frame.tasks.add(1, Job::Timeline);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            // 10001430 / 10002130: the limit read now (MsGetDamageLimit), the attacker's sounds following it
            // (10003fe0, kind 0); the timeline task (100013b0), the parts task (100013f0); the fog limit kept.
            Overdrive::SpiralCut => {
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                od.limit = api.damage_limit(t.id as u8, first) != 0;
                t.frame.sounds.push(SoundSeq {
                    file: self.layout.oef2,
                    events: t.layout.own_sounds,
                    ..SoundSeq::default()
                });
                let n = t.frame.sounds.len() - 1;
                t.frame.tasks.add(0, Job::FollowSounds(n));
                t.frame.tasks.add(1, Job::Timeline);
                t.frame.tasks.add(2, Job::OverdriveParts);
                t.kept.fog_limit = api.fog_limit();
            }
            // 100048e0: the leap lands short of the first target by its reach + 10 along the facing; the sprite
            // pool and its task (kind 0) between the timeline and parts tasks.
            Overdrive::ShootingStar => {
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let at = api.chr_position(t.frame.targets.handle(0));
                let away = api.reach(first) + 10.0;
                let back = turned_by(od.facing, [0.0, 0.0, away, 1.0]);
                od.dest = [at[0] + back[0], at[1] + back[1], at[2] + back[2], 1.0];
                t.frame.tasks.add(1, Job::Timeline);
                od.sprites = Some(super::timeline::SpritePool::new());
                t.frame.tasks.add(0, Job::Sprites);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            // 10007da0: the timeline task (10004af0), the sprite pool and its task (10003250, kind 0), the parts
            // task (10004b70).
            // 10006530 / 10004300: the whirl's centre and the facing toward it; the timeline task (10004250) and
            // the parts task.
            Overdrive::Tornado => {
                let centre = if super::battle_magic::listed(self, 0x1000_9130, api.battle_label()) {
                    let handle = t.frame.targets.handle(0);
                    let mut c = api.chr_point(handle, 0x10);
                    c[3] = 1.0;
                    c
                } else {
                    // 10001120: the centre of battle list 0x13's bodies.
                    let list = api.battle_list(0x13);
                    let mut sum = [0.0f32; 3];
                    for &s in &list {
                        let at = api.chr_position(api.chr_handle(s));
                        sum = [at[0] + sum[0], at[1] + sum[1], at[2] + sum[2]];
                    }
                    let n = list.len() as f32;
                    [sum[0] / n, sum[1] / n, sum[2] / n, 1.0]
                };
                od.centre = [centre[0], od.place[1], centre[2], centre[3]];
                let a = ((od.centre[2] - od.place[2]) as f64).atan2((od.centre[0] - od.place[0]) as f64);
                od.aim = turned(a as f32);
                od.turn_count = 0x10;
                od.lifts.clear();
                od.lifting = false;
                od.whirl_part = None;
                od.burst_part = None;
                t.frame.tasks.add(1, Job::Timeline);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            Overdrive::BanishingBlade => {
                od.blades.clear();
                t.frame.tasks.add(1, Job::Timeline);
                od.sprites = Some(super::timeline::SpritePool::new());
                t.frame.tasks.add(0, Job::Sprites);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
        }
        t.overdrive = Some(od);
    }

    /// The timeline task (Dragon Fang 10004160): the timeline's frame; unless the effect is paused, the motion
    /// sequence's; once both are over the end (the pause off, the light and fog back) and the task goes.
    pub(super) fn overdrive_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let ended = self.step_overdrive_script(t, &mut od, h);
        let mut out = TaskEnd::Keep;
        let paused = h.api.as_deref().is_some_and(|a| a.effect_pause());
        if !paused {
            let motions = self.step_motions(t, &mut od, h);
            if ended && motions {
                od.ended = true;
                let lit = matches!(od.layout.kind, Overdrive::DragonFang | Overdrive::SpiralCut);
                if let Some(api) = h.api.as_deref_mut() {
                    // Spiral Cut's end (10001530) has no pause to lift.
                    if od.layout.kind != Overdrive::SpiralCut {
                        api.set_effect_pause(false);
                    }
                    if lit {
                        api.set_light_colour([1.0; 3]);
                        api.set_fog_limit(t.kept.fog_limit);
                        api.set_fog_limit(t.kept.fog_limit);
                    }
                }
                if lit {
                    t.light_level = 1.0;
                }
                if od.layout.kind == Overdrive::ShootingStar
                    && let Some(pool) = od.sprites.as_ref()
                {
                    self.release_sprite_pool(pool);
                }
                if od.layout.kind == Overdrive::BanishingBlade {
                    // 10004c80: the four trail shapes' entries given back (InitVFXRenderDataShp × 0x40).
                    log::trace!("effect {}: its trail shapes are released", self.magic);
                }
                out = TaskEnd::Free;
            }
        }
        t.overdrive = Some(od);
        out
    }

    /// The parts task (Dragon Fang 100041b0): unless paused, the part list's step; with none left and the
    /// timeline over, the effect is done.
    pub(super) fn overdrive_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let paused = h.api.as_deref().is_some_and(|a| a.effect_pause());
        if paused {
            return TaskEnd::Keep;
        }
        let aim = t.overdrive.as_ref().map_or(0.0, |od| od.aim);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        if none
            && t.overdrive.as_ref().is_some_and(|od| od.ended)
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// The timeline's frame (10002960): opcodes while it runs; then its wait (by the frame's ticks), its callback
    /// state and its per-frame callback. True once it has ended.
    fn step_overdrive_script(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        while od.script.state == ScriptState::Running {
            match self.overdrive_opcode(t, od, h) {
                Some(pc) => od.script.pc = pc,
                None => {
                    od.script.state = ScriptState::Ended;
                    break;
                }
            }
        }
        match od.script.state {
            ScriptState::Ended => return true,
            ScriptState::Waiting => {
                let step = u16::from(h.ticking);
                if od.script.wait != 0xffff {
                    if step < od.script.wait {
                        od.script.wait -= step;
                    } else {
                        od.script.wait = 0;
                        od.script.state = ScriptState::Running;
                    }
                }
            }
            ScriptState::InCallback => {
                let f = od.script.callback;
                self.overdrive_function(t, od, h, f);
            }
            ScriptState::Running => {}
        }
        if od.script.frame_callback != 0 {
            let f = od.script.frame_callback;
            self.overdrive_function(t, od, h, f);
        }
        false
    }

    /// One opcode; the next pc, or none when the opcode is not ported (reported; the timeline stops).
    fn overdrive_opcode(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> Option<u32> {
        let pc = od.script.pc;
        let op = self.space.u16(pc);
        let arg = self.space.u16(pc + 2);
        let word = |e: &Effect, k: u32| e.space.u32(pc + 4 * k);
        let s = &mut od.script;
        Some(match op {
            0 => {
                s.state = ScriptState::Waiting;
                s.wait = arg;
                pc + 4
            }
            1 => word(self, 1),
            2 => s.registers[usize::from(arg & 7)],
            3 => {
                let d = usize::from(s.loop_depth & 3);
                s.loop_counts[d] = arg;
                s.loop_starts[d] = pc + 4;
                s.loop_depth = s.loop_depth.wrapping_add(1);
                pc + 4
            }
            4 => {
                let d = usize::from(s.loop_depth.wrapping_sub(1) & 3);
                if s.loop_counts[d] != 0xffff {
                    s.loop_counts[d] = s.loop_counts[d].wrapping_sub(1);
                }
                if s.loop_counts[d] == 0 {
                    s.loop_depth = s.loop_depth.wrapping_sub(1);
                    pc + 4
                } else {
                    s.loop_starts[d]
                }
            }
            5 => {
                s.returns[usize::from(s.call_depth & 3)] = pc + 8;
                s.call_depth = s.call_depth.wrapping_add(1);
                word(self, 1)
            }
            6 => {
                s.call_depth = s.call_depth.wrapping_sub(1);
                s.returns[usize::from(s.call_depth & 3)]
            }
            7 => {
                let f = word(self, 1);
                self.overdrive_function(t, od, h, f);
                pc + 8
            }
            8 => {
                s.state = ScriptState::InCallback;
                s.callback = word(self, 1);
                pc + 8
            }
            9 => {
                s.frame_callback = word(self, 1);
                pc + 8
            }
            10 => {
                s.registers[usize::from(arg & 7)] = word(self, 1);
                pc + 8
            }
            11 => {
                s.registers[usize::from(arg & 7)] = pc + 4;
                pc + 4
            }
            12 => {
                s.state = ScriptState::Ended;
                pc
            }
            // 13 / 14: the motion sequence from the list at +8 on target `arg` (14: always the attacker's slot,
            // the character engine's own motions).
            13 | 14 => {
                let target = i32::from(arg as i16);
                let list = word(self, 2);
                let f = &t.frame.targets;
                let slot = if target == -1 || op == 14 {
                    f.attacker
                } else {
                    f.slots.get(target as usize).copied().unwrap_or(0xff)
                };
                let handle = if op == 14 {
                    f.handle(target)
                } else {
                    h.api.as_deref().map_or(0, |a| a.chr_handle(slot))
                };
                od.motions = MotionSeq {
                    list,
                    target,
                    slot,
                    handle,
                    at: -1,
                    done: false,
                    wait: 1,
                    count: 0,
                    mode: if op == 14 { 2 } else { 0 },
                };
                pc + 0xc
            }
            // 17: a part freed and out of the list (the part at +8, with the instance at +4).
            17 => {
                let addr = word(self, 2);
                if let Some(i) = t.frame.parts.iter().position(|p| p.addr == addr && p.flags & 0x8000 != 0) {
                    let mut part = t.frame.parts[i].part;
                    self.run_part(h, false, &mut part, |r, part| part.free(r));
                    t.frame.parts[i].part = part;
                    t.frame.parts[i].flags &= 0x7fff;
                    t.frame.order.retain(|&k| k != i);
                } else {
                    log::error!("GAP: effect {} timeline opcode 17: no part at {addr:#x}", self.magic);
                }
                pc + 0xc
            }
            // 18: a part held (arg 1) or let go.
            18 => {
                let addr = word(self, 1);
                if let Some(p) = t.frame.parts.iter_mut().find(|p| p.addr == addr) {
                    if arg as i16 == 1 { p.flags |= 1 } else { p.flags &= !1 }
                } else {
                    log::error!("GAP: effect {} timeline opcode 18: no part at {addr:#x}", self.magic);
                }
                pc + 8
            }
            // 19 / 20: one target's (arg; −1 the attacker) shown state (MsSetMonVisible) or effect hide.
            19 | 20 => {
                let target = i32::from(arg as i16);
                let v = word(self, 1);
                let f = &t.frame.targets;
                let slot = if target == -1 {
                    f.attacker
                } else {
                    f.slots.get(target as usize).copied().unwrap_or(0xff)
                };
                let handle = f.handle(target);
                if let Some(api) = h.api.as_deref_mut() {
                    if op == 19 && slot < 0x20 {
                        api.set_visible(slot, 2, v as u8);
                    } else if op == 19 {
                        api.hide_effect(handle, v == 0);
                    } else {
                        api.hide_effect(handle, v != 0);
                    }
                }
                pc + 8
            }
            // 21: every target's shown state; 22: the other side's (the monsters for a character, else the party).
            21 | 22 => {
                let v = word(self, 1);
                let f = &t.frame.targets;
                if let Some(api) = h.api.as_deref_mut() {
                    if op == 21 {
                        for (i, &slot) in f.slots.iter().enumerate() {
                            if slot < 0x20 {
                                api.set_visible(slot, 2, v as u8);
                            } else {
                                api.hide_effect(f.handle(i as i32), v == 0);
                            }
                        }
                    } else {
                        let monster = (0x14..0x1c).contains(&f.attacker);
                        for s in api.battle_list(if monster { 9 } else { 0xb }) {
                            api.set_visible(s, 2, v as u8);
                        }
                    }
                }
                pc + 8
            }
            // 49: a file function's test; true → jump.
            49 => {
                let f = word(self, 1);
                if self.overdrive_test(t, od, h, f) { word(self, 2) } else { pc + 0xc }
            }
            // 50: a pad vibration stream (entry +8 of the OEF2 kind-9 table `arg` of the file at +4).
            50 => {
                let table =
                    super::relocate::oef2_entry(&self.space, word(self, 1), 9, u32::from(arg as i16 as u16));
                let n = word(self, 2);
                if let Some(api) = h.api.as_deref_mut() {
                    api.vibration(7, n, table);
                }
                pc + 0xc
            }
            // 51: the party's shown state (battle list 9).
            51 => {
                let v = word(self, 1);
                if let Some(api) = h.api.as_deref_mut() {
                    for s in api.battle_list(9) {
                        api.set_visible(s, 2, v as u8);
                    }
                }
                pc + 8
            }
            // 35: a sound on (the file's OEF2 kind-6 entry `arg`, its two values).
            35 => {
                let record =
                    super::relocate::oef2_entry(&self.space, word(self, 1), 6, u32::from(arg as i16 as u16));
                let a = i32::from(self.space.u16(pc + 8) as i16);
                let b = i32::from(self.space.u16(pc + 0xa) as i16);
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_on(record, a, b);
                }
                pc + 0xc
            }
            _ => {
                log::error!("GAP: effect {} timeline opcode {op} (at {pc:#x}) is not ported", self.magic);
                return None;
            }
        })
    }

    /// The motion sequence's frame (100015e0): true once it is done. Each frame its wait counts down (or, with no
    /// wait, the motion must be past its play: 787840 for the effect motion, the character engine's for the
    /// others); then the next entries: −5 the effect's second motion and the end, −4 a cloth reset, −3 / −2 not
    /// ported, −1 the end, else a motion; then the motion's "then": −7 repeat it while it has no length, −6 / −5
    /// / −3 / −1 MsEffectEndMotion 2 / 3 / 1 / 0, −4 the end with none, −2 wait for the motion, else that many
    /// frames.
    fn step_motions(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        let m = &mut od.motions;
        if m.done {
            return true;
        }
        let Some(api) = h.api.as_deref_mut() else { return m.done };
        let go = if m.wait == 0 {
            m.count = m.count.wrapping_add(1);
            if m.mode != 0 {
                log::error!(
                    "GAP: effect {}: a motion sequence of the character engine (mode {}) is not ported",
                    self.magic,
                    m.mode
                );
                true
            } else {
                api.motion_check(m.slot) != 0
            }
        } else {
            m.wait -= 1;
            m.wait == 0
        };
        if !go {
            return m.done;
        }
        m.at += 1;
        let mut entry = m.list.wrapping_add((m.at as u32).wrapping_mul(8));
        let length;
        loop {
            let code = self.space.u32(entry) as i32;
            match code {
                -5 => {
                    api.second_motion(t.id);
                    length = 1;
                    break;
                }
                -4 => {
                    let handle = if m.target == -1 {
                        t.frame.targets.attacker_handle
                    } else {
                        t.frame.targets.handle(m.target)
                    };
                    api.cloth_reset(handle);
                }
                -3 | -2 => {
                    log::error!("GAP: effect {}: motion sequence code {code} is not ported", self.magic);
                }
                -1 => {
                    length = 1;
                    break;
                }
                motion => {
                    length = if m.mode == 0 { api.effect_motion(m.slot, motion as u32) } else { 1 };
                    break;
                }
            }
            m.at += 1;
            entry = m.list.wrapping_add((m.at as u32).wrapping_mul(8));
        }
        let then = self.space.u32(entry + 4) as i32;
        let how = match then {
            -7 => {
                let mut n = length;
                if n < 1 && (m.mode != 0 || api.effect_motion(m.slot, 0x10) < 1) {
                    n = 1;
                }
                m.at -= 1;
                m.wait = n as i16;
                return m.done;
            }
            -6 => 2,
            -5 => 3,
            -4 => {
                m.done = true;
                return true;
            }
            -3 => 1,
            -2 => {
                m.wait = 0;
                return m.done;
            }
            -1 => 0,
            frames => {
                m.wait = frames as i16;
                return m.done;
            }
        };
        if m.mode == 0 {
            api.end_motion(m.slot, how);
        }
        m.done = true;
        true
    }

    /// A test function of the file (opcode 49).
    fn overdrive_test(&mut self, _t: &mut Toolkit, od: &mut OverdriveState, _h: &mut Host, f: u32) -> bool {
        match od.layout.kind.handler(f) {
            // 100063e0: the technique's limit was not reached.
            Some(Handler::NoLimit) => !od.limit,
            _ => {
                log::error!(
                    "GAP: effect {} test function {f:#x} (timeline opcode 49) is not ported",
                    self.magic
                );
                false
            }
        }
    }

    /// A function of the file its script names.
    fn overdrive_function(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, f: u32) {
        let Some(handler) = od.layout.kind.handler(f) else {
            log::error!(
                "GAP: effect {} driver function {f:#x} (from its timeline) is not ported",
                self.magic
            );
            return;
        };
        match handler {
            Handler::AfterImageOn => {
                if let Some(api) = h.api.as_deref_mut() {
                    od.after_image = api.after_image(t.frame.targets.attacker_handle);
                }
            }
            Handler::AfterImageOff => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.after_image_off(od.after_image);
                }
                od.after_image = u32::MAX;
            }
            Handler::WindowArm => {
                od.counter = 10;
                od.window = 0;
                od.paused = false;
                od.finals.push(Final::WindowDim);
            }
            Handler::WindowWait => self.window_wait(t, od, h),
            Handler::WindowEnd => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_effect_pause(false);
                    od.finals.retain(|&f| f != Final::WindowDim);
                    let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                    od.limit = api.damage_limit(t.id as u8, first) != 0;
                }
            }
            Handler::FinalStrike => self.dragon_fang_final_strike(t, od, h),
            Handler::Rumble => {
                if od.limit
                    && let Some(api) = h.api.as_deref_mut()
                {
                    let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
                    api.vibration(7, 0, table);
                }
            }
            Handler::Strikes => self.dragon_fang_strikes(t, od, h),
            Handler::Approach => self.shooting_star_approach(t, od, h),
            Handler::Leap => self.shooting_star_leap(t, od, h),
            Handler::Strike => self.shooting_star_strike(t, od, h),
            Handler::Return => self.shooting_star_return(t, od, h),
            Handler::Charge => {
                // 10004d90: the vibration stream (entry 1 with the limit, else 2), a sound (entry 3 / 1).
                let Some(api) = h.api.as_deref_mut() else { return };
                let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
                api.vibration(7, if od.limit { 1 } else { 2 }, table);
                let n = if od.limit { 3 } else { 1 };
                let record = super::relocate::oef2_entry(&self.space, self.layout.oef2, 6, n);
                api.sound_on(record, 0x40, 0x100);
            }
            Handler::FinishSound => {
                // 10004e20: a sound (entry 4 with the limit, else 2).
                let Some(api) = h.api.as_deref_mut() else { return };
                let n = if od.limit { 4 } else { 2 };
                let record = super::relocate::oef2_entry(&self.space, self.layout.oef2, 6, n);
                api.sound_on(record, 0x40, 0x100);
            }
            Handler::Flash => self.banishing_blade_flash(t, od, h),
            Handler::Glow => self.banishing_blade_glow(t, od, h),
            Handler::Slash => self.banishing_blade_slash(t, od, h),
            Handler::PartyOut | Handler::PartyIn => {
                // 100063f0 / 10006450: every party member but the attacker steps out of the way (7b7e20) / back
                // (MsEffectChrMotionIn).
                let Some(api) = h.api.as_deref_mut() else { return };
                for s in api.battle_list(9) {
                    if s != t.frame.targets.attacker {
                        if handler == Handler::PartyOut {
                            api.step_out(s);
                        } else {
                            api.step_in(s);
                        }
                    }
                }
            }
            Handler::PartyBack => {
                // 100064b0 (the timeline's callback): once none of them runs its motion script, the timeline
                // goes on.
                let Some(api) = h.api.as_deref_mut() else { return };
                let busy = api
                    .battle_list(9)
                    .into_iter()
                    .any(|s| s != t.frame.targets.attacker && api.motion_running(s));
                if !busy {
                    od.script.state = ScriptState::Running;
                }
            }
            Handler::Gather => self.tornado_gather(t, od, h),
            Handler::TurnToTarget => self.tornado_turn(t, od, h),
            Handler::Whirl => self.tornado_whirl(t, od, h),
            Handler::WhirlCurve => {
                // 10004a80 (every frame): the whirl's x and z along the curve from its start to the centre over
                // its 120 frames.
                if od.whirl_count > 0 {
                    od.whirl_count -= 1;
                }
                let k = od.whirl_count as f32 / 120.0;
                let w = [0.99, 0.9, 0.5];
                if let Some(p) = od.whirl_part.and_then(|i| t.frame.parts.get_mut(i)) {
                    p.offset[0] = curve(k, od.whirl_from[0], od.centre[0], w);
                    p.offset[2] = curve(k, od.whirl_from[2], od.centre[2], w);
                }
            }
            Handler::Lift => self.tornado_lift_start(t, od, h),
            Handler::NoLimit => {
                log::error!("GAP: effect {}: test function {f:#x} called as a function", self.magic);
            }
            Handler::LimitBurst => self.tornado_burst(t, od, h),
            Handler::LimitFlash => {
                // 10006240: white in over 30 (held a frame), then out over 60 after 31.
                for (from, to, delay, frames, hold) in [
                    ([0, 0, 0, 0], [0xff, 0xff, 0xff, 0x80], 0, 0x1e, 1),
                    ([0xff, 0xff, 0xff, 0x80], [0; 4], 0x1f, 0x3c, 0),
                ] {
                    od.fades.push(Fade { from, to, delay, left: frames, frames, hold, blend: 0x48 });
                    let n = od.fades.len() - 1;
                    t.frame.tasks.add(0, Job::Fade(n));
                }
            }
            Handler::LimitEnd => {
                // 10006390: the burst's part freed.
                if let Some(i) = od.burst_part.take() {
                    let mut frame = std::mem::take(&mut t.frame);
                    self.free_sdk_part(&mut frame, h, i);
                    t.frame = frame;
                }
            }
            Handler::Drop => self.tornado_drop_start(t, od, h),
            Handler::SpiralLeap => self.spiral_leap(t, od, h),
            Handler::LeapStep => self.spiral_leap_step(t, od, h),
            Handler::SpiralStrike => self.spiral_strike(t, od, h),
            Handler::Blades => {
                // 10007d50: with the limit four blades (10005740) and the light back from 0.6 (red 0.7) to 1.0
                // over 30 after 110; else three (10006eb0).
                let limit = od.limit;
                self.banishing_blades(t, od, h, limit);
                if od.limit {
                    self.add_light(t, 0.6, 1.0, 0x1e, 0x6e);
                    if let Some(l) = t.lights.last_mut() {
                        l.from[0] = 0.7;
                    }
                }
            }
        }
    }

    /// Shooting Star's approach (10004b80, a callback): the attacker steps 3 along its facing each frame; once
    /// within 30 (on the ground) of the landing the curve starts (+0xb50, 21 frames), its sounds follow it, and the
    /// timeline goes on.
    fn shooting_star_approach(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let slot = t.frame.targets.attacker;
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let step = turned_by(od.facing, [0.0, 0.0, -3.0, 1.0]);
        let p = [at[0] + step[0], at[1] + step[1], at[2] + step[2], 1.0];
        api.set_place(slot, p);
        let (dx, dz) = (p[0] - od.dest[0], p[2] - od.dest[2]);
        log::trace!("battle: Shooting Star's approach at {p:?} toward {:?} (facing {})", od.dest, od.facing);
        if ((dz * dz + dx * dx) as f64).sqrt() < 30.0 {
            od.home = p;
            od.count = 0x15;
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: t.layout.own_sounds,
                ..SoundSeq::default()
            });
            let n = t.frame.sounds.len() - 1;
            t.frame.tasks.add(0, Job::FollowSounds(n));
            od.script.state = ScriptState::Running;
        }
    }

    /// Shooting Star's leap (100050d0, a callback): 21 frames along the curve from +0xb50 to the landing; dust
    /// from frame 15 on; then the timeline goes on.
    fn shooting_star_leap(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if od.count > 0 {
            od.count -= 1;
        }
        let k = od.count as f32 / 21.0;
        let w = [1.0, 1.2, 0.5];
        let p = [
            curve(k, od.home[0], od.dest[0], w),
            curve(k, od.home[1], od.dest[1], w),
            curve(k, od.home[2], od.dest[2], w),
            1.0,
        ];
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(t.frame.targets.attacker, p);
        }
        if od.count < 0xf {
            self.shooting_star_dust(t, od, h);
        }
        if od.count < 1 {
            od.script.state = ScriptState::Running;
        }
    }

    /// Shooting Star's dust (10004d60): two puffs and a ring sprite at the attacker's feet (its ground less 2),
    /// scattered within ±5 by the VU random.
    fn shooting_star_dust(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let ground = api.chr_ground(t.frame.targets.attacker_handle) - 2.0;
        let puff = self.space.u32(self.env.lists[1] + 0x10);
        let ring = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
        let Some(mut pool) = od.sprites.take() else { return };
        let mut dummy = super::Part::default();
        for n in 0..3 {
            let Some(i) = pool.take() else { break };
            let (big, shape) = if n < 2 { (false, puff) } else { (true, ring) };
            let v = self.run_part(h, false, &mut dummy, |r, _| {
                let x = r.vu_sym(5.0) as f32;
                let z = r.vu_sym(5.0) as f32;
                if big {
                    let vx = r.vu_sym(1.0) as f32;
                    let vy = -((r.vu_unit(0.5) as f32) + 1.0);
                    let vz = r.vu_sym(1.0) as f32;
                    let a = r.vu_sym(std::f32::consts::PI) as f32;
                    let sc = ((r.vu_unit(0.2) as f32) + 1.0) * 0.012;
                    [x, z, vx, vy, vz, a, sc]
                } else {
                    let vx = r.vu_sym(0.25) as f32;
                    let vy = -(r.vu_unit(0.25) as f32);
                    let vz = r.vu_sym(0.25) as f32;
                    let a = r.vu_sym(std::f32::consts::PI) as f32;
                    let sc = ((r.vu_sym(0.2) as f32) + 1.0) * 0.4;
                    [x, z, vx, vy, vz, a, sc]
                }
            });
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.frame = -1;
            s.frame_time = 0x200;
            s.animating = true;
            s.position = [at[0] + v[0], ground, at[2] + v[1], 1.0];
            s.velocity = [v[2], v[3], v[4]];
            s.angle = v[5];
            s.spin = 0.0;
            s.acceleration = [0.0, if big { 0.1 } else { 0.01 }, 0.0];
            s.damping = 1.0;
            s.scale = v[6];
            if big {
                s.life = 20;
                s.fade_frames = 20;
            } else {
                s.life = 32;
                s.fade_frames = 16;
                s.faded = -1;
            }
            s.colour_to[3] = 0;
        }
        od.sprites = Some(pool);
    }

    /// Shooting Star's strike (10005640): its part (record 0, scale 0.35) at the landing 10 below the attacker's
    /// height, origin 8 ahead, turned 0.2513 about X and the attacker's facing + π; every hit lands at once
    /// (78d980 with −5); with the limit the first target is thrown (shown, held by the effect, spinning away from
    /// the facing for 65 frames: [`Flight`]); a white fade; the curve back to the attacker's battle place (14
    /// frames); the vibration stream (entry 1 or 2).
    fn shooting_star_strike(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let scale = self.file_f32(t.layout.scale);
        let mut p = self.start_sdk_part(h, 0, scale, 0, None::<Callback>);
        p.offset = od.dest;
        p.offset[1] = od.place[1] - 10.0;
        p.origin[2] = 8.0;
        p.turn[0] = f32::from_bits(0x3e80_adfd);
        p.turn[1] = wrap(od.facing + std::f32::consts::PI);
        t.frame.sounds.push(SoundSeq {
            file: self.layout.oef2,
            events: t.layout.sounds,
            ..SoundSeq::default()
        });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        let Some(api) = h.api.as_deref_mut() else { return };
        api.set_damage_all(t.frame.targets.attacker, -5, 0);
        if od.limit {
            let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
            let handle = t.frame.targets.handle(0);
            api.set_visible(first, 1, 1);
            api.hold_body(first, true);
            let at = api.chr_position(handle);
            let turn = turned(api.chr_facing(handle));
            let mut v = [0.0, -4.0, 0.0, 0.0];
            let push = turned_by(od.facing, [0.0, 0.0, -10.0, 1.0]);
            for i in 0..4 {
                v[i] += push[i];
            }
            v[3] = 1.0;
            od.flight = Flight {
                slot: first,
                place: [at[0], at[1], at[2], 1.0],
                velocity: v,
                acceleration: [v[0] * 0.015, 0.1, v[2] * 0.015, 0.0],
                turn: [0.0, turn, 0.0],
                frames: 0x41,
            };
            api.body_hits(first, 0);
            t.frame.tasks.add(1, Job::Flight);
        }
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0x80, 0x80, 0x80, 0],
            delay: 0,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        let n = od.fades.len() - 1;
        t.frame.tasks.add(0, Job::Fade(n));
        let Some(api) = h.api.as_deref_mut() else { return };
        od.home = api.home_place(t.frame.targets.attacker);
        od.count = 0xe;
        let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 1);
        api.vibration(7, if od.limit { 1 } else { 2 }, table);
    }

    /// Shooting Star's return (10005ad0, a callback): 14 frames along the curve from the landing back to the
    /// battle place; then the timeline goes on.
    fn shooting_star_return(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if od.count > 0 {
            od.count -= 1;
        }
        let k = od.count as f32 / 14.0;
        let w = [1.05, 0.5, 0.1];
        let p = [
            curve(k, od.dest[0], od.home[0], w),
            curve(k, od.dest[1], od.home[1], w),
            curve(k, od.dest[2], od.home[2], w),
            1.0,
        ];
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(t.frame.targets.attacker, p);
        }
        if od.count < 1 {
            od.script.state = ScriptState::Running;
        }
    }

    /// The thrown target's flight (100053e0, kind 1): its X turn + 0.0314 and Y turn + 0.0628 a frame (wrapped),
    /// the velocity takes the acceleration and the place the velocity; at 10 frames left its shade fades
    /// (MsWeaponRead 0, 10); at the end it is hidden (MsSetChrVisibleAppear 0) and the task goes.
    pub(super) fn flight_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let f = &mut od.flight;
        f.turn[0] = wrap(f.turn[0] + 0.031_415_93);
        f.turn[1] = wrap(f.turn[1] + 0.062_831_86);
        for i in 0..3 {
            f.velocity[i] += f.acceleration[i];
            f.place[i] += f.velocity[i];
        }
        log::trace!(
            "battle: the thrown target's matrix (scale, turns, place {:?}) is the effect's own",
            f.place
        );
        f.frames -= 1;
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        if f.frames == 10 {
            api.shade(f.slot, 0, 10);
        }
        if f.frames < 1 {
            api.set_visible(f.slot, 1, 0);
            return TaskEnd::Free;
        }
        TaskEnd::Keep
    }

    /// The sprite pool's task (kind 0): unless paused, every sprite's frame.
    pub(super) fn sprites_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        if h.api.as_deref().is_some_and(|a| a.effect_pause()) {
            return TaskEnd::Keep;
        }
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
        self.update_sprite_pool(&mut pool, h);
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = Some(pool);
        }
        TaskEnd::Keep
    }

    /// A sound sequence that follows the attacker (100035f0, kind 0): its place each frame, its step; when it has
    /// ended the task goes.
    pub(super) fn follow_sounds(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
        let mut seq = std::mem::take(&mut t.frame.sounds[n]);
        seq.place = [at[0], at[1], at[2], 1.0];
        self.step_sounds(&mut seq, h);
        let done = seq.flags & 0x4000 != 0;
        t.frame.sounds[n] = seq;
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// Dragon Fang's window (10004000, the timeline's callback): ten frames on, the technique's window opens;
    /// once its result is in (MsEffectLimitSync), ten frames more, then 8ab570(−1) and the timeline goes on.
    fn window_wait(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        match od.window {
            0 => {
                od.counter -= 1;
                if od.counter < 1 {
                    api.open_limit_window(t.id);
                    od.window = 1;
                }
            }
            1 => {
                if api.limit_sync(t.id as u8) >= 0 {
                    od.counter = 0;
                    od.window = 2;
                }
            }
            2 => {
                od.counter += 1;
                if od.counter > 9 {
                    od.window = 3;
                    api.set_menu_dim(-1);
                    od.script.state = ScriptState::Running;
                }
            }
            _ => {}
        }
    }

    /// The frame-final callbacks (after the draw).
    pub(super) fn overdrive_finals(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(mut od) = t.overdrive.take() else { return };
        for f in od.finals.clone() {
            match f {
                // 10003ef0: the effect pause on (once), the blur effect, the screen dimmed by (10 − count) · 64 / 10
                // (× 1/128 alpha) and 8ab570 at (10 − count) · 128 / 10.
                Final::WindowDim => {
                    let Some(api) = h.api.as_deref_mut() else { continue };
                    if !od.paused {
                        api.set_effect_pause(true);
                        od.paused = true;
                    }
                    api.blur_effect(1);
                    let alpha = ((10 - od.counter) << 6) / 10;
                    api.screen_fade([0.0, 0.0, 0.0, alpha as f32 * self.file_f32(od.layout.dim_scale)], 0x44);
                    api.set_menu_dim(((10 - od.counter) << 7) / 10);
                }
            }
        }
        t.overdrive = Some(od);
    }

    /// Dragon Fang's last strike (10004950): part 4 (scale 0.05) at the attacker's place lowered by 0.5, turned
    /// to its facing, its origin (−1.7, 0, −10), with its sounds; a white fade ramp; then the attacker's next
    /// motions (the limit's list or the other) and, with the limit, a light ramp 1.0 → 0.5 (red 0.6) over 20 after
    /// 8.
    fn dragon_fang_final_strike(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let scale = self.file_f32(0x1000_72a4);
        let mut p = self.start_sdk_part(h, 4, scale, 0, None::<Callback>);
        p.delay = 8;
        p.offset = od.place;
        p.offset[1] -= self.file_f32(0x1000_72b0);
        p.turn[1] = od.facing;
        p.origin[0] = f32::from_bits(0xbfd9_999a);
        p.origin[2] = -10.0;
        t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events: 0x1000_873c, ..SoundSeq::default() });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.fades.push(Fade {
            from: [0x80, 0x80, 0x80, 0x80],
            to: [0x80, 0x80, 0x80, 0x00],
            delay: 8,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        let n = od.fades.len() - 1;
        t.frame.tasks.add(0, Job::Fade(n));
        let list = if od.limit { 0x1000_8198 } else { 0x1000_8130 };
        let handle = t.frame.targets.attacker_handle;
        od.motions = MotionSeq {
            list,
            target: -1,
            slot: t.frame.targets.attacker,
            handle,
            at: -1,
            done: false,
            wait: 1,
            count: 0,
            mode: 0,
        };
        if od.limit {
            let (from, to) = (self.file_f32(0x1000_72b4), self.file_f32(0x1000_72b0));
            self.add_light(t, from, to, 0x14, 8);
            if let Some(l) = t.lights.last_mut() {
                l.to[0] = f32::from_bits(0x3f19_999a);
            }
        }
    }

    /// Dragon Fang's strikes (10004380): the hits spread over the targets (10001360), then per target in that
    /// order a part (record 3 / 2 for a character on the ground, 1 / 0 for one up, by whether the limit was
    /// reached; scale 0.09) at its option point 0x10 (on the ground: its ground less 0.5), turned to the
    /// attacker's facing, landing that target's hits on its first frame; its sounds; a shake ramp; the next
    /// target 8 + rand() % 3 frames later. With the limit a light ramp (0.6, 0.5, 0.5) → 1.0 over 30 after 60.
    fn dragon_fang_strikes(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let mut order = self.spread_hits(t, h);
        if order.len() < t.frame.targets.slots.len() {
            log::error!(
                "battle effect {}: fewer hits than targets (the original reads past its spread)",
                self.magic
            );
            order.resize(t.frame.targets.slots.len(), 0);
        }
        let scale = self.file_f32(0x1000_72a8);
        let events = if od.limit { 0x1000_8180 } else { 0x1000_8724 };
        let mut delay = 0i32;
        for &i in order.iter().take(t.frame.targets.slots.len()) {
            let i = i32::from(i);
            let slot = t.frame.targets.slots.get(i as usize).copied().unwrap_or(t.frame.targets.attacker);
            let handle = t.frame.targets.handle(i);
            let Some(api) = h.api.as_deref_mut() else { return };
            let grounded = !super::battle_magic::listed(self, 0x1000_8020, api.chr_id(slot))
                && api.height_mode(slot) == 0;
            let index = match (grounded, od.limit) {
                (true, false) => 3,
                (true, true) => 2,
                (false, false) => 1,
                (false, true) => 0,
            };
            let at = api.chr_position(handle);
            let point = api.chr_point(handle, 0x10);
            let ground = api.chr_ground(handle);
            let mut p = self.start_sdk_part(h, index, scale, 0, Some(Callback::TargetHits));
            p.delay = delay;
            p.offset[..3].copy_from_slice(&at);
            p.offset = point;
            if grounded {
                p.offset[1] = ground - 0.5;
            }
            p.offset[3] = 1.0;
            p.turn[1] = od.facing;
            p.value = u32::from(slot);
            t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() });
            p.sounds = Some(t.frame.sounds.len() - 1);
            t.frame.parts.push(p);
            let n = t.frame.parts.len() - 1;
            t.frame.list_part(n);
            let shake = if od.limit {
                Shake {
                    x: [1.0, 0.5, 0.0],
                    y: [4.0, 2.0, 0.0],
                    step: f32::from_bits(0x3d08_8889),
                    frames: 0x1e,
                    ..Shake::default()
                }
            } else {
                Shake {
                    x: [0.5, 0.25, 0.0],
                    y: [2.0, 1.0, 0.0],
                    step: 0.05,
                    frames: 0x14,
                    ..Shake::default()
                }
            };
            od.shakes.push(Shake { delay, flags: 3, ..shake });
            let s = od.shakes.len() - 1;
            t.frame.tasks.add(1, Job::Shake(s));
            delay += 8 + h.crt.rand() % 3;
        }
        if od.limit {
            self.add_light(t, 0.5, 1.0, 0x1e, 0x3c);
            if let Some(l) = t.lights.last_mut() {
                l.from[0] = f32::from_bits(0x3f19_999a);
            }
        }
    }

    /// 10001360: the attacker's hits spread over its targets — with one target all on it; else each in turn
    /// drawn (the master generator, 7989a0) among the hits not yet placed, weighted by how many each target
    /// takes.
    fn spread_hits(&mut self, t: &mut Toolkit, h: &mut Host) -> Vec<u8> {
        let f = &t.frame.targets;
        let total = f.total_hits.max(0) as usize;
        let n = f.slots.len();
        if n < 2 {
            return vec![0; total];
        }
        let mut left: Vec<i32> = f.hits.iter().map(|x| x[0]).collect();
        let mut out = Vec::with_capacity(total);
        let Some(api) = h.api.as_deref_mut() else { return vec![0; total] };
        for _ in 0..total {
            let mut pool = Vec::new();
            for (i, &c) in left.iter().enumerate() {
                for _ in 0..c.max(0) {
                    pool.push(i as u8);
                }
            }
            let r = api.effect_random() as i32;
            if pool.is_empty() {
                break;
            }
            let pick = pool[(r % pool.len() as i32) as usize];
            out.push(pick);
            left[usize::from(pick)] -= 1;
        }
        out
    }

    /// A shake ramp's frame (10002b90): after its delay, `t` steps on and the offsets follow the curves (scaled by
    /// the VU random for flags 1 / 2); at the end they are 0 and the ramp goes (unless flag 4). The larger
    /// offsets of the frame's ramps go to the screen.
    pub(super) fn shake_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let s = &mut od.shakes[n];
        if s.delay > 0 {
            s.delay -= 1;
            return TaskEnd::Keep;
        }
        if s.frames > 0 {
            s.frames -= 1;
        }
        let (mut x, mut y, mut end) = (0.0f32, 0.0f32, TaskEnd::Keep);
        if s.frames < 1 {
            if s.flags & 4 == 0 {
                s.flags |= 0x8000;
                end = TaskEnd::Free;
            }
        } else {
            let k = s.step + s.t;
            s.t = k;
            let r = 1.0 - k;
            x = r * k * 2.0 * s.x[1] + r * r * s.x[0] + k * k * s.x[2];
            y = r * k * 2.0 * s.y[1] + r * r * s.y[0] + k * k * s.y[2];
            let (fx, fy) = (s.flags & 1 != 0, s.flags & 2 != 0);
            let mut dummy = super::Part::default();
            if fx {
                x = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(x)) as f32;
            }
            if fy {
                y = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(y)) as f32;
            }
        }
        let s = &t.overdrive.as_ref().unwrap().shakes[n];
        if s.frames & 1 != 0 {
            x = -x;
            y = -y;
        }
        let (cx, cy) = (f32::from_bits(t.shake[0]), f32::from_bits(t.shake[1]));
        if cx.abs() < x.abs() {
            t.shake[0] = x.to_bits();
        }
        if cy.abs() < y.abs() {
            t.shake[1] = y.to_bits();
        }
        end
    }

    /// A screen fade ramp's frame (10002a10): after its delay, its frames count down (then its hold), the fade
    /// at the ramp's point; at the end the ramp goes.
    pub(super) fn fade_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let f = &mut od.fades[n];
        if f.delay > 0 {
            f.delay -= 1;
            return TaskEnd::Keep;
        }
        if f.left == 0 {
            if f.hold == 0 {
                return TaskEnd::Free;
            }
            f.hold -= 1;
        } else {
            f.left -= 1;
        }
        let k = |i: usize| -> i32 {
            (((f.frames - f.left) * i32::from(f.to[i]) + i32::from(f.from[i]) * f.left) / f.frames) & 0xff
        };
        let rgba = [k(0) as f32 / 255.0, k(1) as f32 / 255.0, k(2) as f32 / 255.0, k(3) as f32 * 0.007_812_5];
        let blend = match f.blend {
            0x41 => 0x100,
            0x42 => 0x10,
            0x46 => 0x20,
            0x48 => 2,
            0x88 => 0x200,
            _ => 0,
        };
        if let Some(api) = h.api.as_deref_mut() {
            api.screen_fade(rgba, blend);
        }
        TaskEnd::Keep
    }

    /// Banishing Blade's flash (10004e60, with the limit only): part 6 (scale 0.2) at the attacker's place 14.8
    /// up, its origin (0.5, 0, −4.8), turned −0.4713 about X and the facing + 0.3456 about Y, with its sounds.
    fn banishing_blade_flash(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if !od.limit {
            return;
        }
        let scale = self.file_f32(0x1000_a318);
        let mut p = self.start_sdk_part(h, 6, scale, 0, None::<Callback>);
        p.offset = od.place;
        p.offset[1] -= self.file_f32(0x1000_a36c);
        p.origin[0] = 0.5;
        p.origin[2] = f32::from_bits(0xc099_999a);
        p.turn[0] = f32::from_bits(0xbef1_463b);
        p.turn[1] = wrap(od.facing + self.file_f32(0x1000_a324));
        t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events: 0x1000_b844, ..SoundSeq::default() });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
    }

    /// Banishing Blade's glow (10005170): with the limit the light from 1.0 to 0.7 over 40 and part 8, else
    /// part 7 (scale 0.02) on the weapon (placed by its matrix, mode 2), turned to the facing; at its frame 155
    /// its colour fades out over 30.
    fn banishing_blade_glow(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let index = if od.limit {
            self.add_light(t, 1.0, 0.7, 0x28, 0);
            8
        } else {
            7
        };
        let scale = self.file_f32(0x1000_a30c);
        let mut p = self.start_sdk_part(h, index, scale, 0x9b, Some(Callback::GlowFadeStart));
        p.turn[1] = od.facing;
        p.each_frame = Some(Callback::WeaponFollow);
        p.mode = 2;
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
    }

    /// Banishing Blade's slash (10005200): part 9 (scale 0.08) at the attacker's place 0.5 up, its origin 20
    /// ahead, turned to the facing − π/10; a red fade (0x80, 0x40, 0x40) from alpha 0x80 to 0 over 20; with the
    /// limit the light from 0.7 to 0.6 (red 0.7) over 40.
    fn banishing_blade_slash(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let scale = self.file_f32(0x1000_a314);
        let mut p = self.start_sdk_part(h, 9, scale, 0, None::<Callback>);
        p.offset = od.place;
        p.offset[1] -= 0.5;
        p.origin[2] = -20.0;
        p.turn[1] = wrap(od.facing - self.file_f32(0x1000_a320));
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.fades.push(Fade {
            from: [0x80, 0x40, 0x40, 0x80],
            to: [0x80, 0x40, 0x40, 0x00],
            delay: 0,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        let n = od.fades.len() - 1;
        t.frame.tasks.add(0, Job::Fade(n));
        if od.limit {
            self.add_light(t, 0.7, 0.6, 0x28, 0);
            if let Some(l) = t.lights.last_mut() {
                l.to[0] = 0.7;
            }
        }
    }

    /// Banishing Blade's blades (10005740 with the limit: four, 5 frames apart; 10006eb0 without: three, 6
    /// apart). Each starts beside the attacker (its start turned by the facing − π/10, 1 down) and flies a path
    /// of seven points to the first target's point 0x10 (3 up, its end across by the turned offset): the start,
    /// the start at the attacker's height less 18, the quarter, half and three-quarter points from there to the
    /// end (the first two bent across and raised), the end three times. Its trail task (kind 0) flies it.
    fn banishing_blades(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, limit: bool) {
        let plan = |record, scale, start, across, bend, rise, mode, hits| BladePlan {
            record,
            scale,
            start,
            across,
            bend,
            rise,
            mode,
            hits,
        };
        let (plans, apart) = if limit {
            (
                vec![
                    plan(1, 0x1000_a308, (0.0, -20.0), 3.0, 10.0, (30.0, 10.0), 0, true),
                    plan(2, 0x1000_a308, (0.0, -20.0), -3.0, -10.0, (30.0, 10.0), 1, false),
                    plan(0, 0x1000_a300, (2.0, -18.0), 3.0, 20.0, (10.0, 5.0), 2, false),
                    plan(0, 0x1000_a300, (-2.0, -18.0), -3.0, -20.0, (10.0, 5.0), 2, false),
                ],
                5,
            )
        } else {
            (
                vec![
                    plan(0, 0x1000_a300, (0.0, -20.0), 0.0, 0.0, (30.0, 10.0), 2, true),
                    plan(0, 0x1000_a300, (2.0, -18.0), 3.0, 20.0, (10.0, 5.0), 2, false),
                    plan(0, 0x1000_a300, (-2.0, -18.0), -3.0, -20.0, (10.0, 5.0), 2, false),
                ],
                6,
            )
        };
        let f = wrap(od.facing - self.file_f32(0x1000_a320));
        let handle = t.frame.targets.handle(0);
        let Some(point) = h.api.as_deref().map(|a| a.chr_point(handle, 0x10)) else { return };
        for (n, b) in plans.iter().enumerate() {
            let scale = self.file_f32(b.scale);
            let mut p = self.start_sdk_part(h, b.record, scale, 0, None::<Callback>);
            p.turn[1] = od.facing;
            let o = turned_by(f, [b.start.0, 0.0, b.start.1, 1.0]);
            let start = [od.place[0] + o[0], od.place[1] + o[1] + 1.0, od.place[2] + o[2], 1.0];
            p.offset = start;
            let low = [start[0], od.place[1] - 18.0, start[2], 1.0];
            let o = turned_by(f, [b.across, 0.0, 0.0, 1.0]);
            let end = [point[0] + o[0], point[1] - 3.0 + o[1], point[2] + o[2], 1.0];
            let d = turned_by(f, [b.bend, 0.0, 0.0, 1.0]);
            let along = |k: f32| -> [f32; 4] {
                std::array::from_fn(|i| if i == 3 { end[3] } else { (end[i] - low[i]) * k + low[i] })
            };
            let mut q1 = along(0.25);
            q1[1] -= b.rise.0;
            q1[0] += d[0];
            q1[2] += d[2];
            let mut q2 = along(0.5);
            q2[1] -= b.rise.1;
            q2[0] += d[0];
            q2[2] += d[2];
            let q3 = along(0.75);
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            if b.mode == 2 {
                log::error!(
                    "GAP: effect {}: a blade's trail shape (its 32 points, InitVFXRenderDataShp) is not drawn",
                    self.magic
                );
            }
            od.blades.push(Blade {
                part: k,
                points: [start, low, q1, q2, q3, end, end, end],
                delay: apart * n as i32,
                count: 50,
                mode: b.mode,
                hits: b.hits,
                trail: if b.mode == 2 { 64 } else { 0 },
            });
            let i = od.blades.len() - 1;
            t.frame.tasks.add(0, Job::BladeTrail(i));
        }
    }

    /// A blade's frame (10005380, kind 0): after its delay its frames left count down and it flies along its
    /// path at the eased point t = 8·r³k + 6·r⁴ + 6·k²r² + 16·k³r (k the frames left over 50, r = 1 − k; 0 at
    /// the start, 6 at the end). At the end it is freed and its strike starts in its place (record 4 / 5 / 3 by
    /// its ending, scale 0.05, turned as it was; the hitting blade's lands every hit on its first frame). A
    /// trailing blade's task then shortens its trail two a frame until it is gone; the others' goes at once.
    pub(super) fn blade_trail(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let b = &mut od.blades[n];
        if b.delay > 0 {
            b.delay -= 1;
            return TaskEnd::Keep;
        }
        if b.count > 0 {
            b.count -= 1;
        }
        let b = *b;
        if b.count < 0 {
            if b.trail > 1 {
                if let Some(od) = t.overdrive.as_mut() {
                    od.blades[n].trail -= 2;
                }
                return TaskEnd::Keep;
            }
            return TaskEnd::Free;
        }
        let k = b.count as f32 / 50.0;
        let r = 1.0 - k;
        let (rr, kk) = (r * r, k * k);
        let at = r * k * rr * 4.0 * 2.0
            + rr * rr * 6.0
            + kk * rr * 4.0 * 1.5
            + kk * r * k * 4.0 * 4.0
            + kk * kk * 0.0;
        let pos: [f32; 3] = std::array::from_fn(|c| path_point(&b.points, c, 7, at));
        let part = &mut t.frame.parts[b.part];
        if b.mode == 2 {
            let dx = part.offset[0] - pos[0];
            let dy = part.offset[1] - pos[1];
            let dz = part.offset[2] - pos[2];
            if ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32 > 0.0 {
                log::error!(
                    "GAP: effect {}: a blade's turn along its path (10003910) is not computed",
                    self.magic
                );
            }
        }
        part.offset[..3].copy_from_slice(&pos);
        if b.count != 0 {
            return TaskEnd::Keep;
        }
        let turn = part.turn[1];
        let w = part.offset[3];
        let mut frame = std::mem::take(&mut t.frame);
        self.free_sdk_part(&mut frame, h, b.part);
        t.frame = frame;
        let record = match b.mode {
            0 => 4,
            1 => 5,
            _ => 3,
        };
        let scale = self.file_f32(0x1000_a310);
        let mut p = self.start_sdk_part(h, record, scale, 0, b.hits.then_some(Callback::AllHits));
        p.turn[1] = turn;
        p.offset = [pos[0], pos[1], pos[2], w];
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        if b.mode == 2 {
            if let Some(od) = t.overdrive.as_mut() {
                od.blades[n].count = -1;
            }
            return TaskEnd::Keep;
        }
        TaskEnd::Free
    }

    /// An overdrive part's callback: the Tornado's own (they read the facing toward the centre, `aim`), else the
    /// toolkit's.
    pub(super) fn overdrive_callback(
        &mut self,
        f: &mut super::sdk::Frame<Job, Callback>,
        h: &mut Host,
        i: usize,
        c: Callback,
        aim: f32,
    ) {
        match c {
            // 10004660: for its first 192 frames on the attacker's element 1 (x and z), then 1.5 a frame away
            // along the facing.
            Callback::TornadoFollow => {
                let p = &mut f.parts[i];
                if p.frames < 0xc0 {
                    let handle = f.targets.attacker_handle;
                    if let Some(at) = h.api.as_deref().and_then(|a| a.element_place(handle, 1)) {
                        p.offset[0] = at[0];
                        p.offset[2] = at[2];
                    }
                } else {
                    let d = turned_by(aim, [0.0, 0.0, -1.5, 1.0]);
                    for (o, v) in p.offset.iter_mut().zip(d).take(3) {
                        *o += v;
                    }
                    p.offset[3] = 1.0;
                }
            }
            // 10005800: at its target's point 0x10.
            Callback::FollowTarget => {
                let handle = f.targets.handle(f.parts[i].value as i32);
                if let Some(api) = h.api.as_deref() {
                    let mut at = api.chr_point(handle, 0x10);
                    at[3] = 1.0;
                    f.parts[i].offset = at;
                }
            }
            // 10005870: the part's target's hits land; the vibration stream (entry 3).
            Callback::TargetHitsRumble => {
                let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(f.targets.attacker, f.parts[i].value as i32, 0);
                    api.vibration(7, 3, table);
                }
            }
            _ => self.toolkit_callback(f, h, i, c),
        }
    }

    /// Tornado's gathering (10004790): part 0 (scale 0.04) at the attacker's place 0.5 up, turned toward the
    /// centre, gathering on the weapon; the light from 1.0 to 0.5 over 40.
    fn tornado_gather(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let scale = self.file_f32(0x1000_82c4);
        let mut p = self.start_sdk_part(h, 0, scale, 0, None::<Callback>);
        p.offset = od.place;
        p.offset[1] -= 0.5;
        p.turn[1] = od.aim;
        p.each_frame = Some(Callback::TornadoFollow);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.whirl_part = Some(k);
        self.add_light(t, 1.0, 0.5, 0x28, 0);
    }

    /// Tornado's turn toward the centre (10004560, every frame): over 16 frames from the attacker's facing to
    /// the one toward the centre, the short way round.
    fn tornado_turn(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use std::f32::consts::PI;
        if od.turn_count > 0 {
            od.turn_count -= 1;
        }
        let a = od.facing;
        let mut b = od.aim;
        if 0.0 > a {
            if b > 0.0 && b - a > PI {
                b = -PI - (PI - b);
            }
        } else if 0.0 > b && a - b > PI {
            b = b + PI + PI;
        }
        let k = od.turn_count as f32 * 0.0625;
        let v = wrap((1.0 - k) * b + a * k);
        let out = wrap(4.712_389 - v);
        if let Some(api) = h.api.as_deref_mut() {
            api.set_chr_facing(t.frame.targets.attacker_handle, out);
        }
    }

    /// Tornado's whirl (10004830): its part 130 beyond the centre along the facing (the curve's start), no longer
    /// on the weapon, 120 frames to the centre; the attacker 105 beyond.
    fn tornado_whirl(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let d = turned_by(od.aim, [0.0, 0.0, 130.0, 1.0]);
        let at = [od.centre[0] + d[0], od.centre[1] + d[1], od.centre[2] + d[2], 1.0];
        if let Some(p) = od.whirl_part.and_then(|i| t.frame.parts.get_mut(i)) {
            p.offset = at;
            p.each_frame = None;
        }
        od.whirl_from = at;
        od.whirl_count = 0x78;
        let d = turned_by(od.aim, [0.0, 0.0, 105.0, 1.0]);
        let p = [od.centre[0] + d[0], od.centre[1] + d[1], od.centre[2] + d[2], 1.0];
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(t.frame.targets.attacker, p);
        }
    }

    /// Tornado's lift (10005020): every target rises from its place (its height above the ground + 300, a little
    /// random, over 499: the rate) around the centre from its distance to 80 over 500 frames, turning faster; the
    /// ones not fixed in place are held by the effect, their body hits and footsteps off. The spin's task (kind 1).
    fn tornado_lift_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.lifts.clear();
        for (i, &slot) in t.frame.targets.slots.clone().iter().enumerate() {
            let handle = t.frame.targets.handle(i as i32);
            let Some(api) = h.api.as_deref() else { return };
            let at = api.chr_position(handle);
            let ground = api.chr_ground(handle);
            let facing = api.chr_facing(handle);
            let mut dummy = super::Part::default();
            let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(5.0)) as f32;
            let rate = (at[1] - ground + r + 300.0) / 499.0;
            let (dx, dz) = (at[0] - od.centre[0], at[2] - od.centre[2]);
            let dist = ((0.0f32 + dx * dx + dz * dz) as f64).sqrt() as f32;
            let around = turned(((at[2] - od.centre[2]) as f64).atan2((at[0] - od.centre[0]) as f64) as f32);
            od.lifts.push(Lift {
                slot,
                place: [0.0, at[1], 0.0, 0.0],
                velocity: rate * -2.0,
                acceleration: (rate * 2.0) / 499.0,
                turn: [0.0, turned(facing), 0.0],
                scale: [1.0; 3],
                around,
                spin: 0.0,
                spin_step: f32::from_bits(0xbbcd_e32f),
                radius: (dist, 80.0),
                count: 500,
                delay: 0,
                at: [0.0; 4],
            });
            let Some(api) = h.api.as_deref_mut() else { return };
            if !api.fixed_body(slot) {
                api.hold_body(slot, true);
                api.body_hits(slot, 0);
                api.set_footsteps(slot, 0);
            }
        }
        od.lifting = true;
        t.frame.tasks.add(1, Job::Lift);
    }

    /// The lifted targets' spin (10004c50, kind 1, not while paused): each, past its delay, rises (while frames
    /// are left: the radius eases to its end, the spin quickens) and tumbles (its X turn on by 0.0157 and a VU
    /// random up to it, its Y turn back by 0.0942 and one up to ±0.0157); its matrix at its place around the
    /// centre.
    pub(super) fn tornado_lift(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        if !t.overdrive.as_ref().is_some_and(|od| od.lifting) {
            return TaskEnd::Free;
        }
        if h.api.as_deref().is_some_and(|a| a.effect_pause()) {
            return TaskEnd::Keep;
        }
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        for n in 0..od.lifts.len() {
            let l = &mut od.lifts[n];
            if l.delay >= 1 {
                l.delay -= 1;
                continue;
            }
            let radius = if l.count < 1 {
                l.radius.1
            } else {
                let k = l.count as f32 / 500.0;
                let r = (1.0 - k) * l.radius.1 + l.radius.0 * k;
                let v = l.velocity;
                l.velocity = l.acceleration + v;
                l.place[1] += l.acceleration + v;
                l.count -= 1;
                l.spin += l.spin_step;
                if l.spin < -0.125_663_71 {
                    l.spin = -0.125_663_71;
                }
                l.around = wrap(l.around + l.spin);
                r
            };
            let mut dummy = super::Part::default();
            let a = self.run_part(h, false, &mut dummy, |r, _| r.vu_unit(0.015_707_96)) as f32;
            let b = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.015_707_96)) as f32;
            let l = &mut od.lifts[n];
            l.turn[0] = wrap(l.turn[0] + a + 0.015_707_964);
            l.turn[1] = wrap(-(b + 0.094_247_78) + l.turn[1]);
            let d = turned_by(l.around, [0.0, 0.0, -radius, 0.0]);
            l.at = [od.centre[0] + d[0], l.place[1], od.centre[2] + d[2], od.centre[3]];
            log::trace!("battle: slot {:#x} lifted at {:?} (the effect's own matrix)", l.slot, l.at);
        }
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// Tornado's burst with the limit (10006070): the whirl's part freed; parts 1 and 3 (scale 0.04) at the
    /// centre 0.5 up, turned toward it, the second landing every hit on its first frame; a white fade from 0x80
    /// over 30.
    fn tornado_burst(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if let Some(i) = od.whirl_part.take() {
            let mut frame = std::mem::take(&mut t.frame);
            self.free_sdk_part(&mut frame, h, i);
            t.frame = frame;
        }
        let scale = self.file_f32(0x1000_82c4);
        for (record, hits) in [(1, None), (3, Some(Callback::AllHits))] {
            let mut p = self.start_sdk_part(h, record, scale, 0, hits);
            p.offset = od.centre;
            p.offset[1] -= 0.5;
            p.turn[1] = od.aim;
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            if record == 3 {
                od.burst_part = Some(k);
            }
        }
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0xff, 0xff, 0xff, 0],
            delay: 0,
            left: 0x1e,
            frames: 0x1e,
            hold: 0,
            blend: 0x48,
        });
        let n = od.fades.len() - 1;
        t.frame.tasks.add(0, Job::Fade(n));
    }

    /// Tornado's drop (100058d0): the spin's task goes; each target falls from 200 above where it was lifted to
    /// its ground over 30 frames, 20 + rand() % 11 frames on, tumbling. Those not fixed in place land with part 2
    /// (scale 0.3, 28 frames after that) landing their hits with a rumble and its sounds, with the limit part 4
    /// on them 20 frames on, and a shake; their body hits back on (−1). The fixed ones' hits land with part 4 at
    /// their point 0x10 (frame 20; scale 0.3 with the limit, else 0). The drop's task (kind 1); the light from
    /// 0.5 to 1.0 over 20 after 30.
    fn tornado_drop_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.lifting = false;
        let scale = self.file_f32(0x1000_82d0);
        for i in 0..od.lifts.len() {
            let handle = t.frame.targets.handle(i as i32);
            let Some(api) = h.api.as_deref() else { return };
            let at = api.chr_position(handle);
            let ground = api.chr_ground(handle);
            let point = api.chr_point(handle, 0x10);
            let slot = od.lifts[i].slot;
            let mut dummy = super::Part::default();
            let tx = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(std::f32::consts::PI)) as f32;
            let ty = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(std::f32::consts::PI)) as f32;
            let r = h.crt.rand() % 0xb;
            let l = &mut od.lifts[i];
            l.place = [at[0], l.place[1] - 200.0, at[2], l.place[3]];
            l.turn = [tx, ty, 0.0];
            l.scale = [1.0; 3];
            l.at = [l.place[0], l.place[1], l.place[2], l.at[3]];
            l.radius = (0.0, 0.0);
            l.velocity = -((l.place[1] - ground) / 30.0);
            l.acceleration = 0.0;
            l.count = 30;
            l.delay = r + 0x14;
            let fixed = h.api.as_deref().is_some_and(|a| a.fixed_body(slot));
            if !fixed {
                let mut p = self.start_sdk_part(h, 2, scale, 0, Some(Callback::TargetHitsRumble));
                p.delay = r + 0x30;
                p.offset = [at[0], ground - 1.0, at[2], 1.0];
                p.turn[1] = od.aim;
                p.value = u32::from(slot);
                t.frame.sounds.push(SoundSeq {
                    file: self.layout.oef2,
                    events: 0x1000_9140,
                    ..SoundSeq::default()
                });
                p.sounds = Some(t.frame.sounds.len() - 1);
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
                if od.limit {
                    let mut p = self.start_sdk_part(h, 4, scale, 0, None::<Callback>);
                    p.delay = 0x14;
                    p.turn[1] = od.aim;
                    p.each_frame = Some(Callback::FollowTarget);
                    p.value = i as u32;
                    t.frame.parts.push(p);
                    let k = t.frame.parts.len() - 1;
                    t.frame.list_part(k);
                }
                od.shakes.push(Shake {
                    x: [2.0, 1.0, 0.0],
                    y: [2.0, 1.0, 0.0],
                    t: 0.0,
                    step: f32::from_bits(0x3d88_8889),
                    delay: r + 0x32,
                    frames: 0xf,
                    flags: 3,
                });
                let n = od.shakes.len() - 1;
                t.frame.tasks.add(1, Job::Shake(n));
                if let Some(api) = h.api.as_deref_mut() {
                    api.body_hits(slot, 0xff);
                }
            } else {
                let s = if od.limit { scale } else { 0.0 };
                let mut p = self.start_sdk_part(h, 4, s, 0x14, Some(Callback::TargetHitsRumble));
                p.offset = [point[0], point[1], point[2], 1.0];
                p.turn[1] = od.aim;
                p.value = u32::from(slot);
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
        }
        t.frame.tasks.add(1, Job::Drop);
        self.add_light(t, 0.5, 1.0, 0x14, 0x1e);
    }

    /// The drop's frame (10005480, kind 1): each target past its delay falls while frames are left, tumbling
    /// (its X turn on by π/10, its Y turn back by π/10); on the last frame the effect lets its body go and its
    /// footsteps come back.
    pub(super) fn tornado_drop(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        let tenth = std::f32::consts::PI / 10.0;
        for l in &mut od.lifts {
            if l.delay >= 1 {
                l.delay -= 1;
                continue;
            }
            if l.count < 1 {
                continue;
            }
            let v = l.velocity;
            l.velocity = l.acceleration + v;
            l.place[1] = l.place[1] + l.acceleration + v;
            l.count -= 1;
            l.spin += l.spin_step;
            if l.spin < -0.125_663_71 {
                l.spin = -0.125_663_71;
            }
            l.around = wrap(l.spin + l.around);
            if l.count == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                api.hold_body(l.slot, false);
                api.set_footsteps(l.slot, 1);
            }
            l.turn[0] = wrap(l.turn[0] + tenth);
            l.turn[1] = wrap(l.turn[1] - tenth);
            l.at = [l.place[0], l.place[1], l.place[2], l.at[3]];
            log::trace!("battle: slot {:#x} falls at {:?} (the effect's own matrix)", l.slot, l.at);
        }
        TaskEnd::Keep
    }

    /// Spiral Cut's leap (10001750): it lands at the first target's place on its ground, short of it by the
    /// target's reach + 10 along the attacker's facing, over 50 frames; four parts (record 2, scale (1 + VU ±0.2)
    /// × 0.075, 28, 30, 32 and 34 frames on) placed once on the attacker's element 3 (mode 2); the attacker's
    /// gravity off (kept); the arc 0 within 100 of the landing, 30 from 200, between them in proportion; the light
    /// from 1.0 to 0.5 over 20.
    fn spiral_leap(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let handle = t.frame.targets.handle(0);
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let ground = api.chr_ground(handle);
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let away = api.reach(first) + 10.0;
        let d = turned_by(facing, [0.0, 0.0, away, 1.0]);
        od.dest = [at[0] + d[0], ground + d[1], at[2] + d[2], 1.0];
        od.count = 0x32;
        for n in 0..4 {
            let mut dummy = super::Part::default();
            let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.2)) as f32;
            let scale = (r + 1.0) * self.file_f32(0x1000_7310);
            let mut p = self.start_sdk_part(h, 2, scale, 0, None::<Callback>);
            p.delay = 0x1c + 2 * n;
            p.each_frame = Some(Callback::ElementOnce);
            p.mode = 2;
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        od.gravity = api.set_gravity(t.frame.targets.attacker, 0);
        let here = api.chr_position(t.frame.targets.attacker_handle);
        let (dx, dz) = (here[0] - od.dest[0], here[2] - od.dest[2]);
        let dist = ((dz * dz + dx * dx) as f64).sqrt() as f32;
        od.arc = if dist <= 100.0 {
            0.0
        } else if 200.0 <= dist {
            30.0
        } else {
            let k = (dist - 100.0) / 100.0;
            (1.0 - k) * 0.0 + k * 30.0
        };
        self.add_light(t, 1.0, 0.5, 0x14, 0);
    }

    /// Spiral Cut's leap frame (10001be0, every frame): its frames left down by the frame's ticks; x and z along
    /// the curve (0.9, 0.65, 0.3) from the attacker's place to the landing, y its place's lifted over the last 23
    /// frames by the arc.
    fn spiral_leap_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if od.count > 0 {
            od.count -= i32::from(h.ticking);
        }
        if od.count < 0 {
            od.count = 0;
        }
        let k = od.count as f32 / 50.0;
        let w = [0.9, 0.65, 0.3];
        let x = curve(k, od.place[0], od.dest[0], w);
        let z = curve(k, od.place[2], od.dest[2], w);
        let mut y = od.place[1];
        if od.count < 0x17 {
            let k = od.count as f32 / 23.0;
            let r = 1.0 - k;
            y += r * k * 2.0 * od.arc + r * r * 0.0 + k * k * 0.0;
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(t.frame.targets.attacker, [x, y, z, 1.0]);
        }
    }

    /// Spiral Cut's strike (10001ef0): part 4 (part 0 with the limit; scale 0.15) at the first target's point
    /// 0x10 on its ground (the attacker's height in battle 0x18b0046) 0.5 up, turned to the facing, every hit
    /// landing on its frame 2; its sounds (10008020, the limit's 1000876c); a white fade 0x80 → 0 over 20; the
    /// attacker's gravity back; the light from 0.5 to 1.0 over 30 after 35.
    fn spiral_strike(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (record, events) = if od.limit { (0, 0x1000_876c) } else { (4, 0x1000_8020) };
        let scale = self.file_f32(0x1000_7314);
        let mut p = self.start_sdk_part(h, record, scale, 2, Some(Callback::AllHits));
        let handle = t.frame.targets.handle(0);
        let Some(api) = h.api.as_deref_mut() else { return };
        p.offset = api.chr_point(handle, 0x10);
        let ground = api.chr_ground(handle);
        p.offset[3] = 1.0;
        p.turn[1] = od.facing;
        let y = if api.battle_label() == 0x018b_0046 { od.place[1] } else { ground };
        p.offset[1] = y - 0.5;
        t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0x80, 0x80, 0x80, 0],
            delay: 0,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        let n = od.fades.len() - 1;
        t.frame.tasks.add(0, Job::Fade(n));
        if let Some(api) = h.api.as_deref_mut() {
            api.set_gravity(t.frame.targets.attacker, od.gravity);
        }
        self.add_light(t, 0.5, 1.0, 0x1e, 0x23);
    }
}

/// A point along a path (10003810): component `c` of `points` (`n` of them) at `t` — between the point at
/// trunc(t) and the next (the last stays), the nearer end pulled toward the middle of its neighbours by
/// (0.5 − f) / 1.51 (or (f − 0.499999) / 1.51 past the middle; the first point's no pull), then the straight
/// point at the fraction f.
fn path_point(points: &[[f32; 4]], c: usize, n: usize, t: f32) -> f32 {
    let i = t as i32;
    let at = |k: i32| points[k as usize][c];
    let n = n as i32;
    let mut p0 = at(i);
    let mut p1 = if i == n - 1 { p0 } else { at(i + 1) };
    let f = t - i as f32;
    if 0.5 > f {
        if i != 0 {
            let d = 1.51 / (0.5 - f);
            p0 = ((at(i - 1) + p1) * 0.5 - p0) / d + p0;
        }
    } else {
        let j = if i < n - 2 { i + 2 } else { n - 1 };
        let d = 1.51 / (f - 0.499_999);
        p1 += ((at(j) + p0) * 0.5 - p1) / d;
    }
    if f == 0.0 { p0 } else { (p1 - p0) / (1.0 / f) + p0 }
}
