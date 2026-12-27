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
//! (magic_0397), Spiral Cut (magic_0390), Slice & Dice (magic_0391), Energy Rain (magic_0392).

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
    /// Spiral Cut under water (magic_0447, the command's second effect).
    SpiralCutWater,
    SliceDice,
    EnergyRain,
    /// 0367 (Baaj Temple, bjyt0400): an event effect on the toolkit; sparks at the actor's hands as it strikes
    /// (its motion's frames 2 and 8), two parts on the element its option point 2 hangs on, a glow, a fire.
    FlintSparks,
    /// 0479 (Baaj Temple, bjyt0400): the door blown in, the one part record from its start for each of four
    /// cuts ([`super::event_effects_bsil`]); no actor.
    DoorBlast,
    /// 0480 (Baaj Temple, after bjyt04_01's battle): five parts before actor 0, the scene's lights turned and
    /// dimmed (their ramps, put back at the end).
    TempleLights,
    /// The defeat Sin itself brings (magic_0671): one picture before the camera until the game over lets it go.
    SinsVictory,
    /// 0318 (the salvage ship, after the battle with return mode 0x10504): no timeline; two parts at the actor,
    /// its motion sequence (the character engine's) and a sound sequence following it; at frame 0x98 of the
    /// first part its body fades out.
    SalvageReturn,
    /// 0252 (mihn02_00): a part before the attacker after 30 frames (it then fades out), the attacker's motion
    /// sequence and the part's sounds; at the end the attacker hidden (0x3b8).
    FadeAway,
    /// 0672 (znkd0801, after the Sinspawn Ammes battle): on the actor's body the HSV pass, its hue, saturation
    /// and value shifted over 80 frames, a texture shell drawn over it (in over 60 frames, out over 500), parts
    /// spawned around it every 5–10 frames, a white flash; its motion sequence (the character engine's).
    HueFade,
    /// 0673 (znkd0900, after the battle on the highway: Sin's pull; [`super::sins_pull`]): two timelines, parts
    /// lifted and fading, flashes, shakes, blur ramps, a radial-blur zoom, debris from the actor's body.
    SinsPull,
    /// 0260 (slik02_00): a part before the attacker, then five shots from just before it to its first target,
    /// each trailing 64 sprites along its last 32 places, a part where each lands (the first's: every target's
    /// hits and sounds); the attacker's motion sequence; the part's sounds.
    TrailShots,
    /// Blitz Ace (magic_0393; [`super::blitz_ace`]): the ball from the partner (or juggled alone), the reel
    /// window, the kick and its flight into the target.
    BlitzAce,
    /// Wakka's reels (magic_0565 and its language variants 0691 / 0693 / 0695 / 0697, each with its special
    /// variant, 0644 and the next number; [`super::reels`]): the reel game, then each result's attack.
    Reels,
    /// 0267 (slik1100, after the battle with Echuilles) and 0266, its Blender ([`super::echuilles`]).
    EchuillesEnd,
    Blender,
    /// 0249 (klyt0100, after the battle with Geneaux; [`super::kilika`]).
    KilikaAfter,
    Karma,
    PhotonWings,
    /// 0303 (cdsp0700, after the battle with Tros; [`super::tros_end`]).
    TrosEnd,
    /// 0253 (mihn02_00, the Chocobo Eater's death; [`super::eater_death`]).
    EaterDeath,
    /// 0245 Sigh and Toxic Cloud ([`super::sigh`]).
    Sigh,
    /// 0250 and 0251, the Chocobo Eater's Thwacks ([`super::thwack`]).
    Thwack,
    /// 0246, 0247 and 0248 (Geneaux's Venom, Staccato and Transform; [`super::geneaux`]).
    VenomShot,
    StaccatoSprays,
    Transform,
    /// 0199 (the piranhas' Gnaw; [`super::lunge`]).
    Gnaw,
    /// 0311 (the Bomb's Self Destruct) and 0508 (Kimahri's Jump).
    SelfDestruct,
    Jump,
    /// 0304 and 0568, Ifrit's summoning ([`super::ifrit_summon`]).
    IfritSummon,
    IfritFoeSummon,
    IfritShort,
    /// 0162 and 0586, Shiva's ([`super::shiva_summon`]).
    ShivaSummon,
    ShivaFoeSummon,
    ShivaShort,
    /// 0168 and 0587, Bahamut's ([`super::bahamut_summon`]).
    BahamutSummon,
    BahamutFoeSummon,
    BahamutShort,
    /// 0430 and 0588, Yojimbo's ([`super::yojimbo_summon`]).
    YojimboSummon,
    YojimboFoeSummon,
    YojimboShort,
    /// 0511 and 0589, the Magus Sisters' ([`super::magus_summon`]).
    MagusSummon,
    MagusFoeSummon,
    MagusShort,
    /// 0307 and 0605, Ifrit's Hellfire ([`super::hellfire`]).
    Hellfire,
    /// 0563 and 0612, that of Belgemine's Ifrit.
    HellfireFoe,
    /// 0305, Ifrit's Meteor Strike ([`super::meteor_strike`]).
    MeteorStrike,
    /// 0417, Kimahri's Stone Breath ([`super::stone_breath`]), and 0419, his Self-Destruct ([`super::lunge`]).
    StoneBreath,
    RonsoSelfDestruct,
    /// 0298 (the Ochu's Earthquake).
    Earthquake,
    /// 0149, 0182, 0189 and 0288 ([`super::monster_moves`]).
    SonicWings,
    SonicBoom,
    SonicWave,
    Crane,
    /// 0166, 0308, 0435 and 0564 ([`super::aeon_returns`]).
    AeonReturn,
    /// The thrown items, on one target and on several ([`super::throw`]).
    ThrowOne,
    ThrowSeveral,
    /// 0052 and 0064, 0053 and 0065 ([`super::party_skills`]).
    Threaten,
    Provoke,
    /// 0055 and 0067 ([`super::bribe`]).
    Bribe,
    /// 0132 to 0135, Drain and Osmose, 0347 and 0491, their Furies ([`super::drain`]).
    Drain,
    /// 0018 and 0019 ([`super::spare_change`]).
    SpareChange,
    /// 0009 Lancet ([`super::lancet`]).
    Lancet,
    /// 0284 to 0287, the Oblitzerator's balls ([`super::balls`]).
    Balls,
    /// 0243 Nautilus Charge ([`super::charge`]).
    Charge,
    /// 0338 and 0377 ([`super::foe_spells`]).
    Spatter,
    Smoke,
    /// 0174, 0299 and 0475 ([`super::foe_waves`]); 0177, 0180 and 0474 (0338's file), 0200 ([`super::lunge`]).
    Sweep,
    Wave,
    Vast,
    /// Event effects ([`super::event_toolkit`]).
    Vanish,
    ShellEnd,
    /// 0350 ([`super::metamorphosis`]) and 0348 ([`super::metamorphosis_first`]).
    Metamorphosis,
    MetamorphosisFirst,
    /// 0205 ([`super::angel_life`]).
    AngelLife,
    /// 0431, Yojimbo's Kozuka ([`super::kozuka`]).
    Kozuka,
    /// 0432, his Wakizashi ([`super::wakizashi`]).
    Wakizashi,
    /// 0434 and 0610, his Zanmato ([`super::zanmato`]).
    Zanmato,
    ZanmatoShort,
    /// 0473, Sin's Giga-Graviton ([`super::giga_graviton`]).
    GigaGraviton,
    /// 0163, Shiva's Heavenly Strike ([`super::heavenly_strike`]).
    HeavenlyStrike,
    /// 0165, Shiva's Diamond Dust ([`super::diamond_dust`]), and its short form 0606.
    DiamondDust,
    DiamondShort,
    Bursts,
    GroundPart,
    Pair,
    PlacedPart,
    Turning,
    /// 0197 ([`super::foe_waves`]): an event effect.
    Arrival,
    /// 0072 ([`super::foe_spray`]).
    Spray,
    Reach,
    Bolt,
    Loom,
    Leap,
    /// Foes' moves of their parts and motions alone ([`super::foe_moves`]); 0276 waits for its haze too.
    FoeMove,
    SonicTail,
    /// 0354 ([`super::lunge`]).
    Bulldoze,
    /// 0275 ([`super::voodoo`]).
    Voodoo,
    /// 0269 and 0380 ([`super::machines`]).
    Gatling,
    Desperado,
    ManaBeam,
    /// 0352 ([`super::mind_blast`]).
    MindBlast,
    /// 0349 and, without the attacker's own part in it, 0591 ([`super::hellbiter`]).
    Hellbiter,
    HellbiterShort,
    /// 0171 Breath ([`super::breath`]).
    Breath,
}

/// Where an overdrive file keeps what its code reads: its timeline script and constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverdriveLayout {
    pub kind: Overdrive,
    pub script: u32,
    /// The window dim's alpha scale (a float of the file).
    pub dim_scale: u32,
    /// An event effect's attacker: the actor whose body it plays on (0x674); none for a battle's.
    pub actor: Option<i32>,
}

/// The file's own functions its script names (op 7 runs one, op 8 hands it the frames, op 9 sets it as the
/// per-frame callback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handler {
    /// 0316's ([`super::event_toolkit`]).
    VanishFlash,
    VanishBurst,
    /// 0353's.
    ShellEnd(super::shell_end::ShellStep),
    /// 0350's.
    Metamorphosis(super::metamorphosis::MetaStep),
    /// 0348's.
    MetamorphosisFirst(super::metamorphosis_first::FirstStep),
    /// 0473's.
    Graviton(super::giga_graviton::GravitonStep),
    Diamond(super::diamond_dust::DiamondStep),
    /// 0431's.
    Kozuka(super::kozuka::KozukaStep),
    Beam(super::machines::BeamStep),
    Mind(super::mind_blast::MindStep),
    Hellbiter(super::hellbiter::BiteStep),
    /// 0432's.
    Wakizashi(super::wakizashi::WakizashiStep),
    /// Zanmato's.
    Zanmato(super::zanmato::ZanmatoStep),
    /// 0673's own ([`super::sins_pull::PullStep`]).
    Pull(super::sins_pull::PullStep),
    /// Blitz Ace's own ([`super::blitz_ace::BlitzStep`]).
    Blitz(super::blitz_ace::BlitzStep),
    /// The reels' own ([`super::reels::ReelStep`]).
    Reel(super::reels::ReelStep),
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
    /// The same under water (magic_0447).
    SwimOut,
    SwimStep,
    SwimStrike,
    SwimBack,
    /// Slice & Dice (magic_0391).
    SliceStart,
    SliceRun,
    /// Energy Rain (magic_0392).
    RainRise,
    RainRun,
    RainJump,
    RainAir,
    /// 0449's (under water) 10005850: the swim up toward the air point.
    RainSwim,
    RainFlash,
    RainBeams,
    RainFinale,
    /// 0367: two parts on the actor's option point 2's element (10001410), the glow part (100014a0), the fire
    /// part on the ground before the actor (100014d0), the sparks by the actor's motion (100018e0, per frame).
    SparkParts,
    GlowPart,
    FirePart,
    SparkWatch,
    /// 0479: the part at slot register 0 shown (10003ba0) and taken away (10003c00).
    ShowPart,
    HidePart,
    /// 0480: a part before the actor and light 2 turned and dimmed (100043e0, five times); lights 1 and 2 turned
    /// and every light's colour faded out (10004530).
    LightPart,
    LightsOut,
    /// 0671: the picture shown; it stays until the end is asked for.
    DefeatShow,
    DefeatHold,
    /// 0672: the shell on (10001860), parts every 5–10 frames with program 1 (100018e0) or 0 (10001a30), the
    /// white flash (10001c30), the hue shift (10001cf0).
    ShellOn,
    SpawnPart1,
    SpawnPart0,
    WhiteFlash,
    HueShift,
    /// 0303's.
    Tros(super::tros_end::TrosStep),
    /// 0253's.
    Eater(super::eater_death::EaterStep),
    /// Hellfire's.
    Hellfire(super::hellfire::HellfireStep),
    HellfireFoe(super::hellfire::FoeStep),
    /// Ifrit's summoning's.
    Summon(super::ifrit_summon::SummonStep),
    Shiva(super::shiva_summon::ShivaStep),
    Bahamut(super::bahamut_summon::BahamutStep),
    Yojimbo(super::yojimbo_summon::YojimboStep),
    Magus(super::magus_summon::MagusStep),
}

/// A frame-final callback a file registers (op_func_final_set kind 0x20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    /// Dragon Fang's dim while its window is up (10003ef0).
    WindowDim,
    /// The reels' dim task (100013f0) and their draw (10002e80).
    ReelDim,
    ReelDraw,
    /// 0430's picture turned into itself (10002580).
    Ripple,
}

impl Overdrive {
    /// An event effect on no one's body: no attacker, no targets.
    pub(super) fn alone(self) -> bool {
        matches!(self, Overdrive::DoorBlast | Overdrive::SinsVictory)
    }

    /// The handler at `addr` of the file.
    pub(super) fn handler(self, addr: u32) -> Option<Handler> {
        use Handler::*;
        if self == Overdrive::SinsPull {
            return super::sins_pull::PullStep::of(addr).map(Pull);
        }
        if self == Overdrive::TrosEnd {
            return super::tros_end::TrosStep::of(addr).map(Tros);
        }
        if self == Overdrive::IfritSummon {
            return super::ifrit_summon::SummonStep::of(addr).map(Summon);
        }
        if self == Overdrive::IfritShort {
            return super::ifrit_summon::SummonStep::of_short(addr).map(Summon);
        }
        if self == Overdrive::IfritFoeSummon {
            return super::ifrit_summon::SummonStep::of_foe(addr).map(Summon);
        }
        if self == Overdrive::MagusSummon {
            return super::magus_summon::MagusStep::of(addr).map(Magus);
        }
        if self == Overdrive::MagusShort {
            return super::magus_summon::MagusStep::of_short(addr).map(Magus);
        }
        if self == Overdrive::MagusFoeSummon {
            return super::magus_summon::MagusStep::of_foe(addr).map(Magus);
        }
        if self == Overdrive::YojimboSummon {
            return super::yojimbo_summon::YojimboStep::of(addr).map(Yojimbo);
        }
        if self == Overdrive::YojimboShort {
            return super::yojimbo_summon::YojimboStep::of_short(addr).map(Yojimbo);
        }
        if self == Overdrive::YojimboFoeSummon {
            return super::yojimbo_summon::YojimboStep::of_foe(addr).map(Yojimbo);
        }
        if self == Overdrive::BahamutSummon {
            return super::bahamut_summon::BahamutStep::of(addr).map(Bahamut);
        }
        if self == Overdrive::BahamutShort {
            return super::bahamut_summon::BahamutStep::of_short(addr).map(Bahamut);
        }
        if self == Overdrive::BahamutFoeSummon {
            return super::bahamut_summon::BahamutStep::of_foe(addr).map(Bahamut);
        }
        if self == Overdrive::DiamondDust {
            return super::diamond_dust::DiamondStep::of(addr).map(Diamond);
        }
        if self == Overdrive::DiamondShort {
            return super::diamond_dust::DiamondStep::of_short(addr).map(Diamond);
        }
        if self == Overdrive::ShivaSummon {
            return super::shiva_summon::ShivaStep::of(addr).map(Shiva);
        }
        if self == Overdrive::ShivaShort {
            return super::shiva_summon::ShivaStep::of_short(addr).map(Shiva);
        }
        if self == Overdrive::ShivaFoeSummon {
            return super::shiva_summon::ShivaStep::of_foe(addr).map(Shiva);
        }
        if self == Overdrive::Hellfire {
            return super::hellfire::HellfireStep::of(addr).map(Hellfire);
        }
        if self == Overdrive::HellfireFoe {
            return super::hellfire::FoeStep::of(addr).map(HellfireFoe);
        }
        if self == Overdrive::EaterDeath {
            return super::eater_death::EaterStep::of(addr).map(Eater);
        }
        if self == Overdrive::Reels {
            return super::reels::ReelStep::of(addr).map(Reel);
        }
        if self == Overdrive::BlitzAce {
            return Some(match addr {
                0x1000_1ae0 => AfterImageOn,
                0x1000_1b20 => AfterImageOff,
                0x1000_14b0 => WindowArm,
                0x1000_14f0 => WindowWait,
                0x1000_15a0 => WindowEnd,
                // 0450 (under water).
                0x1000_5ad0 => AfterImageOn,
                0x1000_5b10 => AfterImageOff,
                0x1000_5560 => WindowArm,
                0x1000_55a0 => WindowWait,
                0x1000_5650 => WindowEnd,
                _ => return super::blitz_ace::BlitzStep::of(addr).map(Blitz),
            });
        }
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
            (Overdrive::SpiralCutWater, 0x1000_4cb0) => SwimOut,
            (Overdrive::SpiralCutWater, 0x1000_4f60) => SwimStep,
            (Overdrive::SpiralCutWater, 0x1000_5290) => SwimStrike,
            (Overdrive::SpiralCutWater, 0x1000_5430) => SwimBack,
            (Overdrive::SpiralCutWater, 0x1000_54b0) => AfterImageOff,
            (Overdrive::SliceDice, 0x1000_1680) => AfterImageOn,
            (Overdrive::SliceDice, 0x1000_2a20) => SliceStart,
            (Overdrive::SliceDice, 0x1000_3990) => SliceRun,
            (Overdrive::SliceDice, 0x1000_31a0) => AfterImageOff,
            // 0448 (under water): the same four steps.
            (Overdrive::SliceDice, 0x1000_4e80) => AfterImageOn,
            (Overdrive::SliceDice, 0x1000_6440) => SliceStart,
            (Overdrive::SliceDice, 0x1000_7100) => SliceRun,
            (Overdrive::SliceDice, 0x1000_74b0) => AfterImageOff,
            (Overdrive::EnergyRain, 0x1000_1e10) => AfterImageOn,
            (Overdrive::EnergyRain, 0x1000_1e50) => RainRise,
            (Overdrive::EnergyRain, 0x1000_3c30) => RainRun,
            (Overdrive::EnergyRain, 0x1000_3a40) => RainJump,
            (Overdrive::EnergyRain, 0x1000_21d0) => RainAir,
            (Overdrive::EnergyRain, 0x1000_2530) => RainFlash,
            (Overdrive::EnergyRain, 0x1000_2950) => RainBeams,
            (Overdrive::EnergyRain, 0x1000_3400) => RainFinale,
            // 0449 (under water).
            (Overdrive::EnergyRain, 0x1000_5660) => RainRise,
            (Overdrive::EnergyRain, 0x1000_5850) => RainSwim,
            (Overdrive::EnergyRain, 0x1000_5cf0) => RainAir,
            (Overdrive::EnergyRain, 0x1000_6060) => RainFlash,
            (Overdrive::EnergyRain, 0x1000_6670) => RainBeams,
            (Overdrive::EnergyRain, 0x1000_7150) => RainFinale,
            (Overdrive::FlintSparks, 0x1000_1410) => SparkParts,
            (Overdrive::FlintSparks, 0x1000_14a0) => GlowPart,
            (Overdrive::FlintSparks, 0x1000_14d0) => FirePart,
            (Overdrive::FlintSparks, 0x1000_18e0) => SparkWatch,
            (Overdrive::ShellEnd, f) => ShellEnd(super::shell_end::ShellStep::of(f)?),
            (Overdrive::Metamorphosis, f) => Metamorphosis(super::metamorphosis::MetaStep::of(f)?),
            (Overdrive::MetamorphosisFirst, f) => {
                MetamorphosisFirst(super::metamorphosis_first::FirstStep::of(f)?)
            }
            (Overdrive::ManaBeam, f) => Beam(super::machines::BeamStep::of(f)?),
            (Overdrive::MindBlast, f) => Mind(super::mind_blast::MindStep::of(f)?),
            (Overdrive::Hellbiter, f) => Hellbiter(super::hellbiter::BiteStep::of(349, f)?),
            (Overdrive::HellbiterShort, f) => Hellbiter(super::hellbiter::BiteStep::of(591, f)?),
            (Overdrive::Kozuka, f) => Kozuka(super::kozuka::KozukaStep::of(f)?),
            (Overdrive::Wakizashi, f) => Wakizashi(super::wakizashi::WakizashiStep::of(f)?),
            (Overdrive::Zanmato, f) => Zanmato(super::zanmato::ZanmatoStep::of(f)?),
            (Overdrive::ZanmatoShort, f) => Zanmato(super::zanmato::ZanmatoStep::of_short(f)?),
            (Overdrive::GigaGraviton, f) => Graviton(super::giga_graviton::GravitonStep::of(f)?),
            (Overdrive::Vanish, 0x1000_1760) => VanishFlash,
            (Overdrive::Vanish, 0x1000_1800) => VanishBurst,
            (Overdrive::DoorBlast, 0x1000_3ba0) => ShowPart,
            (Overdrive::DoorBlast, 0x1000_3c00) => HidePart,
            (Overdrive::TempleLights, 0x1000_43e0) => LightPart,
            (Overdrive::TempleLights, 0x1000_4530) => LightsOut,
            (Overdrive::SinsVictory, 0x1000_1480) => DefeatShow,
            (Overdrive::SinsVictory, 0x1000_14e0) => DefeatHold,
            (Overdrive::HueFade, 0x1000_1860) => ShellOn,
            (Overdrive::HueFade, 0x1000_18e0) => SpawnPart1,
            (Overdrive::HueFade, 0x1000_1a30) => SpawnPart0,
            (Overdrive::HueFade, 0x1000_1c30) => WhiteFlash,
            (Overdrive::HueFade, 0x1000_1cf0) => HueShift,
            _ => return None,
        })
    }
}

/// A file whose set-up is all its own: no table of the shared toolkit's is read.
fn plain(
    kind: Overdrive,
    layout: super::driver::Layout,
) -> (OverdriveLayout, super::battle_magic::ToolkitLayout, super::driver::Layout) {
    let toolkit = super::battle_magic::ToolkitLayout {
        kind: super::battle_magic::Kind::Overdrive,
        ready_arg: 0,
        scale: 0,
        sounds: 0,
        own_sounds: 0,
        point_ids: 0,
        own_ids: 0,
        ground_drop: 0,
        light_low: 0,
        light_high: 0,
    };
    (OverdriveLayout { kind, script: 0, dim_scale: 0, actor: None }, toolkit, layout)
}

/// A short summoning's file: its programs are ported, its parts there, every function its two timelines call known.
#[cfg(test)]
pub(super) fn short_file_loads(
    magic: u32,
    scene: u32,
    camera: u32,
    parts: &[u32],
    known: impl Fn(u32) -> bool,
) {
    let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
    let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
    let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
    let e = Effect::load(magic, &dll).unwrap();
    assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
    let list = e.space.u32(e.group + 0x10);
    for &k in parts {
        assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
    }
    let mut called = 0;
    for script in [scene, camera] {
        for at in (script..script + 0x1c0).step_by(4) {
            let f = e.space.u32(at + 4);
            if matches!(e.space.u32(at), 7 | 9) && (0x1000_1001..0x1000_9500).contains(&f) {
                assert!(known(f), "{magic}: {f:#x}");
                called += 1;
            }
        }
    }
    assert!(called > 2, "{magic}: {called} functions called");
}

