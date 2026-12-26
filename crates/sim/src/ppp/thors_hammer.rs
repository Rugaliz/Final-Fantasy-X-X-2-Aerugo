//! Thor's Hammer, Ixion's overdrive: he gathers the lightning in his horn, throws his targets up into the storm and sends the bolt
//! through them. The player's (0155) and its short form (0609), a foe's (0164: Dark Ixion's, Belgemine's) and its short form (0613).
//! The short forms begin with the bolt; a foe's leaves its targets on the ground.
//!
//! Decompiles: work/magic/ego/own_155.c, own_609.c, own_164.c, own_613.c (the addresses below are 0155's).

use super::ego::{Class, Ctx, EgoFile, mat, node, sub4};
use super::ego_camera as cam;
use super::ego_files::random_unit;
use super::ego_threads as threads;
use super::ego_walk::{HANDLE, colours_to};
use super::summon_scene::blur;
use super::ultima::{flash, flash_init};
use super::{relocate, sdk};
use crate::chr::elements::apply4;

const STATE: u32 = 0x18;
const OVER: u32 = 10000;

/// The scene's frames, those since its last event; the camera script's the same.
mod scene {
    pub const FRAMES: u32 = 0x28;
    pub const SINCE: u32 = 0x2c;
}
mod shot {
    /// What it is at: the eye's way back, the picture's shift, by how much the focus sinks; its roll.
    pub const A: u32 = 0x1c;
    pub const B: u32 = 0x20;
    pub const C: u32 = 0x24;
    pub const SINKS: u32 = 0x28;
    pub const NEARS: u32 = 0x2c;
    pub const FRAMES: u32 = 0x34;
    pub const SINCE: u32 = 0x38;
    pub const ROLL: u32 = 0x3c;
}
/// His motions', the targets' lift's and the bolts' tasks.
mod moves {
    pub const FRAMES: u32 = 0x2c;
    pub const SINCE: u32 = 0x30;
}
mod lift {
    pub const FRAMES: u32 = 0x2c;
    pub const SINCE: u32 = 0x30;
    /// A bit for each target that has not come down yet.
    pub const PENDING: u32 = 0x34;
    pub const SOUNDS: u32 = 0x38;
}
mod bolts {
    pub const FRAMES: u32 = 0x3c;
    pub const SINCE: u32 = 0x40;
}

/// An EgoTgts of these files: where each target is from their middle; each target's record (its character first); the middle, its
/// size, angles and matrix; how fast they fall faster, their count.
struct Group {
    first: u32,
    stride: u32,
    matrix: u32,
    middle: u32,
    size: u32,
    angles: u32,
    pull: u32,
    count: u32,
    flags: u32,
}
const FROM_MIDDLE: u32 = 0x2c;
/// The player's; a foe's (a record shorter, 0x10 further; the point of the one it always aims at: 0xac).
const PLAYERS: Group = Group {
    first: 0xac,
    stride: 0x278,
    matrix: 0x146c,
    middle: 0x15b8,
    size: 0x15e4,
    angles: 0x1610,
    pull: 0x1640,
    count: 0x163c,
    flags: 0x1650,
};
const FOES: Group = Group {
    first: 0xbc,
    stride: 0x274,
    matrix: 0x145c,
    middle: 0x15a8,
    size: 0x15d4,
    angles: 0x1600,
    pull: 0x1630,
    count: 0x162c,
    flags: 0x1640,
};
const ONE_AIM: u32 = 0xac;
/// The group's flags: each where it is from the middle; falling; aimed at the one.
const TOGETHER: u8 = 2;
const FALLS: u8 = 4;
const AT_ONE: u8 = 8;
/// A target's record: its matrix, angles, place and size; its speed, how often it hit the ground, whether it lies still, how it
/// turns as it falls, how far over the ground it was.
mod target {
    pub const MATRIX: u32 = 0x98;
    pub const ANGLES: u32 = 0x1e4;
    pub const PLACE: u32 = 0x210;
    pub const SIZE: u32 = 0x23c;
    pub const SPEED: u32 = 0x268;
    pub const BOUNCES: u32 = 0x26c;
    pub const LIES: u32 = 0x26e;
    pub const TURNS: u32 = 0x270;
    pub const OVER_GROUND: u32 = 0x274;
}
/// The model that lies as high as it floats (0x1079); the one a foe's hammer always aims at (0x1084); those that are not hidden with
/// the others.
const KEEPS_ITS_HEIGHT: u32 = 0x1079;
const AIMED_AT: u32 = 0x1084;
const NOT_HIDDEN: [u32; 3] = [0x106a, 0x10f8, 0x10fa];
/// The point of a target the bolt goes through.
const HEART: u32 = 0x11;

/// Where a file keeps a part: its scale, its matrix, the part; its place if it has one of its own.
#[derive(Clone, Copy)]
struct Light {
    scale: u32,
    matrix: u32,
    part: u32,
    place: u32,
}

/// Where a file keeps its nodes.
struct Nodes {
    file: EgoFile,
    camera_tag: u32,
    camera_roots: [u32; 2],
    /// Its tasks and their jobs: the scene, the camera, his motions, the bolts, the targets (0: a foe's has none).
    tasks: [u32; 5],
    jobs: [u32; 5],
    /// He: his character, where he stands, how he is turned, the matrix of that.
    aeon: u32,
    place: u32,
    angles: u32,
    stands: u32,
    /// The camera: what it looks past and how it is turned about that, the matrix of that; what it looks at, from where.
    past: u32,
    round: u32,
    about: u32,
    focus: u32,
    eye: u32,
    camera: u32,
    targets: u32,
    colours: u32,
    /// The targets' middle; the horn's matrix, its tip, a point over it.
    middle: u32,
    horn: u32,
    tip: u32,
    over: u32,
    aims: [u32; 2],
    casts: [u32; 2],
    pools: [u32; 2],
    pool_sizes: [[u8; 2]; 2],
    bolts: [u32; 2],
    /// The first sound, had they all been in a row.
    sounds: u32,
    /// The picture's blur about him, about his hoof.
    blurs: [u32; 2],
    flash: u32,
    /// What gathers at the horn; at his far hoof; at the near one; round the horn; at its tip; about the targets.
    gathers: Light,
    far_hoof: Light,
    near_hoof: Light,
    round_horn: Light,
    at_tip: Light,
    hits: Light,
    /// The targets' landing: the first one's place, scale, matrix and part.
    landings: [u32; 4],
}

const fn light(scale: u32, matrix: u32, part: u32, place: u32) -> Light {
    Light { scale, matrix, part, place }
}

const FULL: Nodes = Nodes {
    file: EgoFile {
        oef2: 0x1000_ffc0,
        table: 0x1000_f6d8,
        env: 0x100e_677c,
        heap: 0x100e_67b0,
        heap_size: 0x10_0000,
        group: 0,
        stream: u32::MAX,
        tag: 0x1036_8ac0,
        roots: [0x1036_6f60, 0x1036_8b20],
        parts_mat: 0x1036_a7c0,
        frame: 0x100e_022c,
        held: 0x100e_0224,
        state: 0x100e_0228,
        id: 0x1036_8ad4,
        screen: 0x1036_a760,
        view: 0x1036_a920,
        view_copy: 0x1036_a9a0,
        fog: 0x1036_aa10,
        light: 0x1036_a9e0,
        lights: [0x1036_a9e0, 0x1036_a9f0, 0x1036_aa00],
        parts_place: 0x1036_a960,
        parts_angles: 0x1036_a4e0,
        parts_scale: 0x1036_70e0,
        attacker: 0x1036_a90c,
        target_count: 0x1036_a41c,
        targets: 0x1036_a7a0,
        places: 0x1036_7160,
        ground: 0x1036_6958,
        task: 0,
        job: 0,
    },
    camera_tag: 0x1036_6ee0,
    camera_roots: [0x1036_a400, 0x1036_8c60],
    tasks: [0x1036_7120, 0x1036_8ae0, 0x1036_a520, 0x1036_6f80, 0x1036_8c80],
    jobs: [0x1000_a990, 0x1000_9ae0, 0x1000_92e0, 0x1000_9970, 0x1000_9570],
    aeon: 0x1036_8958,
    place: 0x1036_6b10,
    angles: 0x1036_6f00,
    stands: 0x1036_9708,
    past: 0x1036_6bec,
    round: 0x1036_6f2c,
    about: 0x1036_9854,
    focus: 0x1036_6a20,
    eye: 0x1036_69e0,
    camera: 0x1036_6820,
    targets: 0x1036_7260,
    colours: 0x1036_8a00,
    middle: 0x1036_a420,
    horn: 0x1036_a560,
    tip: 0x1036_6960,
    over: 0x1036_69a0,
    aims: [0x1036_a6c0, 0x1036_a704],
    casts: [0x100e_4190, 0x100e_41f0],
    pools: [0x100e_4250, 0x100e_0230],
    pool_sizes: [[1, 0x60], [4, 0x40]],
    bolts: [0x1036_a460, 0x1036_a498],
    sounds: 0x1036_8b40,
    blurs: [0x1036_7058, 0x1036_6fe0],
    flash: 0x1036_8e80,
    gathers: light(0x1036_6a60, 0x1036_8f40, 0x100e_3380, 0),
    far_hoof: light(0x1036_6b94, 0x1036_9470, 0x100e_3780, 0x1036_6b68),
    near_hoof: light(0x1036_6b94, 0x1036_9324, 0x100e_3680, 0x1036_6b3c),
    round_horn: light(0x1036_6a8c, 0x1036_908c, 0x100e_3480, 0),
    at_tip: light(0x1036_6ae4, 0x1036_91d8, 0x100e_3580, 0),
    hits: light(0x1036_6bc0, 0x1036_95bc, 0x100e_3880, 0),
    landings: [0x1036_6c18, 0x1036_6d78, 0x1036_99a0, 0x100e_3980],
};

