//! The "rcef" effect framework the battle effect group 00983bd694 is built on (the exe's 924000–931000, effect
//! API slots 0x6ac–0x83c), with the original's memory layout.
//!
//! - The main context lives at its original address ([`MAIN`], DAT 25d5a20): +4 the effect's id, +8 its OEF2
//!   file, +0xc a word the draws keep (DAT 230fd2c), +0x14 / +0x18 the particle groups, +0x1c the task list
//!   (two 0xbc-byte end markers, priorities 0 and 0xffff), +0x198 the attacker, +0x19c / +0x1a0 the targets
//!   (MsGetTargetSortList), +0x1c0.. the screen colour ramp, +0x1f8.. the screen shake, +0x218.. the motion
//!   blur ramp, +0x22c the frame count.
//! - Every task is an object of 0x490 bytes from the effect's pool (925140): +0 flags (1 alive, 2 run again,
//!   4 ended), +4 / +8 the list links, +0xc eight run functions (a stack: +0xac the level), +0x2c eight
//!   four-word data blocks (one per level), +0xb0 the after-run (930060), +0xb4 the end (92fee0), +0xb8 the
//!   priority; then the object: +0xbc its mode, +0xc0.. its parent and siblings, +0xd0 place / +0xe0 speed /
//!   +0xf0 push, +0x100 turn (degrees) / +0x110 / +0x120, +0x130 scale / +0x140 / +0x150, +0x160 the part's
//!   scale, +0x170 colour / +0x180 / +0x190, +0x1b0 its own matrix, +0x1f0 its world matrix, +0x230 the base
//!   it hangs on, +0x270 / +0x274 the character (and element) it follows, +0x280 its particle part, +0x330
//!   its sprite animation, +0x3c0 its model.
//! - A run function is an address: the framework's own (the waits, the counter) run here; the effect file's
//!   are its driver's ([`Dll`]), each ported from that file.
//! - The run (overlay entry 4, rcefMainProcRunAfter): the camera matrices, every task in priority order (a task
//!   made during the pass runs in it too), the ended ones freed; with no task left the effect is done
//!   (btl_on_event_done, every frame from then on); then the colour ramp (unless held), the shake and the blur.

use super::driver::{Effect, Host};
use super::{Part, relocate};
use crate::chr::elements::{IDENTITY, Mat, mul};

/// The main context's address (DAT 25d5a20) and the span kept (to the targets' angle table's end, 25d5eb8).
pub const MAIN: u32 = 0x025d_5a20;
const MAIN_SIZE: u32 = 0x4a0;

/// The main context's fields.
pub mod main {
    pub const ID: u32 = 4;
    pub const FILE: u32 = 8;
    pub const DRAW_WORD: u32 = 0xc;
    pub const PART_COUNT: u32 = 0x14;
    pub const PARTS: u32 = 0x18;
    pub const TASKS: u32 = 0x1c;
    pub const ATTACKER: u32 = 0x198;
    pub const TARGET_COUNT: u32 = 0x19c;
    pub const TARGETS: u32 = 0x1a0;
    pub const RAMP_ON: u32 = 0x1c0;
    pub const RAMP_FROM: u32 = 0x1c4;
    pub const RAMP_TO: u32 = 0x1d4;
    pub const RAMP_FRAMES: u32 = 0x1e4;
    pub const RAMP_COUNT: u32 = 0x1e8;
    pub const BLEND: u32 = 0x1ec;
    pub const RAMP_RUNNING: u32 = 0x1f0;
    pub const RAMP_HELD: u32 = 0x1f4;
    pub const SHAKE_MODE: u32 = 0x1f8;
    pub const SHAKE_STEP: u32 = 0x1fc;
    pub const SHAKE_FRAMES: u32 = 0x200;
    pub const SHAKE_COUNT: u32 = 0x204;
    pub const SHAKE_BASE: u32 = 0x208;
    pub const SHAKE_RANGE: u32 = 0x20c;
    pub const SHAKE_PHASE: u32 = 0x210;
    pub const SHAKE_ON: u32 = 0x214;
    pub const BLUR_MODE: u32 = 0x218;
    pub const BLUR_LEVEL: u32 = 0x21c;
    pub const BLUR_FRAMES: u32 = 0x220;
    pub const BLUR_COUNT: u32 = 0x224;
    pub const BLUR_ON: u32 = 0x228;
    pub const FRAMES: u32 = 0x22c;
    /// The targets' angle table (924a20): up to 16 records of 0x24 bytes (+0 flags, +4 the slot, +8 the ground
    /// distance, +0xc the heading, +0x10 the height difference, +0x14 the ground direction), their count (u16),
    /// the attacker's facing turned (4.712389 − heading), the targets' centre.
    pub const ANGLES: u32 = 0x240;
    pub const ANGLE_COUNT: u32 = 0x480;
    pub const OWN_ANGLE: u32 = 0x484;
    pub const CENTRE: u32 = 0x488;
}

/// A task's (and object's) fields.
pub mod task {
    pub const FLAGS: u32 = 0;
    pub const PREV: u32 = 4;
    pub const NEXT: u32 = 8;
    pub const FNS: u32 = 0xc;
    pub const DATA: u32 = 0x2c;
    pub const LEVEL: u32 = 0xac;
    pub const AFTER: u32 = 0xb0;
    pub const END: u32 = 0xb4;
    pub const PRIORITY: u32 = 0xb8;
    /// The end markers' size (0x92ed10's clear).
    pub const MARKER: u32 = 0xbc;
    pub const MODE: u32 = 0xbc;
    pub const PARENT: u32 = 0xc0;
    pub const PLACE: u32 = 0xd0;
    pub const SPEED: u32 = 0xe0;
    pub const PUSH: u32 = 0xf0;
    pub const TURN: u32 = 0x100;
    pub const TURN_SPEED: u32 = 0x110;
    pub const TURN_PUSH: u32 = 0x120;
    pub const SCALE: u32 = 0x130;
    pub const SCALE_SPEED: u32 = 0x140;
    pub const SCALE_PUSH: u32 = 0x150;
    pub const PART_SCALE: u32 = 0x160;
    pub const COLOUR: u32 = 0x170;
    pub const COLOUR_SPEED: u32 = 0x180;
    pub const COLOUR_PUSH: u32 = 0x190;
    pub const OWN: u32 = 0x1b0;
    pub const WORLD: u32 = 0x1f0;
    pub const BASE: u32 = 0x230;
    pub const CHR: u32 = 0x270;
    pub const ELEMENT: u32 = 0x274;
    pub const PAR: u32 = 0x280;
    pub const ANIME: u32 = 0x330;
    pub const MODEL: u32 = 0x3c0;
    pub const SIZE: u32 = 0x490;
}

/// The framework's own run functions (exe addresses, as the tasks keep them).
pub mod exe {
    /// 930430 (slot 0x6ac): until the data's slot plays no script motion (787840 is −1).
    pub const WAIT_MOTION: u32 = 0x0093_0430;
    /// 930460 (0x7bc): until the data's slot's record +0x415 is clear (7aaac0).
    pub const WAIT_MOVE: u32 = 0x0093_0460;
    /// 930490 (0x6b0): until the object's particle part ends.
    pub const WAIT_PAR: u32 = 0x0093_0490;
    /// 9304b0 (0x6b4): until the effect system is free (7fce10).
    pub const WAIT_FREE: u32 = 0x0093_04b0;
    /// 9304d0 (0x6b8): one frame.
    pub const WAIT_FRAME: u32 = 0x0093_04d0;
    /// 930500 (0x738): until no sound bank loads (TkSndReportStatus).
    pub const WAIT_SOUNDS: u32 = 0x0093_0500;
    /// 930520 (0x6bc): until the task is the only one left.
    pub const WAIT_ALONE: u32 = 0x0093_0520;
    /// 9303c0 (0x75c): until the colour ramp ends.
    pub const WAIT_RAMP: u32 = 0x0093_03c0;
    /// 930350 (0x79c): until the object's sprite animation ends.
    pub const WAIT_ANIME: u32 = 0x0093_0350;
    /// 92ee90 (0x70c's): the data's count down to the end.
    pub const COUNT: u32 = 0x0092_ee90;
    /// 92ed00: nothing (the end markers' end).
    pub const NOTHING: u32 = 0x0092_ed00;
    /// 930060 / 92fee0: an object's after-run and end.
    pub const OBJECT_AFTER: u32 = 0x0093_0060;
    pub const OBJECT_END: u32 = 0x0092_fee0;
}

/// The run functions behind the API slots the effect files use as task functions (their thunks jump there).
pub fn slot_function(slot: u32) -> Option<u32> {
    Some(match slot {
        0x6ac => exe::WAIT_MOTION,
        0x6b0 => exe::WAIT_PAR,
        0x6b4 => exe::WAIT_FREE,
        0x6b8 => exe::WAIT_FRAME,
        0x6bc => exe::WAIT_ALONE,
        0x738 => exe::WAIT_SOUNDS,
        0x75c => exe::WAIT_RAMP,
        0x79c => exe::WAIT_ANIME,
        0x7bc => exe::WAIT_MOVE,
        _ => return None,
    })
}

/// The effect files of the group that are ported (files with the same code share one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dll {
    M0187,
    /// 0196 and 0334; 0335 and 0362; 0336 and 0363; 0337 and 0364; 0339 and 0366.
    M0196,
    M0335,
    M0336,
    M0337,
    M0339,
    M0521,
    M0528,
    M0194,
    M0359,
    M0522,
    M0195,
    M0300,
    M0313,
    M0526,
    M0534,
    M0193,
    M0378,
    M0356,
    M0357,
    M0416,
    M0525,
    M0191,
    M0382,
    M0360,
    M0301,
    M0415,
    M0384,
    M0535,
    M0421,
    M0312,
    M0510,
    M0529,
    M0361,
}

/// A ported file: its code and its layout (start arguments, first task, program table, thunks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RcefLayout {
    pub dll: Dll,
    pub f: super::rcef_layouts::RcefFile,
}

/// The driver and data layout of an effect file of the group, when it is ported.
pub fn layout(magic: u32) -> Option<(RcefLayout, super::driver::Layout)> {
    let dll = match magic {
        187 => Dll::M0187,
        196 | 334 => Dll::M0196,
        335 | 362 => Dll::M0335,
        336 | 363 => Dll::M0336,
        337 | 364 => Dll::M0337,
        339 | 366 => Dll::M0339,
        521 => Dll::M0521,
        528 => Dll::M0528,
        194 => Dll::M0194,
        359 => Dll::M0359,
        522 => Dll::M0522,
        195 => Dll::M0195,
        300 => Dll::M0300,
        313 => Dll::M0313,
        526 => Dll::M0526,
        534 => Dll::M0534,
        193 => Dll::M0193,
        378 => Dll::M0378,
        356 => Dll::M0356,
        357 => Dll::M0357,
        416 => Dll::M0416,
        525 => Dll::M0525,
        191 => Dll::M0191,
        382 => Dll::M0382,
        360 => Dll::M0360,
        301 => Dll::M0301,
        415 => Dll::M0415,
        384 => Dll::M0384,
        535 => Dll::M0535,
        421 => Dll::M0421,
        312 => Dll::M0312,
        510 => Dll::M0510,
        529 => Dll::M0529,
        361 => Dll::M0361,
        _ => return None,
    };
    let f = *super::rcef_layouts::RCEF_FILES.iter().find(|f| f.magic == magic)?;
    Some((
        RcefLayout { dll, f },
        super::driver::Layout { oef2: f.file, table: f.table, work: f.heap, work_size: f.heap_size },
    ))
}