/// The particle groups file `magic` has past its first.
pub(super) fn more_groups(magic: u32) -> &'static [super::driver::GroupLayout] {
    match magic {
        304 => &super::ifrit_summon::GROUPS,
        568 => &super::ifrit_summon::FOE_GROUPS,
        539 => &super::event_parts::GROUPS_539,
        _ => &[],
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
            OverdriveLayout {
                kind: Overdrive::DragonFang,
                script: 0x1000_86a8,
                dim_scale: 0x1000_729c,
                actor: None,
            },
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
            OverdriveLayout {
                kind: Overdrive::ShootingStar,
                script: 0x1000_9598,
                dim_scale: 0x1000_8230,
                actor: None,
            },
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
            OverdriveLayout {
                kind: Overdrive::BanishingBlade,
                script: 0x1000_b788,
                dim_scale: 0x1000_a2fc,
                actor: None,
            },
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
            OverdriveLayout {
                kind: Overdrive::SpiralCut,
                script: 0x1000_86e0,
                dim_scale: 0x1000_7308,
                actor: None,
            },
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
        447 => (
            OverdriveLayout {
                kind: Overdrive::SpiralCutWater,
                script: 0x1000_7828,
                dim_scale: 0x1000_6308,
                actor: None,
            },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 0,
                scale: 0,
                sounds: 0,
                own_sounds: 0x1000_71d0,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_8380, table: 0x1000_71e8, work: 0x100c_67e0, work_size: 0x4_0000 },
        ),
        391 => (
            OverdriveLayout { kind: Overdrive::SliceDice, script: 0x1000_a240, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_b1f0, table: 0x1000_a280, work: 0x1006_c0a0, work_size: 0x4_0000 },
        ),
        // Slice & Dice under water (448): 391's code on its own addresses, with the differences of
        // [`SLICE_WATER`].
        448 => (
            OverdriveLayout { kind: Overdrive::SliceDice, script: 0x1000_9174, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_9ff0, table: 0x1000_9328, work: 0x1007_3a70, work_size: 0x4_0000 },
        ),
        565 | 691 | 693 | 695 | 697 | 644 | 692 | 694 | 696 | 698 => {
            let f = super::reels::reel_file(magic)?;
            (
                OverdriveLayout { kind: Overdrive::Reels, script: f.main_script, dim_scale: 0, actor: None },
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
                Layout { oef2: f.oef2, table: f.table, work: f.work, work_size: 0x4_0000 },
            )
        }
        // Blitz Ace under water (450): 393's framework, its own choreography (blitz_ace.rs).
        450 => (
            OverdriveLayout {
                kind: Overdrive::BlitzAce,
                script: 0x1000_a2a0,
                dim_scale: 0x1000_9348,
                actor: None,
            },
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
            Layout { oef2: 0x1000_d850, table: 0x1000_a480, work: 0x100f_a040, work_size: 0x4_0000 },
        ),
        393 => (
            OverdriveLayout {
                kind: Overdrive::BlitzAce,
                script: 0x1000_a140,
                dim_scale: 0x1000_9348,
                actor: None,
            },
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
            Layout { oef2: 0x1000_d920, table: 0x1000_a380, work: 0x100f_ac00, work_size: 0x4_0000 },
        ),
        392 => (
            OverdriveLayout { kind: Overdrive::EnergyRain, script: 0x1000_a7f0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_c940, table: 0x1000_a028, work: 0x100d_6a90, work_size: 0x4_0000 },
        ),
        // Energy Rain under water (449): 392's code with its own steps and values ([`Effect::rain_water`]).
        449 => (
            OverdriveLayout { kind: Overdrive::EnergyRain, script: 0x1000_a928, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_be00, table: 0x1000_a1b8, work: 0x100d_ad20, work_size: 0x4_0000 },
        ),
        397 => (
            OverdriveLayout {
                kind: Overdrive::Tornado,
                script: 0x1000_96f0,
                dim_scale: 0x1000_82b8,
                actor: None,
            },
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
        367 => (
            OverdriveLayout {
                kind: Overdrive::FlintSparks,
                script: 0x1000_75c8,
                dim_scale: 0,
                actor: Some(0x14),
            },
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
            Layout { oef2: 0x1000_7db0, table: 0x1000_7068, work: 0x1008_67f0, work_size: 0x4_0000 },
        ),
        318 => (
            OverdriveLayout { kind: Overdrive::SalvageReturn, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x1000_5c50, table: 0x1000_5090, work: 0x100b_dd40, work_size: 0x4_0000 },
        ),
        260 => (
            OverdriveLayout { kind: Overdrive::TrailShots, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6c80, table: 0x1000_6098, work: 0x1005_9b70, work_size: 0x4_0000 },
        ),
        252 => (
            OverdriveLayout { kind: Overdrive::FadeAway, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5cf0, table: 0x1000_5090, work: 0x1007_f4b0, work_size: 0x4_0000 },
        ),
        479 => (
            OverdriveLayout { kind: Overdrive::DoorBlast, script: 0x1000_66b8, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6d80, table: 0x1000_61b0, work: 0x1008_62f0, work_size: 0x4_0000 },
        ),
        671 => (
            OverdriveLayout { kind: Overdrive::SinsVictory, script: 0x1000_6338, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6b00, table: 0x1000_6068, work: 0x1004_cac0, work_size: 0x4_0000 },
        ),
        480 => (
            OverdriveLayout {
                kind: Overdrive::TempleLights,
                script: 0x1000_6528,
                dim_scale: 0,
                actor: Some(0),
            },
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
            Layout { oef2: 0x1000_6be0, table: 0x1000_61b0, work: 0x1001_2420, work_size: 0x4_0000 },
        ),
        673 => (
            OverdriveLayout {
                kind: Overdrive::SinsPull,
                script: 0x1000_87b0,
                dim_scale: 0,
                actor: Some(0x14),
            },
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
            Layout { oef2: 0x1000_9c20, table: 0x1000_8148, work: 0x100e_64c0, work_size: 0x10_0000 },
        ),
        672 => (
            OverdriveLayout {
                kind: Overdrive::HueFade,
                script: 0x1000_7590,
                dim_scale: 0,
                actor: Some(0x14),
            },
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
            Layout { oef2: 0x1000_7d80, table: 0x1000_7068, work: 0x1006_d3f0, work_size: 0x4_0000 },
        ),
        267 => (
            OverdriveLayout { kind: Overdrive::EchuillesEnd, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x1000_7ea0, table: 0x1000_70b0, work: 0x1009_9940, work_size: 0x4_0000 },
        ),
        473 => (
            OverdriveLayout { kind: Overdrive::GigaGraviton, script: 0x1000_8068, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_8e30, table: 0x1000_80c0, work: 0x1007_eaf0, work_size: 0x4_0000 },
        ),
        353 => (
            OverdriveLayout {
                kind: Overdrive::ShellEnd,
                script: 0x1000_9088,
                dim_scale: 0,
                actor: Some(0x14),
            },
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
            Layout { oef2: 0x1000_9ec0, table: 0x1000_9140, work: 0x1008_b0b0, work_size: 0x4_0000 },
        ),
        316 => (
            OverdriveLayout { kind: Overdrive::Vanish, script: 0x1000_86e0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x1000_8d40, table: 0x1000_80c0, work: 0x100b_20c0, work_size: 0x4_0000 },
        ),
        325 => (
            OverdriveLayout { kind: Overdrive::Bursts, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x10006df0, table: 0x10006100, work: 0x100baa60, work_size: 0x80000 },
        ),
        369 => (
            OverdriveLayout { kind: Overdrive::GroundPart, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x10006b70, table: 0x10006028, work: 0x100352f0, work_size: 0x40000 },
        ),
        381 => (
            OverdriveLayout { kind: Overdrive::Pair, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x10006b70, table: 0x10006078, work: 0x10078cf0, work_size: 0x40000 },
        ),
        383 => (
            OverdriveLayout { kind: Overdrive::PlacedPart, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x10006cb0, table: 0x10006068, work: 0x10060330, work_size: 0x40000 },
        ),
        476 => (
            OverdriveLayout { kind: Overdrive::Turning, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x10006df0, table: 0x10006068, work: 0x1008c850, work_size: 0x40000 },
        ),
        197 => (
            OverdriveLayout { kind: Overdrive::Arrival, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x1000_59a0, table: 0x1000_5068, work: 0x1007_e3f0, work_size: 0x4_0000 },
        ),
        249 => (
            OverdriveLayout { kind: Overdrive::KilikaAfter, script: 0, dim_scale: 0, actor: Some(0x14) },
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
            Layout { oef2: 0x1000_7e40, table: 0x1000_7168, work: 0x100b_1e40, work_size: 0x4_0000 },
        ),
        385 => (
            OverdriveLayout { kind: Overdrive::PhotonWings, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_81d0, table: 0x1000_7120, work: 0x1008_0630, work_size: 0x4_0000 },
        ),
        271 => (
            OverdriveLayout { kind: Overdrive::Karma, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7e90, table: 0x1000_7088, work: 0x1009_6cc0, work_size: 0x4_0000 },
        ),
        562 => (
            OverdriveLayout { kind: Overdrive::KilikaAfter, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7d70, table: 0x1000_7168, work: 0x100b_1d80, work_size: 0x4_0000 },
        ),
        253 => (
            OverdriveLayout { kind: Overdrive::EaterDeath, script: 0x1000_8620, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_8e20, table: 0x1000_80d0, work: 0x100c_a720, work_size: 0x4_0000 },
        ),
        303 => (
            OverdriveLayout {
                kind: Overdrive::TrosEnd,
                script: 0x1000_8730,
                dim_scale: 0,
                actor: Some(0x14),
            },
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
            Layout { oef2: 0x1000_8d70, table: 0x1000_80f0, work: 0x1008_e9b0, work_size: 0x4_0000 },
        ),
        246 => (
            OverdriveLayout { kind: Overdrive::VenomShot, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6e90, table: 0x1000_60c0, work: 0x1008_d6c0, work_size: 0x4_0000 },
        ),
        247 => (
            OverdriveLayout { kind: Overdrive::StaccatoSprays, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6df0, table: 0x1000_60a0, work: 0x1006_7d90, work_size: 0x4_0000 },
        ),
        9 => (
            OverdriveLayout { kind: Overdrive::Lancet, script: 0, dim_scale: 0, actor: None },
            ToolkitLayout {
                kind: Kind::Overdrive,
                ready_arg: 1,
                scale: 0,
                sounds: 0,
                own_sounds: 0,
                point_ids: 0,
                own_ids: 0,
                ground_drop: 0,
                light_low: 0,
                light_high: 0,
            },
            Layout { oef2: 0x1000_7120, table: 0x1000_6080, work: 0x1005_7f70, work_size: 0x4_0000 },
        ),
        284 => (
            OverdriveLayout { kind: Overdrive::Balls, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7b20, table: 0x1000_70c8, work: 0x1006_e370, work_size: 0x4_0000 },
        ),
        285 => (
            OverdriveLayout { kind: Overdrive::Balls, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7ba0, table: 0x1000_7118, work: 0x100a_4ca0, work_size: 0x4_0000 },
        ),
        286 => (
            OverdriveLayout { kind: Overdrive::Balls, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7b70, table: 0x1000_70a0, work: 0x100a_25b0, work_size: 0x4_0000 },
        ),
        287 => (
            OverdriveLayout { kind: Overdrive::Balls, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7ba0, table: 0x1000_7118, work: 0x100a_64c0, work_size: 0x4_0000 },
        ),
        243 => (
            OverdriveLayout { kind: Overdrive::Charge, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6cc0, table: 0x1000_6020, work: 0x1008_f580, work_size: 0x10_0000 },
        ),
        171 => (
            OverdriveLayout { kind: Overdrive::Breath, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_8170, table: 0x1000_70a0, work: 0x100a_6840, work_size: 0x4_0000 },
        ),
        250 => (
            OverdriveLayout { kind: Overdrive::Thwack, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_7b90, table: 0x1000_7130, work: 0x1006_fb10, work_size: 0x4_0000 },
        ),
        251 => (
            OverdriveLayout { kind: Overdrive::Thwack, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_8bc0, table: 0x1000_8160, work: 0x1009_2050, work_size: 0x4_0000 },
        ),
        241 | 650 | 652 | 653 | 656 => (
            OverdriveLayout { kind: Overdrive::ThrowOne, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5ee0, table: 0x1000_50a8, work: 0x1009_03e0, work_size: 0x4_0000 },
        ),
        242 | 651 | 654 | 655 | 657 => (
            OverdriveLayout { kind: Overdrive::ThrowSeveral, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6ee0, table: 0x1000_6120, work: 0x1009_cdf0, work_size: 0x4_0000 },
        ),
        18 => plain(
            Overdrive::SpareChange,
            Layout { oef2: 0x1000_85b0, table: 0x1000_7130, work: 0x1007_9f20, work_size: 0x4_0000 },
        ),
        19 => plain(
            Overdrive::SpareChange,
            Layout { oef2: 0x1000_85b0, table: 0x1000_71a8, work: 0x1007_eb70, work_size: 0x4_0000 },
        ),
        132 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_8470, table: 0x1000_7068, work: 0x1008_f0f0, work_size: 0x4_0000 },
        ),
        133 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_8470, table: 0x1000_70e0, work: 0x1009_5960, work_size: 0x4_0000 },
        ),
        134 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_84e0, table: 0x1000_7068, work: 0x100a_28b0, work_size: 0x4_0000 },
        ),
        135 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_8510, table: 0x1000_70e0, work: 0x100a_8ca0, work_size: 0x4_0000 },
        ),
        347 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_7ec0, table: 0x1000_70a0, work: 0x1009_5760, work_size: 0x4_0000 },
        ),
        491 => plain(
            Overdrive::Drain,
            Layout { oef2: 0x1000_7f40, table: 0x1000_70a0, work: 0x100a_8f40, work_size: 0x4_0000 },
        ),
        304 => plain(
            Overdrive::IfritSummon,
            Layout { oef2: 0x1009_c7e0, table: 0x1000_b718, work: 0x1018_d160, work_size: 0x5_0000 },
        ),
        568 => plain(
            Overdrive::IfritFoeSummon,
            Layout { oef2: 0x1008_cd60, table: 0x1000_b6c0, work: 0x1017_d6c0, work_size: 0x5_0000 },
        ),
        596 => plain(
            Overdrive::IfritShort,
            Layout { oef2: 0x1002_f3d0, table: 0x1000_91e8, work: 0x100e_d170, work_size: 0x2_0000 },
        ),
        598 => plain(
            Overdrive::ShivaShort,
            Layout { oef2: 0x1003_b940, table: 0x1000_a420, work: 0x100f_b170, work_size: 0x4_0000 },
        ),
        599 => plain(
            Overdrive::BahamutShort,
            Layout { oef2: 0x1001_9e40, table: 0x1000_a4f8, work: 0x100e_e800, work_size: 0x4_0000 },
        ),
        600 => plain(
            Overdrive::YojimboShort,
            Layout { oef2: 0x1002_9840, table: 0x1000_a3e8, work: 0x100f_f2c0, work_size: 0x4_0000 },
        ),
        602 => plain(
            Overdrive::MagusShort,
            Layout { oef2: 0x1002_74d0, table: 0x1000_b718, work: 0x100e_1070, work_size: 0x4_0000 },
        ),
        511 => plain(
            Overdrive::MagusSummon,
            Layout { oef2: 0x1007_3790, table: 0x1000_da98, work: 0x1014_fbe0, work_size: 0x4_0000 },
        ),
        589 => plain(
            Overdrive::MagusFoeSummon,
            Layout { oef2: 0x1007_1f30, table: 0x1000_c7d8, work: 0x1014_e380, work_size: 0x4_0000 },
        ),
        163 => {
            let (own, toolkit, layout) = plain(
                Overdrive::HeavenlyStrike,
                Layout { oef2: 0x1000_7650, table: 0x1000_6080, work: 0x100c_59c0, work_size: 0x4_0000 },
            );
            (own, ToolkitLayout { ready_arg: 1, ..toolkit }, layout)
        }
        165 => plain(
            Overdrive::DiamondDust,
            Layout { oef2: 0x1005_5880, table: 0x1000_d630, work: 0x1013_6cf0, work_size: 0x4_0000 },
        ),
        606 => plain(
            Overdrive::DiamondShort,
            Layout { oef2: 0x1003_0dc0, table: 0x1000_b368, work: 0x1011_9230, work_size: 0x4_0000 },
        ),
        431 => plain(
            Overdrive::Kozuka,
            Layout { oef2: 0x1000_b270, table: 0x1000_a170, work: 0x1008_cb10, work_size: 0x4_0000 },
        ),
        432 => plain(
            Overdrive::Wakizashi,
            Layout { oef2: 0x1000_a8f0, table: 0x1000_9020, work: 0x100a_e810, work_size: 0xe_0000 },
        ),
        434 => plain(
            Overdrive::Zanmato,
            Layout { oef2: 0x1001_43e0, table: 0x1001_2198, work: 0x1010_3150, work_size: 0x4_0000 },
        ),
        610 => plain(
            Overdrive::ZanmatoShort,
            Layout { oef2: 0x1001_12a0, table: 0x1001_0248, work: 0x1010_6b70, work_size: 0x4_0000 },
        ),
        430 => plain(
            Overdrive::YojimboSummon,
            Layout { oef2: 0x1003_0d20, table: 0x1000_b6a0, work: 0x100f_f7b0, work_size: 0x4_0000 },
        ),
        588 => plain(
            Overdrive::YojimboFoeSummon,
            Layout { oef2: 0x1002_9c00, table: 0x1000_a368, work: 0x100f_8640, work_size: 0x4_0000 },
        ),
        168 => plain(
            Overdrive::BahamutSummon,
            Layout { oef2: 0x100f_7060, table: 0x1000_c8c0, work: 0x101d_3d70, work_size: 0x4_0000 },
        ),
        587 => plain(
            Overdrive::BahamutFoeSummon,
            Layout { oef2: 0x100f_6140, table: 0x1000_b7e8, work: 0x101d_2cf0, work_size: 0x4_0000 },
        ),
        162 => plain(
            Overdrive::ShivaSummon,
            Layout { oef2: 0x1004_e330, table: 0x1000_d658, work: 0x1010_a380, work_size: 0x4_0000 },
        ),
        586 => plain(
            Overdrive::ShivaFoeSummon,
            Layout { oef2: 0x1003_56c0, table: 0x1000_c458, work: 0x100f_16e0, work_size: 0x4_0000 },
        ),
        307 => plain(
            Overdrive::Hellfire,
            Layout { oef2: 0x100c_bba0, table: 0x1001_0148, work: 0x101a_2d20, work_size: 0x4_0000 },
        ),
        659 => plain(
            Overdrive::StaccatoSprays,
            Layout { oef2: 0x1000_6b60, table: 0x1000_60a0, work: 0x1006_7b10, work_size: 0x4_0000 },
        ),
        660 => plain(
            Overdrive::Transform,
            Layout { oef2: 0x1000_5a80, table: 0x1000_5118, work: 0x1005_b9f0, work_size: 0x4_0000 },
        ),
        563 => plain(
            Overdrive::HellfireFoe,
            Layout { oef2: 0x100b_8dd0, table: 0x1000_e0e8, work: 0x1016_8d50, work_size: 0x4_0000 },
        ),
        612 => plain(
            Overdrive::HellfireFoe,
            Layout { oef2: 0x1002_83b0, table: 0x1000_c1f0, work: 0x100c_b7a0, work_size: 0x4_0000 },
        ),
        605 => plain(
            Overdrive::Hellfire,
            Layout { oef2: 0x1002_9c80, table: 0x1000_d428, work: 0x100a_8b70, work_size: 0x4_0000 },
        ),
        305 => plain(
            Overdrive::MeteorStrike,
            Layout { oef2: 0x1000_8560, table: 0x1000_7090, work: 0x100b_e680, work_size: 0x4_0000 },
        ),
        417 => plain(
            Overdrive::StoneBreath,
            Layout { oef2: 0x1000_8c60, table: 0x1000_7118, work: 0x1008_03e0, work_size: 0x8_0000 },
        ),
        419 => plain(
            Overdrive::RonsoSelfDestruct,
            Layout { oef2: 0x1000_8500, table: 0x1000_7028, work: 0x1006_68d0, work_size: 0x4_0000 },
        ),
        55 => plain(
            Overdrive::Bribe,
            Layout { oef2: 0x1000_8240, table: 0x1000_70f8, work: 0x1003_fb00, work_size: 0x4_0000 },
        ),
        67 => plain(
            Overdrive::Bribe,
            Layout { oef2: 0x1000_71e0, table: 0x1000_6120, work: 0x1004_36e0, work_size: 0x4_0000 },
        ),
        52 => (
            OverdriveLayout { kind: Overdrive::Threaten, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_64b0, table: 0, work: 0x1000_6a30, work_size: 0x5_0000 },
        ),
        64 => (
            OverdriveLayout { kind: Overdrive::Threaten, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_64b0, table: 0, work: 0x1000_b670, work_size: 0x5_0000 },
        ),
        53 => (
            OverdriveLayout { kind: Overdrive::Provoke, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_64d0, table: 0, work: 0x1002_78f0, work_size: 0x2_0000 },
        ),
        65 => (
            OverdriveLayout { kind: Overdrive::Provoke, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_64d0, table: 0, work: 0x1002_e540, work_size: 0x2_0000 },
        ),
        149 => (
            OverdriveLayout { kind: Overdrive::SonicWings, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_74b0, table: 0x1000_6110, work: 0x1008_6c70, work_size: 0x8_0000 },
        ),
        166 => (
            OverdriveLayout { kind: Overdrive::AeonReturn, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5cb0, table: 0x1000_5090, work: 0x1004_2e70, work_size: 0x4_0000 },
        ),
        308 => (
            OverdriveLayout { kind: Overdrive::AeonReturn, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5d40, table: 0x1000_5090, work: 0x1004_57f0, work_size: 0x4_0000 },
        ),
        435 => (
            OverdriveLayout { kind: Overdrive::AeonReturn, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6da0, table: 0x1000_60b8, work: 0x1004_5100, work_size: 0x4_0000 },
        ),
        564 => (
            OverdriveLayout { kind: Overdrive::AeonReturn, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5ea0, table: 0x1000_5080, work: 0x1003_5f40, work_size: 0x4_0000 },
        ),
        182 => (
            OverdriveLayout { kind: Overdrive::SonicBoom, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6000, table: 0x1000_5110, work: 0x1007_3440, work_size: 0x4_0000 },
        ),
        189 => (
            OverdriveLayout { kind: Overdrive::SonicWave, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5ee0, table: 0x1000_5120, work: 0x1008_8510, work_size: 0x4_0000 },
        ),
        288 => (
            OverdriveLayout { kind: Overdrive::Crane, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5b40, table: 0x1000_50a8, work: 0x1007_c280, work_size: 0x4_0000 },
        ),
        177 => plain(
            Overdrive::Reach,
            Layout { oef2: 0x10006170, table: 0x10005120, work: 0x100834a0, work_size: 0x4_0000 },
        ),
        180 => plain(
            Overdrive::Bolt,
            Layout { oef2: 0x10007dd0, table: 0x10007138, work: 0x10083cf0, work_size: 0x4_0000 },
        ),
        200 => plain(
            Overdrive::Leap,
            Layout { oef2: 0x10007130, table: 0x100060c0, work: 0x10072fb0, work_size: 0x4_0000 },
        ),
        474 => plain(
            Overdrive::Loom,
            Layout { oef2: 0x10006cb0, table: 0x100060c0, work: 0x1009f910, work_size: 0x4_0000 },
        ),
        72 => plain(
            Overdrive::Spray,
            Layout { oef2: 0x1000_7ff0, table: 0x1000_70a0, work: 0x1007_a9f0, work_size: 0x4_0000 },
        ),
        172 => plain(
            Overdrive::Sweep,
            Layout { oef2: 0x1000_5e20, table: 0x1000_5090, work: 0x1007_dc40, work_size: 0x4_0000 },
        ),
        174 => plain(
            Overdrive::Sweep,
            Layout { oef2: 0x10006f10, table: 0x10006090, work: 0x10084750, work_size: 0x4_0000 },
        ),
        299 => plain(
            Overdrive::Wave,
            Layout { oef2: 0x10006ee0, table: 0x100060a0, work: 0x10098570, work_size: 0x4_0000 },
        ),
        475 => plain(
            Overdrive::Vast,
            Layout { oef2: 0x10006df0, table: 0x10006080, work: 0x10051f90, work_size: 0x4_0000 },
        ),
        274 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_70c0, table: 0x1000_6118, work: 0x1009_2090, work_size: 0x4_0000 },
        ),
        276 => plain(
            Overdrive::SonicTail,
            Layout { oef2: 0x1000_5e50, table: 0x1000_5118, work: 0x1002_bd90, work_size: 0x4_0000 },
        ),
        314 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_6420, table: 0x1000_5090, work: 0x100b_0bd0, work_size: 0x4_0000 },
        ),
        365 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5e00, table: 0x1000_50f8, work: 0x1009_7b00, work_size: 0x4_0000 },
        ),
        469 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5cf0, table: 0x1000_5080, work: 0x1006_f0c0, work_size: 0x4_0000 },
        ),
        551 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5cf0, table: 0x1000_5080, work: 0x1006_f0c0, work_size: 0x4_0000 },
        ),
        470 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5b90, table: 0x1000_5080, work: 0x1008_a000, work_size: 0x4_0000 },
        ),
        554 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5c80, table: 0x1000_5080, work: 0x1008_a100, work_size: 0x4_0000 },
        ),
        590 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5b90, table: 0x1000_5080, work: 0x1008_a000, work_size: 0x4_0000 },
        ),
        472 => plain(
            Overdrive::FoeMove,
            Layout { oef2: 0x1000_5a70, table: 0x1000_5108, work: 0x1004_6730, work_size: 0x4_0000 },
        ),
        354 => plain(
            Overdrive::Bulldoze,
            Layout { oef2: 0x1000_80c0, table: 0x1000_7110, work: 0x100a_b590, work_size: 0x4_0000 },
        ),
        269 => plain(
            Overdrive::Gatling,
            Layout { oef2: 0x1000_7a60, table: 0x1000_70a8, work: 0x1008_5710, work_size: 0x4_0000 },
        ),
        349 => plain(
            Overdrive::Hellbiter,
            Layout { oef2: 0x1000_96b0, table: 0x1000_8300, work: 0x1009_4780, work_size: 0x4_0000 },
        ),
        591 => plain(
            Overdrive::HellbiterShort,
            Layout { oef2: 0x1000_8590, table: 0x1000_7210, work: 0x1009_3180, work_size: 0x4_0000 },
        ),
        352 => plain(
            Overdrive::MindBlast,
            Layout { oef2: 0x1000_9100, table: 0x1000_81b8, work: 0x1009_2510, work_size: 0x4_0000 },
        ),
        350 => plain(
            Overdrive::Metamorphosis,
            Layout { oef2: 0x1000_a2a0, table: 0x1000_91c8, work: 0x100c_d010, work_size: 0x4_0000 },
        ),
        348 => plain(
            Overdrive::MetamorphosisFirst,
            Layout { oef2: 0x1000_a260, table: 0x1000_91c8, work: 0x100c_fde0, work_size: 0x4_0000 },
        ),
        205 => plain(
            Overdrive::AngelLife,
            Layout { oef2: 0x1000_8050, table: 0x1000_7098, work: 0x1008_ae60, work_size: 0x4_0000 },
        ),
        270 => plain(
            Overdrive::ManaBeam,
            Layout { oef2: 0x1000_9000, table: 0x1000_80d8, work: 0x100f_43f0, work_size: 0x4_0000 },
        ),
        380 => plain(
            Overdrive::Desperado,
            Layout { oef2: 0x1000_7b20, table: 0x1000_70d0, work: 0x1009_4e60, work_size: 0x4_0000 },
        ),
        275 => plain(
            Overdrive::Voodoo,
            Layout { oef2: 0x1000_71c0, table: 0x1000_6130, work: 0x1009_43d0, work_size: 0x4_0000 },
        ),
        338 => plain(
            Overdrive::Spatter,
            Layout { oef2: 0x1000_5ed0, table: 0x1000_5080, work: 0x1009_49e0, work_size: 0x4_0000 },
        ),
        377 => plain(
            Overdrive::Smoke,
            Layout { oef2: 0x1000_7240, table: 0x1000_6118, work: 0x1004_6c10, work_size: 0x4_0000 },
        ),
        508 => (
            OverdriveLayout { kind: Overdrive::Jump, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_71e0, table: 0x1000_60d8, work: 0x100a_a180, work_size: 0x4_0000 },
        ),
        298 => (
            OverdriveLayout { kind: Overdrive::Earthquake, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6fe0, table: 0x1000_60b8, work: 0x100c_28e0, work_size: 0x4_0000 },
        ),
        311 => (
            OverdriveLayout { kind: Overdrive::SelfDestruct, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6dc0, table: 0x1000_6028, work: 0x1006_4580, work_size: 0x4_0000 },
        ),
        199 => (
            OverdriveLayout { kind: Overdrive::Gnaw, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_6bc0, table: 0x1000_6098, work: 0x1009_7fc0, work_size: 0x4_0000 },
        ),
        248 => (
            OverdriveLayout { kind: Overdrive::Transform, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5c00, table: 0x1000_50a0, work: 0x1007_ba60, work_size: 0x4_0000 },
        ),
        245 => (
            OverdriveLayout { kind: Overdrive::Sigh, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_5df0, table: 0x1000_50a0, work: 0x1004_f8e0, work_size: 0x5_0000 },
        ),
        266 => (
            OverdriveLayout { kind: Overdrive::Blender, script: 0, dim_scale: 0, actor: None },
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
            Layout { oef2: 0x1000_8170, table: 0x1000_70a0, work: 0x1007_6340, work_size: 0x4_0000 },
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

/// 0671's picture's size (1000_51c0, and at the shown camera's distance · 1024).
const DEFEAT_SCALE: f32 = 0.003;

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
    /// The file's own end was asked for (its table's +0x20: 0671's 10001330).
    pub end_asked: bool,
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
    /// 0377's clouds.
    pub clouds: Vec<super::foe_spells::Cloud>,
    /// What an event effect counts down, and its other body's motions.
    pub counts: [i32; 2],
    pub other_motions: MotionSeq,
    /// 0072's spray.
    pub spray: Option<Box<super::foe_spray::Spray>>,
    /// 0174's targets; where 0475's camera has stepped back to.
    pub reached: Vec<super::foe_waves::Reached>,
    pub stepped_eye: Option<[f32; 3]>,
    /// 0180's bolt.
    pub bolt: Option<Box<super::foe_spells::Bolt>>,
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
    /// Spiral Cut under water: the swim's two ends (+0x610, +0x620).
    pub swim: [[f32; 4]; 2],
    /// Slice & Dice's runner.
    pub slice: Slice,
    /// Energy Rain's path, beams and bounces.
    pub rain: Rain,
    /// 0480's light ramps (none once put back).
    pub lights: Option<Box<LightRamps>>,
    /// 0260's shots.
    pub shots: Vec<Shot>,
    /// 0672's block.
    pub hue: Option<Box<HueFade>>,
    /// 0271's.
    pub karma: Option<Box<super::karma::Karma>>,
    /// 0385's.
    pub photon_wings: Option<Box<super::photon_wings::PhotonWings>>,
    /// 0353's.
    pub shell: Option<super::shell_end::Shell>,
    /// 0350's.
    pub metamorphosis: Option<super::metamorphosis::Metamorphosis>,
    /// 0348's.
    pub metamorphosis_first: Option<Box<super::metamorphosis_first::MetamorphosisFirst>>,
    /// 0205's.
    pub angel: Option<super::angel_life::AngelLife>,
    /// 0431's.
    pub kozuka: Option<Box<super::kozuka::Kozuka>>,
    /// 0269's and 0380's.
    pub machine: Option<Box<super::machines::Machine>>,
    /// 0352's.
    pub mind: Option<super::mind_blast::MindBlast>,
    /// 0349's and 0591's.
    pub hellbiter: Option<Box<super::hellbiter::Hellbiter>>,
    /// 0432's.
    pub wakizashi: Option<Box<super::wakizashi::Wakizashi>>,
    /// Zanmato's.
    pub zanmato: Option<Box<super::zanmato::Zanmato>>,
    /// 0473's.
    pub graviton: Option<super::giga_graviton::Graviton>,
    pub diamond: Option<Box<super::diamond_dust::DiamondDust>>,
    /// 0673's own state.
    pub pull: Option<Box<super::sins_pull::Pull>>,
    /// Blitz Ace's driver values.
    pub blitz: Option<Box<super::blitz_ace::Blitz>>,
    /// The reel game's state.
    pub reels: Option<Box<super::reels::ReelGame>>,
    /// The motion blur's ramps.
    pub blurs: Vec<super::sins_pull::BlurRamp>,
    /// 0245: each target's slot and the frames until its hits.
    pub hit_waits: Vec<(u8, i32)>,
    /// 0266, 0267 and 0303.
    pub blender: Option<Box<super::echuilles::Blender>>,
    pub sinking: Option<Box<super::echuilles::Sinking>>,
    pub tros_end: Option<Box<super::tros_end::TrosEnd>>,
    /// 0253.
    pub eater: Option<Box<super::eater_death::EaterDeath>>,
    /// 0250 and 0251.
    pub thwack: Option<Box<super::thwack::Thwack>>,
    /// 0246, 0247 and 0248.
    pub geneaux: Option<Box<super::geneaux::Geneaux>>,
    /// 0199, 0311 and 0508: the attacker's lunges; 0508's counts (its way back, its after-image's end).
    pub lunges: Vec<super::lunge::Lunge>,
    pub jump_counts: [i32; 2],
    /// 0298.
    pub quake: Option<Box<super::quake::Quake>>,
    /// The pad's shakes to come: the frames left and the entry of the file's table.
    pub pad_shakes: Vec<(i32, u32)>,
    /// 0288.
    pub crane: Option<Box<super::monster_moves::Crane>>,
    pub returning: Option<Box<super::aeon_returns::Return>>,
    pub threaten: Option<Box<super::party_skills::Threaten>>,
    pub provoke: Option<Box<super::party_skills::Provoke>>,
    /// 0055 and 0067.
    pub bribe: Option<Box<super::bribe::Bribe>>,
    /// Drain's and Osmose's streaks.
    pub drains: Vec<super::drain::Drain>,
    /// 0018 and 0019: the coins thrown.
    pub coins: Vec<super::spare_change::Coin>,
    /// The attacker's voice was started (or there is none).
    pub voice_started: bool,
    /// A thrown item.
    pub throw: Option<Box<super::throw::Throw>>,
    pub streaks: Option<Box<super::lancet::Streaks>>,
    pub balls: Option<Box<super::balls::Balls>>,
    /// 0249.
    pub burst: Option<Box<super::kilika::Burst>>,
    /// 0171.
    pub breath: Option<Box<super::breath::Breath>>,
    pub haze: Option<super::foe_moves::Haze>,
    pub doll: Option<super::voodoo::Doll>,
    pub stone_breath: Option<Box<super::stone_breath::StoneBreath>>,
    pub meteor: Option<Box<super::meteor_strike::MeteorStrike>>,
    pub summon: Option<Box<super::ifrit_summon::IfritSummon>>,
    pub shiva: Option<Box<super::shiva_summon::ShivaSummon>>,
    pub bahamut: Option<Box<super::bahamut_summon::BahamutSummon>>,
    pub yojimbo: Option<Box<super::yojimbo_summon::YojimboSummon>>,
    pub magus: Option<Box<super::magus_summon::MagusSummon>>,
    /// The zooms of the files that run several at once.
    pub zooms: Vec<super::sins_pull::Zoom>,
    /// 0307.
    pub hellfire: Option<Box<super::hellfire::Hellfire>>,
    /// The remaster's radial blur as a zoom (0673, Ifrit's landing).
    pub zoom: Option<super::sins_pull::Zoom>,
}

