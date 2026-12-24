//! Power Wave: the two Yu Pagodas gather light, send threads of it into the one they stand by, and it glows. 0578 beside
//! Braska's Final Aeon, which braces itself for it; 0649 beside those Yu Yevon possesses, and himself.
//!
//! Decompiles: work/magic/ego/own_578.c, own_649.c (the addresses below are 0649's).

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::flash_init;
use super::ego_walk::*;
use super::programs::threads::{self, Cast};
use super::ultima::flash;
use super::{RenderCall, SpecularDraw, SpecularParameters, relocate};
use crate::chr::elements::{IDENTITY, mul};

/// The first task and its job, the pagodas' job, the threads', the glow's.
pub const TASKS_0578: [u32; 5] = [0x100b_15b0, 0x1000_8110, 0x1000_6fc0, 0x1000_7320, 0x1000_7e30];
pub const TASKS_0649: [u32; 5] = [0x100b_1f90, 0x1000_7da0, 0x1000_7060, 0x1000_7380, 0x1000_7b30];

pub fn tasks(magic: u32) -> [u32; 5] {
    if magic == 578 { TASKS_0578 } else { TASKS_0649 }
}

/// Runs the job at `job`, if it is one of these files'.
pub fn run_job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    let [_, first, gathers, threads, glows] = tasks(c.eg.layout.magic);
    match job {
        _ if job == first && c.eg.layout.magic == 578 => job_0578(c, task, d),
        _ if job == first => job_0649(c, task, d),
        _ if job == gathers => job_gathers(c, task, d),
        _ if job == threads => job_threads(c, task, d),
        _ if job == glows => job_glows(c, task, d),
        _ => return false,
    }
    true
}

const STATE: u32 = 0x18;
/// The frames a task waits: the first one's, the threads'; the pagodas'; the glow's.
const WAITS: u32 = 0x20;
const PAGODA_WAITS: u32 = 0x1c;
const GLOW_WAITS: u32 = 0x34;
const OVER: u32 = 10000;
const GONE: u32 = 20000;

/// The pagodas' records.
const PAGODA_IDS: [u32; 2] = [0x10ad, 0x10ae];
/// The battle's list both are in.
const LIST: u32 = 0xb;

/// A file's first task's: the one they wave at (character; place, angles, scale, matrix); the pagodas' characters; where on each
/// pagoda the threads go; the flash; the sound. Its tasks, in its memory: each pagoda, the threads to each, the glow.
struct Wave {
    target: [u32; 5],
    pagodas: [u32; 2],
    hearts: [u32; 2],
    flash: u32,
    sound: u32,
    gathers: [u32; 2],
    threads: [u32; 2],
    glows: u32,
}

const WAVE_0578: Wave = Wave {
    target: [0x24, 0x244, 0x29c, 0x270, 0x2c8],
    pagodas: [0xbc, 0x154],
    hearts: [0x1ec, 0x218],
    flash: 0x414,
    sound: 0x9a4c,
    gathers: [0x470, 0x9c0],
    threads: [0xf10, 0x5410],
    glows: 0x9910,
};

const WAVE_0649: Wave = Wave {
    target: [0x24, 0x244, 0x34c, 0x270, 0x3d0],
    pagodas: [0xbc, 0x154],
    hearts: [0x1ec, 0x218],
    flash: 0x7b4,
    sound: 0x9c8c,
    gathers: [0x810, 0xde0],
    threads: [0x13b0, 0x5780],
    glows: 0x9b50,
};

/// 0649's pagodas' places, angles, scales and matrices.
const STAND: [[u32; 4]; 2] = [[0x29c, 0x378, 0x2f4, 0x51c], [0x2c8, 0x3a4, 0x320, 0x668]];
/// 0578's: the slots its three are in, the record of the first of them; the others in the battle (how many, and which), shown
/// again at the end.
const SLOTS: [u8; 3] = [0x14, 0x15, 0x16];
const AEON_ID: u32 = 0x1084;
const OTHERS: u32 = 0x9a08;
const OTHERS_COUNT: u32 = 0x9a48;
const EVERYONE: u32 = 0x10;

/// The file's tables: the parts of each pagoda (where it gathers, at its heart), the part where the threads end, and the
/// threads' values (their two colours, how much of a new heading they take).
const PAGODA_PARTS: u32 = 0x1000_cb20;
const END_PARTS: u32 = 0x1000_cbd0;
const VALUES: u32 = 0x1000_cb30;
const VALUES_SIZE: u32 = 0x50;
const FOLLOWS: u32 = 0x24;