const SHORT: Nodes = Nodes {
    file: EgoFile {
        env: 0x100e_60ec,
        heap: 0x100e_6120,
        tag: 0x1036_8420,
        roots: [0x1036_68c0, 0x1036_8480],
        parts_mat: 0x1036_a120,
        frame: 0x100d_fb8c,
        held: 0x100d_fb84,
        state: 0x100d_fb88,
        id: 0x1036_8434,
        screen: 0x1036_a0c0,
        view: 0x1036_a280,
        view_copy: 0x1036_a300,
        fog: 0x1036_a370,
        light: 0x1036_a340,
        lights: [0x1036_a340, 0x1036_a350, 0x1036_a360],
        parts_place: 0x1036_a2c0,
        parts_angles: 0x1036_9e40,
        parts_scale: 0x1036_6a40,
        attacker: 0x1036_a26c,
        target_count: 0x1036_9d7c,
        targets: 0x1036_a100,
        places: 0x1036_6ac0,
        ground: 0x1036_62b8,
        ..FULL.file
    },
    camera_tag: 0x1036_6840,
    camera_roots: [0x1036_9d60, 0x1036_85c0],
    tasks: [0x1036_6a80, 0x1036_8440, 0x1036_9e80, 0x1036_68e0, 0x1036_85e0],
    jobs: [0x1000_a730, 0x1000_9c80, 0x1000_93d0, 0x1000_9a70, 0x1000_9650],
    aeon: 0x1036_82b8,
    place: 0x1036_6470,
    angles: 0x1036_6860,
    stands: 0x1036_9068,
    past: 0x1036_654c,
    round: 0x1036_688c,
    about: 0x1036_91b4,
    focus: 0x1036_6380,
    eye: 0x1036_6340,
    camera: 0x1036_6180,
    targets: 0x1036_6bc0,
    colours: 0x1036_8360,
    middle: 0x1036_9d80,
    horn: 0x1036_9ec0,
    tip: 0x1036_62c0,
    over: 0x1036_6300,
    aims: [0x1036_a020, 0x1036_a064],
    casts: [0x100e_3b00, 0x100e_3b60],
    pools: [0x100e_3bc0, 0x100d_fba0],
    pool_sizes: [[1, 0x60], [4, 0x40]],
    bolts: [0x1036_9dc0, 0x1036_9df8],
    sounds: 0x1036_84a0,
    blurs: [0, 0x1036_6940],
    flash: 0x1036_87e0,
    gathers: light(0x1036_63c0, 0x1036_88a0, 0x100e_2cf0, 0),
    far_hoof: light(0x1036_64f4, 0x1036_8dd0, 0x100e_30f0, 0x1036_64c8),
    near_hoof: light(0x1036_64f4, 0x1036_8c84, 0x100e_2ff0, 0x1036_649c),
    round_horn: light(0x1036_63ec, 0x1036_89ec, 0, 0),
    at_tip: light(0x1036_6444, 0x1036_8b38, 0x100e_2ef0, 0),
    hits: light(0x1036_6520, 0x1036_8f1c, 0x100e_31f0, 0),
    landings: [0x1036_6578, 0x1036_66d8, 0x1036_9300, 0x100e_32f0],
};

const FOE: Nodes = Nodes {
    file: EgoFile {
        env: 0x100e_84d4,
        heap: 0x100e_8510,
        tag: 0x1036_a820,
        roots: [0x1036_8cc0, 0x1036_a880],
        parts_mat: 0x1036_c320,
        frame: 0x100d_fb84 + 8,
        held: 0x100d_fb84,
        state: 0x100d_fb88,
        id: 0x1036_a834,
        screen: 0x1036_c2c0,
        view: 0x1036_c480,
        view_copy: 0x1036_c500,
        fog: 0x1036_c570,
        light: 0x1036_c540,
        lights: [0x1036_c540, 0x1036_c550, 0x1036_c560],
        parts_place: 0x1036_c4c0,
        parts_angles: 0x1036_c040,
        parts_scale: 0x1036_8e40,
        attacker: 0x1036_c46c,
        target_count: 0x1036_bf7c,
        targets: 0x1036_c300,
        places: 0x1036_8ec0,
        ground: 0x1036_86b8,
        ..FULL.file
    },
    camera_tag: 0x1036_8c40,
    camera_roots: [0x1036_bf60, 0x1036_a9c0],
    tasks: [0x1036_8e80, 0x1036_a840, 0x1036_c080, 0x1036_8ce0, 0],
    jobs: [0x1000_a770, 0x1000_9760, 0x1000_9340, 0x1000_9610, 0],
    aeon: 0x1036_a6b8,
    place: 0x1036_8870,
    angles: 0x1036_8c60,
    stands: 0x1036_b268,
    past: 0x1036_894c,
    round: 0x1036_8c8c,
    about: 0x1036_b3b4,
    focus: 0x1036_8780,
    eye: 0x1036_8740,
    camera: 0x1036_8580,
    targets: 0x1036_8fc0,
    colours: 0x1036_a760,
    middle: 0x1036_bf80,
    horn: 0x1036_c0c0,
    tip: 0x1036_86c0,
    over: 0x1036_8700,
    aims: [0x1036_c220, 0x1036_c264],
    casts: [0x100e_52e0, 0x100e_5340],
    pools: [0x100e_53a0, 0x100d_fb90],
    pool_sizes: [[1, 0x80], [4, 0x60]],
    bolts: [0x1036_bfc0, 0x1036_bff8],
    sounds: 0x1036_a8a0,
    blurs: [0x1036_8db8, 0x1036_8d40],
    flash: 0x1036_a9e0,
    gathers: light(0x1036_87c0, 0x1036_aaa0, 0x100e_44e0, 0),
    far_hoof: light(0x1036_88f4, 0x1036_afd0, 0x100e_48e0, 0x1036_88c8),
    near_hoof: light(0x1036_88f4, 0x1036_ae84, 0x100e_47e0, 0x1036_889c),
    round_horn: light(0x1036_87ec, 0x1036_abec, 0x100e_45e0, 0),
    at_tip: light(0x1036_8844, 0x1036_ad38, 0x100e_46e0, 0),
    hits: light(0x1036_8920, 0x1036_b11c, 0x100e_49e0, 0),
    landings: [0; 4],
};

const FOE_SHORT: Nodes = Nodes {
    file: EgoFile {
        env: 0x100e_60dc,
        heap: 0x100e_6110,
        tag: 0x1036_8420,
        roots: [0x1036_68c0, 0x1036_8480],
        parts_mat: 0x1036_9f20,
        frame: 0x100d_fb8c,
        held: 0x100d_fb84,
        state: 0x100d_fb88,
        id: 0x1036_8434,
        screen: 0x1036_9ec0,
        view: 0x1036_a080,
        view_copy: 0x1036_a100,
        fog: 0x1036_a170,
        light: 0x1036_a140,
        lights: [0x1036_a140, 0x1036_a150, 0x1036_a160],
        parts_place: 0x1036_a0c0,
        parts_angles: 0x1036_9c40,
        parts_scale: 0x1036_6a40,
        attacker: 0x1036_a06c,
        target_count: 0x1036_9b7c,
        targets: 0x1036_9f00,
        places: 0x1036_6ac0,
        ground: 0x1036_62b8,
        ..FULL.file
    },
    camera_roots: [0x1036_9b60, 0x1036_85c0],
    tasks: [0x1036_6a80, 0x1036_8440, 0x1036_9c80, 0x1036_68e0, 0],
    jobs: [0x1000_a2e0, 0x1000_9780, 0x1000_9310, 0x1000_9580, 0],
    stands: 0x1036_8e68,
    about: 0x1036_8fb4,
    middle: 0x1036_9b80,
    horn: 0x1036_9cc0,
    aims: [0x1036_9e20, 0x1036_9e64],
    casts: [0x100e_3af0, 0x100e_3b50],
    pools: [0x100e_3bb0, 0x100d_fb90],
    bolts: [0x1036_9bc0, 0x1036_9bf8],
    flash: 0x1036_85e0,
    gathers: light(0x1036_63c0, 0x1036_86a0, 0x100e_2ce0, 0),
    far_hoof: light(0x1036_64f4, 0x1036_8bd0, 0x100e_30e0, 0x1036_64c8),
    near_hoof: light(0x1036_64f4, 0x1036_8a84, 0x100e_2fe0, 0x1036_649c),
    round_horn: light(0x1036_63ec, 0x1036_87ec, 0, 0),
    at_tip: light(0x1036_6444, 0x1036_8938, 0x100e_2ee0, 0),
    hits: light(0x1036_6520, 0x1036_8d1c, 0x100e_31e0, 0),
    landings: [0; 4],
    ..SHORT
};

