//! More event effects on the bit-parts shape ([`super::bit_parts`]) whose parts stand where the characters are, and
//! which switch their schedules in ways of their own: 0045 and 0664 to 0666 (mcfr1200, the spring: the water about the
//! two), 0661 (mcfr0100: a body in the crystal's light), 0206 (dome0600), 0486 (bika0000), 0539 (stbv0000), 0540
//! (stbv0100) and 0669 (sins0600). Decompiles: work/decomp/magic0045 …; tables: re/tools/effect_tables.py.

use super::bit_parts::{BitParts, BitPartsLayout, PartDef, Spark, Update, place_frame, radians};
use super::driver::{BIT_PARTS_WORK, Effect, FieldAsk, GroupLayout, Host, Layout, Signals};
use super::rcef::{cross, vu0_normalize};
use super::{BodyCopyDraw, Part, RenderCall, SpecularDraw, SpecularParameters, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x};

/// Where a part stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stands {
    /// At its place block.
    There,
    /// At an element of an actor's body on every update, at this height (none: the element's, moved by the second).
    Element { actor: i32, element: i32, height: Option<f32>, up: f32 },
    /// At an element of an actor's body as it was at the part's start, at this height.
    ElementAtStart { actor: i32, element: i32, height: f32 },
    /// Upright at an element of an actor's body, just over the ground, turned as the element's axis `axis` (0 or 1)
    /// points, or the other way; `ahead`: its place block is from there.
    Upright { actor: i32, element: i32, axis: usize, other_way: bool, ahead: bool },
    /// On element 0x86 of actor 1's body, this far turned on it (0045's 100016b0, 100019c0).
    InHand(f32),
    /// At actor 0's option point 6 as it was at the part's start, this far from it (0486).
    AtPoint([f32; 2]),
    /// Where 0669's path is.
    OnPath,
    /// By the stage running, from the file's tables: this one's place, or for the block the second's; how it lies
    /// (0661).
    ByStage { tables: [u32; 2], lies: Lies },
}

/// How 0661's parts lie in some stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lies {
    Never,
    Side,
    SideOrTurned,
}

/// A part's own kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kind {
    pub stands: Stands,
    /// Started again once done; it goes on for ever.
    pub again: bool,
    /// What else it does.
    pub also: Also,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Also {
    Nothing,
    /// Started past this frame of its schedule, another size.
    SizedLate(u32, u32),
    /// Past frame 0xb90 of its schedule it fades (0x199 of 0x1000 a frame) and then ends (0664's 100014e0).
    FadesLate,
    /// It ends at frame 0x1f of the second schedule (0539's 100010a0).
    UntilSecond,
    /// Of the file's second particle group (0539).
    SecondGroup,
    /// The characters drawn apart, nine of them over it (0540's 10001170).
    UnderCharacters,
    /// It never ends by itself, and its entry has no end function (0486).
    Stays,
}

/// An entry that is no part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// 0206's motes about actor 0x15's body (10001460 / 100014f0), 0669's along its path (10001640 / 100016d0).
    BodyMotes,
    PathMotes,
    /// 0669's two paths (10001000 / 10001030, 100010e0 / 10001110).
    Path(usize),
    /// 0540: display flag 1 taken down, put back at its end; an actor fades away in 20 frames.
    Dark,
    FadeActor(i32),
    /// 0661: actor 0x14's body drawn among the effects and not in the scene (100015b0); light running over it (10001500).
    Body,
    Light,
    /// 0661: a flash over 44 frames (0x690); the count it runs down after it does nothing.
    Flash,
}

/// What the effects keep beside their parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// 0486: the option point kept at each part's start.
    points: [[f32; 4]; 2],
    /// 0669's place on its path, and how far along each it is.
    path: [f32; 4],
    along: [f32; 2],
    /// 0540: its first schedule steps in the frame's end from its bit 3 on.
    at_end: bool,
    /// 0661: the light's scroll (10001000), the stages over.
    scroll: i32,
    over: [bool; 14],
    /// 0661's flash's count (1003afe0).
    count: i32,
}

/// Just over the ground (y points down).
const OVER_GROUND: f32 = f32::from_bits(0xbc23_d70a);

/// 0540's actors.
const NINE: [i32; 9] = [3, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 7, 0x15];

/// 0486's option point.
const POINT: usize = 6;

/// 0045's place in the hand (1005a6f8).
const IN_HAND: [f32; 4] = [0.125, 0.0, -0.25, 1.0];
const HAND: i32 = 0x86;

/// 0669's paths: their points and where their tables go; what a frame takes them on; three points each.
const PATHS: [(u32, u32); 2] = [(0x1007_5e10, 0x1007_6700), (0x1007_5f10, 0x1007_6920)];
const PATH_STEPS: [u32; 2] = [0x3c5a_740e, 0x3c88_8889];
const PATH_POINTS: i32 = 3;
/// How many motes a frame leaves on it, of each shape (10075e08, 10075efc).
const PATH_MOTES: [u32; 2] = [0x1007_5e08, 0x1007_5efc];

/// 0661: the actor, the light's scroll a frame, the texture (kind 2, entry 8).
const LIT: i32 = 0x14;
const LIGHT_SCROLL: i32 = 2 * 0x1_ccc8;
const LIGHT_TEXTURE: u32 = 8;

const THERE: Kind = Kind { stands: Stands::There, again: false, also: Also::Nothing };

const fn part(
    entry: (u32, u32),
    record: u32,
    place: [u32; 3],
    angles: [u32; 3],
    scale: u32,
    kind: Kind,
) -> PartDef {
    let s = f32::from_bits(scale);
    PartDef {
        start: entry.0,
        block: entry.1,
        record,
        place: [f32::from_bits(place[0]), f32::from_bits(place[1]), f32::from_bits(place[2]), 1.0],
        angles: [angles[0], angles[1], angles[2], 1],
        scale: [s, s, s, 1.0],
        at: None,
        update: Update::Event(kind),
    }
}

const fn there(entry: (u32, u32), record: u32, place: [u32; 3], angles: [u32; 3], scale: u32) -> PartDef {
    part(entry, record, place, angles, scale, THERE)
}

