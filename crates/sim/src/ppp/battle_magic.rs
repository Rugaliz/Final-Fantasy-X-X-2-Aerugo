//! Battle effect drivers built on the effect toolkit ([`super::sdk`]).
//!
//! Every one of them has the same life:
//! - start (overlay entry 0, from MsEffectStart's state 0xb with the effect's id): the targets read, the scene's
//!   colour multipliers, colour offsets, background colour and fog limit kept, the file's textures and sounds
//!   sent;
//! - draw (entry 4) until it is set up: once the effect system is free, MsEffectReady once, then the set-up when
//!   MsEffectMotionLevel answers (the battle's state 5 step) — and from then on the run and draw entries are the
//!   task passes (run: kind 1 between the screen offsets' reset and their hand-over; draw: kinds 0 and 2);
//! - the parts task (kind 0) steps the part list; when no part is left it waits three frames and reports the
//!   effect done (btl_on_event_done);
//! - stop (entry 1, MsEffectFree): the kept display state back, the light colour and the fog limit back to 1,
//!   the motion blur and the screen offsets off.
//!
//! Ported: Demi (magic_0102: two parts on the targets' centre, the hits at frame 30 of the first, the scene
//! brightened and back), the Potion (magic_0108: one part per target, 15 frames apart, each target's hits at
//! its part's frame 10; 0221 the same at frame 5), Blizzard (0074), Cure (0110), Life (0114, 0115), a monster's
//! spit (0176).

use super::DrawHook;
use super::driver::{Effect, Host};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_z};
use std::f32::consts::FRAC_PI_2;

use super::sdk::{EffectApi, Frame, SdkPart, SoundSeq, Targets, TaskEnd};

/// The toolkit drivers ported.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Demi,
    /// The Potion (0108) and 0221, the same code: the frame of its parts that lands the hits (10001af0's +0x11c).
    Potion {
        hit_frame: i32,
    },
    /// Cure and the Hi-Potion.
    Cure,
    /// Life and the Phoenix Down.
    Life,
    Blizzard,
    /// 0176: the attacker's motion, a part at its mouth and one on the target, turned from the one to the other.
    Spit,
    /// The items and small spells whose whole set-up is one part over its target or targets.
    Over(Over),
    /// The second Phoenix Down pair (0116, 0117): Life's two parts with sizes of their own, another sound list for a
    /// single target, and the scene dimmed to a third.
    LifeDimmed {
        light_scale: u32,
        one_sounds: u32,
    },
    /// 0103: two parts at the targets' middle, the scene lit half up again.
    Middle,
    /// 0054: one part at the attacker, the next 20 frames on at the target, both 12 over the ground.
    Handed,
    /// The second and third ice spells and their items, and Bio: parts on the first target, the ice with a model the file
    /// draws itself.
    Ice(Ice),
    /// The same for each hit, 45 frames apart, on the targets in a random order; a little larger or smaller each, turned
    /// at random where not against the attacker's facing.
    /// The ice files' parts for each hit, the frames from one to the next, and (the Furies) where the attacker's closing
    /// motions lie.
    IceEach(Ice, i32, Option<u32>),
    /// Blizzard Fury (0494): a part for each hit, 15 frames apart, and the attacker's closing motions at this place.
    BlizzardEach(u32),
    /// Demi Fury (0442) and Flare Fury (0444).
    DemiEach,
    FlareEach,
    /// An overdrive's timeline driver ([`super::overdrives`]).
    Overdrive,
}

/// One part of an ice file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IcePart {
    pub record: u32,
    /// Its size, where the file keeps it.
    pub scale: u32,
    pub delay: i32,
    /// The frame every hit lands on.
    pub hit_frame: Option<i32>,
    pub hook: Option<DrawHook>,
    /// Half over the ground, not at the target's option point.
    pub on_ground: bool,
    pub sounds: bool,
}

/// The parts for a target on the ground and for one in the air; the scene's light and the frame it comes back from;
/// whether the parts turn against the attacker's facing, whether the start asks for the file's streamed sound 1, and
/// the colour the first target takes for a while.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ice {
    pub ground: &'static [IcePart],
    pub air: &'static [IcePart],
    pub light: [f32; 3],
    pub back: i32,
    pub turned: bool,
    pub stream: bool,
    pub tint: Option<[f32; 3]>,
}

const fn hook(index: u8, model: u32, alpha: u32) -> Option<DrawHook> {
    Some(DrawHook { index, model, alpha })
}

const fn ice_part(record: u32, scale: u32, hit_frame: i32, hook: Option<DrawHook>) -> IcePart {
    IcePart { record, scale, delay: 0, hit_frame: Some(hit_frame), hook, on_ground: false, sounds: true }
}

/// The light of the third spells' files.
const ICY: [f32; 3] = [0.33, 0.33, 0.45];

/// 0084 (Blizzara and the Antarctic Wind on one target), 0085 (on several), 0092 and 0093 (Blizzaga and the Arctic Wind).
const ICE_84: Ice = Ice {
    ground: &[IcePart { on_ground: true, ..ice_part(0, 0x1000_5230, 0x14, hook(10, 1, 0x136)) }],
    air: &[ice_part(1, 0x1000_5230, 0x14, hook(13, 8, 0x136))],
    light: [0.5; 3],
    back: 0x28,
    turned: true,
    stream: true,
    tint: None,
};
const ICE_85: Ice = Ice {
    ground: &[ice_part(0, 0x1000_4230, 0x14, hook(15, 7, 0x136))],
    air: &[ice_part(0, 0x1000_4230, 0x14, hook(15, 7, 0x136))],
    light: [0.5; 3],
    back: 0x28,
    turned: true,
    stream: true,
    tint: None,
};
const ICE_92: Ice = Ice {
    ground: &[
        ice_part(1, 0x1000_5254, 0x12, None),
        IcePart {
            delay: 0x14,
            hit_frame: None,
            on_ground: true,
            sounds: false,
            ..ice_part(0, 0x1000_5248, 0, hook(30, 2, 0x116))
        },
    ],
    air: &[ice_part(2, 0x1000_5248, 0x12, hook(30, 17, 0x136))],
    light: ICY,
    back: 0x46,
    turned: true,
    stream: true,
    tint: None,
};
const ICE_93: Ice = Ice {
    ground: &[ice_part(0, 0x1000_4258, 0x12, hook(30, 10, 0x136))],
    air: &[ice_part(0, 0x1000_4258, 0x12, hook(30, 10, 0x136))],
    light: ICY,
    back: 0x46,
    turned: false,
    stream: true,
    tint: None,
};

/// 0680 and 0681 (Icefall, Winter Storm, Krysta and the Ice Gem): 0092's and 0093's parts again for each hit.
const ICE_680: Ice = Ice {
    ground: &[
        ice_part(1, 0x1000_5248, 0x12, None),
        IcePart {
            delay: 0x14,
            hit_frame: None,
            on_ground: true,
            sounds: false,
            ..ice_part(0, 0x1000_5240, 0, hook(30, 2, 0x116))
        },
    ],
    air: &[ice_part(2, 0x1000_5240, 0x12, hook(30, 17, 0x136))],
    light: ICY,
    back: 0x28,
    turned: false,
    stream: false,
    tint: None,
};
const ICE_681: Ice = Ice {
    ground: &[ice_part(0, 0x1000_5254, 0x12, hook(30, 10, 0x136))],
    air: &[ice_part(0, 0x1000_5254, 0x12, hook(30, 10, 0x136))],
    back: 0x14,
    turned: true,
    ..ICE_680
};

/// Blizzara Fury (0413), Snow Flurry and Black Ice (0675): 0084's parts again for each hit.
const ICE_413: Ice = Ice {
    ground: &[IcePart { on_ground: true, ..ice_part(0, 0x1000_522c, 0x14, hook(10, 1, 0x136)) }],
    air: &[ice_part(1, 0x1000_522c, 0x14, hook(13, 8, 0x136))],
    back: 0x14,
    stream: false,
    ..ICE_84
};
/// Their short version (0619): one kind of part, at every target's point.
const ICE_619: Ice = Ice { ground: SNOW_619, air: SNOW_619, ..ICE_413 };
const SNOW_619: &[IcePart] = &[ice_part(0, 0x1000_522c, 0x14, hook(15, 7, 0x136))];
/// Blizzaga Fury (0440): Icefall's (0680) with its own closing motion.
const ICE_440: Ice = ICE_680;

/// 0100 (Bio) and 0101 (on several, all in one): a green light, and the first target green for a while.
const BIO_100: Ice = Ice {
    ground: &[IcePart { on_ground: true, ..ice_part(0, 0x1000_4234, 0x1e, None) }],
    air: &[ice_part(1, 0x1000_4234, 0x1e, None)],
    light: [0.5, 0.7, 0.5],
    back: 0x4a,
    turned: false,
    stream: false,
    tint: Some([0.5, 1.3, 0.5]),
};
const BIO_101: Ice = Ice {
    ground: &[ice_part(0, 0x1000_420c, 0x1e, None)],
    air: &[ice_part(0, 0x1000_420c, 0x1e, None)],
    ..BIO_100
};

/// 0492 (Bio Fury): 0100's part again for each hit, turned, that target green for a while.
const BIO_492: Ice = Ice {
    ground: &[IcePart { on_ground: true, ..ice_part(0, 0x1000_5230, 0x1e, None) }],
    air: &[ice_part(1, 0x1000_5230, 0x1e, None)],
    back: 0x14,
    turned: true,
    ..BIO_100
};

/// Which targets get a part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Whom {
    /// The first alone, every hit on the part's frame.
    First,
    /// Each, 15 frames apart, its own hits on its part's frame.
    Each,
    /// Each once per hit it takes (MsGetTargetRandomList), 15 frames apart.
    EachHit,
}

/// Where a part stands on its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// The option point over it, this much lower (y runs down).
    Overhead(f32),
    /// That point, at this much below the ground under it.
    Ground(f32),
    /// This much lower too, but not under the ground (then half over it).
    AboveGround(f32),
    /// Its place, this much higher, and this much behind that (its facing the front).
    Behind { up: f32, back: f32 },
    /// Half over the ground under it (under the attacker for some of the great, 0x1077 and 0x1158 to 0x115a), for the
    /// Sinspawn high up half over the option point.
    Flare,
    /// Its place, 3 below the point 6 raised by half its height.
    Chest,
    /// A monster's point 16; a character's place at the height 2 over its point 6; tilted back 15 degrees.
    Face,
}

/// The bodies high up (ids, −1 ended) of 0442 and 0444.
const HIGH_BODIES: u32 = 0x1000_605c;

/// The scene's light while the parts run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dim {
    pub to: [f32; 3],
    /// The frame it comes back from: this many a target, and these.
    pub a_target: i32,
    pub back: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Over {
    pub whom: Whom,
    pub hit_frame: i32,
    pub place: Place,
    /// Turned against its target's facing.
    pub turned: bool,
    pub dim: Option<Dim>,
    /// The sound list when there is one target (0: the same).
    pub one_sounds: u32,
    /// The size is times the body's height over 17, from 1 to 3.
    pub by_height: bool,
    /// The start asks for the file's streamed sound 1.
    pub stream: bool,
    /// The part record for a target in the air.
    pub air_record: u32,
    /// A character's pads shake as each part starts (not a monster's).
    pub shakes: bool,
}

/// [`Over`] as the Potion has it: each target, overhead, nothing more.
const fn over(whom: Whom, hit_frame: i32) -> Over {
    Over {
        whom,
        hit_frame,
        place: Place::Overhead(0.0),
        turned: false,
        dim: None,
        one_sounds: 0,
        by_height: false,
        stream: false,
        air_record: 0,
        shakes: false,
    }
}

const fn dim(to: f32, back: i32) -> Option<Dim> {
    Some(Dim { to: [to; 3], a_target: 15, back })
}

/// Where a toolkit driver keeps what its code reads from the file: the lists of character ids (−1 ended) and
/// the sound event lists, and its constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToolkitLayout {
    pub kind: Kind,
    /// MsEffectReady's second argument.
    pub ready_arg: i32,
    /// The parts' scale.
    pub scale: u32,
    /// The sound events of the parts (Demi: the second list is for the attackers in `own_ids`).
    pub sounds: u32,
    pub own_sounds: u32,
    /// Demi: the target ids placed at their option point (else at their ground less `ground_drop`), the
    /// attacker ids with their own sounds; the two light ramps' levels.
    pub point_ids: u32,
    pub own_ids: u32,
    pub ground_drop: u32,
    pub light_low: u32,
    pub light_high: u32,
}

