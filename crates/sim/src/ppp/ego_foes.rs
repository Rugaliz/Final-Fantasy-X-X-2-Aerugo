//! Foes' commands on the Ego toolkit ([`super::ego`]) whose job is one file's own. 0272 Leaping Swing and Shinryudan: the
//! attacker goes to its target in a leap, the map under it is taken into a texture and breaks as it comes down.
//!
//! 0330 the great foes' Fire: four bursts about each target. 0207 Electrocute: lightning between the attacker's hands and out of
//! them. 0202 Tail: the attacker's tail goes round and bursts at each target it reaches.
//!
//! 0179 Seed Burst: seven seeds spat at the target one after another and an eighth that lands the hits.
//!
//! Decompiles: work/decomp/magic0179, 0202, 0207, 0272, 0330.

use super::ego::{Class, Ctx, W, mat, sub4};
use super::ego_events::colours_to;
use super::ego_files::{angle_0178, chr_angles_scale, random_unit};
use super::quake::rigid_inverse;
use super::rcef::vu0_normalize;
use super::vfx::WorldToTexture;
use crate::chr::elements::{IDENTITY, apply4, rot_y, rot_z};

/// A task's state, and the frames since it began or the job counted anew.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;
const OVER: u32 = 10000;
/// The draw situation of the characters an EgoChrDraw draws.
const APART: u8 = 0xff;
/// A part's flags, and the bit it has once it is over.
const PART_FLAGS: u32 = 0xe8;
const PART_OVER: u32 = 4;

/// 0272's objects.
mod m0272 {
    pub const TASK: u32 = 0x1033_37a0;
    pub const JOB: u32 = 0x1000_6960;
    pub const CHARACTERS: u32 = 0x1033_3220;
    pub const DRAW: u32 = 0x1033_31e0;
    pub const PLACE: u32 = 0x1033_3dc0;
    pub const ANGLES: u32 = 0x1033_4160;
    pub const SOUND: u32 = 0x1033_3e40;
    /// The leap's part: place, scale, matrix, part.
    pub const LEAP: [u32; 4] = [0x1033_3178, 0x1033_314c, 0x1033_3fcc, 0x100b_2ed0];
    /// The landing's: scale, matrix, part.
    pub const LANDING: [u32; 3] = [0x1033_3120, 0x1033_3e80, 0x100b_2dd0];
    /// What is seen of the map (after the task's own values): its place and matrix.
    pub const GROUND: u32 = 0x34;
    pub const GROUND_PLACE: u32 = 0x48;
    pub const GROUND_MAT: u32 = 0xcc;
}

/// The targets' node: its characters (a body's slot and handle among their values) and how many.
const TARGET: u32 = 0x1c;
const TARGET_SIZE: u32 = 0x98;
const TARGET_COUNT: u32 = 0x4dc;
const SLOT: u32 = 0x50;
const HANDLE: u32 = 0x54;
const SECONDS: f32 = 0.033_333_335;

/// 0330's: a task of its own for each target.
mod m0330 {
    pub const TASK: u32 = 0x102f_bb80;
    pub const JOB: u32 = 0x1000_6a40;
    pub const TARGETS: u32 = 0x102f_bcc0;
    pub const SOUNDS: u32 = 0x102f_e4a0;
    pub const BURSTS: u32 = 0x1004_fd90;
    pub const BURSTS_SIZE: u32 = 0xaf0;
    pub const BURSTS_JOB: u32 = 0x1000_6550;
    /// Its parts, their places, scales and matrices, the point they are about; its time, how many went, its target.
    pub const PARTS: u32 = 0x20;
    pub const PLACES: u32 = 0x420;
    pub const SCALES: u32 = 0x4d0;
    pub const POINT: u32 = 0x580;
    pub const MATRICES: u32 = 0x5ac;
    pub const TIME: u32 = 0xadc;
    pub const WENT: u32 = 0xae0;
    pub const TARGET: u32 = 0xae4;
    /// When each goes off (seconds), and the one that lands the hits.
    pub const TIMES: u32 = 0x1000_a5b4;
    pub const HITS: u32 = 2;
    /// What the job counts: the targets begun, the frames twice over.
    pub const BEGUN: u32 = 0x24;
    pub const BETWEEN: u32 = 0x28;
}

/// 0207's.
mod m0207 {
    pub const TASK: u32 = 0x102e_bf80;
    pub const JOB: u32 = 0x1000_6b00;
    pub const TARGETS: u32 = 0x102e_c0c0;
    pub const CHARACTER: u32 = 0x102e_c5c0;
    pub const COLOURS: u32 = 0x102e_c660;
    pub const PLACE: u32 = 0x102e_c8a0;
    pub const SOUNDS: [u32; 2] = [0x102e_c920, 0x102e_c958];
    /// The hands' angles and scale; each hand's place, matrix and element, its part, the matrix kept as it was, that one's part.
    pub const HAND_ANGLES: u32 = 0x102e_be40;
    pub const HAND_SCALE: u32 = 0x102e_bd2c;
    pub const HANDS: [[u32; 6]; 2] = [
        [0x102e_bd58, 0x102e_cde0, 0x16, 0x1006_b5b0, 0x102e_d0a0, 0x1006_b7b0],
        [0x102e_bd84, 0x102e_cf34, 0x36, 0x1006_b6b0, 0x102e_d1ec, 0x1006_b8b0],
    ];
    /// What goes on from the hands: scale; angles, place, matrix, part.
    pub const ON_SCALE: u32 = 0x102e_be08;
    pub const ON: [[u32; 4]; 2] = [
        [0x102e_be6c, 0x102e_bdb0, 0x102e_caec, 0x1006_b9b0],
        [0x102e_be98, 0x102e_bddc, 0x102e_cc38, 0x1006_bab0],
    ];
    /// The blast: angles; scale, matrix, part.
    pub const ANGLES: u32 = 0x102e_d340;
    pub const BLAST: [u32; 3] = [0x102e_bd00, 0x102e_c9a0, 0x1006_b4b0];
}