/// A part upright at an element, its axis 1 ahead, started again and again.
const fn feet(entry: (u32, u32), record: u32, scale: u32, actor: i32, element: i32) -> PartDef {
    feet_also(entry, record, scale, actor, element, Also::Nothing)
}

const fn feet_also(
    entry: (u32, u32),
    record: u32,
    scale: u32,
    actor: i32,
    element: i32,
    also: Also,
) -> PartDef {
    let stands = Stands::Upright { actor, element, axis: 1, other_way: false, ahead: false };
    part(entry, record, [0; 3], [0; 3], scale, Kind { stands, again: true, also })
}

/// The same started once.
const fn once(
    entry: (u32, u32),
    record: u32,
    scale: u32,
    (actor, element, axis, other_way): (i32, i32, usize, bool),
) -> PartDef {
    let stands = Stands::Upright { actor, element, axis, other_way, ahead: false };
    part(entry, record, [0; 3], [0; 3], scale, Kind { stands, again: false, also: Also::Nothing })
}

/// A part over the ground at an element, started again and again.
const fn over(entry: (u32, u32), record: u32, scale: u32, actor: i32, element: i32) -> PartDef {
    let stands = Stands::Element { actor, element, height: Some(OVER_GROUND), up: 0.0 };
    part(entry, record, [0; 3], [0; 3], scale, Kind { stands, again: true, also: Also::Nothing })
}

/// A part over the ground where an element was at its start.
const fn left_at(entry: (u32, u32), record: u32, scale: u32, actor: i32, element: i32) -> PartDef {
    let stands = Stands::ElementAtStart { actor, element, height: OVER_GROUND };
    part(entry, record, [0; 3], [0; 3], scale, Kind { stands, again: false, also: Also::Nothing })
}

/// 0661's parts.
const fn staged(start: u32, block: u32, record: u32, tables: [u32; 2], lies: Lies) -> PartDef {
    let stands = Stands::ByStage { tables, lies };
    part(
        (start, block),
        record,
        [0; 3],
        [0; 3],
        0x3e02_a8ca,
        Kind { stands, again: false, also: Also::Nothing },
    )
}

const fn layout_of(
    schedules: &'static [(u32, u32)],
    end_bit: u32,
    parts: &'static [PartDef],
) -> BitPartsLayout {
    BitPartsLayout {
        run_ticking_gate: true,
        draw_ticking_gate: false,
        schedules,
        end_bit,
        done_when_empty: false,
        one_part: false,
        all_on_bit_0: false,
        parts,
        pool: None,
        end_oef2: false,
    }
}

/// An effect's file: its data, its schedules and parts, its entries that are no parts (by their start and argument).
struct File {
    magic: u32,
    oef2: u32,
    table: u32,
    work_size: u32,
    layout: BitPartsLayout,
    own: &'static [(u32, u32, Own)],
}

const fn file(magic: u32, oef2: u32, table: u32, layout: BitPartsLayout) -> File {
    File { magic, oef2, table, work_size: 0x8_0000, layout, own: &[] }
}

static FILE_45: File = file(
    45,
    0x1000_5020,
    0x1005_a1f8,
    layout_of(
        &[(0x1005_a198, 1), (0x1005_a710, 2), (0x1005_a740, 1), (0x1005_a180, 1)],
        3,
        &[
            part(
                (0x1000_18b0, 0x1005_ace0),
                1,
                [0xc205_2d80, 0xbfcc_ea10, 0xc18d_ab18],
                [0, 0xffff_8d75, 0],
                0x3c17_8d50,
                Kind {
                    stands: Stands::InHand(f32::from_bits(0x3e44_96ab)),
                    again: true,
                    also: Also::Nothing,
                },
            ),
            feet((0x1000_1250, 0x1005_abd0), 13, 0x3d9c_25d0, 0, 3),
            feet((0x1000_1250, 0x1005_ac50), 13, 0x3d79_d61a, 1, 3),
            there(
                (0x1000_1470, 0x1005_ab50),
                2,
                [0xc212_8f60, 0x3e99_999a, 0xc11b_d6bf],
                [0; 3],
                0x3afe_4799,
            ),
            part(
                (0x1000_15a0, 0x1005_aad0),
                1,
                [0xc205_2d80, 0xbfcc_ea10, 0xc18d_ab18],
                [0, 0xffff_8d75, 0],
                0x3c0d_b8bb,
                Kind { stands: Stands::InHand(0.0), again: true, also: Also::Nothing },
            ),
        ],
    ),
);

static FILE_664: File = file(
    664,
    0x1000_5020,
    0x1005_a2c8,
    layout_of(
        &[(0x1005_a1a0, 9), (0x1005_a180, 1)],
        1,
        &[
            feet((0x1000_1d80, 0x1005_ab50), 13, 0x3dcc_cccd, 1, 3),
            over((0x1000_1bc0, 0x1005_af60), 3, 0x3e02_a8ca, 0, 0xbe),
            over((0x1000_1bc0, 0x1005_aee0), 3, 0x3e02_a8ca, 0, 0xba),
            once((0x1000_1810, 0x1005_add0), 4, 0x3e21_611c, (0, 0xba, 0, false)),
            once((0x1000_1810, 0x1005_ae50), 4, 0x3e21_611c, (0, 0xbe, 0, false)),
            feet((0x1000_1640, 0x1005_abd0), 5, 0x3d75_c28f, 0, 3),
            feet((0x1000_1640, 0x1005_ac50), 5, 0x3d75_c28f, 1, 3),
            feet_also((0x1000_1420, 0x1005_acd0), 13, 0x3d9c_25d0, 0, 3, Also::FadesLate),
            feet((0x1000_1420, 0x1005_ad50), 13, 0x3d4a_6ca0, 1, 3),
            over((0x1000_1250, 0x1005_afe0), 6, 0x3d11_3405, 0, 3),
        ],
    ),
);