fn nodes(magic: u32) -> &'static Nodes {
    match magic {
        155 => &FULL,
        609 => &SHORT,
        164 => &FOE,
        _ => &FOE_SHORT,
    }
}

pub fn file(magic: u32) -> EgoFile {
    nodes(magic).file
}

fn of(c: &Ctx) -> &'static Nodes {
    nodes(c.eg.layout.magic)
}

fn short(c: &Ctx) -> bool {
    matches!(c.eg.layout.magic, 609 | 613)
}

fn foes(c: &Ctx) -> bool {
    matches!(c.eg.layout.magic, 164 | 613)
}

fn group(c: &Ctx) -> &'static Group {
    if foes(c) { &FOES } else { &PLAYERS }
}

/// The battles with a camera of their own, by their labels: on Sin's back (ssbt02, ssbt03), in his city (sins07's sixth, against
/// Yu Yevon's aeons), in the Omega Ruins (omeg01's eleventh); Home's (azit03).
mod battle {
    pub const SIN_CORE: u32 = 0x0237_0000;
    pub const SIN_WHOLE: u32 = 0x0238_0000;
    pub const CITY: u32 = 0x024b_0005;
    pub const OMEGA: u32 = 0x024f_000a;
    pub const HOME: std::ops::Range<u32> = 0x016b_0000..0x016b_0004;
}

fn label(c: &Ctx) -> u32 {
    c.h.api.as_deref().map_or(0, |a| a.battle_label())
}

/// The map's drawing group that is off while the player's hammer falls.
const MAP_GROUP: u32 = 4;

/// The start (1000bf70): the lists, the scene's and the camera's tasks.
pub fn start(c: &mut Ctx, id: u32) {
    let n = of(c);
    let f = n.file;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.tag_init_at(n.camera_tag);
    c.root_init(f.roots[0], true);
    c.root_init(n.camera_roots[0], true);
    c.root_init(f.roots[1], false);
    c.root_init(n.camera_roots[1], false);
    c.file_init();
    c.task_add(n.tasks[0], n.jobs[0], n.tasks[0]);
    c.task_add_to(n.camera_tag, n.tasks[1], n.jobs[1], n.tasks[1]);
    let first = if short(c) { 0x19a } else { 100 };
    c.set_u32(n.tasks[1] + STATE, first);
    if !foes(c)
        && let Some(api) = c.h.api.as_deref_mut()
    {
        let groups = api.map_groups();
        api.set_map_groups(groups & !MAP_GROUP);
    }
}

/// The stop (1000c260): he and the targets are let go (the targets as the file goes: 10007c70).
pub fn stop(c: &mut Ctx) {
    let n = of(c);
    if c.class(n.aeon).is_some() {
        c.unlink(n.aeon);
        c.chr_end(n.aeon);
    }
    if c.class(n.targets).is_some() {
        for t in each(c) {
            c.unlink(t + target::MATRIX);
            c.unlink(t);
            c.chr_end(t);
        }
    }
    if !foes(c)
        && let Some(api) = c.h.api.as_deref_mut()
    {
        let groups = api.map_groups();
        api.set_map_groups(groups | MAP_GROUP);
    }
}

pub fn ready(c: &mut Ctx) {
    let n = of(c);
    c.run_with_camera(n.camera_tag, n.camera_roots);
}

pub fn draw(c: &mut Ctx) {
    c.draw_with_camera(of(c).camera_tag, |_| ());
}

/// One state of a job (its task, its data); whether the next one runs in the same frame.
type Step = fn(&mut Ctx, u32, u32) -> bool;

/// The five jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    let n = of(c);
    let Some(k) = n.jobs.iter().position(|&j| j == job && j != 0) else { return false };
    let (step, counts): (Step, [u32; 2]) = match k {
        0 => (scene_step, [scene::FRAMES, scene::SINCE]),
        1 => (shots_step, [shot::FRAMES, shot::SINCE]),
        2 => (moves_step, [moves::FRAMES, moves::SINCE]),
        3 => (bolts_step, [bolts::FRAMES, bolts::SINCE]),
        _ => (lift_step, [lift::FRAMES, lift::SINCE]),
    };
    while step(c, task, d) {}
    for at in counts {
        let v = c.u32(d + at).wrapping_add(1);
        c.set_u32(d + at, v);
    }
    true
}

fn goes(c: &mut Ctx, d: u32, state: u32) {
    c.set_u32(d + STATE, state);
}

/// Another task's state from now on.
fn tells(c: &mut Ctx, k: usize, state: u32) {
    let task = of(c).tasks[k];
    if task != 0 {
        goes(c, task, state);
    }
}

fn vibrates(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

fn set_xyz(c: &mut Ctx, at: u32, v: [f32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_f32(at + 4 * k as u32, v);
    }
}

fn set_angles(c: &mut Ctx, at: u32, v: [i32; 3]) {
    for (k, v) in v.into_iter().enumerate() {
        c.set_u32(at + 4 * k as u32, v as u32);
    }
}

fn turns_by(c: &mut Ctx, at: u32, by: i32) {
    let v = c.u32(at).wrapping_add(by as u32);
    c.set_u32(at, v);
}

fn adds(c: &mut Ctx, at: u32, by: f32) {
    let v = c.f32(at) + by;
    c.set_f32(at, v);
}

// The lights.

/// A light's matrix at `place`, turned as he is, and its size (three ones, `big` the fourth).
fn light_at(c: &mut Ctx, l: Light, place: u32, big: f32) {
    let n = of(c);
    let f = n.file;
    c.vec_init(l.scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, big]);
    c.std_mat_init(l.matrix, f.roots[0], f.parts_mat, place, n.angles, l.scale);
}

fn size_is(c: &mut Ctx, l: Light, big: f32) {
    c.set_vec(l.scale + node::VALUE, [1.0, 1.0, 1.0, big]);
}

/// A light's part over, if it has one, and another of the file's in its matrix.
fn part_again(c: &mut Ctx, l: Light, record: u32) {
    part_goes(c, l);
    c.part_in(l.part, l.matrix, record);
}

fn part_goes(c: &mut Ctx, l: Light) {
    if l.part != 0 && c.class(l.part).is_some() {
        c.part_free(l.part);
    }
}

/// His hoof (the file's element 0 or 1) as a place: the near one, the far one.
const HOOVES: [u32; 2] = [0xfc, 0x122];
fn hoof(c: &mut Ctx, l: Light, element: u32) {
    let n = of(c);
    let body = c.u32(n.aeon + HANDLE);
    let at = c.h.api.as_deref().and_then(|a| a.element_place(body, element)).unwrap_or([0.0; 3]);
    c.vec_init(l.place, Class::Vec, n.file.roots[0], [at[0], at[1], at[2], 1.0]);
}

/// Sound `k` of the file's, in `matrix` at `place`; it starts.
fn sounds(c: &mut Ctx, k: u32, matrix: u32, place: u32) {
    let n = of(c);
    // (0: when he comes; 1 the charge, 2 the bolt, 3 its strike, 5 its way; 4 are the landings'.)
    let at = n.sounds + 0x38 * if k == 5 { 4 } else { k };
    c.se_init(at, n.file.roots[0], matrix, place, n.file.oef2, k);
    c.sound_starts(at);
}

fn flashes(c: &mut Ctx, [from, to]: [f32; 2], step: f32) {
    let n = of(c).flash;
    let (now, to) = ([255.0, 255.0, 255.0, from], [255.0, 255.0, 255.0, to]);
    c.set_vec(n + flash::NOW, now);
    c.set_vec(n + flash::TO, to);
    c.set_vec(n + flash::WAY, sub4(to, now));
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, step);
    c.set_f32(n + flash::ALONG, 0.0);
}

fn flash_ends(c: &mut Ctx) {
    let at = of(c).flash + flash::ENDS;
    let v = c.u16(at) | 1;
    c.set_u16(at, v);
}