fn counted(c: &mut Ctx, at: u32) {
    let left = c.u32(at).wrapping_sub(1);
    c.set_u32(at, left);
}

fn waits(c: &Ctx, at: u32) -> bool {
    0 < c.u32(at) as i32
}

fn gone(c: &mut Ctx, task: u32, d: u32) {
    c.item_remove(task);
    c.set_u32(d + STATE, GONE);
}

/// 0649's job (10007da0).
fn job_0649(c: &mut Ctx, task: u32, d: u32) {
    let w = WAVE_0649;
    if c.u32(d + STATE) == 13 && !waits(c, d + WAITS) {
        c.set_u32(d + STATE, OVER);
    }
    let waited = !waits(c, d + WAITS);
    match c.u32(d + STATE) {
        0 => {
            begins_0649(c, d);
            next(c, d, 1, 0xf);
        }
        11 if waited => {
            for k in 0..2 {
                sends_0649(
                    c,
                    d + w.threads[k],
                    d + w.target[0],
                    k as u32,
                    [d + w.hearts[k], d + STAND[k][3]],
                );
            }
            next(c, d, 12, 0x28);
        }
        12 if waited => {
            glows(c, d + w.glows, d + w.target[0], d + w.target[4]);
            next(c, d, 13, 0x3c);
        }
        _ => goes_on(c, task, d, &w),
    }
    counted(c, d + WAITS);
}

/// 0578's job (10008110): the aeon braces itself as the threads reach it.
fn job_0578(c: &mut Ctx, task: u32, d: u32) {
    let w = WAVE_0578;
    let slot = c.u32(d + w.target[0] + SLOT) as u8;
    let waited = !waits(c, d + WAITS);
    if c.u32(d + STATE) == 13 && c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0) {
        let others = (0..u32::from(c.u16(d + OTHERS_COUNT))).map(|k| c.u16(d + OTHERS + 2 * k) as u8);
        let others: Vec<u8> = others.collect();
        if let Some(api) = c.h.api.as_deref_mut() {
            api.end_motion(slot, 0);
            for slot in others {
                api.set_visible(slot, 1, 1);
            }
        }
        c.set_u32(d + STATE, OVER);
    }
    match c.u32(d + STATE) {
        0 => {
            begins_0578(c, d);
            next(c, d, 1, 0xf);
        }
        11 if waited => {
            if let Some(api) = c.h.api.as_deref_mut() {
                let braces = if api.motion_number(slot) == 0x10 { 0xb0 } else { 0xb8 };
                api.effect_motion(slot, braces);
            }
            for k in 0..2 {
                sends_0578(c, d + w.threads[k], d + w.target[0], k as u32, d + w.hearts[k]);
            }
            next(c, d, 12, 0x28);
        }
        12 if waited => {
            glows(c, d + w.glows, d + w.target[0], d + w.target[4]);
            c.set_u32(d + STATE, 13);
        }
        _ => goes_on(c, task, d, &w),
    }
    counted(c, d + WAITS);
}

fn next(c: &mut Ctx, d: u32, state: u32, waits: u32) {
    c.set_u32(d + STATE, state);
    c.set_u32(d + WAITS, waits);
}

/// What both first jobs have alike: the flash after the first wait, the end once every task is over.
fn goes_on(c: &mut Ctx, task: u32, d: u32, w: &Wave) {
    match c.u32(d + STATE) {
        1 if !waits(c, d + WAITS) => {
            flashes(c, d + w.flash);
            next(c, d, 11, 0x26);
        }
        OVER => {
            let tasks = w.threads.into_iter().chain(w.gathers);
            if tasks.fold(GONE, |bits, t| bits & c.u32(d + t + STATE)) != 0 {
                for chr in w.pagodas {
                    c.unlink(d + chr);
                    c.chr_end(d + chr);
                }
                c.item_remove(task);
            }
        }
        _ => {}
    }
}

fn id_of(c: &Ctx, slot: u8) -> u32 {
    c.h.api.as_deref().map_or(0, |a| a.chr_id(slot))
}

/// A character's place, angles, scale and a matrix of them.
fn stands(c: &mut Ctx, [chr, place, angles, scale, matrix]: [u32; 5]) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let at = place_of(c, chr);
    c.vec_init(place, Class::Vec, root, at);
    c.node_init(angles, Class::IVec, root);
    c.facing_angles(chr, angles + node::VALUE);
    scale_of(c, chr, scale);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
}