static FILE_665: File = file(
    665,
    0x1000_5020,
    0x1005_a2a0,
    layout_of(
        &[(0x1005_a188, 9)],
        1,
        &[
            there(
                (0x1000_13b0, 0x1005_aec0),
                7,
                [0xc232_332d, 0xbc23_d70a, 0xbf07_ade2],
                [0; 3],
                0x3c7e_e2ca,
            ),
            feet((0x1000_1450, 0x1005_ac30), 5, 0x3d75_c28f, 0, 0x74),
            feet((0x1000_1610, 0x1005_ab30), 13, 0x3d63_bbc7, 1, 3),
            feet((0x1000_1610, 0x1005_abb0), 13, 0x3d71_4014, 0, 3),
            left_at((0x1000_1810, 0x1005_ad40), 7, 0x3c2d_9f0a, 0, 0x74),
            over((0x1000_18d0, 0x1005_adc0), 13, 0x3db8_51ec, 0, 7),
            once((0x1000_1a70, 0x1005_ae40), 4, 0x3e6c_2118, (0, 7, 0, true)),
            there(
                (0x1000_1250, 0x1005_acc0),
                11,
                [0x3ff4_7ac8, 0xbc23_d70a, 0xc085_c28d],
                [0, 0x4aa6, 0],
                0x3bb2_b778,
            ),
        ],
    ),
);

/// 0666's parts ahead of an element.
const fn ahead(block: u32, z: u32, scale: u32, element: i32, axis: usize) -> PartDef {
    let stands = Stands::Upright { actor: 1, element, axis, other_way: true, ahead: true };
    part(
        (0x1000_1bd0, block),
        10,
        [0, 0, z],
        [0; 3],
        scale,
        Kind { stands, again: true, also: Also::Nothing },
    )
}

static FILE_666: File = file(
    666,
    0x1000_6020,
    0x1005_b400,
    layout_of(
        &[(0x1005_b2d8, 9), (0x1005_b188, 14), (0x1005_b910, 3)],
        3,
        &[
            feet((0x1000_14a0, 0x1005_c2e0), 5, 0x3d75_c28f, 1, 3),
            feet((0x1000_14a0, 0x1005_c360), 5, 0x3d75_c28f, 0, 3),
            feet((0x1000_1250, 0x1005_bdd0), 13, 0x3d8f_5c29, 0, 3),
            feet_also((0x1000_1250, 0x1005_bd50), 13, 0x3d8f_5c29, 1, 3, Also::SizedLate(0x414, 0x3d65_6042)),
            there(
                (0x1000_1670, 0x1005_be50),
                7,
                [0xc237_c288, 0xbc23_d70a, 0x4151_9996],
                [0; 3],
                0x3c86_fc08,
            ),
            left_at((0x1000_17a0, 0x1005_c560), 7, 0x3c86_fc08, 0, 3),
            once((0x1000_1860, 0x1005_c3e0), 4, 0x3e52_e48f, (1, 6, 1, false)),
            ahead(0x1005_c1e0, 0x4000_0000, 0x3c4d_5b68, 100, 1),
            ahead(0x1005_c260, 0xc040_006d, 0x3b75_b1c8, 7, 0),
            feet((0x1000_2080, 0x1005_c660), 13, 0x3d9c_25d0, 0, 3),
            feet_also((0x1000_2080, 0x1005_c5e0), 13, 0x3d9c_25d0, 1, 3, Also::SizedLate(0x3b0, 0x3d79_d61a)),
            there(
                (0x1000_2290, 0x1005_bfd0),
                8,
                [0xc0e2_8f52, 0xbc23_d2d8, 0x3ffc_28dd],
                [0; 3],
                0x3b97_fe8f,
            ),
            there(
                (0x1000_2290, 0x1005_c050),
                9,
                [0xc0e2_8f52, 0xbc23_d2d8, 0x3ffc_28dd],
                [0; 3],
                0x3c17_fe8f,
            ),
            there(
                (0x1000_2370, 0x1005_c460),
                3,
                [0x4035_1eb0, 0xbc23_d70a, 0xc061_eb81],
                [0; 3],
                0x3e01_8ca0,
            ),
            there(
                (0x1000_2370, 0x1005_c4e0),
                3,
                [0xc088_a3d5, 0xbc23_d70a, 0x3fd5_c287],
                [0; 3],
                0x3e01_8ca0,
            ),
            there(
                (0x1000_2430, 0x1005_c0e0),
                11,
                [0xc18b_331e, 0xbc23_d70a, 0xc1a9_1eaf],
                [0, 0x7054, 0],
                0x3c01_cf78,
            ),
            there(
                (0x1000_2430, 0x1005_c160),
                11,
                [0xc146_6638, 0xbc23_d70a, 0xc1e0_51c5],
                [0xffff_fc72, 0xffff_d558, 0],
                0x3c01_cf78,
            ),
            feet((0x1000_2500, 0x1005_bf50), 13, 0x3d9c_25d0, 0, 3),
            feet((0x1000_2500, 0x1005_bed0), 13, 0x3d9c_25d0, 1, 3),
            once((0x1000_26d0, 0x1005_bcd0), 4, 0x3dd8_fc50, (1, 6, 1, false)),
        ],
    ),
);

static FILE_206: File = File {
    own: &[(0x1000_1460, 0x1009_5180, Own::BodyMotes)],
    ..file(
        206,
        0x1000_5020,
        0x1009_43e8,
        layout_of(
            &[(0x1009_4328, 5)],
            1,
            &[
                there(
                    (0x1000_18a0, 0x1009_4bd0),
                    1,
                    [0xc204_0000, 0xc190_0000, 0x41a8_0000],
                    [0; 3],
                    0x3e1f_548f,
                ),
                there(
                    (0x1000_1650, 0x1009_4d60),
                    0,
                    [0xc200_0000, 0xc1b0_0000, 0x41b8_0000],
                    [0xffff_ea00, 0, 0],
                    0x3ea8_c08b,
                ),
                there(
                    (0x1000_17b0, 0x1009_4c60),
                    2,
                    [0xc157_fff9, 0xbecc_cccd, 0xc259_3332],
                    [0; 3],
                    0x3de2_8028,
                ),
                there(
                    (0x1000_17b0, 0x1009_4ce0),
                    3,
                    [0xc10b_3325, 0xbf19_999a, 0xc294_332b],
                    [0, 0xffff_6a00, 0],
                    0x3e35_dbba,
                ),
            ],
        ),
    )
};

