//! Event effects of particle parts on schedules switched by the event bits the scripts set: 505 (the blitzball
//! events, bltz…: two parts and a pool of sparks), 0490 (the S.S. Liki, slik0200: one part), 0375 and 0561 (Luca,
//! lchb0800: one part, restarted and tinted), 0292 and 0293 (Mushroom Rock Road, kino0200: one part each);
//! 0368, 0497, 0498, 0523 and 0617 (genk0900, bvyt0000, bvyt1300, bika0400, dome0600: parts, and 0497's and 0523's
//! lights);
//! bjyt0200's (370, 371, 376) are in [`super::event_effects_bjyt`].
//! Each file
//! differs only in its parts' placing, its schedules' entry tables, the bit that ends them and whether its run
//! and draw wait for a ticking frame ([`BitPartsLayout`]).
//!
//! 505:
//!
//! - Set-up (the overlay's first entry): the file's OEF2 and its particle group bound to its program table, the
//!   particle instance over the first half megabyte of a 16 MB work buffer (the second pool after it), two
//!   schedules, the body of actor 0x14 (looked up once) and the spark shape (the OEF2's kind 4, entry 0).
//! - Run (after the scripts): the ready sequence every simple driver shares (once the effect system is free,
//!   the ready call; ready when it is answered).
//! - Draw (the draw phase), on ticking frames once ready: while event bit 0 is set, schedule A steps (the first
//!   part); while bit 1 is set, schedule B steps (the second part, then the sparks). Bit 2 ends both schedules
//!   (each part freed), switches to the file's second OEF2 (its textures: the renderer's) and reports the effect
//!   done.
//!
//! A schedule (10002e40 in 505, 10001cb0 in 0490; 0x110 bytes: +0 the frame, +4 the entry count, +8 the live
//! count, +0xc + 8·i entry i live, +0x10c the entry table) keeps a frame count and its entries (start frame,
//! length, start / update / end functions, an argument; 6 words each, in the file): from its start frame an
//! entry updates every step (started on that frame); an entry of length −1 ends when its update returns 0, the
//! others on their last frame (its end function then runs); the frame moves on on ticking frames. 505's
//! updates always return 1, so its entries run until bit 2.
//!
//! 0490: its part (record 0) at (77.0, 1.88, 289.7) turned −0x4e00 about Y, scaled 0.121, from frame 0x28 of
//! the schedule bit 0 steps, until it ends (its update returns 0 then) or bit 1 ends it and the effect.
//!
//! The parts (10001180 / 10001380 start, 10001210 / 10001410 update): placed at a fixed point under the
//! stadium's middle and scaled small, through the engine's part matrix (pppSetMatrix): world = the camera view,
//! frame = the part's matrix, camera = view = world · frame; then the part's step with the effect's own flag.
//! A finished part is not started again (the update ignores what the step returns).
//!
//! The sparks (10001580 start, 10001600 update): each frame six sparks start near element 0 of actor 0x14's
//! body (each axis within ±1.7, a random turn, a random size under 0.00625) and live 20 frames, fading out,
//! falling under gravity (0.1 a frame); every live spark is drawn as the spark shape's frames (one 0x200 step
//! of the frame's time each draw; the frames loop) through the engine's shape entries. Trace:
//! re/spec/blitzball.md.

use super::driver::{Effect, FieldAsk, Host, Signals};
use super::event_effects_bjyt as bjyt;
use super::event_parts as event;
use super::{Part, RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, mul, rot_z};

/// The sparks the pool holds (10002af0).
const SPARKS: usize = 100;
/// The OEF2 table kind and entry of the spark shape (0xb3c(file, 4, 0)).
const SPARK_SHAPE_KIND: u32 = 4;
/// The actor whose body the sparks start at (0x410(0x14) at the set-up).
const SPARK_ACTOR: i32 = 0x14;
/// A spark's life and its fade (flag 2: alpha = life left / life).
const SPARK_LIFE: i32 = 0x14;
const SPARK_FADES: u32 = 2;
/// How far from the element a spark starts (each axis), its largest size factors, the gravity.
const SPARK_SPREAD: f32 = 1.7;
const SPARK_SIZE: [f32; 2] = [0.0625, 0.1];
const GRAVITY: f32 = 0.1;
/// The draw parameters' flags word (the parameter block cleared, its byte +2 0x80).
const PARAM_FLAGS: u32 = 0x0080_0000;
/// What a schedule entry runs: a part (its index in the layout's parts) or the file's sprite pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Part(usize),
    Pool,
    /// 0536's actor shows, a step a frame (100011a0).
    Shows,
    /// One of bjyt0200's effects' own (370, 371, 376).
    Bjyt(bjyt::Own),
    /// One of the later events' own ([`super::event_parts`]).
    Event(event::Own),
}

/// What a part's update returns, which ends an entry of length −1 when it is 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Update {
    /// 1 always (505's).
    Always,
    /// Whether the part goes on (0490's 10001070, 0375's 10001870).
    UntilDone,
    /// Whether the part goes on, placed each update at an element of an actor's body (0255's 10001230, 0527's 10001070).
    UntilDoneAtElement { actor: i32, element: i32 },
    /// Whether the part goes on; it is at another place once bit 2 is set (0255's 100010a0).
    UntilDoneMoved,
    /// Whether the part goes on; the effects' depth is cleared before it (0536's 100012a0).
    UntilDoneOverAll,
    /// Whether the part goes on; its start places it at a random element of an actor's body and sizes it at random
    /// (0536's 10001000).
    UntilDoneSomewhereOn(i32),
    /// As [`Update::Restart`]; its start sizes it at random and takes its place from the file's table (0537's 100010c0).
    RestartRandomScale,
    /// Whether the part goes on, placed each update at its element of the body of [`FLAMES_ON`], drawn through the
    /// screen matrix (0523's 10001150).
    OnElement,
    /// As [`Update::Restart`], drawn through the screen matrix, its light set first on every update (0523's 10001380).
    Burning,
    /// Whether the part goes on; its draw matrix goes through the screen matrix (0368's 10001070).
    UntilDoneThroughScreen,
    /// Whether the part goes on and the event bit is clear (0375's 100010a0).
    UntilDoneOrBit(u32),
    /// 1, the part started again from its record once it is done (0375's 100019a0).
    Restart,
    /// As [`Update::Restart`], the part's colour (+0x70, four u16) set first on every update (0561's 100010a0:
    /// the file's floats 100111c8.. as shorts).
    RestartTinted([u16; 4]),
    /// Whether the part goes on, placed each update on the body of the file's actor `n` (0488's 10001410: the
    /// body's root matrix, opus_chara_root_m_get, times 100 down the diagonal, times the part's matrix; the
    /// draw matrix through the screen matrix: view = screen · camera, 10001350).
    OnBodyRoot(usize),
    /// Whether the part goes on; its start places it at option point 0 of the body of actor `n` (0372's
    /// 10001000: Ch_OptposGet through 0x668, its height less 0.1).
    UntilDoneAtActorPoint(i32),
    /// 0487's drifting part (100012b0): each update its place moves along the file's direction (1003cd28,
    /// made unit by its start 10001170) by a step growing by 0.4 a frame (1003d57c, from 5), at height −3, its
    /// scale a growing size (1003d578, from 0.7, + 0.052 a frame) · 0.03125; then as [`Update::Restart`]. Its
    /// state lives in the file's own globals.
    Drifting,
    /// Whether the part goes on; its start sizes it at random (0496's 100013c0: (unit − 0.5) · 2 · 0.0625 +
    /// 0.1875, from the master generator).
    UntilDoneRandomScale,
    /// One of bjyt0200's effects' own (370, 376).
    Bjyt(bjyt::PartKind),
    /// One of the later events' effects' own ([`super::event_parts`]).
    Event(event::Kind),
}

/// A part's placing: the entry that starts it (its start function and argument, the part's block: 0 when the
/// start takes none), the record of the group's first list, the place block its start writes (place, angles as
/// integers, scale), the point its update puts it at again (505's) and what its update returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartDef {
    pub start: u32,
    pub block: u32,
    pub record: u32,
    pub place: [f32; 4],
    pub angles: [u32; 4],
    pub scale: [f32; 4],
    pub at: Option<[f32; 3]>,
    pub update: Update,
}

/// The sprite pool's kind: 505's sparks (six a frame at element 0 of actor 0x14, falling, fading by their life)
/// or 0375's motes (around element 1 of actor 0; see [`Effect::motes_update`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolKind {
    Sparks,
    Motes,
    Embers,
    /// No sprites: 0497's point lights on a body.
    Lights,
}

/// One file's layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BitPartsLayout {
    /// Whether the run and the draw wait for a ticking frame (0x3f4).
    pub run_ticking_gate: bool,
    pub draw_ticking_gate: bool,
    /// Each schedule's entry table and entry count (schedule `i` steps while event bit `i` is set).
    pub schedules: &'static [(u32, u32)],
    /// The bit that ends every schedule and the effect (with `done_when_empty` the one that steps them).
    pub end_bit: u32,
    /// The effect is done once schedule 0 has no live entry left (0372's draw 10001490: no end bit).
    pub done_when_empty: bool,
    /// Every part entry starts, steps and frees the one part record (0487's 1003d0d0).
    pub one_part: bool,
    /// Every schedule steps while bit 0 is set (0496's draw 10001800), not schedule `i` under bit `i`.
    pub all_on_bit_0: bool,
    pub parts: &'static [PartDef],
    /// The sprite pool: the entry start that sets it up, its kind and its size.
    pub pool: Option<(u32, PoolKind, usize)>,
    /// The OEF2 whose textures the end switches to (505's second file).
    pub end_oef2: bool,
}

const LAYOUT_505: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: true,
    schedules: &[(0x1004_6590, 1), (0x1004_6560, 2)],
    end_bit: 2,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x1000_1180,
            block: 0,
            record: 0,
            place: [0.0, 0.0, 0.0, 1.0],
            angles: [0, 0, 0, 1],
            scale: [0.018_75, 0.018_75, 0.018_75, 1.0],
            at: Some([0.0, -503.5, 0.0]),
            update: Update::Always,
        },
        PartDef {
            start: 0x1000_1380,
            block: 0,
            record: 1,
            place: [0.0, 0.0, 0.0, 1.0],
            angles: [0, 0, 0, 1],
            scale: [0.031_25, 0.0375, 0.031_25, 1.0],
            at: Some([0.0, -505.0, 0.0]),
            update: Update::Always,
        },
    ],
    pool: Some((0x1000_1580, PoolKind::Sparks, SPARKS)),
    end_oef2: true,
};

const LAYOUT_490: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: false,
    draw_ticking_gate: false,
    schedules: &[(0x1003_8b70, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x1000_1000,
        block: 0,
        record: 0,
        place: [f32::from_bits(0x4299_f9f4), f32::from_bits(0x3ff0_8fe2), f32::from_bits(0x4390_d46d), 1.0],
        angles: [0, 0xffff_b200, 0, 1],
        scale: [f32::from_bits(0x3df7_cfe6), f32::from_bits(0x3df7_cfe6), f32::from_bits(0x3df7_cfe6), 1.0],
        at: None,
        update: Update::UntilDone,
    }],
    pool: None,
    end_oef2: false,
};