/// An EgdBlur2 about `about`: from one colour and size to another, not eased, a twenty-ninth of the way a frame.
fn blurs(c: &mut Ctx, n: u32, about: u32, [now, to]: [[f32; 2]; 2], sizes: [f32; 2]) {
    let f = of(c).file;
    c.node_init(n, Class::EgdBlur2, f.roots[1]);
    c.set_u32(n + blur::MATRIX, f.parts_mat);
    c.set_u32(n + blur::ABOUT, about);
    c.set_u8(n + blur::HELD, 0);
    let whole = |[c, a]: [f32; 2]| [c, c, c, a];
    let (now, to) = (whole(now), whole(to));
    c.set_vec(n + blur::COLOUR, now);
    c.set_vec(n + blur::COLOUR_TO, to);
    c.set_vec(n + blur::COLOUR_WAY, sub4(to, now));
    c.set_f32(n + blur::SIZE, sizes[0]);
    c.set_f32(n + blur::SIZE_TO, sizes[1]);
    c.set_f32(n + blur::SIZE_WAY, sizes[1] - sizes[0]);
    for at in blur::FAST {
        c.set_u32(n + at, 0x3d0d_3dcb);
        c.set_f32(n + at + 4, 0.0);
    }
    c.set_u32(n + blur::FLAGS, blur::ON);
}

// The scene.

/// What happens (1000a990): one state; whether the next one runs in the same frame.
fn scene_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let n = of(c);
    let (quick, foe) = (short(c), foes(c));
    let since = c.u32(d + scene::SINCE) as i32;
    let state = c.u32(d + STATE);
    let next = |c: &mut Ctx| goes(c, d, state + 1);
    let again = |c: &mut Ctx| c.set_u32(d + scene::SINCE, 0);
    // (The short forms pass each of these states at once, and make their lights with no parts yet.)
    let waits = |frames: i32| !quick && since < frames;
    match state {
        // (His summoner's character node, made when he has one, is used by nothing.)
        0 => {
            gathers(c);
            if !quick {
                sounds(c, 0, n.file.parts_mat, n.place);
                tells(c, 2, 10);
            }
            again(c);
            goes(c, d, if quick { 0xb } else { 10 });
            return quick;
        }
        10 if 0xe < since => {
            vibrates(c, 0);
            next(c);
        }
        0xb if !waits(0x19) => {
            light_at(c, n.gathers, n.tip, 0.08);
            if !quick {
                c.part_in(n.gathers.part, n.gathers.matrix, 5);
            }
            next(c);
            return quick;
        }
        0xc if !waits(0x35) => {
            hoof(c, n.far_hoof, HOOVES[1]);
            light_at(c, n.far_hoof, n.far_hoof.place, 0.05);
            if !quick {
                c.part_in(n.far_hoof.part, n.far_hoof.matrix, 8);
            }
            next(c);
            return quick;
        }
        0xd if !waits(0x36) => {
            let f = n.file;
            hoof(c, n.near_hoof, HOOVES[0]);
            let l = n.near_hoof;
            c.std_mat_init(l.matrix, f.roots[0], f.parts_mat, l.place, n.angles, l.scale);
            if !quick {
                c.part_in(l.part, l.matrix, 8);
            }
            goes(c, d, 0x14);
            return true;
        }
        0x14 => {
            again(c);
            next(c);
            return true;
        }
        0x15 if !waits(0xf) => {
            if !quick {
                tells(c, 1, 0x96);
            }
            next(c);
            return quick;
        }
        0x16 if !waits(0x14) => {
            light_at(c, n.round_horn, n.tip, 0.03);
            if !quick {
                c.part_in(n.round_horn.part, n.round_horn.matrix, 7);
            }
            again(c);
            next(c);
            return quick;
        }
        0x17 if !waits(0x1e) => {
            next(c);
            return quick;
        }
        0x18 if !waits(0x49) => {
            goes(c, d, 0x1e);
            return true;
        }
        0x1e => {
            again(c);
            next(c);
            return true;
        }
        0x1f if !waits(5) => {
            if !quick {
                tells(c, 2, 0x1e);
            }
            again(c);
            next(c);
            return quick;
        }
        0x20 if !waits(9) => {
            charges(c);
            again(c);
            next(c);
            return quick;
        }
        0x21 if !waits(0xf) => {
            goes(c, d, 0x28);
            return true;
        }
        0x28 => {
            light_at(c, n.hits, n.middle, 0.12);
            if quick {
                let frame = c.u8(n.file.frame);
                c.run_node(n.hits.matrix, frame);
            }
            c.part_in(n.hits.part, n.hits.matrix, 3);
            tells(c, if quick { 2 } else { 4 }, if quick { 0x32 } else { 0x1e });
            again(c);
            next(c);
            return quick;
        }
        0x29 if !waits(0x1e) => {
            if !quick {
                tells(c, 1, 200);
                tells(c, 4, 10);
            }
            next(c);
            return quick;
        }
        0x2a if !waits(0x32) => {
            if !quick {
                tells(c, 2, 0x32);
            }
            next(c);
            return quick;
        }
        0x2b if !waits(0x46) => {
            tells(c, if quick { 4 } else { 1 }, if quick { 10 } else { 0xb4 });
            again(c);
            next(c);
            return quick;
        }
        0x2c if !waits(0x78) => {
            goes(c, d, 0x32);
            return true;
        }
        0x32 => {
            next(c);
            return true;
        }
        0x33 => {
            vibrates(c, 1);
            if !quick {
                tells(c, 1, 0x19a);
            }
            size_is(c, n.gathers, f32::from_bits(0x3d1d_b22d));
            part_again(c, n.gathers, 4);
            sounds(c, 2, n.file.parts_mat, n.tip);
            again(c);
            next(c);
        }
        // The bolt is on its way.
        0x34 => {
            let tip = n.at_tip.scale + node::VALUE + 0xc;
            if 0.03 < c.f32(tip) {
                adds(c, tip, -0.001);
            }
            if 0x42 < since {
                tells(c, 2, 0x3c);
                tells(c, 3, 0x1e);
                tells(c, 1, 400);
                size_is(c, n.far_hoof, 0.045);
                c.set_u32(n.far_hoof.matrix + mat::PLACE_NODE, n.bolts[0]);
                part_again(c, n.far_hoof, 6);
                sounds(c, 5, n.file.parts_mat, n.bolts[0]);
                next(c);
            }
        }
        0x35 if c.u32(n.bolts[0] + bolt::FLAGS) & bolt::THROUGH != 0 => {
            part_goes(c, n.far_hoof);
            c.unlink(n.far_hoof.matrix);
            goes(c, d, 0x3c);
            return true;
        }
        0x3c => {
            next(c);
            return true;
        }
        0x3d => {
            size_is(c, n.near_hoof, 0.28);
            let at = c.vec(n.bolts[0] + node::VALUE);
            c.set_vec(n.near_hoof.place + node::VALUE, at);
            c.set_u32(n.near_hoof.matrix + mat::PLACE_NODE, n.near_hoof.place);
            part_again(c, n.near_hoof, 0);
            sounds(c, 3, n.near_hoof.matrix, n.file.parts_place);
            again(c);
            next(c);
        }
        0x3e if 7 < since => {
            blurs(c, n.blurs[1], n.near_hoof.place, [[64.0, 0.0], [128.0, 64.0]], [1.0, 0.9]);
            again(c);
            next(c);
            return true;
        }
        0x3f if 0x1d < since => {
            flashes(c, [0.0, 128.0], f32::from_bits(0x3d08_8889));
            flash_ends(c);
            next(c);
        }
        0x40 if 0x3a <= since => {
            if quick {
                part_goes(c, n.at_tip);
            }
            goes(c, d, 0x46);
            return true;
        }
        0x46 => {
            if foe {
                let him = c.u32(n.file.attacker) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(him, 0);
                }
            }
            tells(c, 4, 0x14);
            tells(c, 1, 700);
            again(c);
            next(c);
        }
        0x47 if 0 < since => {
            c.unlink(n.blurs[1]);
            part_goes(c, n.hits);
            part_goes(c, n.near_hoof);
            for at in n.bolts {
                c.unlink(at);
            }
            for at in n.casts {
                threads::cast_end(c, at);
            }
            for at in n.aims {
                c.unlink(at);
            }
            next(c);
        }
        0x48 if 1 < since => {
            flashes(c, [128.0, 0.0], 0.1);
            flash_ends(c);
            if foe {
                c.all_hits_land();
                colours_to(c, n.colours, 1.0);
                c.colour_ramp_end(n.colours, 0.02, 1.0);
            }
            next(c);
        }
        0x49 if foe && 0x32 <= since => {
            goes(c, d, OVER);
            return true;
        }
        0x49 if !foe && quick && 0x4a < since => {
            colours_to(c, n.colours, 1.0);
            c.colour_ramp_end(n.colours, 0.1, 1.0);
            next(c);
        }
        0x49 if !foe && !quick && 0x5a <= since => {
            goes(c, d, OVER);
            return true;
        }
        0x4a if 0x5a <= since => {
            goes(c, d, OVER);
            return true;
        }
        OVER => {
            for k in 1..5 {
                tells(c, k, OVER);
            }
            if !foe && !quick {
                colours_to(c, n.colours, 1.0);
                c.colour_ramp_end(n.colours, 0.1, 1.0);
            }
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

/// Where a bolt is: on whose thread, how far along it; whether it is through.
mod bolt {
    pub const CAST: u32 = 0x2c;
    pub const ALONG: u32 = 0x30;
    pub const FLAGS: u32 = 0x34;
    pub const THROUGH: u32 = 1;
}

/// The horn and the point over it, the threads from it to the targets' middle by way of that, the bolts on them. (The full form's
/// scene goes dim and gets its targets here, the short one's in [`begins`].)
fn gathers(c: &mut Ctx) {
    let n = of(c);
    let (f, quick) = (n.file, short(c));
    let root = f.roots[0];
    if !quick {
        c.colour_init(n.colours, f.roots[1]);
        colours_to(c, n.colours, 0.3);
        c.colour_ramp(n.colours, 0.02);
        middle_init(c);
    }
    let body = c.u32(n.aeon + HANDLE);
    c.bone_mat_init(n.horn, root, [f.parts_place, n.angles, f.parts_scale], body, HORN);
    let tip = if quick { [-0.25, 4.0, -0.1] } else { [-0.05, 3.8, -0.1] };
    point_at(c, n.tip, root, n.horn, tip);
    if !quick {
        point_at(c, n.over, root, n.horn, OVER_HORN);
    }
    threads::aim_init(c, n.aims[0], n.middle, [30.0, 1.0, 5.0]);
    threads::aim_init(c, n.aims[1], n.over, [30.0, 1.0, 20.0]);
    threads::aim_next(c, n.aims[1], n.aims[0]);
    for (k, values) in CAST_VALUES.into_iter().enumerate() {
        let nodes =
            threads::CastNodes { from: n.tip, by: n.horn, target: n.aims[1], pool: n.pools[k], values };
        threads::cast_init(c, n.casts[k], nodes, n.pool_sizes[k], if k == 0 { 0x18 } else { 0x10 });
        // (The short forms send both threads at once, the full ones as their task tells them.)
        threads::cast_sends(c, n.casts[k], quick);
    }
    for at in n.bolts {
        c.node_init(at, Class::ThLine, f.roots[1]);
        c.set_f32(at + node::VALUE + 0xc, 1.0);
        c.set_u32(at + bolt::CAST, n.casts[0]);
        c.set_f32(at + bolt::ALONG, 0.0);
        c.set_u32(at + bolt::FLAGS, 0);
    }
    c.task_add(n.tasks[3], n.jobs[3], n.tasks[3]);
    c.set_u32(n.tasks[3] + bolts::SINCE, 0);
    goes(c, n.tasks[3], 0);
}

/// The horn's element; the point over it; where the threads' values lie.
const HORN: u32 = 0x72;
const OVER_HORN: [f32; 3] = [-0.55, 15.0, -0.1];
const CAST_VALUES: [u32; 2] = [0x1000_ff10, 0x1000_ff60];

fn point_at(c: &mut Ctx, n: u32, root: u32, by: u32, p: [f32; 3]) {
    c.node_init(n, Class::RtPos2, root);
    c.set_vec(n + POINT, [p[0], p[1], p[2], 1.0]);
    c.set_u32(n + BY, by);
}

/// An EgoRtPos2's point and the matrix it is in.
const POINT: u32 = 0x2c;
const BY: u32 = 0x3c;

/// The lightning is in the horn: a white flash, the lights at its tip and round it, the threads on their way.
fn charges(c: &mut Ctx) {
    let n = of(c);
    flash_init(c, n.flash);
    flashes(c, [128.0, 0.0], f32::from_bits(0x3d2a_aaab));
    // (A copy of the tip's place is kept that nothing reads.)
    light_at(c, n.at_tip, n.tip, 0.048);
    c.part_in(n.at_tip.part, n.at_tip.matrix, if short(c) { 10 } else { 2 });
    size_is(c, n.near_hoof, 0.4);
    c.set_u32(n.near_hoof.matrix + mat::PLACE_NODE, n.tip);
    if !short(c) {
        part_again(c, n.near_hoof, 9);
        sounds(c, 1, n.file.parts_mat, n.tip);
    }
    tells(c, 3, 10);
}

// His motions.

fn plays(c: &mut Ctx, motion: u32) {
    let him = c.u32(c.eg.layout.file.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(him, motion);
    }
}

fn motion_over(c: &Ctx) -> bool {
    let him = c.u32(c.eg.layout.file.attacker) as u8;
    c.h.api.as_deref().is_none_or(|a| a.motion_check(him) != 0)
}

/// His motions (100092e0): he rears up, stands, charges, holds, looks up, throws.
fn moves_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let state = c.u32(d + STATE);
    let quick = short(c);
    match state {
        10 => {
            if c.eg.layout.magic == 609 {
                plays(c, 0xb8);
            }
        }
        0x14 => plays(c, 0xb9),
        0x1e => plays(c, 0xba),
        0x28 => plays(c, 0xbb),
        0x32 => {
            if !quick {
                plays(c, 0xbe);
            }
        }
        0x3c => plays(c, 0xbd),
        0xb if motion_over(c) => {
            goes(c, d, 0x14);
            return true;
        }
        0x1f if motion_over(c) => {
            goes(c, d, 0x28);
            return true;
        }
        0x33 if !quick && motion_over(c) => plays(c, 0xbc),
        0x3d if motion_over(c) => plays(c, 0xbc),
        OVER => {
            c.item_remove(task);
            return false;
        }
        _ => return false,
    }
    goes(c, d, state + 1);
    false
}