static FILE_669: File = File {
    work_size: 0x10_0000,
    own: &[(0x1000_1000, 0, Own::Path(0)), (0x1000_10e0, 0, Own::Path(1)), (0x1000_1640, 0, Own::PathMotes)],
    ..file(
        669,
        0x1000_6020,
        0x1007_5770,
        layout_of(
            &[(0x1007_5d90, 5)],
            1,
            &[
                part(
                    (0x1000_1810, 0x1007_6440),
                    1,
                    [0; 3],
                    [0; 3],
                    0x3e02_a8ca,
                    Kind { stands: Stands::OnPath, again: true, also: Also::Nothing },
                ),
                // (Made 0.1276 big; every update makes it 0.75.)
                there(
                    (0x1000_1b90, 0x1007_6330),
                    0,
                    [0xc130_0000, 0xc2a0_0000, 0xc0e0_0000],
                    [0; 3],
                    0x3f40_0000,
                ),
            ],
        ),
    )
};

static FILE_486: File = file(
    486,
    0x1000_4020,
    0x1003_ed48,
    BitPartsLayout {
        draw_ticking_gate: true,
        ..layout_of(
            &[(0x1003_ecf0, 1), (0x1003_ecc0, 2)],
            3,
            &[
                part(
                    (0x1000_1000, 0),
                    0,
                    [0; 3],
                    [0; 3],
                    0x3c4c_cccd,
                    Kind {
                        stands: Stands::Element {
                            actor: 0,
                            element: 0x66,
                            height: None,
                            up: f32::from_bits(0x3e4c_cccd),
                        },
                        again: false,
                        also: Also::Nothing,
                    },
                ),
                part(
                    (0x1000_11c0, 0),
                    1,
                    [0; 3],
                    [0; 3],
                    0x3d00_0000,
                    Kind { stands: Stands::AtPoint([-0.5, 0.2]), again: false, also: Also::Stays },
                ),
                part(
                    (0x1000_1360, 0),
                    2,
                    [0; 3],
                    [0; 3],
                    0x3cc0_0000,
                    Kind { stands: Stands::AtPoint([-0.2, -0.1]), again: false, also: Also::Stays },
                ),
            ],
        )
    },
);

static FILE_539: File = file(
    539,
    0x1000_4020,
    0x100a_e758,
    layout_of(
        &[(0x100a_ebb8, 2), (0x100a_e740, 1)],
        2,
        &[
            part(
                (0x1000_1000, 0x100a_f680),
                0,
                [0x4474_4000, 0xc1f8_0000, 0xc4b6_f000],
                [0, 0x8400, 0],
                0x3d80_0000,
                Kind { stands: Stands::There, again: false, also: Also::UntilSecond },
            ),
            part(
                (0x1000_1000, 0x100a_f700),
                0,
                [0x4474_4000, 0xc1f8_0000, 0xc4b6_f000],
                [0, 0x8400, 0],
                0x3d80_0000,
                Kind { stands: Stands::There, again: false, also: Also::UntilSecond },
            ),
            part(
                (0x1000_1170, 0),
                0,
                [0x4490_2000, 0xc1f0_0000, 0xc4b4_8000],
                [0; 3],
                0x3dcc_cccd,
                Kind { stands: Stands::There, again: false, also: Also::SecondGroup },
            ),
        ],
    ),
);

/// 0539's second particle group: of its second file, with a program table of its own. (The original makes it in the
/// first one's work memory, whose parts are over then.)
pub static GROUPS_539: [GroupLayout; 1] = [GroupLayout {
    oef2: 0x1003_3220,
    entry: 0,
    table: 0x100a_ec28,
    work: BIT_PARTS_WORK + 0x40_0000,
    work_size: 0x8_0000,
}];

static FILE_540: File = File {
    own: &[
        (0x1000_1030, 0, Own::Dark),
        (0x1000_1000, 0x1009_2a8c, Own::FadeActor(0x18)),
        (0x1000_1000, 0x1009_2a94, Own::FadeActor(0x1a)),
        (0x1000_1000, 0x1009_2a98, Own::FadeActor(0x1b)),
        (0x1000_1000, 0x1009_2a88, Own::FadeActor(0x17)),
    ],
    ..file(
        540,
        0x1000_5020,
        0x1009_1a18,
        layout_of(
            &[(0x1009_2198, 2), (0x1009_19c0, 1), (0x1009_18d0, 10)],
            1,
            &[
                part(
                    (0x1000_10a0, 0x1009_2560),
                    6,
                    [0x3e4c_cccd, 0xc1f3_3332, 0x430b_0000],
                    [0; 3],
                    0x3e33_cf70,
                    Kind { stands: Stands::There, again: false, also: Also::UnderCharacters },
                ),
                there(
                    (0x1000_15c0, 0x1009_28e0),
                    5,
                    [0x3e99_99dd, 0xc1eb_ff85, 0x430a_ff9f],
                    [0; 3],
                    0x3d90_94a3,
                ),
                there(
                    (0x1000_1460, 0x1009_25e0),
                    0,
                    [0xc147_ffb5, 0xc126_65bb, 0x431c_4bdd],
                    [0; 3],
                    0x3d99_999a,
                ),
                there(
                    (0x1000_1460, 0x1009_2660),
                    0,
                    [0xc107_ffe5, 0xc10c_cc5f, 0x430e_ffff],
                    [0; 3],
                    0x3d8d_4f59,
                ),
                there(
                    (0x1000_1460, 0x1009_26e0),
                    0,
                    [0x40a3_332f, 0xc131_9983, 0x431b_b329],
                    [0; 3],
                    0x3db2_2d0e,
                ),
                there(
                    (0x1000_1460, 0x1009_2760),
                    1,
                    [0xc15b_3327, 0x3fa6_6677, 0x4304_7fbe],
                    [0; 3],
                    0x3dbb_96af,
                ),
                there(
                    (0x1000_12c0, 0x1009_27e0),
                    3,
                    [0xbf4c_ccbc, 0xbfff_ffe7, 0x4307_0000],
                    [0; 3],
                    0x3dc9_ecb3,
                ),
                there(
                    (0x1000_12c0, 0x1009_2860),
                    4,
                    [0xbf4c_ccbc, 0xc20d_993e, 0x4307_0000],
                    [0; 3],
                    0x3da3_033a,
                ),
            ],
        ),
    )
};