/// 0292 (Mushroom Rock Road, kino0200, story 845): one schedule under bit 0 (10026220: from frame
/// 200 one part, record 0 at (840.8, −330.5, 2760.0), scale 0.262, started again whenever it ends, 10001110),
/// the end on bit 1 (btl_on_event_done); the run waits for a ticking frame, the draw does not. Its part start
/// (10001000) also writes the place of the map object the effect's parameter 0 names (0x654 → 908df0, its
/// matrix's last row, y + 20) to its particle environment's +0x30, which the port's environment does not keep:
/// of the engine's 245 loads of the environment cell (c3a4cc), none reads +0x30 in the 25 instructions after; a
/// reader through another path is not ruled out (to-do).
const LAYOUT_292: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1002_6220, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x1000_1000,
        block: 0,
        record: 0,
        place: [f32::from_bits(0x4452_33a6), f32::from_bits(0xc3a5_4168), f32::from_bits(0x452c_806f), 1.0],
        angles: [0, 0, 0, 1],
        scale: [f32::from_bits(0x3e86_24bc), f32::from_bits(0x3e86_24bc), f32::from_bits(0x3e86_24bc), 1.0],
        at: None,
        update: Update::Restart,
    }],
    pool: None,
    end_oef2: false,
};

/// 0293 (Mushroom Rock Road, kino0200, after 0292): one schedule under bit 0 (1003d3d0: from frame 5 one part, record 0
/// at (393.8, −300.0, 3130.0), scale 0.265, until it ends, 10001070), the end on bit 1; the run waits for a
/// ticking frame, the draw does not.
const LAYOUT_293: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1003_d3d0, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x1000_1000,
        block: 0,
        record: 0,
        place: [f32::from_bits(0x43c4_e74c), f32::from_bits(0xc396_0000), f32::from_bits(0x4543_a06f), 1.0],
        angles: [0, 0, 0, 1],
        scale: [f32::from_bits(0x3e87_adf3), f32::from_bits(0x3e87_adf3), f32::from_bits(0x3e87_adf3), 1.0],
        at: None,
        update: Update::UntilDone,
    }],
    pool: None,
    end_oef2: false,
};

/// 0375 (Baaj Temple, bjyt0300): four schedules (bits 0–3), the end on bit 4; its parts (re/tools/
/// bit_parts_defs.py over its decompile; 10001c80 and 10001bc0 place by their block's index) and its motes.
const LAYOUT_375: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1006_1ec0, 3), (0x1006_1828, 2), (0x1006_1750, 9), (0x1006_1e90, 2)],
    end_bit: 4,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x10001f10,
            block: 0x10062820,
            record: 8,
            place: [
                f32::from_bits(0xc0e00000),
                f32::from_bits(0xc1280000),
                f32::from_bits(0xc1f80000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x7e00, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d906035),
                f32::from_bits(0x3d906035),
                f32::from_bits(0x3d906035),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDoneOrBit(1),
        },
        PartDef {
            start: 0x10001000,
            block: 0x100629a0,
            record: 9,
            place: [
                f32::from_bits(0x41300000),
                f32::from_bits(0xc1780000),
                f32::from_bits(0x3f800000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x7c00, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3dad0bb7),
                f32::from_bits(0x3dad0bb7),
                f32::from_bits(0x3dad0bb7),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDoneOrBit(1),
        },
        PartDef {
            start: 0x10001e70,
            block: 0x10062590,
            record: 5,
            place: [
                f32::from_bits(0x41600000),
                f32::from_bits(0xc1840000),
                f32::from_bits(0x428e0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d494462),
                f32::from_bits(0x3d494462),
                f32::from_bits(0x3d494462),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001dd0,
            block: 0x10062920,
            record: 7,
            place: [
                f32::from_bits(0x41700000),
                f32::from_bits(0xc1780000),
                f32::from_bits(0x429a0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffff2000, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d020ab7),
                f32::from_bits(0x3d020ab7),
                f32::from_bits(0x3d020ab7),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001c80,
            block: 0x10062310,
            record: 1,
            place: [
                f32::from_bits(0x41200000),
                f32::from_bits(0xc16ffff7),
                f32::from_bits(0x42920000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001c80,
            block: 0x10062390,
            record: 1,
            place: [
                f32::from_bits(0x40800000),
                f32::from_bits(0xc16ffff7),
                f32::from_bits(0x42580000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3ce14163),
                f32::from_bits(0x3ce14163),
                f32::from_bits(0x3ce14163),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001c80,
            block: 0x10062410,
            record: 1,
            place: [
                f32::from_bits(0xc07999a2),
                f32::from_bits(0xc1719985),
                f32::from_bits(0x4119994f),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffffb000, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d0d4cba),
                f32::from_bits(0x3d0d4cba),
                f32::from_bits(0x3d0d4cba),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001c80,
            block: 0x10062490,
            record: 1,
            place: [
                f32::from_bits(0x41319994),
                f32::from_bits(0xc1719985),
                f32::from_bits(0x41a26620),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001c80,
            block: 0x10062510,
            record: 1,
            place: [
                f32::from_bits(0x41319994),
                f32::from_bits(0xc1719985),
                f32::from_bits(0x41a26620),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3d199674),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001b20,
            block: 0x100628a0,
            record: 6,
            place: [
                f32::from_bits(0x40c00000),
                f32::from_bits(0xc1bc0000),
                f32::from_bits(0x41b80000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffff0800, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3e4310dc),
                f32::from_bits(0x3e4310dc),
                f32::from_bits(0x3e4310dc),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001a80,
            block: 0x10062610,
            record: 3,
            place: [
                f32::from_bits(0x41000000),
                f32::from_bits(0xc20a0000),
                f32::from_bits(0x41d00000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffff0800, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3de249a1),
                f32::from_bits(0x3de249a1),
                f32::from_bits(0x3de249a1),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001bc0,
            block: 0x10062690,
            record: 0,
            place: [
                f32::from_bits(0x41400000),
                f32::from_bits(0xc1380000),
                f32::from_bits(0x42080000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001bc0,
            block: 0x10062710,
            record: 0,
            place: [
                f32::from_bits(0xc1100000),
                f32::from_bits(0xc1480000),
                f32::from_bits(0xc1d00000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0x0, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3d8c4828),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001900,
            block: 0x10062290,
            record: 10,
            place: [
                f32::from_bits(0xbf800000),
                f32::from_bits(0xc2220000),
                f32::from_bits(0x41900000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffff2000, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3dbd6e8b),
                f32::from_bits(0x3dbd6e8b),
                f32::from_bits(0x3dbd6e8b),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::Restart,
        },
        PartDef {
            start: 0x100017d0,
            block: 0x100627a0,
            record: 4,
            place: [
                f32::from_bits(0xc0a00000),
                f32::from_bits(0xc1780000),
                f32::from_bits(0x41c80000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0x0, 0xffff2000, 0x0, 0x1],
            scale: [
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3c7de721),
                f32::from_bits(0x3f800000),
            ],
            at: None,
            update: Update::UntilDone,
        },
    ],
    pool: Some((0x1000_1670, PoolKind::Motes, MOTES)),
    end_oef2: false,
};

/// 0561 (Luca, lchb0800, after the blitzball match): one schedule (bit 0) of one entry (from frame 0, until its
/// update says done: never, 100010a0 restarts its part and returns 1), the end on bit 1. The run waits for a
/// ticking frame (100013a0), the draw (10001440) does not. Its part (10001000, block 10011970: record 0, placed by
/// its block) is tinted each update by the file's colour (100111c8: 2192, 3328, 4024, 3424 as shorts).
const LAYOUT_561: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1001_1170, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x1000_1000,
        block: 0x1001_1970,
        record: 0,
        place: [
            f32::from_bits(0xc4c3_2000),
            f32::from_bits(0xc583_9199),
            f32::from_bits(0xc32b_0000),
            f32::from_bits(0x3f80_0000),
        ],
        angles: [0, 0, 0, 1],
        scale: [
            f32::from_bits(0x409e_6169),
            f32::from_bits(0x409e_6169),
            f32::from_bits(0x409e_6169),
            f32::from_bits(0x3f80_0000),
        ],
        at: None,
        update: Update::RestartTinted([0x890, 0xd00, 0xfb8, 0xd60]),
    }],
    pool: None,
    end_oef2: false,
};

/// 0368 (genk0900): one part from frame 0 until it is done (bit 0), its draw matrix through the screen matrix
/// (10001070); the end on bit 1.
const LAYOUT_368: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1002e1e0, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x10001000,
        block: 0x0,
        record: 0,
        place: [f32::from_bits(0x41500000), f32::from_bits(0x428c0000), f32::from_bits(0xc2640000), 1.0],
        angles: [0x0, 0xffffea00, 0x0, 1],
        scale: [f32::from_bits(0x3e8f9d4e), f32::from_bits(0x3e8f9d4e), f32::from_bits(0x3e8f9d4e), 1.0],
        at: None,
        update: Update::UntilDoneThroughScreen,
    }],
    pool: None,
    end_oef2: false,
};

/// 0497 (bvyt0000): three white point lights on actor 7's body for 30 frames from frame 0xb9 (10001000, 100010d0,
/// 10001150), and a part from the frame after until it is done; the end on bit 1.
const LAYOUT_497: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x10016f80, 2)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x10001190,
        block: 0x100176b0,
        record: 0,
        place: [f32::from_bits(0xc1500000), f32::from_bits(0xc2a20000), f32::from_bits(0x42440000), 1.0],
        angles: [0x0, 0x2000, 0x0, 1],
        scale: [f32::from_bits(0x3e33cf70), f32::from_bits(0x3e33cf70), f32::from_bits(0x3e33cf70), 1.0],
        at: None,
        update: Update::UntilDone,
    }],
    pool: Some((0x1000_1000, PoolKind::Lights, 0)),
    end_oef2: false,
};

/// 0498 (bvyt1300): two parts from frame 0x3c until they are done; the end on bit 1.
const LAYOUT_498: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x10031410, 2)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x10001160,
            block: 0x10031df0,
            record: 0,
            place: [f32::from_bits(0x3fe66656), f32::from_bits(0xc0f99970), f32::from_bits(0xc1c0cbb3), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3dbb634e), f32::from_bits(0x3dbb634e), f32::from_bits(0x3dbb634e), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10031e80,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0xc0fffffe), f32::from_bits(0xc1d199c4), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3c391b3f), f32::from_bits(0x3c391b3f), f32::from_bits(0x3c391b3f), 1.0],
            at: None,
            update: Update::UntilDone,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0617 (dome0600): the same part three times over, from the frames 0, 0x61 and 0xc3, each restarted when it is done
/// (100010a0); the end on bit 1.
const LAYOUT_617: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x10033940, 3)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x10001000,
            block: 0x10034300,
            record: 0,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x358637bd), f32::from_bits(0x411ccc34), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), 1.0],
            at: None,
            update: Update::Restart,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10034270,
            record: 0,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x358637bd), f32::from_bits(0x411ccc34), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), 1.0],
            at: None,
            update: Update::Restart,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10034380,
            record: 0,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x358637bd), f32::from_bits(0x411ccc34), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), f32::from_bits(0x3dc1bc99), 1.0],
            at: None,
            update: Update::Restart,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0255 (sins0600): a part on element 0x20 of actor 0x17's body from frame 0x23, and one from 0x122 that moves over once