/// 0202's.
mod m0202 {
    pub const TASK: u32 = 0x102f_a380;
    pub const JOB: u32 = 0x1000_6f70;
    pub const TARGETS: u32 = 0x102f_a4c0;
    pub const CHARACTER: u32 = 0x102f_a9c0;
    pub const SOUND: u32 = 0x102f_ac00;
    /// The attacker's place on its ground, its angles and matrix.
    pub const PLACE: u32 = 0x102f_a060;
    pub const ANGLES: u32 = 0x102f_a22c;
    pub const MATRIX: u32 = 0x102f_ad8c;
    /// The sweep's part: place, scale, matrix, part.
    pub const SWEEP: [u32; 4] = [0x102f_a08c, 0x102f_a0b8, 0x102f_aed8, 0x1007_9b10];
    /// Where the tail is: its angles and matrix.
    pub const TAIL_ANGLES: u32 = 0x102f_a200;
    pub const TAIL: u32 = 0x102f_ac40;
    /// The bursts': angles, places, scales (0x2c each), matrices, parts.
    pub const BURST: [u32; 5] = [0x102f_a258, 0x102f_a0e4, 0x102f_a168, 0x102f_b024, 0x1007_9c10];
    /// The targets not reached yet (a word each).
    pub const LEFT: u32 = 0x30;
}

/// 0179's.
mod m0179 {
    pub const TASK: u32 = 0x102d_8ea0;
    pub const JOB: u32 = 0x1000_7120;
    /// The job's own state and time (it has no data).
    pub const STATE: u32 = 0x102d_93d0;
    pub const TIME: u32 = 0x102d_9494;
    /// The attacker's place, angles, scale and matrix; the target's.
    pub const ATTACKER: [u32; 4] = [0x102d_8ec0, 0x102d_8e60, 0x102d_9420, 0x102d_8f40];
    pub const TARGET: [u32; 4] = [0x102d_90a0, 0x102d_94a0, 0x102d_9520, 0x102d_8d00];
    /// A seed's scale and angles, its burst's.
    pub const SEED_SCALE: u32 = 0x102d_9460;
    pub const SEED_ANGLES: u32 = 0x102d_9560;
    pub const BURST_SCALE: u32 = 0x102d_9620;
    pub const BURST_ANGLES: u32 = 0x102d_95e0;
    pub const SOUND: u32 = 0x102d_93e0;
    /// The spitting's task: its time, the next one's, how many went; its parts, the mouth, its scale and matrix, what they
    /// are spat at, the seeds.
    pub const SPITS: u32 = 0x1005_5df0;
    pub const SPITS_JOB: u32 = 0x1000_6cc0;
    pub const AGE: u32 = 0x18;
    pub const NEXT: u32 = 0x1c;
    pub const WENT: u32 = 0x20;
    pub const PARTS: u32 = 0x30;
    pub const MOUTH: u32 = 0x830;
    pub const MOUTH_SCALE: u32 = 0x85c;
    pub const MOUTH_MAT: u32 = 0x888;
    pub const AIM: u32 = 0x9d4;
    pub const SEEDS: u32 = 0x9f0;
    pub const SEED_SIZE: u32 = 0x480;
    pub const SEED_COUNT: u32 = 8;
    /// A seed's task: whether it has burst, whether it is the last, its place, matrix, throw, aim; its burst's part, place and
    /// matrix.
    pub const SEED_JOB: u32 = 0x1000_69c0;
    pub const BURST: u32 = 0x1c;
    pub const LAST: u32 = 0x1e;
    pub const SEED_PLACE: u32 = 0x48;
    pub const SEED_MAT: u32 = 0x74;
    pub const SEED_THROW: u32 = 0x1c0;
    pub const SEED_AIM: u32 = 0x1f0;
    pub const BURST_PART: u32 = 0x200;
    pub const BURST_PLACE: u32 = 0x300;
    pub const BURST_MAT: u32 = 0x32c;
}