fn place_of(c: &Ctx, chr: u32) -> [f32; 4] {
    let handle = c.u32(chr + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
    [at[0], at[1], at[2], 1.0]
}

/// The pagodas set to work, and the sound where the one they wave at is.
fn works(c: &mut Ctx, d: u32, w: &Wave) {
    let f = c.eg.layout.file;
    let gathers = tasks(c.eg.layout.magic)[2];
    for k in 0..2 {
        let g = d + w.gathers[k];
        c.task_add(g, gathers, g);
        for (at, v) in [
            (gather::HEART, d + w.hearts[k]),
            (gather::WHICH, k as u32),
            (STATE, 0),
            (gather::CHR, d + w.pagodas[k]),
        ] {
            c.set_u32(g + at, v);
        }
    }
    let n = d + w.sound;
    c.se_init(n, f.roots[0], d + w.target[4], f.parts_place, f.oef2, 0);
    c.sound_starts(n);
}

/// The three of them, where they are.
fn begins_0649(c: &mut Ctx, d: u32) {
    let w = WAVE_0649;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let (attacker, target) = (c.u32(f.attacker), u32::from(c.u8(f.targets)));
    let first = usize::from(id_of(c, attacker as u8) != PAGODA_IDS[0]);
    c.chr_init(d + w.pagodas[first], root, attacker, 0);
    c.chr_init(d + w.target[0], root, target, 0);
    let list = c.h.api.as_deref().map(|a| a.battle_list(LIST)).unwrap_or_default();
    let other = list.into_iter().find(|&s| id_of(c, s) == PAGODA_IDS[1 - first]);
    if other.is_none() {
        c.gap("Power Wave with one pagoda (the file then takes what lies past the battle's list)");
    }
    c.chr_init(d + w.pagodas[1 - first], root, other.map_or(0xff, u32::from), 0);
    stands(c, w.target.map(|n| d + n));
    for k in 0..2 {
        let [place, angles, scale, matrix] = STAND[k].map(|n| d + n);
        stands(c, [d + w.pagodas[k], place, angles, scale, matrix]);
    }
    for (heart, x) in w.hearts.into_iter().zip([12.0, -12.0]) {
        c.vec_init(d + heart, Class::Vec, root, [x, -5.0, 0.0, 1.0]);
    }
    works(c, d, &w);
    for k in 0..2 {
        c.set_u32(d + w.gathers[k] + gather::STANDS, d + STAND[k][3]);
    }
}

/// The three of them, each in one of its slots, where they are; whoever else is in the battle.
fn begins_0578(c: &mut Ctx, d: u32) {
    let w = WAVE_0578;
    let root = c.eg.layout.file.roots[0];
    for (chr, id) in
        [w.target[0], w.pagodas[0], w.pagodas[1]].into_iter().zip([AEON_ID, PAGODA_IDS[0], PAGODA_IDS[1]])
    {
        if let Some(slot) = SLOTS.into_iter().find(|&s| id_of(c, s) == id) {
            c.chr_init(d + chr, root, u32::from(slot), 0);
        }
    }
    stands(c, w.target.map(|n| d + n));
    for ((heart, chr), x) in w.hearts.into_iter().zip(w.pagodas).zip([12.0, -12.0]) {
        let at = place_of(c, d + chr);
        c.vec_init(d + heart, Class::Vec, root, [at[0] + x, at[1] - 5.0, at[2] - 5.0, 1.0]);
    }
    works(c, d, &w);
    let list = c.h.api.as_deref().map(|a| a.battle_list(EVERYONE)).unwrap_or_default();
    let others = list.into_iter().filter(|s| !SLOTS.contains(s));
    let mut count = 0;
    for slot in others {
        c.set_u16(d + OTHERS + 2 * count, u16::from(slot));
        count += 1;
    }
    c.set_u16(d + OTHERS_COUNT, count as u16);
}

/// The picture white for a moment, a quarter of it, and gone in twenty frames.
fn flashes(c: &mut Ctx, n: u32) {
    flash_init(c, n);
    let (now, to) = ([255.0, 255.0, 255.0, 64.0], [0.0; 4]);
    c.set_vec(n + flash::NOW, now);
    c.set_vec(n + flash::TO, to);
    c.set_vec(n + flash::WAY, now.map(|v| 0.0 - v));
    c.set_u16(n + flash::ENDS, 1);
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, f32::from_bits(0x3d4c_cccd));
    c.set_f32(n + flash::ALONG, 0.0);
}

