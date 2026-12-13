//! The event effects bjyt0200 (Baaj) starts: 374 (the fall into the water, on the Ego toolkit, [`super::ego`]), and
//! 371 and 370 on the bit-parts shape ([`super::bit_parts`]), each with jobs of its own beside the shape's: parts on
//! a character's element, sprite pools.
//! Trace: re/spec/event-effects.md.

use super::bit_parts::{BitParts, BitPartsLayout, PartDef, Spark, Update, place_frame, radians};
use super::driver::{Effect, Host, Layout};
use super::ego::{Class, Ctx};
use super::{Part, relocate};
use crate::chr::elements::mul;

// 0374: actor 0 falls into the water.

/// 0374's objects (its own globals; each part's matrix, scale and place are nodes of root 0, the parts root 1's).
mod m0374 {
    /// The splash task and its job (the data the task itself): the actor's character (+0x18), its place (+0xb0,
    /// mode +0xf0), the state (+0xf4), the frame (+0xf8).
    pub const PLUNGE_TASK: u32 = 0x1034_1880;
    pub const PLUNGE_JOB: u32 = 0x1000_74b0;
    pub const ACTOR: u32 = 0x18;
    pub const ACTOR_PLACE: u32 = 0xb0;
    pub const PLUNGE_STATE: u32 = 0xf4;
    pub const PLUNGE_FRAME: u32 = 0xf8;
    /// The surface task and its job: the state (+0x18), two clocks (+0x1c, +0x20), the ripples made (+0x24), the
    /// frame (+0x28).
    pub const SURFACE_TASK: u32 = 0x1034_1b60;
    pub const SURFACE_JOB: u32 = 0x1000_79d0;
    pub const SURFACE_STATE: u32 = 0x18;
    pub const CLOCKS: [u32; 2] = [0x1c, 0x20];
    pub const RIPPLE: u32 = 0x24;
    pub const SURFACE_FRAME: u32 = 0x28;
    /// The surface's part, its matrix and scale.
    pub const SURFACE_PART: u32 = 0x100c_0060;
    pub const SURFACE_MAT: u32 = 0x1034_0b80;
    pub const SURFACE_SCALE: u32 = 0x1034_1d40;
    /// The part that waits at the surface above the actor, its matrix, scale and place.
    pub const WAIT_PART: u32 = 0x100c_0160;
    pub const WAIT_MAT: u32 = 0x1034_0ccc;
    pub const WAIT_SCALE: u32 = 0x1034_1d6c;
    pub const WAIT_PLACE: u32 = 0x1034_1d98;
    /// The splash, its matrix, scale and place.
    pub const SPLASH_PART: u32 = 0x100c_0260;
    pub const SPLASH_MAT: u32 = 0x1034_0e18;
    pub const SPLASH_SCALE: u32 = 0x1034_1dc4;
    pub const SPLASH_PLACE: u32 = 0x1034_1df0;
    /// The seven ripples (0x100 / 0x14c / 0x2c bytes each): parts, matrices, places, angles, scales.
    pub const RIPPLES: u32 = 7;
    pub const RIPPLE_PART: u32 = 0x100c_0360;
    pub const RIPPLE_MAT: u32 = 0x1034_0f64;
    pub const RIPPLE_PLACE: u32 = 0x1034_1e1c;
    pub const RIPPLE_ANGLES: u32 = 0x1034_19e0;
    pub const RIPPLE_SCALE: u32 = 0x1034_1f50;
    /// The file's tables by ripple: the frame it starts on, its angles, place and scale (four words each), its record.
    pub const START_FRAMES: u32 = 0x1000_b638;
    pub const ANGLES: u32 = 0x1000_b658;
    pub const PLACES: u32 = 0x1000_b6c8;
    pub const SCALES: u32 = 0x1000_bc58;
    pub const RECORDS: u32 = 0x1000_bccc;
}