/// A running particle part of an object (its +0x280 block keeps the flags and the time; the part itself is the
/// runtime's).
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectPart {
    pub object: u32,
    pub part: Part,
}

/// The framework's state beside the memory: the objects' particle parts, the six magic-tied parts some
/// effects keep (DAT 193c0d0 .. 193c0e8), the part scale the particle step hands the programs (DAT 230fd50).
#[derive(Debug, Clone, PartialEq)]
pub struct Rcef {
    pub layout: RcefLayout,
    pub parts: Vec<ObjectPart>,
    pub kept: [u32; 6],
    pub part_scale: [f32; 3],
    /// The camera's turn alone, inverted (DAT 25d59e0: the facing objects' matrix).
    pub facing: Mat,
    /// The sprite animation draw's gap was reported.
    pub anime_gap: bool,
    pub model_gap: bool,
    pub palette_gap: bool,
}

impl Rcef {
    pub fn new(layout: RcefLayout) -> Rcef {
        Rcef {
            layout,
            parts: Vec::new(),
            kept: [0; 6],
            part_scale: [1.0; 3],
            facing: IDENTITY,
            anime_gap: false,
            model_gap: false,
            palette_gap: false,
        }
    }
}

/// What a run function works with: the effect (its space and runtime), the framework's state, the engine.
#[derive(Debug)]
pub struct Ctx<'a, 'b, 'c> {
    pub e: &'a mut Effect,
    pub rc: &'a mut Rcef,
    pub h: &'b mut Host<'c>,
}

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// fistp in the nearest mode (the x87's rounding): the integer indefinite outside the range.
fn round_int(v: f32) -> i32 {
    let r = v.round_ties_even();
    if r.is_nan() || !(-2_147_483_648.0..2_147_483_648.0).contains(&r) { i32::MIN } else { r as i32 }
}

/// rcVec3fLength (921250): (x² + y²) + z², rooted wide, kept as a float.
pub fn length3(v: [f32; 4]) -> f32 {
    ((d(v[0]) * d(v[0]) + d(v[1]) * d(v[1])) + d(v[2]) * d(v[2])).sqrt() as f32
}

/// op_rt_m_yxz (921360): x, y, z over their length (w kept); all four zero for a length not above 0.
pub fn normalize(v: [f32; 4]) -> [f32; 4] {
    let len = length3(v);
    if len <= 0.0 || len.is_nan() {
        return [0.0; 4];
    }
    let k = (1.0 / d(len)) as f32;
    [(d(v[0]) * d(k)) as f32, (d(v[1]) * d(k)) as f32, (d(k) * d(v[2])) as f32, v[3]]
}

/// FFXVu0Normalize (704200, slot 0x3a0 after its copy): with the squared length (kept as a float) finite and
/// above the smallest normal float, x, y, z times 1 / its root (w kept); else all four zero.
pub fn vu0_normalize(v: [f32; 4]) -> [f32; 4] {
    let s = ((d(v[1]) * d(v[1]) + d(v[0]) * d(v[0])) + d(v[2]) * d(v[2])) as f32;
    if !s.is_finite() || s <= f32::MIN_POSITIVE {
        return [0.0; 4];
    }
    let len = d(s).sqrt() as f32;
    let k = (1.0 / d(len)) as f32;
    [(d(v[0]) * d(k)) as f32, (d(v[1]) * d(k)) as f32, (d(v[2]) * d(k)) as f32, v[3]]
}

/// 9212c0 (slot 0x800): a × b (x, y, z; w left as the output's: 0 here).
pub fn cross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    cross_w(a, b, 0.0)
}

/// 9212c0: the cross product a × b (x, y, z; each pair of products taken wide).
pub fn cross_w(a: [f32; 4], b: [f32; 4], w: f32) -> [f32; 4] {
    [
        (d(a[1]) * d(b[2]) - d(a[2]) * d(b[1])) as f32,
        (d(a[2]) * d(b[0]) - d(a[0]) * d(b[2])) as f32,
        (d(b[1]) * d(a[0]) - d(b[0]) * d(a[1])) as f32,
        w,
    ]
}

/// 92d7e0 (slot 0x7c0): radians to the engine's turn (x, y, z × −4096 / 2π; y a quarter turn less).
pub fn radians_to_turn(a: [f32; 4]) -> [f32; 4] {
    let k = f32::from_bits(0xc422_f983);
    [a[0] * k, a[1] * k - 1024.0, a[2] * k, a[3]]
}

/// rcMat4fSetScaleVec3f (7e9a30): `m` turned about y, then x, then z by `angles` (4096 a turn), then moved by
/// `by` (x, y, z added to the translation).
pub fn turn_move(m: &Mat, angles: [f32; 4], by: [f32; 4]) -> Mat {
    let mut o = crate::et::ops::turn(m, b'y', angles[1]);
    o = crate::et::ops::turn(&o, b'x', angles[0]);
    o = crate::et::ops::turn(&o, b'z', angles[2]);
    o[12] += by[0];
    o[13] += by[1];
    o[14] += by[2];
    o
}

fn row(m: &Mat, i: usize) -> [f32; 4] {
    [m[i * 4], m[i * 4 + 1], m[i * 4 + 2], m[i * 4 + 3]]
}

fn set_row(m: &mut Mat, i: usize, v: [f32; 4]) {
    m[i * 4..i * 4 + 4].copy_from_slice(&v);
}