/// A pagoda's: which it is, its character, its heart, (0649's) the matrix it stands in; what gathers over it and what is at its
/// heart, each scale, matrix, part (the first's place too), and their sizes: 0578's are in the world, 0649's in that matrix.
mod gather {
    pub const WHICH: u32 = 0x20;
    pub const CHR: u32 = 0x24;
    pub const HEART: u32 = 0x80;
    pub const STANDS: u32 = 0x3cc;
    pub const OVER_IT: [[u32; 4]; 2] = [[0x28, 0x54, 0xb0, 0x350], [0x28, 0x54, 0x134, 0x3d0]];
    pub const IN_IT: [[u32; 3]; 2] = [[0x84, 0x1fc, 0x450], [0x84, 0x280, 0x4d0]];
    pub const SIZES: [[f32; 2]; 2] = [[f32::from_bits(0x3e05_1eb8), 0.6], [130.0, 600.0]];
}

/// A pagoda's job (10007060).
fn job_gathers(c: &mut Ctx, task: u32, d: u32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let slot = c.u32(c.u32(d + gather::CHR) + SLOT) as u8;
    let done = c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0);
    let waited = !waits(c, d + PAGODA_WAITS);
    let which = c.u32(d + gather::WHICH);
    let file = usize::from(c.eg.layout.magic != 578);
    let stands = if file == 0 { f.parts_mat } else { c.u32(d + gather::STANDS) };
    let plays = |c: &mut Ctx, n: u32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(slot, n);
        }
    };
    let next = |c: &mut Ctx, state: u32, waits: u32| {
        c.set_u32(d + STATE, state);
        c.set_u32(d + PAGODA_WAITS, waits);
    };
    match c.u32(d + STATE) {
        0 => {
            plays(c, 0xb2);
            c.set_u32(d + STATE, 1);
        }
        1 if done => {
            plays(c, 0xb3);
            let [place, scale, matrix, part] = gather::OVER_IT[file].map(|n| d + n);
            let x = (which as i32 as f32 * 2.0 - 1.0) * -12.0;
            let of = if file == 0 { place_of(c, c.u32(d + gather::CHR)) } else { [0.0; 4] };
            c.vec_init(place, Class::Vec, root, [of[0] + x, of[1] + 25.0, of[2] - 4.0, 1.0]);
            c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, gather::SIZES[file][0]]);
            c.std_mat_init(matrix, root, stands, place, f.parts_angles, scale);
            let index = c.u32(PAGODA_PARTS + 8 * which);
            c.part_in(part, matrix, index);
            next(c, 2, 0x28);
        }
        2 if waited => {
            let [scale, matrix, part] = gather::IN_IT[file].map(|n| d + n);
            c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, gather::SIZES[file][1]]);
            let heart = c.u32(d + gather::HEART);
            c.std_mat_init(matrix, root, stands, heart, f.parts_angles, scale);
            let index = c.u32(PAGODA_PARTS + 8 * which + 4);
            c.part_in(part, matrix, index);
            next(c, 11, 0x6e);
        }
        11 if waited => {
            plays(c, 0xb4);
            c.set_u32(d + STATE, 0x15);
            c.set_u32(d + gather::WHICH, 0);
        }
        0x15 if done => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(slot, 0);
            }
            gone(c, task, d);
        }
        _ => {}
    }
    counted(c, d + PAGODA_WAITS);
}

/// The threads' task: how strong they still are, a wait more, which pagoda they go to; for each thread the point it leaves from,
/// the angles it leaves by, a scale, the matrix of those, the part there, its emitter and pool; what it goes to (0649's: the
/// pagoda's heart in the world too); 0578's: the matrix of the aeon's element 6 they leave from.
mod wave {
    pub const STRENGTH: u32 = 0x1c;
    pub const MORE: u32 = 0x24;
    pub const WHICH: u32 = 0x28;
    pub const FIRST_0649: super::Thread = super::Thread {
        point: 0x34,
        angles: 0x120,
        scale: 0x9c,
        matrix: 0x180,
        part: 0x420,
        cast: 0x620,
        pool: 0x730,
    };
    pub const HEART: u32 = 0x14c;
    pub const TARGET_0649: u32 = 0x6e0;
    pub const BOTH_0578: [super::Thread; 2] = [
        super::Thread {
            point: 0x34,
            angles: 0x10c,
            scale: 0xb4,
            matrix: 0x2b8,
            part: 0x550,
            cast: 0x750,
            pool: 0x860,
        },
        super::Thread {
            point: 0x74,
            angles: 0x138,
            scale: 0xe0,
            matrix: 0x404,
            part: 0x650,
            cast: 0x7b0,
            pool: 0x2110,
        },
    ];
    pub const CHEST: u32 = 0x164;
    pub const CHEST_ELEMENT: u32 = 6;
    pub const TARGET_0578: u32 = 0x810;
}