/// 0672's block (1023_3bf0..): the actor's place at its ground height (+0x270, w 1) and its facing turn
/// (+0x264); the shell's texture scroll (+0x5a4), its frames in (+0x5a8 left of +0x5ac) and out (+0x5b0 of
/// +0x5b4); the hue shift's frames left (+0x5b8); the timeline over (+0x5c0); the part pool (0x20 records of
/// 0x140 from 1023_13f0: the frame's part each holds once used) and where the next search starts (1023_45d8).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HueFade {
    pub place: [f32; 4],
    pub facing: f32,
    pub scroll: f32,
    pub in_left: i32,
    pub in_total: i32,
    pub out_left: i32,
    pub out_total: i32,
    pub hue_left: i32,
    pub ended: bool,
    pub pool: Vec<Option<usize>>,
    pub cursor: usize,
}

/// 0672's part pool size.
const HUE_POOL: usize = 0x20;

impl HueFade {
    pub(super) fn with_pool() -> HueFade {
        HueFade { pool: vec![None; HUE_POOL], ..HueFade::default() }
    }

    /// 100037b0: from the cursor, the first record never used or no longer live.
    pub(super) fn take(&mut self, frame: &super::sdk::Frame<Job, Callback>) -> Option<usize> {
        let free = |r: Option<usize>| r.is_none_or(|p| frame.parts[p].flags & 0x8000 == 0);
        let i = (0..HUE_POOL).map(|k| (self.cursor + k) % HUE_POOL).find(|&i| free(self.pool[i]))?;
        self.cursor = (i + 1) % HUE_POOL;
        Some(i)
    }

    /// A part in the record taken, and among the frame's.
    pub(super) fn put(
        &mut self,
        slot: usize,
        frame: &mut super::sdk::Frame<Job, Callback>,
        p: super::sdk::SdkPart<Callback>,
    ) {
        let k = match self.pool[slot] {
            Some(k) => {
                frame.parts[k] = p;
                k
            }
            None => {
                frame.parts.push(p);
                frame.parts.len() - 1
            }
        };
        self.pool[slot] = Some(k);
        frame.list_part(k);
    }
}

/// One of 0260's shots (0x3a0 bytes from 1005_85c0): its part (record 2; the part's offset +0xd0 is where the
/// shot is, its turns +0xc0 / +0xc4 the way it flies), where it goes (+0x358), its step a frame (+0x368) and
/// speed (+0x384: also how near counts as there), the frames before it starts (+0x38c; −1 once moving), its
/// index (+0x390), its flags (+0x394: 1 trailing; 2 keeps its part when there; 0x8000 ended), the trail's
/// width (+0x388), whether it is there (its task 10002140), its trail (+0x130).
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub part: usize,
    pub target: [f32; 4],
    pub step: [f32; 4],
    pub speed: f32,
    pub wait: i32,
    pub index: u32,
    pub flags: u16,
    pub width: f32,
    pub there: bool,
    pub trail: Trail,
}

/// A shot's trail (10001080's block): the shape its sprites draw and the frame it plays (+0, +4, +8, +0xa),
/// the last 32 places (+0xc), the colours from the head to the tail (+0x20c, +0x210), the widths (+0x214,
/// +0x218), the step along the places (+0x21c), the newest place (+0x220) and the sprites drawn (+0x224).
#[derive(Debug, Clone, PartialEq)]
pub struct Trail {
    pub shape: u32,
    pub animating: bool,
    pub frame: i16,
    pub frame_time: i16,
    /// The last places, a ring, and how many of them it has been given.
    pub places: Vec<[f32; 4]>,
    pub known: usize,
    pub colour_from: [u8; 4],
    pub colour_to: [u8; 4],
    pub width_from: f32,
    pub width_to: f32,
    pub spacing: f32,
    pub head: usize,
    pub count: i32,
}

impl Trail {
    /// A trail not drawn yet, every place `at` (each file sets its own up so): the group's shape `shape` (the address of
    /// its list's entry), `count` sprites.
    pub fn new(shape: u32, at: [f32; 4], count: i32) -> Trail {
        Trail {
            shape,
            animating: true,
            frame: -1,
            frame_time: 0x200,
            places: vec![at; 32],
            known: 32,
            colour_from: [0x80; 4],
            colour_to: [0; 4],
            width_from: 1.0,
            width_to: 1.0,
            spacing: 0.5,
            head: 0,
            count,
        }
    }
}

/// One ramp of 0480's light task (0x38 bytes): the current value, the one it ramps from and to, the frames left
/// and the frames in all.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ramp {
    pub current: [f32; 4],
    pub from: [f32; 4],
    pub to: [f32; 4],
    pub left: i32,
    pub total: i32,
}

impl Ramp {
    /// 10002880 / 10002910: from the current value to `to` over `frames`.
    pub(super) fn set(&mut self, to: [f32; 4], frames: i32) {
        self.from = self.current;
        self.to = to;
        self.left = frames;
        self.total = frames;
    }
}

/// 0480's lights (1001_1b60..): lights 0–2's turns (pitch, yaw) and the four colours (3: the ambient), and the
/// directions and colours as they were (to put back).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightRamps {
    pub turns: [Ramp; 3],
    pub colours: [Ramp; 4],
    pub dirs_kept: [[f32; 4]; 3],
    pub colours_kept: [[f32; 4]; 4],
}

impl LightRamps {
    /// Every light's direction and colour back to what they were over `frames`.
    pub(super) fn back_over(&mut self, frames: i32) {
        for (i, r) in self.turns.iter_mut().enumerate() {
            let d = self.dirs_kept[i];
            r.set(light_turn(d), frames);
        }
        for (r, c) in self.colours.iter_mut().zip(self.colours_kept) {
            r.set(c, frames);
        }
    }
}

/// A light's turn from its direction reversed (pitch atan2(−y, √(z² + x²)), yaw 3π/2 − atan2(−z, −x), wrapped).
fn light_turn(d: [f32; 4]) -> [f32; 4] {
    let (x, y, z) = (0.0 - d[0], 0.0 - d[1], 0.0 - d[2]);
    let len = f64::from(z * z + x * x).sqrt();
    let pitch = f64::from(y).atan2(len) as f32;
    [pitch, facing_turn(f64::from(z).atan2(f64::from(x)) as f32), 0.0, 0.0]
}

/// Energy Rain's path (its driver block): the battle's own entry (+0x539c), the target it starts from (+0x537c)
/// and the aim to it (+0x5378); the attacker's place (+0xf70), the run's end (+0xf80), the jump's end (+0xf90),
/// the air point (+0xfa0) and the targets' centre (+0xfc0); the jump's step (+0xfd0), the pitch and turn toward the
/// centre (+0xfb0 / +0xfb4); the frames left and in all of the run, the jump and the rise (+0x5380.., +0x5388,
/// +0x538c..); where the held attacker is (+0xf60) and its turn (+0xf54); the beams and the bounces.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rain {
    pub battle: i32,
    pub target: i32,
    pub aim: f32,
    pub place: [f32; 4],
    pub run_to: [f32; 4],
    pub jump_to: [f32; 4],
    pub air_to: [f32; 4],
    pub centre: [f32; 4],
    pub step: [f32; 4],
    pub pitch: f32,
    pub air_turn: f32,
    pub run: (i32, i32),
    pub jump: i32,
    pub air: (i32, i32),
    pub held: [f32; 4],
    pub held_turn: f32,
    /// The matrix holding the attacker (+0xd10; its place row the held place each frame).
    pub held_matrix: Option<crate::chr::elements::Mat>,
    pub beams: Vec<Beam>,
    pub bounces: Vec<Bounce>,
}

/// An Energy Rain beam (0x3a0 bytes at +0x1200): its curve's start, bend and end, its frames left and in all,
/// its trail; under water, once it is there, the frames its trail drifts on, its place then and its last step.
#[derive(Debug, Clone, PartialEq)]
pub struct Beam {
    pub start: [f32; 4],
    pub mid: [f32; 4],
    pub end: [f32; 4],
    pub frames: i32,
    pub total: i32,
    pub trail: Trail,
    pub drift: i32,
    pub place: [f32; 4],
    pub step: [f32; 3],
}

impl Beam {
    /// The point `k` of the way back from its end along its curve.
    fn point(&self, k: f32) -> [f32; 4] {
        let r = 1.0 - k;
        let kk = k * k;
        let mut at = [1.0; 4];
        for c in 0..3 {
            at[c] = r * k * r * 3.0 * self.mid[c]
                + r * r * r * self.end[c]
                + kk * r * 3.0 * self.mid[c]
                + kk * k * self.start[c];
        }
        at
    }
}

/// A target Energy Rain bounces (0xe0 bytes at +0x4c10): its slot, frames left and in all, whether it moves (not
/// fixed in place), its rise (+0x34 from its place), velocity and lift, its tumble's turns.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounce {
    pub slot: u8,
    pub frames: i32,
    pub total: i32,
    pub free: bool,
    /// It tumbles (+0xd8: its reach at most 13 and its height at most 26); the matrix it started from (+0x00, the
    /// body's root; its place row's y the rise) and that y at the start (+0xa4, the lowest it goes).
    pub tumbles: bool,
    pub base: crate::chr::elements::Mat,
    pub start_y: f32,
    pub height: f32,
    pub velocity: f32,
    pub lift: f32,
    pub spin: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Under water (10007150): the push toward the targets' centre (1.2 a frame at first, +0x5004) and what it
    /// loses each frame (+0x5014: the push over −frames).
    pub push: [f32; 3],
    pub slow: [f32; 3],
}

/// What a Slice & Dice file keeps where (391 on land, 448 under water): the battles with a path of their own
/// and the bodies whose id gives one, their ends (land: x, z pairs; under water: x, y, z points 0x10 apart),
/// the motion lists of the run, of the slash (by side, then by the turn's way: toward lower, toward higher) and
/// of the own path's slash (lower, higher), the slash's sounds, its part record and its scale's two constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliceFile {
    pub water: bool,
    pub battles: u32,
    pub by_ids: u32,
    pub battle_ends: [u32; 2],
    pub id_ends: [u32; 2],
    pub run_motions: u32,
    pub slash_motions: [u32; 4],
    pub path_motions: [u32; 2],
    pub slash_sounds: u32,
    pub slash_record: u32,
    pub scale: [u32; 2],
}

/// 391.
pub const SLICE_LAND: SliceFile = SliceFile {
    water: false,
    battles: 0x1000_a024,
    by_ids: 0x1000_a268,
    battle_ends: [0x1000_a098, 0x1000_a0a0],
    id_ends: [0x1000_a1c0, 0x1000_a1c8],
    run_motions: 0x1000_a6e0,
    slash_motions: [0x1000_a200, 0x1000_a218, 0x1000_a05c, 0x1000_a074],
    path_motions: [0x1000_a230, 0x1000_a6f4],
    slash_sounds: 0x1000_a168,
    slash_record: 1,
    scale: [0x1000_9264, 0x1000_9254],
};

/// 448 (under water): its battles' path ends are points (first 10009250, second 100092f8, by the battle's index),
/// by the target's id 100092e0 / 100092d0 (turned by that body's facing about its place); the slash's part is
/// record 0.
pub const SLICE_WATER: SliceFile = SliceFile {
    water: true,
    battles: 0x1000_91e8,
    by_ids: 0x1000_92f0,
    battle_ends: [0x1000_9250, 0x1000_92f8],
    id_ends: [0x1000_92e0, 0x1000_92d0],
    run_motions: 0x1000_9788,
    slash_motions: [0x1000_9280, 0x1000_92a0, 0x1000_91f8, 0x1000_9218],
    path_motions: [0x1000_92c0, 0x1000_979c],
    slash_sounds: 0x1000_9238,
    slash_record: 0,
    scale: [0x1000_826c, 0x1000_825c],
};

/// Slice & Dice's runner (its block +0x280 of the driver's): the battle's own path (+0xba8: its index in the
/// battles listed, −2 by the first target's id at +0xbac, −1 none), the circle it keeps inside (+0xbb0, radius
/// +0xb88) and the alternation of the listed paths' ends (+0xbb4), the state (+0xba4), the runs made and to make
/// (+0xb90 / +0xb94, one per hit) and the targets in hit order (+0xbbc), the frames left and in all (+0xb98 /
/// +0xb9c), the turn's frames (+0xba0), the side it passes on (+0xb8c), and its points: where the run started
/// (+0xa20), where it ends (+0x9d0), the point beside the target (+0x9e0, kept at +0x9f0), the step (+0xa00, 3.5
/// along the aim), the curve's ends (+0xa30 / +0xa40); the facing it had (+0x9a4) and the aim (+0x9b4, the turn
/// toward +0x9c4).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slice {
    pub battle: i32,
    pub by_id: i32,
    pub radius: f32,
    pub keep_in: bool,
    pub alternate: i32,
    pub state: i32,
    pub run: i32,
    pub runs: i32,
    pub order: Vec<u8>,
    pub frames: i32,
    pub total: i32,
    pub turn: i32,
    pub side: bool,
    pub base: [f32; 4],
    pub dest: [f32; 4],
    pub point: [f32; 4],
    pub near: [f32; 4],
    pub step: [f32; 4],
    pub from: [f32; 4],
    pub to: [f32; 4],
    pub facing: f32,
    pub aim: f32,
    pub turn_to: f32,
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
/// strike lands the hits (+0x534), a trailing blade's trail (+0x260: 64 sprites, two less a frame after the strike).
#[derive(Debug, Clone, PartialEq)]
pub struct Blade {
    pub part: usize,
    pub points: [[f32; 4]; 8],
    pub delay: i32,
    pub count: i32,
    pub mode: i32,
    pub hits: bool,
    pub trail: Option<Trail>,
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
            end_asked: false,
            clouds: Vec::new(),
            bolt: None,
            reached: Vec::new(),
            counts: [0; 2],
            other_motions: MotionSeq::default(),
            spray: None,
            stepped_eye: None,
            window: 0,
            counter: 0,
            paused: false,
            limit: false,
            swim: [[0.0; 4]; 2],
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
            slice: Slice::default(),
            rain: Rain::default(),
            lights: None,
            shots: Vec::new(),
            hue: None,
            karma: None,
            photon_wings: None,
            shell: None,
            metamorphosis: None,
            metamorphosis_first: None,
            angel: None,
            graviton: None,
            diamond: None,
            kozuka: None,
            machine: None,
            mind: None,
            hellbiter: None,
            wakizashi: None,
            zanmato: None,
            pull: None,
            blitz: None,
            reels: None,
            blurs: Vec::new(),
            hit_waits: Vec::new(),
            blender: None,
            sinking: None,
            tros_end: None,
            eater: None,
            thwack: None,
            geneaux: None,
            lunges: Vec::new(),
            jump_counts: [0; 2],
            quake: None,
            pad_shakes: Vec::new(),
            crane: None,
            returning: None,
            threaten: None,
            provoke: None,
            bribe: None,
            drains: Vec::new(),
            coins: Vec::new(),
            voice_started: false,
            throw: None,
            streaks: None,
            balls: None,
            burst: None,
            breath: None,
            haze: None,
            doll: None,
            stone_breath: None,
            meteor: None,
            summon: None,
            shiva: None,
            bahamut: None,
            yojimbo: None,
            magus: None,
            zooms: Vec::new(),
            hellfire: None,
            zoom: None,
        }
    }
}

/// 3π/2 less an angle, wrapped into ±π (the files' facing turn).
fn facing_turn(a: f32) -> f32 {
    let mut v = 4.712_389 - a;
    if v <= std::f32::consts::PI {
        if v < -std::f32::consts::PI {
            v += std::f32::consts::TAU;
        }
    } else {
        v -= std::f32::consts::TAU;
    }
    v
}