/// The task and the job of a file whose start adds them in a shape the layouts' scan does not know.
pub fn task_of(magic: u32) -> Option<(u32, u32)> {
    match magic {
        179 => Some((m0179::TASK, m0179::JOB)),
        202 => Some((m0202::TASK, m0202::JOB)),
        207 => Some((m0207::TASK, m0207::JOB)),
        272 => Some((m0272::TASK, m0272::JOB)),
        330 => Some((m0330::TASK, m0330::JOB)),
        _ => None,
    }
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (179, m0179::JOB) => job_0179(c, task),
        (179, m0179::SPITS_JOB) => job_spits_0179(c, task, d),
        (179, m0179::SEED_JOB) => job_seed_0179(c, task, d),
        (202, m0202::JOB) => job_0202(c, task, d),
        (207, m0207::JOB) => job_0207(c, task, d),
        (272, m0272::JOB) => job_0272(c, task, d),
        (330, m0330::JOB) => job_0330(c, task, d),
        (330, m0330::BURSTS_JOB) => job_bursts_0330(c, task, d),
        _ => return false,
    }
    true
}

/// EgoChrDraw's run (10002c40 in 0272): its characters drawn at this point of the effects; at its end they are let go.
pub fn characters_draw(c: &mut Ctx, w: &mut W) {
    let n = w.node;
    if !c.children_first(w) {
        return;
    }
    let situation = c.u8(n + 0x20);
    if let Some(m) = c.h.et.as_deref_mut() {
        m.characters_apart(true);
    }
    c.e.render.push(super::RenderCall::Situation(situation));
    if c.u8(n + 0x24) & 1 != 0 {
        let characters = c.u32(n + 0x1c);
        c.unlink(n);
        for k in 0..c.u32(characters + 0x4dc) {
            let chr = characters + 0x1c + 0x98 * k;
            c.unlink(chr);
            c.chr_end(chr);
        }
        c.unlink(characters);
    }
}

impl Ctx<'_, '_, '_> {
    /// An EgoChrs (100032c0 in 0272): a character for each of the battle's list `kind`.
    fn characters_init(&mut self, n: u32, parent: u32, kind: u32) {
        self.node_init(n, Class::Chrs, parent);
        self.set_u32(n + 0x4e0, kind);
        let list = self.h.api.as_deref().map(|a| a.battle_list(kind)).unwrap_or_default();
        // (The node has room for as many as a list ever holds.)
        self.set_u32(n + 0x4dc, list.len() as u32);
        for (k, slot) in list.into_iter().enumerate() {
            self.chr_init(n + 0x1c + 0x98 * k as u32, n, u32::from(slot), 0);
        }
    }

    /// 100023f0: a character and its weapons drawn apart from the scene.
    fn draw_apart(&mut self, chr: u32) {
        let (slot, handle) = (self.u32(chr + 0x50) as u8, self.u32(chr + 0x54));
        let Some(api) = self.h.api.as_deref_mut() else { return };
        api.set_draw_situation(handle, APART);
        for k in 0..2 {
            let weapon = api.weapon_handle(slot, k);
            if weapon != 0 {
                api.set_draw_situation(weapon, APART);
            }
        }
        api.keep_part_masks(handle, false);
        let flags = self.u16(chr + 0x90) | 0x800;
        self.set_u16(chr + 0x90, flags);
    }

    /// The attacker plays its motion `n`; that one's frames.
    fn attacker_motion(&mut self, n: u32) -> i32 {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        self.h.api.as_deref_mut().map_or(1, |a| a.effect_motion(attacker, n))
    }

    /// 0x66c: the attacker's motion is over.
    fn attacker_done(&self) -> bool {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        self.h.api.as_deref().is_none_or(|a| a.motion_check(attacker) != 0)
    }

    /// The attacker goes over to its first target in `frames`, `short` of it, or back (0xaf4).
    fn attacker_goes(&mut self, kind: u8, frames: i32, short: f32) {
        let f = self.eg.layout.file;
        let (attacker, target) = (self.u32(f.attacker) as u8, self.u8(f.targets));
        if let Some(api) = self.h.api.as_deref_mut() {
            api.timed_move(attacker, kind, target, 0.0, frames, 0, 0, short, 1.0, 0.0, 0.0);
        }
    }

    fn attacker_ends_motion(&mut self) {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.end_motion(attacker, 0);
        }
    }

    /// Every target's hits land (0x3bc with −5).
    fn all_hits_land(&mut self) {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
    }

    /// Part `part` of record `record` in matrix `matrix`.
    fn part_in(&mut self, part: u32, matrix: u32, record: u32) {
        let (f, group) = (self.eg.layout.file, self.eg.group);
        self.part_init(part, f.roots[1], matrix, group, f.env, record);
    }

    /// Sound `index` of the file's at `place`, in the parts' matrix; `starts` now, or once told.
    fn sound_init(&mut self, n: u32, place: u32, index: u32, starts: bool) {
        let f = self.eg.layout.file;
        self.se_init(n, f.roots[0], f.parts_mat, place, f.oef2, index);
        if starts {
            self.sound_starts(n);
        }
    }

    fn sound_starts(&mut self, n: u32) {
        let flags = self.u32(n + 0x2c) | 1;
        self.set_u32(n + 0x2c, flags);
        self.set_u32(n + 0x30, 0);
    }

    /// An EgoFixMat (10003aa0 in 0207): a matrix node's world as it is now.
    fn fixed_mat_init(&mut self, n: u32, of: u32) {
        let root = self.eg.layout.file.roots[0];
        self.node_init(n, Class::FixMat, root);
        for at in [mat::TURN, mat::WORLD, mat::WORLD_TURN] {
            let m = self.mat(of + at);
            self.set_mat(n + at, &m);
        }
        let scale = self.vec(of + mat::SCALE);
        self.set_vec(n + mat::SCALE, scale);
    }

    /// A body's place on its ground.
    fn on_ground(&self, handle: u32) -> [f32; 4] {
        self.h.api.as_deref().map_or([0.0; 4], |a| {
            let p = a.chr_position(handle);
            [p[0], a.chr_ground(handle), p[2], 1.0]
        })
    }

    /// Part record `record` in a matrix of `place`, `angles` and a scale of its own (`size` its w).
    fn foe_part(&mut self, [scale, matrix, part]: [u32; 3], place: u32, angles: u32, size: f32, record: u32) {
        let f = self.eg.layout.file;
        self.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
        self.std_mat_init(matrix, f.roots[0], f.parts_mat, place, angles, scale);
        self.set_u8(matrix + mat::ORDER, 1);
        self.part_in(part, matrix, record);
    }
}