#[derive(Clone, Copy)]
struct Thread {
    point: u32,
    angles: u32,
    scale: u32,
    matrix: u32,
    part: u32,
    cast: u32,
    pool: u32,
}

/// An EgoThCst's: its colour, the emitter's threads and flags; its values, the node it leaves from, the matrix it leaves by, its
/// target, its pool, whether a thread is still to be sent.
mod cast {
    pub const COLOUR: u32 = 0x1c;
    pub const THREADS: u32 = 0x30;
    pub const FLAGS: u32 = 0x34;
    pub const VALUES: u32 = 0x40;
    pub const FROM: u32 = 0x44;
    pub const BY: u32 = 0x48;
    pub const TARGET: u32 = 0x4c;
    pub const POOL: u32 = 0x50;
    pub const SENDS: u32 = 0x54;
    /// A thread's heading a unit, its start where the node is.
    pub const AS_IT_GOES: u8 = 0x18;
}

/// An EgoThTgt's beside its place (a target as the threads read it): its reach, pull, core and the next one; the node it is at,
/// the next target's node.
mod aim {
    pub const REACH: u32 = 0x2c;
    pub const PULL: u32 = 0x30;
    pub const CORE: u32 = 0x34;
    pub const NEXT: u32 = 0x38;
    pub const AT: u32 = 0x3c;
    pub const NEXT_NODE: u32 = 0x40;
}

/// 10007710: a thread from the target's point 0x11 to pagoda `k`'s heart.
fn sends_0649(c: &mut Ctx, d: u32, target: u32, k: u32, [heart, stands]: [u32; 2]) {
    let root = c.eg.layout.file.roots[0];
    let t = wave::FIRST_0649;
    c.task_add(d, tasks(649)[3], d);
    let handle = c.u32(target + HANDLE);
    c.node_init(d + t.point, Class::Optpos, root);
    c.set_f32(d + t.point + 0x28, 1.0);
    c.set_u32(d + t.point + 0x2c, handle);
    c.set_u32(d + t.point + 0x30, 0x11);
    let slot = c.u32(target + SLOT) as u8;
    let wide = c.h.api.as_deref().map_or(0.0, |a| a.reach(slot));
    leaves(c, d, target, t, k * 0x6000 + 0x1_0000 - 0x3000, wide * 0.1 * 0.4);
    if k != 0 {
        let index = c.u32(END_PARTS + 4 * k);
        c.part_in(d + t.part, d + t.matrix, index);
    }
    c.node_init(d + wave::HEART, Class::RtPos, root);
    c.set_u32(d + wave::HEART + 0x2c, heart);
    c.set_u32(d + wave::HEART + 0x30, stands);
    aim_init(c, d + wave::TARGET_0649, d + wave::HEART);
    cast_init(c, d, t, d + wave::TARGET_0649, k);
    c.set_u32(d + wave::WHICH, k);
    c.set_u32(d + STATE, 0);
}

/// 10007730 in 0578: two threads from the aeon's side to pagoda `k`'s heart.
fn sends_0578(c: &mut Ctx, d: u32, target: u32, k: u32, heart: u32) {
    let root = c.eg.layout.file.roots[0];
    let both = wave::BOTH_0578;
    c.task_add(d, tasks(578)[3], d);
    let handle = c.u32(target + HANDLE);
    bone_mat_init(c, d + wave::CHEST, handle, wave::CHEST_ELEMENT);
    let side = k as f32 * 2.0 - 1.0;
    let other = 1.0 - k as f32;
    let points = [[12.0, 0.5, side * 5.0, 1.0], [7.0 - other * 0.4, 1.5 - other * -0.5, side * 7.5, 1.0]];
    for ((t, point), turn) in
        both.into_iter().zip(points).zip([k * 0x8000 + 0x1_0000 - 0x4000, k * 0xc000 + 0x1_0000 - 0x6000])
    {
        c.node_init(d + t.point, Class::RtPos2, root);
        c.set_vec(d + t.point + 0x2c, point);
        c.set_u32(d + t.point + 0x3c, d + wave::CHEST);
        leaves(c, d, target, t, turn, 0.5);
        let index = c.u32(END_PARTS + 4 * k);
        c.part_in(d + t.part, d + t.matrix, index);
    }
    aim_init(c, d + wave::TARGET_0578, heart);
    for t in both {
        cast_init(c, d, t, d + wave::TARGET_0578, k);
    }
    c.set_u32(d + wave::WHICH, k);
    c.set_u32(d + STATE, 0);
}