/// A turn wrapped into ±π.
pub(super) fn wrap(v: f32) -> f32 {
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

/// `v` turned about Y by `facing` (the matrix the files build: unit, rot X 0, rot Y).
/// Energy Rain's timeline task's tail (100013c0) until the end: the held matrix's place row the held place.
fn rain_hold_frame(od: &mut OverdriveState, h: &mut Host, attacker: u32) {
    let Some(m) = od.rain.held_matrix.as_mut() else { return };
    m[12..16].copy_from_slice(&od.rain.held);
    let m = *m;
    if let Some(api) = h.api.as_deref_mut() {
        api.set_org(attacker, Some(m));
    }
}

/// A lifted target's matrix (10004c50 / 10005480): the held body's, its rows scaled by the lift's scale, at
/// its place.
fn lift_matrix(api: &dyn super::sdk::EffectApi, handle: u32, l: &Lift) -> crate::chr::elements::Mat {
    let mut m = held_body_matrix(api, handle, l.turn);
    for (row, k) in l.scale.iter().enumerate() {
        for v in &mut m[row * 4..row * 4 + 3] {
            *v *= k;
        }
    }
    m[12..16].copy_from_slice(&l.at);
    m
}

/// A held body's matrix (10001530 / 10001b50's, then 0x528 / 0x520 / 0x524): the unit scaled by the body's model
/// size · 0.001 (0x454) times its own scale (0x3c / 0x40 / 0x44), turned about Z, X then Y; its place row the
/// zero point.
pub(super) fn held_body_matrix(
    api: &dyn super::sdk::EffectApi,
    handle: u32,
    turn: [f32; 3],
) -> crate::chr::elements::Mat {
    sized_body_matrix(api, handle, turn, 1.0)
}

/// [`held_body_matrix`] with its size times `unit` more (1000: the scene's own, 100074f0).
pub(super) fn sized_body_matrix(
    api: &dyn super::sdk::EffectApi,
    handle: u32,
    turn: [f32; 3],
    unit: f32,
) -> crate::chr::elements::Mat {
    sized_matrix(api.data_scale(handle), api.chr_scale(handle, 0xff, false), turn, unit)
}

/// [`sized_body_matrix`] of a model size and scale.
pub(super) fn sized_matrix(
    size: f32,
    scale: [f32; 3],
    turn: [f32; 3],
    unit: f32,
) -> crate::chr::elements::Mat {
    use crate::chr::elements::{rot_x, rot_y, rot_z};
    let k = size * 0.001;
    let mut m = crate::chr::elements::IDENTITY;
    m[0] = k * scale[0] * unit;
    m[5] = k * scale[1] * unit;
    m[10] = k * scale[2] * unit;
    rot_y(&rot_x(&rot_z(&m, turn[2]), turn[0]), turn[1])
}

/// A body the effect holds (its org matrix set) given the matrix `m` the effect rebuilt; a body not held keeps
/// its own (the effect's matrix is not what it follows).
pub(super) fn move_held(api: &mut dyn super::sdk::EffectApi, handle: u32, m: crate::chr::elements::Mat) {
    if api.chr_org(handle).is_some() {
        api.set_org(handle, Some(m));
    }
}

pub(super) fn turned_by(facing: f32, v: [f32; 4]) -> [f32; 4] {
    use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
    let m = rot_y(&rot_x(&IDENTITY, 0.0), facing);
    apply4(&m, v)
}

/// The leap and return curves (a quartic from `from` toward `to`, the curve's weights k1 and k2 on the middle
/// terms and k3 on the fourth): r·t·r²·4·d·k0 + r⁴·d + t²·r²·4·d·k1 + t²·r·t·4·d·k2 + from.
pub(super) fn curve(t: f32, from: f32, to: f32, k: [f32; 3]) -> f32 {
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
pub(super) fn turned(f: f32) -> f32 {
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
        if matches!(od.layout.kind, Overdrive::VenomShot | Overdrive::StaccatoSprays | Overdrive::Transform) {
            self.geneaux_set_up(t, &mut od, h);
            t.overdrive = Some(od);
            return;
        }
        let moves = match od.layout.kind {
            Overdrive::SonicBoom => Some(
                Effect::sonic_boom_set_up as fn(&mut Effect, &mut Toolkit, &mut OverdriveState, &mut Host),
            ),
            Overdrive::SonicWings => Some(Effect::sonic_wings_set_up as _),
            Overdrive::SonicWave => Some(Effect::sonic_wave_set_up as _),
            Overdrive::Crane => Some(Effect::crane_set_up as _),
            Overdrive::AeonReturn => Some(Effect::return_set_up as _),
            Overdrive::Threaten => Some(Effect::threaten_set_up as _),
            Overdrive::Provoke => Some(Effect::provoke_set_up as _),
            Overdrive::Bribe => Some(Effect::bribe_set_up as _),
            Overdrive::Drain => Some(Effect::drain_set_up as _),
            Overdrive::SpareChange => Some(Effect::spare_change_set_up as _),
            Overdrive::ThrowOne => Some(Effect::throw_one_set_up as _),
            Overdrive::ThrowSeveral => Some(Effect::throw_several_set_up as _),
            Overdrive::Lancet => Some(Effect::lancet_set_up as _),
            Overdrive::Balls => Some(Effect::balls_set_up as _),
            Overdrive::Charge => Some(Effect::charge_set_up as _),
            Overdrive::Reach => Some(Effect::reach_set_up as _),
            Overdrive::Bolt => Some(Effect::bolt_set_up as _),
            Overdrive::Leap => Some(Effect::leap_set_up as _),
            Overdrive::Loom => Some(Effect::loom_set_up as _),
            Overdrive::Spray => Some(Effect::spray_set_up as _),
            Overdrive::Vanish => Some(Effect::vanish_set_up as _),
            Overdrive::ShellEnd => Some(Effect::shell_set_up as _),
            Overdrive::Metamorphosis => Some(Effect::metamorphosis_set_up as _),
            Overdrive::MetamorphosisFirst => Some(Effect::metamorphosis_first_set_up as _),
            Overdrive::AngelLife => Some(Effect::angel_set_up as _),
            Overdrive::GigaGraviton => Some(Effect::graviton_set_up as _),
            Overdrive::HeavenlyStrike => Some(Effect::heavenly_strike_set_up as _),
            Overdrive::DiamondDust | Overdrive::DiamondShort => Some(Effect::diamond_set_up as _),
            Overdrive::Kozuka => Some(Effect::kozuka_set_up as _),
            Overdrive::Wakizashi => Some(Effect::wakizashi_set_up as _),
            Overdrive::Zanmato | Overdrive::ZanmatoShort => Some(Effect::zanmato_set_up as _),
            Overdrive::Bursts => Some(Effect::bursts_set_up as _),
            Overdrive::GroundPart => Some(Effect::ground_part_set_up as _),
            Overdrive::Pair => Some(Effect::pair_set_up as _),
            Overdrive::PlacedPart => Some(Effect::placed_part_set_up as _),
            Overdrive::Turning => Some(Effect::turning_set_up as _),
            Overdrive::Arrival => Some(Effect::arrival_set_up as _),
            Overdrive::Sweep => Some(Effect::sweep_set_up as _),
            Overdrive::Wave => Some(Effect::wave_set_up as _),
            Overdrive::Vast => Some(Effect::vast_set_up as _),
            Overdrive::Spatter => Some(Effect::spatter_set_up as _),
            Overdrive::Smoke => Some(Effect::smoke_set_up as _),
            Overdrive::Bulldoze => Some(Effect::bulldoze_set_up as _),
            Overdrive::Gatling => Some(Effect::gatling_set_up as _),
            Overdrive::Desperado => Some(Effect::desperado_set_up as _),
            Overdrive::ManaBeam => Some(Effect::beam_set_up as _),
            Overdrive::MindBlast => Some(Effect::mind_blast_set_up as _),
            Overdrive::Hellbiter | Overdrive::HellbiterShort => Some(Effect::hellbiter_set_up as _),
            Overdrive::Voodoo => Some(Effect::voodoo_set_up as _),
            Overdrive::FoeMove | Overdrive::SonicTail => Some(Effect::foe_move_set_up as _),
            Overdrive::Breath => Some(Effect::breath_set_up as _),
            Overdrive::StoneBreath => Some(Effect::stone_breath_set_up as _),
            Overdrive::MeteorStrike => Some(Effect::meteor_strike_set_up as _),
            Overdrive::IfritSummon | Overdrive::IfritFoeSummon | Overdrive::IfritShort => {
                Some(Effect::ifrit_summon_set_up as _)
            }
            Overdrive::ShivaSummon | Overdrive::ShivaFoeSummon | Overdrive::ShivaShort => {
                Some(Effect::shiva_set_up as _)
            }
            Overdrive::BahamutSummon | Overdrive::BahamutFoeSummon | Overdrive::BahamutShort => {
                Some(Effect::bahamut_set_up as _)
            }
            Overdrive::YojimboSummon | Overdrive::YojimboFoeSummon | Overdrive::YojimboShort => {
                Some(Effect::yojimbo_set_up as _)
            }
            Overdrive::MagusSummon | Overdrive::MagusFoeSummon | Overdrive::MagusShort => {
                Some(Effect::magus_set_up as _)
            }
            Overdrive::Hellfire => Some(Effect::hellfire_set_up as _),
            Overdrive::HellfireFoe => Some(Effect::hellfire_foe_set_up as _),
            Overdrive::RonsoSelfDestruct => Some(Effect::ronso_self_destruct_set_up as _),
            Overdrive::KilikaAfter => Some(Effect::burst_set_up as _),
            Overdrive::Karma => Some(Effect::karma_set_up as _),
            Overdrive::PhotonWings => Some(Effect::photon_wings_set_up as _),
            Overdrive::EchuillesEnd => Some(Effect::echuilles_end_set_up as _),
            Overdrive::Blender => Some(Effect::blender_set_up as _),
            Overdrive::TrosEnd => Some(Effect::tros_end_set_up as _),
            Overdrive::EaterDeath => Some(Effect::eater_death_set_up as _),
            Overdrive::Sigh => Some(Effect::sigh_set_up as _),
            Overdrive::Thwack => Some(Effect::thwack_set_up as _),
            Overdrive::Gnaw => Some(Effect::gnaw_set_up as _),
            Overdrive::SelfDestruct => Some(Effect::self_destruct_set_up as _),
            Overdrive::Jump => Some(Effect::jump_set_up as _),
            Overdrive::Earthquake => Some(Effect::quake_set_up as _),
            _ => None,
        };
        if let Some(set_up) = moves {
            set_up(self, t, &mut od, h);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::TrailShots {
            self.trail_shots_set_up(t, &mut od, h);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::FadeAway {
            // 100013a0: part record 0 (scale 1000_427c) 30 frames on, its callback on its first frame (10001ee0),
            // at the attacker's place, turned 3π/2 less its facing, its origin 5 back, the sound sequence
            // (1000_5078) on it; the attacker's motion sequence (1000_5024); the end task (kind 0, 10001540).
            od.ended = false;
            let handle = t.frame.targets.attacker_handle;
            let (at, facing) =
                h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(handle), a.chr_facing(handle)));
            let mut p =
                self.start_sdk_part(h, 0, self.space.f32(0x1000_427c), 0, Some(Callback::ShadeFade(0x28)));
            p.delay = 0x1e;
            p.offset = [at[0], at[1], at[2], 1.0];
            p.turn[1] = facing_turn(facing);
            p.origin[2] = -5.0;
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: 0x1000_5078,
                ..SoundSeq::default()
            });
            p.sounds = Some(t.frame.sounds.len() - 1);
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            let slot = t.frame.targets.attacker;
            od.motions = MotionSeq {
                list: 0x1000_5024,
                target: -1,
                slot,
                handle,
                at: -1,
                done: false,
                wait: 1,
                mode: 0,
                ..MotionSeq::default()
            };
            t.frame.tasks.add(0, Job::MotionEnd);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::SalvageReturn {
            // 10001340: part record 0 (scale 1000_4280, starting after 0x98 frames, its callback on its first frame:
            // 10002200 puts the frame argument in the delay +0x114) at the actor's place; part
            // record 1 (scale 1000_427c) there with the height of its option point 6 less 5; the sound sequence
            // (1000_5078) following the actor (kind 0); its motion sequence (1000_5024, the character engine's);
            // the end task (kind 0).
            od.ended = false;
            let handle = t.frame.targets.attacker_handle;
            let (at, point) = h
                .api
                .as_deref()
                .map_or(([0.0; 3], [0.0; 4]), |a| (a.chr_position(handle), a.chr_point(handle, 6)));
            let mut first =
                self.start_sdk_part(h, 0, self.space.f32(0x1000_4280), 0, Some(Callback::ShadeFade(0x14)));
            first.delay = 0x98;
            first.offset = [at[0], at[1], at[2], 1.0];
            t.frame.parts.push(first);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            let mut second = self.start_sdk_part(h, 1, self.space.f32(0x1000_427c), 0, None);
            second.offset = [at[0], point[1] - 5.0, at[2], 1.0];
            t.frame.parts.push(second);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: 0x1000_5078,
                ..SoundSeq::default()
            });
            let n = t.frame.sounds.len() - 1;
            t.frame.tasks.add(0, Job::FollowSounds(n));
            od.motions = MotionSeq {
                list: 0x1000_5024,
                target: -1,
                slot: 0x14,
                handle,
                at: -1,
                done: false,
                wait: 1,
                mode: 1,
                ..MotionSeq::default()
            };
            t.frame.tasks.add(0, Job::MotionEnd);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::HueFade {
            self.hue_fade_set_up(t, &mut od, h);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::Reels {
            self.reels_set_up(t, &mut od, h);
            od.finals.push(Final::ReelDim);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::SinsPull {
            self.sins_pull_set_up(t, &mut od);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::TempleLights {
            // 10004630: the timeline (register 0 set by its first opcode), the lights and their task (kind 1;
            // 100023d0), the timeline and parts task (kind 0, 100043a0).
            od.ended = false;
            od.motions.done = true;
            od.script = Script { pc: od.layout.script, ..Script::default() };
            od.lights = self.temple_lights_init(h).map(Box::new);
            t.frame.tasks.add(1, Job::LightRamps);
            t.frame.tasks.add(0, Job::EventTimeline);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::SinsVictory {
            // 10001520: the timeline alone (its parts' task is the picture's, 100014e0 takes it off).
            od.ended = false;
            od.motions.done = true;
            od.script = Script { pc: od.layout.script, ..Script::default() };
            t.frame.tasks.add(0, Job::EventTimeline);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::DoorBlast {
            self.door_blast_set_up(t, &mut od);
            t.overdrive = Some(od);
            return;
        }
        if od.layout.kind == Overdrive::FlintSparks {
            // 100019b0: the timeline (its pc, running, no per-frame callback), the sprite parameters' task
            // (kind 1), the sprite pool of 0x100 and its task (kind 0), the timeline and parts task (kind 2).
            od.ended = false;
            od.motions.done = true;
            od.script = Script { pc: od.layout.script, ..Script::default() };
            od.sprites = Some(super::timeline::SpritePool::with_size(0x100));
            t.frame.tasks.add(1, Job::SpriteParams);
            t.frame.tasks.add(0, Job::Sprites);
            t.frame.tasks.add(2, Job::EventTimeline);
            t.overdrive = Some(od);
            return;
        }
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
            // 0447 (10004b30) the same way.
            Overdrive::SpiralCut | Overdrive::SpiralCutWater => {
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
            // 10003d10: the group's programs patched (10003e40), 100013c0 (the battle's path, the circle, the
            // targets' push weight −1), the timeline task (10001310), the sprite pool (10005a70, kind 0), the parts
            // task (10001380).
            // 10003d60: the group's programs patched (10004070, kind 0x3520), the limit read now, the attacker's
            // turn toward its target (0x864: mode 2 over 10, slowing 4), the timeline task (100013c0), the parts
            // task (10001460).
            // (Set up before the battle's shared start.)
            Overdrive::FlintSparks
            | Overdrive::DoorBlast
            | Overdrive::TempleLights
            | Overdrive::SinsVictory
            | Overdrive::HueFade
            | Overdrive::SinsPull
            | Overdrive::Reels
            | Overdrive::SalvageReturn
            | Overdrive::FadeAway
            | Overdrive::TrailShots
            | Overdrive::EchuillesEnd
            | Overdrive::KilikaAfter
            | Overdrive::Karma
            | Overdrive::PhotonWings
            | Overdrive::TrosEnd
            | Overdrive::EaterDeath
            | Overdrive::Sigh
            | Overdrive::Blender
            | Overdrive::Thwack
            | Overdrive::VenomShot
            | Overdrive::StaccatoSprays
            | Overdrive::Transform
            | Overdrive::Gnaw
            | Overdrive::SelfDestruct
            | Overdrive::Jump
            | Overdrive::Earthquake
            | Overdrive::SonicWings
            | Overdrive::SonicBoom
            | Overdrive::SonicWave
            | Overdrive::Crane
            | Overdrive::AeonReturn
            | Overdrive::Threaten
            | Overdrive::Provoke
            | Overdrive::Bribe
            | Overdrive::Drain
            | Overdrive::SpareChange
            | Overdrive::ThrowOne
            | Overdrive::ThrowSeveral
            | Overdrive::Lancet
            | Overdrive::Balls
            | Overdrive::Charge
            | Overdrive::Reach
            | Overdrive::Bolt
            | Overdrive::Leap
            | Overdrive::Loom
            | Overdrive::Spray
            | Overdrive::Vanish
            | Overdrive::ShellEnd
            | Overdrive::Metamorphosis
            | Overdrive::MetamorphosisFirst
            | Overdrive::AngelLife
            | Overdrive::GigaGraviton
            | Overdrive::HeavenlyStrike
            | Overdrive::DiamondDust
            | Overdrive::DiamondShort
            | Overdrive::Kozuka
            | Overdrive::Wakizashi
            | Overdrive::Zanmato
            | Overdrive::ZanmatoShort
            | Overdrive::Bursts
            | Overdrive::GroundPart
            | Overdrive::Pair
            | Overdrive::PlacedPart
            | Overdrive::Turning
            | Overdrive::Arrival
            | Overdrive::Sweep
            | Overdrive::Wave
            | Overdrive::Vast
            | Overdrive::Spatter
            | Overdrive::Smoke
            | Overdrive::FoeMove
            | Overdrive::Bulldoze
            | Overdrive::Voodoo
            | Overdrive::Gatling
            | Overdrive::Desperado
            | Overdrive::ManaBeam
            | Overdrive::MindBlast
            | Overdrive::Hellbiter
            | Overdrive::HellbiterShort
            | Overdrive::SonicTail
            | Overdrive::StoneBreath
            | Overdrive::MeteorStrike
            | Overdrive::IfritSummon
            | Overdrive::IfritFoeSummon
            | Overdrive::IfritShort
            | Overdrive::ShivaSummon
            | Overdrive::ShivaFoeSummon
            | Overdrive::ShivaShort
            | Overdrive::BahamutSummon
            | Overdrive::BahamutFoeSummon
            | Overdrive::BahamutShort
            | Overdrive::YojimboSummon
            | Overdrive::YojimboFoeSummon
            | Overdrive::YojimboShort
            | Overdrive::MagusSummon
            | Overdrive::MagusFoeSummon
            | Overdrive::MagusShort
            | Overdrive::Hellfire
            | Overdrive::HellfireFoe
            | Overdrive::RonsoSelfDestruct
            | Overdrive::Breath => {}
            Overdrive::EnergyRain if self.rain_water() => {
                // 10007930 / 10005500: no programs patched; the attacker's place and facing kept, the limit read,
                // no turn toward a target; the timeline and the parts tasks.
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let at = api.chr_position(t.frame.targets.attacker_handle);
                let place = [at[0], at[1], at[2], 1.0];
                let aim = turned(api.chr_facing(t.frame.targets.attacker_handle));
                od.rain = Rain { aim, place, held: place, ..Rain::default() };
                od.limit = api.damage_limit(t.id as u8, first) != 0;
                od.after_image = u32::MAX;
                t.frame.tasks.add(1, Job::Timeline);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            Overdrive::EnergyRain => {
                self.patch_programs(0x3520);
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                od.limit = api.damage_limit(t.id as u8, first) != 0;
                let slot = t
                    .frame
                    .targets
                    .slots
                    .get(od.rain.target as usize)
                    .copied()
                    .unwrap_or(t.frame.targets.attacker);
                api.turn(t.frame.targets.attacker, 2, 0, slot, 10, 4);
                t.frame.tasks.add(1, Job::Timeline);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            Overdrive::SliceDice => {
                // (100074e0, the file under water, patches no programs.)
                if !self.slice_file().water {
                    self.patch_programs(0x3420);
                }
                self.slice_set_up(t, &mut od, api);
                t.frame.tasks.add(1, Job::Timeline);
                od.sprites = Some(super::timeline::SpritePool::new());
                t.frame.tasks.add(0, Job::Sprites);
                t.frame.tasks.add(2, Job::OverdriveParts);
            }
            Overdrive::BlitzAce => self.blitz_set_up(t, &mut od, api),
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
        // Energy Rain's timeline task (100013c0) has no pause test: the held place moves on while paused.
        if paused && od.layout.kind == Overdrive::EnergyRain {
            rain_hold_frame(&mut od, h, t.frame.targets.attacker_handle);
        }
        if !paused {
            let motions = self.step_motions(t, &mut od, h);
            if od.layout.kind == Overdrive::BlitzAce && !(ended && motions) {
                self.blitz_frame(&mut od, h, t.frame.targets.attacker_handle);
            }
            if od.layout.kind == Overdrive::EnergyRain && !(ended && motions) {
                rain_hold_frame(&mut od, h, t.frame.targets.attacker_handle);
            }
            if ended && motions {
                od.ended = true;
                if od.layout.kind == Overdrive::BlitzAce {
                    self.blitz_end(t, &mut od, h);
                }
                let lit = matches!(
                    od.layout.kind,
                    Overdrive::DragonFang | Overdrive::SpiralCut | Overdrive::SpiralCutWater
                );
                let own_end = matches!(
                    od.layout.kind,
                    Overdrive::SpiralCut
                        | Overdrive::SpiralCutWater
                        | Overdrive::SliceDice
                        | Overdrive::EnergyRain
                        | Overdrive::BlitzAce
                );
                if od.layout.kind == Overdrive::EnergyRain {
                    // 100014a0: the attacker let go; the beams' shapes given back (10004830). (Under water,
                    // 100055e0, the parts task lets it go: 10005450.)
                    if !self.rain_water()
                        && let Some(api) = h.api.as_deref_mut()
                    {
                        api.hold_body(t.frame.targets.attacker, false);
                    }
                    od.rain.held_matrix = None;
                    log::trace!("effect {}: the beams' trail shapes are released", self.magic);
                }
                if od.layout.kind == Overdrive::SliceDice {
                    // 10001310's end: the targets' push weight back (10001630 with 1), the sprites given back
                    // (10006140).
                    if let Some(api) = h.api.as_deref_mut() {
                        for &s in &t.frame.targets.slots {
                            api.set_weight(s, 1);
                        }
                    }
                    if let Some(pool) = od.sprites.as_ref() {
                        self.release_sprite_pool(pool);
                    }
                }
                if let Some(api) = h.api.as_deref_mut() {
                    // Spiral Cut's and Slice & Dice's ends (10001530, 10001310) have no pause to lift.
                    if !own_end {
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
    /// A toolkit event effect's timeline and parts task (0367's 10001370, 0480's 100043a0): the timeline's frame,
    /// then the parts' (with the overdrive callbacks); true once both are done (0480 then puts its lights back:
    /// 10002760).
    pub(super) fn event_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return false };
        let ended = self.step_overdrive_script(t, &mut od, h);
        let aim = od.aim;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        let done = ended && none;
        if done
            && let Some(l) = t.overdrive.as_mut().and_then(|od| od.lights.take())
            && let Some(api) = h.api.as_deref_mut()
        {
            for (i, d) in l.dirs_kept.iter().enumerate() {
                api.set_light_dir(i as i32, *d);
            }
            for (i, c) in l.colours_kept.iter().enumerate() {
                api.set_light_colour3(i as i32, *c);
            }
        }
        done
    }

    /// 0318's end task (100014d0): the motion sequence's frame, the parts'; once both are done, the actor's
    /// effects hidden (0x404 with 1). True then.
    pub(super) fn motion_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return false };
        let moved = self.step_motions(t, &mut od, h);
        let aim = od.aim;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        if moved && none {
            let kind = t.overdrive.as_ref().map(|od| od.layout.kind);
            let tg = &t.frame.targets;
            if kind == Some(Overdrive::TrailShots) {
                // 10003bf0: the trails' sprites given back (100021f0).
                self.release_trails(t);
                return true;
            }
            if let Some(api) = h.api.as_deref_mut() {
                if kind == Some(Overdrive::FadeAway) {
                    // 0x3b8 MsSetChrVisibleAppear(attacker, 0).
                    api.set_visible(tg.attacker, 1, 0);
                } else if !tg.actor && tg.attacker < 0x20 {
                    // 0x4a0 MsSetMonVisible(attacker, 0).
                    api.set_visible(tg.attacker, 2, 0);
                } else {
                    api.hide_effect(tg.attacker_handle, true);
                }
            }
            return true;
        }
        false
    }

    /// 0672's set-up (10001d50, after the toolkit's start): the actor's place at its ground height and its facing
    /// turn (10001500); its texture records' bases (100016a0: image records 0x3c00, CLUT records 12000, then
    /// both −1) and its flag bit 0 on (Ch_SetCalcNorm); its own CLUT copy and the HSV pass (0x564, 0x574; not
    /// for a stone body); the part pool; the timeline; the display flag 4 (0x43c); the timeline task (10001480,
    /// kind 1) and the parts task (100014c0, kind 2).
    fn hue_fade_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let stone = hue_body_stone(h, handle);
        let mut hf = HueFade { pool: vec![None; HUE_POOL], ..HueFade::default() };
        if let Some(api) = h.api.as_deref_mut() {
            hf.facing = facing_turn(api.chr_facing(handle));
            let at = api.chr_position(handle);
            hf.place = [at[0], api.chr_ground(handle), at[2], 1.0];
            api.set_texture_base(handle, false, -1, 0x3c00);
            api.set_texture_base(handle, true, -1, 12000);
            api.set_texture_base(handle, false, -1, -1);
            api.set_texture_base(handle, true, -1, -1);
            api.set_calc_norm(handle, true);
            if !stone {
                api.clut_copy(handle, true);
                api.hsv_make(handle);
            }
        }
        if !stone {
            hue_weapon(self.magic, h, handle);
        }
        od.motions.done = true;
        od.hue = Some(Box::new(hf));
        od.script = Script { pc: od.layout.script, ..Script::default() };
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(1, Job::HueScript);
        t.frame.tasks.add(2, Job::HueParts);
    }

    /// 0672's timeline task (10001480, kind 1): the timeline's frame, then the motion sequence's; once the timeline
    /// has ended the block says so (+0x5c0) and the task goes.
    pub(super) fn hue_script(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let ended = self.step_overdrive_script(t, &mut od, h);
        self.step_motions(t, &mut od, h);
        let mut out = TaskEnd::Keep;
        if ended {
            if let Some(hf) = od.hue.as_mut() {
                hf.ended = true;
            }
            out = TaskEnd::Free;
        }
        t.overdrive = Some(od);
        out
    }

    /// 0672's parts task (100014c0, kind 2): the parts' frame; with none left and the timeline over, every frame
    /// the end (100015f0: the body's CLUTs back from the kept colours (PS2 records), its CLUT copy freed (0x568),
    /// its flag bit 0 off (0x63c)) and btl_on_event_done (0x358).
    pub(super) fn hue_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let aim = t.overdrive.as_ref().map_or(0.0, |od| od.aim);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        let ended = t.overdrive.as_ref().and_then(|od| od.hue.as_ref()).is_some_and(|hf| hf.ended);
        if none && ended {
            let handle = t.frame.targets.attacker_handle;
            let stone = hue_body_stone(h, handle);
            if let Some(api) = h.api.as_deref_mut() {
                if !stone {
                    api.clut_copy(handle, false);
                }
                api.set_calc_norm(handle, false);
                api.effect_done(t.id);
            }
        }
        TaskEnd::Keep
    }

    /// 0672's shell task (10001710, kind 0): its alpha the frames in so far over 60 (then the frames out left
    /// over 500) of 0x50, its scroll on by 0.01 (past 1, less 1); the shell drawn (10001310); once out, the task
    /// goes.
    pub(super) fn hue_shell(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(hf) = t.overdrive.as_mut().and_then(|od| od.hue.as_mut()) else { return TaskEnd::Free };
        let alpha = if hf.in_left < 1 {
            hf.out_left -= 1;
            hf.out_left * 0x50 / hf.out_total
        } else {
            hf.in_left -= 1;
            (hf.in_total - hf.in_left) * 0x50 / hf.in_total
        };
        hf.scroll += 0.01;
        if 1.0 < hf.scroll {
            hf.scroll -= 1.0;
        }
        let out = hf.out_left < 1;
        let scroll = hf.scroll;
        // The shell (10001310, called at 1000182d): the OEF2's kind-2 entry 7 (0xb3c), its texture words to 0xdd4
        // (645450: the effects' texture lookup; none loaded: nothing set this frame), then 0xe24 (642e00 → 6c5b80)
        // with the attacker's render instance (+0x830), the unit matrix (0x3ac, pppFpSetStickPos), 0.0, the
        // scroll, 0x37fba882 twice, the colour (0.75, 0.75, 1, alpha · 128 / 128 × 1/128) and
        // calculateVFXSP_AlphaFunction(0x48) = 2, which is not 0x10: a specular slot of mode 3
        // (SpecularPass_nolight_akaza2) with Specular_SpecialVector2 (0, scroll, 3.0e-5, 3.0e-5),
        // Specular_SpecialVector1 the colour, Specular_SpecialMat1 the matrix; 6c56f0 sets its VFX draw event 4
        // here among the effects (0x2a0 is none of its four exceptions). Trace: re/spec/chr-passes.md.
        let handle = t.frame.targets.attacker_handle;
        let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 2, 7);
        if record == 0 {
            log_once(self.magic, "GAP: effect 672: the shell's OEF2 texture entry (kind 2, 7) is empty");
        } else if let Some(body) = h.api.as_deref().and_then(|api| api.body_key(handle)) {
            let tiny = f32::from_bits(0x37fb_a882);
            self.render.push(super::RenderCall::Specular(Box::new(super::SpecularDraw {
                last: false,
                body,
                mode: 3,
                texture: super::vfx::Texture::from_words(self.space.u32(record), self.space.u32(record + 4)),
                parameters: super::SpecularParameters::still(
                    crate::chr::elements::IDENTITY,
                    [0.75, 0.75, 1.0, (alpha * 0x80 / 0x80) as f32 * 0.007_812_5],
                    [0.0, scroll, tiny, tiny],
                ),
            })));
        }
        if out { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0672's hue shift task (10001b80, kind 1): its frames left down to 0; with n left the body's hue
    /// (0x50 − n) · 0x100 / 0x50, saturation (n − 0x50) · 0x40 / 0x50, value (n − 0x50) · 0x28 / 0x50 (0x570, not
    /// for a stone body); at 0 the task goes.
    pub(super) fn hue_shift(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(hf) = t.overdrive.as_mut().and_then(|od| od.hue.as_mut()) else { return TaskEnd::Free };
        if 0 < hf.hue_left {
            hf.hue_left -= 1;
        }
        let n = hf.hue_left;
        let stone = hue_body_stone(h, handle);
        if !stone {
            if let Some(api) = h.api.as_deref_mut() {
                api.hsv_set(
                    handle,
                    (0x50 - n) * 0x100 / 0x50,
                    (n - 0x50) * 0x40 / 0x50,
                    (n - 0x50) * 0x28 / 0x50,
                    0,
                );
            }
            hue_weapon(self.magic, h, handle);
        }
        if n < 1 { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0672's spawner (100018e0 / 10001a30, per frame from register 0): register 0 counts down; at 0 it is
    /// 5–10 again (the C runtime's rand() % 6 + 5) and a free pool record (100037b0) takes a part with
    /// `program` (10003b50: scale (1 + up to 0.2 either way) × 0.3, op_random) at the actor's place, turned by its
    /// facing turn, its origin x 30 ± 30, y −60 ± `spread`, z 30 ± 30. A full pool spawns nothing.
    fn hue_spawn(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        program: u32,
        spread: f32,
    ) {
        let r0 = &mut od.script.registers[0];
        *r0 = r0.wrapping_sub(1);
        if 0 < *r0 as i32 {
            return;
        }
        let mut dummy = crate::ppp::Part::default();
        let n = self.run_part(h, false, &mut dummy, |r, _| r.crt.rand() % 6 + 5);
        od.script.registers[0] = n as u32;
        let Some(hf) = od.hue.as_mut() else { return };
        let Some(slot) = hf.take(&t.frame) else { return };
        let scale = self.run_part(h, false, &mut dummy, |r, _| ((r.vu_sym(0.2) as f32) + 1.0) * 0.3);
        let mut p = self.start_sdk_part(h, program, scale, 0, None);
        p.offset = hf.place;
        p.turn[1] = hf.facing;
        let origin = self.run_part(h, false, &mut dummy, |r, _| {
            let x = r.vu_sym(30.0) as f32 + 30.0;
            let y = r.vu_sym(spread) as f32 - 60.0;
            let z = r.vu_sym(30.0) as f32 + 30.0;
            [x, y, z]
        });
        p.origin = [origin[0], origin[1], origin[2], 1.0];
        hf.put(slot, &mut t.frame, p);
    }

    /// 0480's light set-up (100023d0): each light's direction and colour (and the ambient's) kept; each light's
    /// turn from its direction reversed (pitch atan2(−y, √(z² + x²)), yaw 3π/2 − atan2(−z, −x), wrapped), the
    /// ramps at their values.
    pub(super) fn temple_lights_init(&mut self, h: &mut Host) -> Option<LightRamps> {
        let api = h.api.as_deref()?;
        let mut l = LightRamps::default();
        for i in 0..3 {
            l.dirs_kept[i] = api.light_dir(i as i32);
            l.colours_kept[i] = api.light_colour(i as i32);
        }
        l.colours_kept[3] = api.light_colour(3);
        for i in 0..3 {
            let v = light_turn(l.dirs_kept[i]);
            l.turns[i] = Ramp { current: v, from: v, to: v, left: 0, total: 1 };
        }
        for i in 0..4 {
            let c = l.colours_kept[i];
            l.colours[i] = Ramp { current: c, to: c, left: 0, total: 1, ..Ramp::default() };
        }
        Some(l)
    }

    /// 0480's light task (100029a0, kind 1): each light's turn eased toward its ramp's end (the shorter way
    /// round, wrapped), its direction the turn's (X, then Y) of (0, 0, 1); each colour eased (w 1).
    pub(super) fn temple_lights_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(l) = t.overdrive.as_mut().and_then(|od| od.lights.as_mut()) else { return TaskEnd::Free };
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        let pi = std::f32::consts::PI;
        let ease = |r: &mut Ramp| {
            if r.left > 0 {
                r.left -= 1;
            }
            r.left as f32 / r.total as f32
        };
        for i in 0..4 {
            if i < 3 {
                let r = &mut l.turns[i];
                let k = ease(r);
                for c in 0..2 {
                    let a = r.from[c];
                    let mut b = r.to[c];
                    if 0.0 <= a {
                        if b < 0.0 && pi < a - b {
                            b = b + pi + pi;
                        }
                    } else if 0.0 < b && pi < b - a {
                        b = -pi - (pi - b);
                    }
                    let mut v = (1.0 - k) * b + a * k;
                    if v <= pi {
                        if v < -pi {
                            v += std::f32::consts::TAU;
                        }
                    } else {
                        v -= std::f32::consts::TAU;
                    }
                    r.current[c] = v;
                }
                use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
                let m = rot_y(&rot_x(&IDENTITY, r.current[0]), r.current[1]);
                api.set_light_dir(i as i32, apply4(&m, [0.0, 0.0, 1.0, 1.0]));
            }
            let r = &mut l.colours[i];
            let k = ease(r);
            let j = 1.0 - k;
            r.current =
                [r.to[0] * j + r.from[0] * k, r.to[1] * j + r.from[1] * k, r.to[2] * j + r.from[2] * k, 1.0];
            api.set_light_colour3(i as i32, r.current);
        }
        TaskEnd::Keep
    }

    /// 0367's sparks (100015c0) at `at`: one to three (the C runtime's rand() % 3 + 1) of OEF2 kind 9's entry 0
    /// (moving up to 0.4 each way, turned at random, (1 + up to 0.5) × 0.1 the size, frames to their end, its
    /// colour to alpha 0x20), then three of entry 1 (up to 2 sideways, 2 down, (1 + up to 0.5) × 0.005 the size,
    /// 16 frames fading to alpha 0); each lifted −10 in the work matrix. A full pool ends the spawning.
    fn flint_sparks(&mut self, od: &mut OverdriveState, h: &mut Host, at: [f32; 4]) {
        let Some(mut pool) = od.sprites.take() else { return };
        let shapes = [
            super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 0),
            super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 1),
        ];
        let mut dummy = super::Part::default();
        self.run_part(h, false, &mut dummy, |r, _| {
            let first = r.crt.rand() % 3 + 1;
            let mut spawn = |r: &mut super::Run, kind: usize| -> bool {
                let Some(i) = pool.take() else { return false };
                let (vx, vy, vz) = if kind == 0 {
                    (r.vu_sym(0.4) as f32, r.vu_sym(0.4) as f32, r.vu_sym(0.4) as f32)
                } else {
                    let vx = r.vu_sym(2.0) as f32;
                    (vx, 2.0, r.vu_sym(2.0) as f32)
                };
                let angle = r.vu_sym(std::f32::consts::TAU) as f32;
                let size = r.vu_unit(0.5) as f32;
                let s = &mut pool.sprites[i];
                s.colour_from = [0x80; 4];
                s.colour_to = [0x80, 0x80, 0x80, if kind == 0 { 0x20 } else { 0 }];
                s.faded = 0;
                s.shape = shapes[kind];
                s.frame = -1;
                s.animating = true;
                s.frame_time = 0x200;
                s.position = at;
                s.velocity = [vx, vy, vz];
                s.angle = angle;
                s.life = if kind == 0 { -1 } else { 0x10 };
                s.fade_frames = if kind == 0 { 0 } else { 0x10 };
                s.scale = (size + 1.0) * if kind == 0 { 0.1 } else { 0.005 };
                s.flags = 1;
                s.lift = -10.0;
                true
            };
            for _ in 0..first {
                if !spawn(r, 0) {
                    return;
                }
            }
            for _ in 0..3 {
                if !spawn(r, 1) {
                    return;
                }
            }
        });
        od.sprites = Some(pool);
    }

    pub(super) fn overdrive_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let kind = t.overdrive.as_ref().map(|od| od.layout.kind);
        // Spiral Cut's and Slice & Dice's parts tasks (100013f0, 10001380) have no pause test.
        let paused = h.api.as_deref().is_some_and(|a| a.effect_pause());
        if paused
            && !matches!(
                kind,
                Some(
                    Overdrive::SpiralCut
                        | Overdrive::SpiralCutWater
                        | Overdrive::SliceDice
                        | Overdrive::EnergyRain
                )
            )
        {
            return TaskEnd::Keep;
        }
        // Slice & Dice's also waits for its sprites (101fd9c4).
        let sprites_left = kind == Some(Overdrive::SliceDice)
            && t.overdrive
                .as_ref()
                .and_then(|od| od.sprites.as_ref())
                .is_some_and(|p| p.sprites.iter().any(|s| s.live));
        let aim = t.overdrive.as_ref().map_or(0.0, |od| od.aim);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        if none && !sprites_left && t.overdrive.as_ref().is_some_and(|od| od.ended) {
            // (Each frame until the effect is let go, as the files' parts tasks do.)
            if kind == Some(Overdrive::BlitzAce) {
                self.blitz_parts_end(t, h);
            }
            // Energy Rain under water's (10005450): the attacker's place back and let go.
            if kind == Some(Overdrive::EnergyRain)
                && self.rain_water()
                && let Some(api) = h.api.as_deref_mut()
            {
                api.hold_body(t.frame.targets.attacker, false);
            }
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_done(t.id);
            }
        }
        TaskEnd::Keep
    }

    /// The timeline's frame (10002960): opcodes while it runs; then its wait (by the frame's ticks), its callback
    /// state and its per-frame callback. True once it has ended.
    pub(super) fn step_overdrive_script(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) -> bool {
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
                // An event effect's (10001260 / 100021d0 with DAT 1023928c set): the actor's body by 0x674 and the
                // character engine's motions (mode 1).
                let handle = if op == 14 || f.actor {
                    f.handle(target)
                } else {
                    h.api.as_deref().map_or(0, |a| a.chr_handle(slot))
                };
                let event = op == 13 && f.actor;
                let motions = MotionSeq {
                    list,
                    target,
                    slot,
                    handle,
                    at: -1,
                    done: false,
                    wait: 1,
                    count: 0,
                    mode: if op == 14 {
                        2
                    } else if event {
                        1
                    } else {
                        0
                    },
                };
                if od.summon.is_some() {
                    Effect::summon_motions(od, word(self, 1), motions);
                } else if od.shiva.is_some() {
                    od.shiva_motions(word(self, 1), motions);
                } else if od.bahamut.is_some() {
                    od.bahamut_motions(word(self, 1), motions);
                } else if od.yojimbo.is_some() {
                    od.yojimbo_motions(word(self, 1), motions);
                } else if od.zanmato.is_some() {
                    od.zanmato_motions(word(self, 1), motions);
                } else if od.magus.is_some() {
                    od.magus_motions(word(self, 1), motions);
                } else if od.kozuka.is_some() {
                    od.kozuka_motions(word(self, 1), motions);
                } else {
                    od.motions = motions;
                }
                pc + 0xc
            }
            // 23–31: the camera's (the files with the toolkit's camera rig).
            23..=31 if od.summon.is_some() => {
                return self.summon_camera(od, op, pc);
            }
            23..=31 | 40 | 41 | 46 | 47 if od.summon_rig().is_some() => {
                return od.summon_rig().and_then(|rig| self.rig_opcode(rig, op, pc));
            }
            23..=31 if matches!(od.layout.kind, Overdrive::Hellfire | Overdrive::HellfireFoe) => {
                return self.hellfire_camera(od, op, pc);
            }
            // 36: a sound stream cued (the file's OEF2 kind-6 entry `arg` in place `+8`, 0x89c).
            36 => {
                let record =
                    super::relocate::oef2_get(&self.space, word(self, 1), 6, u32::from(arg as i16 as u16));
                let n = word(self, 2) as i32;
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_stream(super::sdk::EffectSound::of(&self.space, record), n);
                }
                pc + 0xc
            }
            // 39: a slot's (the target's; −1 the attacker's) shadow part 2 (0x49c).
            39 => {
                let f = &t.frame.targets;
                let slot = if arg == 0xffff {
                    f.attacker
                } else {
                    f.slots.get(usize::from(arg)).copied().unwrap_or(0xff)
                };
                let v = word(self, 1) as u8;
                if slot < 0x20
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.shadow_part(slot, v);
                }
                pc + 8
            }
            // 42: the focus's side `arg` (0x5cc).
            42 => {
                let v = word(self, 1) as i32;
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_focus(usize::from(arg), v);
                }
                pc + 8
            }
            // 48: the display's bit 0 on (1) or off (0x43c, 0x42c).
            48 => {
                let on = word(self, 1) == 1;
                if let Some(api) = h.api.as_deref_mut() {
                    if on { api.display_set(1) } else { api.display_clear(1) }
                }
                pc + 8
            }
            // 43: a target's (arg; −1 the attacker) bind effects on (0x888).
            43 => {
                let handle = t.frame.targets.handle(i32::from(arg as i16));
                if let Some(m) = h.et.as_deref_mut() {
                    m.bind_effects_on(handle);
                }
                pc + 4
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
                // (An event actor's body has no slot.)
                let slotted = !f.actor;
                let slot = if target == -1 {
                    f.attacker
                } else {
                    f.slots.get(target as usize).copied().unwrap_or(0xff)
                };
                let handle = f.handle(target);
                if let Some(api) = h.api.as_deref_mut() {
                    if op == 19 && slotted && slot < 0x20 {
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
            // 37: the sound loads waited for (TkSndReportStatus 0x894, then 0x898): the port's are done at once.
            37 => {
                log::trace!("effect {}: opcode 37 waits for the sound loads (done)", self.magic);
                pc + 4
            }
            // 45: the attacker's own side: an aeon's summoner shown or not (0x4a0; a monster's: the others of its list).
            45 => {
                let on = word(self, 1) as u8;
                if let Some(api) = h.api.as_deref_mut() {
                    super::hellfire::show_summoner(api, t.frame.targets.attacker, on);
                }
                pc + 8
            }
            // 49: a file function's test; true → jump.
            49 => {
                let f = word(self, 1);
                if self.overdrive_test(od, f) { word(self, 2) } else { pc + 0xc }
            }
            // 50: a pad vibration stream (entry +8 of the OEF2 kind-9 table `arg` of the file at +4).
            50 => {
                let table =
                    super::relocate::oef2_entry(&self.space, word(self, 1), 9, u32::from(arg as i16 as u16));
                let n = word(self, 2);
                if let Some(api) = h.api.as_deref_mut() {
                    api.vibration(7, n, super::sdk::vibration_bytes(&self.space, table, n));
                }
                pc + 0xc
            }
            // 15: an OEF2's textures (0x378, 7e4830): the remaster's come from the effect's HD texture folder.
            15 => {
                // Which of a page's textures is found moves on with some magics' cues.
                let (first, last) = (self.space.u16(pc + 8), self.space.u16(pc + 10) as i16);
                match h.et.as_deref_mut() {
                    Some(m) => {
                        crate::et::ops::texture_variant(&mut m.texture_variant, self.magic, first, last)
                    }
                    None => log::error!("GAP: effect {}: textures cued without the ET machine", self.magic),
                }
                pc + 0xc
            }
            // 16: the textures' load checked (0x4e4) and let go (0x5e8): the renderer's.
            16 => {
                log::trace!("effect {}: its textures' release (0x4e4 / 0x5e8) is the renderer's", self.magic);
                pc + 4
            }
            // 38: the motion blur (0x87c) at arg.
            38 => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.blur(i32::from(arg as i16));
                }
                pc + 4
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
            // 52: the attacker's own side (its summoner's) hidden, but in the battles the file lists.
            52 if super::shiva_summon::shiva_file(self.magic).is_some() => {
                let list = super::shiva_summon::shiva_file(self.magic).map_or(0, |f| f.crowds);
                let label = h.api.as_deref().map_or(0, |a| a.battle_label());
                let listed = (0..)
                    .map(|k| self.space.u32(list + 4 * k))
                    .take_while(|&l| l != u32::MAX)
                    .any(|l| l == label);
                if !listed && let Some(api) = h.api.as_deref_mut() {
                    let monster = (0x14..0x1c).contains(&t.frame.targets.attacker);
                    for s in api.battle_list(if monster { 9 } else { 0xb }) {
                        api.set_visible(s, 2, 0);
                    }
                }
                pc + 4
            }
            // 44: a target's (arg; −1 the attacker) bind effects reset (0x834 MsResetBindEffect).
            44 => {
                let handle = t.frame.targets.handle(i32::from(arg as i16));
                if let Some(m) = h.et.as_deref_mut() {
                    m.reset_bind_effect(handle);
                }
                pc + 4
            }
            // 34: a target's bit 13 (82eb60) and its hold in the ET's status table (0x890), or both off (0x88c).
            34 => {
                let on = word(self, 1) != 0;
                let handle = t.frame.targets.handle(i32::from(arg as i16));
                if let Some(api) = h.api.as_deref_mut() {
                    api.chr_bit13(handle, on);
                }
                if let Some(m) = h.et.as_deref_mut() {
                    if on { m.status_hold(handle) } else { m.status_release(handle) }
                }
                pc + 8
            }
            // 35: a sound on (the file's OEF2 kind-6 entry `arg`, its two values).
            35 => {
                let record =
                    super::relocate::oef2_get(&self.space, word(self, 1), 6, u32::from(arg as i16 as u16));
                let a = i32::from(self.space.u16(pc + 8) as i16);
                let b = i32::from(self.space.u16(pc + 0xa) as i16);
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_on(super::sdk::EffectSound::of(&self.space, record), a, b);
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
    /// others); then the next entries: −5 the effect's second motion and the end, −4 a cloth reset, −3 no
    /// repeat, −2 a motion speed, −1 the end, else a motion; then the motion's "then": −7 repeat it while it has no length, −6 / −5
    /// / −3 / −1 MsEffectEndMotion 2 / 3 / 1 / 0, −4 the end with none, −2 wait for the motion, else that many
    /// frames.
    pub(super) fn step_motions(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        self.step_motion_list(t, &mut od.motions, h)
    }

    /// [`Effect::step_motions`] for a sequence of its own.
    pub(super) fn step_motion_list(&mut self, t: &mut Toolkit, m: &mut MotionSeq, h: &mut Host) -> bool {
        if m.done {
            return true;
        }
        let Some(api) = h.api.as_deref_mut() else { return m.done };
        let go = if m.wait == 0 {
            m.count = m.count.wrapping_add(1);
            if m.mode != 0 {
                // The character engine's: on once its motion wait is over (Ch_GetWaitMotion).
                api.wait_motion(m.handle) == 0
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
                -3 => api.chr_motion_repeat(m.handle, 0),
                -2 => {
                    // The body's motion speed (below 0: its own again).
                    let speed = self.space.u32(entry + 4) as i32;
                    let slot = if m.target == -1 {
                        t.frame.targets.attacker
                    } else {
                        t.frame.targets.slots.get(m.target as usize).copied().unwrap_or(0xff)
                    };
                    if !t.frame.targets.actor && slot < 0x20 {
                        api.effect_speed(slot, speed);
                    } else {
                        log::error!(
                            "GAP: effect {}: a motion sequence sets the speed of a body that is no battle slot",
                            self.magic
                        );
                    }
                }
                -1 => {
                    length = 1;
                    break;
                }
                motion => {
                    length = match m.mode {
                        0 => api.effect_motion(m.slot, motion as u32),
                        1 => {
                            // chr_motion_stop, chr_set_motion, the sequence's length.
                            api.chr_motion_stop(m.handle);
                            api.chr_set_motion(m.handle, motion as u32);
                            api.chr_motion_length(m.handle)
                        }
                        // (837d00: the number in the body's motion set 1.)
                        2 => api.own_body_motion(m.handle, motion as u32),
                        _ => {
                            log::error!(
                                "GAP: effect {}: a motion sequence's mode {} (0x94) is not ported",
                                self.magic,
                                m.mode
                            );
                            1
                        }
                    };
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
    fn overdrive_test(&self, od: &OverdriveState, f: u32) -> bool {
        match od.layout.kind.handler(f) {
            // 100063e0: the technique's limit was not reached; Blitz Ace's 10002f70: the reel window's result 0.
            Some(Handler::NoLimit | Handler::Blitz(super::blitz_ace::BlitzStep::InputFailed)) => !od.limit,
            Some(Handler::Zanmato(super::zanmato::ZanmatoStep::NothingCut)) => {
                od.zanmato.as_deref().is_none_or(super::zanmato::Zanmato::nothing_cut)
            }
            // Blitz Ace's 100024b0: no partner model.
            Some(Handler::Blitz(super::blitz_ace::BlitzStep::NoPartner)) => {
                od.blitz.as_deref().is_none_or(|b| b.partner_model == -1)
            }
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
            Handler::Pull(s) => self.sins_pull_step(t, od, h, s),
            Handler::ShellEnd(s) => self.shell_step(t, od, h, s),
            Handler::Metamorphosis(s) => self.metamorphosis_step(t, od, h, s),
            Handler::MetamorphosisFirst(s) => self.metamorphosis_first_step(t, od, h, s),
            Handler::Graviton(s) => self.graviton_step(t, od, h, s),
            Handler::Diamond(s) => self.diamond_step(t, od, h, s),
            Handler::Kozuka(s) => self.kozuka_step(t, od, h, s),
            Handler::Beam(s) => self.beam_step(t, od, h, s),
            Handler::Mind(s) => self.mind_step(t, od, h, s),
            Handler::Hellbiter(s) => self.hellbiter_step(t, od, h, s),
            Handler::Wakizashi(s) => self.wakizashi_step(t, od, h, s),
            Handler::Zanmato(s) => self.zanmato_step(t, od, h, s),
            Handler::VanishFlash => self.vanish_flash(t, od),
            Handler::VanishBurst => self.vanish_burst(t, od, h),
            Handler::Blitz(s) => self.blitz_step(t, od, h, s),
            Handler::Reel(s) => self.reel_step(t, od, h, s),
            Handler::AfterImageOn => {
                if let Some(m) = h.et.as_deref_mut() {
                    od.after_image = m.weapon_afterimage(t.frame.targets.attacker_handle);
                }
            }
            Handler::AfterImageOff => {
                if let Some(m) = h.et.as_deref_mut() {
                    m.after_image_off(od.after_image);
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
                    api.vibration(7, 0, super::sdk::vibration_bytes(&self.space, table, 0));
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
                let n = if od.limit { 1 } else { 2 };
                api.vibration(7, n, super::sdk::vibration_bytes(&self.space, table, n));
                let n = if od.limit { 3 } else { 1 };
                let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
                api.sound_on(super::sdk::EffectSound::of(&self.space, record), 0x40, 0x100);
            }
            Handler::FinishSound => {
                // 10004e20: a sound (entry 4 with the limit, else 2).
                let Some(api) = h.api.as_deref_mut() else { return };
                let n = if od.limit { 4 } else { 2 };
                let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
                api.sound_on(super::sdk::EffectSound::of(&self.space, record), 0x40, 0x100);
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
            Handler::SwimOut => self.swim_out(t, od, h),
            Handler::SwimStep => Self::swim_step(t, od, h),
            Handler::SwimStrike => self.swim_strike(t, od, h),
            Handler::SwimBack => Self::swim_back(od),
            Handler::RainRise => self.rain_rise(t, od, h),
            Handler::RainRun => self.rain_run(t, od),
            Handler::RainJump => self.rain_jump(t, od, h),
            Handler::RainAir => self.rain_air(t, od, h),
            Handler::RainFlash => {
                // 10002530: a white fade from 0x80 over 30 after 24.
                od.fades.push(Fade {
                    from: [0xff, 0xff, 0xff, 0x80],
                    to: [0xff, 0xff, 0xff, 0],
                    delay: 0x18,
                    left: 0x1e,
                    frames: 0x1e,
                    hold: 0,
                    blend: 0x48,
                });
                let n = od.fades.len() - 1;
                t.frame.tasks.add(0, Job::Fade(n));
            }
            Handler::RainBeams => self.rain_beams(t, od, h),
            Handler::RainFinale => self.rain_finale(t, od, h),
            Handler::RainSwim => self.rain_swim(t, od, h),
            Handler::SparkParts => {
                // Record 2 twice, scale 1000_62b4, on option point 2's element; their origins (3000, 100, ±650).
                let scale = self.space.f32(0x1000_62b4);
                for z in [650.0, -650.0] {
                    let mut p = self.start_sdk_part(h, 2, scale, 0, None);
                    p.each_frame = Some(Callback::PointElement(2));
                    p.origin = [3000.0, 100.0, z, 1.0];
                    t.frame.parts.push(p);
                    let k = t.frame.parts.len() - 1;
                    t.frame.list_part(k);
                }
            }
            Handler::GlowPart => {
                let scale = self.space.f32(0x1000_62b8);
                let mut p = self.start_sdk_part(h, 4, scale, 0, None);
                p.origin = [0.0, 0.0, 0.0, 1.0];
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
            Handler::FirePart => {
                // Record 0 at the actor's place on its ground less 0.5, turned 3π/2 less its facing (wrapped),
                // its origin (−5, 0, −5).
                let scale = self.space.f32(0x1000_62b8);
                let mut p = self.start_sdk_part(h, 0, scale, 0, None);
                let handle = t.frame.targets.attacker_handle;
                if let Some(api) = h.api.as_deref() {
                    let at = api.chr_position(handle);
                    let ground = api.chr_ground(handle) - 0.5;
                    p.offset = [at[0], ground, at[2], 1.0];
                    let mut a = 4.712_389 - api.chr_facing(handle);
                    if a <= std::f32::consts::PI {
                        if a < -std::f32::consts::PI {
                            a += std::f32::consts::TAU;
                        }
                    } else {
                        a -= std::f32::consts::TAU;
                    }
                    p.turn[1] = a;
                }
                p.origin[0] = -5.0;
                p.origin[2] = -5.0;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
            Handler::ShowPart => self.door_blast_show(t, od, h),
            Handler::HidePart => self.door_blast_hide(t, od, h),
            Handler::LightPart => {
                // A part (record 0, scale 1000_520c) at slot register 0: at the actor's place 6 up, turned 3π/2 less
                // its facing, its origin 4 back; light 2 turned to (1.396, 0) at once, its colour from
                // (0.8, 0.7, 0.7) to nothing over five frames.
                let scale = self.space.f32(0x1000_520c);
                let mut p = self.start_sdk_part(h, 0, scale, 0, None);
                let handle = t.frame.targets.attacker_handle;
                if let Some(api) = h.api.as_deref() {
                    let at = api.chr_position(handle);
                    p.offset = [at[0], at[1] - 6.0, at[2], 1.0];
                    p.turn[1] = facing_turn(api.chr_facing(handle));
                }
                p.origin[2] = -4.0;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
                od.script.registers[0] = od.script.registers[0].wrapping_add(1);
                if let Some(l) = od.lights.as_mut() {
                    l.turns[2].set([f32::from_bits(0x3fb2_b8c0), 0.0, 0.0, 0.0], 1);
                    let c = &mut l.colours[2].current;
                    c[0] = f32::from_bits(0x3f4c_cccd);
                    c[1] = f32::from_bits(0x3f33_3333);
                    c[2] = f32::from_bits(0x3f33_3333);
                    l.colours[2].set([0.0; 4], 5);
                }
            }
            Handler::DefeatShow => {
                // 10001480: the screen in from white at once; the part (record 0) 5 before the camera (10001390).
                if let Some(api) = h.api.as_deref_mut() {
                    api.screen_fade(1, true, true);
                }
                let mut p = self.start_sdk_part(h, 0, DEFEAT_SCALE, 0, None);
                p.each_frame = Some(Callback::CameraFrontOf(DEFEAT_SCALE.to_bits()));
                p.mode = 2;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
            Handler::DefeatHold => {
                // 100014e0: once the end is asked for (10001330) the parts go and the timeline goes on.
                if od.end_asked {
                    for i in 0..t.frame.parts.len() {
                        self.free_sdk_part(&mut t.frame, h, i);
                    }
                    od.script.state = ScriptState::Running;
                }
            }
            Handler::LightsOut => {
                if let Some(l) = od.lights.as_mut() {
                    l.turns[1].set([0.0, f32::from_bits(0xc019_07cd), 0.0, 0.0], 1);
                    l.turns[2].set([0.0, f32::from_bits(0x3fdf_66f3), 0.0, 0.0], 1);
                    for (k, v) in [(1, 2.0), (2, 2.0), (3, 0.0)] {
                        let c = &mut l.colours[k].current;
                        c[0] = v;
                        c[1] = v;
                        c[2] = v;
                    }
                    for k in 1..4 {
                        l.colours[k].set([0.0; 4], 5);
                    }
                }
            }
            Handler::ShellOn => {
                // The shell's scroll from 0, 60 frames in, 500 out; its task (10001710, kind 0).
                if let Some(hf) = od.hue.as_mut() {
                    hf.scroll = 0.0;
                    hf.in_left = 0x3c;
                    hf.in_total = 0x3c;
                    hf.out_left = 500;
                    hf.out_total = 500;
                }
                t.frame.tasks.add(0, Job::HueShell);
            }
            Handler::SpawnPart1 => self.hue_spawn(t, od, h, 1, 40.0),
            Handler::SpawnPart0 => self.hue_spawn(t, od, h, 0, 50.0),
            Handler::WhiteFlash => {
                // A screen fade from white at alpha 0x80 to white at 0 over 30 frames, blend 0x48 (its task
                // 10003630 on the block's +0x280, kind 0); the actor's texture animation timer 0 (0x92c).
                od.fades.push(Fade {
                    from: [0xff, 0xff, 0xff, 0x80],
                    to: [0xff, 0xff, 0xff, 0],
                    delay: 0,
                    left: 0x1e,
                    frames: 0x1e,
                    hold: 0,
                    blend: 0x48,
                });
                t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
                let handle = t.frame.targets.attacker_handle;
                if let Some(api) = h.api.as_deref_mut() {
                    api.texture_anim_timer(handle, 0);
                }
            }
            Handler::Tros(s) => self.tros_step(t, od, h, s),
            Handler::Eater(s) => self.eater_step(t, od, h, s),
            Handler::Summon(s) => self.summon_step(t, od, h, s),
            Handler::Shiva(s) => self.shiva_step(t, od, h, s),
            Handler::Bahamut(s) => self.bahamut_step(t, od, h, s),
            Handler::Yojimbo(s) => self.yojimbo_step(t, od, h, s),
            Handler::Magus(s) => self.magus_step(t, od, h, s),
            Handler::Hellfire(s) => self.hellfire_step(t, od, h, s),
            Handler::HellfireFoe(s) => self.hellfire_foe_step(t, od, h, s),
            Handler::HueShift => {
                // 80 frames of the hue shift (its task 10001b80, kind 1).
                if let Some(hf) = od.hue.as_mut() {
                    hf.hue_left = 0x50;
                }
                t.frame.tasks.add(1, Job::HueShift);
            }
            Handler::SparkWatch => {
                // By the actor's motion frame: 2 → sparks at option points 5 and 7, 8 → at 4 and 8.
                let handle = t.frame.targets.attacker_handle;
                let frame = h.api.as_deref().map_or(0, |a| a.motion_clock(handle)) >> 8;
                let points = match frame {
                    2 => [5, 7],
                    8 => [4, 8],
                    _ => return,
                };
                for k in points {
                    let mut at = h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, k));
                    at[3] = 1.0;
                    self.flint_sparks(od, h, at);
                }
            }
            Handler::SliceStart => self.slice_start(t, od, h),
            Handler::SliceRun => self.slice_run(t, od, h),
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
        let n = if od.limit { 1 } else { 2 };
        api.vibration(7, n, super::sdk::vibration_bytes(&self.space, table, n));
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
    /// the velocity takes the acceleration and the place the velocity, the held matrix rebuilt there; at 10 frames left its shade fades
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
        f.frames -= 1;
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        // The held matrix (+0xab0: 10001580's, turned Z, X then Y) at the flight's place.
        let handle = api.chr_handle(f.slot);
        let mut m = held_body_matrix(api, handle, f.turn);
        m[12..16].copy_from_slice(&f.place);
        move_held(api, handle, m);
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
                Final::ReelDim => self.reels_dim(&mut od, h),
                Final::ReelDraw => self.reels_draw(&mut od, h),
                Final::Ripple => self.yojimbo_ripple(&mut od),
                Final::WindowDim => {
                    let Some(api) = h.api.as_deref_mut() else { continue };
                    if !od.paused {
                        api.set_effect_pause(true);
                        od.paused = true;
                    }
                    let alpha = ((10 - od.counter) << 6) / 10;
                    if let Some(m) = h.et.as_deref_mut() {
                        m.blur_effect(1);
                        m.screen_fade(
                            [0.0, 0.0, 0.0, alpha as f32 * self.file_f32(od.layout.dim_scale)],
                            0x44,
                        );
                    }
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
        if let Some(m) = h.et.as_deref_mut() {
            m.screen_fade(rgba, blend);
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
            let trail = (b.mode == 2).then(|| {
                let mut trail = Trail::new(self.group_shape(3), start, 64);
                trail.colour_from = [0x40; 4];
                trail
            });
            od.blades.push(Blade {
                part: k,
                points: [start, low, q1, q2, q3, end, end, end],
                delay: apart * n as i32,
                count: 50,
                mode: b.mode,
                hits: b.hits,
                trail,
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
        let mut b = b.clone();
        const WIDTH: f32 = 0.1;
        let first = n as u32 * 0x40;
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        if b.count < 0 {
            let Some(mut trail) = b.trail.filter(|tr| tr.count > 1) else { return TaskEnd::Free };
            trail.count -= 2;
            let at = t.frame.parts[b.part].offset;
            self.draw_trail_back(&mut trail, WIDTH, first, flags, at, h);
            if let Some(od) = t.overdrive.as_mut() {
                od.blades[n].trail = Some(trail);
            }
            return TaskEnd::Keep;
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
            let d: [f32; 3] = std::array::from_fn(|c| pos[c] - part.offset[c]);
            if ((d[1] * d[1] + d[0] * d[0] + d[2] * d[2]) as f64).sqrt() as f32 > 0.0 {
                // 10003910: turned along its way.
                let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
                part.turn[0] = f64::from(d[1]).atan2(level) as f32;
                part.turn[1] = turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32);
                part.turn[2] = 0.0;
            }
        }
        part.offset[..3].copy_from_slice(&pos);
        if let Some(mut trail) = b.trail.take() {
            self.draw_trail_back(&mut trail, WIDTH, first, flags, [pos[0], pos[1], pos[2], 1.0], h);
            if let Some(od) = t.overdrive.as_mut() {
                od.blades[n].trail = Some(trail);
            }
        }
        let part = &t.frame.parts[b.part];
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
            // 0673's: `aim` is its lift there.
            Callback::Lift => f.parts[i].origin[1] = aim,
            Callback::CountdownFade | Callback::LiftFade => {
                let p = &mut f.parts[i];
                let shift = if c == Callback::LiftFade {
                    p.origin[1] = aim;
                    4
                } else {
                    6
                };
                p.value = p.value.wrapping_sub(1);
                let v = p.value as i32;
                if v < 1 << shift {
                    if 0 < v {
                        p.part.colour = [((v * 0x1000) >> shift) as u16; 4];
                    } else {
                        p.flags |= 0x4000;
                    }
                }
            }
            Callback::CameraFront => Self::camera_front(f, h, i, 0.01),
            Callback::ElementPlace { handle, element } => {
                let Some(at) = h.api.as_deref().and_then(|a| a.element_place(handle, element)) else {
                    log::error!(
                        "GAP: effect {}: element {element} of body {handle:#x} is not placed",
                        self.magic
                    );
                    return;
                };
                let p = &mut f.parts[i];
                p.offset = [at[0], at[1], at[2], 1.0];
                p.each_frame = None;
            }
            Callback::CameraFrontOf(unit) => Self::camera_front(f, h, i, f32::from_bits(unit)),
            Callback::CameraFrontFade | Callback::CameraFrontFadeOut => {
                Self::camera_front(f, h, i, 0.001);
                let fade_in = c == Callback::CameraFrontFade;
                let p = &mut f.parts[i];
                let n = p.frames;
                if fade_in && n < 9 {
                    p.part.colour = [((n * 0x1000) / 8) as u16; 4];
                }
                if 0x1b < n {
                    if 0 < p.value as i32 {
                        p.value -= 1;
                    }
                    p.part.colour = [(((p.value as i32) << 12) / 6) as u16; 4];
                }
            }
            Callback::ShadeFade(frames) => {
                let handle = f.targets.attacker_handle;
                let actor = f.targets.actor;
                if let Some(api) = h.api.as_deref_mut() {
                    if !actor && f.targets.attacker < 0x20 {
                        api.shade(f.targets.attacker, 0, frames);
                    } else {
                        api.chr_transparency(handle, 0.0, frames);
                    }
                    if let Some(m) = h.et.as_deref_mut() {
                        m.reset_bind_effect(handle);
                    }
                }
            }
            Callback::PointElement(n) => {
                let handle = f.targets.attacker_handle;
                if let Some(m) = h.api.as_deref().and_then(|a| a.point_element_matrix(handle, n)) {
                    let p = &mut f.parts[i];
                    p.matrix = m;
                    p.mode = 2;
                    p.offset = [m[12], m[13], m[14], m[15]];
                }
            }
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
                    api.vibration(7, 3, super::sdk::vibration_bytes(&self.space, table, 3));
                }
            }
            Callback::WeaponPlace | Callback::WeaponMatrix => {
                let Some(api) = h.api.as_deref() else { return };
                let weapon = api.weapon_handle(f.targets.attacker, 0);
                if c == Callback::WeaponMatrix {
                    let Some(m) = super::battle_magic::element_frame(api, weapon, 0) else {
                        log::error!("GAP: effect {}: the weapon's element 0 has no matrix yet", self.magic);
                        return;
                    };
                    f.parts[i].matrix = m;
                }
                let Some(at) = api.element_place(weapon, 0) else {
                    log::error!("GAP: effect {}: the weapon's element 0 is not placed yet", self.magic);
                    return;
                };
                f.parts[i].offset = [at[0], at[1], at[2], 1.0];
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
            let l = *l;
            if let Some(api) = h.api.as_deref_mut() {
                let handle = api.chr_handle(l.slot);
                let m = lift_matrix(api, handle, &l);
                move_held(api, handle, m);
            }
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
            if let Some(api) = h.api.as_deref_mut() {
                let handle = api.chr_handle(l.slot);
                let m = lift_matrix(api, handle, l);
                move_held(api, handle, m);
            }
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

    /// The particle group's programs patched once at the set-up (Slice & Dice 10003e40 with kind 0x3420, Energy
    /// Rain 10004070 with 0x3520): in every record, a program of `kind` (low 14 bits of its word +0x10) whose data
    /// byte +4 is 'H' becomes 'D'.
    fn patch_programs(&mut self, kind: u32) {
        let group = self.group;
        let count = self.space.u16(group + 10);
        let list = self.space.u32(group + 0x18);
        for k in 0..u32::from(count) {
            let rec = self.space.u32(list + k * 4);
            if rec == 0 {
                continue;
            }
            let n = self.space.u16(rec + 6) as i16;
            for e in 0..n.max(0) as u32 {
                let off = self.space.u16(rec + 0x10 + e * 8) as i16 as i32 as u32;
                let at = rec.wrapping_add(off);
                let data = self.space.u32(rec.wrapping_add(off).wrapping_add(4)).wrapping_add(at);
                if self.space.u32(at + 0x10) & 0x3fff == kind && self.space.u8(data + 4) == b'H' {
                    self.space.set_u8(data + 4, b'D');
                }
            }
        }
    }

    /// 100013c0's battle part: the battle's own path (its label in the list at 1000a024), else the circle: radius
    /// 100 (50 in the battles at 1000a08c), a path by the first target's id (1000a268), kept inside unless the
    /// attacker starts beyond it; none of it in battle 0x2050000; the targets' push weight −1 (10001630).
    fn slice_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        api: &mut dyn super::sdk::EffectApi,
    ) {
        let label = api.battle_label();
        let find = |e: &Effect, list: u32, v: u32| -> i32 {
            let mut at = list;
            let mut i = 0;
            loop {
                let w = e.space.u32(at);
                if w == u32::MAX {
                    return -1;
                }
                if w == v {
                    return i;
                }
                at += 4;
                i += 1;
            }
        };
        let f = self.slice_file();
        let s = &mut od.slice;
        *s = Slice::default();
        s.battle = find(self, f.battles, label);
        if f.water {
            // 10004cc0: a path by the first target's id when the battle has none; the circle never kept.
            if s.battle == -1 {
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let by = find(self, f.by_ids, api.chr_id(first));
                if by != -1 {
                    s.battle = -2;
                    s.by_id = by;
                }
            }
            s.radius = 100.0;
            s.keep_in = false;
        } else {
            let mut radius = 100.0;
            if s.battle == -1 && label != 0x0205_0000 {
                if find(self, 0x1000_a08c, label) != -1 {
                    radius = 50.0;
                }
                let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let by = find(self, f.by_ids, api.chr_id(first));
                if by != -1 {
                    s.battle = -2;
                    s.by_id = by;
                }
                s.keep_in = true;
            }
            s.radius = radius;
            let c = api.battle_centre();
            if xz_dist(c, od.place) > s.radius {
                s.keep_in = false;
            }
        }
        s.alternate = 0;
        for &slot in &t.frame.targets.slots {
            api.set_weight(slot, -1);
        }
    }

    /// Slice & Dice's start (10002a20): the hits spread over the targets in order (100042e0), one run each; the
    /// battle's own path starts at state 3; with none, every body hit part 2 on (0x9c4); the move flags cleared
    /// (0x9c8 0), the attacker's on (0x870).
    fn slice_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let order = self.spread_hits(t, h);
        let s = &mut od.slice;
        s.runs = order.len() as i32;
        s.order = order;
        s.run = 0;
        s.state = 0;
        let Some(api) = h.api.as_deref_mut() else { return };
        if s.battle != -1 {
            s.state = 3;
        } else {
            api.body_hit_all(1);
        }
        api.move_flags(0);
        api.set_move_flag(t.frame.targets.attacker, 1);
    }

    /// The attacker's motion sequence started over list `list` (the effect motions; the attacker's own).
    fn slice_motions(t: &Toolkit, od: &mut OverdriveState, list: u32) {
        od.motions = MotionSeq {
            list,
            target: -1,
            slot: t.frame.targets.attacker,
            handle: t.frame.targets.attacker_handle,
            at: -1,
            done: false,
            wait: 1,
            count: 0,
            mode: 0,
        };
    }

    /// Slice & Dice's runs (10003990, the timeline's callback): 0 a run set up (10003630) → 1 running to the
    /// target (10002ab0) until within 30 of the point beside it or out of frames → the slash (100031d0) → 2 the
    /// curve on (10002de0): at its end the next run, or after the last the effect motion let go (10004840) and the
    /// timeline on; at 23 frames left a sound at the attacker and a 10-frame turn to the next aim. The battle's
    /// own path first runs 3 → 4 (to its end) → its slash (100034c0) → 2. Each frame a turn under way goes on.
    fn slice_run(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        match od.slice.state {
            0 => {
                self.slice_run_set_up(t, od, h);
                od.slice.run += 1;
                od.slice.state = 1;
            }
            1 | 4 => {
                let done = self.slice_run_step(t, od, h);
                let at =
                    h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
                let to = if od.slice.state == 1 { od.slice.near } else { od.slice.dest };
                // (Under water, 10007100: the distance takes the height too.)
                let d = if self.slice_file().water {
                    let (dx, dy, dz) = (at[0] - to[0], at[1] - to[1], at[2] - to[2]);
                    ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32
                } else {
                    xz_dist([at[0], at[1], at[2], 1.0], to)
                };
                if 30.0 <= d && !done {
                } else {
                    if od.slice.state == 1 {
                        self.slice_slash(t, od, h);
                    } else {
                        self.slice_path_slash(t, od, h);
                    }
                    od.slice.state = 2;
                }
            }
            2 => {
                if self.slice_curve_step(t, od, h) {
                    if od.slice.run < od.slice.runs {
                        od.slice.state = 0;
                    } else {
                        if od.motions.mode == 0
                            && let Some(api) = h.api.as_deref_mut()
                        {
                            api.end_motion(od.motions.slot, 0);
                        }
                        od.motions.done = true;
                        od.script.state = ScriptState::Running;
                    }
                } else if od.slice.frames == 0x17 {
                    let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, 0);
                    if let Some(api) = h.api.as_deref_mut() {
                        let at = api.chr_position(t.frame.targets.attacker_handle);
                        let sound = super::sdk::EffectSound::of(&self.space, record);
                        api.sound_play(sound, [at[0], at[1], at[2], 1.0], 0x100);
                    }
                    od.slice.turn_to = od.slice.aim;
                    od.slice.turn = 10;
                }
            }
            3 => {
                self.slice_run_set_up(t, od, h);
                od.slice.state = 4;
            }
            _ => {}
        }
        let s = &mut od.slice;
        if s.turn > 0 {
            s.turn -= 1;
            let a = s.facing;
            let b = unwrap_near(a, s.turn_to);
            let k = s.turn as f32 / 10.0;
            let v = wrap((1.0 - k) * b + k * a);
            let out = wrap(4.712_389 - v);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_chr_facing(t.frame.targets.attacker_handle, out);
            }
        }
    }

    /// A run's set-up (10003630): the first run from the attacker's place picks its path (10002050), the turn
    /// toward it (6 frames), the alternation on, the run motions (1000a6e0); every run's frames are its distance to
    /// the run's end over 3.5 (at most 300) + 1, it starts here, steps 3.5 along the aim, its curve from here to
    /// the point beside the target.
    fn slice_run_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        if od.slice.run == 0 {
            let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
            od.slice.base = [at[0], at[1], at[2], 1.0];
            self.slice_path(t, od, h);
            od.slice.turn_to = od.slice.aim;
            od.slice.turn = 6;
            od.slice.alternate = 1;
            Self::slice_motions(t, od, self.slice_file().run_motions);
        }
        let water = self.slice_file().water;
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        let here = [at[0], at[1], at[2], 1.0];
        let s = &mut od.slice;
        // (Under water, 100061b0: the distance takes the height too, and the step is made each frame.)
        let dist = if water {
            let (dx, dy, dz) = (here[0] - s.dest[0], here[1] - s.dest[1], here[2] - s.dest[2]);
            ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32
        } else {
            xz_dist(here, s.dest)
        };
        let n = ((dist / 3.5) as i32).min(300);
        s.total = n + 1;
        s.frames = n + 1;
        s.near = s.point;
        s.from = here;
        s.to = s.near;
        s.base = s.dest;
        if !water {
            let d = turned_by(s.aim, [0.0, 0.0, -3.5, 1.0]);
            s.step = [d[0], d[1], d[2], 1.0];
        }
    }

    /// A run's frame (10002ab0): while frames are left the attacker steps on (x and z), unless that leaves the
    /// circle (within 2 of its edge); true once its frames are out.
    fn slice_run_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        let s = &mut od.slice;
        if s.total == 0 || s.frames < 1 {
            return true;
        }
        let Some(api) = h.api.as_deref_mut() else { return false };
        let at = api.chr_position(t.frame.targets.attacker_handle);
        if self.slice_file().water {
            // 100064d0: toward the run's end, turned by its pitch (atan2 of the rise over the level distance)
            // and its heading, 3.5 a frame (x, y and z; the circle is never kept under water).
            let (dx, dy, dz) = (s.base[0] - at[0], s.base[1] - at[1], s.base[2] - at[2]);
            let level = ((dz * dz + dx * dx) as f64).sqrt();
            let pitch = (f64::from(dy)).atan2(level) as f32;
            let heading = turned((f64::from(dz)).atan2(f64::from(dx)) as f32);
            let m = crate::chr::elements::rot_y(
                &crate::chr::elements::rot_x(&crate::chr::elements::IDENTITY, pitch),
                heading,
            );
            let d = crate::chr::elements::apply4(&m, [0.0, 0.0, -3.5, 1.0]);
            api.set_place(t.frame.targets.attacker, [at[0] + d[0], at[1] + d[1], at[2] + d[2], 1.0]);
            s.frames -= 1;
            return false;
        }
        let p = [s.step[0] + at[0], at[1], s.step[2] + at[2], 1.0];
        let blocked = s.keep_in && s.radius - 2.0 <= xz_dist(api.battle_centre(), p);
        if !blocked {
            api.set_place(t.frame.targets.attacker, p);
        }
        s.frames -= 1;
        false
    }

    /// The slash (100031d0): the next run's path (10002050); the slash motions by the side and the turn's way
    /// (1000a218 / 1000a200, 1000a074 / 1000a05c); part 1 (scale (1 + VU ±0.2) × 0.35, 3 frames on) at the run's
    /// target's point 0x10, turned to the facing, landing that target's hits on its first frame, with its sounds
    /// (1000a168); the vibration stream (entry 1); the curve from here back to the run's end over 36 frames.
    fn slice_slash(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let side = od.slice.side;
        self.slice_path(t, od, h);
        let a = od.slice.facing;
        let b = unwrap_near(a, od.slice.aim);
        let f = self.slice_file();
        let list = f.slash_motions[usize::from(side) * 2 + usize::from(b >= a)];
        Self::slice_motions(t, od, list);
        let mut dummy = super::Part::default();
        let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.2)) as f32;
        let scale = (r + self.file_f32(f.scale[0])) * self.file_f32(f.scale[1]);
        let i = (od.slice.run - 1).max(0) as usize;
        let ti = od.slice.order.get(i).copied().unwrap_or(0);
        // An empty list reads its end mark (0xff): the slash lands on nothing.
        let slot = t.frame.targets.slots.get(usize::from(ti)).copied().unwrap_or(0xff);
        let handle = t.frame.targets.handle(i32::from(ti));
        log::trace!(
            "effect {}: slash {} of {} on slot {slot:#x} (side {}, aim {})",
            self.magic,
            od.slice.run,
            od.slice.runs,
            od.slice.side,
            od.slice.aim
        );
        let mut p = self.start_sdk_part(h, f.slash_record, scale, 0, Some(Callback::TargetHits));
        p.delay = 3;
        let Some(api) = h.api.as_deref_mut() else { return };
        p.offset = api.chr_point(handle, 0x10);
        p.offset[3] = 1.0;
        p.turn[1] = od.slice.facing;
        p.value = u32::from(slot);
        t.frame.sounds.push(SoundSeq {
            file: self.layout.oef2,
            events: f.slash_sounds,
            ..SoundSeq::default()
        });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 1);
        let Some(api) = h.api.as_deref_mut() else { return };
        api.vibration(7, 0, super::sdk::vibration_bytes(&self.space, table, 0));
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let s = &mut od.slice;
        s.from = [at[0], at[1], at[2], 1.0];
        s.to = s.base;
        s.total = 0x24;
        s.frames = 0x24;
    }

    /// The battle's own path's slash (100034c0): the next path (10002050); the motions by the turn's way
    /// (1000a6f4 / 1000a230); the curve from here back to the run's end over 26 frames (no part of its own).
    fn slice_path_slash(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.slice_path(t, od, h);
        let a = od.slice.facing;
        let b = unwrap_near(a, od.slice.aim);
        let lists = self.slice_file().path_motions;
        Self::slice_motions(t, od, if b < a { lists[0] } else { lists[1] });
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
        let s = &mut od.slice;
        s.from = [at[0], at[1], at[2], 1.0];
        s.to = s.base;
        s.total = 0x1a;
        s.frames = 0x1a;
    }

    /// The curve's frame (10002de0): its frames down; the attacker along the curve (1.1, 0.8, 0.4) from its start to
    /// its end (all three axes) unless that leaves the circle; dust at its feet over the last 20 frames
    /// (10002bf0); true once its frames are out.
    fn slice_curve_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        let s = &mut od.slice;
        if s.frames > 0 {
            s.frames -= 1;
        }
        let k = s.frames as f32 / s.total as f32;
        let w = [1.1, 0.8, 0.4];
        let p = [
            curve(k, s.from[0], s.to[0], w),
            curve(k, s.from[1], s.to[1], w),
            curve(k, s.from[2], s.to[2], w),
            1.0,
        ];
        let (keep, radius) = (s.keep_in, s.radius);
        let left = s.frames;
        if let Some(api) = h.api.as_deref_mut() {
            let blocked = keep && radius - 2.0 <= xz_dist(api.battle_centre(), p);
            if !blocked {
                api.set_place(t.frame.targets.attacker, p);
            }
        }
        if left < 0x14 {
            if self.slice_file().water {
                self.slice_dust_water(t, od, h);
            } else {
                self.slice_dust(t, od, h);
            }
        }
        left <= 0
    }

    /// 10002bf0: a puff at the attacker's feet (its ground less 2, scattered within ±5 by the VU random),
    /// drifting up, 32 frames.
    fn slice_dust(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let shape = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let ground = api.chr_ground(t.frame.targets.attacker_handle) - 2.0;
        let Some(mut pool) = od.sprites.take() else { return };
        if let Some(i) = pool.take() {
            let mut dummy = super::Part::default();
            let v = self.run_part(h, false, &mut dummy, |r, _| {
                let x = r.vu_sym(5.0) as f32;
                let z = r.vu_sym(5.0) as f32;
                let vx = r.vu_sym(0.25) as f32;
                let vy = -(r.vu_unit(0.25) as f32);
                let vz = r.vu_sym(0.25) as f32;
                let a = r.vu_sym(std::f32::consts::PI) as f32;
                let sc = ((r.vu_sym(0.2) as f32) + 1.0) * 0.4;
                [x, z, vx, vy, vz, a, sc]
            });
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.frame = -1;
            s.frame_time = 0x200;
            s.animating = true;
            s.position = [at[0] + v[0], ground, at[2] + v[1], 1.0];
            s.velocity = [v[2], v[3], v[4]];
            s.angle = v[5];
            s.acceleration = [0.0, 0.01, 0.0];
            s.damping = 1.0;
            s.life = 0x20;
            s.fade_frames = 0;
            s.scale = v[6];
        }
        od.sprites = Some(pool);
    }

    /// The path of the next run (10002050): toward the run's target (the last one once all are run) from where the
    /// run starts. Which side it passes: by the next target's aim (20° apart: the side it lies on), at the first
    /// run a coin from the master generator. The point beside the target: its reach + 7 across the aim; kept in
    /// the circle by trying the other side, then the near side (and 10 further in near the edge), then the edge
    /// on the line to it (and 10 on). A point not moved so: the run's end is 32 short of it along the new aim, kept
    /// in the circle the same way. The facing now and the aim kept.
    fn slice_path(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if od.slice.battle != -1 {
            self.slice_own_path(t, od, h);
            return;
        }
        let s = &od.slice;
        let i = s.run;
        let index = |k: i32| -> u8 { s.order.get(k.max(0) as usize).copied().unwrap_or(0) };
        let ti = if i < s.runs { index(i) } else { index(i - 1) };
        let base = s.base;
        let Some(api) = h.api.as_deref_mut() else { return };
        let pos = |api: &dyn super::sdk::EffectApi, k: u8| -> [f32; 4] {
            let p = api.chr_position(t.frame.targets.handle(i32::from(k)));
            [p[0], p[1], p[2], 1.0]
        };
        let tp = pos(api, ti);
        let aim_to = |p: [f32; 4]| turned(((p[2] - base[2]) as f64).atan2((p[0] - base[0]) as f64) as f32);
        let aim = aim_to(tp);
        let mut side = od.slice.side;
        if i + 1 < od.slice.runs && index(i + 1) != ti {
            let a2 = unwrap_near(aim, aim_to(pos(api, index(i + 1))));
            side = if 0.349_065_87 <= (a2 - aim).abs() { aim <= a2 } else { a2 < aim };
        } else if i == 0 {
            side = api.effect_random() as u8 & 1 == 0;
        }
        let first_slot = t.frame.targets.slots.get(usize::from(ti)).copied().unwrap_or(0xff);
        let reach = api.reach(first_slot);
        let across = |sd: bool| if sd { -(reach + 7.0) } else { reach + 7.0 };
        let add = |p: [f32; 4], a: f32, v: [f32; 3]| -> [f32; 4] {
            let d = turned_by(a, [v[0], v[1], v[2], 1.0]);
            [p[0] + d[0], p[1] + d[1], p[2] + d[2], 1.0]
        };
        let c = api.battle_centre();
        let (keep, radius) = (od.slice.keep_in, od.slice.radius);
        let mut p = add(tp, aim, [across(side), 0.0, 0.0]);
        let mut fixed = false;
        if keep && xz_dist(c, p) > radius {
            p = add(tp, aim, [across(!side), 0.0, 0.0]);
            if xz_dist(c, p) <= radius {
                side = !side;
            } else {
                p = add(tp, aim, [0.0, 0.0, reach + 7.0]);
                let d = xz_dist(c, p);
                if d <= radius {
                    if radius - 10.0 < d {
                        p = add(p, aim, [0.0, 0.0, 10.0]);
                    }
                } else {
                    match circle_edge(base, p, c, radius) {
                        Some(e) => {
                            p[0] = e[0];
                            p[2] = e[2];
                        }
                        None => log::error!(
                            "GAP: effect {}: a run's point has no edge on its circle (the original reads stale \
                             stack values)",
                            self.magic
                        ),
                    }
                    p = add(p, aim, [0.0, 0.0, 10.0]);
                }
                fixed = true;
            }
        }
        let mut new_aim = aim;
        let mut dest = p;
        if !fixed {
            new_aim = aim_to(p);
            dest = add(p, new_aim, [0.0, 0.0, -32.0]);
            if keep {
                let d = xz_dist(c, dest);
                if d > radius {
                    match circle_edge(base, dest, c, radius) {
                        Some(e) => {
                            dest[0] = e[0];
                            dest[2] = e[2];
                        }
                        None => log::error!(
                            "GAP: effect {}: a run's end has no edge on its circle (the original reads stale \
                             stack values)",
                            self.magic
                        ),
                    }
                    dest = add(dest, new_aim, [0.0, 0.0, 10.0]);
                } else if radius - 10.0 < d {
                    dest = add(dest, new_aim, [0.0, 0.0, 10.0]);
                }
            }
        }
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let s = &mut od.slice;
        s.side = side;
        s.point = p;
        s.dest = dest;
        s.facing = facing;
        s.aim = new_aim;
    }

    /// The battle's own path (10001a30): its two ends from the list at 1000a098 (x, z pairs), or for a path by the
    /// target's id from 1000a1c0 turned by the first target's facing about its place; the run's end the first or
    /// (alternating, odd runs) the second, the point beside the middle of the two, the aim toward the end, the
    /// side by the first target's aim.
    fn slice_own_path(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let handle0 = t.frame.targets.handle(0);
        let f = self.slice_file();
        if f.water {
            self.slice_own_path_water(t, od, h);
            return;
        }
        let ends: [f32; 4] = if od.slice.battle == -2 {
            let at = f.id_ends[0] + od.slice.by_id as u32 * 0x10;
            let f = turned(api.chr_facing(handle0));
            let tp = api.chr_position(handle0);
            let a = turned_by(f, [self.file_f32(at), 0.0, self.file_f32(at + 4), 1.0]);
            let b = turned_by(f, [self.file_f32(at + 8), 0.0, self.file_f32(at + 0xc), 1.0]);
            [tp[0] + a[0], tp[2] + a[2], tp[0] + b[0], tp[2] + b[2]]
        } else {
            let at = f.battle_ends[0] + od.slice.battle as u32 * 0x10;
            std::array::from_fn(|k| self.file_f32(at + 4 * k as u32))
        };
        let s = &od.slice;
        let (x, z) = if s.alternate == 0 || s.run & 1 != 0 { (ends[0], ends[1]) } else { (ends[2], ends[3]) };
        let base = s.base;
        let aim = turned(((z - base[2]) as f64).atan2((x - base[0]) as f64) as f32);
        let point = [(ends[2] - ends[0]) * 0.5 + ends[0], base[1], (ends[3] - ends[1]) * 0.5 + ends[1], 1.0];
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let tp = api.chr_position(handle0);
        let a2 = unwrap_near(aim, turned(((tp[2] - base[2]) as f64).atan2((tp[0] - base[0]) as f64) as f32));
        let s = &mut od.slice;
        s.point = point;
        s.dest = [x, base[1], z, 1.0];
        s.facing = facing;
        s.aim = aim;
        s.side = a2 < aim;
    }

    /// The Slice & Dice file's table.
    pub(super) fn slice_file(&self) -> &'static SliceFile {
        if self.magic == 448 { &SLICE_WATER } else { &SLICE_LAND }
    }

    /// The battle's own path under water (10005230): its two ends as points (the battle's from 10009250 and
    /// 100092f8; by the target's id from 100092e0 and 100092d0, each made w 1 in the file, turned by the first
    /// target's facing and added to its place), the run's end the first or (alternating, odd runs) the second,
    /// the point beside the middle of the two (its height too), the aim toward the end, the side by the first
    /// target's aim.
    fn slice_own_path_water(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let f = self.slice_file();
        let Some(api) = h.api.as_deref_mut() else { return };
        let handle0 = t.frame.targets.handle(0);
        let point = |e: &Effect, at: u32| [e.file_f32(at), e.file_f32(at + 4), e.file_f32(at + 8)];
        let (first, second) = if od.slice.battle == -2 {
            let k = od.slice.by_id as u32 * 0x10;
            let facing = turned(api.chr_facing(handle0));
            let tp = api.chr_position(handle0);
            let mut end = |at: u32| {
                self.space.set_u32(at + 0xc, 1.0f32.to_bits());
                let p = point(self, at);
                let d = turned_by(facing, [p[0], p[1], p[2], 1.0]);
                [tp[0] + d[0], tp[1] + d[1], tp[2] + d[2]]
            };
            let a = end(f.id_ends[0] + k);
            let b = end(f.id_ends[1] + k);
            (a, b)
        } else {
            let k = od.slice.battle as u32 * 0x10;
            (point(self, f.battle_ends[0] + k), point(self, f.battle_ends[1] + k))
        };
        let s = &od.slice;
        let end = if s.alternate == 0 || s.run & 1 != 0 { first } else { second };
        let base = s.base;
        let aim = turned(((end[2] - base[2]) as f64).atan2((end[0] - base[0]) as f64) as f32);
        let middle = std::array::from_fn::<f32, 3, _>(|c| (second[c] - first[c]) * 0.5 + first[c]);
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let tp = api.chr_position(handle0);
        let a2 = unwrap_near(aim, turned(((tp[2] - base[2]) as f64).atan2((tp[0] - base[0]) as f64) as f32));
        let s = &mut od.slice;
        s.point = [middle[0], middle[1], middle[2], 1.0];
        s.dest = [end[0], end[1], end[2], 1.0];
        s.facing = facing;
        s.aim = aim;
        s.side = a2 < aim;
    }

    /// The dust under water (10006700): one sprite of the shape at the particle environment's second list
    /// (+0xc) at the attacker's place (x and z scattered within ±5), sinking (−(0.2 + 0.5·VU)) and slowing
    /// upward by 0.02 a frame, a random turn, size (1 ± 0.2)·0.02, living 24 frames and fading out over them.
    fn slice_dust_water(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let shape = self.space.u32(self.env.lists[1] + 0xc);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let Some(mut pool) = od.sprites.take() else { return };
        if let Some(i) = pool.take() {
            let mut dummy = super::Part::default();
            let v = self.run_part(h, false, &mut dummy, |r, _| {
                let x = r.vu_sym(5.0) as f32;
                let z = r.vu_sym(5.0) as f32;
                let vx = r.vu_sym(0.25) as f32;
                let vy = -((r.vu_sym(0.5) as f32) + 0.2);
                let vz = r.vu_sym(0.25) as f32;
                let a = r.vu_sym(std::f32::consts::PI) as f32;
                let sc = ((r.vu_sym(0.2) as f32) + 1.0) * 0.02;
                [x, z, vx, vy, vz, a, sc]
            });
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.frame = -1;
            s.frame_time = 0x200;
            s.animating = true;
            s.position = [at[0] + v[0], at[1], at[2] + v[1], 1.0];
            s.velocity = [v[2], v[3], v[4]];
            s.angle = v[5];
            s.acceleration = [0.0, -0.02, 0.0];
            s.damping = 1.0;
            s.life = 0x18;
            s.fade_frames = 0x18;
            s.colour_to[3] = 0;
            s.scale = v[6];
        }
        od.sprites = Some(pool);
    }

    /// An overdrive's own work in the start entry: Energy Rain's path (10004100).
    pub(super) fn overdrive_start(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(mut od) = t.overdrive.take() else { return };
        // (Under water, 100050a0: no path.)
        if od.layout.kind == Overdrive::EnergyRain && !self.rain_water() {
            self.rain_path(t, &mut od, h);
        }
        if od.layout.kind == Overdrive::Hellfire {
            self.hellfire_start(t, h);
        }
        if od.layout.kind == Overdrive::Threaten {
            self.threaten_start(t, &mut od, h);
        }
        if od.layout.kind == Overdrive::Provoke {
            self.provoke_start(t, &mut od, h);
        }
        if od.layout.kind == Overdrive::Bribe {
            self.bribe_start(t, &mut od, h);
        }
        if matches!(od.layout.kind, Overdrive::Zanmato | Overdrive::ZanmatoShort) {
            self.zanmato_start(t, &mut od, h);
        }
        t.overdrive = Some(od);
    }

    /// Energy Rain's path (10004100, at the start): from the attacker's place, toward the target nearest it
    /// (3D, 10001540): the run to its reach + 20 before it at the attacker's height (frames: the distance over 3,
    /// at least 9; 10001730), the jump to its point 1 lifted 5 (half the distance, 9..15 frames; 10001920), the
    /// rise to 80 above (30 in the battles listed at 1000a8c8) its reach + 50 before it (half the distance, at least
    /// 35 frames), turned to the targets' centre (on the first target's ground; the attacker's height in battle
    /// 0x18b0046; 10001aa0); the camera buffer: the target, the three frame counts (0x82c).
    fn rain_path(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let label_list = 0x1000_a8c8;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(t.frame.targets.attacker_handle);
        let place = [at[0], at[1], at[2], 1.0];
        let label = api.battle_label();
        let mut battle = -1;
        let mut k = 0u32;
        loop {
            let v = self.space.u32(label_list + 4 * k);
            if v == u32::MAX {
                break;
            }
            if v == label {
                battle = k as i32;
                break;
            }
            k += 1;
        }
        let pos = |api: &dyn super::sdk::EffectApi, i: i32| -> [f32; 4] {
            let p = api.chr_position(t.frame.targets.handle(i));
            [p[0], p[1], p[2], 1.0]
        };
        let (mut target, mut best) = (0i32, 10000.0f32);
        for i in 0..t.frame.targets.slots.len() as i32 {
            let p = pos(api, i);
            let (dx, dy, dz) = (place[0] - p[0], place[1] - p[1], place[2] - p[2]);
            let d = ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32;
            if d < best {
                target = i;
                best = d;
            }
        }
        let tp = pos(api, target);
        let aim = turned(((tp[2] - at[2]) as f64).atan2((tp[0] - at[0]) as f64) as f32);
        let slot = t.frame.targets.slots.get(target as usize).copied().unwrap_or(0xff);
        let reach = api.reach(slot);
        // 10001730.
        let d = turned_by(aim, [0.0, 0.0, reach + 20.0, 1.0]);
        let run_to = [tp[0] + d[0], place[1], tp[2] + d[2], 1.0];
        let (dx, dz) = (place[0] - run_to[0], place[2] - run_to[2]);
        let dist = ((0.0f32 + dx * dx + dz * dz) as f64).sqrt() as f32;
        let run = ((dist / 3.0) as i32).max(9);
        // 10001920.
        let mut jump_to = api.chr_point(t.frame.targets.handle(target), 1);
        jump_to[3] = 1.0;
        jump_to[1] += 5.0;
        let (dx, dy, dz) = (run_to[0] - jump_to[0], run_to[1] - jump_to[1], run_to[2] - jump_to[2]);
        let dist = ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32;
        let jump = ((dist * 0.5) as i32).clamp(9, 0xf);
        let n = 1.0 / jump as f32;
        let step =
            [n * (jump_to[0] - run_to[0]), n * (jump_to[1] - run_to[1]), (jump_to[2] - run_to[2]) * n, 0.0];
        // 10001aa0.
        let rise = if battle != -1 { -30.0 } else { -80.0 };
        let d = turned_by(aim, [0.0, rise, reach + 50.0, 1.0]);
        let air_to = [tp[0] + d[0], place[1] + d[1], tp[2] + d[2], 1.0];
        let (dx, dy, dz) = (jump_to[0] - air_to[0], jump_to[1] - air_to[1], jump_to[2] - air_to[2]);
        let dist = ((dy * dy + dx * dx + dz * dz) as f64).sqrt() as f32;
        let air = ((dist * 0.5) as i32).max(0x23);
        let n = t.frame.targets.slots.len() as f32;
        let mut sum = [0.0f32; 3];
        for i in 0..t.frame.targets.slots.len() as i32 {
            let p = pos(api, i);
            sum = [p[0] + sum[0], p[1] + sum[1], p[2] + sum[2]];
        }
        let mut centre = [sum[0] / n, sum[1] / n, sum[2] / n, 1.0];
        centre[1] = if label == 0x018b_0046 { place[1] } else { api.chr_ground(t.frame.targets.handle(0)) };
        let (cx, cz) = (centre[0] - air_to[0], centre[2] - air_to[2]);
        let level = ((cz * cz + cx * cx) as f64).sqrt();
        let pitch = (f64::from(centre[1] - air_to[1])).atan2(level) as f32;
        let air_turn = turned((cz as f64).atan2(cx as f64) as f32);
        api.set_camera_buf(0, i32::from(slot));
        api.set_camera_buf(1, run);
        api.set_camera_buf(2, jump);
        api.set_camera_buf(3, air);
        od.rain = Rain {
            battle,
            target,
            aim,
            place,
            run_to,
            jump_to,
            air_to,
            centre,
            step,
            pitch,
            air_turn,
            run: (run, run),
            jump,
            air: (air, air),
            held: place,
            held_turn: 0.0,
            held_matrix: None,
            beams: Vec::new(),
            bounces: Vec::new(),
        };
    }

    /// Energy Rain's rise (10001e50): part 7 (scale 0.15) at the attacker 0.5 up, turned to the aim; the attacker
    /// held by the effect (0x348) at its place (+0xd10, turned by the aim).
    fn rain_rise(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let water = self.rain_water();
        let scale = self.file_f32(0x1000_9374);
        // (Under water, 10005660: part 8, 2 up, with its sounds 1000a9a4.)
        let mut p = self.start_sdk_part(h, if water { 8 } else { 7 }, scale, 0, None::<Callback>);
        p.offset = od.rain.place;
        p.offset[1] -= if water { 2.0 } else { 0.5 };
        p.turn[1] = od.rain.aim;
        if water {
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: 0x1000_a9a4,
                ..SoundSeq::default()
            });
            p.sounds = Some(t.frame.sounds.len() - 1);
        }
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.rain.held_turn = od.rain.aim;
        od.rain.held = od.rain.place;
        if let Some(api) = h.api.as_deref_mut() {
            // The matrix built (turns 0, the aim, 0) is replaced by the body's root (0x348) before it holds it.
            api.hold_body(t.frame.targets.attacker, true);
            od.rain.held_matrix = api.chr_root(t.frame.targets.attacker_handle);
        }
    }

    /// Energy Rain's run (10003c30, the timeline's callback): over its frames the held place from the attacker's
    /// place to the run's end (x, z); at 8 left the motions 1000a740; then the timeline on.
    fn rain_run(&mut self, t: &mut Toolkit, od: &mut OverdriveState) {
        let r = &mut od.rain;
        if r.run.0 > 0 {
            r.run.0 -= 1;
        }
        let k = r.run.0 as f32 / r.run.1 as f32;
        r.held[0] = r.run_to[0] * (1.0 - k) + r.place[0] * k;
        r.held[2] = r.run_to[2] * (1.0 - k) + r.place[2] * k;
        let (left, done) = (r.run.0, r.run.0 < 1);
        if left == 8 {
            Self::slice_motions(t, od, 0x1000_a740);
        }
        if done {
            od.script.state = ScriptState::Running;
        }
    }

    /// Energy Rain's jump (10003a40, the timeline's callback): the held place steps on; at 8 left the motions
    /// 1000a7b8; at 1 part 6 (scale 0.25) at the jump's end, turned to the aim, its origin (0, −4, −6), the target's
    /// damage motion (0xd); at the end the held place is the jump's end and the timeline on.
    fn rain_jump(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let r = &mut od.rain;
        if r.jump > 0 {
            r.jump -= 1;
        }
        for k in 0..3 {
            r.held[k] += r.step[k];
        }
        let left = r.jump;
        if left == 8 {
            Self::slice_motions(t, od, 0x1000_a7b8);
        }
        if left == 1 {
            let scale = self.file_f32(0x1000_9378);
            let mut p = self.start_sdk_part(h, 6, scale, 0, None::<Callback>);
            p.offset = od.rain.jump_to;
            p.turn[1] = od.rain.aim;
            p.origin[1] = -4.0;
            p.origin[2] = -6.0;
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            let slot = t
                .frame
                .targets
                .slots
                .get(od.rain.target as usize)
                .copied()
                .unwrap_or(t.frame.targets.attacker);
            if let Some(api) = h.api.as_deref_mut() {
                api.damage_motion(slot, 0xd, 1);
            }
        }
        if left < 1 {
            od.rain.held = od.rain.jump_to;
            od.script.state = ScriptState::Running;
        }
    }

    /// Energy Rain's rise into the air (100021d0, the timeline's callback): the held place along the curve (1.01,
    /// 1.5, 1.0) from the jump's end to the air point, its turn toward the air turn; at 10 left the charge
    /// (10002120: part 4 (scale 0.09) on the weapon's element 0, turned to the aim, its sounds 1000a7c8; the light
    /// from 1.0 to 0.5 over 50); at the end the held place is the air point and the timeline on.
    fn rain_air(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let water = self.rain_water();
        let r = &mut od.rain;
        if r.air.0 > 0 {
            r.air.0 -= 1;
        }
        let k = r.air.0 as f32 / r.air.1 as f32;
        // (Under water, 10005cf0: from the attacker's place, the curve (0.99, 1.1, 0.8), the charge at 50 left.)
        let (w, from) = if water { ([0.99, 1.1, 0.8], r.place) } else { ([1.01, 1.5, 1.0], r.jump_to) };
        for c in 0..3 {
            r.held[c] = curve(k, from[c], r.air_to[c], w);
        }
        let b = unwrap_near(r.held_turn, r.air_turn);
        r.held_turn = wrap(r.held_turn * k + (1.0 - k) * b);
        // 10004da0: the held matrix's rows rebuilt (its place row the zero point until the timeline task's copy).
        if let Some(api) = h.api.as_deref() {
            let m = held_body_matrix(api, t.frame.targets.attacker_handle, [0.0, r.held_turn, 0.0]);
            r.held_matrix = Some(m);
        }
        let left = r.air.0;
        if left == if water { 0x32 } else { 10 } {
            let scale = self.file_f32(0x1000_936c);
            let mut p = self.start_sdk_part(h, 4, scale, 0, None::<Callback>);
            p.turn[1] = od.rain.aim;
            p.each_frame = Some(Callback::WeaponPoint);
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: if water { 0x1000_a910 } else { 0x1000_a7c8 },
                ..SoundSeq::default()
            });
            p.sounds = Some(t.frame.sounds.len() - 1);
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            self.add_light(t, 1.0, 0.5, 0x32, 0);
        }
        if left < 1 {
            od.rain.held = od.rain.air_to;
            od.script.state = ScriptState::Running;
        }
    }

    /// Energy Rain's beams (10002950): sixteen from 8 before the held place (10 up) toward the targets' centre,
    /// each ending at a point ±50 along a turn ±π about the aim (flattened by half), bent through a point a tenth
    /// of the way on and up to 100 out along a random roll; 20 + rand() % 6 frames each (100025e0, kind 0); the
    /// light from 0.5 to 0.5 (red 0.6) over 20 after 45.
    fn rain_beams(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use crate::chr::elements::{IDENTITY, apply4, mul, rot_x, rot_y, rot_z};
        let r = &od.rain;
        let d = turned_by(r.air_turn, [0.0, 0.0, -8.0, 1.0]);
        let start = [r.held[0] + d[0], (r.held[1] + d[1]) - 10.0, r.held[2] + d[2], 1.0];
        // The flattening matrix: z scaled by half (+0x28 of the unit matrix), turned to the air turn.
        let flat = rot_y(
            &{
                let mut m = IDENTITY;
                m[10] = 0.5;
                m
            },
            r.air_turn,
        );
        let mut beams = Vec::with_capacity(16);
        let water = self.rain_water();
        for _ in 0..16 {
            let mut dummy = super::Part::default();
            // (Under water, 10006670: a height ±20 first.)
            let rise =
                if water { self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(20.0)) as f32 } else { 0.0 };
            let along = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(50.0)) as f32;
            let spin = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(std::f32::consts::PI)) as f32;
            let m = mul(&flat, &rot_y(&IDENTITY, spin));
            let o = apply4(&m, [0.0, rise, along, 1.0]);
            let end = [r.centre[0] + o[0], r.centre[1] + o[1], r.centre[2] + o[2], 1.0];
            let (dx, dy, dz) = (end[0] - start[0], end[1] - start[1], end[2] - start[2]);
            let mut mid = [start[0] + dx * 0.1, start[1] + dy * 0.1, start[2] + dz * 0.1, 1.0];
            let level = ((dz * dz + dx * dx) as f64).sqrt();
            let pitch = (f64::from(dy)).atan2(level) as f32;
            let yaw = turned((dz as f64).atan2(dx as f64) as f32);
            let roll = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(std::f32::consts::PI)) as f32;
            let m = rot_y(&rot_x(&rot_z(&IDENTITY, roll), pitch), yaw);
            let out = self.run_part(h, false, &mut dummy, |r, _| r.vu_unit(100.0)) as f32;
            let o = apply4(&m, [0.0, out, 0.0, 1.0]);
            for c in 0..3 {
                mid[c] += o[c];
            }
            let frames = h.crt.rand() % 6 + 0x14;
            let mut trail = Trail::new(self.group_shape(4), start, 0x32);
            trail.colour_from = [0x20, 0x20, 0x80, 0x80];
            trail.colour_to = [0x40, 0, 0x20, 0];
            trail.width_to = 2.0;
            trail.spacing = 0.75;
            beams.push(Beam {
                start,
                mid,
                end,
                frames,
                total: frames,
                trail,
                drift: 0,
                place: end,
                step: [0.0; 3],
            });
        }
        od.rain.beams = beams;
        t.frame.tasks.add(0, Job::RainBeams);
        self.add_light(t, 0.5, 0.5, 0x14, 0x2d);
        if let Some(l) = t.lights.last_mut() {
            l.to[0] = 0.6;
        }
    }

    /// The beams' frame (100025e0, kind 0): each along its curve (a cubic from its start through its bend to its
    /// end) while frames are left, at its end part 1 (scale (1 + VU ±0.5) × 0.3) there, turned to the air turn,
    /// 0.5 up; after it the trail halves a frame. Under water (10006110) it drifts on along its last step instead,
    /// fading over 16 frames.
    pub(super) fn rain_beams_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let turn = od.rain.air_turn;
        let water = self.rain_water();
        const WIDTH: f32 = 0.06;
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        for n in 0..od.rain.beams.len() {
            let b = &mut od.rain.beams[n];
            let first = n as u32 * 0x40;
            if b.frames < 1 {
                if water && b.drift > 0 {
                    b.drift -= 1;
                    b.trail.colour_from[3] = (b.drift * 0x80 / 16) as u8;
                    for c in 0..3 {
                        b.place[c] += b.step[c];
                    }
                    let at = b.place;
                    self.draw_trail_back(&mut b.trail, WIDTH, first, flags, at, h);
                } else if !water && b.trail.count > 0 {
                    b.trail.count /= 2;
                    let at = b.end;
                    self.draw_trail_back(&mut b.trail, WIDTH, first, flags, at, h);
                }
                continue;
            }
            b.frames -= 1;
            let end = b.end;
            let at = b.point(b.frames as f32 / b.total as f32);
            self.draw_trail_back(&mut b.trail, WIDTH, first, flags, at, h);
            if b.frames == 0 {
                let before = b.point(1.0 / b.total as f32);
                b.step = std::array::from_fn(|c| end[c] - before[c]);
                b.drift = 0x10;
                let mut dummy = super::Part::default();
                let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.5)) as f32;
                // (Under water, 10006110: part 2 at the end itself.)
                let (one, k) = if water { (0x1000_9388, 0x1000_9378) } else { (0x1000_9384, 0x1000_937c) };
                let scale = (r + self.file_f32(one)) * self.file_f32(k);
                let mut p = self.start_sdk_part(h, if water { 2 } else { 1 }, scale, 0, None::<Callback>);
                p.turn[1] = turn;
                p.offset = end;
                if !water {
                    p.offset[1] -= 0.5;
                }
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
        }
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// Energy Rain's finale (10003400): part 10 (the limit's part 3; scale 0.3) at the targets' centre 0.5 up,
    /// turned to the air turn, with its sounds (1000a748 / 1000a760); a white fade 0x80 → 0 over 20; a shake
    /// (x 0.2, y 3 → 1.5, 50 frames); every target held by the effect for 45 + rand() % 6 frames (4 for one fixed in
    /// place) while it bounces up and tumbles (10003180), its hits landing as it is let go; the light from 0.5
    /// (red 0.6) to 1.0 over 30 after 50; the after-image off.
    fn rain_finale(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let water = self.rain_water();
        // (Under water, 10007150: parts 0 / 9, sounds 1000a8e8 / 1000a8d0, the scale [10009378].)
        let (record, events) = match (water, od.limit) {
            (false, true) => (3, 0x1000_a760),
            (false, false) => (10, 0x1000_a748),
            (true, true) => (0, 0x1000_a8e8),
            (true, false) => (9, 0x1000_a8d0),
        };
        let scale = self.file_f32(if water { 0x1000_9378 } else { 0x1000_937c });
        let mut p = self.start_sdk_part(h, record, scale, 0, None::<Callback>);
        p.turn[1] = od.rain.air_turn;
        p.offset = od.rain.centre;
        p.offset[1] -= 0.5;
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
        od.shakes.push(Shake {
            x: [0.0, 0.2, 0.0],
            y: [3.0, 1.5, 0.0],
            t: 0.0,
            step: f32::from_bits(0x3ca3_d70a),
            delay: 0,
            frames: 0x32,
            flags: 3,
        });
        let s = od.shakes.len() - 1;
        t.frame.tasks.add(1, Job::Shake(s));
        od.rain.bounces.clear();
        if water {
            self.rain_pushes(t, od, h);
        }
        for (i, &slot) in t.frame.targets.slots.clone().iter().enumerate() {
            if water {
                break;
            }
            let Some(api) = h.api.as_deref_mut() else { return };
            api.hold_body(slot, true);
            let frames = h.crt.rand() % 6 + 0x2d;
            let Some(api) = h.api.as_deref_mut() else { return };
            let free = !api.fixed_body(slot);
            let handle = api.chr_handle(slot);
            let base = api.chr_root(handle).unwrap_or(crate::chr::elements::IDENTITY);
            let mut b =
                Bounce { slot, frames, total: frames, free, base, start_y: base[13], ..Bounce::default() };
            if free {
                b.velocity = -4.0;
                b.lift = -4.0 / (frames as f32 * -0.5);
                b.spin = if h.crt.rand() & 1 == 0 { 6.283_185_5 } else { -6.283_185_5 };
                let mut dummy = super::Part::default();
                b.pitch = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.314_159_3)) as f32;
                b.roll = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(1.570_796_4)) as f32;
                let Some(api) = h.api.as_deref() else { return };
                // The tumble's test: a record's reach (0x3ec; else its model block's +0x20 × its z scale) and its
                // height (0x5b0 × its y scale).
                let reach = if !t.frame.targets.actor && slot < 0x20 {
                    api.reach(slot)
                } else {
                    log::error!(
                        "GAP: effect {}: target {i}'s model block height (0x4c) is not read",
                        self.magic
                    );
                    0.0
                };
                let height = api.chr_model_height(handle) * api.chr_scale(handle, 0xff, false)[1];
                b.tumbles = !(13.0 < reach || 26.0 < height);
            } else {
                b.frames = 4;
            }
            od.rain.bounces.push(b);
        }
        t.frame.tasks.add(1, Job::RainBounce);
        self.add_light(t, 0.5, 1.0, 0x1e, 0x32);
        if let Some(l) = t.lights.last_mut() {
            l.from[0] = 0.6;
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.after_image_off(od.after_image);
        }
        od.after_image = u32::MAX;
    }

    /// The file is Energy Rain under water (0449).
    pub(super) fn rain_water(&self) -> bool {
        self.magic == 449
    }

    /// Energy Rain's swim up (10005850, under water): the air point 10 up and 30 on along the aim from the
    /// attacker's place, 60 frames; the targets' centre (10001770: their places' mean); the pitch and turn from
    /// the air point toward it; the weapon's after-image on (0x9bc).
    fn rain_swim(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let r = &mut od.rain;
        let d = turned_by(r.aim, [0.0, -10.0, 30.0, 1.0]);
        r.air_to = [r.place[0] + d[0], r.place[1] + d[1], r.place[2] + d[2], 1.0];
        r.air = (0x3c, 0x3c);
        let Some(api) = h.api.as_deref() else { return };
        let n = t.frame.targets.slots.len();
        let mut sum = [0.0f32; 3];
        for i in 0..n as i32 {
            let p = api.chr_position(t.frame.targets.handle(i));
            sum = [p[0] + sum[0], p[1] + sum[1], p[2] + sum[2]];
        }
        let n = n as f32;
        r.centre = [sum[0] / n, sum[1] / n, sum[2] / n, 1.0];
        let (dx, dy, dz) = (r.centre[0] - r.air_to[0], r.centre[1] - r.air_to[1], r.centre[2] - r.air_to[2]);
        let level = ((dz * dz + dx * dx) as f64).sqrt();
        r.pitch = (f64::from(dy)).atan2(level) as f32;
        r.air_turn = turned((dz as f64).atan2(dx as f64) as f32);
        if let Some(m) = h.et.as_deref_mut() {
            od.after_image = m.weapon_afterimage(t.frame.targets.attacker_handle);
        }
    }

    /// The finale's targets under water (10007150): each held by the effect for 45 + rand() % 6 frames (4 for one
    /// the battle keeps from being pushed, 0x854) while it is pushed toward the targets' centre (1.2 a frame along
    /// its pitch and turn there, slowing to nothing) and tumbles as on land.
    fn rain_pushes(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
        let centre = od.rain.centre;
        for (i, &slot) in t.frame.targets.slots.clone().iter().enumerate() {
            let Some(api) = h.api.as_deref_mut() else { return };
            api.hold_body(slot, true);
            let frames = h.crt.rand() % 6 + 0x2d;
            let Some(api) = h.api.as_deref_mut() else { return };
            let free = !api.unpushable(slot);
            let handle = api.chr_handle(slot);
            let base = api.chr_root(handle).unwrap_or(IDENTITY);
            let mut b =
                Bounce { slot, frames, total: frames, free, base, start_y: base[13], ..Bounce::default() };
            if free {
                let (dx, dy, dz) = (centre[0] - base[12], centre[1] - base[13], centre[2] - base[14]);
                let level = ((dz * dz + dx * dx) as f64).sqrt();
                let pitch = (f64::from(dy)).atan2(level) as f32;
                let turn = turned((dz as f64).atan2(dx as f64) as f32);
                let v = apply4(&rot_y(&rot_x(&IDENTITY, pitch), turn), [0.0, 0.0, 1.2, 1.0]);
                let n = frames as f32 * -1.0;
                b.push = [v[0], v[1], v[2]];
                b.slow = [v[0] / n, v[1] / n, v[2] / n];
                b.spin = if h.crt.rand() & 1 == 0 { 6.283_185_5 } else { -6.283_185_5 };
                let mut dummy = super::Part::default();
                b.pitch = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.314_159_3)) as f32;
                b.roll = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(1.570_796_4)) as f32;
                let Some(api) = h.api.as_deref() else { return };
                let reach = if !t.frame.targets.actor && slot < 0x20 {
                    api.reach(slot)
                } else {
                    log::error!(
                        "GAP: effect {}: target {i}'s model block height (0x4c) is not read",
                        self.magic
                    );
                    0.0
                };
                let height = api.chr_model_height(handle) * api.chr_scale(handle, 0xff, false)[1];
                b.tumbles = !(13.0 < reach || 26.0 < height);
            } else {
                b.frames = 4;
            }
            od.rain.bounces.push(b);
        }
    }

    /// The targets' push (10006eb0, kind 1, under water): each pushed target's push slows and moves its matrix
    /// (all three axes), its tumble easing in; at its end the target let go (10001ac0) and placed where it was
    /// pushed to (100016b0: a record's place, else its body's), and the attacker's hits on it land.
    fn rain_push_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        for b in &mut od.rain.bounces {
            if b.frames < 1 {
                continue;
            }
            b.frames -= 1;
            if b.free {
                for c in 0..3 {
                    b.push[c] += b.slow[c];
                    b.base[12 + c] += b.push[c];
                }
                let k = 1.0 - b.frames as f32 / b.total as f32;
                let turn = [wrap(b.spin * k), wrap(b.pitch * k), wrap(b.roll * k)];
                let m = if b.tumbles {
                    use crate::chr::elements::{IDENTITY, mul, rot_x, rot_y, rot_z};
                    let rot = rot_y(&rot_x(&rot_z(&IDENTITY, turn[2]), turn[0]), turn[1]);
                    let mut m = mul(&b.base, &rot);
                    m[12..16].copy_from_slice(&b.base[12..16]);
                    m
                } else {
                    b.base
                };
                if let Some(api) = h.api.as_deref_mut() {
                    let handle = api.chr_handle(b.slot);
                    move_held(api, handle, m);
                }
            }
            if b.frames == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                api.hold_body(b.slot, false);
                let p = [b.base[12], b.base[13], b.base[14], 1.0];
                if !t.frame.targets.actor && b.slot < 0x20 {
                    api.set_place(b.slot, p);
                } else {
                    let handle = api.chr_handle(b.slot);
                    api.place_chr(handle, [p[0], p[1], p[2]]);
                }
                api.set_damage_all(t.frame.targets.attacker, i32::from(b.slot), 0);
            }
        }
        TaskEnd::Keep
    }

    /// The targets' bounce (10003180, kind 1): each target's frames down (a free one rising by its velocity, its
    /// tumble easing in: the effect's own matrix); at its end let go (10004ce0) and the attacker's hits on it land.
    pub(super) fn rain_bounce_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        if self.rain_water() {
            return self.rain_push_step(t, h);
        }
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Keep };
        for b in &mut od.rain.bounces {
            if b.frames < 1 {
                continue;
            }
            b.frames -= 1;
            if b.free {
                b.velocity += b.lift;
                b.base[13] += b.velocity;
                if b.start_y < b.base[13] {
                    b.base[13] = b.start_y;
                }
                b.height = b.base[13];
                let k = 1.0 - b.frames as f32 / b.total as f32;
                let turn = [wrap(b.spin * k), wrap(b.pitch * k), wrap(b.roll * k)];
                let m = if b.tumbles {
                    use crate::chr::elements::{IDENTITY, mul, rot_x, rot_y, rot_z};
                    let rot = rot_y(&rot_x(&rot_z(&IDENTITY, turn[2]), turn[0]), turn[1]);
                    let mut m = mul(&b.base, &rot);
                    m[12..16].copy_from_slice(&b.base[12..16]);
                    m
                } else {
                    b.base
                };
                if let Some(api) = h.api.as_deref_mut() {
                    let handle = api.chr_handle(b.slot);
                    move_held(api, handle, m);
                }
            }
            if b.frames == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                api.hold_body(b.slot, false);
                api.set_damage_all(t.frame.targets.attacker, i32::from(b.slot), 0);
            }
        }
        TaskEnd::Keep
    }
}