const FALLEN: [u32; 2] = [0x1003_a4f0, 0x1003_a410];
const MIDDLE: [u32; 2] = [0x1003_96f0; 2];
const FIRST: [u32; 2] = [0x1003_9610; 2];

static FILE_661: File = File {
    own: &[(0x1000_15b0, 0, Own::Body), (0x1000_1500, 0, Own::Light), (0x1000_1670, 0, Own::Flash)],
    ..file(
        661,
        0x1000_5020,
        0x1003_9ab0,
        layout_of(
            &[
                (0x1003_a330, 7),
                (0x1003_a5d0, 7),
                (0x1003_98e0, 5),
                (0x1003_9a38, 5),
                (0x1003_a750, 6),
                (0x1003_a150, 6),
                (0x1003_9958, 6),
                (0x1003_9850, 6),
                (0x1003_a240, 5),
                (0x1003_97d0, 5),
                (0x1003_a6d8, 5),
                (0x1003_a2b8, 5),
                (0x1003_a1e0, 4),
                (0x1003_a678, 4),
            ],
            0x1c,
            &[
                staged(0x1000_1c20, 0x1003_ace0, 0, FIRST, Lies::Never),
                staged(0x1000_1b60, 0x1003_ab50, 1, MIDDLE, Lies::Never),
                staged(0x1000_1a50, 0x1003_abe0, 2, FALLEN, Lies::SideOrTurned),
                staged(0x1000_1a50, 0x1003_ac60, 2, FALLEN, Lies::SideOrTurned),
                staged(0x1000_1990, 0x1003_ace0, 3, FIRST, Lies::Never),
                staged(0x1000_18d0, 0x1003_ab50, 4, MIDDLE, Lies::Never),
                staged(0x1000_1700, 0x1003_abe0, 5, FALLEN, Lies::Side),
                staged(0x1000_1700, 0x1003_ac60, 5, FALLEN, Lies::Side),
            ],
        ),
    )
};

static FILES: [&File; 10] = [
    &FILE_45, &FILE_206, &FILE_486, &FILE_539, &FILE_540, &FILE_661, &FILE_664, &FILE_665, &FILE_666,
    &FILE_669,
];

/// Where the file keeps its data.
pub fn data(magic: u32) -> Option<Layout> {
    let f = FILES.iter().find(|f| f.magic == magic)?;
    Some(Layout { oef2: f.oef2, table: f.table, work: BIT_PARTS_WORK, work_size: f.work_size })
}

pub fn layout(magic: u32) -> Option<&'static BitPartsLayout> {
    FILES.iter().find(|f| f.magic == magic).map(|f| &f.layout)
}

