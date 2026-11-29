//! The Ego-toolkit files' own code (each file's start, ready sequence, draw and task jobs), on [`super::ego`].

use super::ego::{Class, Ctx, W};
use super::relocate;

/// The toolkit entries every file shares the shape of.
impl Ctx<'_, '_, '_> {
    /// The task tag: its head item alone, the tag done (+0x10 bit 0) until a task is added.
    fn tag_init(&mut self) {
        let tag = self.eg.layout.file.tag;
        let head = tag + 4;
        let (d_tag, d_item) = (self.descriptor(Class::TaskTag), self.descriptor(Class::ListItm));
        self.set_u32(tag, d_tag);
        self.set_u32(head, d_item);
        self.set_u32(head + 4, head);
        self.set_u32(head + 8, head);
        self.set_u32(tag + 0x10, 1);
    }

    /// A task (an EgoTask object at `t`) put first in the tag's list: its job `job` with its data `data`.
    fn task_add(&mut self, t: u32, job: u32, data: u32) {
        let tag = self.eg.layout.file.tag;
        let head = tag + 4;
        let first = self.u32(head + 8);
        let d = self.descriptor(Class::Task);
        self.set_u32(t, d);
        self.set_u32(t + 8, first);
        self.set_u32(t + 0x10, job);
        self.set_u32(t + 0x14, data);
        self.set_u32(t + 4, head);
        self.set_u32(first + 4, t);
        let f = self.u32(tag + 0x10) & !1;
        self.set_u32(tag + 0x10, f);
        self.set_u32(head + 8, t);
    }

    /// The node roots: EgoCtrl objects with no parent (`held`: they stop while the frames are held).
    fn root_init(&mut self, n: u32, held: bool) {
        self.node_init(n, Class::Ctrl, 0);
        self.set_u8(n + 0x1b, u8::from(held));
    }

    /// A vector node with a value.
    fn vec_init(&mut self, n: u32, class: Class, parent: u32, v: [f32; 4]) {
        self.node_init(n, class, parent);
        self.set_vec(n + 0x1c, v);
    }

    /// EgoStdMat's construction (10005ba0): its parent matrix, place, angle and scale nodes, order 0.
    fn std_mat_init(&mut self, n: u32, parent: u32, parent_mat: u32, place: u32, angles: u32, scale: u32) {
        self.node_init(n, Class::StdMat, parent);
        self.set_u32(n + 0x13c, place);
        self.set_u32(n + 0x144, angles);
        self.set_u32(n + 0x140, scale);
        self.set_u32(n + 0x128, parent_mat);
        self.set_u8(n + 0x148, 0);
    }

    /// The file's OEF2, its particle group (kind 8 entry `group`) bound to the program table with the own flag
    /// up, the environment over the heap; its textures and sounds cued, the stream cue (kind 6 entry `stream`).
    fn file_init(&mut self) -> u32 {
        let f = self.eg.layout.file;
        let (group, stream) = (f.group, f.stream);
        relocate::oef2_set(&mut self.e.space, f.oef2);
        let g = relocate::oef2_get(&self.e.space, f.oef2, 8, group);
        relocate::bind(&mut self.e.space, g, f.table);
        let lists = [self.u32(g + 0x14), self.u32(g + 0x18), self.u32(g + 0x1c)];
        for (k, v) in lists.iter().enumerate() {
            self.set_u32(f.env + 0x20 + 4 * k as u32, *v);
        }
        self.e.env = super::Env::new(&mut self.e.space, g, lists, f.heap, f.heap_size);
        self.set_u32(f.env + 0x14, 0);
        log::trace!("Ego effect {}: its textures (7e4830) are the renderer's", self.e.magic);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.sounds_cue(f.oef2, 0, 1000);
        }
        if stream != u32::MAX {
            let s = relocate::oef2_get(&self.e.space, f.oef2, 6, stream);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.sound_stream(s, 0);
            }
        }
        g
    }

    /// The ready sequence (the run entry): the effect system free (0x384), the textures in (0x4e4), the sounds
    /// in (0x894) then MsEffectReady(id, `n`), and the motion level above 0 (0x38c).
    fn ready_run(&mut self, n: i32) {
        let f = self.eg.layout.file;
        let id = self.u32(f.id);
        loop {
            let state = self.u32(f.state);
            if state > 3 {
                return;
            }
            match state {
                0 => {
                    if self.h.api.as_deref().is_some_and(|x| x.busy()) {
                        return;
                    }
                }
                1 => log::trace!("Ego effect {}: its palettes (0x4e4) are the renderer's", self.e.magic),
                2 => {
                    if self.h.api.as_deref().is_some_and(|x| x.sounds_loading()) {
                        return;
                    }
                    if let Some(api) = self.h.api.as_deref_mut() {
                        api.effect_ready(id, n);
                    }
                }
                _ => {
                    if self.h.api.as_deref().map_or(0, |x| x.motion_level(id)) < 1 {
                        return;
                    }
                    self.set_u32(f.state, 4);
                    return;
                }
            }
            self.set_u32(f.state, state + 1);
        }
    }

    /// The camera matrices (100063c0): the screen and view kept, the runtime's world = the view; the frames held
    /// (and the runtime paused) while the engine's do not run (0x3f4 0).
    fn camera_matrices(&mut self) {
        let f = self.eg.layout.file;
        let (screen, view) = (self.h.screen, self.h.view);
        self.set_mat(f.screen, &screen);
        self.set_mat(f.view, &view);
        self.set_mat(f.view_copy, &view);
        self.e.world = view;
        let held = !self.h.ticking;
        *self.h.paused = held;
        self.set_u32(f.held, u32::from(held));
    }

    /// The draw entry: past the ready sequence, the camera matrices, the frame count, the tasks, the parts'
    /// matrix and the two roots; the effect done once no task and no part (root 1's children) is left.
    fn ego_draw_pass(&mut self) {
        let f = self.eg.layout.file;
        if self.u32(f.state) < 4 {
            return;
        }
        self.camera_matrices();
        let frame = self.u8(f.frame).wrapping_add(1);
        self.set_u8(f.frame, frame);
        self.task_tag_run(f.tag);
        for n in [f.parts_mat, f.roots[0], f.roots[1]] {
            let mut w = W { node: n, frame, ran: false };
            self.run(&mut w);
        }
        if self.u32(f.tag + 0x10) & 1 != 0 && self.u16(f.roots[1] + 0x18) == 0 {
            let id = self.u32(f.id);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.effect_done(id);
            }
        }
    }

    /// The parts' matrix (10006180): an EgoStdMat at (0, 0, 0, 1), no turn, scale 1.
    fn parts_mat_init(&mut self, place: u32, angles: u32, scale: u32) {
        let pm = self.eg.layout.file.parts_mat;
        self.vec_init(place, Class::Vec, 0, [0.0, 0.0, 0.0, 1.0]);
        self.node_init(angles, Class::IVec, 0);
        self.set_ints(angles + 0x1c, [0, 0, 0, self.u32(angles + 0x28)]);
        self.vec_init(scale, Class::Vec, 0, [1.0; 4]);
        self.std_mat_init(pm, 0, 0, place, angles, scale);
    }
}