/// The clocks' step (1000a29c).
const CLOCK_STEP: f32 = f32::from_bits(0x3d08_8889);
/// How far over the water the waiting part (1000a2d8) and the ripples (1000a2a8) lie (y points down).
const WAIT_ABOVE: f32 = f32::from_bits(0x41a0_cccd);
const RIPPLE_ABOVE: f32 = f32::from_bits(0x3dcc_cccd);
/// How far under the actor's centre the splash lies, times its scale's y (1000a2dc).
const SPLASH_BELOW: f32 = 30.0;

impl Ctx<'_, '_, '_> {
    /// Sg_GetSuimen (0xb04).
    fn water(&self) -> f32 {
        self.h.api.as_deref().map_or(0.0, |x| x.water_height())
    }

    /// A part of the group under root 1 at matrix `mat`, which hangs on the parts' matrix under root 0.
    fn plunge_part(&mut self, part: u32, mat: u32, place: u32, angles: u32, scale: u32, record: u32) {
        let f = self.eg.layout.file;
        self.std_mat_init(mat, f.roots[0], f.parts_mat, place, angles, scale);
        let group = self.eg.group;
        self.part_init(part, f.roots[1], mat, group, f.env, record);
    }

    /// A part ended and gone from the tree (10004b60), and freed again unless it ended by itself.
    fn plunge_part_end(&mut self, part: u32) {
        self.part_free(part);
        self.part_end(part);
    }
}

/// 0374's start (10007db0): the parts' matrix (100072c0), the task tag and the roots, the file's group bound to
/// its programs, the environment; the two tasks (the surface's put first in the list).
pub fn plunge_start(c: &mut Ctx, id: u32) {
    use m0374::*;
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.parts_mat_init();
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    relocate::oef2_set(&mut c.e.space, f.oef2);
    let g = relocate::oef2_get(&c.e.space, f.oef2, 8, f.group);
    relocate::bind(&mut c.e.space, g, f.table);
    let lists = [c.u32(g + 0x14), c.u32(g + 0x18), c.u32(g + 0x1c)];
    c.e.env = super::Env::new(&mut c.e.space, g, lists, f.heap, f.heap_size);
    c.eg.group = g;
    log::trace!("effect {}: its textures (0x378, 0x374) are the renderer's", c.e.magic);
    c.task_add(PLUNGE_TASK, PLUNGE_JOB, PLUNGE_TASK);
    c.set_u32(PLUNGE_TASK + PLUNGE_STATE, 0);
    // 10007d30.
    c.task_add(SURFACE_TASK, SURFACE_JOB, SURFACE_TASK);
    for at in [SURFACE_STATE, CLOCKS[1], CLOCKS[0], SURFACE_FRAME] {
        c.set_u32(SURFACE_TASK + at, 0);
    }
}

/// 0374's run (10007f80): the effect system free (0x384), its textures in (0x4e4: the renderer's), the sounds in
/// (0x894), then the ready call, and at once past it (no wait for the ready answer).
pub fn plunge_ready(c: &mut Ctx) {
    let f = c.eg.layout.file;
    if c.u32(f.state) == 0 {
        if c.h.api.as_deref().is_some_and(|x| x.busy()) {
            return;
        }
        c.set_u32(f.state, 2);
    }
    if c.u32(f.state) == 2 && !c.h.api.as_deref().is_some_and(|x| x.sounds_loading()) {
        let id = c.u32(f.id);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_ready(id, 0);
        }
        c.set_u32(f.state, 4);
    }
}

/// 0374's jobs; false: `job` is none of them.
pub fn plunge_job(c: &mut Ctx, job: u32, task: u32, data: u32) -> bool {
    match job {
        m0374::PLUNGE_JOB => job_plunge(c, task, data),
        m0374::SURFACE_JOB => job_surface(c, task, data),
        _ => return false,
    }
    true
}