/// 0272's job (10006960).
fn job_0272(c: &mut Ctx, task: u32, d: u32) {
    use m0272::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    // A state that says so goes on into the next in the same frame.
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                c.characters_init(CHARACTERS, root, 0x10);
                let characters = c.u32(CHARACTERS + 0x4dc);
                for k in 0..characters {
                    c.draw_apart(CHARACTERS + 0x1c + 0x98 * k);
                }
                c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
                c.set_u32(DRAW + 0x1c, CHARACTERS);
                c.set_u32(DRAW + 0x20, u32::from(APART));
                c.set_u32(DRAW + 0x24, 0);
                let target = u32::from(c.u8(f.targets));
                let of = (0..characters).map(|k| CHARACTERS + 0x1c + 0x98 * k);
                let Some(chr) = of.into_iter().find(|&n| c.u32(n + 0x50) == target) else {
                    return c.gap("its first target is none of the battle's characters");
                };
                c.chr_pos2_init(PLACE, root, chr);
                c.set_u8(PLACE + 0x40, 0);
                let frame = c.u8(f.frame);
                c.run_node(PLACE, frame);
                let attacker = c.u32(f.attacker) as u8;
                c.chr_ang_init(ANGLES, root, attacker);
                c.sound_init(SOUND, PLACE, 0, false);
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                c.attacker_motion(0xb8);
                c.sound_starts(SOUND);
                11
            }
            11 if c.attacker_done() => {
                let frames = c.attacker_motion(0xb9);
                c.attacker_goes(2, frames, 0.0);
                let attacker = c.u32(f.attacker) as u8;
                let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(attacker));
                let [place, rest @ ..] = LEAP;
                c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                c.foe_part(rest, place, f.parts_angles, 1.0, 1);
                12
            }
            12 if c.attacker_done() => {
                ground_seen(c, d + GROUND);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                c.attacker_motion(0xba);
                c.set_u32(d + COUNT, 0);
                0x15
            }
            0x15 if 4 < c.u32(d + COUNT) as i32 => {
                c.foe_part(LANDING, PLACE, ANGLES, 0.08, 0);
                c.all_hits_land();
                0x16
            }
            0x16 if c.attacker_done() => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                let frames = c.attacker_motion(0xbb);
                c.attacker_goes(1, frames, 0.0);
                0x1f
            }
            0x1f if c.attacker_done() => {
                c.attacker_motion(0xbc);
                0x20
            }
            0x20 if c.attacker_done() => {
                c.attacker_ends_motion();
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER if c.u32(LANDING[2] + PART_FLAGS) & PART_OVER != 0 => {
                let flags = c.u32(DRAW + 0x24) | 1;
                c.set_u32(DRAW + 0x24, flags);
                c.attacker_ends_motion();
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

/// 100067a0: the map about the target taken into the parts' texture (0xd68, 0xd6c), as the attacker faces.
fn ground_seen(c: &mut Ctx, n: u32) {
    use m0272::*;
    const PAGE: u32 = 0x3800;
    const REACH: f32 = f32::from_bits(0x40c3_3333);
    let f = c.eg.layout.file;
    let (place, matrix) = (n + GROUND_PLACE, n + GROUND_MAT);
    let at = c.vec(PLACE + 0x1c).map(|v| v * 0.1);
    c.vec_init(place, Class::Vec, f.roots[0], [at[0], at[1], at[2], 1.0]);
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, place, ANGLES, f.parts_scale);
    let frame = c.u8(f.frame);
    c.run_node(matrix, frame);
    let seen = WorldToTexture {
        page: PAGE,
        matrix: rigid_inverse(&c.mat(matrix + mat::WORLD)),
        from: [-REACH, 0.0, -REACH, 1.0],
        to: [REACH, 0.0, REACH, 1.0],
        asked: 0,
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.world_to_texture(seen);
    }
    c.set_u32(n + 0x18, 0);
}

/// What a file's start does beside the shared one.
pub fn start(c: &mut Ctx) {
    if c.eg.layout.magic == 179 {
        start_0179(c);
    }
}

/// 0179's start (100072a0): the attacker's and the first target's places, angles, scales and matrices; the attacker turned to
/// its target (0xa68).
fn start_0179(c: &mut Ctx) {
    use m0179::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let (attacker, target) = (c.u32(f.attacker) as u8, c.u8(f.targets));
    for ([place, angles, scale, matrix], slot) in [(ATTACKER, attacker), (m0179::TARGET, target)] {
        c.node_init(place, Class::ChrPos, root);
        c.set_f32(place + 0x28, 1.0);
        c.set_u8(place + 0x2d, 0);
        c.set_u8(place + 0x2c, slot);
        chr_angles_scale(c, angles, scale, slot);
        c.std_mat_init(matrix, root, f.parts_mat, place, angles, scale);
    }
    c.vec_init(SEED_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.1]);
    c.vec_init(BURST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.6]);
    c.ivec_init(SEED_ANGLES, root, [0; 3]);
    let mut heading = 0.0;
    if let Some(api) = c.h.api.as_deref_mut() {
        let d = sub4(api.home_place_now(attacker), api.home_place_now(target));
        heading = angle_0178(d[0], d[2]);
        let handle = api.chr_handle(attacker);
        if handle != 0 {
            api.set_chr_facing(handle, heading);
        }
    }
    let turn = (((4.712_389 - heading) * 32768.0) / std::f32::consts::PI) as i32;
    c.ivec_init(BURST_ANGLES, root, [0, turn as u32, 0]);
    c.set_u32(m0179::STATE, 0);
}