// The bolts.

/// The threads and the bolts on them (10009970).
fn bolts_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let n = of(c);
    let quick = short(c);
    let state = c.u32(d + STATE);
    match state {
        // (The aims' reach and the threads' flags, set as they are made here.)
        0 | 0x14 => goes(c, d, state + 1),
        10 => {
            threads::cast_sends(c, n.casts[usize::from(quick)], true);
            goes(c, d, 0xb);
        }
        0xb | 0xc => {
            if !quick {
                threads::cast_sends(c, n.casts[1], true);
            }
            if state == 0xc {
                c.set_u32(d + bolts::SINCE, 0);
            }
            goes(c, d, state + 1);
        }
        0xd if 5 <= c.u32(d + bolts::SINCE) as i32 => {
            goes(c, d, 0x14);
            return true;
        }
        0x1e => {
            goes(c, d, 0x1f);
            return true;
        }
        0x1f => adds(c, n.bolts[0] + bolt::ALONG, 4.0),
        OVER => c.item_remove(task),
        _ => {}
    }
    false
}

/// EgoThLine's run (10008350), its children run: where on the thread it is.
pub fn bolt_run(c: &mut Ctx, n: u32) {
    let cast = c.u32(n + bolt::CAST);
    if cast == 0 {
        return;
    }
    let along = c.f32(n + bolt::ALONG);
    let mut through = false;
    if let Some((at, end)) = threads::cast_point(c, cast, along) {
        set_xyz(c, n + node::VALUE, at);
        through = end;
    }
    let flags = c.u32(n + bolt::FLAGS) & !bolt::THROUGH | u32::from(through);
    c.set_u32(n + bolt::FLAGS, flags);
}

// The targets.

/// Each target's record.
fn each(c: &Ctx) -> Vec<u32> {
    let (n, g) = (of(c).targets, group(c));
    let count = if c.class(n).is_some() { c.u32(n + g.count) } else { 0 };
    (0..count).map(|i| n + g.first + i * g.stride).collect()
}

fn slot_of(c: &Ctx, t: u32) -> u8 {
    c.u8(t + 0x50)
}