/// The jobs of a toolkit driver's tasks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Job {
    /// The attacker's motion beside the parts task.
    MotionParts,
    /// The parts and the light ramps beside them: both done before the end.
    LitParts,
    /// The parts beside the attacker's closing motions; the end once both and the lights are over.
    ClosingParts,
    /// The parts task; then the three frames before the end.
    Parts,
    Ending,
    /// A light ramp (its record).
    Light(usize),
    /// An overdrive's timeline task, its parts task, a shake ramp, a screen fade ramp.
    Timeline,
    OverdriveParts,
    Shake(usize),
    Fade(usize),
    /// Shooting Star's thrown target, its sprite pool, a sound sequence following the attacker.
    Flight,
    Sprites,
    FollowSounds(usize),
    /// Threaten ([`super::party_skills`]): the sounds at the first target, the start of its voice, the frame.
    TargetSounds(usize),
    VoiceStart,
    /// Provoke: a body's flash (its record), the provoked target, the end.
    Flash(usize),
    Provoked,
    ProvokeEnd,
    /// Bribe ([`super::bribe`]): its frame, and the paid-off target's way out.
    Bribe,
    /// Drain and Osmose ([`super::drain`]): a streak (its index), the end.
    Drain(usize),
    DrainEnd,
    WayOut,
    /// Spare Change ([`super::spare_change`]): the landed coins, the throw, a coin on its way (its index), the end.
    CoinBounces,
    ThrowCoins,
    Coin(usize),
    SpareChangeEnd,
    Threaten,
    /// Banishing Blade: a blade's flight along its path and its trail (its record).
    BladeTrail(usize),
    /// Tornado: the lifted targets' spin (10004c50) and their drop (10005480).
    Lift,
    Drop,
    /// Energy Rain: the beams (100025e0) and the targets' bounce (10003180).
    RainBeams,
    RainBounce,
    /// 0480's light ramps (100029a0).
    LightRamps,
    /// 0318's end task (100014d0): the actor's motion sequence and the parts; once both are done, the actor's
    /// effects hidden (0x404) and three frames more.
    MotionEnd,
    /// A toolkit event effect's sprite parameters (0367's 10001340: the block cleared, its flags word bit 23).
    SpriteParams,
    /// A toolkit event effect's timeline and parts (0367's 10001370: the timeline's frame (10002f40), the parts'
    /// (10003800); once both are done, three frames more and the effect is done (10001310)).
    EventTimeline,
    /// 0260's shots (10001f20, then 10002140 once there): its record.
    Shot(usize),
    /// 0672's timeline (10001480), parts and end (100014c0), shell (10001710) and hue shift (10001b80).
    HueScript,
    HueParts,
    HueShell,
    HueShift,
    /// 0673's timelines (10001300), parts and end (10001370), blur ramps (10003900) and zoom (10004410).
    PullScript,
    /// The reels' timeline (magic_0565's 10007a50).
    ReelScript,
    /// The reels' ball trail (10003a20) and a throw of the ball (10003e40, its index in the throws).
    ReelBallTrail,
    ReelThrow(usize),
    PullParts,
    PullZoom,
    /// 0246's shot and the end of 0246, 0247 and 0248 ([`super::geneaux`]).
    VenomFlight,
    GeneauxEnd,
    /// A lunge of the attacker's (its record; [`super::lunge`]); the end of a file that only waits for its motions, its parts and a lunge.
    Lunge(usize),
    PlainEnd,
    /// 0311's and 0508's ends.
    BombEnd,
    JumpEnd,
    /// 0298's thrown target (its index), motion blur and end ([`super::quake`]).
    QuakeThrow(usize),
    QuakeBlur,
    QuakeEnd,
    /// 0288's whole course ([`super::monster_moves`]).
    Crane,
    /// An aeon that leaves, and Yojimbo's dog on its way ([`super::aeon_returns`]).
    Return,
    DogLeaves,
    /// A thrown item's flight ([`super::throw`]).
    ItemFlight,
    /// Lancet's streaks on their way, and its parts and end.
    Streaks,
    StreaksEnd,
    /// One of the Oblitzerator's balls, the ones bounced away, their end.
    Ball(usize),
    BouncedBalls,
    BallsEnd,
    /// Nautilus Charge's bubbles.
    ChargeBubbles,
    /// 0377's cloud over a target.
    Cloud(usize),
    /// 0180's bolt; 0200's parts, motions and way back.
    Bolt,
    LeapEnd,
    /// 0174's and 0475's parts, motions and ends ([`super::foe_waves`]).
    SweepEnd,
    /// Voodoo's doll and end ([`super::voodoo`]).
    Doll,
    DollEnd,
    /// 0354's end ([`super::lunge`]).
    BulldozeEnd,
    /// 0276's haze ([`super::foe_moves::Haze`]).
    Haze,
    VastEnd,
    /// 0072's drops; its spray, parts, motions and end ([`super::foe_spray`]).
    SprayDrops,
    SprayEnd,
    /// The event effects' own steps and ends ([`super::event_toolkit`]).
    BurstsStep,
    VanishScript,
    /// 0431's.
    Kozuka(super::kozuka::KozukaJob),
    /// 0269's, 0270's and 0380's ([`super::machines`]).
    Machine(super::machines::MachineJob),
    /// 0352's ([`super::mind_blast`]).
    Mind(super::mind_blast::MindJob),
    /// 0349's and 0591's ([`super::hellbiter`]).
    Hellbiter(super::hellbiter::BiteJob),
    Wakizashi(super::wakizashi::WakizashiJob),
    /// Zanmato's ([`super::zanmato`]).
    Zanmato(super::zanmato::ZanmatoJob),
    /// 0473's.
    Graviton(super::giga_graviton::GravitonJob),
    /// Diamond Dust's ([`super::diamond_dust`]): its timelines, its parts, the trail of her hand, the shards.
    DiamondScene,
    DiamondParts,
    DiamondTrail,
    DiamondShards,
    /// 0353's.
    Shell(super::shell_end::ShellJob),
    /// 0350's.
    Metamorphosis(super::metamorphosis::MetaJob),
    /// 0348's.
    MetamorphosisFirst(super::metamorphosis_first::FirstJob),
    /// 0205's.
    Angel(super::angel_life::AngelJob),
    VanishMotes,
    VanishEnd,
    PairEnd,
    Turning,
    TurningEnd,
    /// 0249's streams of motes, and its shells, parts and end.
    BurstMotes(usize),
    /// Karma's beads as they leave, and one on its way.
    KarmaBeads,
    KarmaBead(usize),
    /// 0385's glows, the sounds between its targets, its dust, its end.
    WingGlows,
    SoundsBetween(usize),
    WingDust,
    PhotonWingsEnd,
    BurstEnd,
    /// 0171's attacker, its balls, its end.
    Breath,
    BreathBall(usize),
    BreathEnd,
    /// Stone Breath's dust ([`super::stone_breath`]) and its end.
    StoneDust,
    StoneBreathEnd,
    /// Meteor Strike's ball ([`super::meteor_strike`]).
    MeteorBall,
    /// Hellfire's ([`super::hellfire`]).
    Hellfire(super::hellfire::HellfireJob),
    /// Ifrit's summoning: its timelines, bodies and camera; its parts ([`super::ifrit_summon`]).
    SummonScene,
    SummonParts,
    /// Shiva's ([`super::shiva_summon`]): its timelines, its parts, the sheen, the fragments.
    ShivaScene,
    ShivaParts,
    ShivaSheen,
    ShivaFragments,
    /// Bahamut's ([`super::bahamut_summon`]): its timelines, its parts, the trails.
    BahamutScene,
    BahamutParts,
    BahamutTrails,
    /// Yojimbo's ([`super::yojimbo_summon`]): its timelines, its parts, the ground's petals, the aeon fading in.
    YojimboScene,
    YojimboParts,
    YojimboPetals,
    YojimboFadeIn,
    /// The Magus Sisters' ([`super::magus_summon`]): their timelines, their parts, the light from the staff; one zoom of
    /// several.
    MagusScene,
    MagusParts,
    MagusLight,
    NextZoom(usize),
    /// Kimahri's Self-Destruct ([`super::lunge`]): the sparks off him, the end.
    BodySparks,
    RonsoEnd,
    /// A ramp of the motion blur.
    Blur(usize),
    /// 0266's sprites and its end; 0267's body and end.
    BlenderStream,
    BlenderEnd,
    Sinking,
    SinkingEnd,
    /// 0303's camera and end.
    TrosCamera,
    TrosEnd,
    /// 0253's mover, camera and end.
    EaterMover,
    EaterCamera,
    EaterEnd,
    /// 0245's hits and end.
    SighEnd,
    /// 0250's and 0251's bodies pushed and thrown, their chips, their end.
    ThwackPush(usize),
    ThwackThrown(usize),
    ThwackChips,
    ThwackEnd,
}

/// The callbacks a toolkit driver gives its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callback {
    /// Every target's hits land (78d980 with −5): Demi's, Banishing Blade's hitting blade (100042c0).
    AllHits,
    /// 0250's 100033e0: every target's hits, with flag 2.
    AllHitsPushed,
    /// 0176: the part at the attacker's element 0x34.
    MouthFollow,
    /// 0430's: the part at the summoner's staff, petals from it (100022e0); there once (10002450).
    StaffPetals,
    StaffPlace,
    /// 0511's: the effects' depth cleared before the part (10002b20); the part at the summoner's staff (10003df0).
    DepthClear,
    AtStaff,
    /// Potion: the part's target's hits land.
    TargetHits,
    /// 0247's 10002be0: the part's target's hits, held (0x3bc with 8).
    TargetHitsHeld,
    /// 0246's 100019d0, on a drop of its burst.
    VenomDrop,
    /// 0338's drops on the ground at this height (a float's bits), and 0377's smoke.
    GroundMark(u32),
    Smoke,
    /// 0174's breath and what it stirs, with the attacker's head.
    Breath,
    BreathStir,
    /// 0197's 10001500: the body it hid shows again.
    ShowBody,
    /// The part is at this element of the attacker; from its element 0xe, once; a mote of 0314's ([`super::foe_moves`]).
    AtElement(u32),
    GazeOpens,
    ConvergenceMote,
    /// 0316's body goes bright, fades away, is hidden.
    /// 0353's burst fades away over 60 frames.
    ShellFades,
    /// 0431's 10003d30: the burst where a knife strikes (the part's value the knife).
    KnifeStrikes,
    /// 0380's ([`super::machines`]).
    Machine(super::machines::MachineCall),
    Mind(super::mind_blast::MindCall),
    Hellbiter(super::hellbiter::BiteCall),
    BodyBright,
    BodyAway,
    BodyHidden,
    /// 0381's two bodies fade away.
    PairFades,
    /// 0072's part at the attacker's mouth.
    Mouth,
    /// Hellfire's ([`super::hellfire`]).
    Hellfire(super::hellfire::HellfireCall),
    /// Ifrit's summoning: the circle's first part; a shard of the block (0) or of the ground (1).
    CircleSink,
    Shard(usize),
    /// 0508's 10001b40, once: its target's option point 0x10's height.
    TargetHeight,
    /// Banishing Blade's glow: the weapon's element matrix every frame (10004f90); at its frame 155 the colour
    /// fade starts (10005150) and runs 30 frames (10005100).
    WeaponFollow,
    /// Energy Rain: the part 7 up the weapon's element 0.
    WeaponPoint,
    GlowFadeStart,
    GlowFade,
    /// Tornado: the gathering wind on the attacker's weapon element, then drifting away (10004660); a part
    /// following its target's point 0x10 (10005800, the target's index in `value`); the part's target's hits with
    /// a rumble (10005870).
    TornadoFollow,
    FollowTarget,
    /// 0243's 10001e00, every frame: the part at the attacker's element 6 as it starts, turned its way, 30 ahead.
    ChargeAhead,
    /// 0243's 10001d50: the targets' parts turned half round from the attacker.
    ChargeThrough,
    /// Heavenly Strike's block on its way down (10001d10).
    BlockFalls,
    /// 0249's: the part at the body's element, and the shells started, then grown (its driver runs both).
    BurstBody,
    BurstShells,
    TargetHitsRumble,
    /// Spiral Cut: once, the part at the attacker's element 3 by its matrix (100015f0).
    ElementOnce,
    /// 0367's 100013a0, every frame: the part by the matrix of the element the attacker's option point `n` hangs
    /// on (0x9b4), placed by that matrix (mode 2), its offset the matrix's place.
    PointElement(u32),
    /// 0318's 10001540 / 0252's 10001340 (their part's first frame): the attacker fades out over `frames` (a
    /// battle slot below 0x20: 0x874 MsWeaponRead, its weapons too; else its body: 0x98) and its bind effect is
    /// reset (0x834).
    ShadeFade(i32),
    /// 0673's 10001900: the part's value down by one; under 64 its colour that many 64ths, at 0 it stops.
    CountdownFade,
    /// 0673's 10001b40: the part's origin y the driver's lift (work +0x5e80).
    Lift,
    /// 0673's 10001c70: the lift, then the value down by one; under 16 the colour that many 16ths, at 0 stopping.
    LiftFade,
    /// 0673's 10001610: the part 5 in front of the camera (mode 2), scaled by the screen distance.
    CameraFront,
    /// The pad shakes (0x4c8, channel 7) by the first entry of the file's table `n` (OEF2 kind 9); no every-frame callback after it.
    PadShake(u32),
    /// The same by another entry of the table.
    PadShakeEntry {
        table: u32,
        entry: u32,
    },
    /// Blitz Ace's 10002370 / 10002f80: once, the part at the body's element (its place, w 1).
    ElementPlace {
        handle: u32,
        element: u32,
    },
    /// 0385's part on a feather's element.
    Feather(u32),
    /// At a point `ahead` along the attacker's element, each frame.
    ElementAhead {
        element: u32,
        ahead: i32,
    },
    /// The part at an element of a body, every frame.
    ElementFollow {
        handle: u32,
        element: u32,
    },
    /// Blitz Ace's 10002d00: the part before the camera as 0673's, a tenth its size; in over its first 8
    /// frames, out by its value over 6 after frame 0x1b.
    CameraFrontFade,
    /// 0673's place before the camera at another size (a float's bits), nothing more.
    CameraFrontOf(u32),
    /// Zanmato's parts before the camera.
    BeforeCamera(super::zanmato::BeforeCamera),
    /// Blitz Ace under water's 10006da0: the same with no fade-in.
    CameraFrontFadeOut,
    /// The reels' 10005b70, every frame: the part's value down by one, its colour that many of `n`ths; at 0 the
    /// callback off.
    FadeOut(u32),
    /// The reels' 10007860, every frame: the part at the attacker's weapon's element 0 (its place, w 1).
    WeaponPlace,
    /// The reels' 10002f90, every frame: the part by the weapon's element 0 matrix (its rows over the weapon's
    /// size · 1000; mode 2), at its place.
    WeaponMatrix,
}