/// 0179's job (10007120): the attacker's three motions, the spitting 0.75 s into the first.
fn job_0179(c: &mut Ctx, task: u32) {
    use m0179::{STATE, TIME};
    let later = |c: &mut Ctx| {
        let time = c.f32(TIME) + SECONDS;
        c.set_f32(TIME, time);
        time
    };
    let mut state = c.u32(STATE);
    if state == 0 {
        c.attacker_motion(0xba);
        c.set_f32(TIME, 0.0);
        c.set_u32(STATE, 1);
        return;
    }
    if state == 1 {
        if later(c) < 0.75 {
            return;
        }
        spit_0179(c);
        state = 2;
    }
    match state {
        2 if c.attacker_done() => {
            c.attacker_motion(0xbb);
            c.set_f32(TIME, 0.0);
            state = 3;
        }
        3 if 1.4 <= later(c) => {
            c.attacker_motion(0xbc);
            state = 4;
        }
        4 if c.attacker_done() => {
            c.attacker_ends_motion();
            c.item_remove(task);
        }
        _ => {}
    }
    c.set_u32(STATE, state);
}

/// 10006e80: the spitting begins, from before the attacker's face, at a point over the target's feet.
fn spit_0179(c: &mut Ctx) {
    use m0179::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.task_add(SPITS, SPITS_JOB, SPITS);
    c.set_f32(SPITS + AGE, 0.0);
    c.set_f32(SPITS + NEXT, 0.0);
    c.set_u32(SPITS + WENT, 0);
    let mouth = apply4(&c.mat(ATTACKER[3] + mat::WORLD), [0.0, -7.5, -10.0, 1.0]);
    c.vec_init(SPITS + MOUTH, Class::Vec, root, mouth);
    c.vec_init(SPITS + MOUTH_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.36]);
    c.std_mat_init(SPITS + MOUTH_MAT, root, f.parts_mat, SPITS + MOUTH, ATTACKER[1], SPITS + MOUTH_SCALE);
    c.se_init(SOUND, root, m0179::TARGET[3], f.parts_place, f.oef2, 0);
    c.sound_starts(SOUND);
    let mut aim = c.vec(m0179::TARGET[0] + 0x1c);
    aim[1] -= c.f32(m0179::TARGET[2] + 0x20) * 10.0;
    c.set_vec(SPITS + AIM, aim);
}

/// 10006cc0: a seed every fifth of a second, each up to 2 beside the aim (10006b60).
fn job_spits_0179(c: &mut Ctx, task: u32, d: u32) {
    use m0179::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let age = c.f32(d + AGE) + SECONDS;
    c.set_f32(d + AGE, age);
    let next = c.f32(d + NEXT);
    if age < next {
        return;
    }
    let n = u32::from(c.u16(d + WENT));
    c.part_in(d + PARTS + 0x100 * n, d + MOUTH_MAT, 1);
    let mut aim = c.vec(d + AIM);
    for v in &mut aim[..3] {
        *v += (random_unit(c) - 1.0) * 4.0 - 2.0;
    }
    let seed = d + SEEDS + SEED_SIZE * n;
    c.task_add(seed, SEED_JOB, seed);
    c.set_u16(seed + BURST, 0);
    c.set_f32(seed + AGE, 0.0);
    c.set_vec(seed + SEED_AIM, aim);
    let mouth = c.vec(d + MOUTH + 0x1c);
    c.vec_init(seed + SEED_PLACE, Class::Vec, root, mouth);
    c.std_mat_init(seed + SEED_MAT, root, f.parts_mat, seed + SEED_PLACE, SEED_ANGLES, SEED_SCALE);
    c.throw_at_speed(seed + SEED_THROW, seed + SEED_PLACE, aim, 15.0, 0.05);
    c.set_u16(seed + LAST, u16::from(SEED_COUNT - 1 <= n));
    c.set_u16(d + WENT, n as u16 + 1);
    if SEED_COUNT <= n + 1 {
        c.item_remove(task);
    }
    c.set_f32(d + NEXT, next + 0.2);
}