/// EgoTgts' construction in these files (100075b0): each target held in a matrix of its own under the matrix of their middle, which
/// is `up` over them.
fn targets_begin(c: &mut Ctx, root: u32, up: f32) {
    let (n, g, foe) = (of(c), group(c), foes(c));
    let t = n.targets;
    c.node_init(t, Class::Tgts, root);
    c.set_u8(t + g.flags, TOGETHER);
    let him = c.u32(n.file.attacker) as u8;
    let (list, count) = c.target_list(him);
    c.set_u32(t + g.count, count);
    let all: Vec<u32> = (0..count).map(|i| t + g.first + i * g.stride).collect();
    for (i, &at) in all.iter().enumerate() {
        let slot = u32::from(c.u8(list + i as u32));
        c.chr_init(at, root, slot, 0);
        c.set_u16(at + target::LIES, 0);
        if !foe {
            let handle = c.u32(at + HANDLE);
            let over = c.h.api.as_deref().map_or(0.0, |a| a.chr_position(handle)[1] - a.chr_ground(handle));
            c.set_f32(at + target::OVER_GROUND, over);
        }
    }
    let middle = targets_middle(c, &all);
    c.vec_init(t + g.middle, Class::Vec, root, [middle[0], middle[1], middle[2], 1.0]);
    c.vec_init(t + g.size, Class::Vec, root, [1.0; 4]);
    c.ivec_init(t + g.angles, root, [0; 3]);
    c.std_mat_init(t + g.matrix, root, n.file.parts_mat, t + g.middle, t + g.angles, t + g.size);
    let frame = c.u8(n.file.frame);
    c.run_node(t + g.matrix, frame);
    let back = super::driver::rigid_inverse(&c.mat(t + g.matrix + mat::WORLD));
    adds(c, t + g.middle + node::VALUE + 4, up);
    for (i, &at) in all.iter().enumerate() {
        let handle = c.u32(at + HANDLE);
        let p = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        let p = [p[0], p[1], p[2], 1.0];
        c.vec_init(at + target::PLACE, Class::Vec, root, p);
        c.set_vec(t + FROM_MIDDLE + 0x10 * i as u32, apply4(&back, p));
        let slot = slot_of(c, at);
        let size = c.h.api.as_deref().map_or([1.0; 4], |a| {
            let s = a.chr_scale(handle, slot, true);
            [s[0], s[1], s[2], a.data_scale(handle) * f32::from_bits(0x3a83_126f)]
        });
        c.vec_init(at + target::SIZE, Class::Vec, root, size);
        c.node_init(at + target::ANGLES, Class::IVec, root);
        c.facing_angles(at, at + target::ANGLES + node::VALUE);
        let nodes = [at + target::PLACE, at + target::ANGLES, at + target::SIZE];
        c.std_mat_init(at + target::MATRIX, root, t + g.matrix, nodes[0], nodes[1], nodes[2]);
        c.run_node(at + target::MATRIX, frame);
        c.chr_hold_by(at, at + target::MATRIX);
    }
}

/// The middle of them all: of their bodies' for the player's; of their hearts for a foe's, or the heart of the one it always aims at.
fn targets_middle(c: &mut Ctx, all: &[u32]) -> [f32; 3] {
    let (n, foe) = (of(c), foes(c));
    let mut sum = [0.0f32; 3];
    for &at in all {
        let (slot, handle) = (slot_of(c, at), c.u32(at + HANDLE));
        let p = if foe {
            let p = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, HEART));
            if c.h.api.as_deref().is_some_and(|a| a.chr_id(slot) == AIMED_AT) {
                c.set_vec(n.targets + ONE_AIM, [p[0], p[1], p[2], 1.0]);
                let flags = n.targets + FOES.flags;
                let v = c.u8(flags) | AT_ONE;
                c.set_u8(flags, v);
                return [p[0], p[1], p[2]];
            }
            p
        } else {
            c.centre_place(slot, 0.5)
        };
        for k in 0..3 {
            sum[k] += p[k];
        }
    }
    let share = 1.0 / all.len() as f32;
    sum.map(|v| v * share)
}

/// The node at the targets' middle.
fn middle_init(c: &mut Ctx) {
    let n = of(c);
    c.node_init(n.middle, Class::GrpPos, n.file.roots[0]);
    c.set_u32(n.middle + 0x2c, n.targets);
}

/// EgoGrpPos' run (10004910; a foe's: 10007460), its children run.
pub fn middle_run(c: &mut Ctx, n: u32, frame: u8) {
    let t = c.u32(n + 0x2c);
    if t == 0 {
        return;
    }
    c.run_node(t, frame);
    let g = group(c);
    let mut at = c.vec(t + g.middle + node::VALUE);
    if foes(c) {
        if c.u8(t + g.flags) & AT_ONE != 0 {
            at = c.vec(t + ONE_AIM);
        } else {
            // (Counted from where it is given to look from; the sum comes to the hearts' middle again.)
            let all = each(c);
            let mut sum = [0.0f32; 3];
            for &one in &all {
                let handle = c.u32(one + HANDLE);
                let p = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, HEART));
                for k in 0..3 {
                    sum[k] += p[k] - at[k];
                }
            }
            let share = 1.0 / all.len() as f32;
            for k in 0..3 {
                at[k] += sum[k] * share;
            }
        }
    }
    c.set_vec(n + node::VALUE, [at[0], at[1], at[2], 1.0]);
}

/// EgoTgts' run in these files (10007d70), its children run: they stay where they are from their middle, or fall.
pub fn targets_run(c: &mut Ctx, n: u32) {
    let g = group(c);
    let all = each(c);
    if c.u8(n + g.flags) & TOGETHER != 0 {
        for (i, &at) in all.iter().enumerate() {
            let p = c.vec(n + FROM_MIDDLE + 0x10 * i as u32);
            c.set_vec(at + target::PLACE + node::VALUE, p);
        }
    }
    if c.u8(n + g.flags) & FALLS != 0 {
        let pull = c.f32(n + g.pull);
        for &at in &all {
            if c.u16(at + target::LIES) & 1 == 0 {
                falls(c, at, pull);
            }
        }
    }
}

/// A target falls a frame on: head down onto the ground, which it bounces off once, up again on its feet; its hits land with it.
fn falls(c: &mut Ctx, at: u32, pull: f32) {
    let (slot, handle) = (slot_of(c, at), c.u32(at + HANDLE));
    let speed = pull + c.f32(at + target::SPEED);
    c.set_f32(at + target::SPEED, speed);
    let bounces = c.u16(at + target::BOUNCES) as i16;
    let height = at + target::PLACE + node::VALUE + 4;
    let y = c.f32(height);
    let Some(api) = c.h.api.as_deref() else { return };
    let mut ground = api.chr_ground(handle);
    if bounces < 1 {
        ground -= api.chr_height(slot) * 0.5;
    } else if api.height_mode(slot) != 0 || api.chr_id(slot) == KEEPS_ITS_HEIGHT {
        ground += c.f32(at + target::OVER_GROUND);
    }
    if speed < 0.0 || speed + y < ground {
        if bounces < 1 {
            let by = c.u32(at + target::TURNS) as i32;
            turns_by(c, at + target::ANGLES + node::VALUE + 4, by);
        }
        c.set_f32(height, speed + y);
    } else if bounces < 1 {
        c.set_f32(height, ground - (ground - y) / speed * speed);
        c.set_u16(at + target::BOUNCES, bounces as u16 + 1);
        c.set_f32(at + target::SPEED, speed * -0.22);
        if 0 < bounces + 1 {
            c.facing_angles(at, at + target::ANGLES + node::VALUE);
            let him = c.u32(c.eg.layout.file.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(him, i32::from(slot), 0);
            }
        }
    } else {
        c.set_f32(height, ground);
        let v = c.u16(at + target::LIES) | 1;
        c.set_u16(at + target::LIES, v);
    }
}

/// 10007470: each target over its own place again, high up and head down, and let go.
fn let_fall(c: &mut Ctx) {
    let (n, g) = (of(c), group(c));
    let t = n.targets;
    let flags = c.u8(t + g.flags) & !TOGETHER | FALLS;
    c.set_u8(t + g.flags, flags);
    for at in each(c) {
        let r = c.h.api.as_deref_mut().map_or(0, |a| a.effect_random());
        let slot = slot_of(c, at);
        let p = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(slot));
        let up = (random_unit(c) - 0.99) * 300.0 + 100.0;
        c.set_vec(at + target::PLACE + node::VALUE, [p[0], p[1] - up, p[2], 1.0]);
        turns_by(c, at + target::ANGLES + node::VALUE + 8, 0x8000);
        c.set_f32(at + target::SPEED, 0.0);
        c.set_u16(at + target::BOUNCES, 0);
        c.set_u32(at + target::MATRIX + mat::PARENT, n.file.parts_mat);
        let turn = (1 - (r & 2) as i32) * (r & 0xfff) as i32;
        c.set_u32(at + target::TURNS, turn as u32);
    }
    c.set_f32(t + g.pull, 0.5);
}