fn file_of(layout: &'static BitPartsLayout) -> Option<&'static File> {
    FILES.iter().copied().find(|f| std::ptr::eq(&f.layout, layout))
}

/// The file's own job of a schedule entry (its start and argument), when it is one.
pub fn own_job(layout: &'static BitPartsLayout, start: u32, arg: u32) -> Option<Own> {
    file_of(layout)?.own.iter().find(|j| (j.0, j.1) == (start, arg)).map(|j| j.2)
}

/// A number of the master generator in 0–1 (its low 15 bits over 32767).
fn unit(h: &mut Host) -> f32 {
    (h.master_random() & 0x7fff) as f32 / 32767.0
}

/// One within ±`spread`.
fn around(h: &mut Host, spread: f32) -> f32 {
    (unit(h) - 0.5) * 2.0 * spread
}

/// A row of a matrix, made unit (0x3a0).
fn unit_row(m: &Mat, k: usize) -> [f32; 4] {
    vu0_normalize([m[4 * k], m[4 * k + 1], m[4 * k + 2], m[4 * k + 3]])
}

/// 0661's stage: the first whose bit is set and whose end bit is not (none: −1, as the file counts).
fn stage_of(bits: u32) -> i32 {
    (0..14).find(|k| bits >> (2 * k) & 3 == 1).unwrap_or(-1)
}

/// A mote's size: the least and how much more.
struct Mote {
    shape: u32,
    spread: f32,
    drift: f32,
    life: i32,
    size: [f32; 2],
    colour: [u8; 3],
}

impl Effect {
    fn event_element(&self, actor: i32, element: i32, h: &Host) -> Option<Mat> {
        let m = h.bodies.actor_body(actor).and_then(|w| h.bodies.body_element_matrix(w, element));
        if m.is_none() {
            log::error!("GAP: effect {}: actor {actor:#x}'s element {element:#x} has no matrix", self.magic);
        }
        m
    }

    /// A part started by its file's start function: what the start sets beside the placing.
    pub(super) fn event_part_start(
        &mut self,
        b: &mut BitParts,
        kind: Kind,
        def: &PartDef,
        schedule: usize,
        part: &mut Part,
        h: &mut Host,
    ) {
        if let Also::SizedLate(frame, scale) = kind.also
            && frame < b.schedules[schedule].frame
        {
            part.place[8..11].copy_from_slice(&[f32::from_bits(scale); 3]);
        }
        match kind.stands {
            Stands::ElementAtStart { actor, element, height } => {
                if let Some(m) = self.event_element(actor, element, h) {
                    part.place[0..3].copy_from_slice(&[m[12], height, m[14]]);
                }
            }
            Stands::AtPoint(_) => {
                let at = h.bodies.actor_body(0).and_then(|w| h.bodies.body_option_point(w, POINT));
                if at.is_none() {
                    log::error!("GAP: effect {}: actor 0 has no body for its option point", self.magic);
                }
                b.event.points[def.record as usize - 1] = at.unwrap_or_default();
            }
            Stands::ByStage { tables, lies } => {
                let k = stage_of(h.event_bits);
                let second = def.block != 0x1003_abe0;
                let at = tables[usize::from(second)].wrapping_add((k * 0x10) as u32);
                for (c, p) in part.place.iter_mut().take(4).enumerate() {
                    *p = self.space.f32(at + 4 * c as u32);
                }
                let turns = match (lies, k) {
                    (Lies::Side | Lies::SideOrTurned, 2..=5) => [0, 0, 0xffff_c000],
                    (Lies::SideOrTurned, 12 | 13) => [0, 0x4718, 0x4718],
                    _ => [0; 3],
                };
                for (p, t) in part.place[4..7].iter_mut().zip(turns) {
                    *p = f32::from_bits(t);
                }
            }
            _ => {}
        }
        if kind.also == Also::UnderCharacters {
            self.nine_apart(1, h);
        }
        if kind.also == Also::SecondGroup
            && let Some(m) = h.et.as_deref_mut()
        {
            // 0xe6c: the texture variant.
            m.texture_variant = 1;
        }
    }

    /// 0540: the draw situation of its nine actors.
    fn nine_apart(&mut self, situation: u8, h: &mut Host) {
        for actor in NINE {
            match h.bodies.actor_body(actor) {
                Some(worker) => self.field_asks.push(FieldAsk::DrawSituation { worker, situation }),
                None => log::error!("GAP: effect 540: actor {actor:#x} has no body to draw apart"),
            }
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.characters_apart(situation != 0);
        }
    }

    /// The frame of a part standing upright at an element (10001000 and its kin): z along the element's axis kept level,
    /// y down, x across; its place just over the ground.
    fn upright(&self, place: &[f32; 12], stands: Stands, h: &Host) -> Option<Mat> {
        let Stands::Upright { actor, element, axis, other_way, ahead } = stands else { return None };
        let m = self.event_element(actor, element, h)?;
        let [x, _, z, w] = unit_row(&m, axis);
        let way = if other_way { [-x, 0.0, -z, w] } else { [x, 0.0, z, w] };
        let z = vu0_normalize(way);
        let x = cross([0.0, 1.0, 0.0, 1.0], z);
        let y = vu0_normalize(cross(z, x));
        let x = vu0_normalize(x);
        let mut f = [
            x[0],
            x[1],
            x[2],
            0.0,
            y[0],
            y[1],
            y[2],
            0.0,
            z[0],
            z[1],
            z[2],
            0.0,
            m[12],
            OVER_GROUND,
            m[14],
            m[15],
        ];
        if ahead {
            let at = apply4(&f, [place[0], place[1], place[2], place[3]]);
            f[12..].copy_from_slice(&at);
        }
        Some(mul(&f, &sized(place[8])))
    }

    /// 0045's part in actor 1's hand: the element's unit axes, turned on, its place a little off the element.
    fn in_hand(&self, place: &[f32; 12], turn: f32, h: &Host) -> Option<Mat> {
        let mut m = self.event_element(1, HAND, h)?;
        for k in 0..3 {
            let row = unit_row(&m, k);
            m[4 * k..4 * k + 4].copy_from_slice(&row);
        }
        let mut f = if turn == 0.0 { m } else { mul(&m, &rot_x(&IDENTITY, turn)) };
        f[12..].copy_from_slice(&apply4(&m, IN_HAND));
        Some(mul(&f, &sized(place[8])))
    }

    /// A part's update: where it stands, its matrices, its step with the own flag; whether it goes on.
    pub(super) fn event_part_update(&mut self, b: &mut BitParts, p: usize, kind: Kind, h: &mut Host) -> bool {
        let def = b.layout.parts[p];
        let k = b.slot(p);
        let mut part = b.parts[k];
        if kind.also == Also::FadesLate && 0xb90 < b.schedules[0].frame as i32 {
            let alpha = (part.colour[3] as i16).wrapping_sub(0x199);
            part.colour[3] = alpha as u16;
            if alpha < 1 {
                b.parts[k] = part;
                return false;
            }
        }
        if kind.also == Also::UnderCharacters {
            self.render.push(RenderCall::DepthClear(1.0));
            if let Some(m) = h.et.as_deref_mut() {
                m.characters_apart(true);
            }
        }
        let frame = match kind.stands {
            Stands::There | Stands::ElementAtStart { .. } | Stands::ByStage { .. } => None,
            Stands::Element { actor, element, height, up } => {
                if let Some(m) = self.event_element(actor, element, h) {
                    part.place[0..3].copy_from_slice(&[m[12], height.unwrap_or(m[13] - up), m[14]]);
                }
                None
            }
            Stands::AtPoint([first, then]) => {
                let at = b.event.points[def.record as usize - 1];
                part.place[0..3].copy_from_slice(&[at[0], (at[1] + first) + then, at[2] + 1.0]);
                None
            }
            Stands::OnPath => {
                part.place[0..4].copy_from_slice(&b.event.path);
                None
            }
            Stands::Upright { .. } => self.upright(&part.place, kind.stands, h),
            Stands::InHand(turn) => self.in_hand(&part.place, turn, h),
        };
        self.world = h.view;
        self.frame = frame.unwrap_or_else(|| place_frame(&part.place));
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        if kind.also == Also::UnderCharacters {
            self.render.push(RenderCall::Situation(1));
        }
        if done && kind.again {
            self.run_part(h, false, &mut part, |r, part| part.free(r));
            let (place, group) = (part.place, self.group);
            self.run_part(h, true, &mut part, |r, part| {
                let record = r.m.u32(r.m.u32(group + 0x10) + 4 * def.record);
                *part = Part::start(r, 0x1000, record);
            });
            part.place = place;
        }
        b.parts[k] = part;
        match kind.also {
            Also::UntilSecond => !done && b.schedules[1].frame != 0x1f,
            Also::Stays => true,
            _ => !done || kind.again,
        }
    }

    /// What a part's end does beside freeing it.
    pub(super) fn event_part_end(&mut self, kind: Kind, h: &mut Host) {
        if kind.also == Also::UnderCharacters {
            self.nine_apart(0, h);
        }
    }

    pub(super) fn event_job_start(&mut self, b: &mut BitParts, own: Own, h: &mut Host) {
        match own {
            Own::BodyMotes | Own::PathMotes => b.sparks = vec![Spark::default(); 500],
            Own::Path(n) => {
                let (points, tables) = PATHS[n];
                crate::et::ops::spline_tables(&mut self.space, tables, points, PATH_POINTS);
                b.event.along[n] = 0.0;
            }
            Own::Dark => self.field_asks.push(FieldAsk::DisplayFlags { on: false, flags: 1 }),
            Own::FadeActor(actor) => match h.bodies.actor_body(actor) {
                Some(worker) => {
                    self.field_asks.push(FieldAsk::Transparency { worker, to: 0.0, frames: 20 });
                }
                None => log::error!("GAP: effect 540: actor {actor:#x} has no body to fade"),
            },
            Own::Flash => {
                b.event.count = 0x80;
                self.field_asks.push(FieldAsk::Flash { rgb: [0xdc, 0xf2, 0xff], frames: 0x2c });
            }
            Own::Body | Own::Light => {}
        }
    }

    /// An own job's update; whether it goes on.
    pub(super) fn event_job_update(&mut self, b: &mut BitParts, own: Own, h: &mut Host) -> bool {
        match own {
            Own::BodyMotes => self.body_motes(b, h),
            Own::PathMotes => {
                self.path_motes(b, h);
                true
            }
            Own::Path(n) => {
                let (points, tables) = PATHS[n];
                let along = b.event.along[n];
                let at = crate::et::ops::spline_point(&self.space, along, points, tables, PATH_POINTS);
                b.event.path[0..3].copy_from_slice(&at);
                let along = along + f32::from_bits(PATH_STEPS[n]);
                b.event.along[n] = along;
                along <= 1.0
            }
            Own::Dark | Own::FadeActor(_) => true,
            Own::Body => self.body_among_effects(h),
            Own::Flash => {
                b.event.count = (b.event.count - 2).clamp(0, 0x80);
                b.event.count != 0
            }
            Own::Light => {
                self.light_over_body(b, h);
                true
            }
        }
    }

    pub(super) fn event_job_end(&mut self, own: Own, h: &mut Host) {
        match own {
            Own::Dark => self.field_asks.push(FieldAsk::DisplayFlags { on: true, flags: 1 }),
            Own::Light => {
                if let Some(worker) = h.bodies.actor_body(LIT) {
                    self.field_asks.push(FieldAsk::CalcNorm { worker, on: false });
                }
            }
            _ => {}
        }
    }

    /// A mote of the pool near `at`, when one is free.
    fn event_mote(&mut self, b: &mut BitParts, h: &mut Host, at: [f32; 3], mote: &Mote) {
        let Some(i) = b.sparks.iter().position(|s| !s.live) else { return };
        let mut place = [0.0, 0.0, 0.0, 1.0];
        for (p, at) in place.iter_mut().zip(at) {
            *p = around(h, mote.spread) + at;
        }
        let mut velocity = [0.0; 4];
        for v in &mut velocity[0..3] {
            *v = around(h, mote.drift);
        }
        let angle = radians(unit(h) * 360.0);
        let size = unit(h) * mote.size[1] + mote.size[0];
        b.sparks[i] = Spark {
            live: true,
            place,
            velocity,
            life: mote.life,
            left: mote.life,
            // (Its alpha is what it has left of its life.)
            flags: 2,
            shape: mote.shape,
            frame: 0,
            frame_time: self.space.u16(mote.shape + 0x12) as i16,
            size,
            angle,
            colour: mote.colour,
            alpha: 1.0,
        };
    }

    /// 0206's 100014f0: while its schedule is before frame 0x168, two motes a frame at an element of actor 0x15's body taken at
    /// random, and every fifth frame a big blue one; over once none is left.
    fn body_motes(&mut self, b: &mut BitParts, h: &mut Host) -> bool {
        let element = match self.reel_unit(h, 152.0) as i32 {
            0 => 1,
            0x98 => 0x97,
            e => e,
        };
        let at = self.event_element(0x15, element, h).map_or([0.0; 3], |m| [m[12], m[13], m[14]]);
        let frame = b.schedules[0].frame;
        if frame < 0x168 {
            let shape = |n| relocate::oef2_get(&self.space, self.layout.oef2, 4, n);
            let small = Mote {
                shape: shape(1),
                spread: 1.0,
                drift: 0.025,
                life: 0x33,
                size: [0.00792, 0.00088],
                colour: [0x80; 3],
            };
            let big = Mote {
                shape: shape(0),
                spread: 1.0,
                drift: 0.09,
                life: 0x1a,
                size: [0.113_398_2, 0.012_599_801],
                colour: [0x4b, 0x81, 0xcf],
            };
            for _ in 0..2 {
                self.event_mote(b, h, at, &small);
            }
            if frame.is_multiple_of(5) {
                let free = b.sparks.iter().any(|s| !s.live);
                self.event_mote(b, h, at, &big);
                if free {
                    // (One number more, not used.)
                    h.master_random();
                }
            }
        }
        self.sparks_step(&mut b.sparks, None);
        self.sparks_draw(&mut b.sparks, &*h);
        b.sparks.iter().any(|s| s.live)
    }

    /// 0669's 100016d0: red motes and grey ones where its path is.
    fn path_motes(&mut self, b: &mut BitParts, h: &mut Host) {
        let at = [b.event.path[0], b.event.path[1], b.event.path[2]];
        let kinds = [
            Mote {
                shape: relocate::oef2_get(&self.space, self.layout.oef2, 4, 0),
                spread: 10.0,
                drift: 0.5,
                life: 0x20,
                size: [0.151_196_4, 0.016_799_6],
                colour: [0xff, 0x20, 0x20],
            },
            Mote {
                shape: relocate::oef2_get(&self.space, self.layout.oef2, 4, 1),
                spread: 10.0,
                drift: 0.5,
                life: 0x20,
                size: [0.132_298_2, 0.014_699_801],
                colour: [0x80; 3],
            },
        ];
        for (n, mote) in kinds.iter().enumerate() {
            for _ in 0..self.space.f32(PATH_MOTES[n]).clamp(1.0, 50.0) as i32 {
                self.event_mote(b, h, at, mote);
            }
        }
        self.sparks_step(&mut b.sparks, None);
        self.sparks_draw(&mut b.sparks, &*h);
    }

    /// 0661's 100015e0: the body shown, drawn here among the effects (0xe8c with flag 0) and not in the scene (0xe68).
    fn body_among_effects(&mut self, h: &mut Host) -> bool {
        let Some(worker) = h.bodies.actor_body(LIT) else { return false };
        self.field_asks.push(FieldAsk::DrawnByEffects { worker });
        if let Some(world) = h.bodies.body_root_matrix(worker) {
            let matrix = mul(&world, &sized(1000.0));
            self.render.push(RenderCall::BodyCopy(Box::new(BodyCopyDraw {
                body: worker,
                thing: 0,
                matrix,
                alpha: 1.0,
                depth_only: false,
                parts: false,
                cut: None,
            })));
        }
        true
    }

    /// 0661's 10001000: the file's texture running over the body (0xdbc: its specular slot of mode 0), white, its
    /// strength a half.
    fn light_over_body(&mut self, b: &mut BitParts, h: &mut Host) {
        let at = b.event.scroll;
        b.event.scroll = at.wrapping_add(LIGHT_SCROLL);
        let Some(body) = h.bodies.actor_body(LIT) else { return };
        let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, LIGHT_TEXTURE);
        let texture = super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4));
        let (w, h) = (texture.width, texture.height);
        self.render.push(RenderCall::Specular(Box::new(SpecularDraw {
            last: true,
            body,
            mode: 0,
            texture,
            parameters: SpecularParameters {
                uv_offset: [crate::et::own::scroll(at, w), 0.0],
                float1: 1.0,
                matrix: sized(f32::from_bits(0x3a83_126f)),
                vector1: Some([255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 0.5]),
                vector2: [w as f32, h as f32, 1.0, 0.0],
                lit: None,
            },
        })));
    }

    /// The draws whose event bits are not one a schedule; the end's signal. None: the shape's own (bit n: schedule n).
    pub(super) fn event_draw(&mut self, b: &mut BitParts, h: &mut Host) -> Option<Signals> {
        let bits = h.event_bits;
        let set = |n: u32| bits & (1 << n) != 0;
        let mut done = false;
        match self.magic {
            45 => {
                if set(0) {
                    self.schedule_step(b, 0, h);
                    self.schedule_step(b, 1, h);
                }
                if set(4) {
                    self.schedule_step(b, 2, h);
                }
                if set(1) {
                    self.schedule_end(b, 0, h);
                }
                if set(2) {
                    self.schedule_step(b, 3, h);
                }
                if set(3) {
                    self.schedule_end(b, 3, h);
                    self.schedule_end(b, 1, h);
                    done = true;
                }
            }
            486 => {
                for i in 0..2 {
                    if set(i as u32 + 1) {
                        self.schedule_step(b, i, h);
                    }
                }
                if set(3) {
                    self.schedule_end(b, 0, h);
                    self.schedule_end(b, 1, h);
                    done = true;
                }
            }
            540 => {
                b.event.at_end |= set(3);
                if set(3) {
                    self.schedule_step(b, 1, h);
                }
                if set(2) {
                    self.schedule_step(b, 2, h);
                }
                if set(1) {
                    for i in 0..3 {
                        self.schedule_end(b, i, h);
                    }
                    done = true;
                } else if b.event.at_end {
                    // (10001080, a frame-final callback of the first list: after every other effect's draw.)
                    self.schedule_step(b, 0, h);
                }
            }
            661 => {
                for k in 0..14 {
                    if set(2 * k as u32) && !b.event.over[k] {
                        self.schedule_step(b, k, h);
                    }
                }
                for k in 0..14 {
                    if set(2 * k as u32 + 1) && !b.event.over[k] {
                        self.schedule_end(b, k, h);
                        b.event.over[k] = true;
                    }
                }
                done = set(0x1c);
            }
            664 => {
                if set(0) {
                    self.schedule_step(b, 0, h);
                }
                if set(2) {
                    self.schedule_step(b, 1, h);
                }
                if set(1) {
                    self.schedule_end(b, 0, h);
                    self.schedule_end(b, 1, h);
                    done = true;
                }
            }
            666 => {
                if set(0) {
                    self.schedule_step(b, 0, h);
                }
                for i in 1..3 {
                    if set(i as u32) {
                        self.schedule_end(b, i - 1, h);
                        self.schedule_step(b, i, h);
                    }
                }
                if set(3) {
                    self.schedule_end(b, 2, h);
                    done = true;
                }
            }
            _ => return None,
        }
        Some(Signals { done, ..Signals::default() })
    }
}