/// 100069c0: a seed is there on its first frame: the target staggers one way or the other, or with the last takes the hits.
fn job_seed_0179(c: &mut Ctx, task: u32, d: u32) {
    use m0179::*;
    let f = c.eg.layout.file;
    let age = c.f32(d + AGE) + SECONDS;
    c.set_f32(d + AGE, age);
    if 1.0 <= age {
        c.set_u16(d + BURST, 1);
    }
    if c.u16(d + BURST) == 0 {
        if age < 0.02 {
            return;
        }
        if c.u16(d + LAST) == 0 {
            let target = c.u8(f.targets);
            if let Some(api) = c.h.api.as_deref_mut() {
                let way = if api.effect_random() & 1 == 0 { 0xe } else { 0xd };
                api.damage_motion(target, way, 1);
            }
        } else {
            c.all_hits_land();
        }
        let aim = c.vec(d + SEED_AIM);
        c.vec_init(d + BURST_PLACE, Class::Vec, f.roots[0], aim);
        c.std_mat_init(d + BURST_MAT, f.roots[0], f.parts_mat, d + BURST_PLACE, BURST_ANGLES, BURST_SCALE);
        c.part_in(d + BURST_PART, d + BURST_MAT, 0);
        for at in [0x1c, 0x24] {
            let v = c.f32(d + SEED_THROW + at) * -0.01;
            c.set_f32(d + SEED_THROW + at, v);
        }
        c.set_u16(d + BURST, 1);
    }
    c.item_remove(task);
}

impl Ctx<'_, '_, '_> {
    /// An EgoVecThrow (10006020 in 0179): the parent's place thrown at `to` at `speed` a frame (9 more until it gets there)
    /// under `gravity`, by the flatter of the two ways.
    fn throw_at_speed(&mut self, n: u32, parent: u32, to: [f32; 4], mut speed: f32, gravity: f32) {
        self.node_init(n, Class::VecThrow, parent);
        let from = self.vec(parent + 0x1c);
        let [x, y, z, _] = sub4(to, from);
        let far = f64::from(z * z + x * x).sqrt() as f32;
        let heading = angle_0178(x, z);
        let (pull, fall) = (gravity * gravity, y * gravity);
        let reach = far * pull * far;
        // (Should no speed do, the file is left with the way's z for its rise.)
        let mut rise = z;
        for _ in 0..0x20 {
            let square = speed * speed;
            let under = square * square - reach - fall * square;
            if 0.0 <= under {
                let root = f64::from(under).sqrt() as f32;
                let (late, soon) = ((square - fall + root) / pull, (square - fall - root) / pull);
                if 0.0 < late || 0.0 < soon {
                    let time = if 0.0 < late && late <= soon { late } else { soon };
                    let frames = f64::from(time).sqrt() as f32;
                    let up = (y - time * gravity) / speed / frames;
                    let along = far / speed / frames;
                    rise = -(f64::from(up).atan2(f64::from(along)) as f32);
                    break;
                }
            }
            speed += 9.0;
        }
        let turn = rot_y(&rot_z(&IDENTITY, rise), -heading);
        let way = apply4(&turn, [speed, 0.0, 0.0, 0.0]);
        self.set_vec(n + 0x1c, way);
        self.set_f32(n + 0x2c, gravity);
    }
}

/// 0330's job (10006a40): a task of bursts for each target, one every thirteen frames.
fn job_0330(c: &mut Ctx, task: u32, d: u32) {
    use m0330::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let mut between = c.u32(d + BETWEEN).wrapping_add(1);
    match c.u32(d + STATE) {
        0 => {
            let id = c.u32(f.id);
            c.tgts_init(TARGETS, root, id, 0, 1);
            c.set_u32(d + COUNT, 0);
            c.set_u32(d + BEGUN, 0);
            c.set_u32(d + STATE, 11);
            between = 0x19;
        }
        11 if 0x19 < between as i32 => {
            let n = c.u32(d + COUNT);
            let own = BURSTS + BURSTS_SIZE * n;
            c.task_add(own, BURSTS_JOB, own);
            let handle = c.u32(TARGETS + self::TARGET + TARGET_SIZE * n + HANDLE);
            let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x11));
            c.vec_init(own + POINT, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
            c.sound_init(SOUNDS + 0x38 * n, own + POINT, 0, true);
            c.set_u32(own + m0330::TARGET, n);
            c.set_f32(own + TIME, 0.0);
            c.set_u32(own + WENT, 0);
            c.set_u32(d + BEGUN, n + 1);
            c.set_u32(d + COUNT, n + 1);
            if c.u32(TARGETS + TARGET_COUNT) as i32 <= n as i32 + 1 {
                c.set_u32(d + STATE, OVER);
            }
            between = 0;
        }
        OVER => c.item_remove(task),
        _ => {}
    }
    c.set_u32(d + BETWEEN, between.wrapping_add(1));
}