// Fire (0076).

mod fire {
    /// The attacker, the targets (their count, their slots, their battle places), the attacker's ground.
    pub const ATTACKER: u32 = 0x102d_a614;
    pub const TARGET_COUNT: u32 = 0x102d_a610;
    pub const TARGETS: u32 = 0x102d_a6a0;
    pub const PLACES: u32 = 0x102d_a260;
    pub const GROUND: u32 = 0x102d_a1a0;
    /// The parts' matrix's place, angles and scale nodes.
    pub const PARTS_PLACE: u32 = 0x102d_a1e0;
    pub const PARTS_ANGLES: u32 = 0x102d_a620;
    pub const PARTS_SCALE: u32 = 0x102d_a220;
    /// The bursts' task (its object: +0x420 + i·0x2c the places, +0x4fc + i·0x2c the scales, +0x5ac + i·0x14c
    /// the matrices, +0x20 + i·0x100 the parts, +0xadc the time, +0xae0 the bursts made).
    pub const TASK: u32 = 0x1005_9590;
    pub const JOB: u32 = 0x1000_6470;
    /// The first target's character and its option point 0x11; the two sounds.
    pub const CHR: u32 = 0x102d_a360;
    pub const POINT: u32 = 0x1005_9a60;
    pub const SOUNDS: [u32; 2] = [0x102d_a5a0, 0x102d_a5d8];
    /// The bursts' times (four floats).
    pub const TIMES: u32 = 0x1000_9594;
    pub const GROUP: u32 = 0x1005_a134;
}