/// The targets' way (10009570): up into the storm, round in it, down again.
fn lift_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let (n, g) = (of(c), group(c));
    let quick = short(c);
    let state = c.u32(d + STATE);
    let (height, angles) = (n.targets + g.middle + node::VALUE + 4, n.targets + g.angles + node::VALUE);
    let held = |c: &mut Ctx| {
        let v = c.u8(n.targets + g.flags) | TOGETHER;
        c.set_u8(n.targets + g.flags, v);
    };
    let round = |c: &mut Ctx| {
        turns_by(c, angles, -0x200);
        turns_by(c, angles + 4, -0x200);
    };
    let after = |c: &mut Ctx, frames: i32| {
        if frames <= c.u32(d + lift::SINCE) as i32 {
            let v = c.u32(d + STATE) + 1;
            goes(c, d, v);
        }
    };
    match state {
        10 if quick => round(c),
        10 | 0x1e => {
            held(c);
            c.set_u32(d + lift::SINCE, 0);
            goes(c, d, state + 1);
            return !quick;
        }
        0xb => {
            adds(c, height, -0.5);
            after(c, 0x28);
        }
        0xc => {
            adds(c, height, -1.0);
            round(c);
            after(c, 0x82);
        }
        0xd => round(c),
        0x1f if !quick => after(c, 0x14),
        0x14 => {
            let_fall(c);
            c.set_u32(d + lift::PENDING, 7);
            goes(c, d, 0x15);
            return true;
        }
        0x15 => {
            for (i, at) in each(c).into_iter().enumerate() {
                let i = i as u32;
                let pending = c.u32(d + lift::PENDING);
                if pending >> i & 1 != 0 && c.u16(at + target::BOUNCES) != 0 {
                    lands(c, d, i, at);
                    c.set_u32(d + lift::PENDING, pending & !(1 << i));
                }
            }
            if c.u32(d + lift::PENDING) == 0 {
                goes(c, d, 0x16);
            }
        }
        OVER => c.item_remove(task),
        _ => {}
    }
    false
}

/// A target hits the ground: the dust there as wide as it is, its sound, the pad.
fn lands(c: &mut Ctx, d: u32, i: u32, at: u32) {
    let n = of(c);
    let f = n.file;
    let root = f.roots[0];
    let [place, scale, matrix, part] = [0x2c, 0x2c, 0x14c, 0x100]
        .into_iter()
        .zip(n.landings)
        .map(|(size, first)| first + size * i)
        .collect::<Vec<_>>()[..]
    else {
        return;
    };
    let (slot, handle) = (slot_of(c, at), c.u32(at + HANDLE));
    let (p, wide) = c.h.api.as_deref().map_or(([0.0; 4], 0.0), |a| {
        let p = a.chr_position(handle);
        ([p[0], a.chr_ground(handle) - 1.0, p[2], 1.0], a.reach(slot))
    });
    c.vec_init(place, Class::Vec, root, p);
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, wide * f32::from_bits(0x3c88_8889)]);
    c.std_mat_init(matrix, root, f.parts_mat, place, n.angles, scale);
    c.part_in(part, matrix, 1);
    let sound = d + lift::SOUNDS + 0x38 * i;
    c.se_init(sound, root, matrix, f.parts_place, f.oef2, 4);
    c.sound_starts(sound);
    vibrates(c, 2);
}

// The camera.

/// What the camera looks at, from its matrix; from where; what it looks past, how it is turned about that.
fn looks(c: &mut Ctx, focus: [f32; 3], past: [f32; 3], angles: [i32; 3], eye: [f32; 3]) {
    let n = of(c);
    set_xyz(c, n.focus + POINT, focus);
    past_is(c, past, angles, eye);
}

fn past_is(c: &mut Ctx, past: [f32; 3], angles: [i32; 3], eye: [f32; 3]) {
    let n = of(c);
    set_xyz(c, n.past + node::VALUE, past);
    set_angles(c, n.round + node::VALUE, angles);
    set_xyz(c, n.eye + POINT, eye);
}

/// 10008d70: the camera rolled by that much of 0x10000 to a turn.
fn rolls(c: &mut Ctx, by: i32) {
    let n = of(c).camera;
    c.set_u16(n + cam::TURNS + 4, by as u16);
    c.set_f32(n + cam::LEFT + 8, 0.0);
    let v = by as f32 * std::f32::consts::PI * f32::from_bits(0x3800_0000);
    c.set_f32(n + cam::ROLL_FROM, v);
    c.set_f32(n + cam::ROLL, v);
}

/// The focus follows a node, `ease` of the way left each frame.
fn focus_eases(c: &mut Ctx, ease: f32) {
    let n = of(c).camera;
    c.set_u8(n + cam::FOCUS_MODE, 0);
    c.set_f32(n + cam::FOCUS_EASE, ease);
}

