//! The "Ego" effect toolkit: the C++ class library 116 battle effect files are built on (Fire's family), with
//! the original's memory layout. Every object lives at its file's own address; the classes are the files' own
//! (each object's +0 is its class descriptor, [`super::ego_layouts`]).
//!
//! - A node (EgoNode, EgoCtrl and every value class): +4 / +8 its siblings, +0xc / +0x10 its children (the list
//!   head is the node itself; +0x10 the child added last), +0x14 its parent, +0x18 its child count, +0x1a the
//!   frame it last ran, +0x1b (EgoCtrl) stops while the frames are held.
//! - The library runs a node once per frame with a walker {node, frame, ran}: its children first (the newest
//!   first), then its own value when they ran ([`Ctx::children_first`]). Vectors keep their value at +0x1c,
//!   matrices their world matrix at +0x9c (their turn at +0xdc, their place at +0xcc).
//! - Tasks (EgoTaskTag's list): each frame every task's job runs (a function of its file) until it removes itself.
//! - Parts (EgoNdPart): a particle part at +0x60 placed by a matrix node (+0x4c), stepped with the own flag up.
//! - Sounds (EgoSe): one of the file's sounds, started after a delay and then moved with its place.
//! - Lights (EgoBgAmb, EgoBgVal): ramps of the scene's ambient light and colour (put back at their end).

use super::driver::{Effect, Host};
use super::{Part, Space, relocate};
use crate::chr::elements::{Mat, apply4, mul};

/// The toolkit's classes (the names the files give them, "Ego" dropped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    AddIVec,
    AddVec,
    AncBld,
    BgAmb,
    BgVal,
    BgValL,
    BoneMat,
    BonePos,
    Bs2,
    Cam,
    CamMat,
    Camera,
    Chr,
    ChrAng,
    ChrDraw,
    ChrMat,
    ChrMat2,
    ChrOvr,
    ChrPos,
    ChrPos2,
    ChrScl,
    Chrs,
    CirLine,
    CirPos,
    Ctrl,
    DttTail,
    /// The screen blurs some summon files draw ("Egd": the draw classes; their GS packets are the renderer's).
    EgdBlur,
    EgdBlur2,
    FixMat,
    Flash,
    G,
    GoTgt,
    GrpPos,
    IVec,
    LinePos,
    ListItm,
    ListTag,
    LookAng,
    Lzr,
    LzrMv,
    Mat,
    MovMat,
    MoveVec,
    MulVec,
    NdCloss,
    NdPart,
    NdPartL,
    Node,
    OfsIVec,
    OfsVec,
    Omd,
    Optpos,
    OvrMat,
    Ring,
    RingStk,
    RtPos,
    RtPos2,
    Se,
    Shake,
    SpinAng,
    SpinVec,
    StdMat,
    Stk,
    SumVec,
    TailSpr,
    Task,
    TaskItm,
    TaskTag,
    Tbl,
    Tgts,
    ThCst,
    ThLine,
    ThTgt,
    TrwGdHit,
    Vec,
    VecGdHit,
    VecRingStk,
    VecStk,
    VecThrow,
    WotPart,
}

/// A node's fields.
pub mod node {
    pub const CLASS: u32 = 0;
    pub const PREV: u32 = 4;
    pub const NEXT: u32 = 8;
    pub const FIRST: u32 = 0xc;
    pub const LAST: u32 = 0x10;
    pub const PARENT: u32 = 0x14;
    pub const COUNT: u32 = 0x18;
    pub const FRAME: u32 = 0x1a;
    pub const HELD: u32 = 0x1b;
    /// A vector's value (four floats or ints).
    pub const VALUE: u32 = 0x1c;
}

/// A matrix node's fields (EgoStdMat, EgoChrMat, EgoBoneMat).
pub mod mat {
    /// Its rows, scaled (+0x1c, +0x2c, +0x3c) and its place (+0x4c).
    pub const ROWS: u32 = 0x1c;
    pub const PLACE: u32 = 0x4c;
    /// Its turn alone.
    pub const TURN: u32 = 0x5c;
    /// Its world matrix, its turn in the world and the world place (the world matrix's last row).
    pub const WORLD: u32 = 0x9c;
    pub const WORLD_PLACE: u32 = 0xcc;
    pub const WORLD_TURN: u32 = 0xdc;
    /// Its angles (three ints) and its scale (four floats), the parent's added.
    pub const ANGLES: u32 = 0x11c;
    pub const SCALE: u32 = 0x12c;
    pub const PARENT: u32 = 0x128;
    pub const PLACE_NODE: u32 = 0x13c;
    pub const SCALE_NODE: u32 = 0x140;
    pub const ANGLE_NODE: u32 = 0x144;
    pub const ORDER: u32 = 0x148;
    /// EgoBoneMat: the character and its element.
    pub const HANDLE: u32 = 0x14c;
    pub const ELEMENT: u32 = 0x150;
}

/// A walker: the node it is on, the frame it runs, whether the node ran.
#[derive(Debug, Clone, Copy)]
pub struct W {
    pub node: u32,
    pub frame: u8,
    pub ran: bool,
}

/// An Ego file: its classes, its globals, its own code.
#[derive(Debug, Clone, Copy)]
pub struct EgoLayout {
    pub magic: u32,
    pub classes: &'static [(u32, Class)],
    pub file: EgoFile,
    pub dll: Dll,
}

impl PartialEq for EgoLayout {
    fn eq(&self, other: &Self) -> bool {
        self.magic == other.magic
    }
}
impl Eq for EgoLayout {}

/// A file's globals (generated in [`super::ego_layouts`] from the code it shares with Fire and its start's calls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EgoFile {
    pub oef2: u32,
    pub table: u32,
    pub env: u32,
    pub heap: u32,
    pub heap_size: u32,
    /// The particle group (OEF2 kind 8 entry) and the stream cue (kind 6 entry; u32::MAX none).
    pub group: u32,
    pub stream: u32,
    /// The task tag (its list head at +4, its flags at +0x10) and the two node roots.
    pub tag: u32,
    pub roots: [u32; 2],
    /// The parts' place matrix (an EgoStdMat run each frame before the roots).
    pub parts_mat: u32,
    /// The frame counter, the held flag (the frames not running), the ready state, the id.
    pub frame: u32,
    pub held: u32,
    pub state: u32,
    pub id: u32,
    /// The view and screen matrices kept (and a copy of the view).
    pub screen: u32,
    pub view: u32,
    pub view_copy: u32,
    /// The fog limit kept (0xc58) to be put back; the light level last set (four floats); the light blocks the
    /// colour ramps' set-up sets to 1 (three of four floats; 0: none).
    pub fog: u32,
    pub light: u32,
    pub lights: [u32; 3],
    /// The parts' matrix's place, angle and scale nodes.
    pub parts_place: u32,
    pub parts_angles: u32,
    pub parts_scale: u32,
    /// The targets (the attacker, their count, their slots, their battle places, the attacker's ground; 0 for a
    /// file that keeps none).
    pub attacker: u32,
    pub target_count: u32,
    pub targets: u32,
    pub places: u32,
    pub ground: u32,
    /// A task file's task and its job (0: not one).
    pub task: u32,
    pub job: u32,
}

/// The files whose run entry waits for the attacker's second motion once it has said the effect ready (0x38c after 0x388 with
/// 1); every other says so with 0 and goes on at once.
#[rustfmt::skip]
const EGO_WAITS: [u32; 64] = [
    3, 4, 5, 6, 7, 8, 42, 70, 76, 77, 78, 79, 80, 81, 82, 83, 86, 87, 88, 89, 90, 91, 94, 95, 96, 97, 106, 144, 146, 150, 310, 330,
    332, 333, 342, 379, 398, 399, 400, 401, 402, 404, 405, 424, 426, 427, 428, 459, 478, 570, 597, 603, 618, 620, 621, 674, 676,
    677, 678, 679, 682, 683, 684, 685,
];

/// Whether an Ego file's effect waits to be let go (MsEffectReady with 1).
pub(super) fn waits(magic: u32) -> bool {
    EGO_WAITS.contains(&magic)
}

/// Where the target lists the engine gives (MsGetTargetList: the record's +0xd40) live: 0x20 bytes a slot.
pub const TARGET_LISTS: u32 = 0x7e90_0000;

/// The files whose own code is ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dll {
    /// 0076 Fire, 0077 Blizzard (the same code).
    Fire,
    /// One part at the first target (0078, 0079 Thunder; 0080, 0081 Water).
    Strike,
    /// One part at the first target turned as it is, the scene's colours down (0082, 0083, 0086 to 0091, 0094 to 0097).
    Element,
    /// A file whose start adds one task (the job its own; 0405's shape).
    Task,
    /// 0178: the attacker turns to the first target, plays its motion 0xb2 and throws a model at it.
    Throw,
    /// 0042 (Luca, an event effect): a body carried up out of the ground before the actor on the effect's own
    /// matrix, four models trailing about it, the camera driven by the effect's script.
    RisingSummon,
    /// 0374 (Baaj, an event effect): actor 0 falling into the water (see [`super::event_effects_bjyt`]).
    WaterPlunge,
    /// 0297 (kino0300, an event effect): a body turns to stone (see [`super::stone_body`]).
    StoneBody,
    /// 0388 (mtgz0200) and 0389 (mcfr0300), event effects: a foe's end (see [`super::ego_events`]).
    FoeEnd,
    /// 0150 Energy Ray and its short version 0603 (see [`super::energy_ray`]).
    EnergyRay,
    /// 0533, 0152 and 0601 (see [`super::anima_summon`]).
    AnimaSummon,
    /// 0445 (see [`super::ultima_fury`]).
    UltimaFury,
    /// 0070, 0570 and 0597 (see [`super::ixion_summon`]).
    IxionSummon,
    JechtShot,
    /// 0155, 0609, 0164 and 0613 (see [`super::thors_hammer`]).
    ThorsHammer,
    /// 0106 (see [`super::ultima`]).
    Ultima,
}

/// The ported files.
pub fn layout(magic: u32) -> Option<(EgoLayout, super::driver::Layout)> {
    let classes = super::ego_layouts::EGO_FILES.iter().find(|f| f.0 == magic)?.1;
    let file = match magic {
        42 => super::ego_files::RISING_FILE,
        150 => super::energy_ray::FILE,
        70 => super::ixion_summon::FILE,
        570 => super::ixion_summon::FOES_FILE,
        597 => super::ixion_summon::SHORT_FILE,
        155 | 164 | 609 | 613 => super::thors_hammer::file(magic),
        533 => super::anima_summon::FILE,
        577 => super::jecht_shot::FILE,
        152 => super::anima_summon::PLAYER_FILE,
        601 => super::anima_summon::SHORT_FILE,
        603 => super::energy_ray::SHORT_FILE,
        106 => {
            let row = super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?;
            super::ultima::file(row)
        }
        445 => {
            let row = super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?;
            super::ultima_fury::file(row)
        }
        420 => {
            let row = |m| super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == m)?.1;
            super::ego_files::seed_cannon_file(row(420)?, row(178)?)
        }
        342 => super::ego_moves::ELEMENTAL_SHIFT_FILE,
        426 => super::ego_moves::VITALITY_FILE,
        // (Its start adds the task itself, in the shape the scan does not know.)
        343 => EgoFile {
            task: super::ego_events::SPHERIMORPH_TASK,
            job: super::ego_events::SPHERIMORPH_JOB,
            ..super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?
        },
        493 => super::ego_files::fire_fury_file(
            super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?,
        ),
        411 | 674 => super::ego_files::fira_fury_file(
            super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?,
        ),
        _ => {
            let row = super::ego_layouts::EGO_GLOBALS.iter().find(|f| f.0 == magic)?.1?;
            match super::ego_foes::task_of(magic).or_else(|| super::ego_moves::task_of(magic)) {
                Some((task, job)) => EgoFile { task, job, ..row },
                None => row,
            }
        }
    };
    let dll = match magic {
        42 => Dll::RisingSummon,
        374 => Dll::WaterPlunge,
        297 => Dll::StoneBody,
        388 | 389 => Dll::FoeEnd,
        150 | 603 => Dll::EnergyRay,
        70 | 570 | 597 => Dll::IxionSummon,
        155 | 164 | 609 | 613 => Dll::ThorsHammer,
        152 | 533 | 601 => Dll::AnimaSummon,
        106 => Dll::Ultima,
        577 => Dll::JechtShot,
        445 => Dll::UltimaFury,
        76 | 77 => Dll::Fire,
        78..=81 => Dll::Strike,
        178 | 420 => Dll::Throw,
        m if super::ego_files::is_element(m) => Dll::Element,
        // A task file whose job is ported.
        _ if file.task != 0
            && (super::ego_files::burst_a_values(magic).is_some()
                || super::ego_files::burst_b_values(magic).is_some()
                || super::ego_files::burst_c_values(magic).is_some()
                || super::ego_files::burst_d_values(magic).is_some()
                || super::ego_files::burst_e_values(magic).is_some()
                || super::ego_files::burst_f_values(magic).is_some()
                || super::ego_files::burst_g_values(magic).is_some()
                || super::ego_files::burst_h_values(magic).is_some()
                || super::ego_files::burst_i_values(magic).is_some()
                || super::ego_files::burst_j_values(magic).is_some()
                || super::ego_files::hits_values(magic).is_some()
                || super::ego_files::own_job(magic)) =>
        {
            Dll::Task
        }
        _ => return None,
    };
    Some((
        EgoLayout { magic, classes, file, dll },
        super::driver::Layout {
            oef2: file.oef2,
            table: file.table,
            work: file.heap,
            work_size: file.heap_size,
        },
    ))
}