/// The matrix that sizes by `s` on each axis.
fn sized(s: f32) -> Mat {
    let mut m = IDENTITY;
    for k in [0, 5, 10] {
        m[k] = s;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every schedule entry of every file is a part or a job; every program is ported.
    #[test]
    fn the_schedules_hold_nothing_unknown() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for f in FILES {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{:04}.dll", f.magic)).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(f.magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{}: {:?}", f.magic, e.missing);
            let b = e.bit_parts.as_ref().unwrap();
            for (s, &(table, _)) in b.schedules.iter().zip(f.layout.schedules) {
                for (i, (entry, _)) in s.entries.iter().enumerate() {
                    let start = e.space.u32(table + 0x18 * i as u32 + 8);
                    assert!(entry.job.is_some(), "{} schedule {table:#x} entry {i}: {start:#x}", f.magic);
                }
            }
            // (Each part's record is one of its group's.)
            for d in f.layout.parts {
                let second = matches!(d.update, Update::Event(k) if k.also == Also::SecondGroup);
                let group = if second { e.more_groups[0].group } else { e.group };
                let record = e.space.u32(e.space.u32(group + 0x10) + 4 * d.record);
                assert_ne!(record, 0, "{} part {:#x}", f.magic, d.start);
            }
        }
    }

    #[test]
    fn the_stage_is_the_first_begun_and_not_over() {
        assert_eq!(stage_of(0), -1);
        assert_eq!(stage_of(0b01), 0);
        assert_eq!(stage_of(0b0111), 1);
        assert_eq!(stage_of(1 << 26 | 0b11), 13);
    }
}
