//! The event effects bjyt0200 (Baaj) starts: 374 (the fall into the water, on the Ego toolkit, [`super::ego`]), and
//! 371, 370 and 376 on the bit-parts shape ([`super::bit_parts`]), each with jobs of its own beside the shape's:
//! parts on a character's element or along a line, parts that darken, sprite pools. Trace:
//! re/spec/event-effects.md.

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

fn log_flat_spray() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    log::error!(
        "GAP: effect 370's brown spray is a sprite turned on z only, size 0.1875 (100011a0). No volume \
         for the cloud was found"
    );
}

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

// 370, 371, 376: the bit-parts shape with jobs of their own.

/// An effect's schedule entry that is not a part, by its update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// 0370's two pools (10001320 / 10001420).
    Sprays,
    /// 0371's motes thrown at its body `n` (10001160, no start) and their pool (10001440 / 100014a0).
    DustAt(usize),
    Dust,
    /// 0376's bubbles: at actor 0 (10001ca0 / 10001d00) and at actor 0x17 (10001ec0 / 10001f20).
    Bubbles,
    BubbleTrail,
}

/// How an effect's own part starts and steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// Started again from its record once done, while the event bit is clear; with it set, over once done (0370's
    /// 100015c0).
    RestartUntilBit(u32),
    /// Until done, placed each update at an element of the file's body `body` (0370's 10001930).
    OnElement { body: usize, element: i32 },
    /// As [`PartKind::OnElement`]; not stepped for the ten frames of schedule 4 from 0xa8, and on its frame 0xb2
    /// started over from record 14 at another size (0376's 10001480).
    OnElementTwice { body: usize, element: i32 },
    /// From the first place to the second over 51 frames of schedule 4, from its frame 0x10a (0376's 10001260).
    Along([[u32; 4]; 2]),
    /// Sized at random at its start (0.07 to 0.1), its models darker by ten more each update after its 33rd, by at
    /// most 60 (0376's 100015b0 / 10001780).
    Darkening(usize),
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
    /// 0376: the updates of its four darkening parts since each started.
    ages: [i32; 4],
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

/// 0376's darkening part `n` (100015b0, its block 10092320 + 0x80 · n).
const fn darkening_part(n: u32, record: u32, x: u32, z: u32) -> PartDef {
    let update = Update::Bjyt(PartKind::Darkening(n as usize));
    part((0x1000_15b0, 0x1009_2320 + 0x80 * n), record, [x, 0xc2f4_0000, z, ONE], [0, 0, 0, 1], 0, update)
}

