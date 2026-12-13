//! The event effects bjyt0200 (Baaj) starts: 374 (the fall into the water, on the Ego toolkit, [`super::ego`]).
//! Trace: re/spec/event-effects.md.

use super::ego::{Class, Ctx};
use super::relocate;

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

#[cfg(test)]
mod tests {
    use super::super::driver::{Effect, Host};
    use super::*;

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).ok()?;
        let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file)?)?;
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        Some(e)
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
}