/// Fire's start (100069d0): the targets (100062c0), the parts' matrix, the task tag and the roots, the file,
/// then its set-up (10006800).
pub fn fire_start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    // 100062c0: the attacker (788de0: the id's low byte), the target list, each target's battle place (w 1),
    // the attacker's ground.
    let attacker = id & 0xff;
    c.set_u32(fire::ATTACKER, attacker);
    let list = c.h.api.as_deref_mut().map_or(Vec::new(), |x| x.target_list(id as u8));
    c.set_u32(fire::TARGET_COUNT, list.len() as u32);
    for (i, &t) in list.iter().enumerate() {
        c.set_u8(fire::TARGETS + i as u32, t);
    }
    for (i, &t) in list.iter().enumerate() {
        let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.home_place(t));
        let at = fire::PLACES + 0x10 * i as u32;
        c.set_vec(at, [p[0], p[1], p[2], 1.0]);
    }
    let g = c.h.api.as_deref().map_or(0.0, |x| match x.chr_handle(attacker as u8) {
        0 => 0.0,
        h => x.chr_ground(h),
    });
    c.set_f32(fire::GROUND, g);
    c.parts_mat_init(fire::PARTS_PLACE, fire::PARTS_ANGLES, fire::PARTS_SCALE);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    let group = c.file_init();
    c.set_u32(fire::GROUP, group);
    fire_setup(c);
}

/// Fire's set-up (10006800): the bursts' task, the first target's character, its option point 0x11, the two
/// sounds (OEF2 sounds 0 and 1 at that point, started at once).
fn fire_setup(c: &mut Ctx) {
    let f = c.eg.layout.file;
    c.task_add(fire::TASK, fire::JOB, fire::TASK);
    let first = u32::from(c.u8(fire::TARGETS));
    c.chr_init(fire::CHR, f.roots[0], first, 0);
    c.node_init(fire::POINT, Class::Vec, f.roots[0]);
    let h = c.u32(fire::CHR + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(fire::POINT + 0x1c, [p[0], p[1], p[2], 1.0]);
    for (i, &se) in fire::SOUNDS.iter().enumerate() {
        c.se_init(se, f.roots[0], f.parts_mat, fire::POINT, f.oef2, i as u32);
        let fl = c.u32(se + 0x2c) | 1;
        c.set_u32(se + 0x2c, fl);
        c.set_u32(se + 0x30, 0);
    }
    c.set_u32(fire::TASK + 0xadc, 0);
    c.set_u32(fire::TASK + 0xae0, 0);
}

/// Fire's ready sequence (10006b90, n 1).
pub fn fire_run(c: &mut Ctx) {
    c.ready_run(1);
}

/// Fire's draw (10006c50).
pub fn fire_draw(c: &mut Ctx) {
    c.ego_draw_pass();
}

/// Fire's task jobs.
pub fn fire_job(c: &mut Ctx, job: u32, task: u32, data: u32) {
    match job {
        fire::JOB => fire_bursts(c, task, data),
        _ => {
            let what = format!("Fire's task job {job:#x}");
            c.gap(&what);
        }
    }
}

/// 10006470: every 1/30 second a burst once the time passes its entry (four): its place at the option point
/// shaken (x, z ±4, y 2.5 down to −4.5), its scale (1, 1, 1, 0.9–1.5), its matrix under the parts' matrix and
/// part 0 of the group under root 2; the third and fourth bursts land the hits (0x3bc(attacker, −5, 0)); the
/// task ends after the fourth.
fn fire_bursts(c: &mut Ctx, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let t = c.f32(o + 0xadc) + 0.033_333_335;
    c.set_f32(o + 0xadc, t);
    let i = c.u32(o + 0xae0);
    if t < c.f32(fire::TIMES + 4 * i) {
        return;
    }
    if 1 < i as i32 {
        let attacker = c.u32(fire::ATTACKER) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
    }
    let place = o + (i + 0x18) * 0x2c;
    c.node_init(place, Class::Vec, f.roots[0]);
    let at = c.vec(fire::POINT + 0x1c);
    c.set_vec(place + 0x1c, at);
    let mut r = || c.h.api.as_deref_mut().map_or(0, |x| x.effect_random());
    let rf = |r: u32| f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000);
    let (a, b, d) = (rf(r()), rf(r()), rf(r()));
    let v = [
        ((a - 1.0) * 8.0 - 4.0) + at[0],
        (2.5 - (b - 1.0) * 7.0) + at[1],
        ((d - 1.0) * 8.0 - 4.0) + at[2],
        1.0,
    ];
    c.set_vec(place + 0x1c, v);
    let scale = o + (i + 0x1d) * 0x2c;
    c.node_init(scale, Class::Vec, f.roots[0]);
    let s = rf(c.h.api.as_deref_mut().map_or(0, |x| x.effect_random()));
    c.set_vec(scale + 0x1c, [1.0, 1.0, 1.0, (s - 1.0) * 0.6 + 0.9]);
    let m = o + 0x5ac + i * 0x14c;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, fire::PARTS_ANGLES, scale);
    let part = o + 0x20 + i * 0x100;
    let group = c.u32(fire::GROUP);
    c.part_init(part, f.roots[1], m, group, f.env, 0);
    let i = i + 1;
    c.set_u32(o + 0xae0, i);
    if 3 < i {
        c.item_remove(task);
    }
}