/// The matrix a thread leaves by: at its point, as the target faces and `turn` more (a whole turn is 0x10000).
fn leaves(c: &mut Ctx, d: u32, target: u32, t: Thread, turn: u32, size: f32) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.node_init(d + t.angles, Class::IVec, root);
    c.facing_angles(target, d + t.angles + node::VALUE);
    let y = d + t.angles + node::VALUE + 4;
    let turned = c.u32(y).wrapping_add(turn).wrapping_sub(0x1_0000);
    c.set_u32(y, turned);
    c.vec_init(d + t.scale, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(d + t.matrix, root, f.parts_mat, d + t.point, d + t.angles, d + t.scale);
    c.set_u8(d + t.matrix + mat::ORDER, 1);
}

fn aim_init(c: &mut Ctx, n: u32, at: u32) {
    let root = c.eg.layout.file.roots[0];
    c.node_init(n, Class::ThTgt, root);
    c.set_u32(n + aim::AT, at);
    c.set_u32(n + aim::NEXT_NODE, 0);
    for (at, v) in [(aim::REACH, 100.0), (aim::PULL, 1.0), (aim::CORE, 5.0)] {
        c.set_f32(n + at, v);
    }
}

/// An EgoThCst's construction (100064b0), its pool of two threads made; one is to be sent.
fn cast_init(c: &mut Ctx, d: u32, t: Thread, aim: u32, k: u32) {
    let n = d + t.cast;
    let parts = c.eg.layout.file.roots[1];
    c.node_init(n, Class::ThCst, parts);
    for (at, v) in [
        (cast::TARGET, aim),
        (cast::FROM, d + t.point),
        (cast::BY, d + t.matrix),
        (cast::POOL, d + t.pool),
        (cast::VALUES, VALUES + VALUES_SIZE * k),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_vec(n + cast::COLOUR, [1.0; 4]);
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::cast_init(r, emitter, 2, 0x40));
    c.set_u8(n + cast::FLAGS, cast::AS_IT_GOES);
    c.set_u8(n + cast::SENDS, 1);
}

fn emitter(c: &Ctx, n: u32) -> Cast {
    Cast {
        threads: n + cast::THREADS,
        // (The threads' module counts the values from 0x10 before the first of them.)
        values: c.u32(n + cast::VALUES) - 0x10,
        pool: c.u32(n + cast::POOL),
        target: c.u32(n + cast::TARGET) + node::VALUE,
    }
}

/// Their job (10007380): they straighten, stay a while and fade over nineteen frames.
fn job_threads(c: &mut Ctx, task: u32, d: u32) {
    let values = VALUES + VALUES_SIZE * c.u32(d + wave::WHICH);
    if c.u32(d + STATE) == 0 {
        c.set_u32(d + STATE, 1);
        c.set_u32(d + WAITS, 5);
    }
    let waited = !waits(c, d + WAITS);
    match c.u32(d + STATE) {
        1 if waited => {
            let follows = c.f32(values + FOLLOWS) + f32::from_bits(0x3d4c_cccd);
            c.set_f32(values + FOLLOWS, follows);
            if 0.7 <= follows {
                c.set_u32(d + STATE, 11);
                c.set_u32(d + wave::MORE, 1);
                c.set_u32(d + WAITS, 0x1e);
            }
        }
        11 if waited => {
            let more = c.u32(d + wave::MORE);
            if more != 0 {
                c.set_u32(d + wave::MORE, more - 1);
                c.set_u32(d + WAITS, 0xf);
            } else {
                c.set_u32(d + STATE, 0x29);
                c.set_u32(d + WAITS, 0xe);
            }
        }
        0x29 if waited => {
            c.set_f32(d + wave::STRENGTH, 1.0);
            c.set_u32(d + STATE, 0x2a);
            fades(c, task, d, values);
        }
        0x2a => fades(c, task, d, values),
        _ => {}
    }
    counted(c, d + WAITS);
}