/// The toolkit's state beside the file's memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Ego {
    pub layout: EgoLayout,
    /// The classes and engine calls reported as gaps (once each).
    pub gaps: Vec<String>,
    /// The particle group the start bound.
    pub group: u32,
    /// The bodies an origin matrix of the file's memory draws (Ch_SetOrgMatrix's pointer): body, matrix.
    pub orgs: Vec<(u32, u32)>,
    /// The mesh Energy Ray's beam meets (a big body's).
    pub hit_mesh: Option<Box<super::energy_ray::HitMesh>>,
    /// Where the render calls of the frame's end start, when some of its parts are drawn there.
    pub finals_from: Option<usize>,
}

impl Ego {
    pub fn new(layout: EgoLayout) -> Ego {
        Ego { layout, gaps: Vec::new(), group: 0, orgs: Vec::new(), hit_mesh: None, finals_from: None }
    }
}

/// What the toolkit works with: the effect (its space and runtime), the toolkit's state, the engine.
#[derive(Debug)]
pub struct Ctx<'a, 'b, 'c> {
    pub e: &'a mut Effect,
    pub eg: &'a mut Ego,
    pub h: &'b mut Host<'c>,
}

/// The single-precision 4×4 product the files' rotation builders inline (row `i` of `a` by column `j` of `b`,
/// summed in order; matrices row-major as in memory).
fn mul_f32(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|n| {
        let (i, j) = (n / 4, n % 4);
        ((a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j]) + a[i * 4 + 2] * b[8 + j]) + a[i * 4 + 3] * b[12 + j]
    })
}

/// The turns about X, Y and Z by the engine's sine table (0x10000 a turn).
fn turn_x(a: u32) -> Mat {
    let (s, c) = sin_cos(a);
    [1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn turn_y(a: u32) -> Mat {
    let (s, c) = sin_cos(a);
    [c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn turn_z(a: u32) -> Mat {
    let (s, c) = sin_cos(a);
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn sin_cos(a: u32) -> (f32, f32) {
    let t = crate::traced_tables::sine();
    (t[(a >> 4 & 0xfff) as usize], t[(a.wrapping_add(0x4000) >> 4 & 0xfff) as usize])
}

/// The heading of a ground direction (10001490 in 0202): from its x and z by the C runtime's atan (double,
/// rounded to single) in the quadrant of their signs; x = 0: ±π/2 by z (z = 0 too: 2π); z = 0: 0 for x > 0,
/// else π.
pub fn heading_of(v: [f32; 4]) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (x, z) = (v[0], v[2]);
    let p = x * z;
    if 0.0 < p {
        let base = if x > 0.0 { 0.0 } else { -PI };
        return (f64::from(z / x).atan() as f32) + base;
    }
    if p < 0.0 {
        let base = if z > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        return base - (f64::from(x / z).atan() as f32);
    }
    if x == 0.0 {
        if z == 0.0 {
            return std::f32::consts::TAU;
        }
        return if z > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
    }
    if x > 0.0 { 0.0 } else { PI }
}

/// The rotation builders by a matrix node's order byte (DAT 10009458's table): 0 Z·Y·X, 1 X·Y·Z, 2 Z·X·Y,
/// 3 X·Z·Y, 4 Y·Z·X, multiplied left to right.
pub fn turn(order: u8, angles: [u32; 3]) -> Option<Mat> {
    let [x, y, z] = [turn_x(angles[0]), turn_y(angles[1]), turn_z(angles[2])];
    let (a, b, c) = match order {
        0 => (z, y, x),
        1 => (x, y, z),
        2 => (z, x, y),
        3 => (x, z, y),
        4 => (y, z, x),
        _ => return None,
    };
    Some(mul_f32(&mul_f32(&a, &b), &c))
}

fn scale4(v: [f32; 4], k: f32) -> [f32; 4] {
    [k * v[0], v[1] * k, v[2] * k, k * v[3]]
}

pub(super) fn add4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + b[i])
}

pub(super) fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn mul4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| a[i] * b[i])
}

/// A part from its record in the file's memory (the original's layout).
fn part_load(m: &Space, p: u32) -> Part {
    let mut part = Part {
        status: m.u32(p),
        length: m.u32(p + 4),
        time: m.u32(p + 8) as i32,
        prev: m.u32(p + 0xc) as i32,
        step: m.u32(p + 0x10) as i32,
        programs: (m.u32(p + 0x14), m.u32(p + 0x34)),
        subs: (m.u32(p + 0x18), m.u32(p + 0x38)),
        until_empty: m.u8(p + 0x1c) != 0,
        drained: m.u8(p + 0x1d) != 0,
        objects: m.u32(p + 0x30),
        slots: m.u32(p + 0x3c),
        ..Part::default()
    };
    for k in 0..12 {
        part.place[k] = m.f32(p + 0x40 + 4 * k as u32);
    }
    for k in 0..4 {
        part.colour[k] = m.u16(p + 0x70 + 2 * k as u32);
    }
    part.word = m.u32(p + 0x78);
    part
}

fn part_store(m: &mut Space, p: u32, part: &Part) {
    m.set_u32(p, part.status);
    m.set_u32(p + 4, part.length);
    m.set_u32(p + 8, part.time as u32);
    m.set_u32(p + 0xc, part.prev as u32);
    m.set_u32(p + 0x10, part.step as u32);
    m.set_u32(p + 0x14, part.programs.0);
    m.set_u32(p + 0x34, part.programs.1);
    m.set_u32(p + 0x18, part.subs.0);
    m.set_u32(p + 0x38, part.subs.1);
    m.set_u8(p + 0x1c, u8::from(part.until_empty));
    m.set_u8(p + 0x1d, u8::from(part.drained));
    m.set_u32(p + 0x30, part.objects);
    m.set_u32(p + 0x3c, part.slots);
    for k in 0..12 {
        m.set_f32(p + 0x40 + 4 * k as u32, part.place[k]);
    }
    for k in 0..4 {
        m.set_u16(p + 0x70 + 2 * k as u32, part.colour[k]);
    }
    m.set_u32(p + 0x78, part.word);
}