/// A light ramp (10001b90 / 10001c50): from one level to another over some frames after a delay; the scene's
/// colour multipliers, the light colour and the fog limit follow it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub from: [f32; 4],
    pub to: [f32; 4],
    /// The colour offsets' ramp (bytes +0x20 / +0x24), when `offsets` is set (+0x34).
    pub offsets_from: [u8; 4],
    pub offsets_to: [u8; 4],
    pub offsets: bool,
    pub delay: i32,
    pub left: i32,
    pub frames: i32,
}

/// What the driver keeps of the scene at its start.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Kept {
    pub colour_mul: [f32; 4],
    pub colour_add: [i32; 4],
    pub back: [i32; 4],
    pub fog_limit: f32,
}

/// A toolkit driver's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Toolkit {
    pub layout: ToolkitLayout,
    pub id: u32,
    pub kept: Kept,
    pub ready_sent: bool,
    pub set_up: bool,
    pub frame: Frame<Job, Callback>,
    pub lights: Vec<Light>,
    /// The targets' colours for a while.
    pub flashes: Vec<super::party_skills::Flash>,
    /// The screen shake offsets the run pass hands over (no job of the ported files sets them).
    pub shake: [u32; 2],
    /// The light level the light ramps last set (a global of the file that nothing ported reads).
    pub light_level: f32,
    /// An overdrive's state beside the toolkit's.
    pub overdrive: Option<Box<super::overdrives::OverdriveState>>,
    /// The attacker's motions in a file that only closes with them.
    pub motions: super::overdrives::MotionSeq,
}

impl Toolkit {
    pub fn new(layout: ToolkitLayout) -> Toolkit {
        Toolkit {
            layout,
            id: 0,
            kept: Kept::default(),
            ready_sent: false,
            set_up: false,
            frame: Frame::default(),
            lights: Vec::new(),
            flashes: Vec::new(),
            shake: [0, 0],
            light_level: 1.0,
            overdrive: None,
            motions: Default::default(),
        }
    }
}

/// The layout of a file that reads only its parts' scale and their sound events.
/// A part's one size.
fn size_part(p: &mut SdkPart<Callback>, scale: f32) {
    p.part.place[8..].fill(scale);
}

const fn simple(kind: Kind, scale: u32, sounds: u32) -> ToolkitLayout {
    ToolkitLayout {
        kind,
        ready_arg: 1,
        scale,
        sounds,
        own_sounds: 0,
        point_ids: 0,
        own_ids: 0,
        ground_drop: 0,
        light_low: 0,
        light_high: 0,
    }
}

/// The toolkit driver and its layout for magic file `magic`, when ported.
pub fn layout(magic: u32) -> Option<(ToolkitLayout, super::driver::Layout)> {
    use super::driver::Layout;
    Some(match magic {
        102 => (
            ToolkitLayout {
                kind: Kind::Demi,
                ready_arg: 1,
                scale: 0x1000_430c,
                sounds: 0x1000_5034,
                own_sounds: 0x1000_5700,
                point_ids: 0x1000_5024,
                own_ids: 0x1000_5724,
                ground_drop: 0x1000_4318,
                light_low: 0x1000_4310,
                light_high: 0x1000_4314,
            },
            Layout { oef2: 0x1000_6bd0, table: 0x1000_5098, work: 0x1009_f010, work_size: 0x4_0000 },
        ),
        108 => (
            ToolkitLayout {
                kind: Kind::Potion { hit_frame: 10 },
                ready_arg: 1,
                scale: 0x1000_420c,
                sounds: 0x1000_5068,
                own_sounds: 0,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_82a0, table: 0x1000_5080, work: 0x1004_a560, work_size: 0x4_0000 },
        ),
        221 => (
            simple(Kind::Potion { hit_frame: 5 }, 0x1000_4280, 0x1000_5068),
            Layout { oef2: 0x1000_8410, table: 0x1000_5080, work: 0x100a_23c0, work_size: 0x4_0000 },
        ),
        680 => (
            simple(Kind::IceEach(ICE_680, 0x2d, None), 0x1000_5248, 0x1000_6478),
            Layout { oef2: 0x1000_8460, table: 0x1000_6028, work: 0x100a_0b20, work_size: 0x4_0000 },
        ),
        413 => (
            simple(Kind::IceEach(ICE_413, 0x14, Some(0x1000_64a0)), 0x1000_522c, 0x1000_60a0),
            Layout { oef2: 0x1000_8450, table: 0x1000_60b8, work: 0x1008_2920, work_size: 0x4_0000 },
        ),
        675 => (
            simple(Kind::IceEach(ICE_413, 0x14, None), 0x1000_522c, 0x1000_6068),
            Layout { oef2: 0x1000_8440, table: 0x1000_6080, work: 0x1007_dcd0, work_size: 0x4_0000 },
        ),
        619 => (
            simple(Kind::IceEach(ICE_619, 0x14, None), 0x1000_522c, 0x1000_60e0),
            Layout { oef2: 0x1000_8440, table: 0x1000_60f8, work: 0x1007_8670, work_size: 0x4_0000 },
        ),
        440 => (
            simple(Kind::IceEach(ICE_440, 0x2d, Some(0x1000_64c8)), 0x1000_5248, 0x1000_64b0),
            Layout { oef2: 0x1000_8480, table: 0x1000_6060, work: 0x100a_57a0, work_size: 0x4_0000 },
        ),
        442 => (
            simple(Kind::DemiEach, 0x1000_5308, 0x1000_60b0),
            Layout { oef2: 0x1000_86e0, table: 0x1000_60c8, work: 0x1009_8740, work_size: 0x4_0000 },
        ),
        444 => (
            simple(Kind::FlareEach, 0x1000_52ac, 0x1000_60b0),
            Layout { oef2: 0x1000_85d0, table: 0x1000_60c8, work: 0x100a_2600, work_size: 0x4_0000 },
        ),
        492 => (
            simple(Kind::IceEach(BIO_492, 0x3c, Some(0x1000_64c8)), 0x1000_5230, 0x1000_60a0),
            Layout { oef2: 0x1000_8480, table: 0x1000_60b8, work: 0x1005_8b40, work_size: 0x4_0000 },
        ),
        494 => (
            simple(Kind::BlizzardEach(0x1000_53d4), 0x1000_41e8, 0x1000_5098),
            Layout { oef2: 0x1000_7390, table: 0x1000_50b0, work: 0x1004_9e90, work_size: 0x4_0000 },
        ),
        681 => (
            simple(Kind::IceEach(ICE_681, 0x2d, None), 0x1000_5254, 0x1000_60e0),
            Layout { oef2: 0x1000_8490, table: 0x1000_60f8, work: 0x1009_4710, work_size: 0x4_0000 },
        ),
        100 => (
            simple(Kind::Ice(BIO_100), 0x1000_4234, 0x1000_5068),
            Layout { oef2: 0x1000_6ba0, table: 0x1000_5080, work: 0x1005_15f0, work_size: 0x4_0000 },
        ),
        101 => (
            simple(Kind::Ice(BIO_101), 0x1000_420c, 0x1000_50e0),
            Layout { oef2: 0x1000_6b30, table: 0x1000_50f8, work: 0x1005_09e0, work_size: 0x4_0000 },
        ),
        104 => (
            simple(
                Kind::Over(Over {
                    place: Place::Flare,
                    dim: Some(Dim { to: [0.45, 0.33, 0.33], a_target: 0, back: 0x45 }),
                    stream: true,
                    ..over(Whom::First, 0x1e)
                }),
                0x1000_42b4,
                0x1000_5034,
            ),
            Layout { oef2: 0x1000_6e40, table: 0x1000_5098, work: 0x100a_98a0, work_size: 0x4_0000 },
        ),
        126 => (
            simple(
                Kind::Over(Over {
                    place: Place::AboveGround(10.0),
                    dim: dim(0.5, 0xe),
                    one_sounds: 0x1000_5024,
                    by_height: true,
                    stream: true,
                    air_record: 1,
                    ..over(Whom::Each, 0x14)
                }),
                0x1000_426c,
                0x1000_5088,
            ),
            Layout { oef2: 0x1000_8400, table: 0x1000_50a0, work: 0x1005_9f10, work_size: 0x5_0000 },
        ),
        128 => (
            simple(
                Kind::Over(Over {
                    turned: true,
                    dim: dim(0.5, 9),
                    one_sounds: 0x1000_5024,
                    by_height: true,
                    stream: true,
                    ..over(Whom::Each, 0x14)
                }),
                0x1000_4228,
                0x1000_5088,
            ),
            Layout { oef2: 0x1000_8310, table: 0x1000_50a0, work: 0x1006_6e30, work_size: 0x4_0000 },
        ),
        84 => (
            simple(Kind::Ice(ICE_84), 0x1000_5230, 0x1000_6024),
            Layout { oef2: 0x1000_8120, table: 0x1000_6088, work: 0x1008_aa60, work_size: 0x4_0000 },
        ),
        85 => (
            simple(Kind::Ice(ICE_85), 0x1000_4230, 0x1000_50e0),
            Layout { oef2: 0x1000_7120, table: 0x1000_5108, work: 0x1008_41c0, work_size: 0x4_0000 },
        ),
        92 => (
            simple(Kind::Ice(ICE_92), 0x1000_5254, 0x1000_6024),
            Layout { oef2: 0x1000_7e70, table: 0x1000_6048, work: 0x100a_cb10, work_size: 0x4_0000 },
        ),
        93 => (
            simple(Kind::Ice(ICE_93), 0x1000_4258, 0x1000_50e0),
            Layout { oef2: 0x1000_6e90, table: 0x1000_5108, work: 0x100a_07a0, work_size: 0x4_0000 },
        ),
        10 => (
            simple(
                Kind::Over(Over { place: Place::Overhead(-3.0), turned: true, ..over(Whom::EachHit, 0x14) }),
                0x1000_41f4,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8250, table: 0x1000_5080, work: 0x1007_0720, work_size: 0x4_0000 },
        ),
        14 => (
            simple(
                Kind::Over(Over { place: Place::Overhead(-3.0), turned: true, ..over(Whom::EachHit, 0x14) }),
                0x1000_4274,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_6480, table: 0x1000_5080, work: 0x1008_77c0, work_size: 0x4_0000 },
        ),
        32 => (
            simple(Kind::Over(over(Whom::First, 0x14)), 0x1000_426c, 0x1000_5068),
            Layout { oef2: 0x1000_6480, table: 0x1000_5080, work: 0x1008_5eb0, work_size: 0x4_0000 },
        ),
        40 => (
            simple(Kind::Over(over(Whom::First, 0x14)), 0x1000_4254, 0x1000_5068),
            Layout { oef2: 0x1000_6430, table: 0x1000_5080, work: 0x1008_01d0, work_size: 0x4_0000 },
        ),
        46 => (
            simple(Kind::Over(over(Whom::First, 0)), 0x1000_4254, 0x1000_5068),
            Layout { oef2: 0x1000_6430, table: 0x1000_5080, work: 0x1008_2590, work_size: 0x4_0000 },
        ),
        48 => (
            simple(Kind::Over(over(Whom::First, 0x14)), 0x1000_4254, 0x1000_5068),
            Layout { oef2: 0x1000_6430, table: 0x1000_5080, work: 0x1007_f3d0, work_size: 0x4_0000 },
        ),
        50 => (
            simple(Kind::Over(over(Whom::First, 0x14)), 0x1000_4254, 0x1000_5068),
            Layout { oef2: 0x1000_6430, table: 0x1000_5080, work: 0x1008_2790, work_size: 0x4_0000 },
        ),
        54 => (
            simple(Kind::Handed, 0x1000_4300, 0x1000_56a8),
            Layout { oef2: 0x1000_8570, table: 0x1000_5028, work: 0x1008_4c00, work_size: 0x6_0000 },
        ),
        103 => (
            simple(Kind::Middle, 0x1000_430c, 0x1000_50e0),
            Layout { oef2: 0x1000_6b90, table: 0x1000_5108, work: 0x100a_3940, work_size: 0x4_0000 },
        ),
        105 => (
            simple(
                Kind::Over(Over {
                    dim: Some(Dim { to: [0.45, 0.33, 0.33], a_target: 0, back: 0x45 }),
                    stream: true,
                    ..over(Whom::First, 0x1e)
                }),
                0x1000_42d0,
                0x1000_50e0,
            ),
            Layout { oef2: 0x1000_6e80, table: 0x1000_5108, work: 0x100b_4230, work_size: 0x4_0000 },
        ),
        112 => (
            simple(
                Kind::Over(Over { dim: dim(0.33, 0x11), ..over(Whom::Each, 0x12) }),
                0x1000_425c,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8390, table: 0x1000_5080, work: 0x1007_0f30, work_size: 0x4_0000 },
        ),
        116 => (
            simple(
                Kind::LifeDimmed { light_scale: 0x1000_4298, one_sounds: 0x1000_5024 },
                0x1000_4294,
                0x1000_5088,
            ),
            Layout { oef2: 0x1000_8480, table: 0x1000_50a0, work: 0x1009_75d0, work_size: 0x4_0000 },
        ),
        117 => (
            simple(
                Kind::LifeDimmed { light_scale: 0x1000_4288, one_sounds: 0x1000_55f8 },
                0x1000_4284,
                0x1000_50e0,
            ),
            Layout { oef2: 0x1000_8450, table: 0x1000_50f8, work: 0x1009_c160, work_size: 0x4_0000 },
        ),
        120 => (
            simple(
                Kind::Over(Over { place: Place::Ground(-0.5), dim: dim(0.5, 9), ..over(Whom::Each, 0x14) }),
                0x1000_42ac,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8480, table: 0x1000_5080, work: 0x1005_5c70, work_size: 0x4_0000 },
        ),
        121 => (
            simple(Kind::Over(Over { dim: dim(0.5, 9), ..over(Whom::Each, 0x14) }), 0x1000_42a0, 0x1000_50e0),
            Layout { oef2: 0x1000_8460, table: 0x1000_50f8, work: 0x1004_5760, work_size: 0x4_0000 },
        ),
        127 => (
            simple(
                Kind::Over(Over {
                    place: Place::Overhead(10.0),
                    dim: dim(0.5, 0xe),
                    one_sounds: 0x1000_5440,
                    by_height: true,
                    stream: true,
                    ..over(Whom::Each, 0x14)
                }),
                0x1000_41f4,
                0x1000_50e0,
            ),
            Layout { oef2: 0x1000_82a0, table: 0x1000_50f8, work: 0x1003_a720, work_size: 0x5_0000 },
        ),
        217 => (
            simple(Kind::Over(over(Whom::First, 0xf)), 0x1000_4210, 0x1000_5068),
            Layout { oef2: 0x1000_82d0, table: 0x1000_5080, work: 0x1003_5b90, work_size: 0x4_0000 },
        ),
        219 => (
            simple(Kind::Over(over(Whom::First, 0xf)), 0x1000_4230, 0x1000_5068),
            Layout { oef2: 0x1000_8320, table: 0x1000_5080, work: 0x1003_7110, work_size: 0x4_0000 },
        ),
        231 => (
            simple(
                Kind::Over(Over { place: Place::Face, turned: true, ..over(Whom::First, 0x14) }),
                0x1000_4224,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8320, table: 0x1000_5080, work: 0x1008_8230, work_size: 0x4_0000 },
        ),
        233 => (
            simple(
                Kind::Over(Over { place: Place::Chest, ..over(Whom::Each, 0x14) }),
                0x1000_4258,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8390, table: 0x1000_5080, work: 0x1006_62a0, work_size: 0x4_0000 },
        ),
        571 => (
            simple(
                Kind::Over(Over {
                    place: Place::Behind { up: 35.0, back: 25.0 },
                    turned: true,
                    ..over(Whom::Each, 0x14)
                }),
                0x1000_4280,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_5ef0, table: 0x1000_5080, work: 0x1008_2ac0, work_size: 0x4_0000 },
        ),
        572 => (
            simple(
                Kind::Over(Over {
                    place: Place::Behind { up: 13.0, back: 6.0 },
                    turned: true,
                    shakes: true,
                    ..over(Whom::Each, 0x14)
                }),
                0x1000_4280,
                0x1000_5068,
            ),
            Layout { oef2: 0x1000_8410, table: 0x1000_5080, work: 0x1008_5120, work_size: 0x4_0000 },
        ),
        229 => (
            simple(Kind::Potion { hit_frame: 0x14 }, 0x1000_420c, 0x1000_5068),
            Layout { oef2: 0x1000_82d0, table: 0x1000_5080, work: 0x1008_d840, work_size: 0x4_0000 },
        ),
        74 => (
            simple(Kind::Blizzard, 0x1000_41e8, 0x1000_5068),
            Layout { oef2: 0x1000_6ca0, table: 0x1000_5080, work: 0x1004_41e0, work_size: 0x4_0000 },
        ),
        110 => (
            simple(Kind::Cure, 0x1000_421c, 0x1000_5068),
            Layout { oef2: 0x1000_82d0, table: 0x1000_5080, work: 0x1004_b7b0, work_size: 0x4_0000 },
        ),
        114 => (
            simple(Kind::Life, 0x1000_426c, 0x1000_5068),
            Layout { oef2: 0x1000_83e0, table: 0x1000_5080, work: 0x1007_da60, work_size: 0x4_0000 },
        ),
        176 => (
            simple(Kind::Spit, 0x1000_42f4, 0x1000_5034),
            Layout { oef2: 0x1000_60f0, table: 0x1000_5098, work: 0x1008_f100, work_size: 0x4_0000 },
        ),
        115 => (
            simple(Kind::Life, 0x1000_4270, 0x1000_50dc),
            Layout { oef2: 0x1000_83e0, table: 0x1000_50f8, work: 0x1008_2230, work_size: 0x4_0000 },
        ),
        _ => {
            let (_, t, l) = super::overdrives::layout(magic)?;
            (t, l)
        }
    })
}