/// A target's bursts (10006550): each at its time about the target's point, of a size of its own; with the third the hits.
fn job_bursts_0330(c: &mut Ctx, task: u32, d: u32) {
    use m0330::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let time = c.f32(d + TIME) + SECONDS;
    c.set_f32(d + TIME, time);
    let n = c.u32(d + WENT);
    if time < c.f32(TIMES + 4 * n) {
        return;
    }
    if n == HITS {
        let target = c.u32(d + m0330::TARGET);
        let (attacker, slot) =
            (c.u32(f.attacker) as u8, c.u32(TARGETS + self::TARGET + TARGET_SIZE * target + SLOT));
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, slot as i32, 0);
        }
    }
    let mut at = c.vec(d + POINT + 0x1c);
    at[0] += (random_unit(c) - 1.0) * 8.0 - 4.0;
    at[1] += 2.5 - (random_unit(c) - 1.0) * 7.0;
    at[2] += (random_unit(c) - 1.0) * 8.0 - 4.0;
    let (place, scale) = (d + PLACES + 0x2c * n, d + SCALES + 0x2c * n);
    let matrix = d + MATRICES + 0x14c * n;
    c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    let size = (random_unit(c) - 1.0) * 0.6 + 0.9;
    c.vec_init(scale, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(matrix, root, f.parts_mat, place, f.parts_angles, scale);
    c.part_in(d + PARTS + 0x100 * n, matrix, 0);
    c.set_u32(d + WENT, n + 1);
    if 3 < n + 1 {
        c.item_remove(task);
    }
}