/// The two colours a little less each frame, and less by more each time; then the threads are gone.
fn fades(c: &mut Ctx, task: u32, d: u32, values: u32) {
    let strength = c.f32(d + wave::STRENGTH) - f32::from_bits(0x3d4c_cccd);
    c.set_f32(d + wave::STRENGTH, strength);
    if 0.0 < strength {
        for k in 0..8 {
            let v = f32::from(c.u8(values + k)) * strength;
            c.set_u8(values + k, v as i32 as u8);
        }
        return;
    }
    let threads: &[Thread] = if c.eg.layout.magic == 578 { &wave::BOTH_0578 } else { &[wave::FIRST_0649] };
    for t in threads {
        let n = d + t.cast;
        c.unlink(n);
        c.e.render.push(RenderCall::Destroy { object: n, ref_index: 0 });
    }
    gone(c, task, d);
}

/// EgoThTgt's run (10006830), its children run: where its node is, and the next target.
pub fn aim_run(c: &mut Ctx, n: u32, frame: u8) {
    let (at, next) = (c.u32(n + aim::AT), c.u32(n + aim::NEXT_NODE));
    c.run_node(at, frame);
    if next != 0 {
        c.run_node(next, frame);
    }
    c.set_u32(n + aim::NEXT, if next == 0 { 0 } else { next + node::VALUE });
    for k in (0..12).step_by(4) {
        let v = c.u32(at + node::VALUE + k);
        c.set_u32(n + node::VALUE + k, v);
    }
}

/// EgoThCst's run (10006540), its children run: a thread sent out if one is to be; its threads step (not while the frames are
/// held) and are drawn.
pub fn cast_run(c: &mut Ctx, n: u32) {
    let by = c.vec(c.u32(n + cast::BY) + mat::WORLD + 0x20);
    let heading = super::rcef::vu0_normalize(by.map(|v| v * -1.0));
    let heading = [heading[0], heading[1], heading[2], 1.0];
    let from = c.vec(c.u32(n + cast::FROM) + node::VALUE);
    let emitter = emitter(c, n);
    let sends = c.u8(n + cast::SENDS);
    let colour = c.vec(n + cast::COLOUR);
    c.set_u8(n + cast::SENDS, sends & !1);
    let held = c.held();
    let f = c.eg.layout.file;
    let clip = mul(&c.mat(f.screen), &c.mat(f.view_copy));
    c.threads_with(|r| {
        if sends & 1 != 0 {
            threads::cast_add(r, emitter, from, heading);
        }
        if !held {
            threads::threads_step(r, emitter, from, heading);
        }
        threads::cast_draw(r, emitter, n, colour, clip, !held);
    });
}

/// The glow's: how fast its texture goes over the body and how that grows (both ways), the character, the glow itself.
const GOES: [u32; 2] = [0x30, 0x38];
const GOES_ON: [u32; 2] = [0x3c, 0x40];
const GLOW_CHR: u32 = 0x44;
const GLOW: u32 = 0x48;

/// An EgoChrOvr's: its matrix, the character, a matrix, its texture; its colour (red first) and strength, how far its texture has
/// gone, its flags, the frames until it is seen.
mod glow {
    pub const MATRIX: u32 = 0x1c;
    pub const CHR: u32 = 0x68;
    pub const BY: u32 = 0x6c;
    pub const TEXTURE: u32 = 0x70;
    pub const MESH: u32 = 0x74;
    pub const COLOUR: u32 = 0x78;
    pub const STRENGTH: u32 = 0x7b;
    pub const NEAR: u32 = 0x7c;
    pub const FLAT: u32 = 0x80;
    pub const GONE: [u32; 2] = [0x98, 0x9c];
    pub const FLAGS: u32 = 0xa4;
    pub const DELAY: u32 = 0xaa;
    pub const ENDS: u32 = 0x10;
}