impl Ctx<'_, '_, '_> {
    pub fn u8(&self, at: u32) -> u8 {
        self.e.space.u8(at)
    }
    pub fn set_u8(&mut self, at: u32, v: u8) {
        self.e.space.set_u8(at, v);
    }
    pub fn u16(&self, at: u32) -> u16 {
        self.e.space.u16(at)
    }
    pub fn set_u16(&mut self, at: u32, v: u16) {
        self.e.space.set_u16(at, v);
    }
    pub fn u32(&self, at: u32) -> u32 {
        self.e.space.u32(at)
    }
    pub fn set_u32(&mut self, at: u32, v: u32) {
        self.e.space.set_u32(at, v);
    }
    pub fn f32(&self, at: u32) -> f32 {
        self.e.space.f32(at)
    }
    pub fn set_f32(&mut self, at: u32, v: f32) {
        self.e.space.set_f32(at, v);
    }
    pub fn vec(&self, at: u32) -> [f32; 4] {
        std::array::from_fn(|i| self.f32(at + 4 * i as u32))
    }
    pub fn set_vec(&mut self, at: u32, v: [f32; 4]) {
        for (i, x) in v.iter().enumerate() {
            self.set_f32(at + 4 * i as u32, *x);
        }
    }
    pub fn ints(&self, at: u32) -> [u32; 4] {
        std::array::from_fn(|i| self.u32(at + 4 * i as u32))
    }
    pub fn set_ints(&mut self, at: u32, v: [u32; 4]) {
        for (i, x) in v.iter().enumerate() {
            self.set_u32(at + 4 * i as u32, *x);
        }
    }
    pub fn mat(&self, at: u32) -> Mat {
        std::array::from_fn(|i| self.f32(at + 4 * i as u32))
    }
    pub fn set_mat(&mut self, at: u32, m: &Mat) {
        for (i, x) in m.iter().enumerate() {
            self.set_f32(at + 4 * i as u32, *x);
        }
    }

    pub fn gap(&mut self, what: &str) {
        if !self.eg.gaps.iter().any(|g| g == what) {
            self.eg.gaps.push(what.to_owned());
            log::error!("GAP: Ego effect {}: {what}", self.e.magic);
        }
    }

    /// The class of the object at `at` (by its descriptor).
    pub fn class(&self, at: u32) -> Option<Class> {
        let d = self.u32(at);
        self.eg.layout.classes.iter().find(|c| c.0 == d).map(|c| c.1)
    }

    /// The descriptor of `class` in this file.
    pub fn descriptor(&self, class: Class) -> u32 {
        self.eg.layout.classes.iter().find(|c| c.1 == class).map_or(0, |c| c.0)
    }

    // Nodes.

    /// A node's construction: its class, no children, never run (+0x1a 0xff, +0x1b 0), linked as `parent`'s
    /// newest child (none: alone).
    pub fn node_init(&mut self, n: u32, class: Class, parent: u32) {
        let d = self.descriptor(class);
        self.set_u32(n + node::CLASS, d);
        self.set_u16(n + node::FRAME, 0xff);
        self.set_u32(n + node::LAST, n);
        self.set_u32(n + node::FIRST, n);
        self.set_u32(n + node::PARENT, parent);
        if parent != 0 {
            self.link(n, parent);
        }
    }

    /// `n` linked as `parent`'s newest child. (One already among them would close their list into a ring, which nothing
    /// that walks it leaves: a fault of a port of ours, reported, and it is left where it is.)
    fn link(&mut self, n: u32, parent: u32) {
        let mut child = self.u32(parent + node::LAST);
        while child != parent && child != 0 {
            if child == n {
                return self.gap(&format!("node {n:#x} made again while linked"));
            }
            child = self.u32(child + node::NEXT);
        }
        let last = self.u32(parent + node::LAST);
        self.set_u32(n + node::PREV, parent);
        self.set_u32(n + node::NEXT, last);
        if last == parent {
            self.set_u32(parent + node::FIRST, n);
        } else {
            self.set_u32(last + node::PREV, n);
        }
        let count = self.u16(parent + node::COUNT);
        self.set_u16(parent + node::COUNT, count.wrapping_add(1));
        self.set_u32(parent + node::LAST, n);
    }

    /// `n` taken out of its parent's children.
    pub fn unlink(&mut self, n: u32) {
        let parent = self.u32(n + node::PARENT);
        if parent == 0 {
            return;
        }
        let count = self.u16(parent + node::COUNT);
        self.set_u16(parent + node::COUNT, count.wrapping_sub(1));
        let (prev, next) = (self.u32(n + node::PREV), self.u32(n + node::NEXT));
        if prev == parent {
            self.set_u32(parent + node::LAST, next);
        } else {
            self.set_u32(prev + node::NEXT, next);
        }
        if next == parent {
            self.set_u32(parent + node::FIRST, prev);
        } else {
            self.set_u32(next + node::PREV, prev);
        }
        self.set_u32(n + node::NEXT, n);
        self.set_u32(n + node::PREV, n);
        self.set_u32(n + node::PARENT, 0);
    }

    /// A list item taken out of its list (EgoListItm's run: its neighbours joined, it alone).
    pub fn item_remove(&mut self, n: u32) {
        let (prev, next) = (self.u32(n + 4), self.u32(n + 8));
        self.set_u32(prev + 8, next);
        self.set_u32(next + 4, prev);
        self.set_u32(n + 8, n);
        self.set_u32(n + 4, n);
    }

    /// Every node's start of its run: once a frame, its children first (newest first); whether it ran.
    pub fn children_first(&mut self, w: &mut W) -> bool {
        let n = w.node;
        if self.u8(n + node::FRAME) == w.frame {
            w.ran = false;
            return false;
        }
        let mut c = self.u32(n + node::LAST);
        while c != n {
            w.node = c;
            c = self.u32(c + node::NEXT);
            self.run(w);
        }
        w.node = n;
        self.set_u8(n + node::FRAME, w.frame);
        w.ran = true;
        true
    }

    /// A node's children run (once a frame) without its own value: the base classes' run the library inlines
    /// for some operands.
    pub(super) fn children_only(&mut self, n: u32, frame: u8) {
        let mut w = W { node: n, frame, ran: false };
        self.children_first(&mut w);
    }

    /// A node run through its class (an operand's run, its own walker).
    pub fn run_node(&mut self, n: u32, frame: u8) {
        let mut w = W { node: n, frame, ran: false };
        self.run(&mut w);
    }

    /// The class's run (+0x1c).
    pub fn run(&mut self, w: &mut W) {
        let n = w.node;
        let Some(class) = self.class(n) else {
            let d = self.u32(n);
            self.gap(&format!("an object of an unknown class (descriptor {d:#x}) runs"));
            return;
        };
        match class {
            Class::Tgts if self.eg.layout.dll == Dll::ThorsHammer => {
                if self.children_first(w) {
                    super::thors_hammer::targets_run(self, n);
                }
            }
            Class::Node
            | Class::Vec
            | Class::CirLine
            | Class::IVec
            | Class::Mat
            | Class::Tgts
            | Class::Chrs
            | Class::FixMat => {
                self.children_first(w);
            }
            Class::GrpPos if self.eg.layout.dll == Dll::ThorsHammer => {
                if self.children_first(w) {
                    super::thors_hammer::middle_run(self, n, w.frame);
                }
            }
            Class::ThLine if self.eg.layout.dll == Dll::ThorsHammer => {
                if self.children_first(w) {
                    super::thors_hammer::bolt_run(self, n);
                }
            }
            Class::Flash => {
                if self.children_first(w) {
                    super::ultima::flash_run(self, n);
                }
            }
            Class::Ctrl => {
                if self.u8(n + node::HELD) == 0 || !self.held() {
                    self.children_first(w);
                }
            }
            Class::ListItm | Class::TaskItm | Class::Task => self.item_remove(n),
            Class::TaskTag => self.task_tag_run(n),
            Class::AddVec => {
                if self.children_first(w) {
                    let p = self.u32(n + node::PARENT) + node::VALUE;
                    let v = add4(self.vec(p), self.vec(n + node::VALUE));
                    self.set_vec(p, v);
                }
            }
            Class::AddIVec => {
                if self.children_first(w) {
                    let p = self.u32(n + node::PARENT);
                    for k in 0..4 {
                        let at = 0x1c + 4 * k;
                        let v = self.u32(p + at).wrapping_add(self.u32(n + at));
                        self.set_u32(p + at, v);
                    }
                }
            }
            Class::MulVec => {
                if self.children_first(w) {
                    let op = self.u32(n + 0x3c);
                    self.run_node(op, w.frame);
                    let v = mul4(self.vec(op + node::VALUE), self.vec(n + 0x2c));
                    self.set_vec(n + node::VALUE, v);
                }
            }
            Class::SumVec => {
                if self.children_first(w) {
                    let (a, b) = (self.u32(n + 0x2c), self.u32(n + 0x30));
                    self.run_node(a, w.frame);
                    self.run_node(b, w.frame);
                    let v = add4(self.vec(a + node::VALUE), self.vec(b + node::VALUE));
                    self.set_vec(n + node::VALUE, v);
                }
            }
            Class::OfsVec => {
                if self.children_first(w) {
                    let op = self.u32(n + 0x38);
                    self.run_node(op, w.frame);
                    for k in 0..3 {
                        let v = self.f32(n + 0x2c + 4 * k) + self.f32(op + 0x1c + 4 * k);
                        self.set_f32(n + 0x1c + 4 * k, v);
                    }
                }
            }
            Class::OfsIVec => {
                if self.children_first(w) {
                    let op = self.u32(n + 0x38);
                    self.children_only(op, w.frame);
                    for k in 0..3 {
                        let v = self.u32(n + 0x2c + 4 * k).wrapping_add(self.u32(op + 0x1c + 4 * k));
                        self.set_u32(n + 0x1c + 4 * k, v);
                    }
                }
            }
            Class::G => {
                if self.children_first(w) {
                    let p = self.u32(n + node::PARENT);
                    let v = self.f32(n + 0x1c) + self.f32(p + 0x20);
                    self.set_f32(p + 0x20, v);
                }
            }
            Class::VecThrow => {
                if self.children_first(w) {
                    let p = self.u32(n + node::PARENT);
                    let v = [
                        self.f32(p + 0x1c) + self.f32(n + 0x1c),
                        self.f32(n + 0x20) + self.f32(p + 0x20),
                        self.f32(n + 0x24) + self.f32(p + 0x24),
                    ];
                    for (k, x) in v.iter().enumerate() {
                        self.set_f32(p + 0x1c + 4 * k as u32, *x);
                    }
                    let fall = self.f32(n + 0x2c) + self.f32(n + 0x20);
                    self.set_f32(n + 0x20, fall);
                }
            }
            Class::VecGdHit => {
                if self.children_first(w) {
                    self.vec_ground_hit(n);
                }
            }
            Class::TrwGdHit => {
                if self.children_first(w) {
                    self.throw_ground_hit(n);
                }
            }
            Class::MoveVec => {
                if self.children_first(w) {
                    self.move_vec(n, w.frame);
                }
            }
            Class::SpinAng => {
                if self.children_first(w) {
                    // EgoSpinAng (100045a0 in 0262): its turn (+0x38..) eased by +0x44 each frame (single
                    // multiplies, truncated), the value its start (+0x2c..) and that turn.
                    let k = self.f32(n + 0x44);
                    for i in 0..3 {
                        let d = ((self.u32(n + 0x38 + 4 * i) as i32) as f32 * k) as i32;
                        self.set_u32(n + 0x38 + 4 * i, d as u32);
                        let v = (self.u32(n + 0x2c + 4 * i) as i32).wrapping_add(d);
                        self.set_u32(n + 0x1c + 4 * i, v as u32);
                    }
                }
            }
            Class::Optpos => {
                if self.children_first(w) {
                    let (h, point) = (self.u32(n + 0x2c), self.u32(n + 0x30));
                    let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, point));
                    self.set_vec(n + node::VALUE, p);
                }
            }
            Class::RtPos => {
                if self.children_first(w) {
                    let (v, m) = (self.u32(n + 0x2c), self.u32(n + 0x30));
                    self.run_node(v, w.frame);
                    self.run_node(m, w.frame);
                    let p = apply4(&self.mat(m + mat::WORLD), self.vec(v + node::VALUE));
                    self.set_vec(n + node::VALUE, p);
                }
            }
            Class::BgValL if self.eg.layout.dll == Dll::JechtShot => {
                if self.children_first(w) {
                    super::jecht_shot::dark_run(self, n);
                }
            }
            Class::RtPos2 => {
                if self.children_first(w) {
                    let m = self.u32(n + 0x3c);
                    self.run_node(m, w.frame);
                    let p = apply4(&self.mat(m + mat::WORLD), self.vec(n + 0x2c));
                    self.set_vec(n + node::VALUE, p);
                }
            }
            Class::StdMat => self.std_mat(w, 1.0, 1.0),
            Class::CamMat => {
                self.std_mat(w, 1.0, 1.0);
                if w.ran {
                    self.cam_mat(n, w.frame);
                }
            }
            Class::VecStk => {
                if self.children_first(w) {
                    let src = self.u32(n + 0x38);
                    self.run_node(src, w.frame);
                    if let Some(slot) = self.vec_stk_push(n, 1) {
                        let v = self.vec(src + node::VALUE);
                        self.set_vec(slot, v);
                    }
                }
            }
            Class::ChrMat => self.std_mat(w, 0.001, 1000.0),
            Class::BoneMat => self.bone_mat(w),
            Class::AncBld if self.eg.layout.dll == Dll::FoeEnd => {
                if self.children_first(w) {
                    super::ego_events::scatter_run(self, n, w.frame);
                }
            }
            Class::AncBld if self.eg.layout.dll == Dll::IxionSummon => {
                if self.children_first(w) {
                    super::ixion_summon::flies_run(self, n);
                }
            }
            Class::AncBld if self.eg.layout.magic == 71 => {
                if self.children_first(w) {
                    super::aerospark::sparks_run(self, n);
                }
            }
            Class::CirPos => {
                if self.children_first(w) {
                    super::aerospark::place_run(self, n, w.frame);
                }
            }
            Class::AncBld if self.eg.layout.magic == 153 => {
                if self.children_first(w) {
                    super::pain::pieces_run(self, n, w.frame);
                }
            }
            Class::ChrMat2 if self.eg.layout.dll == Dll::StoneBody => {
                if self.children_first(w) {
                    super::stone_body::character_mat_run(self, w);
                }
            }
            Class::ChrOvr if self.eg.layout.dll == Dll::StoneBody => {
                if self.children_first(w) {
                    super::stone_body::surface_run(self, n);
                }
            }
            Class::BonePos => {
                if self.children_first(w) {
                    let (h, element) = (self.u32(n + 0x3c), self.u32(n + 0x40));
                    match self.h.api.as_deref().and_then(|x| x.element_place(h, element)) {
                        Some(p) => self.set_vec(n + node::VALUE, [p[0], p[1], p[2], self.f32(n + 0x28)]),
                        None => {
                            self.gap("0x3b4: a body's element place (none before a held body's first batch)")
                        }
                    }
                    let v = add4(self.vec(n + node::VALUE), self.vec(n + 0x2c));
                    self.set_vec(n + node::VALUE, v);
                }
            }
            Class::ChrPos => {
                if self.children_first(w) {
                    let slot = self.u8(n + 0x2c);
                    let p = if self.u8(n + 0x2d) & 1 != 0 {
                        self.centre_place(slot, 0.5)
                    } else {
                        self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(slot))
                    };
                    self.set_vec(n + node::VALUE, p);
                    self.set_f32(n + 0x28, 1.0);
                }
            }
            Class::ChrPos2 => {
                if self.children_first(w) {
                    self.chr_pos2(n);
                }
            }
            Class::ChrScl => {
                if self.children_first(w) {
                    let slot = self.u8(n + 0x3c);
                    let s = self.h.api.as_deref().map_or([0.0; 3], |x| x.chr_scale(0, slot, true));
                    for (k, x) in s.iter().enumerate() {
                        let at = 4 * k as u32;
                        self.set_f32(n + 0x1c + at, self.f32(n + 0x2c + at) * x);
                    }
                    let w4 = self.f32(n + 0x38);
                    self.set_f32(n + 0x28, w4);
                }
            }
            Class::ChrAng => {
                if self.children_first(w) {
                    let slot = self.u8(n + 0x30);
                    let f = self.h.api.as_deref().and_then(|x| x.facing(slot));
                    match f {
                        Some(f) => {
                            let a = ((f * 32768.0 + -154_415.56) / std::f32::consts::PI) as i32;
                            let v = (self.u32(n + 0x2c) as i32).wrapping_sub(a);
                            self.set_u32(n + 0x20, v as u32);
                        }
                        None => self.gap("0x964 MsMoveSpline: a slot without a body"),
                    }
                }
            }
            Class::SpinVec => {
                if self.children_first(w) {
                    // EgoSpinVec (10005770 in 0186): its speed (+0x2c..) grows by +0x38.., its angles by its speed.
                    for k in (0..12).step_by(4) {
                        let v = self.u32(n + 0x2c + k).wrapping_add(self.u32(n + 0x38 + k));
                        self.set_u32(n + 0x2c + k, v);
                        let v = self.u32(n + 0x1c + k).wrapping_add(v);
                        self.set_u32(n + 0x1c + k, v);
                    }
                }
            }
            Class::GoTgt => {
                if self.children_first(w) {
                    super::ego_foes::go_to_target(self, n, w.frame);
                }
            }
            Class::Shake => {
                if self.children_first(w) {
                    if matches!(self.eg.layout.magic, 513 | 577) {
                        return super::ego_walk::fading_shake_run(self, n);
                    }
                    super::ego_walk::shake_run(self, n);
                }
            }
            Class::Cam => {
                if self.children_first(w) {
                    super::ego_camera::run(self, n, w.frame);
                }
            }
            Class::ThTgt
                if matches!(
                    self.eg.layout.magic,
                    70 | 146 | 155 | 164 | 173 | 387 | 578 | 609 | 613 | 649
                ) =>
            {
                if self.children_first(w) {
                    super::ego_threads::aim_run(self, n, w.frame);
                }
            }
            Class::ThCst
                if matches!(
                    self.eg.layout.magic,
                    70 | 146 | 155 | 164 | 173 | 387 | 578 | 609 | 613 | 649
                ) =>
            {
                if self.children_first(w) {
                    super::ego_threads::cast_run(self, n, w.frame);
                }
            }
            Class::ChrOvr if matches!(self.eg.layout.magic, 578 | 585 | 649) => {
                if self.children_first(w) {
                    super::power_wave::glow_run(self, n);
                }
            }
            Class::MovMat if matches!(self.eg.layout.magic, 573 | 577) => {
                if self.children_first(w) {
                    super::triumphant_grasp::carry_run(self, n, w.frame);
                }
            }
            Class::MovMat if self.eg.layout.magic == 387 => {
                if self.children_first(w) {
                    super::total_annihilation::heading_run(self, n, w.frame);
                }
            }
            Class::LinePos if self.eg.layout.magic == 387 => {
                if self.children_first(w) {
                    super::total_annihilation::tip_run(self, n, w.frame);
                }
            }
            Class::LzrMv if self.eg.layout.magic == 387 => {
                if self.children_first(w) {
                    super::total_annihilation::line_run(self, n, w.frame);
                }
            }
            Class::Lzr if self.eg.layout.magic == 387 => {
                if self.children_first(w) {
                    super::total_annihilation::sparks_run(self, n, w.frame);
                }
            }
            Class::MovMat if matches!(self.eg.layout.magic, 482 | 512) => {
                if self.children_first(w) {
                    super::ego_walk::way_run(self, n, w.frame);
                }
            }
            Class::OvrMat => {
                if self.children_first(w) {
                    super::ego_foes::element_driven(self, n, w.frame);
                }
            }
            Class::Chr => self.chr_run(w),
            Class::ChrDraw if self.eg.layout.dll == Dll::IxionSummon => {
                if self.children_first(w) {
                    super::ixion_summon::characters_draw(self, n);
                }
            }
            Class::ChrDraw => super::ego_foes::characters_draw(self, w),
            Class::NdPart => self.part_run(w),
            // (Drawn at the frame's end: [`Ctx::last_parts_run`].)
            Class::WotPart => _ = self.children_first(w),
            Class::NdPartL if self.eg.layout.magic == 203 => self.lit_part_run(w),
            Class::Se => self.se_run(w),
            Class::BgAmb => self.ambient_run(w),
            Class::BgVal => self.colour_run(w),
            Class::NdCloss => {
                if self.children_first(w) {
                    log::trace!("Ego effect {}: a debug cross (EgoNdCloss) is the renderer's", self.e.magic);
                }
            }
            Class::Omd => {
                if self.children_first(w) {
                    self.omd_draw(n);
                }
            }
            Class::Camera if self.eg.layout.dll == Dll::EnergyRay => {
                if self.children_first(w) {
                    super::energy_ray::camera_run(self, n, w.frame);
                }
            }
            Class::LookAng
                if self.eg.layout.dll == Dll::EnergyRay || matches!(self.eg.layout.magic, 153 | 186) =>
            {
                if self.children_first(w) {
                    super::energy_ray::look_run(self, n, w.frame);
                }
            }
            Class::LzrMv if self.eg.layout.dll == Dll::EnergyRay => {
                if self.children_first(w) {
                    super::energy_ray::path_run(self, n, w.frame);
                }
            }
            Class::Lzr if self.eg.layout.dll == Dll::EnergyRay => {
                if self.children_first(w) {
                    super::energy_ray::laser_run(self, n, w.frame);
                }
            }
            Class::EgdBlur
                if matches!(self.eg.layout.dll, Dll::EnergyRay | Dll::AnimaSummon | Dll::IxionSummon) =>
            {
                if self.children_first(w) {
                    super::energy_ray::blur_run(self, n);
                }
            }
            Class::EgdBlur if self.eg.layout.magic == 273 => {
                if self.children_first(w) {
                    super::double_reaper::blur_run(self, n);
                }
            }
            Class::EgdBlur if self.eg.layout.magic == 153 => {
                if self.children_first(w) {
                    super::pain::blur_run(self, n, w.frame);
                }
            }
            // (These files' EgdBlur is drawn too, each its own way.)
            Class::EgdBlur if matches!(self.eg.layout.magic, 597 | 601) => {
                self.gap("this file's EgdBlur draw");
                self.children_first(w);
            }
            // EgdBlur (100010b0) builds GS packets for op_ot_add (0x914), and EgoDttTail (10004c90) only works
            // out its points: neither draws in the remaster (op_ot_add is an empty function).
            Class::EgdBlur | Class::DttTail => {
                self.children_first(w);
            }
            Class::EgdBlur2
                if matches!(
                    self.eg.layout.dll,
                    Dll::AnimaSummon | Dll::IxionSummon | Dll::ThorsHammer | Dll::JechtShot
                ) =>
            {
                if self.children_first(w) {
                    super::summon_scene::blur_run(self, n);
                }
            }
            Class::EgdBlur2 => {
                if self.children_first(w) {
                    self.blur2_run(n);
                }
            }
            Class::Bs2 | Class::ListTag => self.gap("a run of a class without one"),
            other => {
                self.gap(&format!("class Ego{other:?} is not ported"));
                self.children_first(w);
            }
        }
    }

    /// EgoCamMat's run after its matrix (10003b30): its focus and eye values run (+0x164, +0x168), then their
    /// matrices (+0x15c, +0x160); the eye (side 1) is the eye matrix's world · the eye value; the focus (side
    /// 0, kept at +0x14c) moves by +0x16c of the way toward the focus matrix's world · the focus value (flag
    /// +0x178 bit 0: the eye plus this matrix's world · (0, 0, +0x174)); both set on the camera handle +0x170
    /// (cam_set_vec).
    fn cam_mat(&mut self, n: u32, frame: u8) {
        let (focus_mat, eye_mat) = (self.u32(n + 0x15c), self.u32(n + 0x160));
        let (focus_v, eye_v) = (self.u32(n + 0x164), self.u32(n + 0x168));
        self.run_node(focus_v, frame);
        self.run_node(eye_v, frame);
        self.run_node(focus_mat, frame);
        self.run_node(eye_mat, frame);
        let eye = apply4(&self.mat(eye_mat + mat::WORLD), self.vec(eye_v + node::VALUE));
        let cam = self.u32(n + 0x170);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.camera_set_vec(cam, 1, eye);
        }
        let aim = if self.u8(n + 0x178) & 1 == 0 {
            apply4(&self.mat(focus_mat + mat::WORLD), self.vec(focus_v + node::VALUE))
        } else {
            let ahead = apply4(&self.mat(n + mat::WORLD), [0.0, 0.0, self.f32(n + 0x174), 1.0]);
            add4(eye, ahead)
        };
        let at = self.vec(n + 0x14c);
        let d = scale4(sub4(aim, at), self.f32(n + 0x16c));
        let at = add4(at, d);
        self.set_vec(n + 0x14c, at);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.camera_set_vec(cam, 0, at);
        }
    }

    /// EgdBlur2's run (10001350; its GS packets go to 0x8cc, empty in the remaster): with flag +0x68 bit 0 and
    /// an alpha (+0x28) above 0, the remaster's radial blur on (0xcd4(0)) at the colour +0x1c.. / 128, scale
    /// +0x4c + 1 both ways, centred on the point node +0x6c's place (w 1). Then its colour steps: flag bit 1 eases
    /// it toward +0x2c.. by +0x4c (and +0x5c toward +0x60 by +0x54); else it moves by +0x3c.. · +0x4c until
    /// +0x50 (adding +0x4c) reaches 1, there set to +0x2c.., and +0x5c by +0x64 · +0x54 while +0x58 (adding +0x54)
    /// is under 1, then +0x60.
    fn blur2_run(&mut self, n: u32) {
        if self.u32(n + 0x68) & 1 != 0 && 0.0 < self.f32(n + 0x28) {
            let c = self.vec(n + 0x1c).map(|v| v * 0.007_812_5);
            let scale = self.f32(n + 0x4c) + 1.0;
            let p = self.vec(self.u32(n + 0x6c) + node::VALUE);
            if let Some(m) = self.h.et.as_deref_mut() {
                m.blur_effect(0);
                m.blur_params(c, [scale, scale], [p[0], p[1], p[2], 1.0]);
            }
        }
        self.blur_steps(n, self.u32(n + 0x68) & 2 != 0);
    }

    /// A blur's colour and size (+0x5c) a frame on: eased, or by their steps.
    pub fn blur_steps(&mut self, n: u32, eased: bool) {
        let k = self.f32(n + 0x4c);
        if eased {
            for i in 0..4 {
                let at = n + 0x1c + 4 * i;
                let v = (self.f32(n + 0x2c + 4 * i) - self.f32(at)) * k + self.f32(at);
                self.set_f32(at, v);
            }
            let v = (self.f32(n + 0x60) - self.f32(n + 0x5c)) * self.f32(n + 0x54) + self.f32(n + 0x5c);
            self.set_f32(n + 0x5c, v);
            return;
        }
        let mut reached = 1.0 <= self.f32(n + 0x50);
        if !reached {
            for i in 0..4 {
                let at = n + 0x1c + 4 * i;
                let v = self.f32(n + 0x3c + 4 * i) * k + self.f32(at);
                self.set_f32(at, v);
            }
            let t = self.f32(n + 0x50) + k;
            self.set_f32(n + 0x50, t);
            reached = 1.0 <= t;
        }
        if reached {
            let to = self.vec(n + 0x2c);
            self.set_vec(n + 0x1c, to);
        }
        if self.f32(n + 0x58) < 1.0 {
            let step = self.f32(n + 0x54);
            self.set_f32(n + 0x58, self.f32(n + 0x58) + step);
            let v = self.f32(n + 0x64) * step + self.f32(n + 0x5c);
            self.set_f32(n + 0x5c, v);
            if self.f32(n + 0x50) < 1.0 {
                return;
            }
        }
        let v = self.f32(n + 0x60);
        self.set_f32(n + 0x5c, v);
    }

    /// A vector stack's push of `count` entries (100019c0; EgoVecStk: +0x1c its capacity, +0x1e an entry's
    /// size, +0x20 its buffer, +0x30 the next entry, +0x32 the entries kept, +0x34 the oldest; +0x24 / +0x2c
    /// and +0x28 / +0x2e the kept entries as two runs, the second from the buffer's start when they wrap): where
    /// the first new entry goes. None (nothing written) for a stack smaller than the count.
    pub fn vec_stk_push(&mut self, n: u32, count: u16) -> Option<u32> {
        let cap = self.u16(n + 0x1c);
        let size = u32::from(self.u16(n + 0x1e));
        let buffer = self.u32(n + 0x20);
        if cap < count {
            self.gap("a vector stack smaller than its push (100019c0 leaves the entry unset)");
            return None;
        }
        let at = self.u16(n + 0x30);
        let end = count + at;
        let slot = u32::from(at) * size + buffer;
        if cap < end {
            self.set_u16(n + 0x30, end - cap);
        } else if end == cap {
            self.set_u16(n + 0x30, 0);
        } else {
            self.set_u16(n + 0x30, end);
        }
        let kept = self.u16(n + 0x32);
        if kept < cap {
            let k = count + kept;
            self.set_u16(n + 0x32, k.min(cap));
        } else {
            let next = self.u16(n + 0x30);
            self.set_u16(n + 0x34, next);
        }
        let (oldest, kept) = (self.u16(n + 0x34), self.u16(n + 0x32));
        self.set_u32(n + 0x24, u32::from(oldest) * size + buffer);
        if cap < oldest.wrapping_add(kept) {
            let first = cap.wrapping_sub(oldest);
            self.set_u16(n + 0x2c, first);
            self.set_u16(n + 0x2e, kept.wrapping_sub(first));
            self.set_u32(n + 0x28, buffer);
        } else {
            self.set_u16(n + 0x2c, kept);
            self.set_u16(n + 0x2e, 0);
            self.set_u32(n + 0x28, size * u32::from(kept) + buffer);
        }
        Some(slot)
    }

    /// The frames are held (the engine's frames not running: 0x3f4 0).
    pub(super) fn held(&self) -> bool {
        self.u32(self.eg.layout.file.held) != 0
    }

    /// EgoTaskTag's run: every task's job (+0x20) unless the frames are held; flags +0x10 bit 0 once none is left.
    pub fn task_tag_run(&mut self, tag: u32) {
        let head = tag + 4;
        let mut t = self.u32(tag + 0xc);
        if !self.held() {
            while t != head {
                let next = self.u32(t + 8);
                self.task_step(t);
                t = next;
            }
        }
        if self.u32(tag + 0xc) == head {
            let f = self.u32(tag + 0x10);
            self.set_u32(tag + 0x10, f | 1);
        }
    }

    /// A task's +0x20 (EgoTask: its job (+0x10, with its data +0x14) while +0xc bit 0 is clear, else its
    /// removal; EgoTaskItm: nothing, or its removal).
    fn task_step(&mut self, t: u32) {
        let done = self.u32(t + 0xc) & 1 != 0;
        match self.class(t) {
            Some(Class::Task) if !done => {
                let (job, data) = (self.u32(t + 0x10), self.u32(t + 0x14));
                self.call(job, t, data);
            }
            Some(Class::Task | Class::TaskItm) => {
                if done {
                    self.item_remove(t);
                }
            }
            _ => self.gap("a task of another class"),
        }
    }

    /// A task's job: a function of the file.
    fn call(&mut self, f: u32, task: u32, data: u32) {
        super::ego_files::job(self, f, task, data);
    }

    // Matrices.

    /// EgoStdMat / EgoChrMat (10005820 / 10002b20): the turn by the angle node in the node's order, its rows
    /// scaled by the scale node (its w times `scale_by`), the place node's place; under a parent matrix (+0x128)
    /// the angles and scales add up and the matrices multiply.
    fn std_mat(&mut self, w: &mut W, scale_by: f32, keep_scale: f32) {
        let n = w.node;
        let parent = self.u32(n + mat::PARENT);
        if !self.children_first(w) {
            return;
        }
        let (pn, sn, an) =
            (self.u32(n + mat::PLACE_NODE), self.u32(n + mat::SCALE_NODE), self.u32(n + mat::ANGLE_NODE));
        self.run_node(pn, w.frame);
        self.run_node(an, w.frame);
        self.run_node(sn, w.frame);
        if parent != 0 {
            self.run_node(parent, w.frame);
        }
        let ints = self.ints(an + node::VALUE);
        let order = self.u8(n + mat::ORDER);
        let Some(t) = turn(order, [ints[0], ints[1], ints[2]]) else {
            self.gap(&format!("a matrix node's rotation order {order}"));
            return;
        };
        self.set_mat(n + mat::TURN, &t);
        let sv = self.vec(sn + node::VALUE);
        let s = scale4(sv, sv[3] * scale_by);
        for r in 0..3 {
            let row: [f32; 4] = std::array::from_fn(|k| t[r * 4 + k]);
            self.set_vec(n + mat::ROWS + 0x10 * r as u32, scale4(row, s[r]));
        }
        let place = self.vec(pn + node::VALUE);
        self.set_vec(n + mat::PLACE, place);
        if parent == 0 {
            let a = self.ints(an + node::VALUE);
            self.set_ints(n + mat::ANGLES, a);
            self.set_vec(n + mat::SCALE, sv);
            if keep_scale != 1.0 {
                let v = self.f32(n + mat::SCALE + 0xc) * keep_scale;
                self.set_f32(n + mat::SCALE + 0xc, v);
            }
            self.set_mat(n + mat::WORLD_TURN, &t);
            let rows = self.mat(n + mat::ROWS);
            self.set_mat(n + mat::WORLD, &rows);
            return;
        }
        for k in 0..3 {
            let v = self.u32(an + 0x1c + 4 * k).wrapping_add(self.u32(parent + mat::ANGLES + 4 * k));
            self.set_u32(n + mat::ANGLES + 4 * k, v);
        }
        let scale = mul4(self.vec(parent + mat::SCALE), sv);
        self.set_vec(n + mat::SCALE, scale);
        if keep_scale != 1.0 {
            let v = self.f32(n + mat::SCALE + 0xc) * keep_scale;
            self.set_f32(n + mat::SCALE + 0xc, v);
        }
        let wt = mul(&self.mat(parent + mat::WORLD_TURN), &t);
        self.set_mat(n + mat::WORLD_TURN, &wt);
        let world = mul(&self.mat(parent + mat::WORLD), &self.mat(n + mat::ROWS));
        self.set_mat(n + mat::WORLD, &world);
        let p = apply4(&self.mat(parent + mat::WORLD_TURN), self.vec(n + mat::PLACE));
        let pp = self.vec(parent + mat::WORLD_PLACE);
        for k in 0..3 {
            self.set_f32(n + mat::WORLD_PLACE + 4 * k as u32, pp[k] + p[k]);
        }
        self.set_f32(n + mat::WORLD_PLACE + 0xc, p[3]);
    }

    /// EgoBoneMat (10001f60): an EgoStdMat (order 0, scale × 1000) hung on a body's element (0x3b0): its world
    /// matrix the element's times its own, its turn the element's turn (rows normalised) times its own.
    fn bone_mat(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) {
            return;
        }
        let (pn, an, sn) =
            (self.u32(n + mat::PLACE_NODE), self.u32(n + mat::ANGLE_NODE), self.u32(n + mat::SCALE_NODE));
        self.children_only(pn, w.frame);
        self.children_only(an, w.frame);
        self.children_only(sn, w.frame);
        let (h, element) = (self.u32(n + mat::HANDLE), self.u32(n + mat::ELEMENT));
        let bone =
            self.h.api.as_deref().and_then(|x| Some(mul(&x.chr_root(h)?, &x.element_base(h, element)?)));
        let Some(bone) = bone else {
            self.gap("0x3b0: a body's element matrix (the bodies' element matrices)");
            return;
        };
        let ints = self.ints(an + node::VALUE);
        let t = turn(0, [ints[0], ints[1], ints[2]]).unwrap_or(crate::chr::elements::IDENTITY);
        self.set_mat(n + mat::TURN, &t);
        let sv = self.vec(sn + node::VALUE);
        let s = scale4(sv, sv[3] * 1000.0);
        for r in 0..3 {
            let row: [f32; 4] = std::array::from_fn(|k| t[r * 4 + k]);
            self.set_vec(n + mat::ROWS + 0x10 * r as u32, scale4(row, s[r]));
        }
        let place = self.vec(pn + node::VALUE);
        self.set_vec(n + mat::PLACE, place);
        for k in 0..3 {
            let v = self.u32(an + 0x1c + 4 * k);
            self.set_u32(n + mat::ANGLES + 4 * k, v);
        }
        self.set_vec(n + mat::SCALE, sv);
        let k = self.h.api.as_deref().map_or(0.0, |x| x.data_scale(h));
        let v = self.f32(n + mat::SCALE + 0xc) * k;
        self.set_f32(n + mat::SCALE + 0xc, v);
        let row = |i: usize| -> [f32; 4] { std::array::from_fn(|k| bone[i * 4 + k]) };
        let mut turn_only = [0.0; 16];
        for i in 0..3 {
            let r = super::rcef::vu0_normalize(row(i));
            turn_only[i * 4..i * 4 + 4].copy_from_slice(&r);
        }
        turn_only[15] = 1.0;
        let wt = mul(&turn_only, &t);
        self.set_mat(n + mat::WORLD_TURN, &wt);
        let world = mul(&bone, &self.mat(n + mat::ROWS));
        self.set_mat(n + mat::WORLD, &world);
        let p = apply4(&bone, self.vec(n + mat::PLACE));
        self.set_vec(n + mat::WORLD_PLACE, p);
    }

    // Vectors.

    /// EgoChrPos2 (10002f30): a place of the character node (+0x38) by mode (+0x40), plus the offset (+0x2c).
    fn chr_pos2(&mut self, n: u32) {
        let c = self.u32(n + 0x38);
        let (h, slot, monster) = (self.u32(c + 0x54), self.u32(c + 0x50) as u8, self.u16(c + 0x90) & 1 != 0);
        let out = n + node::VALUE;
        match self.u8(n + 0x40) {
            0 | 6 => {
                let p = self.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(h));
                for (k, v) in p.iter().enumerate() {
                    self.set_f32(out + 4 * k as u32, *v);
                }
                if self.u8(n + 0x40) == 6 {
                    let g = self.h.api.as_deref().map_or(0.0, |x| x.chr_ground(h));
                    self.set_f32(out + 4, g);
                }
            }
            1 => {
                let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.chr_centre(h));
                self.set_vec(out, p);
            }
            2 => {
                let point = self.u32(n + 0x3c);
                let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, point));
                self.set_vec(out, p);
            }
            3 if !monster => {
                let p = self.centre_place(slot, 0.5);
                self.set_vec(out, p);
            }
            4 if !monster => {
                let p = self.centre_place(slot, 1.0);
                self.set_vec(out, p);
            }
            5 if !monster => {
                let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place(slot));
                self.set_vec(out, p);
            }
            _ => {}
        }
        for k in 0..3 {
            let v = self.f32(n + 0x2c + 4 * k) + self.f32(out + 4 * k);
            self.set_f32(out + 4 * k, v);
        }
    }

    /// MsGetChrCenterPos (0x5b8, `part` 0.5) / MsGetChrTopPos (0xa64, 1.0): the slot's body's place raised by
    /// that part of its height (half for every body kept at a height (+0x505) or in a special formation).
    pub fn centre_place(&self, slot: u8, part: f64) -> [f32; 4] {
        let Some(api) = self.h.api.as_deref() else { return [0.0; 4] };
        let mut p = api.home_place_now(slot);
        let part = if api.height_mode(slot) == 0 && !api.formation_special() { part } else { 0.5 };
        p[1] = (f64::from(p[1]) - f64::from(api.chr_height(slot)) * part) as f32;
        p
    }

    /// EgoChrPos2's construction (100030f0 in 0004): the character node `chr`, mode 1 (its +0x694 place), point
    /// 6, no offset, w 1.
    pub fn chr_pos2_init(&mut self, n: u32, parent: u32, chr: u32) {
        self.node_init(n, Class::ChrPos2, parent);
        self.set_f32(n + 0x28, 1.0);
        self.set_u32(n + 0x38, chr);
        self.set_u8(n + 0x40, 1);
        self.set_u32(n + 0x3c, 6);
        for k in 0..3 {
            self.set_u32(n + 0x2c + 4 * k, 0);
        }
    }

    /// The angles that turn a character's facing (100065b0 in 0006): x and z 0, y (3π/2 − its facing) in
    /// 0x10000-a-turn units (a slot's facing by MsMoveSpline 0x964, an actor's by 0x534).
    pub fn facing_angles(&mut self, chr: u32, out: u32) {
        self.set_u32(out + 8, 0);
        self.set_u32(out, 0);
        let f = if self.u16(chr + 0x90) & 1 == 0 {
            let slot = self.u32(chr + 0x50) as u8;
            match self.h.api.as_deref().and_then(|x| x.facing(slot)) {
                Some(f) => f,
                None => {
                    self.gap("0x964 MsMoveSpline: a slot without a body");
                    0.0
                }
            }
        } else {
            let h = self.u32(chr + 0x54);
            self.h.api.as_deref().map_or(0.0, |x| x.chr_facing(h))
        };
        let y = (((4.712_389 - f) * 32768.0) / std::f32::consts::PI) as i32;
        self.set_u32(out + 4, y as u32);
    }

    /// The angles that turn a character toward a place (10002970 in 0202): x and z 0; a slot's y from the heading
    /// of the way from it to `at` (3π/2 − heading, in 0x10000-a-turn units); an actor's y untouched.
    pub fn toward_angles(&mut self, chr: u32, out: u32, at: u32) {
        self.set_u32(out + 8, 0);
        self.set_u32(out, 0);
        if self.u16(chr + 0x90) & 1 == 0 {
            let slot = self.u32(chr + 0x50) as u8;
            let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(slot));
            let d = sub4(self.vec(at), p);
            let h = heading_of(d);
            let y = (((4.712_389 - h) * 32768.0) / std::f32::consts::PI) as i32;
            self.set_u32(out + 4, y as u32);
        }
    }

    /// EgoVecGdHit (10005f60): the parent's place moved by this velocity; below the ground (+0x34) it bounces
    /// (+0x2c the bounce, +0x30 the friction).
    fn vec_ground_hit(&mut self, n: u32) {
        let p = self.u32(n + node::PARENT) + node::VALUE;
        let mut out = add4(self.vec(p), self.vec(n + node::VALUE));
        let ground = self.f32(n + 0x34);
        if ground < out[1] {
            let k = (out[1] - ground) / self.f32(n + 0x20);
            let (vx, vz) = (self.f32(n + 0x1c), self.f32(n + 0x24));
            let (dx, dz) = (vx * k, vz * k);
            let vy = self.f32(n + 0x20) * k * -self.f32(n + 0x2c);
            self.set_f32(n + 0x20, vy);
            out[1] = ground + vy;
            let f = self.f32(n + 0x30);
            let nx = dx * f;
            self.set_f32(n + 0x1c, nx);
            let nz = dz * f;
            self.set_f32(n + 0x24, nz);
            out[0] = nx + self.f32(p) + (vx - dx);
            out[2] = self.f32(p + 8) + nz + (vz - dz);
        }
        self.set_vec(p, out);
    }

    /// EgoTrwGdHit's construction (10005e20 in 0178): a throw from the parent's place (`parent`, a vector node)
    /// to the vector at `aim` under gravity `gravity`: the launch speed tried from 5 down by 0.5 (32 tries) until
    /// a root of the fall's equation lasts more than `min_frames` (`high`: the later root first, else the
    /// earlier; 1 frame when none does); its speeds per frame across (+0x1c, +0x24) and up (+0x20), its frames
    /// (+0x3c), the gravity (+0x34) and the ground (+0x38); the launch speed also at `speed_out`.
    #[allow(clippy::too_many_arguments)]
    pub fn throw_init(
        &mut self,
        n: u32,
        parent: u32,
        aim: u32,
        ground: f32,
        gravity: f32,
        high: bool,
        min_frames: f32,
        speed_out: u32,
    ) {
        self.node_init(n, Class::TrwGdHit, parent);
        let from = self.vec(parent + node::VALUE);
        let to = self.vec(aim);
        let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
        let fall = gravity * 0.5 * 4.0 * -(to[1] - from[1]);
        let mut speed = 5.0f32;
        let mut tries = 0;
        let mut frames = 0.0f32;
        loop {
            let disc = speed * speed - fall;
            if 0.0 <= disc {
                let root = f64::from(disc).sqrt() as f32;
                let k = 1.0 / (gravity * 0.5 * 2.0);
                let a = (root - speed) * k;
                let b = (-speed - root) * k;
                // The first choice: the earlier root (or, `high`, the later), when it is ahead.
                let b_first = if high { !(a > b) } else { !(b > a) };
                let pick = if b_first {
                    if 0.0 < b {
                        Some(b)
                    } else if 0.0 < a {
                        Some(a)
                    } else {
                        None
                    }
                } else if 0.0 < a {
                    Some(a)
                } else if 0.0 < b {
                    Some(b)
                } else {
                    None
                };
                if let Some(t) = pick {
                    frames = t;
                    if t > min_frames {
                        break;
                    }
                }
            }
            speed -= 0.5;
            tries += 1;
            if tries >= 0x20 {
                break;
            }
        }
        if tries == 0x20 {
            frames = 1.0;
        }
        self.set_f32(speed_out, speed);
        self.set_f32(n + node::VALUE, dx / frames);
        self.set_f32(n + 0x3c, frames);
        self.set_u32(n + 0x40, 0);
        self.set_u16(n + 0x44, 0);
        self.set_f32(n + 0x24, dz / frames);
        self.set_f32(n + 0x20, speed);
        self.set_f32(n + 0x34, gravity);
        self.set_f32(n + 0x38, ground);
    }

    /// EgoOmd's construction (as 0178 makes it): a model of the file (OEF2 kind 4 entry), drawn by the matrix
    /// node `mat` in the colour `colour` (+0x24; its top byte the alpha).
    pub fn omd_init(&mut self, n: u32, parent: u32, mat: u32, model: u32, colour: u32) {
        self.node_init(n, Class::Omd, parent);
        self.set_u32(n + 0x20, model);
        self.set_u32(n + 0x1c, mat);
        self.set_u32(n + 0x24, colour);
    }

    /// EgoOmd's end (10003e30 in 0178): out of the tree, the model's render data reset (0xc2c
    /// InitVFXRenderDataShp, the renderer's).
    pub fn omd_end(&mut self, n: u32) {
        self.unlink(n);
        let model = self.u32(n + 0x20);
        self.e.render.push(super::RenderCall::Destroy { object: model, ref_index: 0 });
    }

    /// EgoOmd's draw (10005ac0): the model (+0x20) through the VFX renderer under its entry (model, 0) — made
    /// with the model's blend (0xcd0) or updated (0xccc) — with the view times its matrix node's world (+0x1c),
    /// the colour +0x24, flags 0x80 for the model's byte bit 0 and 0x10 without its bit 1, the model's own
    /// vertices. (The block's texture word and part word are left unset or global there; the draw reads neither.)
    fn omd_draw(&mut self, n: u32) {
        let model = self.u32(n + 0x20);
        let mat = self.u32(n + 0x1c);
        let view = self.mat(self.eg.layout.file.view);
        let matrix = mul(&view, &self.mat(mat + mat::WORLD));
        let b0 = self.u8(model);
        let flags = u32::from(b0 & 1) << 7 | if b0 & 2 == 0 { 0x10 } else { 0 };
        let blend = self.u8(model + 0x16);
        let c = self.u32(n + 0x24).to_le_bytes();
        let draw = super::ModelDraw {
            object: model,
            ref_index: 0,
            record: 0,
            model,
            flags,
            blend,
            texture_word: 0,
            offsets: (0, 0),
            colour: c,
            matrix,
            work: 0,
            work_matrix: None,
            vertices: 0,
            second: 0,
            part_word: 0,
            create: super::programs::blend_state(blend),
            semi: false,
            finish: false,
            fade: None,
            lights: None,
        };
        self.e.render.push(super::RenderCall::Model(Box::new(draw)));
    }

    /// EgoTrwGdHit (10005db0): a throw (+0x34 the gravity, +0x3c its frames) bouncing off the ground (+0x38).
    fn throw_ground_hit(&mut self, n: u32) {
        let p = self.u32(n + node::PARENT) + node::VALUE;
        let mut out = add4(self.vec(p), self.vec(n + node::VALUE));
        let below = out[1] - self.f32(n + 0x38);
        if 0.0 < below {
            let k = below / self.f32(n + 0x20);
            let vy = -(self.f32(n + 0x2c) * self.f32(n + 0x20));
            self.set_f32(n + 0x20, vy);
            let (vx, vz) = (self.f32(n + 0x1c), self.f32(n + 0x24));
            let (dx, dz) = (vx * k, vz * k);
            let f = self.f32(n + 0x30);
            out[0] = dx * f + self.f32(p) + (vx - dx);
            out[1] = self.f32(n + 0x38) + (vy - vy * k);
            out[2] = dz * f + self.f32(p + 8) + (vz - dz);
            self.set_f32(n + 0x1c, vx * f);
            self.set_f32(n + 0x24, vz * f);
            let bounces = self.u16(n + 0x40).wrapping_add(1);
            self.set_u16(n + 0x40, bounces);
        }
        self.set_vec(p, out);
        let vy = self.f32(n + 0x34) + self.f32(n + 0x20);
        self.set_f32(n + 0x20, vy);
        let frames = self.u16(n + 0x42).wrapping_add(1);
        self.set_u16(n + 0x42, frames);
        if self.f32(n + 0x3c) <= (u32::from(frames) + 1) as f32 {
            self.set_u16(n + 0x44, 1);
        }
    }

    // The character node.

    /// EgoChr's construction (100023f0): a node for battle slot `slot` (flags bit 0: an actor's character, not a
    /// slot's): its handle, its scale and facing kept (+0x3c.., +0x8c) to be put back.
    pub fn chr_init(&mut self, n: u32, parent: u32, slot: u32, flags: u8) {
        self.node_init(n, Class::Chr, parent);
        self.set_u16(n + 0x90, u16::from(flags));
        self.set_u32(n + 0x50, slot);
        self.set_u32(n + 0x68, 0);
        self.set_u32(n + 0x6c, 0);
        self.set_u32(n + 0x64, u32::MAX);
        let h = if flags & 1 == 0 {
            self.h.api.as_deref().map_or(0, |x| x.chr_handle(slot as u8))
        } else {
            // 0x674 (86ae90): the actor's worker's body.
            self.h.api.as_deref().map_or(0, |x| x.actor_handle(slot as i32))
        };
        self.set_u32(n + 0x54, h);
        let s = self.h.api.as_deref().map_or([0.0; 3], |x| x.body_scale(h));
        for (k, v) in s.iter().enumerate() {
            self.set_f32(n + 0x3c + 4 * k as u32, *v);
        }
        let f = self.h.api.as_deref().map_or(0.0, |x| x.chr_facing(h));
        self.set_f32(n + 0x8c, f);
    }

    /// EgoMoveVec (10003510 in 0262): its goal (+0x3c) run, then its speed (+0x48) quickened by +0x4c, the
    /// frames (+0x50) counted and the way (+0x44) gone on by the speed; the part of the way (+0x40) the way
    /// squared times the frames, at most 1; the value its start (+0x2c..) moved that part toward the goal (x, y, z).
    fn move_vec(&mut self, n: u32, frame: u8) {
        let goal = self.u32(n + 0x3c);
        self.run_node(goal, frame);
        let speed = self.f32(n + 0x4c) + self.f32(n + 0x48);
        let frames = self.f32(n + 0x50) + 1.0;
        let way = self.f32(n + 0x44) + speed;
        self.set_f32(n + 0x48, speed);
        self.set_f32(n + 0x50, frames);
        self.set_f32(n + 0x44, way);
        let mut part = way * way * frames;
        self.set_f32(n + 0x40, part);
        if 1.0 <= part {
            part = 1.0;
            self.set_f32(n + 0x40, 1.0);
        }
        let start = self.vec(n + 0x2c);
        let d = scale4(sub4(self.vec(goal + node::VALUE), start), part);
        for k in 0..3 {
            self.set_f32(n + 0x1c + 4 * k as u32, start[k] + d[k]);
        }
    }

    /// EgoChr's fade (100023f0 in 0257): a slot's shown again (0x4a0 MsSetMonVisible) and its shade to
    /// `to` over `frames` (0x874), else the body's effects shown (0x404) and its transparency so (0x98); to 0
    /// the node hides it once the count (+0x58 = `frames`, flag 2) runs out.
    pub fn chr_fade(&mut self, n: u32, to: f32, frames: i32) {
        let flags = self.u16(n + 0x90);
        let (slot, h) = (self.u32(n + 0x50) as u8, self.u32(n + 0x54));
        if let Some(api) = self.h.api.as_deref_mut() {
            if flags & 1 == 0 {
                api.set_visible(slot, 2, 1);
                api.shade(slot, to.to_bits() as i32, frames);
            } else {
                api.hide_effect(h, false);
                api.chr_transparency(h, to, frames);
            }
        }
        if to == 0.0 {
            self.set_u32(n + 0x58, frames as u32);
            self.set_u16(n + 0x90, flags | 2);
        }
    }

    /// EgoChr's end (100024b0): the gravity mode and the motion back (a slot's), the origin matrix off (flag
    /// 0x10), the scale and facing back; flag 0x800: its hold let go (0x88c) and the draw situation 0 (and the
    /// slot's weapons').
    pub fn chr_end(&mut self, n: u32) {
        let flags = self.u16(n + 0x90);
        let (slot, h) = (self.u32(n + 0x50) as u8, self.u32(n + 0x54));
        let (old, how) = (self.u32(n + 0x64), self.u32(n + 0x6c) as i32);
        let s = [self.f32(n + 0x3c), self.f32(n + 0x40), self.f32(n + 0x44)];
        let facing = self.f32(n + 0x8c);
        let Some(api) = self.h.api.as_deref_mut() else { return };
        if flags & 1 == 0 {
            if old != u32::MAX {
                api.set_gravity(slot, old as i32);
            }
            api.end_motion(slot, how);
        }
        if flags & 0x10 != 0 {
            api.set_org(h, None);
            self.eg.orgs.retain(|o| o.0 != h);
        }
        api.set_body_scale(h, 7, s);
        api.set_chr_facing(h, facing);
        if flags & 0x800 != 0 {
            if let Some(m) = self.h.et.as_deref_mut() {
                m.status_release(h);
            }
            api.set_draw_situation(h, 0);
            for k in 0..if flags & 1 == 0 { 2 } else { 0 } {
                let weapon = api.weapon_handle(slot, k);
                if weapon != 0 {
                    api.set_draw_situation(weapon, 0);
                }
            }
        }
    }

    /// EgoChr's run (10002600): its origin node (flag 0x10), a motion once the body's ends (flag 0x100), the
    /// body shown again after a count (flag 2), and one move: a spline to +0x1c (flag 4), a pull to +0x2c (8)
    /// or a rise and fall (0x40).
    fn chr_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) {
            return;
        }
        let flags = self.u16(n + 0x90);
        let (slot, h, monster) = (self.u32(n + 0x50) as u8, self.u32(n + 0x54), flags & 1 != 0);
        if flags & 0x10 != 0 {
            let org = self.u32(n + 0x4c);
            self.run_node(org, w.frame);
        }
        if flags & 0x100 != 0 {
            let ended = if monster {
                // 0x50 Ch_GetWaitMotion(body): the actor's branch runs while its body waits on a motion.
                self.h.api.as_deref().map_or(0, |x| x.wait_motion(h))
            } else {
                self.h.api.as_deref().map_or(0, |x| x.motion_check(slot))
            };
            if ended != 0 {
                if flags & 0x20 == 0 {
                    if !monster && let Some(api) = self.h.api.as_deref_mut() {
                        api.effect_motion(slot, 0x10);
                    }
                    let f = self.u16(n + 0x90) & 0xfeff;
                    self.set_u16(n + 0x90, f);
                } else if !monster {
                    let m = self.u32(n + 0x60);
                    if let Some(api) = self.h.api.as_deref_mut() {
                        api.effect_motion(slot, m);
                    }
                } else {
                    // 0x90 chr_set_motion(body, +0x60).
                    let m = self.u32(n + 0x60);
                    if let Some(api) = self.h.api.as_deref_mut() {
                        api.chr_set_motion(h, m);
                    }
                }
            }
        }
        let flags = self.u16(n + 0x90);
        if flags & 2 != 0
            && self.u32(n + 0x58) == 0
            && let Some(api) = self.h.api.as_deref_mut()
        {
            if monster {
                api.hide_effect(h, true);
            } else {
                api.set_visible(slot, 2, 0);
            }
        }
        let count = self.u32(n + 0x58).wrapping_sub(1);
        self.set_u32(n + 0x58, count);
        if monster {
            return;
        }
        if flags & 4 != 0 {
            let wait = self.u16(n + 0x94);
            if wait != 0 {
                self.set_u16(n + 0x94, wait - 1);
                return;
            }
            let left = self.u32(n + 0x5c) as i32;
            if left == 0 {
                self.set_u16(n + 0x90, flags & 0xfffb);
                return;
            }
            let left = left - 1;
            self.set_u32(n + 0x5c, left as u32);
            let d = sub4(self.vec(n + 0x1c), self.vec(n + 0x2c));
            let by = self.f32(n + 0x70);
            let d = if by == 0.0 { [0.0; 4] } else { scale4(d, 1.0 / by) };
            // (The count as an unsigned number: the int's value, 2^32 added below zero.)
            let k = (f64::from(left) + if left < 0 { 4_294_967_296.0 } else { 0.0 }) as f32;
            let d = scale4(d, k);
            let p = add4(self.vec(n + 0x2c), d);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.set_place(slot, p);
            }
        } else if flags & 8 != 0 {
            let at = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(slot));
            let d = scale4(sub4(self.vec(n + 0x2c), at), self.f32(n + 0x74));
            let d = [d[0], d[1], d[2], 0.0];
            let p = add4(at, d);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.set_place(slot, p);
            }
        } else if flags & 0x40 != 0 {
            self.chr_rise(n, slot);
        }
    }

    /// EgoChr's rise and fall (flag 0x40): the height (+0x78) eased by +0x7c and +0x88, landing on the ground
    /// (+0x92 the bounces left; the gravity mode back at the last).
    fn chr_rise(&mut self, n: u32, slot: u8) {
        let y = self.f32(n + 0x78) - self.f32(n + 0x7c);
        let k = self.f32(n + 0x88);
        let ease = (y - k) * k;
        self.set_f32(n + 0x78, if y < 0.0 { ease + y } else { y - ease });
        let Some(api) = self.h.api.as_deref() else { return };
        let mut at = api.home_place_now(slot);
        let mut y = at[1] - self.f32(n + 0x78);
        at[1] = y;
        // (794fb0: the slot's character's ground, 0 without one.)
        let mut ground = match api.chr_handle(slot) {
            0 => 0.0,
            h => api.chr_ground(h),
        };
        if api.height_mode(slot) != 0 {
            ground += api.home_height(slot);
        }
        if ground <= y {
            let f = self.u16(n + 0x90) | 0x400;
            self.set_u16(n + 0x90, f);
            let left = self.u16(n + 0x92).wrapping_sub(1);
            self.set_u16(n + 0x92, left);
            if left == 0 {
                let old = self.u32(n + 0x64) as i32;
                if let Some(api) = self.h.api.as_deref_mut() {
                    api.set_gravity(slot, old);
                }
                let f = self.u16(n + 0x90) & 0xffbf;
                self.set_u16(n + 0x90, f);
                y = ground;
            } else {
                let up = self.f32(n + 0x84) * self.f32(n + 0x80);
                y = ground - up;
                self.set_f32(n + 0x78, up);
            }
            at[1] = y;
        }
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_place(slot, at);
        }
    }

    // Parts.

    /// EgoNdPart's construction (10003590): a part of the group's record `index` (the group's +0x10 table) at
    /// +0x60, started with the own flag up; its place matrix node, its environment; its value the group's
    /// (index + 2)-th vector.
    pub fn part_init(&mut self, n: u32, parent: u32, place: u32, group: u32, env: u32, index: u32) {
        self.node_init(n, Class::NdPart, parent);
        self.set_u32(n + 0x4c, place);
        self.set_u32(n + 0x50, env);
        self.set_u32(n + 0xe8, 0);
        self.set_u32(n + 0xec, 0);
        if env != self.eg.layout.file.env {
            self.gap("a part in another particle environment");
        }
        let records = self.u32(group + 0x10);
        let record = self.u32(records + 4 * index);
        let mut part = Part::default();
        self.part_with(&mut part, true, |r, part| *part = Part::start(r, 0x1000, record));
        part_store(&mut self.e.space, n + 0x60, &part);
        let v = self.vec(group + (index + 2) * 0x10);
        self.set_vec(n + node::VALUE, v);
        self.set_u32(n + 0xf4, 0);
        self.set_u32(n + 0xe0, 0);
    }

    /// Run `f` on `part` in the particle runtime with the effect's matrices.
    fn part_with<T>(
        &mut self,
        part: &mut Part,
        own: bool,
        f: impl FnOnce(&mut super::Run, &mut Part) -> T,
    ) -> T {
        let screen = self.mat(self.eg.layout.file.screen);
        let mut space = std::mem::take(&mut self.e.space);
        let out = self.e.run_part_on(&mut space, self.h, own, screen, part, f);
        self.e.space = space;
        out
    }

    /// Run `f` in the particle runtime for the threads of an EgoThCst.
    pub(super) fn threads_with<T>(&mut self, f: impl FnOnce(&mut super::Run) -> T) -> T {
        self.part_with(&mut Part::default(), false, |r, _| f(r))
    }

    /// EgoNdPart's run (10003660): after its delay (+0xec) and unless stopped (+0xe8 bit 1): a colour fade
    /// (+0xe8 bit 0, the part's colour from +0x3c to +0x2c over +0xe6 frames), the frame matrix (the place node's
    /// world matrix, its rows by the value), the part's scale, the step with the own flag up (done: freed and
    /// out of the tree, +0xe8 bit 2); +0xe0 its per-object functions.
    fn part_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) || self.u32(n + 0xe8) & 2 != 0 {
            return;
        }
        let paused = *self.h.paused;
        if (self.u32(n + 0xec) as i32) >= 1 {
            if !paused {
                let d = self.u32(n + 0xec).wrapping_sub(1);
                self.set_u32(n + 0xec, d);
            }
            return;
        }
        if !paused && self.u32(n + 0xe8) & 1 != 0 {
            let (left, all) = (self.u16(n + 0xe4) as i16, self.u16(n + 0xe6) as i16);
            let k = f32::from(left) / f32::from(all);
            for c in 0..4 {
                let (to, from) = (self.f32(n + 0x2c + 4 * c), self.f32(n + 0x3c + 4 * c));
                self.set_u16(n + 0xd0 + 2 * c, (((to - from) * k + from) * 4096.0) as i32 as u16);
            }
            if left == 0 {
                let f = self.u32(n + 0xe8) & !1;
                self.set_u32(n + 0xe8, f);
            }
            self.set_u16(n + 0xe4, left.wrapping_sub(1) as u16);
        }
        self.part_step(n, 0);
    }

    /// EgoWotPart's construction (100065a0 in 0424): a part of the group's record `index` under the second root, which a
    /// callback of the frame's end draws.
    pub(super) fn last_part_init(&mut self, n: u32, place: u32, index: u32) {
        let (f, group) = (self.eg.layout.file, self.eg.group);
        self.part_init(n, f.roots[1], place, group, f.env, index);
        let class = self.descriptor(Class::WotPart);
        self.set_u32(n + node::CLASS, class);
        self.set_u32(n + 0xf8, 0);
    }

    /// 10006720 in 0424 (list 0x40 of the frame's end): the second root's EgoWotParts, each over the depth cleared before it.
    pub(super) fn last_parts_run(&mut self) {
        self.eg.finals_from = None;
        let root = self.eg.layout.file.roots[1];
        let mut n = self.u32(root + node::LAST);
        while n != root && n != 0 {
            let next = self.u32(n + node::NEXT);
            if self.class(n) == Some(Class::WotPart) && self.u32(n + 0xe8) & 2 == 0 {
                self.eg.finals_from.get_or_insert(self.e.render.len());
                if let Some(depth) = self.h.api.as_deref_mut().and_then(|api| api.depth_clear(0, false)) {
                    self.e.render.push(super::RenderCall::DepthClear(depth));
                }
                self.part_step(n, 0);
            }
            n = next;
        }
    }

    /// The rest of a part's run: `by` 0x10 for an EgoNdPartL, whose fields past its value lie that much further on.
    fn part_step(&mut self, n: u32, by: u32) {
        let paused = *self.h.paused;
        let place = self.u32(n + by + 0x4c);
        let v = self.vec(n + node::VALUE);
        let mut frame = self.mat(place + mat::WORLD);
        for r in 0..3 {
            let row: [f32; 4] = std::array::from_fn(|k| frame[r * 4 + k]);
            frame[r * 4..r * 4 + 4].copy_from_slice(&scale4(row, v[r]));
        }
        let k = self.f32(place + mat::SCALE + 0xc);
        let s = mul4([v[0] * k, v[1] * k, v[2] * k, v[3]], self.vec(place + mat::SCALE));
        let n = n + by;
        self.set_vec(n + 0xc0, [s[0], s[1], s[2], 1.0]);
        self.e.frame = frame;
        self.e.camera = mul(&self.e.world, &frame);
        self.e.view = self.e.camera;
        let mut part = part_load(&self.e.space, n + 0x60);
        let done = self.part_with(&mut part, true, |r, part| part.update(r, 0x30));
        part_store(&mut self.e.space, n + 0x60, &part);
        if done {
            let mut part = part_load(&self.e.space, n + 0x60);
            self.part_with(&mut part, false, |r, part| part.free(r));
            part_store(&mut self.e.space, n + 0x60, &part);
            self.unlink(n - by);
            let f = self.u32(n + 0xe8) | 4;
            self.set_u32(n + 0xe8, f);
        }
        if !paused && self.u32(n + 0xe0) != 0 && self.eg.layout.dll == Dll::IxionSummon {
            super::ixion_summon::pieces(self, n);
        } else if !paused && self.u32(n + 0xe0) != 0 {
            self.gap("0x280 (716710): a part's per-object functions");
        }
    }

    /// EgoNdPartL's construction (100041b0 in 0203): a part lit by the colour ramp `light`, its own colours 1.
    pub fn lit_part_init(&mut self, n: u32, parent: u32, place: u32, group: u32, index: u32, light: u32) {
        let env = self.eg.layout.file.env;
        self.node_init(n, Class::NdPartL, parent);
        self.set_u32(n + 0x5c, place);
        self.set_u32(n + 0x60, env);
        self.set_u32(n + 0xf8, 0);
        self.set_u32(n + 0xfc, 0);
        let records = self.u32(group + 0x10);
        let record = self.u32(records + 4 * index);
        let mut part = Part::default();
        self.part_with(&mut part, true, |r, part| *part = Part::start(r, 0x1000, record));
        part_store(&mut self.e.space, n + 0x70, &part);
        let v = self.vec(group + (index + 2) * 0x10);
        self.set_vec(n + node::VALUE, v);
        self.set_u32(n + 0x104, 0);
        self.set_u32(n + 0xf0, 0);
        self.set_u32(n + 0x108, light);
        self.set_vec(n + 0x4c, [4096.0; 4]);
    }

    /// EgoNdPartL's run (100042a0 in 0203): its colours the ramp's times its own, then as any part.
    fn lit_part_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) || self.u32(n + 0xf8) & 2 != 0 {
            return;
        }
        let paused = *self.h.paused;
        let delay = self.u32(n + 0xfc);
        if delay as i32 >= 1 {
            if !paused {
                self.set_u32(n + 0xfc, delay.wrapping_sub(1));
            }
            return;
        }
        let flags = self.u32(n + 0xf8);
        if !paused && flags & 1 != 0 {
            let left = self.u16(n + 0xf4);
            if left == 0 {
                self.set_u32(n + 0xf8, flags & !1);
            }
            self.set_u16(n + 0xf4, left.wrapping_sub(1));
        }
        let light = self.u32(n + 0x108);
        for k in 0..4 {
            let v = self.f32(light + 0x1c + 4 * k) * self.f32(n + 0x4c + 4 * k);
            self.set_u16(n + 0xe0 + 2 * k, v as i32 as u16);
        }
        self.part_step(n, 0x10);
    }

    /// EgoNdPart's free (10003a30): the part freed and the node out of the tree.
    pub fn part_free(&mut self, n: u32) {
        let mut part = part_load(&self.e.space, n + 0x60);
        self.part_with(&mut part, false, |r, part| part.free(r));
        part_store(&mut self.e.space, n + 0x60, &part);
        self.unlink(n);
    }

    /// EgoNdPart's end (100039e0): the part freed unless it is.
    pub fn part_end(&mut self, n: u32) {
        if self.u32(n + 0xe8) & 4 == 0 {
            let mut part = part_load(&self.e.space, n + 0x60);
            self.part_with(&mut part, false, |r, part| part.free(r));
            part_store(&mut self.e.space, n + 0x60, &part);
        }
    }

    // Sounds.

    /// EgoSe's construction (10004060): sound `index` of the file's OEF2 (kind 6) at the place of the vector
    /// node in the matrix node; volume 0x100, the 3D call's 0x40, no flags.
    pub fn se_init(&mut self, n: u32, parent: u32, mat: u32, vec: u32, file: u32, index: u32) {
        self.node_init(n, Class::Se, parent);
        let record = relocate::oef2_get(&self.e.space, file, 6, index);
        self.set_u32(n + 0x24, record);
        self.set_u32(n + 0x1c, mat);
        self.set_u32(n + 0x20, vec);
        self.set_u32(n + 0x34, 0x40);
        self.set_u32(n + 0x28, 0x100);
        self.set_u32(n + 0x2c, 0);
    }

    /// EgoSe's run (100040e0): the place (the matrix node's world matrix by the vector); flag 1: started when
    /// its count (+0x30) runs out (flag 2: the plain 3D call 0x370, else 0x624 at the place); else it follows
    /// the place (0x660) unless flag 2.
    fn se_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) {
            return;
        }
        let (m, v) = (self.u32(n + 0x1c), self.u32(n + 0x20));
        self.run_node(v, w.frame);
        self.run_node(m, w.frame);
        let at = apply4(&self.mat(m + mat::WORLD), self.vec(v + node::VALUE));
        let (record, volume, flags) = (self.u32(n + 0x24), self.u32(n + 0x28) as i32, self.u32(n + 0x2c));
        let record = super::sdk::EffectSound::of(&self.e.space, record);
        if flags & 1 == 0 {
            if flags & 2 == 0
                && let Some(api) = self.h.api.as_deref_mut()
            {
                api.sound_move(record, at, volume);
            }
            return;
        }
        let count = self.u32(n + 0x30);
        self.set_u32(n + 0x30, count.wrapping_sub(1));
        if count != 0 {
            return;
        }
        if let Some(api) = self.h.api.as_deref_mut() {
            if flags & 2 == 0 {
                api.sound_play(record, at, volume);
            } else {
                api.sound_on(record, self.e.space.u32(n + 0x34) as i32, volume);
            }
        }
        self.set_u32(n + 0x2c, flags & !1);
    }

    // Targets.

    /// The engine's target list of `slot` (MsGetTargetList: its slots in the record's +0xd40) at its place, and
    /// the count.
    pub fn target_list(&mut self, slot: u8) -> (u32, u32) {
        let list = self.h.api.as_deref_mut().map_or(Vec::new(), |x| x.target_list(slot));
        let at = TARGET_LISTS + u32::from(slot & 0x1f) * 0x20;
        for (k, &t) in list.iter().enumerate().take(0x20) {
            self.set_u8(at + k as u32, t);
        }
        (at, list.len() as u32)
    }

    /// EgoTgts's construction (10006000 in 0405): `slot`'s targets (+0x4e0 the list, +0x4dc the count), an EgoChr
    /// for each at +0x1c + i·0x98 under `parent` (+0x4e4 / +0x4ec kept).
    pub fn tgts_init(&mut self, n: u32, parent: u32, slot: u32, keep: u32, flags: u8) {
        self.node_init(n, Class::Tgts, parent);
        self.set_u32(n + 0x4e4, keep);
        self.set_u8(n + 0x4ec, flags);
        self.set_u32(n + 0x4e8, slot);
        let (list, count) = self.target_list(slot as u8);
        self.set_u32(n + 0x4dc, count);
        self.set_u32(n + 0x4e0, list);
        for i in 0..count {
            let t = u32::from(self.u8(list + i));
            self.chr_init(n + 0x1c + i * 0x98, parent, t, 0);
        }
    }

    // Lights.

    /// The light blocks set up (10001b60 in 0405): each block's four floats 1, the fog limit kept (0xc58).
    fn light_init(&mut self) {
        let f = self.eg.layout.file;
        if f.lights.contains(&0) {
            self.gap("the colour ramps' light blocks (this file keeps none)");
            return;
        }
        for k in 0..4 {
            for b in f.lights {
                self.set_f32(b + 4 * k, 1.0);
            }
        }
        let fog = self.h.api.as_deref().map_or(0.0, |x| x.fog_limit());
        self.set_f32(f.fog, fog);
    }

    /// EgoBgVal's construction (10001340 in 0405): the light blocks; the background colour kept (+0x8c, 0x52c),
    /// the scene's second colour kept as floats (+0x7c, 0x8b8), multipliers and offsets 1 and still, the multipliers set
    /// (0x584), display flag 4 set; eased (flag 1) at 1 a frame, done (+0xa0) 1, the threshold 0.005.
    pub fn colour_init(&mut self, n: u32, parent: u32) {
        self.node_init(n, Class::BgVal, parent);
        self.light_init();
        let back = self.h.api.as_deref().map_or([0; 4], |x| x.back_colour());
        for (k, v) in back.iter().enumerate() {
            self.set_u32(n + 0x8c + 4 * k as u32, *v as u32);
        }
        // 0x8b8 (908980): the fog colour (DAT 18df140), kept as floats.
        let fog = self.h.api.as_deref().map_or([0; 4], |x| x.fog_colour());
        for (k, v) in fog.iter().enumerate() {
            self.set_f32(n + 0x7c + 4 * k as u32, *v as f32);
        }
        for k in 0..4 {
            let at = 4 * k;
            self.set_f32(n + 0x1c + at, 1.0);
            self.set_f32(n + 0x2c + at, 1.0);
            self.set_f32(n + 0x3c + at, 0.0);
            self.set_f32(n + 0x4c + at, 1.0);
            self.set_f32(n + 0x5c + at, 1.0);
            self.set_f32(n + 0x6c + at, 0.0);
        }
        let m = self.vec(n + 0x1c);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_colour_mul(m);
            api.display_set(4);
        }
        self.set_u32(n + 0xac, 1);
        self.set_f32(n + 0xa4, 1.0);
        self.set_f32(n + 0xa8, f32::from_bits(0x3ba3_d70a));
        self.set_f32(n + 0xa0, 1.0);
    }

    /// A colour ramp started (the files' inlined 10006790): by `k` a frame from where it is to its targets.
    pub fn colour_ramp(&mut self, n: u32, k: f32) {
        let f = self.u32(n + 0xac) & !1;
        self.set_u32(n + 0xac, f);
        self.colour_steps(n, k);
    }

    /// A colour ramp to its end (the files' inlined 10006870): as [`Ctx::colour_ramp`], ending at `end`.
    pub fn colour_ramp_end(&mut self, n: u32, k: f32, end: f32) {
        self.colour_steps(n, k);
        let f = self.u32(n + 0xac) & !1 | 4;
        self.set_u32(n + 0xac, f);
        self.set_f32(n + 0xa4, end);
    }

    fn colour_steps(&mut self, n: u32, k: f32) {
        self.set_f32(n + 0x9c, k);
        self.set_f32(n + 0xa0, 0.0);
        for c in 0..4 {
            let at = 4 * c;
            let a = self.f32(n + 0x2c + at) - self.f32(n + 0x1c + at);
            self.set_f32(n + 0x3c + at, a);
            let b = self.f32(n + 0x5c + at) - self.f32(n + 0x4c + at);
            self.set_f32(n + 0x6c + at, b);
        }
    }

    /// EgoBgAmb's run (10001190): the ambient value (+0x1c) stepped toward +0x2c (+0x54 0: by +0x3c · +0x4c
    /// while +0x50 < 1, then set; else eased by +0x4c), then the scene's ambient (0xc5c) set from it.
    fn ambient_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) {
            return;
        }
        let k = self.f32(n + 0x4c);
        if self.u32(n + 0x54) == 0 {
            if self.f32(n + 0x50) < 1.0 {
                for c in 0..4 {
                    let v = self.f32(n + 0x3c + 4 * c) * k + self.f32(n + 0x1c + 4 * c);
                    self.set_f32(n + 0x1c + 4 * c, v);
                }
                let t = k + self.f32(n + 0x50);
                self.set_f32(n + 0x50, t);
            } else {
                let to = self.vec(n + 0x2c);
                self.set_vec(n + 0x1c, to);
            }
        } else {
            for c in 0..4 {
                let (v, to) = (self.f32(n + 0x1c + 4 * c), self.f32(n + 0x2c + 4 * c));
                self.set_f32(n + 0x1c + 4 * c, (to - v) * k + v);
            }
        }
        let rgb: [f32; 3] = std::array::from_fn(|c| {
            (self.f32(n + 0x1c + 4 * c as u32) * 0.007_812_5 + self.f32(n + 0x5c + 4 * c as u32)) - 1.0
        });
        self.ambient(rgb);
    }

    /// EgoBgAmb's construction (10002150 in 0153): 128 and still, the scene's ambient kept (0xc60).
    pub fn ambient_init(&mut self, n: u32, parent: u32) {
        self.node_init(n, Class::BgAmb, parent);
        self.set_vec(n + 0x1c, [128.0; 4]);
        self.set_vec(n + 0x2c, [128.0; 4]);
        let kept = self.h.api.as_deref().map_or([0.0; 3], |x| x.ambient());
        for (k, v) in kept.into_iter().enumerate() {
            self.set_f32(n + 0x5c + 4 * k as u32, v);
        }
        self.set_u32(n + 0x54, 1);
    }

    /// EgoBgAmb's end (10001110): out of the tree, the kept ambient (+0x5c) back.
    pub fn ambient_end(&mut self, n: u32) {
        self.unlink(n);
        let rgb = [self.f32(n + 0x5c), self.f32(n + 0x60), self.f32(n + 0x64)];
        self.ambient(rgb);
    }

    /// 0xc5c (643270): the scene context's +0x0..+0x8 (the application's +0x50..), the fog colour the getters
    /// (908980) give while the colour transform is on.
    fn ambient(&mut self, rgb: [f32; 3]) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_ambient(rgb);
        }
    }

    /// EgoBgVal's run (10001470): the colour multipliers (+0x1c) and offsets (+0x4c) stepped toward +0x2c / +0x5c
    /// (flag 1: eased by +0x9c, else by the steps +0x3c / +0x6c while +0xa0 < 1), set (0x584, 0x530 the kept
    /// background colour (+0x8c) by the multipliers, 0xa74 the kept colours (+0x7c) by the offsets), the light
    /// level; above / below +0xa8 the display flag 1 set / cleared (flag 2); flag 4: its end once +0xa0 ≥ +0xa4.
    fn colour_run(&mut self, w: &mut W) {
        let n = w.node;
        if !self.children_first(w) {
            return;
        }
        let flags = self.u32(n + 0xac);
        let k = self.f32(n + 0x9c);
        if flags & 1 == 0 {
            let t = k + self.f32(n + 0xa0);
            self.set_f32(n + 0xa0, t);
            if t < 1.0 {
                for c in 0..4 {
                    let a = self.f32(n + 0x3c + 4 * c) * k + self.f32(n + 0x1c + 4 * c);
                    self.set_f32(n + 0x1c + 4 * c, a);
                    let b = self.f32(n + 0x6c + 4 * c) * k + self.f32(n + 0x4c + 4 * c);
                    self.set_f32(n + 0x4c + 4 * c, b);
                }
            } else {
                self.set_f32(n + 0xa0, 1.0);
                for c in 0..4 {
                    let a = self.f32(n + 0x2c + 4 * c);
                    self.set_f32(n + 0x1c + 4 * c, a);
                    let b = self.f32(n + 0x5c + 4 * c);
                    self.set_f32(n + 0x4c + 4 * c, b);
                }
            }
        } else {
            for c in 0..4 {
                let (a, ta) = (self.f32(n + 0x1c + 4 * c), self.f32(n + 0x2c + 4 * c));
                self.set_f32(n + 0x1c + 4 * c, (ta - a) * k + a);
                let (b, tb) = (self.f32(n + 0x4c + 4 * c), self.f32(n + 0x5c + 4 * c));
                self.set_f32(n + 0x4c + 4 * c, (tb - b) * k + b);
            }
            let t = self.f32(n + 0xa0);
            self.set_f32(n + 0xa0, (1.0 - t) * k + t);
        }
        let m = self.vec(n + 0x1c);
        let back: [i32; 4] =
            std::array::from_fn(|c| (self.u32(n + 0x8c + 4 * c as u32) as i32 as f32 * m[c]) as i32);
        let add: [i32; 4] = std::array::from_fn(|c| {
            (self.f32(n + 0x7c + 4 * c as u32) * self.f32(n + 0x4c + 4 * c as u32)) as i32
        });
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_colour_mul(m);
            api.set_back_colour(back);
        }
        // 0xa74 (90a2c0): the fog colour, the kept one times the second values.
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_fog_colour(add);
        }
        self.light_level(m);
        let limit = self.f32(n + 0xa8);
        let flags = self.u32(n + 0xac);
        if flags & 2 == 0 {
            if limit <= m[0] && limit <= m[1] && limit <= m[2] {
                if let Some(api) = self.h.api.as_deref_mut() {
                    api.display_set(1);
                }
                self.set_u32(n + 0xac, flags | 2);
            }
        } else if m[0] < limit && m[1] < limit && m[2] < limit {
            if let Some(api) = self.h.api.as_deref_mut() {
                api.display_clear(1);
            }
            self.set_u32(n + 0xac, flags & !2);
        }
        if self.u32(n + 0xac) & 4 != 0 && self.f32(n + 0xa4) <= self.f32(n + 0xa0) {
            self.colour_end(n);
        }
    }

    /// EgoBgVal's end (10001340): out of the tree; the background colour (+0x8c) and the colours (+0x7c, as
    /// ints) back, multipliers 1, display flags 4 cleared and 1 set, the light level 1, the fog limit kept.
    pub fn colour_end(&mut self, n: u32) {
        self.unlink(n);
        let back: [i32; 4] = std::array::from_fn(|c| self.u32(n + 0x8c + 4 * c as u32) as i32);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_back_colour(back);
            api.set_colour_mul([1.0; 4]);
            api.display_clear(4);
            api.display_set(1);
        }
        let fog: [i32; 4] = std::array::from_fn(|c| self.f32(n + 0x7c + 4 * c as u32) as i32);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_fog_colour(fog);
        }
        self.light_level([1.0; 4]);
        let fog = self.f32(self.eg.layout.file.fog);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_fog_limit(fog);
        }
    }

    /// 10001870: the light level (each part kept in 0.01–100): the scene's lights scaled by its ratio to the one
    /// set last (0xc84 with the largest of the first three).
    fn light_level(&mut self, v: [f32; 4]) {
        let v = v.map(|x| {
            let x = if x <= 0.01 { 0.01 } else { x };
            if 100.0 <= x { 100.0 } else { x }
        });
        let last = self.vec(self.eg.layout.file.light);
        let r: [f32; 4] = std::array::from_fn(|i| v[i] / last[i]);
        let mut top = if r[0] <= r[1] { r[1] } else { r[0] };
        if top <= r[2] {
            top = r[2];
        }
        // 0xc84 (643630): the scene's colour scale times the ratios (its other arguments, the alpha's ratio and
        // the largest one twice, are not read).
        let _ = top;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.scale_light_colour([r[0], r[1], r[2]]);
        }
        let at = self.eg.layout.file.light;
        self.set_vec(at, v);
    }
}