/// bit 2 is set; the end on bit 1.
const LAYOUT_255: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1005f800, 2)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x10001190,
            block: 0x100602c0,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x1554, 0x0, 1],
            scale: [f32::from_bits(0x3c5b8bac), f32::from_bits(0x3c5b8bac), f32::from_bits(0x3c5b8bac), 1.0],
            at: None,
            update: Update::UntilDoneAtElement { actor: 0x17, element: 0x20 },
        },
        PartDef {
            start: 0x10001000,
            block: 0x10060340,
            record: 0,
            place: [f32::from_bits(0xc0000000), f32::from_bits(0xbf800000), f32::from_bits(0xc2860000), 1.0],
            angles: [0x0, 0x71c, 0x0, 1],
            scale: [f32::from_bits(0x3dd914f5), f32::from_bits(0x3dd914f5), f32::from_bits(0x3dd914f5), 1.0],
            at: None,
            update: Update::UntilDoneMoved,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0527 (mcfr0100): a part on element 0x2b of actor 0's body from frame 0x3e until it is done; the end on bit 1.
const LAYOUT_527: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: true,
    schedules: &[(0x1003f328, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x10001000,
        block: 0x0,
        record: 0,
        place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
        angles: [0x0, 0x0, 0x0, 1],
        scale: [f32::from_bits(0x3e0f5c29), f32::from_bits(0x3e0f5c29), f32::from_bits(0x3e0f5c29), 1.0],
        at: None,
        update: Update::UntilDoneAtElement { actor: 0, element: 0x2b },
    }],
    pool: None,
    end_oef2: false,
};

/// 0536 (azit0400): a part from the start, its draws over the scene's depth cleared; actor 0x14 shows over 0x78 frames from
/// 0x50; five parts of a random size at random elements of it from 0xc8 on, 24 frames apart; the end on bit 1.
const LAYOUT_536: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x10031ac0, 7)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x10001200,
            block: 0x10031f00,
            record: 0,
            place: [f32::from_bits(0xc2d2b601), f32::from_bits(0xc1c43d42), f32::from_bits(0x42b47f94), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x3e19999a), f32::from_bits(0x3e19999a), f32::from_bits(0x3e19999a), 1.0],
            at: None,
            update: Update::UntilDoneOverAll,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10031f80,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::UntilDoneSomewhereOn(0x14),
        },
        PartDef {
            start: 0x10001000,
            block: 0x10032000,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::UntilDoneSomewhereOn(0x14),
        },
        PartDef {
            start: 0x10001000,
            block: 0x10032080,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::UntilDoneSomewhereOn(0x14),
        },
        PartDef {
            start: 0x10001000,
            block: 0x10032100,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::UntilDoneSomewhereOn(0x14),
        },
        PartDef {
            start: 0x10001000,
            block: 0x10032180,
            record: 1,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::UntilDoneSomewhereOn(0x14),
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0537 (azit0400): a part twice, from the frames 0x41 and 0x78, each at its place of the file's table and started again
/// when it is done; the end on bit 1.
const LAYOUT_537: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: true,
    schedules: &[(0x100303b0, 2)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x100010c0,
            block: 0x100308a8,
            record: 0,
            place: [f32::from_bits(0x42940000), f32::from_bits(0xc0000000), f32::from_bits(0xc21c0000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::RestartRandomScale,
        },
        PartDef {
            start: 0x100010c0,
            block: 0x100308ac,
            record: 0,
            place: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            angles: [0x0, 0x0, 0x0, 1],
            scale: [f32::from_bits(0x00000000), f32::from_bits(0x00000000), f32::from_bits(0x00000000), 1.0],
            at: None,
            update: Update::RestartRandomScale,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0616 (dome0600): a part while bit 1 is set, the effect over with it.
const LAYOUT_616: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x100806b0, 1)],
    end_bit: 1,
    done_when_empty: true,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x10001000,
        block: 0x10080a90,
        record: 0,
        place: [f32::from_bits(0x00000000), f32::from_bits(0x358637bd), f32::from_bits(0x411ccc34), 1.0],
        angles: [0x0, 0x0, 0x0, 1],
        scale: [f32::from_bits(0x3c3923a3), f32::from_bits(0x3c3923a3), f32::from_bits(0x3c3923a3), 1.0],
        at: None,
        update: Update::UntilDone,
    }],
    pool: None,
    end_oef2: false,
};

/// 0658 (sins0300): a part until it is done; the end on bit 1.
const LAYOUT_658: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1003b310, 1)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[PartDef {
        start: 0x10001000,
        block: 0x1003bcc0,
        record: 0,
        place: [f32::from_bits(0x00000000), f32::from_bits(0xc0000000), f32::from_bits(0xc1f4ccc7), 1.0],
        angles: [0x0, 0x0, 0x0, 1],
        scale: [f32::from_bits(0x3e550ebb), f32::from_bits(0x3e550ebb), f32::from_bits(0x3e550ebb), 1.0],
        at: None,
        update: Update::UntilDone,
    }],
    pool: None,
    end_oef2: false,
};

/// 0523's flame `k` (10001000, 10001150): record 0 on the body of actor 0x14, at an element of the file's table.
const fn flame(k: u32) -> PartDef {
    PartDef {
        start: 0x1000_1000,
        block: FLAMES + k * 0x80,
        record: 0,
        place: [0.0, 0.0, 0.0, 1.0],
        angles: [0, 0, 0, 1],
        scale: [f32::from_bits(0x3c58_383b), f32::from_bits(0x3c58_383b), f32::from_bits(0x3c58_383b), 1.0],
        at: None,
        update: Update::OnElement,
    }
}

/// 0523 (bika0400: Home burns): from frame 0x14 a fire of a random size that lights actor 0x15, started again when it is
/// done, and from there on every fifth frame a flame on actor 0x14; the end on bit 1.
const LAYOUT_523: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1002_6320, 12)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x1000_1240,
            block: 0x1002_6e30,
            record: 1,
            place: [
                f32::from_bits(0x419f_32d4),
                f32::from_bits(0xc143_32df),
                f32::from_bits(0x4245_9968),
                1.0,
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::Burning,
        },
        flame(0),
        flame(1),
        flame(2),
        flame(3),
        flame(4),
        flame(5),
        flame(6),
        flame(7),
        flame(8),
        flame(9),
        flame(10),
    ],
    pool: None,
    end_oef2: false,
};