/// 0376 (bodies of actors 0 and 0x17): no schedule on bit 0; on bits 1 (eight entries), 2 and 3 (one each) and 4
/// (eight), the end on bit 5. Its first pool is a whole megabyte. Neither its run nor its draw waits for a ticking
/// frame.
static FILE_376: File = File {
    magic: 376,
    data: Layout {
        oef2: 0x1000_6020,
        table: 0x1009_14f0,
        work: super::driver::BIT_PARTS_WORK,
        work_size: 0x10_0000,
    },
    layout: layout_of(
        false,
        &[(0, 0), (0x1009_1bd0, 8), (0x1009_1498, 1), (0x1009_1460, 1), (0x1009_1b10, 8)],
        5,
        &[
            part(
                (0x1000_2290, 0x1009_2010),
                0,
                [0xc323_b863, 0xc284_0000, 0xc23f_3bda, ONE],
                [0, 0, 0, 1],
                0x3e97_4ba5,
                Update::UntilDone,
            ),
            part(
                (0x1000_1a00, 0x1009_2830),
                11,
                [0xc1fd_c318, 0xc28a_0000, 0xc267_3bda, ONE],
                [0, 0xffff_cc00, 0, 1],
                0x3d8e_5365,
                Update::UntilDone,
            ),
            part(
                (0x1000_18e0, 0x1009_2090),
                6,
                [0xc1ed_c318, 0xc324_0000, 0x41a1_884c, ONE],
                [0, 0, 0, 1],
                0x3e20_403a,
                Update::UntilDone,
            ),
            darkening_part(0, 7, 0xc214_39ae, 0x425d_ac50),
            darkening_part(1, 8, 0x4253_c651, 0x42d8_d628),
            darkening_part(2, 9, 0x4233_c651, 0x4255_ac50),
            darkening_part(3, 7, 0x421f_c651, 0x42fa_d628),
            part(
                (0x1000_21f0, 0x1009_22a0),
                1,
                [0xc349_b863, 0xc270_0000, 0xc2af_9ded, ONE],
                [0, 0, 0, 1],
                0x3e97_4ba5,
                Update::UntilDone,
            ),
            part(
                (0x1000_1ff0, 0x1009_21a0),
                5,
                [0xc1e8_0000, 0xc2f2_0000, 0xc0c0_0000, 0],
                [0, 0, 0, 1],
                0x3cff_2cd1,
                Update::UntilDone,
            ),
            part(
                (0x1000_2090, 0x1009_2630),
                2,
                [0xc33d_b863, 0xc284_0000, 0xc1b6_77b4, ONE],
                [0, 0, 0, 1],
                0x3e97_4ba5,
                Update::UntilDone,
            ),
            part(
                (0x1000_2090, 0x1009_26b0),
                3,
                [0xc2ef_70c6, 0xc228_0000, 0x41d1_884c, ONE],
                [0, 0, 0, 1],
                0x3f14_9b95,
                Update::UntilDone,
            ),
            part(
                (0x1000_2090, 0x1009_2730),
                4,
                [0xc32f_b863, 0xc286_0000, 0x4240_c426, ONE],
                [0, 0, 0, 1],
                0x3f14_9b95,
                Update::UntilDone,
            ),
            part(
                (0x1000_13e0, 0x1009_2220),
                12,
                [0, 0, 0, ONE],
                [0x4000, 0x6000, 0, 1],
                0x3d8c_47a1,
                Update::Bjyt(PartKind::OnElementTwice { body: 1, element: 0xb }),
            ),
            part(
                (0x1000_1170, 0x1009_2520),
                15,
                [0xc31b_0a62, 0xc2f2_25dc, 0x4312_0b44, 0],
                [0, 0x7183, 0, 1],
                0x3de2_49a1,
                // (10091440, 10091450.)
                Update::Bjyt(PartKind::Along([
                    [0xc31d_b4c8, 0xc2f1_f2a9, 0x4312_deeb, 0],
                    [0xc322_bb1b, 0xc2f1_bf76, 0x4319_90d3, 0],
                ])),
            ),
            part(
                (0x1000_1170, 0x1009_25a0),
                16,
                [0xc31f_7ff6, 0xc2f2_02cc, 0x4309_5152, 0],
                [0, 0x6a24, 0, 1],
                0x3dcd_99cc,
                // (10091478, 10091488.)
                Update::Bjyt(PartKind::Along([
                    [0xc320_e47f, 0xc2f2_a835, 0x430b_2340, 0],
                    [0xc326_4d6d, 0xc2f2_5d61, 0x4312_5148, 0],
                ])),
            ),
            part(
                (0x1000_1000, 0x1009_27b0),
                13,
                [0xc31f_1588, 0xc2f0_749a, 0x4315_bb2b, 0],
                [0, 0x60d0, 0, 1],
                0x3e6e_4580,
                Update::UntilDone,
            ),
        ],
    ),
    actors: &[0, 0x17],
    pools: &[100, 100],
    jobs: &[(0x1000_1f20, 0x1009_2c40, Own::BubbleTrail), (0x1000_1d00, 0x1009_2c9c, Own::Bubbles)],
};

static FILES: [&File; 3] = [&FILE_370, &FILE_371, &FILE_376];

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
/// The tables the sprites' alpha is read from by their frames left (backwards from here): 0371's, 0376's.
const DUST_ALPHAS: u32 = 0x1006_5c10;
const BUBBLE_ALPHAS: u32 = 0x1009_1b10;
/// 0376's schedule of bit 1 and of bit 4, whose frames its jobs read (10092d20, 10092e40).
const TRAIL_SCHEDULE: usize = 1;
const LATE_SCHEDULE: usize = 4;

/// A number of the master generator in 0–1 (its low 15 bits over 32767).
fn unit(h: &mut Host) -> f32 {
    (h.master_random() & 0x7fff) as f32 / 32767.0
}

/// One within ±`spread`.
fn around(h: &mut Host, spread: f32) -> f32 {
    (unit(h) - 0.5) * 2.0 * spread
}