/// 100074b0. State 0: actor 0's character and its centre (EgoChrPos2 mode 1). From its frame 0x50 the waiting part
/// (record 2) over the actor at the surface; once the actor's centre is at the surface or under it, that part and
/// the ripples end, the splash (record 0) starts at the actor and record 9 in the first ripple's place; then the task
/// goes.
fn job_plunge(c: &mut Ctx, task: u32, d: u32) {
    use m0374::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let place = d + ACTOR_PLACE + 0x1c;
    let frame = c.u32(d + PLUNGE_FRAME);
    let mut next = frame.wrapping_add(1);
    match c.u32(d + PLUNGE_STATE) {
        0 => {
            c.chr_init(d + ACTOR, root, 0, 1);
            c.chr_pos2_init(d + ACTOR_PLACE, root, d + ACTOR);
            next = 1;
            c.set_u32(d + PLUNGE_STATE, 10);
        }
        state @ (10 | 0xb) => {
            if state == 10 && frame >= 4 {
                c.set_u32(d + PLUNGE_STATE, 0xb);
            }
            if (state == 0xb || frame >= 4) && frame >= 0x50 {
                c.vec_init(WAIT_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3d75_c290)]);
                let at = c.vec(place);
                let y = c.water() - WAIT_ABOVE;
                c.vec_init(WAIT_PLACE, Class::Vec, root, [at[0], y, at[2], at[3]]);
                c.plunge_part(WAIT_PART, WAIT_MAT, WAIT_PLACE, f.parts_angles, WAIT_SCALE, 2);
                c.set_u32(d + PLUNGE_STATE, 0xc);
            }
        }
        0xc => {
            if c.water() <= c.f32(place + 4) {
                c.plunge_part_end(WAIT_PART);
                for i in 0..RIPPLES {
                    c.plunge_part_end(RIPPLE_PART + i * 0x100);
                }
                c.vec_init(SPLASH_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3dcc_cccd)]);
                let at = c.vec(place);
                let y = c.f32(SPLASH_SCALE + 0x20) * SPLASH_BELOW + at[1];
                c.vec_init(SPLASH_PLACE, Class::Vec, root, [at[0], y, at[2], at[3]]);
                c.plunge_part(SPLASH_PART, SPLASH_MAT, SPLASH_PLACE, f.parts_angles, SPLASH_SCALE, 0);
                for (k, v) in [0xc2cb_09dau32, 0xc30c_0000, 0x42ef_95a6].into_iter().enumerate() {
                    c.set_u32(RIPPLE_PLACE + 0x1c + 4 * k as u32, v);
                }
                for (k, v) in [0, 0xffff_7e00, 0].into_iter().enumerate() {
                    c.set_u32(RIPPLE_ANGLES + 0x1c + 4 * k as u32, v);
                }
                let group = c.eg.group;
                c.part_init(RIPPLE_PART, f.roots[1], RIPPLE_MAT, group, f.env, 9);
                c.set_u32(d + PLUNGE_STATE, 10000);
            }
        }
        10000 => c.item_remove(task),
        _ => {}
    }
    c.set_u32(d + PLUNGE_FRAME, next);
}

/// 100079d0. First the surface's part (record 3, scale 0.01) at the parts' origin; then each ripple on its frame,
/// from the file's tables, 0.1 over the water; at frame 0x23 after them the surface's part ends, then the task goes.
fn job_surface(c: &mut Ctx, task: u32, d: u32) {
    use m0374::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    for at in CLOCKS {
        let t = c.f32(d + at) + CLOCK_STEP;
        c.set_f32(d + at, t);
    }
    let state = c.u32(d + SURFACE_STATE);
    let frame = c.u32(d + SURFACE_FRAME);
    let mut next = frame.wrapping_add(1);
    match state {
        0 | 10 => {
            c.vec_init(SURFACE_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3c23_d70a)]);
            c.plunge_part(SURFACE_PART, SURFACE_MAT, f.parts_place, f.parts_angles, SURFACE_SCALE, 3);
            next = 1;
            c.set_u32(d + SURFACE_STATE, 1000);
            c.set_u32(d + RIPPLE, 0);
        }
        1000 => {
            let i = c.u32(d + RIPPLE);
            if c.u32(START_FRAMES + 4 * i) <= frame {
                let (scale, place, angles) =
                    (RIPPLE_SCALE + 0x2c * i, RIPPLE_PLACE + 0x2c * i, RIPPLE_ANGLES + 0x2c * i);
                let v = c.vec(SCALES + 0x10 * i);
                c.vec_init(scale, Class::Vec, root, v);
                let v = c.vec(PLACES + 0x10 * i);
                let y = c.water() - RIPPLE_ABOVE;
                c.vec_init(place, Class::Vec, root, [v[0], y, v[2], v[3]]);
                c.node_init(angles, Class::IVec, root);
                let v = c.ints(ANGLES + 0x10 * i);
                c.set_ints(angles + 0x1c, v);
                let record = c.u32(RECORDS + 4 * i);
                c.plunge_part(RIPPLE_PART + 0x100 * i, RIPPLE_MAT + 0x14c * i, place, angles, scale, record);
                c.set_u32(d + RIPPLE, i + 1);
                if i + 1 >= RIPPLES {
                    c.set_u32(d + SURFACE_STATE, 1001);
                }
            }
        }
        1001 => {
            if frame as i32 >= 0x23 {
                c.plunge_part_end(SURFACE_PART);
                c.set_u32(d + SURFACE_STATE, 10000);
            }
        }
        10000 => c.item_remove(task),
        _ => {}
    }
    c.set_u32(d + SURFACE_FRAME, next);
}