impl Ctx<'_, '_, '_> {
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
    pub fn mat(&self, at: u32) -> Mat {
        std::array::from_fn(|i| self.f32(at + 4 * i as u32))
    }
    pub fn set_mat(&mut self, at: u32, m: &Mat) {
        for (i, x) in m.iter().enumerate() {
            self.set_f32(at + 4 * i as u32, *x);
        }
    }

    /// A main context word.
    pub fn main(&self, field: u32) -> u32 {
        self.u32(MAIN + field)
    }
    pub fn attacker(&self) -> u32 {
        self.main(main::ATTACKER)
    }
    pub fn target(&self, i: u32) -> u32 {
        self.main(main::TARGETS + 4 * i)
    }

    /// The address of the task's data block at its current level (+0x2c + level · 0x10).
    pub fn data(&self, t: u32) -> u32 {
        t + task::DATA + self.u32(t + task::LEVEL).wrapping_mul(0x10)
    }

    /// The C runtime's rand.
    pub fn rand(&mut self) -> i32 {
        self.h.crt.rand()
    }

    // The task list.

    /// 930290: the list at `at`: two end markers (0x92ed10's clear: alive, the end 92ed00, priority 0x8000),
    /// the first priority 0, the second 0xffff, linked to each other.
    fn list_init(&mut self, at: u32) {
        let tail = at + task::MARKER;
        for m in [at, tail] {
            for i in 0..task::MARKER / 4 {
                self.set_u32(m + 4 * i, 0);
            }
            self.set_u32(m + task::FLAGS, 1);
            self.set_u32(m + task::END, exe::NOTHING);
            self.set_u32(m + task::PRIORITY, 0x8000);
        }
        self.set_u32(at + task::NEXT, tail);
        self.set_u32(at + task::PRIORITY, 0);
        self.set_u32(tail + task::PRIORITY, 0xffff);
        self.set_u32(tail + task::PREV, at);
        self.set_u32(tail + task::NEXT, 0);
    }

    /// 925170 (slot 0x6c8): a new object task (from the pool, 92ff20's set-up) put in the list before the
    /// first task of a higher priority, its run function `f`; its address (0 when the pool is full).
    pub fn create(&mut self, f: u32) -> u32 {
        let t = self.e.env.alloc(&mut self.e.space, task::SIZE);
        if t == 0 {
            log::error!("effect {}: rcef: the pool holds no further task (0x490)", self.e.magic);
            return 0;
        }
        self.object_init(t);
        // 930220: before the first entry whose priority is above the new one's.
        let mut p = MAIN + main::TASKS;
        let prio = self.u32(t + task::PRIORITY) as i32;
        while self.u32(p + task::PRIORITY) as i32 <= prio {
            p = self.u32(p + task::NEXT);
            if p == 0 {
                break;
            }
        }
        if p != 0 {
            let prev = self.u32(p + task::PREV);
            self.set_u32(prev + task::NEXT, t);
            self.set_u32(t + task::PREV, prev);
            self.set_u32(p + task::PREV, t);
            self.set_u32(t + task::NEXT, p);
        }
        self.set_next(t, f);
        t
    }

    /// 92ff20: an object's set-up: cleared, alive (92ed10: the end 92ed00, priority 0x8000), its after-run
    /// and end, scale 1 (w 0), part scale 1 (w 0), colour 1, its three matrices the unit one, its parts
    /// cleared (rcefParInit, rcefAnimeInit, 92f750).
    fn object_init(&mut self, t: u32) {
        for i in 0..task::SIZE / 4 {
            self.set_u32(t + 4 * i, 0);
        }
        self.set_u32(t + task::FLAGS, 1);
        self.set_u32(t + task::PRIORITY, 0x8000);
        self.set_u32(t + task::END, exe::OBJECT_END);
        self.set_u32(t + task::AFTER, exe::OBJECT_AFTER);
        self.set_vec(t + task::SCALE, [1.0, 1.0, 1.0, 0.0]);
        self.set_vec(t + task::PART_SCALE, [1.0, 1.0, 1.0, 0.0]);
        self.set_vec(t + task::COLOUR, [1.0; 4]);
        for m in [task::OWN, task::WORLD, task::BASE] {
            self.set_mat(t + m, &IDENTITY);
        }
        // rcefParInit: +0x5c / +0x9c / +0xa0 / +0xa4 1.0, +0x6c 1.
        let p = t + task::PAR;
        self.set_f32(p + 0x5c, 1.0);
        self.set_f32(p + 0x9c, 1.0);
        self.set_u32(p + 0x6c, 1);
        self.set_f32(p + 0xa0, 1.0);
        self.set_f32(p + 0xa4, 1.0);
        // rcefAnimeInit: +0x44 0x200.
        self.e.space.set_u16(t + task::ANIME + 0x44, 0x200);
    }

    /// 92ee20 (slot 0x708): the run function of the task's current level.
    pub fn set_next(&mut self, t: u32, f: u32) {
        let level = self.u32(t + task::LEVEL);
        self.set_u32(t + task::FNS + level.wrapping_mul(4), f);
    }

    /// 92ee40 (slot 0x734): the same, and the task runs again at once.
    pub fn go_to(&mut self, t: u32, f: u32) {
        self.set_next(t, f);
        let fl = self.u32(t);
        self.set_u32(t, fl | 2);
    }

    /// 92ecb0 (slot 0x704): a further level running `f` (up to 7).
    pub fn push(&mut self, t: u32, f: u32) {
        let level = self.u32(t + task::LEVEL) as i32;
        if level < 7 {
            let l = (level + 1) as u32;
            self.set_u32(t + task::LEVEL, l);
            self.set_u32(t + task::FNS + l * 4, f);
        }
    }

    /// 92ee60 (slot 0x70c): a further level counting `n` frames down (none for `n` ≤ 0).
    pub fn wait(&mut self, t: u32, n: i32) {
        if n > 0 {
            self.push(t, exe::COUNT);
            let at = self.data(t);
            self.set_u32(at, n as u32);
        }
    }

    /// 92ee00: back a level (rcefTaskRetSeqCont) and run again at once.
    pub fn back(&mut self, t: u32) {
        let level = self.u32(t + task::LEVEL) as i32;
        if level > 0 {
            self.set_u32(t + task::LEVEL, (level - 1) as u32);
        }
        let fl = self.u32(t);
        self.set_u32(t, fl | 2);
    }

    /// The task ends (its flag 4: freed after the pass; its after-run no longer runs).
    pub fn end(&mut self, t: u32) {
        let fl = self.u32(t);
        self.set_u32(t, fl | 4);
    }

    /// 92ed90: the task's run: its current function until it stops asking to run again, then its after-run
    /// unless it ended.
    fn run_task(&mut self, t: u32) {
        loop {
            let fl = self.u32(t);
            self.set_u32(t, fl & !2);
            let level = self.u32(t + task::LEVEL);
            let f = self.u32(t + task::FNS + level.wrapping_mul(4));
            if f != 0 {
                self.call(f, t);
            }
            if self.u32(t) & 2 == 0 {
                break;
            }
        }
        let after = self.u32(t + task::AFTER);
        if after != 0 && self.u32(t) & 4 == 0 {
            self.call(after, t);
        }
    }

    /// 92ed50: the task out of the list, its end function run, its block back to the pool.
    fn free_task(&mut self, t: u32) {
        let (prev, next) = (self.u32(t + task::PREV), self.u32(t + task::NEXT));
        self.set_u32(prev + task::NEXT, next);
        self.set_u32(next + task::PREV, prev);
        let end = self.u32(t + task::END);
        if end != 0 {
            self.call(end, t);
        }
        self.e.env.free(&mut self.e.space, t);
    }

    /// 930300: every task run (the list followed as it is, so one made in the pass runs too), then the ended
    /// ones freed.
    fn run_list(&mut self) {
        let head = MAIN + main::TASKS;
        let mut p = head;
        while p != 0 {
            self.run_task(p);
            p = self.u32(p + task::NEXT);
        }
        let mut p = head;
        while p != 0 {
            let next = self.u32(p + task::NEXT);
            if self.u32(p) & 4 != 0 {
                self.free_task(p);
            }
            p = next;
        }
    }

    /// A run function by its address: the framework's own here, the effect file's its driver's.
    pub fn call(&mut self, f: u32, t: u32) {
        log::trace!("rcef {}: task {t:#x} runs {f:#x}", self.e.magic);
        match f {
            exe::NOTHING => {}
            exe::WAIT_MOTION => {
                let slot = self.u32(self.data(t)) as u8;
                let busy = self.h.api.as_deref().map_or(-1, |a| a.motion_check(slot));
                if busy == -1 {
                    self.back(t);
                }
            }
            exe::WAIT_MOVE => {
                let slot = self.u32(self.data(t)) as u8;
                let moving = self.h.api.as_deref().is_some_and(|a| a.record_u8(slot, 0x415) != 0);
                if !moving {
                    self.back(t);
                }
            }
            exe::WAIT_PAR => {
                if self.e.space.u8(t + task::PAR) & 1 == 0 {
                    self.back(t);
                }
            }
            exe::WAIT_FREE => {
                if !self.h.api.as_deref().is_some_and(|a| a.busy()) {
                    self.back(t);
                }
            }
            exe::WAIT_FRAME => self.back(t),
            exe::WAIT_SOUNDS => {
                if !self.h.api.as_deref().is_some_and(|a| a.sounds_loading()) {
                    self.back(t);
                }
            }
            exe::WAIT_ALONE => {
                let head = MAIN + main::TASKS;
                let tail = head + task::MARKER;
                if self.u32(head + task::NEXT) == t && self.u32(tail + task::PREV) == t {
                    self.back(t);
                }
            }
            exe::WAIT_RAMP => {
                if self.main(main::RAMP_RUNNING) == 0 {
                    self.back(t);
                }
            }
            exe::WAIT_ANIME => {
                if self.e.space.u8(t + task::ANIME) & 1 == 0 {
                    self.back(t);
                }
            }
            exe::COUNT => {
                let at = self.data(t);
                let n = self.u32(at).wrapping_sub(1);
                self.set_u32(at, n);
                if (n as i32) < 1 {
                    self.back(t);
                }
            }
            exe::OBJECT_AFTER => self.object_after(t),
            exe::OBJECT_END => self.object_end(t),
            _ => {
                if !super::rcef_files::call(self, f, t) {
                    log::error!(
                        "GAP: effect {}: rcef run function {f:#x} is not ported (task {t:#x})",
                        self.e.magic
                    );
                    self.end(t);
                }
            }
        }
    }

    // The objects.

    /// 930060: an object's after-run: its own matrix, its world matrix, its particle part, its sprite
    /// animation, its model.
    fn object_after(&mut self, t: u32) {
        self.own_matrix(t);
        self.world_matrix(t);
        self.par_step(t);
        if self.e.space.u8(t + task::ANIME) & 1 != 0 {
            self.anime_step(t);
        }
        if self.e.space.u8(t + task::MODEL) & 1 != 0 {
            self.model_draw(t);
        }
    }

    /// An object's colour (its floats, 1 for 128) as a draw takes it.
    fn draw_colour(&self, at: u32) -> [u8; 4] {
        std::array::from_fn(|k| ((self.f32(at + 4 * k as u32) * 128.0) as i32).clamp(0, 0xff) as u8)
    }

    /// 92f510: the object's model at its world matrix, with its flags (+0x10) and blend (+0x18).
    fn model_draw(&mut self, t: u32) {
        let m = t + task::MODEL;
        let world = self.mat(self.u32(m + 0x80));
        let matrix = mul(&self.e.world, &world);
        self.set_mat(m + 0x88, &matrix);
        let (flags, blend) = (self.u32(m + 0x10), self.e.space.u8(m + 0x18));
        let draw = super::ModelDraw {
            object: m,
            ref_index: 0,
            record: 0,
            model: self.u32(m + 4),
            flags,
            blend,
            texture_word: 0,
            offsets: (0, 0),
            colour: self.draw_colour(self.u32(m + 0x84)),
            matrix,
            work: self.u32(m + 0x3c),
            work_matrix: Some(world),
            vertices: 0,
            second: 0,
            part_word: 0,
            create: super::programs::blend_state(blend),
            semi: flags & 4 != 0,
            finish: false,
            fade: None,
            lights: None,
        };
        self.e.render.push(super::RenderCall::Model(Box::new(draw)));
    }

    /// rcefAnimeProc (92f290): the sprite animation's frame at the object's world matrix, over eight times the shape
    /// buffer the others have.
    fn anime_draw(&mut self, t: u32) {
        let a = t + task::ANIME;
        let world = self.mat(self.u32(a + 0x48));
        let matrix = mul(&self.e.world, &world);
        self.set_mat(a + 0x50, &matrix);
        let shape = self.u32(a + 4);
        let frame = u32::from(self.e.space.u16(a + 0x42));
        let pieces = shape.wrapping_add(self.e.space.u16(shape + 0x10 + frame * 8) as i16 as i32 as u32);
        let blend = self.e.space.u8(pieces.wrapping_add(self.u32(pieces + 4)) + 4);
        let draw = super::ShapeDraw {
            object: a,
            ref_index: 0,
            entry: 0,
            shape,
            frame,
            flags: 0,
            colour: self.draw_colour(self.u32(a + 0x4c)),
            matrix,
            work_matrix: None,
            create: Some(super::programs::blend_state(blend)),
            path3: false,
            age: 0,
        };
        self.e.render.push(super::RenderCall::Shape(Box::new(draw)));
    }

    /// 92fee0: an object's end: its part's end (92efc0, nothing), its sprite's and model's render entries
    /// given back (InitVFXRenderDataShp).
    fn object_end(&mut self, t: u32) {
        for object in [t + task::ANIME, t + task::MODEL] {
            self.e.render.push(super::RenderCall::Destroy { object, ref_index: 0 });
        }
    }

    /// rcefObjCalcLocalMatrix (92f9d0): the speeds and pushes added (place, turn, scale: x, y, z; colour: all
    /// four), then the own matrix: the scale, turned by the turn (degrees to 4096 a turn), at the place; with
    /// mode 0x2000 first turned to face against the speed; with 0x4000 facing the camera (only the z turn).
    fn own_matrix(&mut self, t: u32) {
        let add3 = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3]];
        let add4 = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        for (v, s, p, all) in [
            (task::PLACE, task::SPEED, task::PUSH, false),
            (task::TURN, task::TURN_SPEED, task::TURN_PUSH, false),
            (task::SCALE, task::SCALE_SPEED, task::SCALE_PUSH, false),
            (task::COLOUR, task::COLOUR_SPEED, task::COLOUR_PUSH, true),
        ] {
            let add = if all { add4 } else { add3 };
            let speed = add(self.vec(t + s), self.vec(t + p));
            self.set_vec(t + s, speed);
            let now = add(self.vec(t + v), speed);
            self.set_vec(t + v, now);
        }
        let turn = self.vec(t + task::TURN);
        let k = f32::from_bits(0x4136_0b61);
        let mut angles = [turn[0] * k, turn[1] * k, turn[2] * k, turn[3]];
        self.set_mat(t + task::OWN, &IDENTITY);
        let s = self.vec(t + task::SCALE);
        let mut m = IDENTITY;
        m[0] = s[0];
        m[5] = s[1];
        m[10] = s[2];
        let mode = self.u32(t + task::MODE);
        if mode & 0x2000 != 0 {
            let turned = turn_move(&m, angles, [0.0; 4]);
            let v = self.vec(t + task::SPEED);
            // 92f7f0(.., -1.0): x, y, z times −1.
            let dir = normalize([-v[0], -v[1], -v[2], v[3]]);
            let mut face = IDENTITY;
            let r0 = normalize(cross_w(dir, [0.0, -1.0, 0.0, 0.0], 0.0));
            set_row(&mut face, 0, r0);
            set_row(&mut face, 2, dir);
            let r1 = normalize(cross_w(r0, dir, face[7]));
            set_row(&mut face, 1, r1);
            m = mul(&face, &turned);
        }
        if mode & 0x4000 != 0 {
            angles[0] = 0.0;
            angles[1] = 0.0;
            let z = turn_move(&IDENTITY, angles, [0.0; 4]);
            m = mul(&z, &m);
            m = mul(&self.rc.facing, &m);
            angles[2] = 0.0;
        }
        let place = self.vec(t + task::PLACE);
        let own = turn_move(&m, angles, place);
        self.set_mat(t + task::OWN, &own);
    }

    /// 92fe30: the base the object hangs on (once, or every frame with mode 0x100: 92fc60), then its world
    /// matrix: base · own.
    fn world_matrix(&mut self, t: u32) {
        let mode = self.u32(t + task::MODE);
        if mode & 0x1000 == 0 || mode & 0x100 != 0 {
            let base = self.base_matrix(t);
            self.set_mat(t + task::BASE, &base);
            let mode = self.u32(t + task::MODE);
            self.set_u32(t + task::MODE, mode | 0x1000);
        }
        let world = mul(&self.mat(t + task::BASE), &self.mat(t + task::OWN));
        self.set_mat(t + task::WORLD, &world);
    }

    /// 92fc60: the base: modes without 2 and 4 the parent's world matrix (the unit one without a parent); mode 2
    /// the character's element matrix (92e240: its rows × 100), mode 4 a background object's; then 0x20 the
    /// z row levelled and the others made from it, 0x10 only the character's facing (a quarter turn less) at
    /// the place, 0x40 no turn; the rows normalised unless 0x80.
    fn base_matrix(&mut self, t: u32) -> Mat {
        let mode = self.u32(t + task::MODE);
        let mut b = if mode & 6 == 0 {
            let parent = self.u32(t + task::PARENT);
            if parent == 0 { IDENTITY } else { self.mat(parent + task::WORLD) }
        } else if mode & 2 == 0 {
            log::error!(
                "GAP: effect {}: rcef base on a background object (908df0, rcbg) is not ported",
                self.e.magic
            );
            IDENTITY
        } else {
            let chr = self.u32(t + task::CHR);
            let element = self.u32(t + task::ELEMENT);
            self.element_matrix(chr, element)
        };
        if mode & 0x20 != 0 {
            let mut z = row(&b, 2);
            z[1] = 0.0;
            let n = normalize(z);
            if n[0] == 0.0 && n[1] == 0.0 && n[2] == 0.0 {
                b = IDENTITY;
            } else {
                set_row(&mut b, 2, n);
                let r0 = cross_w(n, [0.0, 1.0, 0.0, 0.0], b[3]);
                set_row(&mut b, 0, r0);
                let r1 = cross_w(r0, n, b[7]);
                set_row(&mut b, 1, r1);
            }
        }
        if mode & 0x10 != 0 {
            let at = row(&b, 3);
            let chr = self.u32(t + task::CHR);
            let handle = self.chr_handle(chr);
            let facing = self.h.api.as_deref().map_or(0.0, |a| a.chr_facing(handle));
            let y = (-d(facing) * 651.898_620_605_468_8 - 1024.0) as f32;
            b = turn_move(&IDENTITY, [0.0, y, 0.0, 0.0], at);
        }
        if mode & 0x40 != 0 {
            for i in [1, 2, 3, 4, 6, 7, 8, 9, 0xb] {
                b[i] = 0.0;
            }
            b[0] = 1.0;
            b[5] = 1.0;
            b[10] = 1.0;
        }
        if mode & 0x80 == 0 {
            for i in 0..3 {
                let n = normalize(row(&b, i));
                set_row(&mut b, i, n);
            }
        }
        b
    }

    /// rcefGetChrHandle (92e1c0): in a battle the slot's handle (MsGetChrHandle), else the bound character's
    /// (AtelGetCharHandleFromBindPC).
    pub fn chr_handle(&self, chr: u32) -> u32 {
        match self.h.api.as_deref() {
            Some(a) => a.chr_handle(chr as u8),
            None => 0,
        }
    }

    /// 833c30: the character's element matrix in the world: its root matrix · the element's (its translation
    /// × 1000); none before the body's first batch or past its last element.
    pub fn chr_matrix(&self, chr: u32, element: u32) -> Option<Mat> {
        let handle = self.chr_handle(chr);
        let api = self.h.api.as_deref()?;
        let m = mul(&api.chr_root(handle)?, &api.element_base(handle, element)?);
        Some(m)
    }

    /// 833c30, loud when the element has no matrix (the original reads its table past the element).
    fn chr_matrix_or_unit(&self, chr: u32, element: u32) -> Mat {
        self.chr_matrix(chr, element).unwrap_or_else(|| {
            log::error!(
                "effect {}: rcef: element {element} of character {chr:#x} has no matrix yet",
                self.e.magic
            );
            IDENTITY
        })
    }

    /// 92e240: the character's element matrix, its rows' x, y, z × 100 (92e630).
    pub fn element_matrix(&self, chr: u32, element: u32) -> Mat {
        let mut m = self.chr_matrix_or_unit(chr, element);
        for r in 0..3 {
            for k in 0..3 {
                m[r * 4 + k] = (d(m[r * 4 + k]) * 100.0) as f32;
            }
        }
        m
    }

    /// 0x780 (92e000): the element option point `point` of the character hangs on (835660 /
    /// Ch_OptposGetElement; loud when it has none: the original returns an unset word).
    pub fn point_element(&self, chr: u32, point: u32) -> u32 {
        let handle = self.chr_handle(chr);
        match self.h.api.as_deref().and_then(|a| a.option_element(handle, point)) {
            Some((e, _)) => e as u32,
            None => {
                log::error!(
                    "effect {}: rcef: character {chr:#x} has no option point {point} (Ch_OptposGetElement)",
                    self.e.magic
                );
                0
            }
        }
    }

    /// 0x720 (92e2f0): the place of the character's element (its world matrix's translation row).
    pub fn element_place(&self, chr: u32, element: u32) -> [f32; 4] {
        row(&self.chr_matrix_or_unit(chr, element), 3)
    }

    /// 0x724 (92e340): the same for the element of option point `point`.
    pub fn point_place(&self, chr: u32, point: u32) -> [f32; 4] {
        let e = self.point_element(chr, point);
        self.element_place(chr, e)
    }

    /// 0x73c (92e270): the element matrix (× 100) of option point `point`'s element.
    pub fn point_matrix(&self, chr: u32, point: u32) -> Mat {
        let e = self.point_element(chr, point);
        self.element_matrix(chr, e)
    }

    /// 0x768 rcefGetChrElemPos(chr, element, p, out): `p` × 1000 (x, y, z; w 1), through the element's world
    /// matrix; (the scaled `p`, the place).
    pub fn element_point(&self, chr: u32, element: u32, p: [f32; 4]) -> ([f32; 4], [f32; 4]) {
        let m = self.chr_matrix_or_unit(chr, element);
        let q = [(d(p[0]) * 1000.0) as f32, (d(p[1]) * 1000.0) as f32, (d(p[2]) * 1000.0) as f32, 1.0];
        (q, crate::chr::elements::apply4(&m, q))
    }

    /// 0x754 (92e4f0): a random direction on the ground (x and z from rand in −1..1, normalised; drawn again
    /// while both are 0).
    pub fn random_ground(&mut self) -> [f32; 4] {
        loop {
            let x = (f64::from(self.rand()) / 32767.0 * 2.0 - 1.0) as f32;
            let z = (f64::from(self.rand()) / 32767.0 * 2.0 - 1.0) as f32;
            let v = normalize([x, 0.0, z, 0.0]);
            if v[0] != 0.0 || v[2] != 0.0 {
                return v;
            }
        }
    }

    /// 0x788 (92e580): between `a` and `b` at `t`: mode 1 eased in and out ((sin(t·32768 − 16384) + 1) / 2),
    /// mode 2 eased out (sin(t·16384)), else straight.
    pub fn between(a: f32, b: f32, t: f32, mode: i32) -> f32 {
        let span = b - a;
        let sine = crate::traced_tables::sine();
        match mode {
            1 => {
                let i = (d(t) * 32768.0 - 16384.0) as i64 as i32;
                let k = ((f64::from(sine[(i >> 4 & 0xfff) as usize]) + 1.0) * 0.5) as f32;
                (d(k) * d(span) + d(a)) as f32
            }
            2 => {
                let i = (d(t) * 16384.0) as i64 as i32;
                (d(sine[(i >> 4 & 0xfff) as usize]) * d(span) + d(a)) as f32
            }
            _ => (d(span) * d(t) + d(a)) as f32,
        }
    }

    /// 0x72c (92e750): the slot turns (795eb0 mode 1) over `frames`; 0x730 (92e960): towards `other` (mode 2).
    pub fn turn(&mut self, slot: u32, mode: u8, other: u8, frames: i32, slow: i32) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.turn(slot as u8, mode, 0, other, frames, slow);
        }
    }

    /// 0x798 rcefSetMove (7ab540): a timed move of the slot.
    #[allow(clippy::too_many_arguments)]
    pub fn timed_move(
        &mut self,
        slot: u32,
        kind: u8,
        other: u8,
        start: f32,
        frames: i32,
        speed_up: i32,
        slow_down: i32,
        short: f32,
        extra: f32,
        lower: f32,
        rise: f32,
    ) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.timed_move(
                slot as u8, kind, other, start, frames, speed_up, slow_down, short, extra, lower, rise,
            );
        }
    }

    /// 0x54 (82ae30 Ch_ModelSetAlpha): a part of the character's model's alpha.
    pub fn part_alpha(&mut self, handle: u32, part: i32, alpha: f32) {
        if let Some(api) = self.h.api.as_deref_mut()
            && !api.set_part_alpha(handle, part, alpha)
        {
            log::warn!("effect {}: Ch_ModelSetAlpha(part {part}) over the model's parts", self.e.magic);
        }
    }

    /// 0x458 (82aea0 Ch_ModelSetHide): a part of the character's model hidden or shown.
    pub fn part_hidden(&mut self, handle: u32, part: i32, hidden: i32) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_part_hidden(handle, part, hidden);
        }
    }

    /// 0x4a0 MsSetMonVisible(slot, on) / 0x3b8 MsSetChrVisibleAppear: part 2 / 1 of the slot's shown state.
    pub fn set_visible(&mut self, slot: u32, part: usize, on: u8) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_visible(slot as u8, part, on);
        }
    }

    /// 0x7a0 (92e110): the character's height between its option points 0 and 2 (Ch_OptposGet) × 10.
    pub fn point_height(&self, chr: u32) -> f32 {
        let h = self.chr_handle(chr);
        let Some(api) = self.h.api.as_deref() else { return 0.0 };
        let (a, b) = (api.chr_point(h, 0), api.chr_point(h, 2));
        ((d(a[1]) - d(b[1])) * 10.0) as f32
    }

    /// 0x7a4 (92e3a0): the character's radius base (82ad70: its model block's +0x1c) × 10.
    pub fn radius(&self, chr: u32) -> f32 {
        let h = self.chr_handle(chr);
        let r = self.h.api.as_deref().map_or(0.0, |a| a.radius_base(h));
        (d(r) * 10.0) as f32
    }

    /// 0x610 (78ca20): the slot's damage motion.
    pub fn damage_motion(&mut self, slot: u32, motion: i32, flag: i32) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.damage_motion(slot as u8, motion, flag);
        }
    }

    /// 0x394 op_matrix_light4_vector (FFXVu0ApplyMatrix): m · v.
    pub fn apply(m: &Mat, v: [f32; 4]) -> [f32; 4] {
        crate::chr::elements::apply4(m, v)
    }

    /// 0x828 rcefVibrate(n, m): pad vibration stream `m` from the file's entry `n` (OEF2 kind 5) on channel 7.
    pub fn vibrate(&mut self, n: u32, m: u32) {
        let record = relocate::oef2_entry(&self.e.space, self.main(main::FILE), 5, n);
        let bytes = super::sdk::vibration_bytes(&self.e.space, record, m);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.vibration(7, m, bytes);
        }
    }

    /// 0x770 (92e020): the element's place less option point 0's element's (x, y, z; w the first's), × 10.
    pub fn element_offset(&self, chr: u32, element: u32) -> [f32; 4] {
        let base = self.point_element(chr, 0);
        let a = row(&self.chr_matrix_or_unit(chr, element), 3);
        let b = row(&self.chr_matrix_or_unit(chr, base), 3);
        [(a[0] - b[0]) * 10.0, (a[1] - b[1]) * 10.0, (a[2] - b[2]) * 10.0, a[3]]
    }

    /// 0x774 (92dfd0): the slot's facing (MsMoveSpline; 0 without a body) brought into 0..2π (92d810: a
    /// negative one 2π less fmod(−f, 2π), one past 2π fmod(f, 2π)).
    pub fn heading(&self, slot: u32) -> f32 {
        let f = self.h.api.as_deref().and_then(|a| a.facing(slot as u8)).unwrap_or(0.0);
        let turn = 6.283_185_482_025_146_5f64;
        if f < 0.0 {
            (turn - (-d(f)) % turn) as f32
        } else if turn < d(f) {
            (d(f) % turn) as f32
        } else {
            f
        }
    }

    /// 0x804 (92e360 → 92e380): the place of option point `point`'s element, its height 0.
    pub fn point_place_flat(&self, chr: u32, point: u32) -> [f32; 4] {
        let mut p = self.point_place(chr, point);
        p[1] = 0.0;
        p
    }

    /// 0x808 (92e400): |a − b| as a float, the other way round past π (2π less it).
    pub fn angle_between(a: f32, b: f32) -> f32 {
        let v = (d(a) - d(b)).abs() as f32;
        if d(v) <= std::f64::consts::PI { v } else { (6.283_185_482_025_146_5 - d(v)) as f32 }
    }

    /// 92ec20: a ground direction's heading: acos(−z), from x > 0 the other way round (2π less it).
    pub fn direction_heading(v: [f32; 4]) -> f32 {
        let a = (-d(v[2])).acos() as f32;
        if 0.0 < v[0] { (6.283_185_482_025_146_5 - d(a)) as f32 } else { a }
    }

    /// 0x81c (924a20): the targets' angle table from the attacker's element (mode 0) or option point (else) `a`
    /// to each target's `b` (up to 16): its ground direction, distance, heading and height difference, the
    /// targets' centre (summed, × 1 / count), the attacker's turned facing (92de30(92dfd0)).
    pub fn target_angles(&mut self, a: u32, a_mode: i32, b: u32, b_mode: i32) {
        for i in 0..600 {
            self.e.space.set_u8(MAIN + main::ANGLES + i, 0);
        }
        let count = (self.main(main::TARGET_COUNT) as i16).min(0x10);
        self.e.space.set_u16(MAIN + main::ANGLE_COUNT, count as u16);
        let attacker = self.attacker();
        let own = (4.712_389 - d(self.heading(attacker))) as f32;
        self.set_f32(MAIN + main::OWN_ANGLE, own);
        let from = if a_mode == 0 { self.element_place(attacker, a) } else { self.point_place(attacker, a) };
        for i in 0..count.max(0) as u32 {
            let r = MAIN + main::ANGLES + i * 0x24;
            let slot = self.target(i);
            self.set_u32(r + 4, slot);
            let to = if b_mode == 0 { self.element_place(slot, b) } else { self.point_place(slot, b) };
            let c = self.vec(MAIN + main::CENTRE);
            self.set_vec(MAIN + main::CENTRE, [c[0] + to[0], c[1] + to[1], c[2] + to[2], c[3]]);
            let mut v = [to[0] - from[0], to[1] - from[1], to[2] - from[2], to[3]];
            self.set_f32(r + 0x10, v[1]);
            v[1] = 0.0;
            v[3] = 0.0;
            self.set_f32(r + 8, length3(v));
            let v = normalize(v);
            self.set_vec(r + 0x14, v);
            self.set_f32(r + 0xc, Ctx::direction_heading(v));
        }
        let k = (1.0 / f64::from(count as i32)) as f32;
        let c = self.vec(MAIN + main::CENTRE);
        self.set_vec(MAIN + main::CENTRE, [c[0] * k, c[1] * k, c[2] * k, c[3]]);
    }

    /// 0x80c / 0x810 / 0x814 / 0x818 (9249a0..): the table's turned facing, and target `i`'s height difference,
    /// heading and distance.
    pub fn own_angle(&self) -> f32 {
        self.f32(MAIN + main::OWN_ANGLE)
    }
    pub fn angle_record(&self, i: u32, at: u32) -> f32 {
        self.f32(MAIN + main::ANGLES + i.wrapping_mul(0x24) + at)
    }

    /// 0x77c (92d9a0): the character's element turned in place by `angles` (radians: × −4096 / 2π, y less a
    /// quarter turn) about its base point, at the body's place: W(place) · T(base) · E(turn) · T(−base) · 0.001
    /// (the base the element's base matrix's translation × 0.001).
    pub fn element_turn(&self, chr: u32, element: u32, angles: [f32; 4]) -> Mat {
        let h = self.chr_handle(chr);
        let k = f32::from_bits(0xc422_f983);
        let a = [angles[0] * k, angles[1] * k - 1024.0, angles[2] * k, angles[3]];
        let e = turn_move(&IDENTITY, a, [0.0; 4]);
        let base = self.h.api.as_deref().and_then(|api| api.element_base(h, element)).unwrap_or_else(|| {
            log::error!("effect {}: rcef: element {element} of {chr:#x} has no base matrix", self.e.magic);
            IDENTITY
        });
        let mk = f32::from_bits(0xba83_126f);
        let t = [(d(base[12]) * d(mk)) as f32, (d(base[13]) * d(mk)) as f32, (d(base[14]) * d(mk)) as f32];
        let mut m = IDENTITY;
        m[12..15].copy_from_slice(&t);
        let place = self.h.api.as_deref().map_or([0.0; 4], |api| api.home_place_now(chr as u8));
        let mut w = IDENTITY;
        w[12..16].copy_from_slice(&place);
        let mut out = IDENTITY;
        for i in [0, 5, 10] {
            out[i] = f32::from_bits(0x3a83_126f);
        }
        out = mul(&m, &out);
        out = mul(&e, &out);
        m[12] = -m[12];
        m[13] = -m[13];
        m[14] = -m[14];
        out = mul(&m, &out);
        mul(&w, &out)
    }

    /// 0x790 rcefSetChrBaseMatrix2(chr, m, 0): the body's origin matrix `m` with its rows' x, y, z scaled by
    /// the model's size × the body's scale (Ch_GetDataScale, Ch_GetScale).
    pub fn set_base_matrix(&mut self, chr: u32, m: &Mat) {
        let h = self.chr_handle(chr);
        let Some(api) = self.h.api.as_deref_mut() else { return };
        let size = api.data_scale(h);
        let sc = api.body_scale(h);
        let k = [(d(size) * d(sc[0])) as f32, (d(sc[1]) * d(size)) as f32, (d(size) * d(sc[2])) as f32];
        let mut o = *m;
        for r in 0..3 {
            for c in 0..3 {
                o[r * 4 + c] = (d(o[r * 4 + c]) * d(k[r])) as f32;
            }
        }
        api.set_org(h, Some(o));
    }

    /// 0x78c (92e730): the body's origin matrix off.
    pub fn base_matrix_off(&mut self, chr: u32) {
        let h = self.chr_handle(chr);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_org(h, None);
        }
    }

    /// 0x750 (930800 → 930770): a character snapshot record (0x100 bytes from the pool): its colour bytes
    /// 0x80 each, +0x5c 0x8080, its two matrices (+0x80, +0xc0) the unit one.
    pub fn chr_new(&mut self) -> u32 {
        let r = self.e.env.alloc(&mut self.e.space, 0x100);
        if r == 0 {
            log::error!("effect {}: rcef: the pool holds no character record", self.e.magic);
            return 0;
        }
        for i in 0..0x40 {
            self.set_u32(r + 4 * i, 0);
        }
        log::trace!(
            "effect {}: rcef's snapshot render buffers (yiMalloc, 8361b0 / 836240) are the renderer's",
            self.e.magic
        );
        self.set_u32(r + 0x10, 0x1c);
        self.e.space.set_u8(r + 0x18, 0x44);
        self.set_u32(r + 0x28, 0x8080_8080);
        self.set_u32(r + 0x30, r + 0x80);
        self.set_u32(r + 0x3c, r + 0xc0);
        self.e.space.set_u16(r + 0x5c, 0x8080);
        self.set_mat(r + 0x80, &IDENTITY);
        self.set_mat(r + 0xc0, &IDENTITY);
        r
    }

    /// 0x744 rcefChrCreate(record, chr, a, b): the record takes the character's handle and its root matrix
    /// (+0xc0); the body's +0x194 bit 13 set (82eb60). The copy of its model (8037c0's size from the pool,
    /// 803220 / 803360, its texture and palette bases) is the renderer's.
    pub fn chr_create(&mut self, r: u32, chr: u32, _a: u32, _b: u32) {
        let h = self.chr_handle(chr);
        self.set_u32(r + 4, h);
        log::error!(
            "GAP: effect {}: rcef's character snapshot (its model copy, 8037c0 / 803220) is not made",
            self.e.magic
        );
        let root = self.h.api.as_deref().and_then(|a| a.chr_root(h)).unwrap_or(IDENTITY);
        self.set_mat(r + 0xc0, &root);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.chr_bit13(h, true);
        }
    }

    /// 0x74c rcefChrDraw(record): its matrix (the screen's view · its root), the body's draw situation 1
    /// (830160), the draw of the copy with its colour bytes / 128 (the renderer's).
    pub fn chr_draw(&mut self, r: u32) {
        let h = self.u32(r + 4);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_draw_situation(h, 1);
        }
        if !self.rc.model_gap {
            self.rc.model_gap = true;
            log::error!(
                "GAP: effect {}: rcef's character snapshot draw (rcefChrDraw) is not ported",
                self.e.magic
            );
        }
    }

    /// 0x748 (930600): the record's model copy freed (opus_mdc_free) and the record back to the pool.
    pub fn chr_free(&mut self, r: u32) {
        self.e.env.free(&mut self.e.space, r);
    }

    /// 0x838 (925130): the colour ramp's frame now (924c70).
    pub fn ramp_now(&mut self) {
        self.colour_ramp();
    }

    /// 0x834 MsResetBindEffect(handle).
    pub fn reset_bind_effect(&mut self, h: u32) {
        if let Some(m) = self.h.et.as_deref_mut() {
            m.reset_bind_effect(h);
        }
    }

    /// 0x7c8 (92d8c0): the element turned by `angles` (as 0x77c) about its base point, not placed:
    /// E(turn) · T(−base × 0.001) · 0.001.
    pub fn element_turn_local(&self, chr: u32, element: u32, angles: [f32; 4]) -> Mat {
        let h = self.chr_handle(chr);
        let e = turn_move(&IDENTITY, radians_to_turn(angles), [0.0; 4]);
        let base = self.h.api.as_deref().and_then(|api| api.element_base(h, element)).unwrap_or_else(|| {
            log::error!("effect {}: rcef: element {element} of {chr:#x} has no base matrix", self.e.magic);
            IDENTITY
        });
        let mk = f32::from_bits(0xba83_126f);
        let mut x = IDENTITY;
        for k in 0..3 {
            x[12 + k] = (d(base[12 + k]) * d(mk)) as f32;
        }
        let mut out = IDENTITY;
        for i in [0, 5, 10] {
            out[i] = f32::from_bits(0x3a83_126f);
        }
        out = mul(&x, &out);
        mul(&e, &out)
    }

    /// 0x7dc (92e170): the character's option point 0's z axis (its element matrix × 100), normalised.
    pub fn facing_axis(&self, chr: u32) -> [f32; 4] {
        let m = self.point_matrix(chr, 0);
        normalize([m[8], m[9], m[10], m[11]])
    }

    /// 0x3b0 (833c30) on a handle: the element's world matrix.
    pub fn handle_matrix(&self, h: u32, element: u32) -> Mat {
        let Some(api) = self.h.api.as_deref() else { return IDENTITY };
        match (api.chr_root(h), api.element_base(h, element)) {
            (Some(r), Some(e)) => mul(&r, &e),
            _ => {
                log::error!(
                    "effect {}: rcef: element {element} of handle {h:#x} has no matrix yet",
                    self.e.magic
                );
                IDENTITY
            }
        }
    }

    /// 0x790 with an output: the scaled matrix kept at `out` too.
    pub fn set_base_matrix_to(&mut self, chr: u32, m: &Mat, out: u32) {
        let h = self.chr_handle(chr);
        let Some(api) = self.h.api.as_deref_mut() else { return };
        let size = api.data_scale(h);
        let sc = api.body_scale(h);
        let k = [(d(size) * d(sc[0])) as f32, (d(sc[1]) * d(size)) as f32, (d(size) * d(sc[2])) as f32];
        let mut o = *m;
        for r in 0..3 {
            for c in 0..3 {
                o[r * 4 + c] = (d(o[r * 4 + c]) * d(k[r])) as f32;
            }
        }
        api.set_org(h, Some(o));
        self.set_mat(out, &o);
    }

    /// 0x7e4 rcefObjResetMode: the object's mode bits 4..11 cleared.
    pub fn reset_mode(&mut self, t: u32) {
        let m = self.u32(t + task::MODE);
        self.set_u32(t + task::MODE, m & 0xffff_f00f);
    }

    /// 0x7b4 MsStatusEffectCheck(slot): 1 for status word +0x606 bit 1, 2 for +0xdce, 4 for +0x606 bit 9, 8 for
    /// +0x613, 0x10 for +0x614, 0x20 for +0x616 bit 10.
    pub fn status_effect_check(&self, slot: u32) -> u32 {
        let Some(api) = self.h.api.as_deref() else { return 0 };
        let b = |at: usize| api.record_u8(slot as u8, at);
        let w = |at: usize| u16::from(b(at)) | u16::from(b(at + 1)) << 8;
        let mut v = u32::from(w(0x606) & 2 != 0);
        if b(0xdce) != 0 {
            v |= 2;
        }
        if w(0x606) & 0x200 != 0 {
            v |= 4;
        }
        if b(0x613) != 0 {
            v |= 8;
        }
        if b(0x614) != 0 {
            v |= 0x10;
        }
        if w(0x616) & 0x400 != 0 {
            v |= 0x20;
        }
        v
    }

    /// 0x7f0 (92eb70): the slot's weapon shown or hidden (MsGetWeaponHandle, Ch_SetHideEffect).
    pub fn weapon_shown(&mut self, slot: u32, on: u32) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.weapon_hide_effect(slot as u8, on == 0);
        }
    }

    /// 0x7d4 / 0x7cc / 0x7d8: the body's own palette made (Ch_ClutCreate), its colours scaled and offset
    /// (92dd30), let go (Ch_ClutDispose): the renderer's palettes.
    pub fn palette(&mut self, what: &str) {
        if !self.rc.palette_gap {
            self.rc.palette_gap = true;
            log::error!(
                "GAP: effect {}: rcef's body palette effects ({what}) are the renderer's",
                self.e.magic
            );
        }
    }

    /// 0x824 (92e7a0): the target list reversed in place.
    pub fn reverse_targets(&mut self) {
        let n = self.main(main::TARGET_COUNT) as i32;
        for i in 0..(n / 2).max(0) as u32 {
            let j = n as u32 - 1 - i;
            let (a, b) = (self.target(i), self.target(j));
            self.set_u32(MAIN + main::TARGETS + 4 * i, b);
            self.set_u32(MAIN + main::TARGETS + 4 * j, a);
        }
    }

    /// 0x7c4 (92d810): an angle brought into 0..2π (as 0x774's).
    pub fn wrap_turn(&self, f: f32) -> f32 {
        let turn = 6.283_185_482_025_146_5f64;
        if f < 0.0 {
            (turn - (-d(f)) % turn) as f32
        } else if turn < d(f) {
            (d(f) % turn) as f32
        } else {
            f
        }
    }

    /// 0x7b0 (795840): the slot's record +0x63d (0 for a slot not in the battle).
    pub fn record_63d(&self, slot: u32) -> u8 {
        self.h.api.as_deref().map_or(0, |a| a.record_u8(slot as u8, 0x63d))
    }

    /// 0x728 (925590 → 92f470): the object's sprite animation from the file's entry `n` (OEF2 kind 4): alive,
    /// following the object's world matrix and colour.
    pub fn anime(&mut self, t: u32, n: u32) {
        let data = relocate::oef2_entry(&self.e.space, self.main(main::FILE), 4, n);
        let a = t + task::ANIME;
        self.set_u32(a + 4, data);
        self.set_u32(a + 0x48, t + task::WORLD);
        self.set_u32(a + 0x4c, t + task::COLOUR);
        self.set_u32(a, 1);
        self.set_u32(a + 0x20, a + 0x50);
    }

    /// 0x7a8 (925690 → 92f6b0): the object's model from the file's entry `n` (OEF2 kind 4): alive, following
    /// the object's world matrix and colour (drawn after every run: `model_draw`).
    pub fn model(&mut self, t: u32, n: u32) {
        let data = relocate::oef2_entry(&self.e.space, self.main(main::FILE), 4, n);
        let m = t + task::MODEL;
        self.set_u32(m + 4, data);
        self.set_u32(m + 0x84, t + task::COLOUR);
        self.set_u32(m, 1);
        self.set_u32(m + 0x80, t + task::WORLD);
        self.set_u32(m + 0x10, 0x1c);
        self.e.space.set_u8(m + 0x18, 0x44);
        self.set_u32(m + 0x30, m + 0x88);
        self.set_u32(m + 0x3c, t + task::WORLD);
    }

    /// rcefParProc (92f010): an object's particle part, while alive (+0x280 bit 0): the group's lists to the
    /// pool's environment; the part started once (bit 1); its matrix the object's world matrix (+0x90), the
    /// part scale the programs read (DAT 230fd50: the factors +0x9c.. × the object's part scale), its colour
    /// the object's colour × 4096 (a negative one 0), its scale (+0x70..) the matrix rows' lengths; then the
    /// frame's matrices and a step. A finished part is freed and the block cleared; so is a running one the
    /// magic keeps once past its time.
    fn par_step(&mut self, t: u32) {
        let p = t + task::PAR;
        let flags = self.u32(p);
        if flags & 1 == 0 {
            return;
        }
        let group = self.u32(p + 4);
        self.e.env.lists = [self.u32(group + 0x14), self.u32(group + 0x18), self.u32(group + 0x1c)];
        let i = match self.rc.parts.iter().position(|o| o.object == t) {
            Some(i) => i,
            None => {
                self.rc.parts.push(ObjectPart { object: t, part: Part::default() });
                self.rc.parts.len() - 1
            }
        };
        let mut part = std::mem::take(&mut self.rc.parts[i].part);
        if flags & 2 == 0 {
            let records = self.u32(group + 0x10);
            let record = self.u32(records + 4 * self.u32(p + 8));
            self.e.run_part(self.h, false, &mut part, |r, part| {
                *part = Part::start(r, 0x1000, record);
            });
            // _pppStartPart: the colour 0x1000 each, the draw word 0.
            for k in 0..4 {
                self.e.space.set_u16(p + 0x80 + 2 * k, 0x1000);
            }
            self.set_u32(p + 0x88, 0);
            self.set_u32(p, flags | 2);
        }
        // pppSetMatrix (717410) gives way to the object's matrix, which every object sets (0x6e0).
        let matrix = self.u32(p + 0x90);
        let frame = if matrix != 0 {
            self.mat(matrix)
        } else {
            log::error!("GAP: effect {}: an rcef part without a matrix (pppSetMatrix 717410)", self.e.magic);
            IDENTITY
        };
        let scale = self.u32(p + 0x94);
        if scale != 0 {
            let s = self.vec(scale);
            self.rc.part_scale =
                [self.f32(p + 0x9c) * s[0], s[1] * self.f32(p + 0xa0), s[2] * self.f32(p + 0xa4)];
        }
        let colour = self.u32(p + 0x98);
        if colour != 0 {
            for k in 0..4 {
                let c = self.f32(colour + 4 * k);
                let v = if c >= 0.0 { round_int(c * 4096.0) as u16 } else { 0 };
                self.e.space.set_u16(p + 0x80 + 2 * k, v);
            }
        }
        for (k, at) in [0x70u32, 0x74, 0x78].into_iter().enumerate() {
            let len = length3(row(&frame, k));
            self.set_f32(p + at, len);
        }
        // The part's placement (+0x40 ..) and colour and word (+0x70, +0x78) are the block's.
        for k in 0..12 {
            part.place[k] = self.f32(p + 0x50 + 4 * k as u32);
        }
        for k in 0..4 {
            part.colour[k] = self.e.space.u16(p + 0x80 + 2 * k as u32);
        }
        part.word = self.u32(p + 0x88);
        self.e.frame = frame;
        self.e.camera = mul(&self.e.world, &self.e.frame);
        self.e.view = self.e.camera;
        let done = self.e.run_part(self.h, true, &mut part, |r, part| part.update(r, 0x30));
        self.set_u32(p + 0x18, part.time as u32);
        if !done {
            // The magic's kept parts: (d0) past 0x7fff, (d8) 0x26000, (dc) 0x6fff, (e0) 0x32000, (e4) 0x9fff,
            // (e8) from 0x50000.
            let limits = [0x7fff, 0x2_6000, 0x6fff, 0x3_2000, 0x9fff, 0x4_ffff];
            match (0..6).find(|&k| self.rc.kept[k] == p && part.time > limits[k]) {
                Some(k) => self.rc.kept[k] = 0,
                None => {
                    self.rc.parts[i].part = part;
                    return;
                }
            }
        }
        self.e.run_part(self.h, false, &mut part, |r, part| part.free(r));
        self.rc.parts.remove(i);
        self.set_u32(p, 0);
    }

    /// 92f400 (after rcefAnimeProc's draw): the sprite animation's frame time (+0x40) on by its speed (+0x44);
    /// past the frame's length the next frame, past the last one either back to the first (the frame's +0x14
    /// bit 7) or the animation ends on its last frame.
    fn anime_step(&mut self, t: u32) {
        self.anime_draw(t);
        let a = t + task::ANIME;
        let m = &mut self.e.space;
        let data = m.u32(a + 4);
        let frame = m.u16(a + 0x42) as i16;
        let rec = data.wrapping_add((i32::from(frame) * 8) as u32);
        let time = (m.u16(a + 0x40) as i16).wrapping_add(m.u16(a + 0x44) as i16);
        m.set_u16(a + 0x40, time as u16);
        let len = m.u16(rec + 0x12) as i16;
        if len <= time {
            m.set_u16(a + 0x40, time.wrapping_sub(len) as u16);
            let next = frame.wrapping_add(1);
            m.set_u16(a + 0x42, next as u16);
            if (m.u16(data + 6) as i16) <= next {
                if m.u8(rec + 0x14) & 0x80 != 0 {
                    m.set_u32(a + 0x40, 0);
                    return;
                }
                let f = m.u32(a);
                m.set_u32(a, f & !1);
                m.set_u16(a + 0x40, 0);
                m.set_u16(a + 0x42, frame as u16);
            }
        }
    }

    // The engine calls the files make (by slot).

    /// 0x6c0 (92df90): MsEffectEndMotion(attacker, 0).
    pub fn end_motion(&mut self) {
        let a = self.attacker() as u8;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.end_motion(a, 0);
        }
    }

    /// 0x830 (92e780) / 0x354: MsEffectEndMotion(slot, 0).
    pub fn end_motion_of(&mut self, slot: u32) {
        if let Some(api) = self.h.api.as_deref_mut() {
            api.end_motion(slot as u8, 0);
        }
    }

    /// 0x6c4 (92dfb0): MsEffectReady(id, n ≠ 0).
    pub fn ready(&mut self, n: i32) {
        let id = self.main(main::ID);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.effect_ready(id, i32::from(n != 0));
        }
    }

    /// 0x6fc (92eb10): MsEffectSetMotion(slot, motion).
    pub fn set_motion(&mut self, slot: u32, motion: u32) -> i32 {
        self.h.api.as_deref_mut().map_or(0, |a| a.effect_motion(slot as u8, motion))
    }

    /// 0x6f8 (92e9a0): 78d980(id, target, flags): the hits of the attacker's command on `target` land.
    pub fn hits(&mut self, target: u32, flags: u32) {
        let id = self.main(main::ID);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_damage_all(id as u8, target as i32, flags);
        }
    }

    /// 0x6f0 (92e680): sound `n` of the file on (op_oef2_se_3d_on(record, 0x40, 0x100)).
    pub fn sound(&mut self, n: u32) {
        let record = relocate::oef2_get(&self.e.space, self.main(main::FILE), 6, n);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.sound_on(super::sdk::EffectSound::of(&self.e.space, record), 0x40, 0x100);
        }
    }

    /// 0x6f4 (92e6b0): the same once no sound bank loads.
    pub fn sound_when_loaded(&mut self, n: u32) {
        if self.h.api.as_deref().is_some_and(|a| a.sounds_loading()) {
            return;
        }
        self.sound(n);
    }

    /// 0x700 rcefStreamCue(n, m): stream `n` of the file cued (op_oef2_stream_cue).
    pub fn stream_cue(&mut self, n: u32, m: u32) {
        let record = relocate::oef2_get(&self.e.space, self.main(main::FILE), 6, n);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.sound_stream(super::sdk::EffectSound::of(&self.e.space, record), m as i32);
        }
    }

    /// 0x6e0 (9256d0 → 92eee0): the object's particle part from group `group`, record `kind` (+0x280: alive,
    /// the group, the kind, +0xc the record's place, the part scale's factors 1, the object's world matrix,
    /// scale and colour); kept by the magic for kinds 1 and 2 of some magics.
    pub fn par(&mut self, t: u32, group: u32, kind: u32) {
        let g = self.u32(self.main(main::PARTS) + 4 * group);
        let p = t + task::PAR;
        let magic = self.h.api.as_deref().map_or(-1, |a| a.magic_id());
        let slot = match (kind, magic) {
            (2, 0x20e) => Some(0),
            (2, 0x180) => Some(1),
            (2, 0x168) => Some(3),
            (2, 0x217) => Some(5),
            (1, 0xbf) => Some(2),
            (1, 0x216) => Some(4),
            _ => None,
        };
        if let Some(k) = slot {
            self.rc.kept[k] = p;
        }
        self.set_u32(p + 0xc, kind.wrapping_mul(0x50).wrapping_add(0x20).wrapping_add(g));
        self.set_u32(p + 8, kind);
        self.set_u32(p, 1);
        self.set_u32(p + 4, g);
        self.set_f32(p + 0x78, 1.0);
        self.set_f32(p + 0x74, 1.0);
        self.set_f32(p + 0x70, 1.0);
        self.set_u32(p + 0x90, t + task::WORLD);
        self.set_u32(p + 0x94, t + task::PART_SCALE);
        self.set_u32(p + 0x98, t + task::COLOUR);
        self.rc.parts.retain(|o| o.object != t);
    }

    /// 0x6e4 rcefObjAttachChr(t, chr, element): the object hangs on the character's element (mode 2).
    pub fn attach(&mut self, t: u32, chr: u32, element: u32) {
        let m = self.u32(t + task::MODE);
        self.set_u32(t + task::MODE, (m & !4) | 2);
        self.set_u32(t + task::CHR, chr);
        self.set_u32(t + task::ELEMENT, element);
    }

    /// 0x6e8 (92f9a0): the same on the element of option point `point` (835660).
    pub fn attach_point(&mut self, t: u32, chr: u32, point: u32) {
        let element = self.point_element(chr, point);
        self.attach(t, chr, element);
    }

    /// 0x6ec (930200): the object's mode bits 4..11 cleared (rcefObjResetMode), then `bits` set.
    pub fn mode(&mut self, t: u32, bits: u32) {
        let m = self.u32(t + task::MODE) & 0xffff_f00f;
        self.set_u32(t + task::MODE, m | bits);
    }

    /// 0x764 (92e9c0): the screen colour ramp from (0, 0, 0, 1) to the bytes' colour over `frames`.
    pub fn ramp_to(&mut self, rgba: [u8; 4], frames: u32) {
        self.set_u32(MAIN + main::RAMP_ON, 1);
        self.set_vec(MAIN + main::RAMP_FROM, [0.0, 0.0, 0.0, 1.0]);
        self.set_vec(MAIN + main::RAMP_TO, rgba.map(f32::from));
        self.ramp_frames(frames);
        self.set_u32(MAIN + main::RAMP_HELD, 0);
    }

    /// 0x794 (92ea40): the ramp between two colours.
    pub fn ramp(&mut self, from: [u8; 4], to: [u8; 4], frames: u32) {
        self.set_u32(MAIN + main::RAMP_ON, 1);
        self.set_vec(MAIN + main::RAMP_FROM, from.map(f32::from));
        self.set_vec(MAIN + main::RAMP_TO, to.map(f32::from));
        self.ramp_frames(frames);
    }

    fn ramp_frames(&mut self, frames: u32) {
        self.set_u32(MAIN + main::RAMP_FRAMES, frames);
        self.set_u32(MAIN + main::RAMP_COUNT, 0);
        self.set_u32(MAIN + main::RAMP_RUNNING, 1);
    }

    /// 0x760 (92e770 → 925530): the ramp back (its two colours swapped), from its start.
    pub fn ramp_back(&mut self) {
        let (from, to) = (self.vec(MAIN + main::RAMP_FROM), self.vec(MAIN + main::RAMP_TO));
        self.set_vec(MAIN + main::RAMP_TO, from);
        self.set_vec(MAIN + main::RAMP_FROM, to);
        self.set_u32(MAIN + main::RAMP_COUNT, 0);
        self.set_u32(MAIN + main::RAMP_RUNNING, 1);
    }

    /// 0x83c (925710): the ramp held (its frames not drawn by the run); a hold sets the ramp's state 3.
    pub fn ramp_hold(&mut self, v: u32) {
        self.set_u32(MAIN + main::RAMP_HELD, v);
        if v != 0 {
            self.set_u32(MAIN + main::RAMP_ON, 3);
        }
    }

    /// 0x7ac (92eba0): the screen shake (mode, phase step, frames, base, range).
    pub fn shake(&mut self, mode: u32, step: f32, frames: u32, base: u32, range: u32) {
        self.set_u32(MAIN + main::SHAKE_MODE, mode);
        self.set_f32(MAIN + main::SHAKE_STEP, step);
        self.set_u32(MAIN + main::SHAKE_FRAMES, frames);
        self.set_u32(MAIN + main::SHAKE_BASE, base);
        self.set_u32(MAIN + main::SHAKE_COUNT, 0);
        self.set_u32(MAIN + main::SHAKE_RANGE, range);
        self.set_u32(MAIN + main::SHAKE_ON, 1);
    }

    /// 0x778 (92d880): the motion blur ramp (mode, level, frames).
    pub fn blur(&mut self, mode: u32, level: u32, frames: u32) {
        self.set_u32(MAIN + main::BLUR_MODE, mode);
        self.set_u32(MAIN + main::BLUR_LEVEL, level);
        self.set_u32(MAIN + main::BLUR_FRAMES, frames);
        self.set_u32(MAIN + main::BLUR_COUNT, 0);
        self.set_u32(MAIN + main::BLUR_ON, 1);
    }

    // The main entries.

    /// rcefMainInit (925210) with the file's arguments, then the first task (slot 0x6c8).
    fn start(&mut self, id: u32) {
        let l = self.rc.layout.f;
        self.e.env = super::Env::new(&mut self.e.space, 0, [0; 3], l.heap, l.heap_size);
        self.load_main();
        self.set_u32(MAIN + main::ID, id);
        self.set_u32(MAIN + main::FILE, l.file);
        self.set_u32(MAIN + main::DRAW_WORD, l.draw_word);
        self.set_u32(MAIN + main::PART_COUNT, l.parts);
        let parts = self.e.env.alloc(&mut self.e.space, l.parts * 4);
        self.set_u32(MAIN + main::PARTS, parts);
        self.list_init(MAIN + main::TASKS);
        if let Some(api) = self.h.api.as_deref_mut() {
            // MsBattleGetStatus: 788de0(id) is the id's low byte; MsGetTargetSortList(id, &n, 0).
            let attacker = id as u8;
            let list = api.target_sort_list(attacker, 0);
            self.set_u32(MAIN + main::ATTACKER, u32::from(attacker));
            self.set_u32(MAIN + main::TARGET_COUNT, list.len() as u32);
            for (i, &s) in list.iter().enumerate() {
                self.set_u32(MAIN + main::TARGETS + 4 * i as u32, (s as i8) as i32 as u32);
            }
        }
        self.e.space.set_u8(MAIN + main::BLEND, 0x44);
        self.set_u32(MAIN + main::FRAMES, 0);
        relocate::oef2_set(&mut self.e.space, l.file);
        for i in 0..l.parts {
            let group = relocate::oef2_particle(&mut self.e.space, l.file, i);
            self.set_u32(parts + 4 * i, group);
            self.e.env.lists = [self.u32(group + 0x14), self.u32(group + 0x18), self.u32(group + 0x1c)];
            let table = self.u32(l.tables + 4 * i);
            if table != l.table || l.more_tables {
                log::error!(
                    "GAP: effect {}: rcef group {i} is bound to its own program table {table:#x}",
                    self.e.magic
                );
            }
            relocate::bind(&mut self.e.space, group, table);
        }
        log::trace!("effect: rcef: the file's textures (op_oef2_tex_clut_cue_check) are the renderer's");
        if let Some(api) = self.h.api.as_deref_mut() {
            // (opu_texture_load: the file's sounds cued, in bank set 0x800.)
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.e.space, l.file, 0, 1000), 0x800);
        }
        let _ = self.create(l.first);
    }

    /// The main context as the engine keeps it between effects (a global: zero before its first use).
    fn load_main(&mut self) {
        let Some(api) = self.h.api.as_deref_mut() else { return };
        let kept = api.rcef_main().clone();
        for i in 0..MAIN_SIZE {
            self.e.space.set_u8(MAIN + i, kept.get(i as usize).copied().unwrap_or(0));
        }
    }

    fn store_main(&mut self) {
        let bytes: Vec<u8> = (0..MAIN_SIZE).map(|i| self.e.space.u8(MAIN + i)).collect();
        if let Some(api) = self.h.api.as_deref_mut() {
            *api.rcef_main() = bytes;
        }
    }

    /// rcefMainProcRunAfter (925440): the camera matrices (and its turn inverted for the facing objects), the
    /// tasks; the effect done once none is left; the colour ramp unless held, the shake, the blur, the frame
    /// count.
    fn run_after(&mut self) {
        self.e.world = self.h.view;
        let mut f = self.h.view;
        f[12] = 0.0;
        f[13] = 0.0;
        f[14] = 0.0;
        self.rc.facing = super::driver::rigid_inverse(&f);
        self.run_list();
        let head = MAIN + main::TASKS;
        if self.u32(head + task::NEXT) == head + task::MARKER {
            let id = self.main(main::ID);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.effect_done(id);
            }
        }
        if self.main(main::RAMP_HELD) == 0 {
            self.colour_ramp();
        }
        self.shake_step();
        self.blur_step();
        let n = self.main(main::FRAMES).wrapping_add(1);
        self.set_u32(MAIN + main::FRAMES, n);
        self.store_main();
    }

    /// 924c70: the ramp's colour now (its start, its end, or between by count / frames) as a screen fade
    /// (each channel / 255; the alpha / 128, none when its rounded low byte is 0); the count on while it runs.
    fn colour_ramp(&mut self) {
        let count = self.main(main::RAMP_COUNT) as i32;
        let frames = self.main(main::RAMP_FRAMES) as i32;
        let from = self.vec(MAIN + main::RAMP_FROM);
        let to = self.vec(MAIN + main::RAMP_TO);
        let c = if count == 0 {
            from
        } else if count == frames {
            to
        } else {
            let k = (d(count as f32) / d(frames as f32)) as f32;
            std::array::from_fn(|i| (to[i] - from[i]) * k + from[i])
        };
        let a = if (round_int(c[3]) as u8) == 0 { 0.0 } else { c[3] * 0.007_812_5 };
        let rgba = [(d(c[0]) / 255.0) as f32, (d(c[1]) / 255.0) as f32, (d(c[2]) / 255.0) as f32, a];
        if let Some(m) = self.h.et.as_deref_mut() {
            m.screen_fade(rgba, 0);
        }
        if self.main(main::RAMP_RUNNING) != 0 {
            let n = count + 1;
            self.set_u32(MAIN + main::RAMP_COUNT, n as u32);
            if frames < n {
                self.set_u32(MAIN + main::RAMP_COUNT, frames as u32);
                self.set_u32(MAIN + main::RAMP_RUNNING, 0);
            }
        }
    }

    /// 924df0: the shake: the cosine of the phase (from the engine's table), faded over the frames for modes
    /// from 3, times base + rand % range, across (odd modes) or up; the phase on by its step; past the
    /// frames the offsets back to 0 and the shake off.
    fn shake_step(&mut self) {
        let mode = self.main(main::SHAKE_MODE);
        if self.main(main::SHAKE_ON) == 0 || mode == 0 {
            return;
        }
        let phase = self.f32(MAIN + main::SHAKE_PHASE);
        let i = (d(phase) * -65536.0 / 6.283_185_482_025_146_5) as i64 as i32;
        let mut s = crate::traced_tables::sine()[((0x4000 - i) >> 4 & 0xfff) as usize];
        let frames = self.main(main::SHAKE_FRAMES) as i32;
        if mode >= 3 && frames > 0 {
            let left = (frames - self.main(main::SHAKE_COUNT) as i32) as f32;
            s = (d(left) / d(frames as f32) * d(s)) as f32;
        }
        let range = self.main(main::SHAKE_RANGE) as i32;
        let r = self.rand();
        if range == 0 {
            log::error!(
                "effect {}: rcef's shake with a range of 0 (the original divides by it)",
                self.e.magic
            );
            return;
        }
        let v = r.wrapping_rem(range).wrapping_add(self.main(main::SHAKE_BASE) as i32) as f32;
        let (x, y) = if mode & 1 != 0 { (v * s, 0.0) } else { (0.0, v * s) };
        let n = self.main(main::SHAKE_COUNT).wrapping_add(1);
        self.set_u32(MAIN + main::SHAKE_COUNT, n);
        let p = self.f32(MAIN + main::SHAKE_STEP) + phase;
        self.set_f32(MAIN + main::SHAKE_PHASE, p);
        let Some(api) = self.h.api.as_deref_mut() else { return };
        if n as i32 <= frames {
            api.screen_offset(x.to_bits(), y.to_bits());
        } else {
            api.screen_offset(0, 0);
            self.set_u32(MAIN + main::SHAKE_ON, 0);
        }
    }

    /// 924bf0: the motion blur: its level (faded over the frames for mode 2) until the frames are past, then 0
    /// and off.
    fn blur_step(&mut self) {
        let mode = self.main(main::BLUR_MODE);
        if self.main(main::BLUR_ON) == 0 || mode == 0 {
            return;
        }
        let mut level = self.main(main::BLUR_LEVEL) as i32;
        let frames = self.main(main::BLUR_FRAMES) as i32;
        let count = self.main(main::BLUR_COUNT) as i32;
        if mode == 2 && frames > 0 {
            level = (frames - count).wrapping_mul(level) / frames;
        }
        let n = count + 1;
        self.set_u32(MAIN + main::BLUR_COUNT, n as u32);
        let Some(api) = self.h.api.as_deref_mut() else { return };
        if n <= frames {
            api.blur(level);
        } else {
            api.blur(0);
            self.set_u32(MAIN + main::BLUR_ON, 0);
        }
    }

    /// 9251c0 (slot 0x6cc, the stop): the groups' array back to the pool, every task freed from the last.
    fn stop(&mut self) {
        let parts = self.main(main::PARTS);
        if parts != 0 {
            self.e.env.free(&mut self.e.space, parts);
            self.set_u32(MAIN + main::PARTS, 0);
        }
        let head = MAIN + main::TASKS;
        let tail = head + task::MARKER;
        loop {
            let last = self.u32(tail + task::PREV);
            if last == head || last == 0 {
                break;
            }
            self.free_task(last);
        }
        self.store_main();
    }
}

impl Effect {
    /// The rcef space: the main context's region.
    pub(super) fn rcef_regions(space: &mut super::Space) {
        space.regions.push(super::Region { base: MAIN, bytes: vec![0; MAIN_SIZE as usize] });
    }

    pub(super) fn rcef_start(&mut self, rc: &mut Rcef, h: &mut Host, id: u32) {
        Ctx { e: self, rc, h }.start(id);
    }

    pub(super) fn rcef_draw(&mut self, rc: &mut Rcef, h: &mut Host) {
        self.render.clear();
        Ctx { e: self, rc, h }.run_after();
    }

    pub(super) fn rcef_stop(&mut self, rc: &mut Rcef, h: &mut Host) {
        Ctx { e: self, rc, h }.stop();
    }
}