/// A point along a path (10003810): component `c` of `points` (`n` of them) at `t` — between the point at
/// trunc(t) and the next (the last stays), the nearer end pulled toward the middle of its neighbours by
/// (0.5 − f) / 1.51 (or (f − 0.499999) / 1.51 past the middle; the first point's no pull), then the straight
/// point at the fraction f.
pub(super) fn path_point(points: &[[f32; 4]], c: usize, n: usize, t: f32) -> f32 {
    path_point_by(|k| points[k as usize][c], n as i32, t)
}

/// [`path_point`] over a point reader (the file's words: a curve's points as the original reads them).
pub(super) fn path_point_by(at: impl Fn(i32) -> f32, n: i32, t: f32) -> f32 {
    let i = t as i32;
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

/// 0x518 (62fd70): `out = c · (1 − t) + b · t`, and w copied from `b`.
pub fn inter_xyz(b: [f32; 4], c: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    [c[0] * u + b[0] * t, c[1] * u + b[1] * t, c[2] * u + b[2] * t, b[3]]
}

/// A motion sequence of the attacker's ([`MotionSeq::mode`]).
pub(super) fn motion(t: &Toolkit, list: u32, mode: u16) -> MotionSeq {
    MotionSeq {
        list,
        target: -1,
        slot: t.frame.targets.attacker,
        handle: t.frame.targets.attacker_handle,
        at: -1,
        done: false,
        wait: 1,
        count: 0,
        mode,
    }
}

/// The distance on the ground between two points (z² + x², in double for the root).
fn xz_dist(a: [f32; 4], b: [f32; 4]) -> f32 {
    let (dx, dz) = (a[0] - b[0], a[2] - b[2]);
    ((dz * dz + dx * dx) as f64).sqrt() as f32
}

/// `b` taken round to the side of `a` it is nearer: with `a` ≥ 0 a negative `b` more than π below it gains 2π;
/// with `a` < 0 a positive `b` more than π above it becomes −π − (π − b).
fn unwrap_near(a: f32, b: f32) -> f32 {
    use std::f32::consts::PI;
    if 0.0 <= a {
        if b < 0.0 && PI < a - b {
            return b + PI + PI;
        }
    } else if 0.0 < b && PI < b - a {
        return -PI - (PI - b);
    }
    b
}

/// 100016c0: where the line from `from` to `to` meets the circle about `c` of radius `r` (x and z, y 0), the
/// crossing on the way from `from` toward `to`; none when the line misses it.
fn circle_edge(from: [f32; 4], to: [f32; 4], c: [f32; 4], r: f32) -> Option<[f32; 4]> {
    let dz = to[2] - from[2];
    let dx = from[0] - to[0];
    let k = (to[0] * from[2] - from[0] * to[2]) + c[2] * dx + c[0] * dz;
    let a = dz * dz + dx * dx;
    let kz = k * dz;
    let kx = k * dx;
    let d1 = kz * kz - (k * k - dx * dx * r * r) * a;
    let d2 = kx * kx - (k * k - dz * dz * r * r) * a;
    if d1 < 0.0 || d2 < 0.0 {
        return None;
    }
    let (x1, x2, z1, z2);
    if dx.abs() < dz.abs() {
        let s = f64::from(d2).sqrt();
        let za = ((s - f64::from(kx)) / f64::from(a)) as f32;
        let zb = ((f64::from(-kx) - s) / f64::from(a)) as f32;
        z1 = za;
        z2 = zb;
        x1 = -((za * dx + k) / dz);
        x2 = -((zb * dx + k) / dz);
    } else {
        let s = f64::from(d1).sqrt();
        let xa = ((s - f64::from(kz)) / f64::from(a)) as f32;
        let xb = ((f64::from(-kz) - s) / f64::from(a)) as f32;
        x1 = xa;
        x2 = xb;
        z1 = -((xa * dz + k) / dx);
        z2 = -((xb * dz + k) / dx);
    }
    let (ex, ez) = (c[0] + x1, c[2] + z1);
    if (ex - from[0]) * (to[0] - from[0]) < 0.0 || (ez - from[2]) * (to[2] - from[2]) < 0.0 {
        Some([c[0] + x2, 0.0, c[2] + z2, 1.0])
    } else {
        Some([ex, 0.0, ez, 1.0])
    }
}

/// An angle turned half round, wrapped into ±π.
fn half_turned(a: f32) -> f32 {
    let v = a + std::f32::consts::PI;
    if v <= std::f32::consts::PI {
        if v < -std::f32::consts::PI { v + std::f32::consts::TAU } else { v }
    } else {
        v - std::f32::consts::TAU
    }
}

impl Effect {
    /// 0260's set-up (10003d40): part record 1 (scale 1000_5294) after 0x12 frames, 10 below the attacker
    /// turned its facing's way and 12 on toward the first target (its place at the height of its option point
    /// 6), the sound sequence (1000_6104) on it; five shots (1000_5290 their parts' scale, record 2) leaving
    /// 0x14 frames on plus 1000_6620's count from there, each shaken by the same random offset (±1, ±2.2, −2,
    /// turned from the target's way back) at both ends; the attacker's motion sequence (1000_60f4); the sprite
    /// parameters' task (kind 1, 10003bc0) and the end task (kind 2, 10003bf0).
    fn trail_shots_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
        od.ended = false;
        let tg = t.frame.targets.clone();
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(tg.attacker_handle);
        let facing = api.chr_facing(tg.attacker_handle);
        let target = tg.handle(0);
        let to = api.chr_position(target);
        let point = api.chr_point(target, 6);
        let to = [to[0], point[1], to[2], 1.0];
        let big = self.space.f32(0x1000_5294);
        let small = self.space.f32(0x1000_5290);
        let speed = self.space.f32(0x1000_52ac);
        let mut first = self.start_sdk_part(h, 1, big, 0, None);
        first.delay = 0x12;
        first.turn[1] = facing_turn(facing);
        let mut place = [at[0], at[1] - 10.0, at[2], 1.0];
        t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events: 0x1000_6104, ..SoundSeq::default() });
        first.sounds = Some(t.frame.sounds.len() - 1);
        let aim = facing_turn(f64::from(to[2] - place[2]).atan2(f64::from(to[0] - place[0])) as f32);
        let ahead = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), aim), [0.0, 0.0, -12.0, 1.0]);
        for c in 0..3 {
            place[c] += ahead[c];
        }
        first.offset = place;
        t.frame.parts.push(first);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        let back = facing_turn(f64::from(place[2] - to[2]).atan2(f64::from(place[0] - to[0])) as f32);
        let turn = rot_y(&IDENTITY, back);
        let shape = self.space.u32(self.space.u32(self.group + 0x18));
        for k in 0..5u32 {
            let delay = self.space.u32(0x1000_6620 + k * 4).wrapping_add(0x14) as i32;
            let mut p = self.start_sdk_part(h, 2, small, 0, None);
            p.delay = delay;
            let mut dummy = super::Part::default();
            let (x, y) =
                self.run_part(h, false, &mut dummy, |r, _| (r.vu_sym(1.0) as f32, r.vu_sym(2.2) as f32));
            let off = apply4(&turn, [x, y, -2.0, 1.0]);
            let from = [place[0] + off[0], place[1] + off[1], place[2] + off[2], 1.0];
            let dest = [to[0] + off[0], to[1] + off[1], to[2] + off[2], 1.0];
            // 10001ce0: the step `speed` along the way to the target (pitch atan2(dy, √(dx² + dz²)), yaw the
            // facing turn of atan2(dz, dx); X then Y of (0, 0, −speed)), the part turned the same.
            let (dx, dy, dz) = (dest[0] - from[0], dest[1] - from[1], dest[2] - from[2]);
            let level = f64::from(dz * dz + dx * dx).sqrt();
            let pitch = f64::from(dy).atan2(level) as f32;
            let yaw = facing_turn(f64::from(dz).atan2(f64::from(dx)) as f32);
            let way = rot_y(&rot_x(&IDENTITY, pitch), yaw);
            let step = apply4(&way, [0.0, 0.0, -speed, 0.0]);
            p.offset = from;
            p.turn[0] = pitch;
            p.turn[1] = yaw;
            t.frame.parts.push(p);
            let part = t.frame.parts.len() - 1;
            t.frame.list_part(part);
            od.shots.push(Shot {
                part,
                target: dest,
                step,
                speed,
                wait: delay,
                index: k,
                flags: 1,
                width: f32::from_bits(0x3cf5_c28f),
                there: false,
                trail: Trail {
                    shape,
                    animating: true,
                    frame: -1,
                    frame_time: 0x200,
                    places: vec![from; 32],
                    known: 32,
                    colour_from: [0x20, 0x40, 0xc0, 0x80],
                    colour_to: [0; 4],
                    width_from: 1.0,
                    width_to: 1.0,
                    spacing: 0.5,
                    head: 0,
                    count: 0x40,
                },
            });
            t.frame.tasks.add(0, Job::Shot(od.shots.len() - 1));
        }
        let slot = tg.attacker;
        od.motions = MotionSeq {
            list: 0x1000_60f4,
            target: -1,
            slot,
            handle: tg.attacker_handle,
            at: -1,
            done: false,
            wait: 1,
            mode: 0,
            ..MotionSeq::default()
        };
        od.sprites = Some(super::timeline::SpritePool::with_size(0));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(2, Job::MotionEnd);
    }

    /// A shot's task (10001f20): its wait; then (moving from the second frame) one step on, or, once within a
    /// step of where it goes, there: the part where it lands (10003c30), its own part stopped, and from then the
    /// trail shrinking at the place (10002140: the count halved each frame, ended under 1); the trail drawn
    /// each frame.
    pub(super) fn shot_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let end = self.shot_frame(t, &mut od, h, n);
        t.overdrive = Some(od);
        end
    }

    fn shot_frame(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, n: usize) -> TaskEnd {
        let s = &mut od.shots[n];
        if s.there {
            if s.trail.count < 1 {
                s.flags |= 0x8000;
                return TaskEnd::Free;
            }
            s.trail.count = (s.trail.count as f32 * 0.5) as i32;
            let at = s.target;
            self.draw_trail(od, n, at, h);
            return TaskEnd::Keep;
        }
        if s.wait > 0 {
            s.wait -= 1;
            return TaskEnd::Keep;
        }
        let pos = t.frame.parts[s.part].offset;
        let next = if s.wait == 0 { pos } else { std::array::from_fn(|c| pos[c] + s.step[c]) };
        let (dx, dy, dz) = (next[0] - s.target[0], next[1] - s.target[1], next[2] - s.target[2]);
        let dist = f64::from(dy * dy + dx * dx + dz * dz).sqrt() as f32;
        if dist <= s.speed {
            let target = s.target;
            let (part, flags) = (s.part, s.flags);
            t.frame.parts[part].offset = [target[0], target[1], target[2], 1.0];
            self.shot_lands(t, od, h, n);
            if flags & 2 == 0 {
                let mut frame = std::mem::take(&mut t.frame);
                self.free_sdk_part(&mut frame, h, part);
                t.frame = frame;
            }
            let s = &mut od.shots[n];
            if flags & 1 == 0 {
                s.flags |= 0x8000;
                return TaskEnd::Free;
            }
            s.there = true;
        } else if s.wait == 0 {
            s.wait = -1;
        } else {
            let o = &mut t.frame.parts[s.part].offset;
            for (v, d) in o.iter_mut().zip(s.step) {
                *v += d;
            }
        }
        if od.shots[n].flags & 1 != 0 {
            let at = t.frame.parts[od.shots[n].part].offset;
            self.draw_trail(od, n, at, h);
        }
        TaskEnd::Keep
    }

    /// Where a shot lands (10003c30): part record 0 (scale 1000_5294) at the place, turned half round from the
    /// shot's way; the first shot's with every target's hits on its first frame (10002c00) and the sound
    /// sequence (1000_60dc).
    fn shot_lands(&mut self, t: &mut Toolkit, od: &OverdriveState, h: &mut Host, n: usize) {
        let s = &od.shots[n];
        let first = s.index == 0;
        let mut p =
            self.start_sdk_part(h, 0, self.space.f32(0x1000_5294), 0, first.then_some(Callback::AllHits));
        p.offset = s.target;
        p.turn[1] = half_turned(t.frame.parts[s.part].turn[1]);
        if first {
            t.frame.sounds.push(SoundSeq {
                file: self.layout.oef2,
                events: 0x1000_60dc,
                ..SoundSeq::default()
            });
            p.sounds = Some(t.frame.sounds.len() - 1);
        }
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
    }

    /// The group's `n`th shape (its list's entry).
    pub(super) fn group_shape(&self, n: u32) -> u32 {
        self.space.u32(self.space.u32(self.group + 0x18) + 4 * n)
    }

    /// A shot's trail drawn ([`Effect::draw_trail_back`]), each 0x40 entries.
    fn draw_trail(&mut self, od: &mut OverdriveState, n: usize, at: [f32; 4], h: &Host) {
        let param_flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let s = &mut od.shots[n];
        self.draw_trail_back(&mut s.trail, s.width, n as u32 * 0x40, param_flags, at, h);
    }

    /// A trail drawn (10001080 in 0260, 100024f0 in 0009) with `at` its newest place: the shape's frame stepped; then
    /// from the newest place back, up to all its places (32; 128 in 0168), a sprite every `spacing` along the way, `count` in all (a place
    /// as far as the one before it starts no sprite), each coloured from the head's colour to the tail's, sized `width`
    /// times its own (from the head's to the tail's) and drawn at its point through the camera view when its alpha is
    /// not 0. Its render entries are numbered from `first`.
    pub(super) fn draw_trail_back(
        &mut self,
        tr: &mut Trail,
        width: f32,
        first: u32,
        param_flags: u32,
        at: [f32; 4],
        h: &Host,
    ) {
        use crate::chr::elements::{IDENTITY, apply4};
        let record = super::timeline::shape_frame_step(
            &self.space,
            tr.shape,
            &mut tr.animating,
            &mut tr.frame,
            &mut tr.frame_time,
        );
        let ring = tr.places.len();
        tr.head = (tr.head + 1) % ring;
        tr.places[tr.head] = at;
        tr.known = (tr.known + 1).min(ring);
        let count = tr.count;
        let mut idx = tr.head;
        let mut budget = ring;
        let (mut length, mut along) = (0.0f32, 0.0f32);
        let mut base = [0.0f32; 4];
        let mut delta = [0.0f32; 3];
        let mut draws = Vec::new();
        let mut i = 0;
        while i < count {
            let draw = if along < length {
                true
            } else {
                let prev = if idx == 0 { ring - 1 } else { idx - 1 };
                along -= length;
                if ring - budget + 1 >= tr.known {
                    break;
                }
                base = tr.places[idx];
                let q = tr.places[prev];
                delta = [q[0] - base[0], q[1] - base[1], q[2] - base[2]];
                length =
                    f64::from(delta[1] * delta[1] + delta[0] * delta[0] + delta[2] * delta[2]).sqrt() as f32;
                idx = prev;
                budget -= 1;
                if budget < 1 {
                    break;
                }
                length != 0.0
            };
            if draw {
                let colour: [u8; 4] = std::array::from_fn(|c| {
                    ((u32::from(tr.colour_from[c]) as i32 * (count - i)
                        + u32::from(tr.colour_to[c]) as i32 * i)
                        / count) as u8
                });
                let p = if along < length {
                    let f = along / length;
                    along += tr.spacing;
                    [f * delta[0] + base[0], f * delta[1] + base[1], f * delta[2] + base[2]]
                } else {
                    [base[0], base[1], base[2]]
                };
                let k = (i + 1) as f32 / count as f32;
                let size = ((1.0 - k) * tr.width_from + tr.width_to * k) * width;
                if colour[3] != 0 {
                    let mut matrix = IDENTITY;
                    matrix[0] = size;
                    matrix[5] = size;
                    matrix[10] = size;
                    matrix[12..16].copy_from_slice(&apply4(&h.view, [p[0], p[1], p[2], 1.0]));
                    let sprites = tr.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
                    let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
                    draws.push(super::RenderCall::Sprite(Box::new(super::SpriteDraw {
                        index: first + i as u32,
                        shape: tr.shape,
                        frame: tr.frame as u16,
                        param_flags,
                        colour,
                        matrix,
                        work_matrix: None,
                        create: super::programs::blend_state(blend),
                    })));
                }
            }
            i += 1;
        }
        self.render.extend(draws);
    }

    /// The trails' sprites given back (100021f0: each trail's count 0x40 and its 0x40 entries).
    fn release_trails(&mut self, t: &mut Toolkit) {
        let Some(od) = t.overdrive.as_mut() else { return };
        for (n, s) in od.shots.iter_mut().enumerate() {
            s.trail.count = 0x40;
            for i in 0..0x40u32 {
                self.render.push(super::RenderCall::SpriteRelease {
                    index: n as u32 * 0x40 + i,
                    shape: s.trail.shape,
                });
            }
        }
    }
}