/// 0496 (ptkl1300): three schedules (10056040: 23 entries, 10056a38: 9, 10056990: 7), all stepped while bit 0
/// is set, the end on bit 1; neither the run (10001770) nor the draw (10001800) waits for a ticking frame. Every
/// entry a part until its step says done (100010e0), freed by 10001170. Its parts (re/tools/m0496_parts.py over
/// the file): 100013c0 record 4 at the place table 10056780 by its block's index, sized at random; 10001270
/// record 2; 10001310 record 3 at the table 10056910; 100011a0 records 5 / 6 at the table 10056730; 10001000
/// records 0 / 1 at the table 100568f0.
const LAYOUT_496: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: false,
    draw_ticking_gate: false,
    schedules: &[(0x1005_6040, 0x17), (0x1005_6a38, 9), (0x1005_6990, 7)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: true,
    parts: &[
        PartDef {
            start: 0x100013c0,
            block: 0x100576a0,
            record: 4,
            place: [
                f32::from_bits(0xc35e0000),
                f32::from_bits(0xc1d00000),
                f32::from_bits(0x43290000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057920,
            record: 4,
            place: [
                f32::from_bits(0xc34f0000),
                f32::from_bits(0xc1d80000),
                f32::from_bits(0x43340000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057ba0,
            record: 4,
            place: [
                f32::from_bits(0xc3430000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x430e0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057e20,
            record: 4,
            place: [
                f32::from_bits(0xc3550000),
                f32::from_bits(0xc1c00000),
                f32::from_bits(0x432c0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057720,
            record: 4,
            place: [
                f32::from_bits(0xc3430000),
                f32::from_bits(0xc1a00000),
                f32::from_bits(0x433e0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x100579a0,
            record: 4,
            place: [
                f32::from_bits(0xc3420000),
                f32::from_bits(0xc1d80000),
                f32::from_bits(0x43390000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057c20,
            record: 4,
            place: [
                f32::from_bits(0xc3300000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x43320000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057ea0,
            record: 4,
            place: [
                f32::from_bits(0xc3510000),
                f32::from_bits(0xc20c0000),
                f32::from_bits(0x431a0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x100577a0,
            record: 4,
            place: [
                f32::from_bits(0xc32e0000),
                f32::from_bits(0xc1880000),
                f32::from_bits(0x43210000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057a20,
            record: 4,
            place: [
                f32::from_bits(0xc3530000),
                f32::from_bits(0xc1600000),
                f32::from_bits(0x431a0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057ca0,
            record: 4,
            place: [
                f32::from_bits(0xc3320000),
                f32::from_bits(0xc1300000),
                f32::from_bits(0x433d0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057f20,
            record: 4,
            place: [
                f32::from_bits(0xc3390000),
                f32::from_bits(0xc20c0000),
                f32::from_bits(0x43080000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x100580a0,
            record: 4,
            place: [
                f32::from_bits(0xc34a0000),
                f32::from_bits(0xc1980000),
                f32::from_bits(0x432f0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057820,
            record: 4,
            place: [
                f32::from_bits(0xc3400000),
                f32::from_bits(0xc1400000),
                f32::from_bits(0x43110000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057d20,
            record: 4,
            place: [
                f32::from_bits(0xc3430000),
                f32::from_bits(0xc1300000),
                f32::from_bits(0x433d0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057fa0,
            record: 4,
            place: [
                f32::from_bits(0xc34f0000),
                f32::from_bits(0xc1e80000),
                f32::from_bits(0x43340000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10058120,
            record: 4,
            place: [
                f32::from_bits(0xc34d0000),
                f32::from_bits(0xc1800000),
                f32::from_bits(0x43180000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057aa0,
            record: 4,
            place: [
                f32::from_bits(0xc32b0000),
                f32::from_bits(0xc1600000),
                f32::from_bits(0x431b0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x100578a0,
            record: 4,
            place: [
                f32::from_bits(0xc3590000),
                f32::from_bits(0xc1880000),
                f32::from_bits(0x43270000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057b20,
            record: 4,
            place: [
                f32::from_bits(0xc3370000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x430e0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10057da0,
            record: 4,
            place: [
                f32::from_bits(0xc34c0000),
                f32::from_bits(0xc1a80000),
                f32::from_bits(0x43200000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x10058020,
            record: 4,
            place: [
                f32::from_bits(0xc3330000),
                f32::from_bits(0xc1e80000),
                f32::from_bits(0x432d0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x100013c0,
            block: 0x100581a0,
            record: 4,
            place: [
                f32::from_bits(0xc3530000),
                f32::from_bits(0xc1f80000),
                f32::from_bits(0x43280000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [0.0, 0.0, 0.0, 1.0],
            at: None,
            update: Update::UntilDoneRandomScale,
        },
        PartDef {
            start: 0x10001270,
            block: 0x10056f90,
            record: 2,
            place: [
                f32::from_bits(0xc3330000),
                f32::from_bits(0xc1200000),
                f32::from_bits(0x43180000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e8b296c), f32::from_bits(0x3e8b296c), f32::from_bits(0x3e8b296c), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057290,
            record: 3,
            place: [
                f32::from_bits(0xc343db10),
                f32::from_bits(0xc11508c4),
                f32::from_bits(0x4331f260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057310,
            record: 3,
            place: [
                f32::from_bits(0xc348db10),
                f32::from_bits(0xc1928462),
                f32::from_bits(0x4310f260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057390,
            record: 3,
            place: [
                f32::from_bits(0xc355db10),
                f32::from_bits(0xc1a28462),
                f32::from_bits(0x4327f260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057410,
            record: 3,
            place: [
                f32::from_bits(0xc33bdb10),
                f32::from_bits(0xc12508c4),
                f32::from_bits(0x433ef260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057490,
            record: 3,
            place: [
                f32::from_bits(0xc329db10),
                f32::from_bits(0xc16508c4),
                f32::from_bits(0x431df260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057510,
            record: 3,
            place: [
                f32::from_bits(0xc340db10),
                f32::from_bits(0xc12508c4),
                f32::from_bits(0x4308f260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057590,
            record: 3,
            place: [
                f32::from_bits(0xc34bdb10),
                f32::from_bits(0xc17508c4),
                f32::from_bits(0x431af260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001310,
            block: 0x10057610,
            record: 3,
            place: [
                f32::from_bits(0xc31cdb10),
                f32::from_bits(0xc1a28462),
                f32::from_bits(0x4309f260),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), f32::from_bits(0x3e1b2314), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x100011a0,
            block: 0x10057010,
            record: 5,
            place: [
                f32::from_bits(0xc3280000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x432a0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x100011a0,
            block: 0x10057090,
            record: 6,
            place: [
                f32::from_bits(0xc3260000),
                f32::from_bits(0xc0800000),
                f32::from_bits(0x43170000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x100011a0,
            block: 0x10057110,
            record: 6,
            place: [
                f32::from_bits(0xc3280000),
                f32::from_bits(0xc0900000),
                f32::from_bits(0x43200000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x100011a0,
            block: 0x10057190,
            record: 6,
            place: [
                f32::from_bits(0xc3240000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x43130000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), f32::from_bits(0x3e600000), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x100011a0,
            block: 0x10057210,
            record: 6,
            place: [
                f32::from_bits(0xc3240000),
                f32::from_bits(0xc0a00000),
                f32::from_bits(0x43130000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e066667), f32::from_bits(0x3e066667), f32::from_bits(0x3e066667), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10056e90,
            record: 0,
            place: [
                f32::from_bits(0xc34c0000),
                f32::from_bits(0xc0b00000),
                f32::from_bits(0x432d0000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e400000), f32::from_bits(0x3e400000), f32::from_bits(0x3e400000), 1.0],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x10001000,
            block: 0x10056f10,
            record: 1,
            place: [
                f32::from_bits(0xc33c0000),
                f32::from_bits(0xc0b00000),
                f32::from_bits(0x43170000),
                f32::from_bits(0x3f800000),
            ],
            angles: [0, 0, 0, 1],
            scale: [f32::from_bits(0x3e56876e), f32::from_bits(0x3e56876e), f32::from_bits(0x3e56876e), 1.0],
            at: None,
            update: Update::UntilDone,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0487 (Besaid, bsil0000): two schedules of one entry each, the end on bit 2; both entries use the one part
/// record (1003d0d0). Bit 0 (1003cd38): from frame 0x2e record 1 at (−182.49, −15.11, −265.35) turned −0x400
/// about X, scale 0.1115 (10001000), until done (100010a0). Bit 1 (1003c910): from frame 0x13 the drifting
/// part (10001170 / 100012b0, record 0 turned 0x8000 about Y). The run waits for a ticking frame (10001690);
/// the draw (10001730) also keeps the last ten places of element 0 of actor 0x15's body (0x3b4), which nothing
/// reads.
const LAYOUT_487: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1003_cd38, 1), (0x1003_c910, 1)],
    end_bit: 2,
    done_when_empty: false,
    one_part: true,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x1000_1000,
            block: 0x1003_d0d0,
            record: 1,
            place: [
                f32::from_bits(0xc336_7e13),
                f32::from_bits(0xc171_bdd2),
                f32::from_bits(0xc384_ac6f),
                f32::from_bits(0x3f80_0000),
            ],
            angles: [0xffff_fc00, 0, 0, 1],
            scale: [
                f32::from_bits(0x3de4_5804),
                f32::from_bits(0x3de4_5804),
                f32::from_bits(0x3de4_5804),
                f32::from_bits(0x3f80_0000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x1000_1170,
            block: 0,
            record: 0,
            place: [0.0, 0.0, 0.0, 1.0],
            angles: [0, 0x8000, 0, 1],
            scale: [0.0; 4],
            at: None,
            update: Update::Drifting,
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0487's drift state (the file's globals): the direction (three floats), the step, the size, the place.
const DRIFT_DIRECTION: u32 = 0x1003_cd28;
const DRIFT_STEP: u32 = 0x1003_d57c;
const DRIFT_SIZE: u32 = 0x1003_d578;
const DRIFT_PLACE: u32 = 0x1003_d2e0;

/// 0372 (Besaid, bsil0300): one schedule (100401a0, bit 0) of two parts: from frame 0x84 record 0 at a fixed
/// place (10001180), from frame 0x5f record 1 at option point 0 of actor 0's body (10001000), each scale 0.075
/// and until its step says done (100010b0); the effect is done once neither is left (the draw 10001490 has no
/// end bit). The run waits for a ticking frame (100013f0).
const LAYOUT_372: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1004_01a0, 2)],
    end_bit: 0,
    done_when_empty: true,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        PartDef {
            start: 0x1000_1180,
            block: 0x1004_0a30,
            record: 0,
            place: [
                f32::from_bits(0xc3c7_325d),
                f32::from_bits(0x425a_1666),
                f32::from_bits(0xc3ce_7b60),
                f32::from_bits(0x3f80_0000),
            ],
            angles: [0, 0, 0, 1],
            scale: [
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3f80_0000),
            ],
            at: None,
            update: Update::UntilDone,
        },
        PartDef {
            start: 0x1000_1000,
            block: 0x1004_09b0,
            record: 1,
            place: [0.0, 0.0, 0.0, 1.0],
            angles: [0, 0, 0, 1],
            scale: [
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3d99_999a),
                f32::from_bits(0x3f80_0000),
            ],
            at: None,
            update: Update::UntilDoneAtActorPoint(0),
        },
    ],
    pool: None,
    end_oef2: false,
};

/// 0488 (Luca, lchb0802): one schedule (bit 0) of five entries (1001ed60), the end on bit 1; the run waits for a
/// ticking frame (100016d0), the draw (10001770) does not. Entries: parts on actors 0x14 and 0x15 from frame 0,
/// on 0x16 and 0x17 from frame 10, each 20 frames (100012b0: record 1, scale 0.0625; 10001410 its update;
/// 100014b0 frees it); from frame 0x14 for 0x3c frames the embers (10001170 / 100011e0, see
/// [`Effect::embers_update`]).
const LAYOUT_488: BitPartsLayout = BitPartsLayout {
    run_ticking_gate: true,
    draw_ticking_gate: false,
    schedules: &[(0x1001_ed60, 5)],
    end_bit: 1,
    done_when_empty: false,
    one_part: false,
    all_on_bit_0: false,
    parts: &[
        ember_part(0x1001_f5e0, 0),
        ember_part(0x1001_f660, 1),
        ember_part(0x1001_f6e0, 2),
        ember_part(0x1001_f760, 3),
    ],
    pool: Some((0x1000_1170, PoolKind::Embers, EMBERS)),
    end_oef2: false,
};

/// 0488's part start 100012b0 with block `block` (the part on actor 0x14 + `actor`: its block's index).
const fn ember_part(block: u32, actor: usize) -> PartDef {
    PartDef {
        start: 0x1000_12b0,
        block,
        record: 1,
        place: [0.0, 0.0, 0.0, 1.0],
        angles: [0, 0, 0, 1],
        scale: [f32::from_bits(0x3d80_0000), f32::from_bits(0x3d80_0000), f32::from_bits(0x3d80_0000), 1.0],
        at: None,
        update: Update::OnBodyRoot(actor),
    }
}

/// 0488's embers: the actors whose bodies they start at (0x410(0x14 + i), five), the pool's size (10002800), the
/// alpha by the frames left (a table of the file read backwards from here) and how many start a frame at each
/// body.
const EMBER_ACTORS: [i32; 5] = [0x14, 0x15, 0x16, 0x17, 0x18];
const EMBERS: usize = 1000;
const EMBER_ALPHAS: u32 = 0x1001_f240;
const EMBERS_PER_BODY: usize = 10;
/// The diagonal of the matrix the parts' body matrix is scaled by (10001410).
const BODY_SCALE: f32 = 100.0;

/// 0537's parts: the first one's block (4 bytes apart), the table of their places. 0536's entry that shows its actor.
const GLOWS: u32 = 0x1003_08a8;
const GLOW_PLACES: u32 = 0x1003_08b0;
const SHOWS_START: u32 = 0x1000_1190;
const SHOWN_ACTOR: i32 = 0x14;

/// 0523's flames: the first one's block, the body they are on, the table of their elements; the body its fire lights, the
/// fire's size (a double) and the table of its light's reach by the schedule's frame.
const FLAMES: u32 = 0x1002_6ec0;
const FLAMES_ON: i32 = 0x14;
const FLAME_ELEMENTS: u32 = 0x1002_68e8;
const FIRE_LIGHTS: i32 = 0x15;
const FIRE_SIZE: u32 = 0x1000_3250;
const FIRE_REACH: u32 = 0x1002_6920;

/// 0497's lights: whose body they light, how many, where.
const LIT_ACTOR: i32 = 7;
const LIGHTS: i32 = 3;
const LIGHTS_AT: [u32; 3] = [0xc0f6_6556, 0xc2ad_ccc7, 0x4264_6672];

/// 0375's motes: the actor whose body they start at (0x410(0)), the pool's size, the shape (OEF2 kind 4 entry 2), the alpha by the frames left (a table of
/// the file read backwards from here: 4 · frames left before it) and the schedules' frames that gate the two
/// kinds' spawns.
const MOTE_ACTOR: i32 = 0;
const MOTES: usize = 500;
const MOTE_SHAPE: u32 = 2;
const MOTE_ALPHAS: u32 = 0x1006_1e90;

/// The layout of event effect `magic`, when it is of this shape.
pub fn layout(magic: u32) -> Option<&'static BitPartsLayout> {
    match magic {
        505 => Some(&LAYOUT_505),
        490 => Some(&LAYOUT_490),
        292 => Some(&LAYOUT_292),
        293 => Some(&LAYOUT_293),
        375 => Some(&LAYOUT_375),
        561 => Some(&LAYOUT_561),
        368 => Some(&LAYOUT_368),
        523 => Some(&LAYOUT_523),
        255 => Some(&LAYOUT_255),
        527 => Some(&LAYOUT_527),
        536 => Some(&LAYOUT_536),
        537 => Some(&LAYOUT_537),
        616 => Some(&LAYOUT_616),
        658 => Some(&LAYOUT_658),
        497 => Some(&LAYOUT_497),
        498 => Some(&LAYOUT_498),
        617 => Some(&LAYOUT_617),
        488 => Some(&LAYOUT_488),
        372 => Some(&LAYOUT_372),
        487 => Some(&LAYOUT_487),
        496 => Some(&LAYOUT_496),
        _ => bjyt::layout(magic).or_else(|| event::layout(magic)),
    }
}

/// A schedule entry as the file holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Entry {
    pub(super) start: u32,
    pub(super) length: i32,
    pub(super) job: Option<Job>,
}

/// A schedule: its frame count and its entries, each live until it ends.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Schedule {
    pub(super) frame: u32,
    pub(super) entries: Vec<(Entry, bool)>,
}

impl Schedule {
    pub(super) fn live(&self) -> usize {
        self.entries.iter().filter(|j| j.1).count()
    }
}

/// One spark (0x94 bytes in the original's pool).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spark {
    pub live: bool,
    /// Its place (w 1) and its move per frame (w 0).
    pub place: [f32; 4],
    pub velocity: [f32; 4],
    /// Its life and the frames left.
    pub life: i32,
    pub left: i32,
    pub flags: u32,
    /// Its shape, the frame (its record and its sprites follow it) and the frame's time left (0x200 steps).
    pub shape: u32,
    pub frame: i16,
    pub frame_time: i16,
    /// Its size and turn about Z.
    pub size: f32,
    pub angle: f32,
    /// Its colour (bytes) and alpha (0–1).
    pub colour: [u8; 3],
    pub alpha: f32,
}

/// The driver's state.
#[derive(Debug, Clone, PartialEq)]
pub struct BitParts {
    pub layout: &'static BitPartsLayout,
    pub(super) schedules: Vec<Schedule>,
    pub(super) parts: Vec<Part>,
    pub sparks: Vec<Spark>,
    /// The worker whose body the sparks start at (looked up once, at the first run), and the spark shape.
    pub set_up: bool,
    pub body: Option<usize>,
    /// 0488: the bodies of its actors (the parts' and the embers').
    pub bodies: Vec<Option<usize>>,
    pub shape: u32,
    /// How far 0536's actor shows.
    pub shown: f32,
    /// Frames drawn without a bit (the original's idle count).
    pub idle: u32,
    /// What bjyt0200's effects keep beside their parts.
    pub bjyt: bjyt::State,
    /// What the later events' keep.
    pub event: event::State,
}

impl BitParts {
    /// The part record entry `p`'s part uses.
    pub(super) fn slot(&self, p: usize) -> usize {
        if self.layout.one_part { 0 } else { p }
    }

    /// Whether the file's pool entry is its lights (0497).
    fn lit(&self) -> bool {
        self.layout.pool.is_some_and(|p| p.1 == PoolKind::Lights)
    }

    /// The set-up's schedules (their entries read from the file) and parts.
    pub fn new(layout: &'static BitPartsLayout, space: &super::Space) -> BitParts {
        let schedules = layout
            .schedules
            .iter()
            .map(|&(table, count)| Schedule {
                frame: 0,
                entries: (0..count)
                    .map(|i| {
                        let e = table + i * 0x18;
                        let (start_fn, arg) = (space.u32(e + 8), space.u32(e + 0x14));
                        let job = if layout.pool.is_some_and(|p| p.0 == start_fn) {
                            Some(Job::Pool)
                        } else if start_fn == SHOWS_START && arg == 0 && layout.schedules[0].0 == 0x1003_1ac0
                        {
                            Some(Job::Shows)
                        } else if let Some(own) = bjyt::own_job(layout, space.u32(e + 0xc), arg) {
                            Some(Job::Bjyt(own))
                        } else if let Some(own) = event::own_job(layout, start_fn, arg) {
                            Some(Job::Event(own))
                        } else {
                            layout
                                .parts
                                .iter()
                                .position(|d| d.start == start_fn && d.block == arg)
                                .map(Job::Part)
                        };
                        (Entry { start: space.u32(e), length: space.u32(e + 4) as i32, job }, true)
                    })
                    .collect(),
            })
            .collect();
        BitParts {
            layout,
            schedules,
            parts: vec![Part::default(); layout.parts.len()],
            sparks: vec![Spark::default(); layout.pool.map_or(0, |p| p.2)],
            set_up: false,
            body: None,
            bodies: Vec::new(),
            shape: 0,
            shown: 0.0,
            idle: 0,
            bjyt: bjyt::State::new(layout),
            event: event::State::default(),
        }
    }
}

/// The engine's part matrix (pppSetMatrix, 0x408) from a part's place block: the turn by its angles (as
/// integers), its rows scaled, its place.
pub(super) fn place_frame(place: &[f32; 12]) -> crate::chr::elements::Mat {
    let angles = [place[4].to_bits(), place[5].to_bits(), place[6].to_bits()];
    let mut frame = super::programs::set_matrix(0, angles);
    for row in 0..3 {
        for c in 0..3 {
            frame[row * 4 + c] *= place[8 + row];
        }
    }
    frame[12..15].copy_from_slice(&place[0..3]);
    frame
}

/// 889b80: degrees to radians (the x87's double factor), then 88bc20: into [−π, π] (2π steps, as doubles).
pub(super) fn radians(deg: f32) -> f32 {
    let mut a = (f64::from(deg) * 0.017_453_292_384_743_69) as f32;
    let pi = f64::from(std::f32::consts::PI);
    let tau = f64::from(std::f32::consts::TAU);
    while f64::from(a) < -pi {
        a = (f64::from(a) + tau) as f32;
    }
    while f64::from(a) > pi {
        a = (f64::from(a) - tau) as f32;
    }
    a
}

impl Effect {
    /// The set-up's own part, at the first run (the rest is [`Effect::load`]'s): the body the pool's sprites
    /// start at (0x410: actor 0x14's for 505's sparks, actor 0's for 0375's motes) and 505's spark shape.
    pub(super) fn bit_parts_set_up(&mut self, b: &mut BitParts, h: &Host) {
        if b.set_up {
            return;
        }
        b.set_up = true;
        b.bjyt_bodies(h);
        if b.schedules[0].entries.iter().any(|(e, _)| e.job == Some(Job::Shows)) {
            self.show_actor(0.0, h);
        }
        match b.layout.pool.map(|p| p.1) {
            Some(PoolKind::Sparks) => {
                b.body = h.bodies.actor_body(SPARK_ACTOR);
                b.shape = relocate::oef2_get(&self.space, self.layout.oef2, SPARK_SHAPE_KIND, 0);
            }
            Some(PoolKind::Motes) => b.body = h.bodies.actor_body(MOTE_ACTOR),
            Some(PoolKind::Lights) => b.body = h.bodies.actor_body(LIT_ACTOR),
            Some(PoolKind::Embers) => {
                b.bodies = EMBER_ACTORS.iter().map(|&a| h.bodies.actor_body(a)).collect()
            }
            None if b.layout.parts.iter().any(|d| d.update == Update::Burning) => {
                b.body = h.bodies.actor_body(FLAMES_ON);
                b.bodies = vec![h.bodies.actor_body(FIRE_LIGHTS)];
            }
            None => {
                if let Some(actor) = b.layout.parts.iter().find_map(|d| match d.update {
                    Update::UntilDoneAtActorPoint(a) => Some(a),
                    _ => None,
                }) {
                    b.body = h.bodies.actor_body(actor);
                }
            }
        }
    }

    /// The draw entry (505's 10001a20, 0490's 10001370): once ready (505: on a ticking frame), each schedule
    /// steps while its bit is set; the end bit ends them all and reports the effect done.
    pub(super) fn bit_parts_draw(&mut self, b: &mut BitParts, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if (b.layout.draw_ticking_gate && !h.ticking) || !self.ready {
            return s;
        }
        self.render.clear();
        if b.layout.done_when_empty {
            if h.event_bits & (1 << b.layout.end_bit) != 0 && !self.schedule_step(b, 0, h) {
                s.done = true;
                return s;
            }
            b.idle = b.idle.wrapping_add(1);
            return s;
        }
        if let Some(signals) = self.event_draw(b, h) {
            return signals;
        }
        for i in 0..b.schedules.len() {
            let bit = if b.layout.all_on_bit_0 { 0 } else { i };
            if h.event_bits & (1 << bit) != 0 {
                self.schedule_step(b, i, h);
            }
        }
        if h.event_bits & (1 << b.layout.end_bit) == 0 {
            b.idle = b.idle.wrapping_add(1);
            return s;
        }
        for i in 0..b.schedules.len() {
            self.schedule_end(b, i, h);
        }
        if b.layout.end_oef2 {
            log::trace!(
                "effect {}: the second OEF2's textures (0xb38 / 0x378 / 0x5e8) are the renderer's",
                self.magic
            );
        }
        s.done = true;
        s
    }

    /// 10002e40 / 10001cb0: from its start frame each live entry updates (started on that frame); an entry
    /// ends when its update returns 0 (length −1) or on its last frame, its end run; the frame count moves on
    /// on ticking frames. 0 (false) once no entry is live.
    pub(super) fn schedule_step(&mut self, b: &mut BitParts, i: usize, h: &mut Host) -> bool {
        if b.schedules[i].live() == 0 {
            return false;
        }
        let frame = b.schedules[i].frame;
        for k in 0..b.schedules[i].entries.len() {
            let (e, live) = b.schedules[i].entries[k];
            if !live || frame < e.start {
                continue;
            }
            let Some(job) = e.job else {
                log::error!("GAP: effect {}: a schedule entry runs a function not ported", self.magic);
                continue;
            };
            if frame == e.start {
                self.in_group(b.layout, job, |e| e.job_start(b, job, i, h));
            }
            let more = self.in_group(b.layout, job, |e| e.job_update(b, job, h));
            let ended = if e.length == -1 { !more } else { frame == e.start + e.length as u32 - 1 };
            if ended {
                self.in_group(b.layout, job, |e| e.job_end(b, job, h));
                b.schedules[i].entries[k].1 = false;
                if b.schedules[i].live() == 0 {
                    return false;
                }
            }
        }
        if h.ticking {
            b.schedules[i].frame += 1;
        }
        true
    }

    /// 10002f20 / 10001da0: each live entry's end, the entry off.
    pub(super) fn schedule_end(&mut self, b: &mut BitParts, i: usize, h: &mut Host) {
        for k in 0..b.schedules[i].entries.len() {
            let (e, live) = b.schedules[i].entries[k];
            if live {
                if let Some(job) = e.job {
                    self.in_group(b.layout, job, |e| e.job_end(b, job, h));
                }
                b.schedules[i].entries[k].1 = false;
            }
        }
    }

    /// An entry's end function: a part freed (505's 10001350 / 10001550, 0490's 10001100); the sparks have none.
    fn job_end(&mut self, b: &mut BitParts, job: Job, h: &mut Host) {
        if let Job::Event(own) = job {
            return self.event_job_end(own, h);
        }
        if let Job::Part(p) = job {
            if let Update::Event(kind) = b.layout.parts[p].update {
                if kind.also == event::Also::Stays {
                    return;
                }
                self.event_part_end(kind, h);
            }
            if b.layout.parts[p].update == Update::Burning {
                // 100014e0.
                self.field_asks.push(FieldAsk::LightDispose);
            }
            let k = b.slot(p);
            let mut part = b.parts[k];
            self.run_part(h, false, &mut part, |r, part| part.free(r));
            b.parts[k] = part;
        } else if job == Job::Pool && b.lit() {
            // 0497's 10001150.
            self.light_body(b, 0);
            self.field_asks.push(FieldAsk::LightDispose);
        }
    }

    /// 0537's place `n`: the file's own, the first a fifth of the way to the second (its set-up, 100012a0), ten times as far
    /// and the last two the other way.
    fn glow_place(&self, n: u32) -> [f32; 3] {
        let of = |k: u32| [0, 4, 8].map(|o| self.space.f32(GLOW_PLACES + 0x10 * k + o));
        let mut at = of(n);
        if n == 0 {
            let to = of(1);
            at = std::array::from_fn(|c| (to[c] - at[c]) * 0.2 + at[c]);
        }
        [at[0] * 10.0, at[1] * -10.0, at[2] * -10.0]
    }

    /// Where an element of an actor's body is (0x3b4).
    fn actor_element(&self, actor: i32, element: i32, h: &Host) -> Option<[f32; 3]> {
        let m = h.bodies.actor_body(actor).and_then(|w| h.bodies.body_element_matrix(w, element));
        if m.is_none() {
            log::error!("GAP: effect {}: actor {actor:#x}'s element {element:#x} has no place", self.magic);
        }
        m.map(|m| [m[12], m[13], m[14]])
    }

    /// Where the element of the flame with this block is.
    fn flame_place(&self, b: &BitParts, block: u32, h: &Host) -> Option<[f32; 3]> {
        let element = self.space.u32(FLAME_ELEMENTS + ((block - FLAMES) >> 7) * 4) as i32;
        let m = b.body.and_then(|w| h.bodies.body_element_matrix(w, element));
        if m.is_none() {
            log::error!("GAP: effect {}: actor {FLAMES_ON:#x} has no body for its flames", self.magic);
        }
        m.map(|m| [m[12], m[13], m[14]])
    }

    /// 0523's fire's light, on the body it lights.
    fn fire_light(&mut self, b: &BitParts, radius: f32, rgb: [i32; 3]) {
        let place = [0x419f_32d4, 0xc143_32df, 0x4245_9968].map(f32::from_bits);
        self.field_asks.push(FieldAsk::LightDefine { index: 0, place, radius, rgb, light: 0 });
        match b.bodies.first().copied().flatten() {
            Some(worker) => self.field_asks.push(FieldAsk::BodyLights { worker, slots: 1 }),
            None => log::error!("GAP: effect {}: actor {FIRE_LIGHTS:#x} has no body to light", self.magic),
        }
    }

    /// 0536's actor shown this far (0x98 with no frames).
    fn show_actor(&mut self, to: f32, h: &Host) {
        match h.bodies.actor_body(SHOWN_ACTOR) {
            Some(worker) => self.field_asks.push(FieldAsk::Transparency { worker, to, frames: 0 }),
            None => log::error!("GAP: effect {}: actor {SHOWN_ACTOR:#x} has no body to show", self.magic),
        }
    }

    /// 0497's lights on its body: its normals for them, the light slots it takes.
    fn light_body(&mut self, b: &BitParts, slots: u8) {
        let Some(worker) = b.body else {
            log::error!("GAP: effect {}: actor {LIT_ACTOR} has no body for the lights", self.magic);
            return;
        };
        let on = slots != 0;
        self.field_asks.push(FieldAsk::BodyLights { worker, slots });
        self.field_asks.push(FieldAsk::CalcNorm { worker, on });
    }

    /// 0497's 100010d0: its lights, all three at one place.
    fn lights_define(&mut self) {
        for index in 0..LIGHTS {
            self.field_asks.push(FieldAsk::LightDefine {
                index,
                place: LIGHTS_AT.map(f32::from_bits),
                radius: 20.0,
                rgb: [0xff; 3],
                light: index as u8,
            });
        }
    }

    /// `f` with the particle group the job's part is of (0539 has two).
    fn in_group<T>(
        &mut self,
        layout: &'static BitPartsLayout,
        job: Job,
        f: impl FnOnce(&mut Effect) -> T,
    ) -> T {
        match job {
            Job::Part(p) if matches!(layout.parts[p].update, Update::Event(k) if k.also == event::Also::SecondGroup) => {
                self.with_group(1, f)
            }
            _ => f(self),
        }
    }

    fn job_start(&mut self, b: &mut BitParts, job: Job, schedule: usize, h: &mut Host) {
        match job {
            Job::Part(p) => {
                // 505's 10001180 / 10001380, 0490's 10001000: the part from its record (the own flag up), its
                // place block.
                let group = self.group;
                let def = b.layout.parts[p];
                let mut part = Part::default();
                self.run_part(h, true, &mut part, |r, part| {
                    let record = r.m.u32(r.m.u32(group + 0x10) + 4 * def.record);
                    *part = Part::start(r, 0x1000, record);
                });
                let a = def.angles.map(f32::from_bits);
                part.place = [
                    def.place[0],
                    def.place[1],
                    def.place[2],
                    def.place[3],
                    a[0],
                    a[1],
                    a[2],
                    a[3],
                    def.scale[0],
                    def.scale[1],
                    def.scale[2],
                    def.scale[3],
                ];
                if let Update::UntilDoneAtActorPoint(actor) = def.update {
                    let point = match b.body.and_then(|w| h.bodies.body_option_point(w, 0)) {
                        Some(point) => point,
                        None => {
                            log::error!(
                                "GAP: effect {}: actor {actor:#x} has no body for its option point (the original reads through a null body)",
                                self.magic
                            );
                            [0.0; 4]
                        }
                    };
                    part.place[0..4].copy_from_slice(&point);
                    part.place[1] -= f32::from_bits(0x3dcc_cccd);
                }
                if def.update == Update::RestartRandomScale {
                    let unit = (h.master_random() & 0x7fff) as f32 / 32767.0;
                    part.place[8..11].copy_from_slice(&[unit * f32::from_bits(0x3cf5_c290) + 0.07; 3]);
                    part.place[0..3].copy_from_slice(&self.glow_place((def.block - GLOWS) / 4));
                }
                if let Update::UntilDoneSomewhereOn(actor) = def.update {
                    let element = h.crt.rand() % 0xb8;
                    if let Some(at) = self.actor_element(actor, element, h) {
                        part.place[0..3].copy_from_slice(&at);
                    }
                    let unit = (h.master_random() & 0x7fff) as f32 / 32767.0;
                    part.place[8..11].copy_from_slice(&[unit * 0.039 + 0.091; 3]);
                }
                if def.update == Update::OnElement {
                    if let Some(at) = self.flame_place(b, def.block, h) {
                        part.place[0..3].copy_from_slice(&at);
                    }
                    // (It also draws eleven random points it never uses.)
                    for _ in 0..33 {
                        h.master_random();
                    }
                }
                if def.update == Update::Burning {
                    let unit = (h.master_random() & 0x7fff) as f32 / 32767.0;
                    let bits =
                        u64::from(self.space.u32(FIRE_SIZE + 4)) << 32 | u64::from(self.space.u32(FIRE_SIZE));
                    let size = f64::from_bits(bits);
                    let scale = (f64::from((unit - 0.5) * 2.0) * size + size) as f32;
                    part.place[8..11].copy_from_slice(&[scale; 3]);
                    self.field_asks.push(FieldAsk::LightAllocate(1));
                    self.fire_light(b, 1000.0, [0xff, 0, 0]);
                }
                if def.update == Update::UntilDoneRandomScale {
                    let unit = (h.master_random() & 0x7fff) as f32 / 32767.0;
                    let scale = (unit - 0.5) * 2.0 * 0.0625 + 0.1875;
                    part.place[8..11].copy_from_slice(&[scale; 3]);
                }
                if let Update::Bjyt(kind) = def.update {
                    self.bjyt_part_start(b, kind, &mut part, h);
                }
                if let Update::Event(kind) = def.update {
                    self.event_part_start(b, kind, &def, schedule, &mut part, h);
                }
                if def.update == Update::Drifting {
                    // 10001170 leaves the record's scale as it was; it sets the drift's state.
                    part.place[8..12].copy_from_slice(&b.parts[b.slot(p)].place[8..12]);
                    self.drift_start();
                }
                let k = b.slot(p);
                b.parts[k] = part;
            }
            Job::Pool if b.lit() => {
                // 0497's 10001000.
                self.field_asks.push(FieldAsk::LightAllocate(LIGHTS));
                self.lights_define();
                self.light_body(b, 7);
            }
            Job::Pool => {
                // 505's 10001580 (gravity on) / 0375's 10001670 (no gravity, no drag): the pool cleared (its old
                // entries are not given back), its shape.
                let (kind, entry, n) = match b.layout.pool {
                    Some((_, PoolKind::Sparks, n)) => (SPARK_SHAPE_KIND, 0, n),
                    Some((_, PoolKind::Motes, n)) => (SPARK_SHAPE_KIND, MOTE_SHAPE, n),
                    Some((_, PoolKind::Embers, n)) => (SPARK_SHAPE_KIND, 0, n),
                    Some((_, PoolKind::Lights, _)) | None => return,
                };
                b.shape = relocate::oef2_get(&self.space, self.layout.oef2, kind, entry);
                b.sparks = vec![Spark::default(); n];
            }
            // (10001190: from not shown.)
            Job::Shows => b.shown = 0.0,
            Job::Bjyt(own) => self.bjyt_start(b, own),
            Job::Event(own) => self.event_job_start(b, own, h),
        }
    }

    /// An entry's update; what it returns (0: the entry ends, when its length is −1).
    fn job_update(&mut self, b: &mut BitParts, job: Job, h: &mut Host) -> bool {
        match job {
            Job::Part(p) => match b.layout.parts[p].update {
                Update::Bjyt(kind) => self.bjyt_part_update(b, p, kind, h),
                Update::Event(kind) => self.event_part_update(b, p, kind, h),
                _ => self.bit_part_update(b, p, h),
            },
            Job::Shows => {
                b.shown = (b.shown + f32::from_bits(0x3c08_8889)).min(1.0);
                self.show_actor(b.shown, h);
                true
            }
            Job::Bjyt(own) => {
                self.bjyt_update(b, own, h);
                true
            }
            Job::Event(own) => self.event_job_update(b, own, h),
            Job::Pool => match b.layout.pool.map(|p| p.1) {
                Some(PoolKind::Sparks) => {
                    self.sparks_update(b, h);
                    true
                }
                Some(PoolKind::Motes) => self.motes_update(b, h),
                Some(PoolKind::Embers) => {
                    self.embers_update(b, h);
                    true
                }
                Some(PoolKind::Lights) => {
                    self.lights_define();
                    true
                }
                None => true,
            },
        }
    }

    /// 505's 10001210 / 10001410, 0490's 10001070, 0375's 100010a0 / 10001870 / 100019a0: the part (505: at
    /// its point again), its matrices (pppSetMatrix), its step with the own flag; what it returns by
    /// [`Update`] (100019a0 frees a finished part and starts it again from its record, its placing kept).
    fn bit_part_update(&mut self, b: &mut BitParts, p: usize, h: &mut Host) -> bool {
        let def = b.layout.parts[p];
        let mut part = b.parts[b.slot(p)];
        if def.update == Update::Drifting {
            self.drift_step(&mut part);
        }
        if let Some(at) = def.at {
            part.place[0..3].copy_from_slice(&at);
        }
        if let Update::RestartTinted(colour) = def.update {
            part.colour = colour;
        }
        if def.update == Update::OnElement
            && let Some(at) = self.flame_place(b, def.block, h)
        {
            part.place[0..3].copy_from_slice(&at);
        }
        if let Update::UntilDoneAtElement { actor, element } = def.update
            && let Some(at) = self.actor_element(actor, element, h)
        {
            part.place[0..3].copy_from_slice(&at);
        }
        if def.update == Update::UntilDoneMoved && h.event_bits & 4 != 0 {
            part.place[0..4].copy_from_slice(&[7.0, 3.0, -61.0, 1.0]);
        }
        if def.update == Update::UntilDoneOverAll {
            // op_zbuf_clear(0).
            self.render.push(RenderCall::DepthClear(1.0));
        }
        if def.update == Update::Burning {
            let reach = self.space.f32(FIRE_REACH.wrapping_add(b.schedules[0].frame.wrapping_mul(4)));
            self.fire_light(b, (reach * 0.1) as i32 as f32, [200, 0x80, 0x80]);
        }
        let frame = place_frame(&part.place);
        self.world = h.view;
        if let Update::OnBodyRoot(actor) = def.update {
            let mut sized = IDENTITY;
            sized[0] = BODY_SCALE;
            sized[5] = BODY_SCALE;
            sized[10] = BODY_SCALE;
            let root = self.body_root(b, h, actor);
            self.frame = mul(&mul(&root, &sized), &frame);
            self.camera = mul(&self.world, &self.frame);
            self.view = mul(&h.screen, &self.camera);
        } else {
            self.frame = frame;
            self.camera = mul(&self.world, &self.frame);
            self.view =
                if matches!(def.update, Update::UntilDoneThroughScreen | Update::OnElement | Update::Burning)
                {
                    mul(&h.screen, &self.camera)
                } else {
                    self.camera
                };
        }
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        let more = match def.update {
            Update::Always | Update::Bjyt(_) | Update::Event(_) => true,
            Update::UntilDone
            | Update::UntilDoneThroughScreen
            | Update::UntilDoneAtElement { .. }
            | Update::UntilDoneMoved
            | Update::UntilDoneOverAll
            | Update::UntilDoneSomewhereOn(_)
            | Update::OnElement
            | Update::OnBodyRoot(_)
            | Update::UntilDoneAtActorPoint(_)
            | Update::UntilDoneRandomScale => !done,
            Update::UntilDoneOrBit(bit) => !done && h.event_bits & (1 << bit) == 0,
            Update::Restart
            | Update::RestartTinted(_)
            | Update::RestartRandomScale
            | Update::Drifting
            | Update::Burning => {
                if done {
                    self.run_part(h, false, &mut part, |r, part| part.free(r));
                    let place = part.place;
                    let group = self.group;
                    self.run_part(h, true, &mut part, |r, part| {
                        let record = r.m.u32(r.m.u32(group + 0x10) + 4 * def.record);
                        *part = Part::start(r, 0x1000, record);
                    });
                    part.place = place;
                }
                true
            }
        };
        let k = b.slot(p);
        b.parts[k] = part;
        more
    }

    /// 0487's 10001170 (after its part start): the size 0.7, the place (−206.44, −6.15, −87.75), the file's
    /// direction made unit (its length through the double square root), the step 5.
    fn drift_start(&mut self) {
        self.space.set_u32(DRIFT_SIZE, 0x3f33_3333);
        for (k, v) in [0xc34e_7099u32, 0xc0c4_ca6f, 0xc2af_7f90, 0].into_iter().enumerate() {
            self.space.set_u32(DRIFT_PLACE + 4 * k as u32, v);
        }
        let [x, y, z] = [0, 4, 8].map(|o| self.space.f32(DRIFT_DIRECTION + o));
        let length = f64::from(y * y + x * x + z * z).sqrt() as f32;
        if length != 0.0 {
            let inverse = 1.0 / length;
            for (o, v) in [(0, x), (4, y), (8, z)] {
                self.space.set_f32(DRIFT_DIRECTION + o, v * inverse);
            }
        }
        self.space.set_f32(DRIFT_STEP, 5.0);
    }

    /// 0487's 100012b0 before its part's step: the place along the direction by the step (the step then 0.4
    /// more), height −3; the size 0.052 more, the scale the size · 0.03125.
    fn drift_step(&mut self, part: &mut Part) {
        let step = self.space.f32(DRIFT_STEP);
        let x = self.space.f32(DRIFT_DIRECTION) * step + self.space.f32(DRIFT_PLACE);
        let z = self.space.f32(DRIFT_DIRECTION + 8) * step + self.space.f32(DRIFT_PLACE + 8);
        self.space.set_f32(DRIFT_STEP, step + f32::from_bits(0x3ecc_cccd));
        let size = self.space.f32(DRIFT_SIZE) + f32::from_bits(0x3d54_fdf3);
        self.space.set_f32(DRIFT_SIZE, size);
        let scale = size * 0.031_25;
        part.place[0] = x;
        part.place[1] = -3.0;
        part.place[2] = z;
        part.place[8..12].copy_from_slice(&[scale, scale, scale, 1.0]);
        self.space.set_f32(DRIFT_PLACE, x);
        self.space.set_f32(DRIFT_PLACE + 8, z);
    }

    /// 0375's motes (100016c0): at the place of element 1 of actor 0's body (0x3b4), 12 motes a frame while
    /// schedule 0 is before its frame 0x50 (10001180: within ±7.5 each axis, still) and, while bit 1 is set and
    /// schedule 1 is before its frame 0x19, 15 more (10001390: within ±4.55, drifting up to ±0.5 a frame);
    /// each a random turn, a random size (0.001 up to 0.006625 / 0.006), grey, 32 frames; every live mote's
    /// alpha from the file's table by its frames left; the pool's step (no gravity, no drag) and draw. Goes on
    /// until bit 2 is set.
    fn motes_update(&mut self, b: &mut BitParts, h: &mut Host) -> bool {
        let base = match b.body.and_then(|w| h.bodies.body_element_matrix(w, 1)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!(
                    "GAP: effect {}: actor {MOTE_ACTOR:#x} has no body for the motes (the original reads through a null body)",
                    self.magic
                );
                [0.0; 3]
            }
        };
        if b.schedules[0].frame < 0x50 {
            for _ in 0..12 {
                self.mote_spawn(b, h, base, false);
            }
        }
        if h.event_bits & 2 != 0 && b.schedules.get(1).is_some_and(|s| s.frame < 0x19) {
            for _ in 0..15 {
                self.mote_spawn(b, h, base, true);
            }
        }
        for s in b.sparks.iter_mut().filter(|s| s.live) {
            s.alpha = self.space.f32(MOTE_ALPHAS.wrapping_sub(4 * s.left as u32));
        }
        self.sparks_step(&mut b.sparks, None);
        self.sparks_draw(&mut b.sparks, &*h);
        h.event_bits & 4 == 0
    }

    /// 0488's actor `actor`'s body's root matrix (opus_chara_root_m_get, 0x348).
    fn body_root(&self, b: &BitParts, h: &Host, actor: usize) -> crate::chr::elements::Mat {
        match b.bodies.get(actor).copied().flatten().and_then(|w| h.bodies.body_root_matrix(w)) {
            Some(m) => m,
            None => {
                log::error!(
                    "GAP: effect {}: actor {:#x} has no body for its root matrix (the original reads through a null body)",
                    self.magic,
                    EMBER_ACTORS[actor]
                );
                IDENTITY
            }
        }
    }

    /// 0488's embers (100011e0): at the place of each of its five actors' bodies (the root matrix's, 0x348), ten
    /// embers (10001000: within ±7 each axis, still, a random turn, a random size under 0.0625, 16 frames);
    /// every live ember's alpha from the file's table by its frames left; the pool's step (no gravity, no drag)
    /// and draw.
    fn embers_update(&mut self, b: &mut BitParts, h: &mut Host) {
        for actor in 0..EMBER_ACTORS.len() {
            let root = self.body_root(b, h, actor);
            let base = [root[12], root[13], root[14]];
            for _ in 0..EMBERS_PER_BODY {
                self.ember_spawn(b, h, base);
            }
        }
        for s in b.sparks.iter_mut().filter(|s| s.live) {
            s.alpha = self.space.f32(EMBER_ALPHAS.wrapping_sub(4 * s.left as u32));
        }
        self.sparks_step(&mut b.sparks, None);
        self.sparks_draw(&mut b.sparks, &*h);
    }

    /// 10001000 over the pool's taking of a free slot (100029f0: live, 60 frames, its shape's first frame, at the
    /// origin, still).
    fn ember_spawn(&mut self, b: &mut BitParts, h: &mut Host, base: [f32; 3]) {
        let Some(i) = b.sparks.iter().position(|s| !s.live) else { return };
        let shape = b.shape;
        let mut unit = || (h.master_random() & 0x7fff) as f32 / 32767.0;
        let mut place = [0.0, 0.0, 0.0, 1.0];
        for (k, p) in place.iter_mut().take(3).enumerate() {
            *p = (unit() - 0.5) * 2.0 * 7.0 + base[k];
        }
        let angle = radians(unit() * 360.0);
        let size = unit() * 0.0625;
        b.sparks[i] = Spark {
            live: true,
            place,
            velocity: [0.0; 4],
            life: 0,
            left: 0x10,
            flags: 0,
            shape,
            frame: 0,
            frame_time: self.space.u16(shape + 0x12) as i16,
            size,
            angle,
            colour: [0x80; 3],
            alpha: 0.0,
        };
    }

    /// 10001180 / 10001390 (`drift`) over the pool's taking of a free slot (10003810: live, 60 frames, its
    /// shape's first frame, at the origin, still).
    fn mote_spawn(&mut self, b: &mut BitParts, h: &mut Host, base: [f32; 3], drift: bool) {
        let Some(i) = b.sparks.iter().position(|s| !s.live) else { return };
        let shape = b.shape;
        let mut unit = || (h.master_random() & 0x7fff) as f32 / 32767.0;
        let spread = if drift { f32::from_bits(0x4091_9999) } else { 7.5 };
        let mut place = [0.0, 0.0, 0.0, 1.0];
        for (k, p) in place.iter_mut().take(3).enumerate() {
            *p = (unit() - 0.5) * 2.0 * spread + base[k];
        }
        let mut velocity =
            [f32::from_bits(0xbd48_fb87) * 0.0, 0.0 * 0.0, f32::from_bits(0x3f7f_b107) * 0.0, 0.0];
        if drift {
            for v in velocity.iter_mut().take(3) {
                *v += (unit() - 0.5) * 2.0 * 0.5;
            }
        }
        let angle = radians(unit() * 360.0);
        let size = if drift { unit() * 0.005 + 0.001 } else { unit() * 0.005_625 + 0.001 };
        b.sparks[i] = Spark {
            live: true,
            place,
            velocity,
            life: 0,
            left: 0x20,
            flags: 0,
            shape,
            frame: 0,
            frame_time: self.space.u16(shape + 0x12) as i16,
            size,
            angle,
            colour: [0x80; 3],
            alpha: 0.0,
        };
    }

    /// 10001600: six sparks at the body's element 0, the pool's step, every live spark drawn.
    fn sparks_update(&mut self, b: &mut BitParts, h: &mut Host) {
        let base = match b.body.and_then(|w| h.bodies.body_element_matrix(w, 0)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!(
                    "GAP: effect {}: actor {SPARK_ACTOR:#x} has no body for the sparks (the original reads through a null body)",
                    self.magic
                );
                [0.0; 3]
            }
        };
        for _ in 0..6 {
            self.spark_spawn(b, h, base);
        }
        self.sparks_step(&mut b.sparks, Some(GRAVITY));
        self.sparks_draw(&mut b.sparks, &*h);
    }

    /// 10001000 (10002cf0 / 100024b0): a free spark, when there is one, near `base`.
    fn spark_spawn(&mut self, b: &mut BitParts, h: &mut Host, base: [f32; 3]) {
        let Some(i) = b.sparks.iter().position(|s| !s.live) else { return };
        let shape = b.shape;
        let mut unit = || (h.master_random() & 0x7fff) as f32 / 32767.0;
        let mut place = [0.0, 0.0, 0.0, 1.0];
        for (k, p) in place.iter_mut().take(3).enumerate() {
            *p = (unit() - 0.5) * 2.0 * SPARK_SPREAD + base[k];
        }
        let angle = radians(unit() * 360.0);
        let size = unit() * SPARK_SIZE[0] * SPARK_SIZE[1];
        let m = &self.space;
        b.sparks[i] = Spark {
            live: true,
            place,
            velocity: [0.0; 4],
            life: SPARK_LIFE,
            left: SPARK_LIFE,
            flags: SPARK_FADES,
            shape,
            frame: 0,
            frame_time: m.u16(shape + 0x12) as i16,
            size,
            angle,
            colour: [0x80; 3],
            alpha: 1.0,
        };
    }

    /// 10002b70 (10002960): each live spark's frame (its life runs down, its alpha fades, it moves); a spent
    /// spark's shape entry is given back, the others fall.
    pub(super) fn sparks_step(&mut self, sparks: &mut [Spark], gravity: Option<f32>) {
        for (i, s) in sparks.iter_mut().enumerate() {
            if !s.live {
                continue;
            }
            // (Flags 4 and 8, a colour and a size blend over the life, are never set by this file.)
            let spent = s.flags & 1 == 0 && {
                s.left -= 1;
                s.left < 1
            };
            let alive = !spent && {
                if s.flags & 2 != 0 {
                    s.alpha = s.left as f32 / s.life as f32;
                }
                for k in 0..4 {
                    s.place[k] += s.velocity[k];
                }
                true
            };
            if alive {
                if let Some(g) = gravity {
                    s.velocity[1] += g;
                }
            } else {
                self.render.push(RenderCall::SpriteRelease { index: i as u32, shape: s.shape });
                *s = Spark::default();
            }
        }
    }

    /// 10002d70 (10002570): every live spark drawn: scaled, turned about Z, at its place through the camera
    /// view (the work matrix the same, lifted by 0), its frame stepped.
    pub(super) fn sparks_draw(&mut self, sparks: &mut [Spark], h: &Host) {
        let m = &self.space;
        for (i, s) in sparks.iter_mut().enumerate() {
            if !s.live {
                continue;
            }
            let mut sized = IDENTITY;
            sized[0] = s.size;
            sized[5] = s.size;
            sized[10] = s.size;
            let mut matrix = rot_z(&sized, s.angle);
            matrix[12..16].copy_from_slice(&apply4(&h.view, s.place));
            let work = matrix;
            let shape = s.shape;
            s.frame_time = s.frame_time.wrapping_sub(0x200);
            if s.frame_time == 0 {
                s.frame = s.frame.wrapping_add(1);
                if m.u16(shape + 4) as i16 <= s.frame {
                    s.frame = 0;
                }
                let record = shape.wrapping_add((i32::from(s.frame) * 8 + 0x10) as u32);
                s.frame_time = s.frame_time.wrapping_add(m.u16(record + 2) as i16);
            }
            let record = shape.wrapping_add((i32::from(s.frame) * 8 + 0x10) as u32);
            let sprites = shape.wrapping_add(m.u16(record) as i16 as i32 as u32);
            let blend = m.u8(sprites.wrapping_add(m.u32(sprites + 4)) + 4);
            let [r, g, bl] = s.colour;
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: i as u32,
                shape,
                frame: s.frame as u16,
                param_flags: PARAM_FLAGS,
                colour: [r, g, bl, (s.alpha * 127.0) as i32 as u8],
                matrix,
                work_matrix: Some(work),
                create: super::programs::blend_state(blend) | 1,
            })));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radians_wrap_into_a_half_turn_either_way() {
        assert_eq!(radians(0.0), 0.0);
        assert!((radians(90.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((radians(270.0) + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    /// 0292's entry (10026220) restarts its part from frame 200 and 0293's (1003d3d0) runs its part once from
    /// frame 5; both bind every program.
    #[test]
    fn effects_292_and_293_schedules_run_their_one_part() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, start, update) in [(292, 200, Update::Restart), (293, 5, Update::UntilDone)] {
            let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")) else {
                return;
            };
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let b = e.bit_parts.as_ref().unwrap();
            assert_eq!(b.schedules.len(), 1);
            let (entry, live) = b.schedules[0].entries[0];
            assert!(live);
            assert_eq!((entry.start, entry.length, entry.job), (start, -1, Some(Job::Part(0))));
            assert_eq!(b.layout.parts[0].update, update);
        }
    }

    /// The schedules of 0368, 0497, 0498 and 0617 as their files hold them; every program bound.
    #[test]
    fn the_later_events_schedules_run_their_parts() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let part = |start, k| (start, -1, Some(Job::Part(k)));
        for (magic, want) in [
            (368, vec![part(0, 0)]),
            (497, vec![(0xb9, 0x1e, Some(Job::Pool)), part(0xba, 0)]),
            (498, vec![part(0x3c, 0), part(0x3c, 1)]),
            (617, vec![part(0, 0), part(0x61, 1), part(0xc3, 2)]),
            (255, vec![part(0x23, 0), part(0x122, 1)]),
            (527, vec![part(0x3e, 0)]),
            (536, {
                let late = (1..6).map(|k| part(0xb0 + 24 * k as u32, k));
                [part(0, 0), (0x50, 0x78, Some(Job::Shows))].into_iter().chain(late).collect()
            }),
            (537, vec![part(0x41, 0), part(0x78, 1)]),
            (616, vec![part(0, 0)]),
            (658, vec![part(0, 0)]),
            (523, (0..12).map(|k| part(if k == 0 { 0x14 } else { 0xf + 5 * k as u32 }, k)).collect()),
        ] {
            let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")) else {
                return;
            };
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let b = e.bit_parts.as_ref().unwrap();
            let got: Vec<_> =
                b.schedules[0].entries.iter().map(|(e, _)| (e.start, e.length, e.job)).collect();
            assert_eq!(got, want, "{magic}");
        }
    }

    /// 0561's one schedule entry (10011170) runs its part (10001000 with block 10011970) from frame 0 until its
    /// update says done, and its program table binds every program.
    #[test]
    fn effect_561_schedule_runs_its_tinted_part() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0561.dll")) else { return };
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(561, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let b = e.bit_parts.as_ref().unwrap();
        assert_eq!(b.schedules.len(), 1);
        let (entry, live) = b.schedules[0].entries[0];
        assert!(live);
        assert_eq!((entry.start, entry.length, entry.job), (0, -1, Some(Job::Part(0))));
        assert_eq!(b.layout.parts[0].update, Update::RestartTinted([2192, 3328, 4024, 3424]));
    }

    /// 0488's schedule (1001ed60): its four parts (100012b0 with the blocks 1001f5e0.. by 0x80) from frames 0, 0,
    /// 10, 10 for 20 frames, the embers (10001170) from 0x14 for 0x3c; every program bound.
    #[test]
    fn effect_488_schedule_runs_four_body_parts_then_the_embers() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0488.dll")) else { return };
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(488, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let b = e.bit_parts.as_ref().unwrap();
        let got: Vec<_> = b.schedules[0].entries.iter().map(|(e, _)| (e.start, e.length, e.job)).collect();
        assert_eq!(
            got,
            [
                (0, 20, Some(Job::Part(0))),
                (0, 20, Some(Job::Part(1))),
                (10, 20, Some(Job::Part(2))),
                (10, 20, Some(Job::Part(3))),
                (0x14, 0x3c, Some(Job::Pool)),
            ]
        );
        assert_eq!(b.sparks.len(), EMBERS);
        // The alpha table the embers read by their frames left (16 down to 1) lies in the file.
        assert!((1..=0x10u32).all(|left| e.space.f32(EMBER_ALPHAS - 4 * left).is_finite()));
    }

    /// 0372's schedule (100401a0): the fixed part from frame 0x84, the part at actor 0's option point from 0x5f,
    /// both until done; every program bound.
    #[test]
    fn effect_372_schedule_runs_a_fixed_part_and_one_at_actor_0() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0372.dll")) else { return };
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(372, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let b = e.bit_parts.as_ref().unwrap();
        let got: Vec<_> = b.schedules[0].entries.iter().map(|(e, _)| (e.start, e.length, e.job)).collect();
        assert_eq!(got, [(0x84, -1, Some(Job::Part(0))), (0x5f, -1, Some(Job::Part(1)))]);
        assert!(b.layout.done_when_empty);
    }

    /// 0487: its two schedules' entries share one part record; the drift's start makes the file's direction
    /// unit and its first step moves the place by 5 along it.
    #[test]
    fn effect_487_drift_moves_along_the_files_direction() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0487.dll")) else { return };
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let mut e = Effect::load(487, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let b = e.bit_parts.take().unwrap();
        let got: Vec<_> = b.schedules.iter().map(|s| (s.entries[0].0.start, s.entries[0].0.job)).collect();
        assert_eq!(got, [(0x2e, Some(Job::Part(0))), (0x13, Some(Job::Part(1)))]);
        assert_eq!((b.slot(0), b.slot(1)), (0, 0));
        e.drift_start();
        let [x, z] = [e.space.f32(DRIFT_DIRECTION), e.space.f32(DRIFT_DIRECTION + 8)];
        assert!((x * x + z * z - 1.0).abs() < 1e-6);
        let mut part = Part::default();
        e.drift_step(&mut part);
        assert_eq!(part.place[0], x * 5.0 + f32::from_bits(0xc34e_7099));
        assert_eq!(part.place[1], -3.0);
        assert_eq!(e.space.f32(DRIFT_STEP), 5.0 + f32::from_bits(0x3ecc_cccd));
    }

    /// 0496's three schedules: every entry (23, 9, 7) runs one of its 39 traced parts; every program bound.
    #[test]
    fn effect_496_every_entry_runs_a_traced_part() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let Ok(file) = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0496.dll")) else { return };
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(496, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let b = e.bit_parts.as_ref().unwrap();
        let counts: Vec<_> = b.schedules.iter().map(|s| s.entries.len()).collect();
        assert_eq!(counts, [0x17, 9, 7]);
        let mut jobs: Vec<_> =
            b.schedules.iter().flat_map(|s| s.entries.iter().map(|(e, _)| e.job)).collect();
        assert!(jobs.iter().all(|j| matches!(j, Some(Job::Part(_)))));
        jobs.sort_by_key(|j| match j {
            Some(Job::Part(p)) => *p,
            _ => usize::MAX,
        });
        jobs.dedup();
        assert_eq!(jobs.len(), 39);
    }
}