/// The camera's script (10009ae0): one state; whether the next one runs in the same frame.
fn shots_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let n = of(c);
    let (quick, foe) = (short(c), foes(c));
    let since = c.u32(d + shot::SINCE) as i32;
    let state = c.u32(d + STATE);
    let next = |c: &mut Ctx| goes(c, d, state + 1);
    let again = |c: &mut Ctx| c.set_u32(d + shot::SINCE, 0);
    let (focus, eye) = (n.focus + POINT, n.eye + POINT);
    let angles = n.round + node::VALUE;
    let shifts = |c: &mut Ctx, up: f32| cam::shift_is(c, n.camera, [0.0, up, 0.0]);
    match state {
        // (The full form's begin; the short one's is 0x19a.)
        100 => {
            begins(c);
            next(c);
            return true;
        }
        0x65 => {
            camera_begins(c);
            again(c);
            next(c);
            return true;
        }
        0x66 if 0x10 <= since => {
            let back = c.f32(eye + 8);
            c.set_f32(d + shot::A, back);
            c.set_f32(d + shot::B, 10.0);
            c.set_f32(d + shot::C, 10.0);
            again(c);
            next(c);
        }
        0x67 => {
            adds(c, focus + 4, -1.0);
            let left = c.f32(d + shot::C);
            let back = c.f32(d + shot::A) - c.f32(d + shot::B) + left;
            c.set_f32(eye + 8, back);
            c.set_f32(d + shot::C, left * 0.9);
            if 0x14 <= since {
                again(c);
                next(c);
            }
        }
        0x68 if 9 < since => {
            again(c);
            next(c);
        }
        // Up close, shaken as he comes down.
        0x69 => {
            blurs(c, n.blurs[0], n.file.parts_place, [[128.0, 96.0], [128.0, 0.0]], [1.0, 1.0]);
            looks(c, [0.0, -1.0, -10.0], [0.0, -1.0, -10.0], [0, -0x1000, 0], [0.0, 0.0, -10.0]);
            c.set_f32(d + shot::A, 60.0);
            c.set_f32(d + shot::B, 1.0);
            shifts(c, 60.0);
            next(c);
        }
        0x6a => {
            let left = c.f32(d + shot::B);
            let up = (random_unit(c) - 0.99) * 10.0 * left + c.f32(d + shot::A);
            shifts(c, up);
            c.set_f32(d + shot::B, left * 0.98);
        }
        0x96 => {
            next(c);
            return true;
        }
        0x97 => {
            c.set_u8(n.about + mat::ORDER, 1);
            looks(c, [0.0, -20.0, 0.0], [15.0, -1.0, 0.0], [0, -0x800, 0], [0.0, 0.0, -50.0]);
            c.set_f32(d + shot::C, 0.0);
            c.set_u32(d + shot::ROLL, 0);
            next(c);
            return true;
        }
        // Round him, rolling.
        0x98 => {
            adds(c, eye + 8, -0.3);
            turns_by(c, angles, -0x14);
            turns_by(c, angles + 4, 0x80);
            turns_by(c, d + shot::ROLL, -0x10);
            let roll = c.u32(d + shot::ROLL) as i32;
            rolls(c, roll);
            let up = c.f32(d + shot::C);
            shifts(c, up);
        }
        0xa0 | 0xa1 => goes(c, d, state + 1 + u32::from(state == 0xa0)),
        0xb4 => {
            next(c);
            return true;
        }
        // (The picture's shift and the roll are counted on here and used no more.)
        0xb5 => {
            if foe {
                let (sinks, nears) = (c.f32(d + shot::SINKS), c.f32(d + shot::NEARS));
                adds(c, focus + 4, -sinks);
                adds(c, focus + 8, -nears);
                adds(c, n.past + node::VALUE + 8, -nears);
            } else {
                adds(c, focus + 4, -0.7);
                adds(c, focus + 8, -0.7);
                turns_by(c, angles, -1);
                turns_by(c, angles + 4, 0x48);
            }
        }
        200 => {
            up_to_the_targets(c, d);
            again(c);
            next(c);
        }
        0xc9 if foe => {
            let (sinks, nears) = (c.f32(d + shot::SINKS), c.f32(d + shot::NEARS));
            adds(c, focus + 4, -sinks);
            adds(c, focus + 8, -nears);
            adds(c, eye + 8, -nears);
        }
        0xc9 => {
            turns_by(c, angles, -1);
            turns_by(c, angles + 4, 0x48);
        }
        // Back at him as he throws it.
        0x19a if quick => {
            begins(c);
            camera_begins(c);
            c.set_u8(n.about + mat::ORDER, 0);
            c.set_u32(n.focus + BY, n.stands);
            let at = [0xc002_e65b, 0xc20d_318c, 0x4132_7ae1].map(f32::from_bits);
            looks(c, at, [0.0, -14.0, 0.0], [-0x3000, 0x1000, 0], [0.0, 0.0, -40.0]);
            next(c);
            return true;
        }
        0x19a => {
            c.set_u8(n.about + mat::ORDER, 0);
            c.set_u32(n.focus + BY, n.file.parts_mat);
            let at = c.vec(n.bolts[1] + node::VALUE);
            c.set_vec(focus, at);
            cam::distance_goes(c, n.camera, 786.0, 0.0);
            past_is(c, [0.0, -14.0, 0.0], [-0x3000, 0x1000, 0], [0.0, 0.0, -40.0]);
            shifts(c, 0.0);
            rolls(c, 0);
            next(c);
        }
        0x19b => {
            again(c);
            next(c);
            return true;
        }
        0x19c => {
            adds(c, eye + 8, -1.0);
            if 0x28 <= since {
                next(c);
            }
        }
        // After the bolt.
        400 => {
            let near = foe && matches!(label(c), battle::CITY | battle::OMEGA);
            let (distance, back) = if near { (400.0, -40.0) } else { (786.0, -80.0) };
            cam::distance_goes(c, n.camera, distance, 0.0);
            past_is(c, [0.0, -14.0, 0.0], [-0x3000, 0x1000, 0], [0.0, 0.0, back]);
            shifts(c, 0.0);
            rolls(c, 0);
            c.set_u32(n.camera + cam::FOCUS_NODE, n.bolts[1]);
            next(c);
        }
        0x191 => {
            focus_eases(c, 0.9);
            next(c);
        }
        0x192 => {
            adds(c, n.bolts[1] + bolt::ALONG, if c.eg.layout.magic == 164 { 13.0 } else { 7.0 });
            if c.u32(n.bolts[1] + bolt::FLAGS) & bolt::THROUGH != 0 {
                c.set_u32(n.focus + BY, n.file.parts_mat);
                let at = c.vec(n.bolts[1] + node::VALUE);
                c.set_vec(focus, at);
                c.set_u32(n.camera + cam::FOCUS_NODE, n.focus);
                next(c);
            }
        }
        700 => {
            where_they_fall(c);
            next(c);
        }
        OVER => {
            if !quick {
                c.unlink(n.blurs[0]);
            }
            c.unlink(n.camera);
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

/// He and his targets: his character and the matrix he stands in, the targets in theirs; everyone else out of sight.
fn begins(c: &mut Ctx) {
    let n = of(c);
    let (quick, foe) = (short(c), foes(c));
    let (f, root) = (n.file, n.camera_roots[0]);
    let him = c.u32(f.attacker);
    c.chr_init(n.aeon, root, him, 0);
    c.task_add(n.tasks[2], n.jobs[2], n.tasks[2]);
    c.set_u32(n.tasks[2] + moves::SINCE, 0);
    goes(c, n.tasks[2], 0);
    let body = c.u32(n.aeon + HANDLE);
    let p = c.h.api.as_deref().map_or([0.0; 3], |a| {
        let p = a.chr_position(body);
        [p[0], a.chr_ground(body), p[2]]
    });
    c.vec_init(n.place, Class::Vec, root, [p[0], p[1], p[2], 1.0]);
    c.node_init(n.angles, Class::IVec, root);
    c.facing_angles(n.aeon, n.angles + node::VALUE);
    c.std_mat_init(n.stands, root, f.parts_mat, n.place, n.angles, f.parts_scale);
    plays(c, if quick { 0xbc } else { 0xb8 });
    if quick {
        c.colour_init(n.colours, n.camera_roots[1]);
        colours_to(c, n.colours, 0.5);
        c.colour_ramp(n.colours, 1.0);
    }
    // (0609's are up in the storm already.)
    let root = if foe && quick || !quick && !foe { f.roots[0] } else { root };
    targets_begin(c, root, if c.eg.layout.magic == 609 { -112.0 } else { 0.0 });
    if n.tasks[4] != 0 {
        c.task_add(n.tasks[4], n.jobs[4], n.tasks[4]);
        c.set_u32(n.tasks[4] + lift::SINCE, 0);
        goes(c, n.tasks[4], 0);
    }
    if quick {
        middle_init(c);
        point_at(c, n.over, f.roots[0], n.horn, OVER_HORN);
    }
    let shown: Vec<u8> = each(c).into_iter().map(|t| slot_of(c, t)).chain([him as u8]).collect();
    if let Some(api) = c.h.api.as_deref_mut() {
        for slot in api.battle_list(0x10) {
            if !shown.contains(&slot) && !NOT_HIDDEN.contains(&api.chr_id(slot)) {
                api.set_visible(slot, 2, 0);
            }
        }
    }
}

/// The camera: it looks at a point of his matrix, from one of the matrix turned about another.
fn camera_begins(c: &mut Ctx) {
    let n = of(c);
    let (f, root) = (n.file, n.camera_roots[0]);
    let past = [-10.0, -18.0, -0.0];
    c.vec_init(n.past, Class::Vec, root, [past[0], past[1], past[2], 1.0]);
    let round = if c.eg.layout.magic == 164 && label(c) == battle::OMEGA { -0x3000 } else { -0x2000 };
    c.ivec_init(n.round, root, [0, round as u32, 0]);
    c.std_mat_init(n.about, root, n.stands, n.past, n.round, f.parts_scale);
    point_at(c, n.focus, root, n.stands, past);
    point_at(c, n.eye, root, n.about, [0.0, 0.0, -40.0]);
    cam::init(c, n.camera, root, if short(c) { 786.0 } else { 600.0 });
    c.set_u8(n.camera + cam::FOCUS_MODE, 0);
    c.set_u8(n.camera + cam::EYE_MODE, 0);
    c.set_f32(n.camera + cam::EYE_EASE, 0.0);
    c.set_u32(n.camera + cam::FOCUS_NODE, n.focus);
    c.set_u32(n.camera + cam::EYE_NODE, n.eye);
}

/// The camera goes to the targets as they rise.
fn up_to_the_targets(c: &mut Ctx, d: u32) {
    let n = of(c);
    let label = label(c);
    if foes(c) {
        let (back, [sinks, nears]) = match label {
            battle::CITY => (100.0, [0.15, 0.5]),
            battle::OMEGA => (70.0, [0.15, 0.4]),
            _ => (100.0, [0.0, 0.8]),
        };
        looks(c, [0.0, -25.0, 0.0], [0.0, -4.0, 0.0], [0; 3], [10.0, -10.0, back]);
        c.set_f32(d + shot::SINKS, sinks);
        c.set_f32(d + shot::NEARS, nears);
    } else {
        let back = if battle::HOME.contains(&label) { 65.0 } else { 80.0 };
        looks(c, [0.0; 3], [0.0, -2.0, 0.0], [0x800, 0, 0], [0.0, 0.0, back]);
    }
    c.set_u32(d + shot::ROLL, 1000);
    c.set_f32(d + shot::A, 200.0);
    c.set_f32(d + shot::B, if foes(c) { 80.0 } else { 40.0 });
    cam::shift_is(c, n.camera, [0.0, 100.0, 0.0]);
    rolls(c, 1000);
    cam::distance_goes(c, n.camera, 786.0, 0.0);
}

/// The camera where the bolt struck: 20 over the ground, looking on from there; a foe's from where the battle has room.
fn where_they_fall(c: &mut Ctx) {
    let n = of(c);
    focus_eases(c, 0.0);
    let focus = n.focus + POINT;
    let at = c.vec(n.bolts[0] + node::VALUE);
    c.set_vec(focus, at);
    let body = c.u32(n.aeon + HANDLE);
    let ground = c.h.api.as_deref().map_or(0.0, |a| a.chr_ground(body));
    c.set_f32(focus + 4, ground - 20.0);
    let back = super::driver::rigid_inverse(&c.mat(n.stands + mat::WORLD));
    let past = apply4(&back, c.vec(focus));
    c.set_vec(n.past + node::VALUE, past);
    if !foes(c) {
        set_angles(c, n.round + node::VALUE, [0x2000, -0x1000, 0]);
        return set_xyz(c, n.eye + POINT, [0.0, 0.0, 150.0]);
    }
    c.set_u32(n.focus + BY, n.stands);
    set_xyz(c, focus, [50.0, 0.0, -400.0]);
    set_angles(c, n.round + node::VALUE, [0; 3]);
    c.set_u32(n.eye + BY, n.stands);
    let label = label(c);
    let eye = match label {
        battle::SIN_CORE => [-20.0, -100.0, 200.0],
        battle::SIN_WHOLE => [-200.0, -100.0, 200.0],
        battle::OMEGA => [-20.0, -50.0, 50.0],
        _ => [-20.0, -50.0, 100.0],
    };
    set_xyz(c, n.eye + POINT, eye);
    rolls(c, if label == battle::SIN_WHOLE { 0x800 } else { 0x200 });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [155, 609, 164, 613] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            // The hooves' elements stand in the file's own data.
            assert_eq!([e.space.u32(0x1000_fed0), e.space.u32(0x1000_fed4)], super::HOOVES);
        }
    }
}