/// 0207's job (10006b00).
fn job_0207(c: &mut Ctx, task: u32, d: u32) {
    use m0207::*;
    let f = c.eg.layout.file;
    let [root, parts] = f.roots;
    let attacker = c.u32(f.attacker);
    let mut count = c.u32(d + COUNT) as i32;
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                let id = c.u32(f.id);
                c.tgts_init(TARGETS, root, id, 0, 1);
                c.chr_init(CHARACTER, root, attacker, 0);
                c.chr_pos2_init(PLACE, root, TARGETS + TARGET);
                c.set_u8(PLACE + 0x40, 3);
                c.set_u32(PLACE + 0x30, 0);
                c.colour_init(COLOURS, parts);
                c.sound_init(SOUNDS[0], PLACE, 0, false);
                c.sound_init(SOUNDS[1], PLACE, 1, true);
                10
            }
            10 => {
                let frames = c.attacker_motion(0xb2);
                c.attacker_goes(2, frames, 10.0);
                11
            }
            11 if c.attacker_done() => {
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                c.sound_starts(SOUNDS[0]);
                let handle = c.h.api.as_deref().map_or(0, |a| a.chr_handle(attacker as u8));
                c.ivec_init(HAND_ANGLES, root, [0, 0xffff_c000, 0]);
                c.vec_init(HAND_SCALE, Class::Vec, root, [1.0, 0.6, 1.0, 0.1]);
                for ([place, matrix, element, ..], side) in HANDS.into_iter().zip([1200.0, -1200.0]) {
                    c.vec_init(place, Class::Vec, root, [-2000.0, 0.0, side, 1.0]);
                    c.bone_mat_init(matrix, root, [place, HAND_ANGLES, HAND_SCALE], handle, element);
                    c.set_u8(matrix + mat::ORDER, 1);
                }
                c.attacker_motion(0xb3);
                count = 0;
                0x15
            }
            0x15 if 2 < count => {
                for [_, matrix, _, part, kept, kept_part] in HANDS {
                    c.part_in(part, matrix, 0);
                    c.fixed_mat_init(kept, matrix);
                    c.part_in(kept_part, kept, 3);
                }
                0x16
            }
            0x16 if c.attacker_done() => {
                colours_to(c, COLOURS, 0.5);
                c.colour_ramp(COLOURS, 0.3);
                c.vec_init(ON_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, 0.3]);
                let turns = [(0x8bb8, [-1.5, 1.0]), (0xffff_f448, [1.5, -1.0])];
                for (([angles, place, matrix, part], hand), (turn, at)) in
                    ON.into_iter().zip(HANDS).zip(turns)
                {
                    c.ivec_init(angles, root, [0, 0, turn]);
                    c.vec_init(place, Class::Vec, root, [at[0], at[1], 0.0, 1.0]);
                    c.std_mat_init(matrix, root, hand[1], place, angles, ON_SCALE);
                    c.part_in(part, matrix, 1);
                }
                c.attacker_motion(0xb4);
                count = 0;
                0x17
            }
            0x17 if 3 < count => {
                c.chr_ang_init(ANGLES, root, attacker as u8);
                c.foe_part(BLAST, PLACE, ANGLES, 0.6, 2);
                c.all_hits_land();
                count = 0;
                0x18
            }
            0x18 if 0xf < count => {
                colours_to(c, COLOURS, 1.0);
                c.colour_ramp_end(COLOURS, 0.05, 1.0);
                c.attacker_motion(0xb5);
                0x19
            }
            0x19 if c.attacker_done() => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                let frames = c.attacker_motion(0xb6);
                c.attacker_goes(1, frames, 0.0);
                0x1f
            }
            0x1f if c.attacker_done() => {
                c.attacker_motion(0xb7);
                0x20
            }
            0x20 if c.attacker_done() => {
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER => {
                c.attacker_ends_motion();
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    c.set_u32(d + COUNT, count.wrapping_add(1) as u32);
}

/// 0202's job (10006f70).
fn job_0202(c: &mut Ctx, task: u32, d: u32) {
    use m0202::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let attacker = c.u32(f.attacker);
    let mut count = c.u32(d + COUNT) as i32;
    let state = c.u32(d + STATE);
    let next = match state {
        0 => {
            let id = c.u32(f.id);
            c.tgts_init(TARGETS, root, id, 0, 1);
            c.chr_init(CHARACTER, root, attacker, 0);
            let at = c.on_ground(c.u32(CHARACTER + HANDLE));
            c.vec_init(PLACE, Class::Vec, root, at);
            c.sound_init(SOUND, PLACE, 0, true);
            10
        }
        10 => {
            c.attacker_motion(0xc2);
            let flags = c.u16(CHARACTER + 0x90) | 0x100;
            c.set_u16(CHARACTER + 0x90, flags);
            c.set_u32(CHARACTER + 0x60, 0xc2);
            count = 0;
            11
        }
        11 if 0x19 < count => {
            c.ivec_init(ANGLES, root, [0; 3]);
            c.facing_angles(CHARACTER, ANGLES + 0x1c);
            c.std_mat_init(MATRIX, root, f.parts_mat, PLACE, ANGLES, f.parts_scale);
            let [place, scale, matrix, part] = SWEEP;
            c.vec_init(place, Class::Vec, root, [0.0, 10.0, -32.0, 1.0]);
            c.vec_init(scale, Class::Vec, root, [1.0, 1.0, -1.0, 2.2]);
            c.std_mat_init(matrix, root, MATRIX, place, f.parts_angles, scale);
            c.set_u8(matrix + mat::ORDER, 1);
            c.part_in(part, matrix, 0);
            for k in 0..c.u32(TARGETS + TARGET_COUNT) {
                c.set_u32(d + LEFT + 4 * k, 1);
            }
            c.ivec_init(TAIL_ANGLES, root, [0; 3]);
            c.std_mat_init(TAIL, root, MATRIX, f.parts_place, TAIL_ANGLES, f.parts_scale);
            c.set_u8(TAIL + mat::ORDER, 1);
            count = 0;
            12
        }
        12 | 13 => {
            if state == 12 {
                count = 3;
            }
            let reached = tail_reaches(c, d);
            // The tail goes round a sixteenth of a turn.
            let turn = c.u32(TAIL_ANGLES + 0x20).wrapping_sub(0x1000);
            c.set_u32(TAIL_ANGLES + 0x20, turn);
            if reached { 14 } else { 13 }
        }
        14 if c.attacker_done() => {
            c.unlink(CHARACTER);
            c.chr_end(CHARACTER);
            c.item_remove(task);
            OVER
        }
        _ => state,
    };
    c.set_u32(d + STATE, next);
    c.set_u32(d + COUNT, count.wrapping_add(1) as u32);
}

/// The targets the tail points at burst, with their hits. Whether it has been to all.
fn tail_reaches(c: &mut Ctx, d: u32) -> bool {
    use m0202::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let attacker = c.u32(f.attacker) as u8;
    let mut left = 0;
    for k in 0..c.u32(TARGETS + TARGET_COUNT) {
        if c.u32(d + LEFT + 4 * k) == 0 {
            continue;
        }
        let chr = TARGETS + TARGET + TARGET_SIZE * k;
        let at = c.on_ground(c.u32(chr + HANDLE));
        let way = vu0_normalize(sub4(at, c.vec(PLACE + 0x1c)));
        let tail = vu0_normalize(c.vec(TAIL + mat::WORLD));
        if -0.9 < way[2] * tail[2] + way[0] * tail[0] + way[1] * tail[1] {
            left += 1;
            continue;
        }
        let [angles, place, scale, matrix, part] = BURST;
        let (angles, place, scale) = (angles + 0x2c * k, place + 0x2c * k, scale + 0x2c * k);
        let matrix = matrix + 0x14c * k;
        c.ivec_init(angles, root, [0; 3]);
        c.toward_angles(chr, angles + 0x1c, PLACE + 0x1c);
        let turn = c.u32(angles + 0x20).wrapping_sub(0x2000);
        c.set_u32(angles + 0x20, turn);
        c.vec_init(place, Class::Vec, root, [at[0], at[1] - 0.1, at[2], 1.0]);
        c.foe_part([scale, matrix, part + 0x100 * k], place, angles, 0.7, 1);
        let slot = c.u32(chr + SLOT) as i32;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, slot, 0);
        }
        c.set_u32(d + LEFT + 4 * k, 0);
    }
    left == 0
}

#[cfg(test)]
mod tests {
    use crate::ppp::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [179, 202, 207, 272, 330] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert!(super::task_of(magic).is_some());
        }
    }
}