/// The point `p` of an element's own frame in the world (0x3b4 = 833d10: the body's matrix times the element's).
pub(super) fn element_point(api: &dyn EffectApi, handle: u32, element: u32, p: [f32; 4]) -> Option<[f32; 4]> {
    let m = mul(&api.chr_root(handle)?, &api.element_base(handle, element)?);
    let at = crate::chr::elements::apply4(&m, p);
    Some([at[0], at[1], at[2], 1.0])
}

/// An element's world matrix with its turn freed of the model's size.
pub(super) fn element_frame(api: &dyn EffectApi, handle: u32, element: u32) -> Option<Mat> {
    let mut m = mul(&api.chr_root(handle)?, &api.element_base(handle, element)?);
    let k = 1000.0 / api.data_scale(handle);
    for row in [0, 4, 8] {
        m[row..row + 3].iter_mut().for_each(|v| *v *= k);
    }
    Some(m)
}

fn no_element(magic: u32) {
    log::error!("GAP: effect {magic}: a part follows an element of a body that has none yet");
}

/// Whether `id` is in the file's id list at `list` (ended by −1).
pub(super) fn listed(e: &Effect, list: u32, id: u32) -> bool {
    let mut at = list;
    loop {
        let v = e.space.u32(at);
        if v == u32::MAX {
            return false;
        }
        if v == id {
            return true;
        }
        at += 4;
    }
}

/// The light colour the ramp's level gives (10001000): each component at least 0.01; the light colour set, the
/// fog limit the kept one times the first.
fn set_light(t: &mut Toolkit, api: &mut dyn EffectApi, mut c: [f32; 4]) {
    for v in &mut c {
        if *v <= 0.0 {
            *v = 0.01;
        }
    }
    api.set_light_colour([c[0], c[1], c[2]]);
    t.light_level = c[0];
    api.set_fog_limit(c[0] * t.kept.fog_limit);
}