// 370, 371: the bit-parts shape with jobs of their own.

/// An effect's schedule entry that is not a part, by its update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// 0370's two pools (10001320 / 10001420).
    Sprays,
    /// 0371's motes thrown at its body `n` (10001160, no start) and their pool (10001440 / 100014a0).
    DustAt(usize),
    Dust,
}

/// How an effect's own part starts and steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// Started again from its record once done, while the event bit is clear; with it set, over once done (0370's
    /// 100015c0).
    RestartUntilBit(u32),
    /// Until done, placed each update at an element of the file's body `body` (0370's 10001930).
    OnElement { body: usize, element: i32 },
}

/// A sprite pool of an effect's own: its sprites and their shape.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpritePool {
    pub sprites: Vec<Spark>,
    pub shape: u32,
}

/// What the effects keep beside their parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// The bodies of the file's actors (0x410 at its set-up).
    bodies: Vec<Option<usize>>,
    pub pools: Vec<SpritePool>,
}

/// A file: its layouts, the actors whose bodies it looks up, its pools' sizes, its entries that are no parts (by
/// their update and argument).
#[derive(Debug)]
struct File {
    magic: u32,
    data: Layout,
    layout: BitPartsLayout,
    actors: &'static [i32],
    pools: &'static [usize],
    jobs: &'static [(u32, u32, Own)],
}

/// A part's definition with its values as the file's words (the scale the same on each axis, w 1).
const fn part(
    entry: (u32, u32),
    record: u32,
    place: [u32; 4],
    angles: [u32; 4],
    scale: u32,
    update: Update,
) -> PartDef {
    let s = f32::from_bits(scale);
    PartDef {
        start: entry.0,
        block: entry.1,
        record,
        place: [
            f32::from_bits(place[0]),
            f32::from_bits(place[1]),
            f32::from_bits(place[2]),
            f32::from_bits(place[3]),
        ],
        angles,
        scale: [s, s, s, 1.0],
        at: None,
        update,
    }
}

const ONE: u32 = 0x3f80_0000;