/// 10007cb0: the one they wave at glows. (10002fa0 makes a copy of the body's PS2 mesh, which the remaster never draws.)
fn glows(c: &mut Ctx, d: u32, chr: u32, by: u32) {
    let f = c.eg.layout.file;
    c.task_add(d, tasks(c.eg.layout.magic)[4], d);
    let texture = relocate::oef2_get(&c.e.space, f.oef2, 2, 2);
    let n = d + GLOW;
    c.node_init(n, Class::ChrOvr, f.roots[1]);
    c.set_mat(n + glow::MATRIX, &IDENTITY);
    for (at, v) in [
        (glow::CHR, chr),
        (glow::BY, by),
        (glow::TEXTURE, texture),
        (glow::MESH, 0),
        (glow::FLAGS, 2),
        (glow::COLOUR, 0x0080_2080),
        (glow::NEAR, 20000.0f32.to_bits()),
        (glow::FLAT, 0),
        (glow::GONE[0], 0),
        (glow::GONE[1], 0),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_u16(n + glow::DELAY, 1);
    c.set_u32(d + GLOW_CHR, chr);
    c.set_u32(d + GOES[0], 0);
    c.set_u32(d + STATE, 0);
}

/// Its job (10007b30): it comes, the body itself brighter by far, stays and goes.
fn job_glows(c: &mut Ctx, task: u32, d: u32) {
    let handle = c.u32(c.u32(d + GLOW_CHR) + HANDLE);
    let brightens = |c: &mut Ctx, by: f32, frames: i32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.shade_rgb(handle, [by; 3], frames);
        }
    };
    let strength = d + GLOW + glow::STRENGTH;
    if c.u32(d + STATE) == 0 {
        for (at, v) in GOES.into_iter().zip([-40000i32, 80000]).chain(GOES_ON.into_iter().zip([0, 0])) {
            c.set_u32(d + at, v as u32);
        }
        brightens(c, 3.0, 0x3c);
        c.set_u32(d + STATE, 1);
    }
    match c.u32(d + STATE) {
        1 => {
            let v = c.u8(strength).wrapping_add(4);
            c.set_u8(strength, v);
            if v == 0x40 {
                c.set_u32(d + STATE, 2);
                c.set_u32(d + GLOW_WAITS, 0x28);
            }
        }
        2 if !waits(c, d + GLOW_WAITS) => {
            brightens(c, 1.0, 0x28);
            c.set_u32(d + STATE, 3);
        }
        3 => {
            let v = c.u8(strength).wrapping_sub(4);
            c.set_u8(strength, v);
            if v == 0 {
                let flags = c.u16(d + GLOW + glow::FLAGS) | glow::ENDS as u16;
                c.set_u16(d + GLOW + glow::FLAGS, flags);
                c.set_u32(d + STATE, 11);
                c.set_u32(d + GLOW_WAITS, 2);
            }
        }
        11 if !waits(c, d + GLOW_WAITS) => gone(c, task, d),
        _ => {}
    }
    for k in 0..2 {
        let goes = c.u32(d + GOES[k]);
        let at = d + GLOW + glow::GONE[k];
        let on = c.u32(at).wrapping_add(goes);
        c.set_u32(at, on);
        let faster = goes.wrapping_add(c.u32(d + GOES_ON[k]));
        c.set_u32(d + GOES[k], faster);
    }
    counted(c, d + GLOW_WAITS);
}

/// EgoChrOvr's run (10003110), its children run: the body drawn once more, with its texture going over it (0xdbc: its specular
/// slot of mode 0).
pub fn glow_run(c: &mut Ctx, n: u32) {
    let delay = c.u16(n + glow::DELAY) as i16;
    c.set_u16(n + glow::DELAY, delay.wrapping_sub(1) as u16);
    if 0 < delay {
        return;
    }
    if c.u8(n + glow::STRENGTH) != 0 {
        let handle = c.u32(c.u32(n + glow::CHR) + HANDLE);
        let words = c.u32(n + glow::TEXTURE);
        let texture = super::vfx::Texture::from_words(c.u32(words), c.u32(words + 4));
        let (w, h) = (texture.width, texture.height);
        let colour: [f32; 4] =
            std::array::from_fn(|k| f32::from(c.u8(n + glow::COLOUR + k as u32)) * 0.007_812_5);
        let [u, v] = glow::GONE.map(|at| c.u32(n + at) as i32);
        let matrix = c.mat(n + glow::MATRIX);
        if let Some(body) = c.h.api.as_deref().and_then(|a| a.body_key(handle)) {
            c.e.render.push(RenderCall::Specular(Box::new(SpecularDraw {
                last: true,
                body,
                mode: 0,
                texture,
                parameters: SpecularParameters {
                    uv_offset: [crate::et::own::scroll(u, w), crate::et::own::scroll(v, h)],
                    float1: colour[3],
                    matrix,
                    vector1: Some(colour),
                    vector2: [w as f32, h as f32, 1.0, 0.0],
                },
            })));
        }
    }
    if c.u32(n + glow::FLAGS) & glow::ENDS != 0 {
        c.unlink(n);
    }
}