impl Effect {
    pub(super) fn ego_start(&mut self, eg: &mut Ego, h: &mut Host, id: u32) {
        let mut c = Ctx { e: self, eg, h };
        match c.eg.layout.dll {
            Dll::Fire | Dll::Strike => super::ego_files::fire_start(&mut c, id),
            Dll::Element => super::ego_files::element_start(&mut c, id),
            Dll::Task => {
                super::ego_files::task_start(&mut c, id);
                super::ego_foes::start(&mut c);
            }
            Dll::Throw => super::ego_files::throw_start(&mut c, id),
            Dll::RisingSummon => super::ego_files::rising_start(&mut c, id),
            Dll::WaterPlunge => super::event_effects_bjyt::plunge_start(&mut c, id),
            Dll::StoneBody => super::stone_body::start(&mut c, id),
            Dll::FoeEnd => super::ego_events::start(&mut c, id),
            Dll::EnergyRay => super::energy_ray::start(&mut c, id),
            Dll::IxionSummon => super::ixion_summon::start(&mut c, id),
            Dll::JechtShot => super::jecht_shot::start(&mut c, id),
            Dll::ThorsHammer => super::thors_hammer::start(&mut c, id),
            Dll::AnimaSummon => super::anima_summon::start(&mut c, id),
            Dll::Ultima => super::ultima::start(&mut c, id),
            Dll::UltimaFury => super::ultima_fury::start(&mut c, id),
        }
    }