const fn layout_of(
    run_ticking_gate: bool,
    schedules: &'static [(u32, u32)],
    end_bit: u32,
    parts: &'static [PartDef],
) -> BitPartsLayout {
    BitPartsLayout {
        run_ticking_gate,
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

/// 0370 (bodies of actors 0x17 and 0x14): schedules on bits 0 (one entry), 1 (three) and 2 (two), the end on bit 3.
static FILE_370: File = File {
    magic: 370,
    data: Layout {
        oef2: 0x1000_5020,
        table: 0x1004_3ff0,
        work: super::driver::BIT_PARTS_WORK,
        work_size: 0x8_0000,
    },
    layout: layout_of(
        true,
        &[(0x1004_3f98, 1), (0x1004_3f50, 3), (0x1004_4360, 2)],
        3,
        &[
            part(
                (0x1000_1550, 0),
                2,
                [0x4288_e5f7, 0xc1ed_d235, 0xc329_f024, 0],
                [0, 0x8000, 0, 0],
                0x3ea0_0000,
                Update::Bjyt(PartKind::RestartUntilBit(1)),
            ),
            part(
                (0x1000_1720, 0),
                0,
                [0x4185_5558, 0xc221_0707, 0xc31a_5f3a, ONE],
                [0, 0, 0, 1],
                0x3ea0_0000,
                Update::Always,
            ),
            part(
                (0x1000_1000, 0x1004_4790),
                3,
                [0x41a3_4d0f, 0xc20f_c5e4, 0xc30e_7724, ONE],
                [0, 0xffff_aa00, 0, 1],
                0x3ed3_32ad,
                Update::UntilDone,
            ),
            part(
                (0x1000_1000, 0x1004_4810),
                3,
                [0x41dd_c4da, 0xc1d2_307c, 0xc338_51c9, ONE],
                [0, 0, 0, 1],
                0x3f39_36c6,
                Update::UntilDone,
            ),
            part(
                (0x1000_18c0, 0),
                1,
                [0, 0, 0, ONE],
                [0, 0, 0, 1],
                0x3e00_0000,
                Update::Bjyt(PartKind::OnElement { body: 0, element: 0xb }),
            ),
        ],
    ),
    actors: &[0x17, 0x14],
    pools: &[500, 500],
    jobs: &[(0x1000_1420, 0, Own::Sprays)],
};

/// 0371 (bodies of actors 0x14, 0x15, 0x16): one schedule on bit 0 (ten entries), the end on bit 1.
static FILE_371: File = File {
    magic: 371,
    data: Layout {
        oef2: 0x1000_5020,
        table: 0x1006_57d0,
        work: super::driver::BIT_PARTS_WORK,
        work_size: 0x8_0000,
    },
    layout: layout_of(
        true,
        &[(0x1006_56a0, 10)],
        1,
        &[
            part(
                (0x1000_1520, 0x1006_61a0),
                0,
                [0xc068_ce07, 0xc2f1_72b9, 0xc1d1_c300, ONE],
                [0, 0, 0, 1],
                0x3d99_999a,
                Update::UntilDone,
            ),
            part(
                (0x1000_1520, 0x1006_6220),
                0,
                [0xc26c_da4a, 0xc2f1_3f7e, 0xc207_06b1, ONE],
                [0, 0, 0, 1],
                0x3d99_999a,
                Update::UntilDone,
            ),
            part(
                (0x1000_1520, 0x1006_62a0),
                0,
                [0xc20a_c7e3, 0xc2f2_dd54, 0xc207_9ab6, ONE],
                [0, 0, 0, 1],
                0x3d48_b439,
                Update::UntilDone,
            ),
            part(
                (0x1000_1620, 0x1006_6010),
                0,
                [0xc2cc_6d31, 0xc2f0_e1bb, 0xbee2_0a0f, ONE],
                [0, 0, 0, 1],
                0x3d99_999a,
                Update::UntilDone,
            ),
            part(
                (0x1000_1620, 0x1006_6110),
                0,
                [0xc1f2_92b4, 0xc2f1_b088, 0x4276_290c, ONE],
                [0, 0, 0, 1],
                0x3dc8_b3b3,
                Update::UntilDone,
            ),
            part(
                (0x1000_1000, 0x1006_5f90),
                2,
                [0xc1cd_19c0, 0xc2f2_a5ef, 0xc1e9_c300, ONE],
                [0, 0, 0, 1],
                0x3d30_20c5,
                Update::UntilDone,
            ),
        ],
    ),
    actors: &[0x14, 0x15, 0x16],
    pools: &[1000],
    jobs: &[
        (0x1000_1160, 0, Own::DustAt(0)),
        (0x1000_1160, 1, Own::DustAt(1)),
        (0x1000_1160, 2, Own::DustAt(2)),
        (0x1000_14a0, 0, Own::Dust),
    ],
};

static FILES: [&File; 2] = [&FILE_370, &FILE_371];

/// Where the file keeps its data.
pub fn data(magic: u32) -> Option<Layout> {
    FILES.iter().find(|f| f.magic == magic).map(|f| f.data)
}

/// The file's bit-parts layout.
pub fn layout(magic: u32) -> Option<&'static BitPartsLayout> {
    FILES.iter().find(|f| f.magic == magic).map(|f| &f.layout)
}

fn file_of(layout: &'static BitPartsLayout) -> Option<&'static File> {
    FILES.iter().copied().find(|f| std::ptr::eq(&f.layout, layout))
}

/// The file's own job of a schedule entry (its update and argument), when it is one.
pub fn own_job(layout: &'static BitPartsLayout, update: u32, arg: u32) -> Option<Own> {
    file_of(layout)?.jobs.iter().find(|j| (j.0, j.1) == (update, arg)).map(|j| j.2)
}

/// 0371's gravity on its motes (1.0 · 0.025 a frame, 10001440).
const DUST_GRAVITY: f32 = f32::from_bits(0x3ccc_cccd);
/// The tables the sprites' alpha is read from by their frames left (backwards from here): 0371's.
const DUST_ALPHAS: u32 = 0x1006_5c10;

/// A number of the master generator in 0–1 (its low 15 bits over 32767).
fn unit(h: &mut Host) -> f32 {
    (h.master_random() & 0x7fff) as f32 / 32767.0
}

/// One within ±`spread`.
fn around(h: &mut Host, spread: f32) -> f32 {
    (unit(h) - 0.5) * 2.0 * spread
}

impl State {
    pub fn new(layout: &'static BitPartsLayout) -> State {
        let pools = file_of(layout).map_or(&[][..], |f| f.pools);
        State {
            bodies: file_of(layout).map_or_else(Vec::new, |f| vec![None; f.actors.len()]),
            pools: pools
                .iter()
                .map(|&n| SpritePool { sprites: vec![Spark::default(); n], shape: 0 })
                .collect(),
        }
    }
}

impl BitParts {
    /// The bodies of the file's actors (0x410).
    pub(super) fn bjyt_bodies(&mut self, h: &Host) {
        if let Some(f) = file_of(self.layout) {
            self.bjyt.bodies = f.actors.iter().map(|&a| h.bodies.actor_body(a)).collect();
        }
    }
}

impl Effect {
    /// The place of element `element` of the file's body `body` (0x3b4).
    fn bjyt_element(&self, b: &BitParts, h: &Host, body: usize, element: i32) -> [f32; 3] {
        let found = b.bjyt.bodies.get(body).copied().flatten();
        match found.and_then(|w| h.bodies.body_element_matrix(w, element)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!(
                    "GAP: effect {}: actor {:#x} has no body for its element {element:#x} (the original reads through a null body)",
                    self.magic,
                    file_of(b.layout).map_or(-1, |f| f.actors[body])
                );
                [0.0; 3]
            }
        }
    }

    /// A part started again from `record` of the group, its placing kept.
    fn bjyt_restart(&mut self, part: &mut Part, record: u32, h: &mut Host) {
        let (place, group) = (part.place, self.group);
        self.run_part(h, true, part, |r, part| {
            let record = r.m.u32(r.m.u32(group + 0x10) + 4 * record);
            *part = Part::start(r, 0x1000, record);
        });
        part.place = place;
    }

    /// An own part's update: its placing, its matrices (pppSetMatrix; the camera and the view: world · frame), its
    /// step with the own flag; whether it goes on.
    pub(super) fn bjyt_part_update(
        &mut self,
        b: &mut BitParts,
        p: usize,
        kind: PartKind,
        h: &mut Host,
    ) -> bool {
        let k = b.slot(p);
        let mut part = b.parts[k];
        match kind {
            PartKind::OnElement { body, element } => {
                let at = self.bjyt_element(b, h, body, element);
                part.place[0..3].copy_from_slice(&at);
            }
            PartKind::RestartUntilBit(_) => {}
        }
        self.world = h.view;
        self.frame = place_frame(&part.place);
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        let mut more = !done;
        if let PartKind::RestartUntilBit(bit) = kind
            && done
            && h.event_bits & (1 << bit) == 0
        {
            self.run_part(h, false, &mut part, |r, part| part.free(r));
            let record = b.layout.parts[p].record;
            self.bjyt_restart(&mut part, record, h);
            more = true;
        }
        b.parts[k] = part;
        more
    }

    /// An own job's start: its pools cleared, their shapes (OEF2 kind 4).
    pub(super) fn bjyt_start(&mut self, b: &mut BitParts, own: Own) {
        let pools = match own {
            // (10001320: pool n with shape n.)
            Own::Sprays => &[(0usize, 0u32), (1, 1)][..],
            Own::Dust => &[(0, 0)],
            Own::DustAt(_) => &[],
        };
        for &(n, entry) in pools {
            let shape = relocate::oef2_get(&self.space, self.layout.oef2, 4, entry);
            let pool = &mut b.bjyt.pools[n];
            pool.shape = shape;
            pool.sprites.fill(Spark::default());
        }
    }

    pub(super) fn bjyt_update(&mut self, b: &mut BitParts, own: Own, h: &mut Host) {
        match own {
            Own::Sprays => self.sprays_update(b, h),
            Own::DustAt(n) => self.dust_at(b, n, h),
            Own::Dust => {
                // 100014a0.
                self.bjyt_alphas(b, 0, DUST_ALPHAS, 0.5);
                self.bjyt_pool_frame(b, 0, Some(DUST_GRAVITY), h);
            }
        }
    }

    /// Every live sprite's alpha from the file's table by its frames left, times `k`.
    fn bjyt_alphas(&self, b: &mut BitParts, pool: usize, table: u32, k: f32) {
        for s in b.bjyt.pools[pool].sprites.iter_mut().filter(|s| s.live) {
            s.alpha = self.space.f32(table.wrapping_sub(4 * s.left as u32)) * k;
        }
    }

    /// A pool's step and draw (no drag).
    fn bjyt_pool_frame(&mut self, b: &mut BitParts, pool: usize, gravity: Option<f32>, h: &Host) {
        std::mem::swap(&mut b.sparks, &mut b.bjyt.pools[pool].sprites);
        self.sparks_step(b, gravity);
        self.sparks_draw(b, h);
        std::mem::swap(&mut b.sparks, &mut b.bjyt.pools[pool].sprites);
    }

    /// A free sprite of a pool, as the pool gives it (its shape's first frame, at the origin, still, its own size);
    /// none when all are live.
    fn bjyt_take<'a>(&self, b: &'a mut BitParts, pool: usize, shape: u32) -> Option<&'a mut Spark> {
        let frame_time = self.space.u16(shape + 0x12) as i16;
        let s = b.bjyt.pools[pool].sprites.iter_mut().find(|s| !s.live)?;
        *s = Spark {
            live: true,
            place: [0.0, 0.0, 0.0, 1.0],
            left: 0x3c,
            shape,
            frame_time,
            size: 1.0,
            colour: [0x80; 3],
            alpha: 1.0,
            ..*s
        };
        s.velocity = [0.0; 4];
        (s.frame, s.angle) = (0, 0.0);
        Some(s)
    }

    /// 10001420: at element 0x3c of actor 0x14's body, half the updates one sprite of the first pool (brown), a
    /// quarter of them one of the second (bluish); both pools stepped and drawn, neither falling.
    fn sprays_update(&mut self, b: &mut BitParts, h: &mut Host) {
        let at = self.bjyt_element(b, h, 1, 0x3c);
        if 0.0 < (unit(h) - 0.5) * 2.0 {
            self.spray_spawn(b, 0, at, [0x18, 7, 6], h);
        }
        if unit(h) < 0.25 {
            self.spray_spawn(b, 1, at, [0x3c, 0x6e, 0x5a], h);
        }
        for pool in 0..2 {
            self.bjyt_pool_frame(b, pool, None, h);
        }
    }

    /// 100011a0: a sprite at `at` for 16 frames, moving up to 0.75 a frame each way, turned at random, size 0.1875.
    fn spray_spawn(&mut self, b: &mut BitParts, pool: usize, at: [f32; 3], colour: [u8; 3], h: &mut Host) {
        let shape = b.bjyt.pools[pool].shape;
        let Some(s) = self.bjyt_take(b, pool, shape) else { return };
        (s.left, s.life) = (0x10, 0x10);
        s.place[0..3].copy_from_slice(&at);
        for v in &mut s.velocity[0..3] {
            *v = around(h, 0.75);
        }
        s.angle = radians(unit(h) * 360.0);
        s.size = 0.1875;
        s.colour = colour;
    }

    /// 10001160: five motes at element 0x39 of the file's body `n`: within ±7 each axis, moving up to 0.5 a frame,
    /// turned at random, up to 0.015 in size, for 32 frames.
    fn dust_at(&mut self, b: &mut BitParts, n: usize, h: &mut Host) {
        let at = self.bjyt_element(b, h, n, 0x39);
        let shape = b.bjyt.pools[0].shape;
        for _ in 0..5 {
            let Some(s) = self.bjyt_take(b, 0, shape) else { return };
            s.left = 0x20;
            for (p, at) in s.place.iter_mut().zip(at) {
                *p = around(h, 7.0) + at;
            }
            for v in &mut s.velocity[0..3] {
                *v = around(h, 0.5);
            }
            s.angle = radians(unit(h) * 360.0);
            // (A double product, unlike the rest.)
            s.size = (f64::from(unit(h)) * 0.015) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bit_parts::Job;
    use super::*;

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).ok()?;
        let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file)?)?;
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        Some(e)
    }

    /// Every schedule entry's start frame, length and job.
    fn entries(e: &Effect) -> Vec<Vec<(u32, i32, Job)>> {
        let b = e.bit_parts.as_ref().unwrap();
        b.schedules
            .iter()
            .map(|s| s.entries.iter().map(|(e, _)| (e.start, e.length, e.job.unwrap())).collect())
            .collect()
    }

    /// 0374's start leaves its two tasks in the list, the surface's first, and nothing in the roots.
    #[test]
    fn effect_374_starts_its_two_tasks() {
        use super::super::driver::NoBodies;
        let Some(mut e) = load(374) else { return };
        let (mut paused, mut vu, mut crt) = (false, Default::default(), crate::field::face::CrtRand(1));
        let id = crate::chr::elements::IDENTITY;
        let mut h = Host {
            ticking: true,
            busy: false,
            event_bits: 0,
            view: id,
            screen: id,
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            event: 0,
            map_id: 0,
            bodies: &NoBodies,
            api: None,
            et: None,
            streams: None,
        };
        e.start(&mut h, 0x8000);
        let f = e.ego.as_ref().unwrap().layout.file;
        let first = e.space.u32(f.tag + 0xc);
        assert_eq!((first, e.space.u32(first + 8)), (m0374::SURFACE_TASK, m0374::PLUNGE_TASK));
        assert_eq!(e.space.u32(m0374::PLUNGE_TASK + 8), f.tag + 4);
        assert_eq!(f.roots.map(|r| e.space.u16(r + 0x18)), [0, 0]);
    }

    #[test]
    fn effect_370_schedules_run_its_parts_and_sprays() {
        let Some(e) = load(370) else { return };
        assert_eq!(
            entries(&e),
            [
                vec![(0x19, -1, Job::Part(0))],
                vec![(0, -1, Job::Part(1)), (0x39, -1, Job::Part(2)), (0x46, -1, Job::Part(3))],
                vec![(0x1b, -1, Job::Part(4)), (0x25, 0x74, Job::Bjyt(Own::Sprays))],
            ]
        );
    }

    #[test]
    fn effect_371_schedule_runs_its_parts_and_dust() {
        let Some(e) = load(371) else { return };
        assert_eq!(
            entries(&e),
            [vec![
                (9, -1, Job::Part(0)),
                (0x32, -1, Job::Part(1)),
                (0x5a, -1, Job::Part(2)),
                (0x32, -1, Job::Part(3)),
                (0x8c, -1, Job::Part(4)),
                (9, 0x64, Job::Bjyt(Own::DustAt(0))),
                (0x32, 0x64, Job::Bjyt(Own::DustAt(1))),
                (0x5a, 0x64, Job::Bjyt(Own::DustAt(2))),
                (0, -1, Job::Bjyt(Own::Dust)),
                (0xe3, -1, Job::Part(5)),
            ]]
        );
    }
}