/// op_get_chr_status_stone (7fcc80) of an event actor's body: its ET status entry's stone bit.
fn hue_body_stone(h: &Host, handle: u32) -> bool {
    h.et.as_deref().is_some_and(|m| m.status_stone(handle) != 0)
}

/// 8079f0 / 807870's weapon branch: the body's status entry's body index (7fe970, +0xe); index 6 with a weapon
/// (MsGetWeaponHandle(6, 0)) takes the same HSV.
fn hue_weapon(magic: u32, h: &Host, handle: u32) {
    let Some(m) = h.et.as_deref() else { return };
    let Ok(i) = usize::try_from(m.status.find(handle)) else {
        log::trace!("effect {magic}: 7fe970 of a body not in the status table reads before it");
        return;
    };
    if m.status.u16(i, 0xe) == 6 {
        log_once(
            magic,
            "GAP: effect 672: the HSV of body index 6's weapon (MsGetWeaponHandle) is not ported",
        );
    }
}

/// A gap reported once per effect file and message.
fn log_once(magic: u32, msg: &'static str) {
    static SEEN: std::sync::Mutex<Vec<(u32, &'static str)>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !seen.contains(&(magic, msg)) {
        seen.push((magic, msg));
        log::error!("{msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defeat Sin brings (0671): its file loads with every program, and its timeline shows and holds the picture.
    #[test]
    fn sins_victory_shows_and_holds_its_picture() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0671.dll").unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(671, &dll).expect("effect 0671 loads");
        assert!(e.missing.is_empty(), "programs missing: {:?}", e.missing);
        for (at, handler) in [(0x1000_633c, Handler::DefeatShow), (0x1000_6348, Handler::DefeatHold)] {
            assert!(Overdrive::SinsVictory.handler(e.space.u32(at)).is_some_and(|h| h == handler));
        }
        assert_eq!(e.space.f32(0x1000_51c0), DEFEAT_SCALE);
    }
}