    /// The overlay's stop entry (MsEffectFree): nothing in Fire's shape; 0178 ends its two characters.
    pub(super) fn ego_stop(&mut self, eg: &mut Ego, h: &mut Host) {
        let mut c = Ctx { e: self, eg, h };
        match c.eg.layout.dll {
            Dll::Throw => super::ego_files::throw_stop(&mut c),
            Dll::RisingSummon => super::ego_files::rising_stop(&mut c),
            Dll::EnergyRay => super::energy_ray::stop(&mut c),
            Dll::IxionSummon => super::ixion_summon::stop(&mut c),
            Dll::JechtShot => super::jecht_shot::stop(&mut c),
            Dll::ThorsHammer => super::thors_hammer::stop(&mut c),
            Dll::AnimaSummon => super::anima_summon::stop(&mut c),
            Dll::StoneBody => super::stone_body::stop(&mut c),
            _ if c.eg.layout.magic == 513 => super::camisade::stop(&mut c),
            _ => {}
        }
    }

    pub(super) fn ego_run(&mut self, eg: &mut Ego, h: &mut Host) {
        let mut c = Ctx { e: self, eg, h };
        match c.eg.layout.dll {
            Dll::EnergyRay => super::energy_ray::ready(&mut c),
            Dll::AnimaSummon => super::anima_summon::ready(&mut c),
            Dll::IxionSummon => super::ixion_summon::ready(&mut c),
            Dll::JechtShot => super::jecht_shot::ready(&mut c),
            Dll::ThorsHammer => super::thors_hammer::ready(&mut c),
            _ if waits(c.eg.layout.magic) => super::ego_files::ready(&mut c, 1),
            _ => super::ego_files::ready_at_once(&mut c),
        }
    }

    pub(super) fn ego_draw(&mut self, eg: &mut Ego, h: &mut Host) {
        self.render.clear();
        let mut c = Ctx { e: self, eg, h };
        match c.eg.layout.dll {
            Dll::Fire
            | Dll::Strike
            | Dll::Element
            | Dll::Task
            | Dll::Throw
            | Dll::RisingSummon
            | Dll::Ultima
            | Dll::UltimaFury
            | Dll::WaterPlunge
            | Dll::StoneBody
            | Dll::FoeEnd => super::ego_files::draw(&mut c),
            Dll::EnergyRay => super::energy_ray::draw(&mut c),
            Dll::IxionSummon => super::ixion_summon::draw(&mut c),
            Dll::JechtShot => super::jecht_shot::draw(&mut c),
            Dll::ThorsHammer => super::thors_hammer::draw(&mut c),
            Dll::AnimaSummon => super::anima_summon::draw(&mut c),
        }
    }
}