impl Effect {
    /// The overlay's start entry with the effect's id.
    pub(super) fn toolkit_start(&mut self, t: &mut Toolkit, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("GAP: effect {}: a battle effect's driver runs without the battle", self.magic);
            return;
        };
        t.id = id;
        // A toolkit event effect has no targets: its attacker is an actor's body (10001c20: 0x674).
        let actor = t.overdrive.as_ref().and_then(|od| od.layout.actor);
        t.frame.targets = match actor {
            Some(a) => Targets {
                attacker: a as u8,
                actor: true,
                attacker_handle: api.actor_handle(a),
                ..Targets::default()
            },
            // (0479's start, 10003830, reads no one.)
            None if t.overdrive.as_ref().is_some_and(|od| od.layout.kind.alone()) => Targets::default(),
            None => Targets::read(api, id),
        };
        t.kept = Kept {
            colour_mul: api.colour_mul(),
            colour_add: api.colour_add(),
            back: api.back_colour(),
            fog_limit: api.fog_limit(),
        };
        t.light_level = 1.0;
        // An overdrive's own start work (Energy Rain's path, 10004100).
        self.overdrive_start(t, h);
        let Some(api) = h.api.as_deref_mut() else { return };
        log::trace!("effect {}: its textures (7e4830) come from its HD texture folder", self.magic);
        api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, self.layout.oef2, 0, 1000), 1);
        if let Some((file, streams)) =
            super::ifrit_summon::summon_file(self.magic).map(|f| (f.sounds, f.streams))
        {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file, 0, 1000), 1);
            for n in 0..streams {
                let record = super::relocate::oef2_get(&self.space, file, 6, n);
                api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n as i32);
            }
        }
        if let Some(file) = super::shiva_summon::shiva_file(self.magic) {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file.sounds, 0, 1000), 1);
            for (n, &entry) in file.streams.iter().enumerate() {
                let record = super::relocate::oef2_get(&self.space, file.sounds, 6, entry);
                api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n as i32);
            }
        }
        if let Some(file) = super::diamond_dust::diamond_file(self.magic) {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file.sounds, 0, 1000), 1);
            for (n, &entry) in file.streams.iter().enumerate() {
                let record = super::relocate::oef2_get(&self.space, file.sounds, 6, entry);
                api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n as i32);
            }
        }
        if let Some(file) = super::yojimbo_summon::yojimbo_file(self.magic) {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file.sounds, 0, 1000), 1);
            for (n, &entry) in file.streams.iter().enumerate() {
                let record = super::relocate::oef2_get(&self.space, file.sounds, 6, entry);
                api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n as i32);
            }
        }
        if let Some(file) = super::magus_summon::magus_file(self.magic) {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file.sounds, 0, 1000), 1);
        }
        if let Some(file) = super::bahamut_summon::bahamut_file(self.magic) {
            for n in 0..file.streams {
                let record = super::relocate::oef2_get(&self.space, file.sounds, 6, n);
                api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n as i32);
            }
        }
        if let Some(file) = super::reels::reel_file(self.magic) {
            // (10001000's entries 0 and 1; the set-up's later: `reels_set_up`.)
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file.reel_oef2, 0, 1), 1);
        }
        if let Some(file) = super::hellfire::sounds(self.magic) {
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, file, 0, 1000), 1);
        }
        let stream = match t.layout.kind {
            Kind::Demi => Some(2),
            Kind::Spit | Kind::LifeDimmed { .. } | Kind::Middle => Some(1),
            Kind::Ice(ice) if ice.stream => Some(1),
            Kind::Over(over) if over.stream => Some(1),
            _ => None,
        };
        if let Some(n) = stream {
            let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
            api.sound_stream(super::sdk::EffectSound::of(&self.space, record), 0);
        }
        t.ready_sent = false;
        t.set_up = false;
    }

    /// The overlay's stop entry (MsEffectFree).
    pub(super) fn toolkit_stop(&mut self, t: &mut Toolkit, h: &mut Host) {
        self.shiva_stop(t, h);
        let Some(api) = h.api.as_deref_mut() else { return };
        if t.overdrive.as_ref().is_some_and(|od| od.zanmato.is_some()) {
            api.hold_cut(&[]);
        }
        api.set_colour_mul(t.kept.colour_mul);
        api.set_colour_add(t.kept.colour_add);
        api.set_back_colour(t.kept.back);
        api.display_clear(4);
        api.set_light_colour([1.0; 3]);
        t.light_level = 1.0;
        api.set_fog_limit(t.kept.fog_limit);
        api.set_fog_limit(t.kept.fog_limit);
        api.blur(0);
        api.screen_offset(0, 0);
    }

    /// The run entry: nothing before the set-up; after it the kind-1 tasks between the shake offsets' reset and
    /// their hand-over to the screen.
    pub(super) fn toolkit_run(&mut self, t: &mut Toolkit, h: &mut Host) {
        if !t.set_up {
            return;
        }
        t.shake = [0, 0];
        self.run_tasks(t, h, 1);
        if let Some(api) = h.api.as_deref_mut() {
            api.screen_offset(t.shake[0], t.shake[1]);
        }
    }

    /// The draw entry: before the set-up the ready sequence; after it the kind-0 and kind-2 tasks.
    pub(super) fn toolkit_draw(&mut self, t: &mut Toolkit, h: &mut Host) {
        if t.set_up {
            self.run_tasks(t, h, 0);
            self.run_tasks(t, h, 2);
            // op_func_final_set kind 0x20: the frame-final callbacks (after the draw).
            self.overdrive_finals(t, h);
            return;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if api.busy() {
            return;
        }
        if super::party_skills::speaks(self.magic) && api.voice_standby() {
            return;
        }
        if !t.ready_sent {
            api.effect_ready(t.id, t.layout.ready_arg);
            t.ready_sent = true;
        }
        if api.motion_level(t.id) > 0 {
            match t.layout.kind {
                Kind::Demi => self.demi_set_up(t, h),
                Kind::Potion { hit_frame } => self.potion_set_up(t, h, hit_frame),
                Kind::Cure => self.cure_set_up(t, h),
                Kind::Life => self.life_set_up(t, h, None),
                Kind::Over(over) => self.over_set_up(t, h, over),
                Kind::LifeDimmed { light_scale, one_sounds } => {
                    self.life_set_up(t, h, Some((light_scale, one_sounds)));
                }
                Kind::Middle => self.middle_set_up(t, h),
                Kind::Handed => self.handed_set_up(t, h),
                Kind::Blizzard => self.blizzard_set_up(t, h),
                Kind::Spit => self.spit_set_up(t, h),
                Kind::Ice(ice) => self.ice_set_up(t, h, ice),
                Kind::IceEach(ice, step, motions) => self.ice_each_set_up(t, h, ice, step, motions),
                Kind::BlizzardEach(motions) => self.blizzard_each_set_up(t, h, motions),
                Kind::DemiEach => self.demi_each_set_up(t, h),
                Kind::FlareEach => self.flare_each_set_up(t, h),
                Kind::Overdrive => self.overdrive_set_up(t, h),
            }
            t.set_up = true;
        }
    }

    fn run_tasks(&mut self, t: &mut Toolkit, h: &mut Host, kind: u8) {
        let mut tasks = std::mem::take(&mut t.frame.tasks);
        tasks.run(kind, &mut (&mut *self, &mut *t, &mut *h), |(e, t, h), tasks, i| {
            let task = &mut tasks.list[i];
            match task.job {
                Job::Parts | Job::LitParts => {
                    let mut frame = std::mem::take(&mut t.frame);
                    let none =
                        e.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
                    t.frame = frame;
                    let lit = t.lights.iter().any(|l| l.left > 0) || t.flashes.iter().any(|f| !f.over);
                    if none && (task.job == Job::Parts || !lit) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::ClosingParts => {
                    let mut motions = std::mem::take(&mut t.motions);
                    let moved = e.step_motion_list(t, &mut motions, h);
                    t.motions = motions;
                    let mut frame = std::mem::take(&mut t.frame);
                    let none =
                        e.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
                    t.frame = frame;
                    if none
                        && moved
                        && !t.lights.iter().any(|l| l.left > 0)
                        && t.flashes.last().is_none_or(|f| f.over)
                    {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::MotionParts => {
                    let moved = e.spit_motion(t, h, &mut task.count);
                    let mut frame = std::mem::take(&mut t.frame);
                    let none =
                        e.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
                    t.frame = frame;
                    if none && moved {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::Ending => {
                    if task.count < 1 {
                        if let Some(api) = h.api.as_deref_mut() {
                            api.effect_done(t.id);
                        }
                    } else {
                        task.count -= 1;
                    }
                    TaskEnd::Keep
                }
                Job::Light(n) => e.light_step(t, h, n),
                Job::Timeline => e.overdrive_timeline(t, h),
                Job::OverdriveParts => e.overdrive_parts(t, h),
                Job::Shake(n) => e.shake_step(t, h, n),
                Job::Fade(n) => e.fade_step(t, h, n),
                Job::Flight => e.flight_step(t, h),
                Job::Sprites => e.sprites_step(t, h),
                Job::FollowSounds(n) => e.follow_sounds(t, h, n),
                Job::TargetSounds(n) => e.target_sounds(t, h, n),
                Job::Provoked => e.provoked_step(t, h),
                Job::Drain(n) => e.drain_step(t, h, n),
                Job::DrainEnd => {
                    if e.drain_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::Bribe => {
                    e.bribe_step(t, h, task);
                    TaskEnd::Keep
                }
                Job::WayOut => e.way_out_step(t, h),
                Job::CoinBounces => e.coin_bounces(t, h),
                Job::ThrowCoins => {
                    e.throw_coins(t, h, task);
                    TaskEnd::Keep
                }
                Job::Coin(n) => e.coin_step(t, h, n),
                Job::SpareChangeEnd => {
                    e.spare_change_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::ProvokeEnd => {
                    e.provoke_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::Flash(n) => super::party_skills::flash_step(t, h, n),
                Job::VoiceStart => e.voice_start_step(t, h),
                Job::Threaten => {
                    e.threaten_step(t, h, task);
                    TaskEnd::Keep
                }
                Job::BladeTrail(n) => e.blade_trail(t, h, n),
                Job::Lift => e.tornado_lift(t, h),
                Job::Drop => e.tornado_drop(t, h),
                Job::RainBeams => e.rain_beams_step(t, h),
                Job::RainBounce => e.rain_bounce_step(t, h),
                Job::LightRamps => e.temple_lights_step(t, h),
                Job::Shot(n) => e.shot_step(t, h, n),
                Job::HueScript => e.hue_script(t, h),
                Job::HueParts => e.hue_parts(t, h),
                Job::HueShell => e.hue_shell(t, h),
                Job::PullScript => e.sins_pull_script(t, h),
                Job::ReelScript => e.reels_script(t, h),
                Job::ReelBallTrail => e.reel_ball_trail(t, h),
                Job::ReelThrow(n) => e.reel_throw(t, h, n),
                Job::PullParts => e.sins_pull_parts(t, h),
                Job::Blur(n) => e.blur_step(t, h, n),
                Job::PullZoom => e.sins_pull_zoom(t, h),
                Job::BlenderStream => e.blender_stream(t, h),
                Job::BlenderEnd => {
                    e.blender_end(t, h);
                    TaskEnd::Keep
                }
                Job::Sinking => e.sinking_step(t, h),
                Job::ThwackPush(n) => e.thwack_push(t, h, n),
                Job::ThwackThrown(n) => e.thwack_thrown(t, h, n),
                Job::ThwackChips => e.thwack_chips(t, h),
                Job::TrosCamera => e.tros_camera(t, h),
                Job::EaterMover => e.eater_mover(t, h),
                Job::EaterCamera => e.eater_camera(t, h),
                Job::SinkingEnd | Job::TrosEnd | Job::EaterEnd | Job::SighEnd | Job::ThwackEnd => {
                    let over = match task.job {
                        Job::SinkingEnd => e.sinking_end(t, h),
                        Job::TrosEnd => e.tros_end(t, h),
                        Job::EaterEnd => e.eater_end(t, h),
                        Job::ThwackEnd => e.thwack_end(t, h),
                        _ => e.sigh_end(t, h),
                    };
                    if over {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::VenomFlight => e.venom_flight(t, h),
                Job::Lunge(n) => e.lunge_step(t, h, n),
                Job::JumpEnd => {
                    e.jump_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::BombEnd => {
                    e.bomb_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::Crane => {
                    e.crane_step(t, h, task);
                    TaskEnd::Keep
                }
                Job::Return => {
                    e.return_step(t, h, task);
                    TaskEnd::Keep
                }
                Job::DogLeaves => e.dog_leaves(t, h),
                Job::ItemFlight => e.item_flight(t, h),
                Job::Streaks => e.streaks_step(t, h),
                Job::ChargeBubbles => e.charge_bubbles(t, h),
                Job::Cloud(k) => e.cloud_step(t, h, k),
                Job::Bolt => e.bolt_step(t, h),
                Job::SprayDrops => e.spray_drops(t, h),
                Job::Turning => e.turning_step(t, h),
                Job::Shell(j) => e.shell_job(t, h, task, j),
                Job::Metamorphosis(j) => e.metamorphosis_job(t, h, j),
                Job::MetamorphosisFirst(j) => e.metamorphosis_first_job(t, h, j),
                Job::Angel(j) => e.angel_job(t, h, j),
                Job::Graviton(j) => e.graviton_job(t, h, task, j),
                Job::DiamondScene => e.diamond_scene(t, h),
                Job::DiamondParts => e.diamond_parts(t, h),
                Job::DiamondTrail => e.diamond_trail(t, h),
                Job::DiamondShards => e.diamond_shards_fly(t, h),
                Job::Kozuka(j) => e.kozuka_job(t, h, j),
                Job::Machine(j) => e.machine_job(t, h, task, j),
                Job::Mind(j) => e.mind_job(t, h, j),
                Job::Hellbiter(j) => e.hellbiter_job(t, h, j),
                Job::Wakizashi(j) => e.wakizashi_job(t, h, j),
                Job::Zanmato(j) => e.zanmato_job(t, h, j),
                Job::VanishScript => {
                    e.vanish_script(t, h);
                    TaskEnd::Keep
                }
                Job::VanishMotes => e.vanish_motes(t, h),
                Job::VanishEnd => {
                    e.vanish_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::BurstsStep => {
                    e.bursts_step(t, h, task);
                    TaskEnd::Keep
                }
                Job::PairEnd => {
                    e.pair_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::TurningEnd => {
                    e.turning_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::SprayEnd => {
                    e.spray_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::SweepEnd => {
                    e.sweep_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::Doll => e.doll_step(t, h),
                Job::DollEnd => {
                    e.doll_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::BulldozeEnd => {
                    e.bulldoze_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::VastEnd => {
                    e.vast_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::LeapEnd => {
                    e.leap_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::BurstMotes(n) => e.burst_motes(t, h, n),
                Job::KarmaBeads => e.karma_beads(t, h),
                Job::KarmaBead(n) => e.karma_bead_step(t, h, n),
                Job::WingGlows => e.wing_glows(t, h),
                Job::SoundsBetween(n) => e.sounds_between(t, h, n),
                Job::WingDust => e.wing_dust(t, h),
                Job::PhotonWingsEnd => {
                    if e.photon_wings_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::Breath => e.breath_step(t, h),
                Job::Haze => e.haze_step(t, h),
                Job::BreathBall(n) => e.breath_ball(t, h, n),
                Job::MeteorBall => e.meteor_ball(t, h),
                Job::Hellfire(j) => e.hellfire_job(t, h, j),
                Job::SummonScene => e.summon_scene(t, h),
                Job::SummonParts => e.summon_parts(t, h),
                Job::ShivaScene => e.shiva_scene(t, h),
                Job::ShivaParts => e.shiva_parts(t, h),
                Job::ShivaSheen => e.shiva_sheen(t, h),
                Job::ShivaFragments => e.shiva_fragments(t, h),
                Job::BahamutScene => e.bahamut_scene(t, h),
                Job::BahamutParts => e.bahamut_parts(t, h),
                Job::BahamutTrails => e.bahamut_trails_step(t, h),
                Job::YojimboScene => e.yojimbo_scene(t, h),
                Job::YojimboParts => e.yojimbo_parts(t, h),
                Job::YojimboPetals => e.yojimbo_petals(t, h),
                Job::YojimboFadeIn => e.yojimbo_fade_in(t, h),
                Job::MagusScene => e.magus_scene(t, h),
                Job::MagusParts => e.magus_parts(t, h),
                Job::MagusLight => e.magus_light(t, h),
                Job::NextZoom(n) => e.next_zoom(t, h, n),
                Job::StoneDust => e.stone_dust(t, h),
                Job::StoneBreathEnd => {
                    if e.stone_breath_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::BodySparks => e.body_sparks(t, h),
                Job::RonsoEnd => {
                    if e.ronso_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::BreathEnd => {
                    if e.breath_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::BurstEnd => {
                    if e.burst_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::Ball(n) => e.ball_step(t, h, n),
                Job::BouncedBalls => e.bounced_balls(t, h),
                Job::BallsEnd => {
                    if e.balls_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::StreaksEnd => {
                    if e.streaks_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::QuakeThrow(n) => e.quake_throw(t, h, n),
                Job::QuakeBlur => e.quake_blur(t, h),
                Job::QuakeEnd => {
                    e.quake_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::PlainEnd => {
                    e.plain_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::GeneauxEnd => {
                    e.geneaux_end(t, h, task);
                    TaskEnd::Keep
                }
                Job::HueShift => e.hue_shift(t, h),
                Job::MotionEnd => {
                    if e.motion_end(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
                Job::SpriteParams => {
                    if let Some(pool) = t.overdrive.as_mut().and_then(|od| od.sprites.as_mut()) {
                        pool.param_flags = 0x0080_0000;
                    }
                    TaskEnd::Keep
                }
                Job::EventTimeline => {
                    if e.event_timeline(t, h) {
                        task.count = 3;
                        task.job = Job::Ending;
                    }
                    TaskEnd::Keep
                }
            }
        });
        // Tasks the jobs added go after the ones that were there.
        let added = std::mem::take(&mut t.frame.tasks);
        tasks.list.extend(added.list);
        t.frame.tasks = tasks;
    }

    /// The parts' frame with the toolkit's callbacks; true with none left.
    pub(super) fn toolkit_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        none
    }

    /// A part's callback.
    pub(super) fn toolkit_callback(
        &mut self,
        f: &mut Frame<Job, Callback>,
        h: &mut Host,
        i: usize,
        c: Callback,
    ) {
        let Some(api) = h.api.as_deref_mut() else { return };
        match c {
            Callback::AllHits => {
                api.set_damage_all(f.targets.attacker, -5, 0);
            }
            Callback::AllHitsPushed => {
                api.set_damage_all(f.targets.attacker, -5, 2);
            }
            Callback::TargetHits => {
                api.set_damage_all(f.targets.attacker, f.parts[i].value as i32, 0);
            }
            Callback::TargetHitsHeld => {
                api.set_damage_all(f.targets.attacker, f.parts[i].value as i32, 8);
            }
            Callback::MouthFollow => {
                let Some(p) = api.element_place(f.targets.attacker_handle, 0x34) else {
                    log::error!("GAP: effect {}: no element place of the attacker's", self.magic);
                    return;
                };
                f.parts[i].offset = [p[0], p[1], p[2], 1.0];
            }
            Callback::WeaponFollow => {
                let weapon = api.weapon_handle(f.targets.attacker, 0);
                let Some(m) = element_frame(api, weapon, 1) else { return no_element(self.magic) };
                f.parts[i].matrix = mul(&m, &rot_z(&IDENTITY, FRAC_PI_2));
                f.parts[i].offset = api.chr_point(weapon, 0xe);
            }
            Callback::WeaponPoint => {
                let weapon = api.weapon_handle(f.targets.attacker, 0);
                let Some(m) = element_frame(api, weapon, 0) else { return no_element(self.magic) };
                f.parts[i].offset = apply4(&m, [0.0, 7.0, 0.0, 1.0]);
            }
            Callback::Mouth => self.mouth_place(f, h, i),
            Callback::FadeOut(n) => {
                let p = &mut f.parts[i];
                p.value = p.value.wrapping_sub(1);
                let c = ((p.value as i32 * 0x1000) / n as i32) as u16;
                p.part.colour = [c; 4];
                if p.value == 0 {
                    p.each_frame = None;
                }
            }
            Callback::ShellFades => {
                f.parts[i].value = 0x3c;
                f.parts[i].each_frame = Some(Callback::FadeOut(0x3c));
            }
            Callback::BodyBright | Callback::BodyAway | Callback::BodyHidden => {
                self.vanish_callback(f, h, i, c)
            }
            Callback::PairFades => self.pair_fades(f, h),
            Callback::ShowBody => api.hide_effect(f.targets.attacker_handle, false),
            Callback::Breath => self.breath_place(f, h, i),
            Callback::AtElement(element) => self.part_on_element(f, h, i, element, [0.0, 0.0, 0.0, 1.0]),
            Callback::GazeOpens => {
                self.part_on_element(f, h, i, 0xe, [300.0, 400.0, 0.0, 1.0]);
                f.parts[i].each_frame = None;
            }
            Callback::ConvergenceMote => self.convergence_mote(f, h, i),
            Callback::BreathStir => self.stir_place(f, h, i),
            Callback::PadShake(n) => {
                let table = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, n);
                api.vibration(7, 0, super::sdk::vibration_bytes(&self.space, table, 0));
                f.parts[i].each_frame = None;
            }
            Callback::PadShakeEntry { table, entry } => {
                let table = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, table);
                api.vibration(7, entry, super::sdk::vibration_bytes(&self.space, table, entry));
                f.parts[i].each_frame = None;
            }
            Callback::GlowFadeStart => {
                f.parts[i].each_frame = Some(Callback::GlowFade);
                f.parts[i].value = 0x1e;
            }
            Callback::ElementOnce => {
                let attacker = f.targets.attacker_handle;
                let place = api.element_place(attacker, 3);
                let (Some(p), Some(m)) = (place, element_frame(api, attacker, 3)) else {
                    return no_element(self.magic);
                };
                f.parts[i].offset = [p[0], p[1], p[2], 1.0];
                f.parts[i].matrix = mul(&m, &rot_z(&IDENTITY, FRAC_PI_2));
                f.parts[i].each_frame = None;
            }
            Callback::ElementAhead { element, ahead } => {
                let local = [ahead as f32, 0.0, 0.0, 1.0];
                let Some(p) = element_point(api, f.targets.attacker_handle, element, local) else {
                    return no_element(self.magic);
                };
                f.parts[i].offset = p;
            }
            Callback::ElementFollow { handle, element } => {
                let Some(p) = api.element_place(handle, element) else { return no_element(self.magic) };
                f.parts[i].offset = [p[0], p[1], p[2], 1.0];
            }
            Callback::ElementPlace { handle, element } => {
                let Some(p) = api.element_place(handle, element) else { return no_element(self.magic) };
                f.parts[i].offset = [p[0], p[1], p[2], 1.0];
                f.parts[i].each_frame = None;
            }
            Callback::TornadoFollow
            | Callback::FollowTarget
            | Callback::TargetHitsRumble
            | Callback::PointElement(_)
            | Callback::VenomDrop
            | Callback::GroundMark(_)
            | Callback::Machine(_)
            | Callback::Mind(_)
            | Callback::Hellbiter(_)
            | Callback::Smoke
            | Callback::Hellfire(_)
            | Callback::CircleSink
            | Callback::KnifeStrikes
            | Callback::StaffPetals
            | Callback::StaffPlace
            | Callback::DepthClear
            | Callback::AtStaff
            | Callback::Shard(_)
            | Callback::TargetHeight
            | Callback::ShadeFade(_)
            | Callback::Feather(_)
            | Callback::CountdownFade
            | Callback::Lift
            | Callback::LiftFade
            | Callback::CameraFront
            | Callback::CameraFrontFade
            | Callback::CameraFrontOf(_)
            | Callback::BeforeCamera(_)
            | Callback::CameraFrontFadeOut
            | Callback::WeaponPlace
            | Callback::BurstBody
            | Callback::BurstShells
            | Callback::WeaponMatrix => {
                log::error!("GAP: effect {}: an overdrive part callback ran outside its driver", self.magic);
            }
            Callback::BlockFalls => match super::heavenly_strike::falls(f.parts[i].frames) {
                Some(way) => f.parts[i].offset[1] += way,
                None => f.parts[i].each_frame = None,
            },
            Callback::ChargeAhead => {
                if f.parts[i].frames == 0 {
                    let handle = f.targets.attacker_handle;
                    let Some(api) = h.api.as_deref() else { return };
                    match api.element_place(handle, 6) {
                        Some(p) => f.parts[i].offset = [p[0], p[1], p[2], 1.0],
                        None => {
                            log::error!("GAP: effect {}: the attacker's body has no place yet", self.magic)
                        }
                    }
                    f.parts[i].turn[1] = super::overdrives::turned(api.chr_facing(handle));
                    f.parts[i].origin[2] = -30.0;
                }
            }
            Callback::ChargeThrough => {
                let facing = h.api.as_deref().map_or(0.0, |a| a.chr_facing(f.targets.attacker_handle));
                let n = f.targets.slots.len();
                // (The parts on the targets are the ones after its own.)
                for p in f.parts.iter_mut().skip(1).take(n) {
                    p.turn[1] = super::charge::through(facing);
                }
            }
            Callback::GlowFade => {
                let p = &mut f.parts[i];
                p.value = p.value.wrapping_sub(1);
                let c = ((p.value as i32 * 0x1000) / 0x1e) as u16;
                p.part.colour = [c; 4];
                if p.value == 0 {
                    p.each_frame = None;
                }
            }
        }
    }

    /// A light ramp's frame (10001c50): its delay counts down by the frame's ticks; then its frames left do, the
    /// level is the ramp's point between `from` (all frames left) and `to` (none): the scene's colour
    /// multipliers, the light colour and the fog limit; the colour offsets ramp too when it has them. At the end
    /// the task goes.
    fn light_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let ticks = i32::from(h.ticking);
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        let l = &mut t.lights[n];
        if l.delay > 0 {
            l.delay -= ticks;
            return TaskEnd::Keep;
        }
        l.left = (l.left - ticks).max(0);
        let k = l.left as f32 / l.frames as f32;
        let r = 1.0 - k;
        let c: [f32; 4] = std::array::from_fn(|i| l.to[i] * r + l.from[i] * k);
        let l = *l;
        api.set_colour_mul(c);
        set_light(t, api, c);
        if l.offsets {
            let span = l.frames - l.left;
            let c: [i32; 4] = std::array::from_fn(|i| {
                (span * i32::from(l.offsets_to[i]) + i32::from(l.offsets_from[i]) * l.left) / l.frames
            });
            api.set_colour_add(c);
        }
        if l.left < 1 { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// A light ramp (10001b90): from `from` to `to` (each at least 0.01) over `frames` after `delay`.
    pub(super) fn add_light(&mut self, t: &mut Toolkit, from: f32, to: f32, frames: i32, delay: i32) {
        let from = if from <= 0.0 { 0.01 } else { from };
        let to = if to <= 0.0 { 0.01 } else { to };
        t.lights.push(Light {
            from: [from, from, from, 1.0],
            to: [to, to, to, 1.0],
            offsets_from: [0; 4],
            offsets_to: [0; 4],
            offsets: false,
            delay,
            left: frames,
            frames,
        });
        let n = t.lights.len() - 1;
        t.frame.tasks.add(1, Job::Light(n));
    }

    /// A part's sound sequence over the file's event list `events`. (The particle group's bind and the
    /// instance over the work buffer, 10001fa0 / 10001a60, are the load's.)
    fn sdk_sound(&self, events: u32) -> SoundSeq {
        SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() }
    }

    /// Demi's set-up (10001460): both parts at the targets' centre — the first target's option point 0x11 for
    /// the characters the file lists, else the centre at the first target's ground less 40 — the first part's
    /// frame 30 landing the hits; the sounds of the attackers the file lists are their own; the scene brightened
    /// over 8 frames and back over 16 after 80; the colour transform on; the parts task.
    fn demi_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &t.frame;
        let mut centre = [0.0f32; 3];
        for i in 0..f.targets.slots.len() {
            let p = api.chr_position(f.targets.handle(i as i32));
            for k in 0..3 {
                centre[k] += p[k];
            }
        }
        let n = f.targets.slots.len() as f32;
        let mut place = [centre[0] / n, centre[1] / n, centre[2] / n];
        let first = f.targets.slots.first().copied().unwrap_or(0xff);
        let lay = t.layout;
        let y = if listed(self, lay.point_ids, api.chr_id(first)) {
            let handle = f.targets.handle(0);
            let p = api.chr_point(handle, 0x11);
            place = [p[0], p[1], p[2]];
            p[1]
        } else {
            api.chr_ground(f.targets.handle(0)) - self.file_f32(lay.ground_drop)
        };
        let events = if listed(self, lay.own_ids, api.chr_id(f.targets.attacker)) {
            lay.own_sounds
        } else {
            lay.sounds
        };
        let scale = self.file_f32(lay.scale);
        let mut a = self.start_sdk_part(h, 0, scale, 0x1e, Some(Callback::AllHits));
        a.offset[..3].copy_from_slice(&[place[0], y, place[2]]);
        t.frame.sounds.push(self.sdk_sound(events));
        a.sounds = Some(t.frame.sounds.len() - 1);
        let mut b = self.start_sdk_part(h, 1, scale, 0, None);
        b.offset[..3].copy_from_slice(&[place[0], y, place[2]]);
        t.frame.parts.push(a);
        t.frame.list_part(0);
        t.frame.parts.push(b);
        t.frame.list_part(1);
        let (low, high) = (self.file_f32(lay.light_low), self.file_f32(lay.light_high));
        self.add_light(t, low, high, 8, 0);
        self.add_light(t, high, low, 0x10, 0x50);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// A part over a target, at its option point 0x11: `record` of the group, its hits (with `hits`) on its frame
    /// `at`.
    #[allow(clippy::too_many_arguments)]
    fn target_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        target: usize,
        record: u32,
        delay: i32,
        at: i32,
        hits: bool,
    ) -> SdkPart<Callback> {
        let scale = self.file_f32(t.layout.scale);
        let mut p = self.start_sdk_part(h, record, scale, at, hits.then_some(Callback::TargetHits));
        p.delay = delay;
        let handle = t.frame.targets.handle(target as i32);
        if let Some(api) = h.api.as_deref_mut() {
            p.offset = api.chr_point(handle, 0x11);
        }
        p.offset[3] = 1.0;
        p.value = u32::from(t.frame.targets.slots[target]);
        p
    }

    /// The part into the parts' list, with the file's sound events when asked.
    fn list_target_part(&mut self, t: &mut Toolkit, p: SdkPart<Callback>, sounds: bool) {
        self.list_part_with_sounds(t, p, if sounds { t.layout.sounds } else { 0 });
    }

    /// The part into the parts' list, with the sound events at `sounds` (0: none).
    fn list_part_with_sounds(&mut self, t: &mut Toolkit, mut p: SdkPart<Callback>, sounds: u32) {
        if sounds != 0 {
            t.frame.sounds.push(self.sdk_sound(sounds));
            p.sounds = Some(t.frame.sounds.len() - 1);
        }
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
    }

    /// The Potion's set-up: a part per target (the group's first record), 15 frames apart, its frame `hit_frame`
    /// landing that target's hits, each with its sound events; the parts task.
    fn potion_set_up(&mut self, t: &mut Toolkit, h: &mut Host, hit_frame: i32) {
        for i in 0..t.frame.targets.slots.len() {
            let p = self.target_part(t, h, i, 0, 15 * i as i32, hit_frame, true);
            self.list_target_part(t, p, true);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// Cure's set-up: a part per target from frame 8, 15 frames apart, its frame 18 landing that target's hits; the
    /// scene dimmed to a half over 8 frames and back over 16 once the last part is 17 frames in.
    fn cure_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let n = t.frame.targets.slots.len();
        for i in 0..n {
            let p = self.target_part(t, h, i, 0, 8 + 15 * i as i32, 0x12, true);
            self.list_target_part(t, p, true);
        }
        self.add_light(t, 1.0, 0.5, 8, 0);
        self.add_light(t, 0.5, 1.0, 0x10, 15 * n as i32 + 0x11);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// Life's set-up: two parts per target, 15 frames apart: the feather from above (90 over the ground, twice as
    /// tall, with the sounds) and, 22 frames later, the light at the ground whose start lands the target's hits.
    fn life_set_up(&mut self, t: &mut Toolkit, h: &mut Host, dimmed: Option<(u32, u32)>) {
        let n = t.frame.targets.slots.len();
        // The dimmed pair's: the light's own size, a single target's sounds.
        let light_scale = dimmed.map(|(scale, _)| self.file_f32(scale));
        let sounds = match dimmed {
            Some((_, one)) if n == 1 => one,
            _ => t.layout.sounds,
        };
        for i in 0..n {
            let handle = t.frame.targets.handle(i as i32);
            let ground = h.api.as_deref_mut().map_or(0.0, |api| api.chr_position(handle)[1]);
            let delay = 15 * i as i32;
            let mut feather = self.target_part(t, h, i, 1, delay, 0, false);
            feather.offset[1] = ground - 90.0;
            feather.part.place[9] *= 2.0;
            feather.value = 0;
            self.list_part_with_sounds(t, feather, sounds);
            let mut light = self.target_part(t, h, i, 0, delay + 0x16, 0, true);
            if let Some(scale) = light_scale {
                size_part(&mut light, scale);
            }
            light.offset[1] = ground - 6.0;
            self.list_target_part(t, light, false);
        }
        if dimmed.is_some() {
            self.dim_scene(t, h, [0.33; 3], 15 * n as i32 + 0x1f);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// The scene to `to` over 8 frames, back over 16 from frame `back`.
    pub(super) fn dim_scene(&mut self, t: &mut Toolkit, h: &mut Host, to: [f32; 3], back: i32) {
        self.add_light(t, 1.0, to[2], 8, 0);
        self.add_light(t, to[2], 1.0, 0x10, back);
        let n = t.lights.len();
        t.lights[n - 2].to[..3].copy_from_slice(&to);
        t.lights[n - 1].from[..3].copy_from_slice(&to);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
    }

    /// [`Over`]'s set-up: 0010 and 0014's 10001370; 0032, 0040, 0046, 0050, 0217, 0219 and 0231's 10001370; 0112's
    /// 10001470; 0120's 10001470; 0121's 10002ec0; 0127's 10002d30; 0105's 10003130; 0233's 10001370; 0104's,
    /// 0126's and 0128's 10001460.
    fn over_set_up(&mut self, t: &mut Toolkit, h: &mut Host, over: Over) {
        let n = t.frame.targets.slots.len();
        let on: Vec<usize> = match over.whom {
            Whom::First => vec![0],
            Whom::Each => (0..n).collect(),
            Whom::EachHit => {
                let attacker = t.frame.targets.attacker;
                let Some(api) = h.api.as_deref_mut() else { return };
                // (A slot the list does not hold is the first, as the file has it.)
                let slots = &t.frame.targets.slots;
                let hits = api.target_random_list(attacker);
                hits.iter().map(|s| slots.iter().position(|k| k == s).unwrap_or(0)).collect()
            }
        };
        let sounds = if n == 1 && over.one_sounds != 0 { over.one_sounds } else { t.layout.sounds };
        for (i, &target) in on.iter().enumerate() {
            if target >= n {
                return;
            }
            let slot = t.frame.targets.slots[target];
            let in_the_air = over.air_record != 0
                && h.api.as_deref().is_some_and(|api| {
                    super::lunge::IN_THE_AIR.contains(&api.chr_id(slot)) || api.height_mode(slot) != 0
                });
            let record = if in_the_air { over.air_record } else { 0 };
            let mut p = self.target_part(t, h, target, record, 15 * i as i32, over.hit_frame, true);
            if over.whom == Whom::First {
                p.at_frame = Some(Callback::AllHits);
            }
            let handle = t.frame.targets.handle(target as i32);
            let Some(api) = h.api.as_deref_mut() else { return };
            match over.place {
                Place::Overhead(lower) => p.offset[1] += lower,
                Place::Ground(lower) => p.offset[1] = api.chr_ground(handle) + lower,
                Place::AboveGround(lower) => {
                    p.offset[1] += lower;
                    let ground = api.chr_ground(handle);
                    if ground < p.offset[1] {
                        p.offset[1] = ground - 0.5;
                    }
                }
                Place::Flare => {
                    let id = api.chr_id(slot);
                    if matches!(id, 0x1077 | 0x1158..=0x115a) {
                        p.offset[1] = api.chr_ground(t.frame.targets.attacker_handle);
                    } else if !matches!(id, 0x1088 | 0x1089 | 0x108c) {
                        p.offset[1] = api.chr_ground(handle);
                    }
                    p.offset[1] -= 0.5;
                }
                Place::Behind { up, back } => {
                    let at = api.chr_position(handle);
                    p.offset = [at[0], at[1] - up, at[2], 1.0];
                    p.origin[2] = -back;
                }
                Place::Chest => {
                    let at = api.chr_position(handle);
                    let half = api.body_scale(handle)[1] * api.chr_model_height(handle) * 0.5;
                    p.offset = [at[0], api.chr_point(handle, 6)[1] - half + 3.0, at[2], 1.0];
                }
                Place::Face => {
                    if crate::battle::records::is_monster_slot(usize::from(t.frame.targets.slots[target])) {
                        p.offset = api.chr_point(handle, 0x10);
                        p.offset[3] = 1.0;
                    } else {
                        let at = api.chr_position(handle);
                        p.offset = [at[0], api.chr_point(handle, 6)[1] - 2.0, at[2], 1.0];
                    }
                    p.turn[0] = f32::from_bits(0xbe86_0a92);
                }
            }
            if over.shakes && !crate::battle::records::is_monster_slot(usize::from(t.frame.targets.attacker))
            {
                p.each_frame = Some(Callback::PadShake(0));
            }
            if over.turned {
                p.turn[1] = super::overdrives::turned(api.chr_facing(handle));
            }
            if over.by_height {
                let tall = api.body_scale(handle)[1] * api.chr_model_height(handle) / 17.0;
                let scale = self.file_f32(t.layout.scale);
                size_part(&mut p, if 1.0 > tall { 1.0 } else { tall.min(3.0) } * scale);
            }
            self.list_part_with_sounds(t, p, sounds);
        }
        if let Some(dim) = over.dim {
            self.dim_scene(t, h, dim.to, dim.a_target * n as i32 + dim.back);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// [`Ice`]'s set-up: 0084's 10001430, 0085's 100031d0, 0092's 10001430, 0093's 10003250, 0100's 100013e0,
    /// 0101's 10002fa0. It ends when its parts, its light and its tint are done.
    fn ice_set_up(&mut self, t: &mut Toolkit, h: &mut Host, ice: Ice) {
        let Some(&first) = t.frame.targets.slots.first() else { return };
        let (attacker, handle) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let Some(api) = h.api.as_deref() else { return };
        let in_the_air = super::lunge::IN_THE_AIR.contains(&api.chr_id(first)) || api.height_mode(first) != 0;
        let turn = if ice.turned { super::overdrives::turned(api.chr_facing(attacker)) } else { 0.0 };
        let point = api.chr_point(handle, 0x11);
        let ground = api.chr_ground(handle) - 0.5;
        for part in if in_the_air { ice.air } else { ice.ground } {
            let scale = self.file_f32(part.scale);
            let hits = part.hit_frame.map(|_| Callback::AllHits);
            let mut p = self.start_sdk_part(h, part.record, scale, part.hit_frame.unwrap_or(0), hits);
            p.delay = part.delay;
            p.draw_hook = part.hook;
            p.turn[1] = turn;
            p.offset = [point[0], if part.on_ground { ground } else { point[1] }, point[2], 1.0];
            self.list_target_part(t, p, part.sounds);
        }
        if let Some(to) = ice.tint {
            t.flashes.push(super::party_skills::Flash::new(0, to, [0x20, 0xc, 0x10, 0x3a]));
            t.frame.tasks.add(0, Job::Flash(0));
        }
        self.dim_scene(t, h, ice.light, ice.back);
        t.frame.tasks.add(0, Job::LitParts);
    }

    /// The target of each hit, in a random order that gives every target its hits (0680's 10001ee0, 0681's 10001080).
    pub(super) fn hits_shuffled(&self, t: &Toolkit, h: &mut Host) -> Vec<usize> {
        let targets = &t.frame.targets;
        let total = targets.total_hits.max(0) as usize;
        if targets.slots.len() < 2 {
            return vec![0; total];
        }
        let mut left: Vec<i32> = targets.hits.iter().map(|hits| hits[0]).collect();
        let mut order = Vec::with_capacity(total);
        for _ in 0..total {
            let each = left.iter().enumerate();
            let pool: Vec<usize> =
                each.flat_map(|(i, &n)| std::iter::repeat_n(i, n.max(0) as usize)).collect();
            let r = h.api.as_deref_mut().map_or(0, |api| api.effect_random());
            let Some(&i) = pool.get(r as usize % pool.len().max(1)) else { break };
            left[i] -= 1;
            order.push(i);
        }
        order
    }

    /// 0680's 100013e0, 0681's 10003220, 0413's 10002cb0, 0440's 10002ca0.
    fn ice_each_set_up(&mut self, t: &mut Toolkit, h: &mut Host, ice: Ice, step: i32, motions: Option<u32>) {
        if t.frame.targets.slots.is_empty() {
            return;
        }
        let mut delay = 0;
        for i in self.hits_shuffled(t, h) {
            let against = h.api.as_deref().map_or(0.0, |api| api.chr_facing(t.frame.targets.attacker_handle));
            let turn = if ice.turned {
                super::overdrives::turned(against)
            } else {
                self.reel_random(h, std::f32::consts::PI)
            };
            let size = self.reel_unit(h, 0.2) + 1.0;
            let (slot, handle) = (t.frame.targets.slots[i], t.frame.targets.handle(i as i32));
            let Some(api) = h.api.as_deref() else { return };
            let in_the_air =
                super::lunge::IN_THE_AIR.contains(&api.chr_id(slot)) || api.height_mode(slot) != 0;
            let point = api.chr_point(handle, 0x11);
            let ground = api.chr_ground(handle) - 0.5;
            for part in if in_the_air { ice.air } else { ice.ground } {
                let scale = self.file_f32(part.scale) * size;
                let hits = part.hit_frame.map(|_| Callback::TargetHits);
                let mut p = self.start_sdk_part(h, part.record, scale, part.hit_frame.unwrap_or(0), hits);
                p.delay = delay + part.delay;
                p.draw_hook = part.hook;
                p.turn[1] = turn;
                p.offset = [point[0], if part.on_ground { ground } else { point[1] }, point[2], 1.0];
                p.value = u32::from(slot);
                self.list_target_part(t, p, part.sounds);
            }
            if let Some(to) = ice.tint {
                let flash = super::party_skills::Flash::new(i as i32, to, [0x20, delay + 0xc, 0x10, 0x3a]);
                t.flashes.push(flash);
                t.frame.tasks.add(0, Job::Flash(t.flashes.len() - 1));
            }
            delay += step;
        }
        self.dim_scene(t, h, ice.light, delay + ice.back);
        if let Some(list) = motions {
            self.close_after(t, list, delay - step);
            t.frame.tasks.add(0, Job::ClosingParts);
        } else {
            t.frame.tasks.add(0, Job::LitParts);
        }
    }

    /// The attacker's closing motions at `list` once the last part starts: its first entry waits those frames, or
    /// is left out when there are none.
    pub(super) fn close_after(&mut self, t: &mut Toolkit, list: u32, wait: i32) {
        self.space.set_u32(list + 4, wait as u32);
        t.motions = super::geneaux::motions(t, if wait > 0 { list } else { list + 8 });
    }

    /// 0442's 100027f0: Demi's two parts for every hit in all, 75 frames apart, each pair up to 10 off the targets'
    /// middle; every hit of the frame's on the first part's frame 30; the scene brightened until the last is over.
    fn demi_each_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(api) = h.api.as_deref() else { return };
        let targets = &t.frame.targets;
        let n = targets.slots.len();
        let Some(&first) = targets.slots.first() else { return };
        let mut amid = [0.0f32; 3];
        for i in 0..n {
            let p = api.chr_position(targets.handle(i as i32));
            amid = std::array::from_fn(|c| amid[c] + p[c]);
        }
        let mut amid = amid.map(|v| v / n as f32);
        let handle = targets.handle(0);
        if listed(self, HIGH_BODIES, api.chr_id(first)) {
            let p = api.chr_point(handle, 0x11);
            amid = [p[0], p[1], p[2]];
        } else {
            amid[1] = api.chr_ground(handle) - 40.0;
        }
        let turn = super::overdrives::turned(api.chr_facing(targets.attacker_handle));
        let mut at = amid;
        let mut delay = 0;
        for _ in 0..targets.total_hits.max(0) {
            let size = self.reel_unit(h, 0.2) + 1.0;
            let scale = self.file_f32(t.layout.scale) * size;
            for (record, frame, hits) in [(0, 0x1e, Some(Callback::AllHits)), (1, 0, None)] {
                let mut p = self.start_sdk_part(h, record, scale, frame, hits);
                p.delay = delay;
                p.offset = [at[0], at[1], at[2], 1.0];
                p.turn[1] = turn;
                self.list_target_part(t, p, record == 0);
            }
            let x = self.reel_random(h, 10.0);
            let y = self.reel_unit(h, 10.0);
            let z = self.reel_random(h, 10.0);
            at = [amid[0] + x, amid[1] - y, amid[2] + z];
            delay += 0x4b;
        }
        self.close_after(t, 0x1000_6730, delay - 0x4b);
        self.dim_scene(t, h, [1.5; 3], delay + 5);
        t.frame.tasks.add(0, Job::ClosingParts);
    }

    /// 0444's 10002a10: a flare for every hit, 35 frames apart, half over the ground under its target (over the option
    /// point of some bodies high up), landing one hit of it; the scene reddened.
    fn flare_each_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        if t.frame.targets.slots.is_empty() {
            return;
        }
        let mut delay = 0;
        for i in self.hits_shuffled(t, h) {
            let size = self.reel_unit(h, 0.2) + 1.0;
            let scale = self.file_f32(t.layout.scale) * size;
            let (slot, handle) = (t.frame.targets.slots[i], t.frame.targets.handle(i as i32));
            let Some(api) = h.api.as_deref() else { return };
            let turn = super::overdrives::turned(api.chr_facing(t.frame.targets.attacker_handle));
            let mut at = api.chr_point(handle, 0x11);
            if !listed(self, HIGH_BODIES, api.chr_id(slot)) {
                at[1] = api.chr_ground(handle);
            }
            let mut p = self.start_sdk_part(h, 0, scale, 0x1e, Some(Callback::TargetHits));
            p.delay = delay;
            p.offset = [at[0], at[1] - 0.5, at[2], 1.0];
            p.turn[1] = turn;
            p.value = u32::from(slot);
            self.list_target_part(t, p, true);
            delay += 0x23;
        }
        self.close_after(t, 0x1000_6618, delay - 0x23);
        self.dim_scene(t, h, [0.45, 0.33, 0.33], delay + 0x1e);
        t.frame.tasks.add(0, Job::ClosingParts);
    }

    /// 0494's 10002550.
    fn blizzard_each_set_up(&mut self, t: &mut Toolkit, h: &mut Host, motions: u32) {
        if t.frame.targets.slots.is_empty() {
            return;
        }
        let mut delay = 0;
        for i in self.hits_shuffled(t, h) {
            let size = self.reel_unit(h, 0.2) + 1.0;
            let mut p = self.target_part(t, h, i, 0, delay, 0x12, true);
            size_part(&mut p, self.file_f32(t.layout.scale) * size);
            self.list_target_part(t, p, true);
            delay += 0xf;
        }
        self.close_after(t, motions, delay - 0xf);
        t.frame.tasks.add(0, Job::ClosingParts);
    }

    /// 0103's set-up (10003380): its two parts where the targets' places average, the first landing every hit on its
    /// frame 30; the scene up to one and a half over 8 frames, back over 16 from frame 80.
    fn middle_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(api) = h.api.as_deref() else { return };
        let targets = &t.frame.targets;
        let n = targets.slots.len();
        let mut amid = [0.0f32; 3];
        for i in 0..n {
            let p = api.chr_position(targets.handle(i as i32));
            amid = std::array::from_fn(|c| amid[c] + p[c]);
        }
        let amid = amid.map(|v| v / n as f32);
        let scale = self.file_f32(t.layout.scale);
        let mut first = self.start_sdk_part(h, 0, scale, 0x1e, Some(Callback::AllHits));
        first.offset[..3].copy_from_slice(&amid);
        self.list_target_part(t, first, true);
        let mut second = self.start_sdk_part(h, 1, scale, 0, None);
        second.offset[..3].copy_from_slice(&amid);
        self.list_target_part(t, second, false);
        self.add_light(t, 1.0, 1.5, 8, 0);
        self.add_light(t, 1.5, 1.0, 0x10, 0x50);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// 0054's set-up (10001370): a part over the attacker with the sounds, 20 frames on one over the first target.
    fn handed_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let scale = self.file_f32(t.layout.scale);
        let Some(api) = h.api.as_deref() else { return };
        let from = api.chr_position(t.frame.targets.attacker_handle);
        let to = api.chr_position(t.frame.targets.handle(0));
        let mut a = self.start_sdk_part(h, 0, scale, 0, None);
        a.offset = [from[0], from[1] - 12.0, from[2], 1.0];
        self.list_target_part(t, a, true);
        let mut b = self.start_sdk_part(h, 1, scale, 0, None);
        b.delay = 0x14;
        b.offset = [to[0], to[1] - 12.0, to[2], 1.0];
        self.list_target_part(t, b, false);
        t.frame.tasks.add(0, Job::Parts);
    }

    /// Blizzard's set-up: a part for each hit of each target, 15 frames apart, its frame 18 landing that target's
    /// hits, each with its sound events; the parts task.
    fn blizzard_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        let mut delay = 0;
        for i in 0..t.frame.targets.slots.len() {
            for _ in 0..t.frame.targets.hits[i][0] {
                let p = self.target_part(t, h, i, 0, delay, 0x12, true);
                self.list_target_part(t, p, true);
                delay += 15;
            }
        }
        t.frame.tasks.add(0, Job::Parts);
    }

    /// 0176's set-up: a part at the attacker's mouth (its element 0x34, followed every frame) with the sound events,
    /// and, from frame 23, one on the first target (2 over its option point 6, 2 back along its turn) whose start
    /// lands the hits; both turned as the attacker and the target lie; the attacker's motion.
    fn spit_set_up(&mut self, t: &mut Toolkit, h: &mut Host) {
        use std::f32::consts::{PI, TAU};
        // (The file's own three quarters of a turn.)
        const QUARTERS: f32 = 4.712_389;
        let wrap = |a: f32| {
            if a > PI {
                a - TAU
            } else if a < -PI {
                a + TAU
            } else {
                a
            }
        };
        let scale = self.file_f32(t.layout.scale);
        let mut mouth = self.start_sdk_part(h, 0, scale, 0, None);
        let scale = self.file_f32(0x1000_42f0);
        let mut hit = self.start_sdk_part(h, 1, scale, 0, Some(Callback::AllHits));
        hit.delay = 0x17;
        let Some(api) = h.api.as_deref_mut() else { return };
        let attacker = t.frame.targets.attacker_handle;
        let from = api.chr_position(attacker);
        mouth.offset = [from[0], from[1], from[2], 1.0];
        mouth.turn[1] = wrap(QUARTERS - api.chr_facing(attacker));
        mouth.each_frame = Some(Callback::MouthFollow);
        let target = t.frame.targets.handle(0);
        let to = api.chr_position(target);
        let y = api.chr_point(target, 6)[1] - 2.0;
        hit.offset = [to[0], y, to[2], 1.0];
        hit.origin[2] = -2.0;
        let (dx, dy, dz) = (to[0] - from[0], y - from[1], to[2] - from[2]);
        let away = f64::from(dz * dz + dx * dx).sqrt();
        hit.turn[1] = wrap(wrap(QUARTERS - f64::from(dz).atan2(f64::from(dx)) as f32) + PI);
        mouth.turn[0] = f64::from(dy).atan2(away) as f32;
        self.list_target_part(t, mouth, true);
        self.list_target_part(t, hit, false);
        t.frame.tasks.add(0, Job::MotionParts);
    }

    /// Its attacker's motion (0xb2), ended once it is over; true from then on. `step` is 0 before it, 1 while it
    /// plays, 2 after.
    fn spit_motion(&mut self, t: &mut Toolkit, h: &mut Host, step: &mut i32) -> bool {
        let Some(api) = h.api.as_deref_mut() else { return true };
        let attacker = t.frame.targets.attacker;
        match *step {
            0 => {
                api.effect_motion(attacker, 0xb2);
                *step = 1;
            }
            1 if api.motion_check(attacker) != 0 => {
                api.end_motion(attacker, 0);
                *step = 2;
            }
            _ => {}
        }
        *step == 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The items' and small spells' files load, hold their part records, and their sizes are where the layouts say.
    #[test]
    fn the_small_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let small = [
            10, 14, 32, 40, 46, 48, 50, 54, 84, 85, 92, 93, 100, 101, 103, 104, 105, 112, 116, 117, 120, 121,
            126, 127, 128, 217, 219, 229, 231, 233, 413, 440, 442, 444, 492, 494, 619, 675, 680, 681,
        ];
        for magic in small {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let (lay, _) = layout(magic).unwrap();
            let parts = match lay.kind {
                Kind::LifeDimmed { .. } | Kind::Middle | Kind::Handed => 2,
                _ => 1,
            };
            let list = e.space.u32(e.group + 0x10);
            if let Kind::Ice(ice) | Kind::IceEach(ice, ..) = lay.kind {
                for part in ice.ground.iter().chain(ice.air) {
                    assert_ne!(
                        e.space.u32(list + 4 * part.record),
                        0,
                        "{magic}: part record {}",
                        part.record
                    );
                    assert!((0.1..0.5).contains(&e.space.f32(part.scale)), "{magic}");
                    // Its own draw's model is a model.
                    let Some(hook) = part.hook else { continue };
                    let record = e.space.u32(e.group + 0x14) + hook.model * 0x20;
                    assert_ne!(e.space.u32(record + 0x1c), 0, "{magic}: model {}", hook.model);
                }
            }
            for k in 0..parts {
                assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
            }
            let scale = e.space.f32(lay.scale);
            assert!((0.02..0.5).contains(&scale), "{magic}: size {scale}");
            // Its sound list: whole entries (kind 0 to 5), ended by a 5.
            for list in [
                lay.sounds,
                match lay.kind {
                    Kind::Over(o) => o.one_sounds,
                    Kind::LifeDimmed { one_sounds, .. } => one_sounds,
                    _ => 0,
                },
            ] {
                if list != 0 {
                    let end = (0..32).find(|k| e.space.u32(list + 12 * k) == 5);
                    assert!(end.is_some(), "{magic}: the sound list {list:#x} has no end");
                }
            }
        }
    }
}