/// What 0376's darkening parts' models are tinted by `age` updates after the part's start (10001780).
fn darkening(age: i32) -> i32 {
    let over = 0x20i32.wrapping_sub(age);
    if over < 0 { over.wrapping_mul(10).max(-0x3c) } else { 0 }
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
            ages: [0; 4],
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

    /// A part started by its file's start function: what the start sets beside the placing.
    pub(super) fn bjyt_part_start(
        &mut self,
        b: &mut BitParts,
        kind: PartKind,
        part: &mut Part,
        h: &mut Host,
    ) {
        if let PartKind::Darkening(n) = kind {
            b.bjyt.ages[n] = 0;
            let size = unit(h) * 0.03 + 0.07;
            part.place[8..11].copy_from_slice(&[size; 3]);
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
        let late = b.schedules.get(LATE_SCHEDULE).map_or(0, |s| s.frame);
        match kind {
            PartKind::OnElement { body, element } | PartKind::OnElementTwice { body, element } => {
                let at = self.bjyt_element(b, h, body, element);
                part.place[0..3].copy_from_slice(&at);
            }
            PartKind::Along([from, to]) => {
                let t = late.wrapping_sub(0x10a) as i32 as f32 / 51.0;
                for (k, p) in part.place.iter_mut().take(4).enumerate() {
                    let from = f32::from_bits(from[k]);
                    *p = from + (f32::from_bits(to[k]) - from) * t;
                }
            }
            PartKind::RestartUntilBit(_) | PartKind::Darkening(_) => {}
        }
        self.world = h.view;
        self.frame = place_frame(&part.place);
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        if let PartKind::OnElementTwice { .. } = kind {
            if (0xa8..=0xb1).contains(&late) {
                b.parts[k] = part;
                return true;
            }
            if late == 0xb2 {
                // (The part it was is not freed.)
                self.bjyt_restart(&mut part, 14, h);
                let size = f32::from_bits(0x3dfc_80ef);
                part.place[8..12].copy_from_slice(&[size, size, size, 1.0]);
            }
        }
        if let PartKind::Darkening(n) = kind {
            self.env.model_tint = darkening(b.bjyt.ages[n]);
            b.bjyt.ages[n] = b.bjyt.ages[n].wrapping_add(1);
        }
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        self.env.model_tint = 0;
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
            Own::Dust | Own::BubbleTrail => &[(0, 0)],
            Own::Bubbles => &[(1, 0)],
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
            Own::Bubbles => self.bubbles_update(b, h),
            Own::BubbleTrail => self.bubble_trail_update(b, h),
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
        self.sparks_step(&mut b.sparks, gravity);
        self.sparks_draw(&mut b.sparks, h);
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
        // 100011a0 draws a sprite turned on z, size 0.1875. No volume for the brown cloud was found.
        log_flat_spray();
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

    /// 10001aa0: a bubble within ±5 of `at`, moving up to 0.3 a frame, 1 to 1.5 in size, for 32 frames.
    fn bubble_spawn<'a>(
        &self,
        b: &'a mut BitParts,
        pool: usize,
        at: [f32; 3],
        h: &mut Host,
    ) -> Option<&'a mut Spark> {
        let shape = b.bjyt.pools[pool].shape;
        let s = self.bjyt_take(b, pool, shape)?;
        s.left = 0x20;
        for (p, at) in s.place.iter_mut().zip(at) {
            *p = around(h, 5.0) + at;
        }
        for v in &mut s.velocity[0..3] {
            *v = around(h, 0.3);
        }
        s.size = unit(h) * 0.5 + 1.0;
        s.colour = [0x12, 0x13, 0x10];
        Some(s)
    }

    /// 10001d00: at element 0x85 of actor 0's body, while schedule 4 is before its frame 100, a bubble of half
    /// the size within ±2, lighter; every bubble's alpha by the table; the pool's step and draw.
    fn bubbles_update(&mut self, b: &mut BitParts, h: &mut Host) {
        let at = self.bjyt_element(b, h, 0, 0x85);
        if b.schedules[LATE_SCHEDULE].frame < 100 {
            // (The original writes through a null sprite when the pool is full: 100 never are, at one a frame for 32.)
            if let Some(s) = self.bubble_spawn(b, 1, at, h) {
                s.size *= 0.5;
                for (p, at) in s.place.iter_mut().zip(at) {
                    *p = around(h, 2.0) + at;
                }
                s.colour = [0x46, 0x50, 0x5a];
            }
        }
        self.bjyt_alphas(b, 1, BUBBLE_ALPHAS, 0.039_062_5);
        self.bjyt_pool_frame(b, 1, None, h);
    }

    /// 10001f20: at element 10 of actor 0x17's body, every fifth frame of schedule 1 before its frame 0x235, a
    /// bubble; their alpha by the table; the pool's step and draw.
    fn bubble_trail_update(&mut self, b: &mut BitParts, h: &mut Host) {
        let at = self.bjyt_element(b, h, 1, 10);
        let frame = b.schedules[TRAIL_SCHEDULE].frame;
        if frame < 0x235 && frame.is_multiple_of(5) {
            self.bubble_spawn(b, 0, at, h);
        }
        self.bjyt_alphas(b, 0, BUBBLE_ALPHAS, 1.0);
        self.bjyt_pool_frame(b, 0, None, h);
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

    #[test]
    fn effect_376_schedules_run_every_part_once() {
        let Some(e) = load(376) else { return };
        let all = entries(&e);
        assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [0, 8, 1, 1, 8]);
        let mut parts: Vec<_> = all
            .iter()
            .flatten()
            .filter_map(|x| match x.2 {
                Job::Part(p) => Some(p),
                _ => None,
            })
            .collect();
        parts.sort_unstable();
        assert_eq!(parts, (0..16).collect::<Vec<_>>());
        assert_eq!(all[1][1], (0x104, 0x8c, Job::Bjyt(Own::BubbleTrail)));
        assert_eq!(all[4][3], (0, 0x84, Job::Bjyt(Own::Bubbles)));
    }

    /// The tints the file's own code gave run offline (0xe58: 0 for 33 updates, then ten less each to −60).
    #[test]
    fn darkening_parts_darken_after_their_33rd_update() {
        let got: Vec<_> = (31..41).map(darkening).collect();
        assert_eq!(got, [0, 0, -10, -20, -30, -40, -50, -60, -60, -60]);
    }
}
