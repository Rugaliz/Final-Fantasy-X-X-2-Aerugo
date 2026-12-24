//! The Ego-toolkit files' own code (each file's start, ready sequence, draw and task jobs), on [`super::ego`].

use super::ego::{Class, Ctx, W, add4, mat, sub4};
use super::relocate;

/// The toolkit entries every file shares the shape of.
impl Ctx<'_, '_, '_> {
    /// The task tag: its head item alone, the tag done (+0x10 bit 0) until a task is added.
    pub(super) fn tag_init(&mut self) {
        self.tag_init_at(self.eg.layout.file.tag);
    }

    /// A task tag of the file.
    pub(super) fn tag_init_at(&mut self, tag: u32) {
        let head = tag + 4;
        let (d_tag, d_item) = (self.descriptor(Class::TaskTag), self.descriptor(Class::ListItm));
        self.set_u32(tag, d_tag);
        self.set_u32(head, d_item);
        self.set_u32(head + 4, head);
        self.set_u32(head + 8, head);
        self.set_u32(tag + 0x10, 1);
    }

    /// A task (an EgoTask object at `t`) put first in the tag's list: its job `job` with its data `data`.
    pub(super) fn task_add(&mut self, t: u32, job: u32, data: u32) {
        self.task_add_to(self.eg.layout.file.tag, t, job, data);
    }

    /// The same in tag `tag`.
    pub(super) fn task_add_to(&mut self, tag: u32, t: u32, job: u32, data: u32) {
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
    pub(super) fn root_init(&mut self, n: u32, held: bool) {
        self.node_init(n, Class::Ctrl, 0);
        self.set_u8(n + 0x1b, u8::from(held));
    }

    /// A vector node with a value.
    pub(super) fn vec_init(&mut self, n: u32, class: Class, parent: u32, v: [f32; 4]) {
        self.node_init(n, class, parent);
        self.set_vec(n + 0x1c, v);
    }

    /// EgoStdMat's construction (10005ba0): its parent matrix, place, angle and scale nodes, order 0.
    pub(super) fn std_mat_init(
        &mut self,
        n: u32,
        parent: u32,
        parent_mat: u32,
        place: u32,
        angles: u32,
        scale: u32,
    ) {
        self.node_init(n, Class::StdMat, parent);
        self.set_u32(n + 0x13c, place);
        self.set_u32(n + 0x144, angles);
        self.set_u32(n + 0x140, scale);
        self.set_u32(n + 0x128, parent_mat);
        self.set_u8(n + 0x148, 0);
    }

    /// The file's OEF2, its particle group (kind 8 entry `group`) bound to the program table with the own flag
    /// up, the environment over the heap; its textures and sounds cued, the stream cue (kind 6 entry `stream`).
    /// The targets (100062c0): the attacker (788de0: the id's low byte), the target list, each target's battle
    /// place (w 1), the attacker's ground (0x484); then the parts' matrix.
    pub(super) fn targets_init(&mut self, id: u32) {
        let f = self.eg.layout.file;
        let attacker = id & 0xff;
        self.set_u32(f.attacker, attacker);
        let list = self.h.api.as_deref_mut().map_or(Vec::new(), |x| x.target_list(id as u8));
        self.set_u32(f.target_count, list.len() as u32);
        for (i, &t) in list.iter().enumerate() {
            self.set_u8(f.targets + i as u32, t);
        }
        for (i, &t) in list.iter().enumerate() {
            let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place(t));
            self.set_vec(f.places + 0x10 * i as u32, [p[0], p[1], p[2], 1.0]);
        }
        let g = self.h.api.as_deref().map_or(0.0, |x| match x.chr_handle(attacker as u8) {
            0 => 0.0,
            h => x.chr_ground(h),
        });
        self.set_f32(f.ground, g);
        self.parts_mat_init();
    }

    fn file_init(&mut self) -> u32 {
        self.file_init_for(1)
    }

    /// The same with its sounds cued in bank set `mask`.
    pub(super) fn file_init_for(&mut self, mask: u32) -> u32 {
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
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.e.space, f.oef2, 0, 1000), mask);
        }
        if stream != u32::MAX {
            let s = relocate::oef2_get(&self.e.space, f.oef2, 6, stream);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.sound_stream(super::sdk::EffectSound::of(&self.e.space, s), 0);
            }
        }
        self.eg.group = g;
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
    pub(super) fn camera_matrices(&mut self) {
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
        self.orgs_follow();
        if self.u32(f.tag + 0x10) & 1 != 0 && self.u16(f.roots[1] + 0x18) == 0 {
            let id = self.u32(f.id);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.effect_done(id);
            }
        }
    }

    /// Ch_SetOrgMatrix keeps a pointer into the file's memory: the bodies read the matrix as it now is.
    pub(super) fn orgs_follow(&mut self) {
        for (body, at) in self.eg.orgs.clone() {
            let m = self.mat(at);
            if let Some(api) = self.h.api.as_deref_mut() {
                api.set_org(body, Some(m));
            }
        }
    }

    /// The parts' matrix (10006180): an EgoStdMat at (0, 0, 0, 1), no turn, scale 1.
    pub(super) fn parts_mat_init(&mut self) {
        let f = self.eg.layout.file;
        let (pm, place, angles, scale) = (f.parts_mat, f.parts_place, f.parts_angles, f.parts_scale);
        self.vec_init(place, Class::Vec, 0, [0.0, 0.0, 0.0, 1.0]);
        self.node_init(angles, Class::IVec, 0);
        self.set_ints(angles + 0x1c, [0, 0, 0, self.u32(angles + 0x28)]);
        self.vec_init(scale, Class::Vec, 0, [1.0; 4]);
        self.std_mat_init(pm, 0, 0, place, angles, scale);
    }
}

// Fire (0076) and Blizzard (0077): the same code at each file's addresses.

mod fire {
    /// The bursts' job and their times (four floats), at the same place in both files.
    pub const JOB: u32 = 0x1000_6470;
    pub const TIMES: u32 = 0x1000_9594;

    /// A file's addresses: the bursts' task (its object: +0x420 + i·0x2c the places, +0x4fc + i·0x2c the scales,
    /// +0x5ac + i·0x14c the matrices, +0x20 + i·0x100 the parts, +0xadc the time, +0xae0 the bursts made), the first
    /// target's character, its option point 0x11, the two sounds.
    #[derive(Debug, Clone, Copy)]
    pub struct Addrs {
        pub task: u32,
        pub chr: u32,
        pub point: u32,
        pub sounds: [u32; 2],
    }

    pub fn addrs(magic: u32) -> Option<Addrs> {
        Some(match magic {
            76 => Addrs {
                task: 0x1005_9590,
                chr: 0x102d_a360,
                point: 0x1005_9a60,
                sounds: [0x102d_a5a0, 0x102d_a5d8],
            },
            77 => Addrs {
                task: 0x1005_9110,
                chr: 0x102d_9ee0,
                point: 0x1005_95e0,
                sounds: [0x102d_a120, 0x102d_a158],
            },
            _ => return None,
        })
    }
}

/// Fire's start (100069d0): the targets (100062c0), the task tag and the roots, the file, then its set-up
/// (10006800).
pub fn fire_start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    c.file_init();
    match c.eg.layout.dll {
        super::ego::Dll::Strike => strike_setup(c),
        _ => fire_setup(c),
    }
}

/// Fire's set-up (10006800): the bursts' task, the first target's character, its option point 0x11, the two
/// sounds (OEF2 sounds 0 and 1 at that point, started at once).
fn fire_setup(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let Some(a) = fire::addrs(c.eg.layout.magic) else { return };
    c.task_add(a.task, fire::JOB, a.task);
    let first = u32::from(c.u8(f.targets));
    c.chr_init(a.chr, f.roots[0], first, 0);
    c.node_init(a.point, Class::Vec, f.roots[0]);
    let h = c.u32(a.chr + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(a.point + 0x1c, [p[0], p[1], p[2], 1.0]);
    for (i, &se) in a.sounds.iter().enumerate() {
        c.se_init(se, f.roots[0], f.parts_mat, a.point, f.oef2, i as u32);
        let fl = c.u32(se + 0x2c) | 1;
        c.set_u32(se + 0x2c, fl);
        c.set_u32(se + 0x30, 0);
    }
    c.set_u32(a.task + 0xadc, 0);
    c.set_u32(a.task + 0xae0, 0);
}

/// Thunder and Water: their one job.
const STRIKE_JOB: u32 = 0x1000_6470;

/// Thunder's and Water's values: when their hits land (seconds), their part's scale, and whether a target on the
/// ground is struck at its ground (Water).
fn strike_values(magic: u32) -> (f32, f32, bool) {
    match magic {
        78 | 79 => (0.12, 0.2, false),
        m => (0.5, 1.1, m == 80),
    }
}

/// Their set-up: the task (its part at +0x20, its scale at +0x120, its place at +0x14c, its matrix at +0x178, its
/// time at +0x2c4), the first target's character, the part at its option point 0x11 — or, for Water on the ground,
/// 0.2 over it — and the two sounds, started at once.
fn strike_setup(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let (_, size, grounded) = strike_values(c.eg.layout.magic);
    let task = f.held + 0x10;
    c.task_add(task, STRIKE_JOB, task);
    c.set_u32(task + 0x2c8, 0);
    c.set_u32(task + 0x2c4, 0);
    let first = u32::from(c.u8(f.targets));
    let chr = f.parts_mat - 0xa0;
    c.chr_init(chr, f.roots[0], first, 0);
    let (part, scale, place, mat) = (task + 0x20, task + 0x120, task + 0x14c, task + 0x178);
    c.node_init(place, Class::Vec, f.roots[0]);
    c.node_init(scale, Class::Vec, f.roots[0]);
    c.set_vec(scale + 0x1c, [1.0, 1.0, 1.0, size]);
    c.std_mat_init(mat, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    let h = c.u32(chr + 0x54);
    let at = c.h.api.as_deref().map_or([0.0; 4], |api| {
        let p = api.chr_point(h, 0x11);
        let slot = first as u8;
        let floats = matches!(api.chr_id(slot), 0x1071 | 0x1081 | 0x1083 | 0x1088 | 0x1089 | 0x108a | 0x108c);
        let y = if grounded && !floats && api.height_mode(slot) == 0 {
            (f64::from(api.chr_ground(h)) - f64::from(0.2f32)) as f32
        } else {
            p[1]
        };
        [p[0], y, p[2], 1.0]
    });
    c.set_vec(place + 0x1c, at);
    let group = c.eg.group;
    c.part_init(part, f.roots[1], mat, group, f.env, 0);
    for (i, se) in [f.tag + 0x40, f.tag + 0x78].into_iter().enumerate() {
        c.se_init(se, f.roots[0], mat, f.parts_place, f.oef2, i as u32);
        let fl = c.u32(se + 0x2c) | 1;
        c.set_u32(se + 0x2c, fl);
        c.set_u32(se + 0x30, 0);
    }
}

/// Their job: the hits once their time is reached; then the task ends.
fn strike(c: &mut Ctx, task: u32, o: u32) {
    let t = c.f32(o + 0x2c4) + 0.033_333_335;
    c.set_f32(o + 0x2c4, t);
    if c.u16(o + 0x2c8) == 0 && strike_values(c.eg.layout.magic).0 <= t {
        let attacker = c.u32(c.eg.layout.file.attacker) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
        c.item_remove(task);
    }
}

// The elemental items and the -ra spells' files (0082, 0083, 0086 to 0091, 0094 to 0097): one part at the first
// target, two sounds and the scene's colour down and back.

/// The two files with later parts: 0094 and 0095 (their objects hold three parts each).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Later {
    No,
    /// 0082: at the hit, over a target on the ground, a part (record 0) 0.4 over the ground.
    Ground,
    /// 0094: at its time a part (record 2) `[ground, air]` under the first one's place, at 1.9 s one (record 1) 50 over it;
    /// their scales.
    Shared {
        below: [f32; 2],
        scales: [f32; 2],
    },
    /// 0095: the same from the option point as it now is: (record 0) 10 under, (record 2) 50 over it.
    Fresh {
        below: f32,
        scale: f32,
    },
}

/// One file's values.
#[derive(Debug, Clone, Copy)]
struct Element {
    /// When the hits land and when it ends (seconds).
    hit: f32,
    end: f32,
    /// The first part's record and scale (`[on the ground, in the air]`).
    record: [u32; 2],
    scale: [f32; 2],
    /// Its place over the ground for a target on it (else its option point 0x11).
    over_ground: bool,
    /// The scene's colours at their lowest: the first of each four, the others.
    dim: [f32; 2],
    /// The place node before the scale node in the object.
    place_first: bool,
    /// The sounds: how many, at the matrix of the target (else the part's own), their vector (the part's place, else
    /// the file's origin), and when the first starts (0: at once).
    sounds: u32,
    at_target: bool,
    at_place: bool,
    first_sound: f32,
    later: Later,
}

fn element_values(magic: u32) -> Option<Element> {
    let third = 0.333_333_34;
    let base = Element {
        hit: 0.25,
        end: 1.0,
        record: [0, 0],
        scale: [1.0, 1.0],
        over_ground: false,
        dim: [0.5, 0.5],
        place_first: false,
        sounds: 2,
        at_target: false,
        at_place: false,
        first_sound: 0.0,
        later: Later::No,
    };
    Some(match magic {
        82 => Element { record: [1, 2], at_target: true, later: Later::Ground, ..base },
        83 => Element { record: [3, 3], at_target: true, ..base },
        86 | 87 => Element { hit: 0.15, scale: [0.9, 0.9], ..base },
        88 => Element { hit: 0.5, record: [0, 1], scale: [1.1, 1.1], over_ground: true, sounds: 1, ..base },
        89 => Element { hit: 0.5, scale: [1.1, 1.1], sounds: 1, ..base },
        90 | 91 => Element {
            hit: 0.8,
            end: 2.0,
            scale: [0.9, 0.9],
            dim: [0.5, third],
            place_first: true,
            at_place: true,
            first_sound: if magic == 90 { 0.1 } else { 0.0 },
            ..base
        },
        94 => Element {
            hit: 1.0,
            end: 2.0,
            record: [0, 3],
            scale: [f32::from_bits(0x3e75_c290), f32::from_bits(0x3f75_c290)],
            over_ground: true,
            dim: [third, third],
            later: Later::Shared {
                below: [4.0, 20.0],
                scales: [f32::from_bits(0x3e93_74bd), f32::from_bits(0x3e23_d70b)],
            },
            ..base
        },
        95 => Element {
            hit: 1.35,
            end: 2.0,
            record: [1, 1],
            scale: [0.8, 0.8],
            dim: [third, third],
            later: Later::Fresh { below: 10.0, scale: 0.8 },
            ..base
        },
        96 => Element {
            hit: 0.95,
            end: 2.0,
            record: [0, 1],
            over_ground: true,
            dim: [third, third],
            place_first: true,
            ..base
        },
        97 => Element { hit: 0.95, end: 2.0, dim: [third, third], place_first: true, ..base },
        _ => return None,
    })
}

/// The files [`Element`] ports.
pub fn is_element(magic: u32) -> bool {
    element_values(magic).is_some()
}

/// Their one job's marker (its address differs by file).
const ELEMENT_JOB: u32 = 0x1000_66c0;
/// 0082's job for a target on the ground.
const ELEMENT_GROUND_JOB: u32 = 0x1000_69d0;

/// A file's addresses: the task's object (its part at +0x20, then one or two more, the place and scale nodes, the
/// matrices, the time and the state), and what lies beside the parts' matrix.
struct ElementAt {
    task: u32,
    chr: u32,
    colour: u32,
    place: u32,
    scale: u32,
    mat: u32,
    time: u32,
    state: u32,
    /// The target's place, angles and scale, and its matrix.
    target_place: u32,
    target_angles: u32,
    target_scale: u32,
    target_mat: u32,
}

fn element_at(c: &Ctx, v: &Element) -> ElementAt {
    let f = c.eg.layout.file;
    let task = f.held + 0x10;
    let (place, scale, mat, time, state) = match v.later {
        Later::Ground => (0x220, 0x278, 0x2d0, 0x568, 0x56c),
        Later::Shared { .. } => (0x378, 0x3a4, 0x428, 0x80c, 0x814),
        Later::Fresh { .. } => (0x378, 0x3a4, 0x428, 0x80c, 0x810),
        Later::No if v.place_first => (0x120, 0x14c, 0x178, 0x2c4, 0x2c8),
        Later::No => (0x14c, 0x120, 0x178, 0x2c4, 0x2c8),
    };
    ElementAt {
        task,
        chr: f.parts_mat - 0x160,
        colour: f.parts_mat - 0xc0,
        place: task + place,
        scale: task + scale,
        mat: task + mat,
        time: task + time,
        state: task + state,
        target_place: f.view - 0x40,
        target_angles: f.parts_place + 0x40,
        target_scale: f.parts_angles - 0x40,
        target_mat: f.parts_mat - 0x4a0,
    }
}

/// The first target stands on the ground: not one of the bodies that float, not in the air (0x858 0).
fn on_the_ground(c: &Ctx, slot: u8) -> bool {
    c.h.api.as_deref().is_some_and(|x| {
        !matches!(x.chr_id(slot), 0x1071 | 0x1081 | 0x1083 | 0x1088 | 0x1089 | 0x108a | 0x108c)
            && x.height_mode(slot) == 0
    })
}

/// Their start (10006c50 in 0083): the targets, the task tag and the roots; the first target's place, angles, scale and
/// matrix (0090: its angles alone); the file; the set-up.
pub fn element_start(c: &mut Ctx, id: u32) {
    let Some(v) = element_values(c.eg.layout.magic) else { return };
    let f = c.eg.layout.file;
    let a = element_at(c, &v);
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    let slot = c.u8(f.targets);
    if c.eg.layout.magic == 90 {
        c.node_init(a.target_angles, Class::ChrAng, f.roots[0]);
        c.set_ints(a.target_angles + 0x1c, [0, 0, 0, c.u32(a.target_angles + 0x28)]);
        c.set_u32(a.target_angles + 0x2c, 0);
        c.set_u8(a.target_angles + 0x30, slot);
    } else {
        c.node_init(a.target_place, Class::ChrPos, f.roots[0]);
        c.set_f32(a.target_place + 0x28, 1.0);
        c.set_u8(a.target_place + 0x2d, 0);
        c.set_u8(a.target_place + 0x2c, slot);
        chr_angles_scale(c, a.target_angles, a.target_scale, slot);
        c.std_mat_init(
            a.target_mat,
            f.roots[0],
            f.parts_mat,
            a.target_place,
            a.target_angles,
            a.target_scale,
        );
    }
    c.file_init();
    element_setup(c, &v);
}

/// Their set-up (10006860 in 0083): the task, the target's character, the part's place (its option point 0x11, or 0.2
/// over the ground), scale and matrix (turned as the target), the part, the sounds, the scene's colours down (0.1 a
/// frame).
fn element_setup(c: &mut Ctx, v: &Element) {
    let f = c.eg.layout.file;
    let a = element_at(c, v);
    let slot = c.u8(f.targets);
    let ground = on_the_ground(c, slot);
    let job = if ground && v.later == Later::Ground { ELEMENT_GROUND_JOB } else { ELEMENT_JOB };
    c.task_add(a.task, job, a.task);
    c.set_u16(a.state, 0);
    c.set_f32(a.time, 0.0);
    c.chr_init(a.chr, f.roots[0], u32::from(slot), 0);
    let k = usize::from(!ground);
    c.node_init(a.place, Class::Vec, f.roots[0]);
    c.vec_init(a.scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, v.scale[k]]);
    c.std_mat_init(a.mat, f.roots[0], f.parts_mat, a.place, a.target_angles, a.scale);
    let mut at = element_point(c, a.chr);
    if v.over_ground && ground {
        at[1] = element_ground(c, a.chr) - 0.2;
    }
    c.set_vec(a.place + 0x1c, at);
    if let Later::Shared { .. } = v.later {
        c.set_f32(a.task + 0x810, if ground { 1.0 } else { 1.3 });
    }
    let group = c.eg.group;
    c.part_init(a.task + 0x20, f.roots[1], a.mat, group, f.env, v.record[k]);
    let mat = if v.at_target { a.target_mat } else { a.mat };
    let vec = if v.at_place { a.place } else { f.parts_place };
    for i in 0..v.sounds {
        let se = f.tag + 0x40 + 0x38 * i;
        c.se_init(se, f.roots[0], mat, vec, f.oef2, i);
        if i != 0 || v.first_sound == 0.0 {
            element_sound(c, se);
        }
    }
    c.colour_init(a.colour, f.roots[1]);
    element_colours(c, a.colour, v.dim);
    c.colour_ramp(a.colour, 0.1);
}

fn element_point(c: &Ctx, chr: u32) -> [f32; 4] {
    let h = c.u32(chr + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    [p[0], p[1], p[2], 1.0]
}

fn element_ground(c: &Ctx, chr: u32) -> f32 {
    let h = c.u32(chr + 0x54);
    c.h.api.as_deref().map_or(0.0, |x| x.chr_ground(h))
}

/// A sound started at once.
fn element_sound(c: &mut Ctx, se: u32) {
    let flags = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, flags);
    c.set_u32(se + 0x30, 0);
}

/// The colours a ramp goes to: the first of each four, the others.
fn element_colours(c: &mut Ctx, colour: u32, to: [f32; 2]) {
    for k in 0..3 {
        c.set_f32(colour + 0x2c + 4 * k, to[usize::from(k != 0)]);
    }
    for k in 0..4 {
        c.set_f32(colour + 0x5c + 4 * k, to[usize::from(k != 0)]);
    }
}

/// A later part (`n` 1 or 2): its place, scale and matrix nodes, its record.
fn element_part(c: &mut Ctx, a: &ElementAt, nodes: [u32; 3], n: u32, at: [f32; 4], size: f32, record: u32) {
    let f = c.eg.layout.file;
    let [place, scale, mat] = nodes.map(|o| a.task + o);
    c.vec_init(place, Class::Vec, f.roots[0], at);
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
    c.std_mat_init(mat, f.roots[0], f.parts_mat, place, a.target_angles, scale);
    let group = c.eg.group;
    c.part_init(a.task + 0x20 + 0x100 * n, f.roots[1], mat, group, f.env, record);
}

/// Their job (100066c0 in 0083): the hits at their time (0094, 0095 and 0082 on the ground with a further part), 0094's and
/// 0095's third part at 1.9 s, and at the end the colours back (0.05 a frame, to 1) and the task out. One state a frame.
fn element(c: &mut Ctx, v: &Element, job: u32, task: u32) {
    let a = element_at(c, v);
    let t = c.f32(a.time) + 0.033_333_335;
    c.set_f32(a.time, t);
    let state = c.u16(a.state);
    let next = |c: &mut Ctx| c.set_u16(a.state, state + 1);
    let third = matches!(v.later, Later::Shared { .. } | Later::Fresh { .. });
    let waits_for_sound = v.first_sound != 0.0;
    let (hits, last) = match (waits_for_sound, third) {
        (true, _) => (1, 2),
        (_, true) => (0, 2),
        _ => (0, 1),
    };
    if waits_for_sound && state == 0 {
        if v.first_sound <= t {
            element_sound(c, c.eg.layout.file.tag + 0x40);
            next(c);
        }
    } else if state == hits {
        let when = if let Later::Shared { .. } = v.later { c.f32(a.task + 0x810) } else { v.hit };
        if when <= t {
            element_hit(c, v, &a, job);
            next(c);
        }
    } else if third && state == 1 {
        if 1.9 <= t {
            let nodes = [0x320, 0x3fc, 0x6c0];
            match v.later {
                Later::Shared { scales, .. } => {
                    let mut at = c.vec(a.place + 0x1c);
                    at[1] -= 50.0;
                    element_part(c, &a, nodes, 2, at, scales[1], 1);
                }
                Later::Fresh { scale, .. } => {
                    let mut at = element_point(c, a.chr);
                    at[1] -= 50.0;
                    element_part(c, &a, nodes, 2, at, scale, 2);
                }
                _ => {}
            }
            next(c);
        }
    } else if state == last && v.end <= t {
        element_colours(c, a.colour, [1.0, 1.0]);
        c.colour_ramp_end(a.colour, 0.05, 1.0);
        c.item_remove(task);
    }
}

/// The hits (0x3bc(attacker, −5, 0)), after the part that comes with them.
fn element_hit(c: &mut Ctx, v: &Element, a: &ElementAt, job: u32) {
    let f = c.eg.layout.file;
    let ground = on_the_ground(c, c.u8(f.targets));
    match v.later {
        Later::No => {}
        Later::Ground => {
            if job == ELEMENT_GROUND_JOB {
                let mut at = element_point(c, a.chr);
                at[1] = element_ground(c, a.chr) - 0.4;
                element_part(c, a, [0x24c, 0x2a4, 0x41c], 1, at, 1.0, 0);
            }
        }
        Later::Shared { below, scales } => {
            let mut at = c.vec(a.place + 0x1c);
            at[1] += below[usize::from(!ground)];
            element_part(c, a, [0x34c, 0x3d0, 0x574], 1, at, scales[0], 2);
        }
        Later::Fresh { below, scale } => {
            let mut at = element_point(c, a.chr);
            at[1] += below;
            element_part(c, a, [0x34c, 0x3d0, 0x574], 1, at, scale, 0);
        }
    }
    let attacker = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, -5, 0);
    }
}

/// The ready sequence (10006b90 in Fire, `n` the ready call's).
pub fn ready(c: &mut Ctx, n: i32) {
    c.ready_run(n);
}

/// The draw (10006c50 in Fire).
pub fn draw(c: &mut Ctx) {
    c.ego_draw_pass();
}

/// A task file's start (10006d70 in 0405, 21 files): the targets, the task tag and the roots, the file, its
/// task (its state and times 0).
pub fn task_start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    c.file_init();
    c.task_add(f.task, f.job, f.task);
    c.set_u32(f.task + 0x18, 0);
    c.set_u32(f.task + 0x20, 0);
    c.set_u32(f.task + 0x1c, 0);
}

/// The files' task jobs.
pub fn job(c: &mut Ctx, job: u32, task: u32, data: u32) {
    let m = c.eg.layout.magic;
    if fire::addrs(m).is_some() && job == fire::JOB {
        return fire_bursts(c, task, data);
    }
    if c.eg.layout.dll == super::ego::Dll::Strike && job == STRIKE_JOB {
        return strike(c, task, data);
    }
    if let Some(v) = element_values(m) {
        return element(c, &v, job, task);
    }
    if c.eg.layout.dll == super::ego::Dll::RisingSummon {
        match job {
            m0042::CAMERA_JOB => return job_rising_camera(c, task),
            m0042::EVENT_JOB => return job_rising_event(c, task, data),
            _ => {}
        }
    }
    if c.eg.layout.dll == super::ego::Dll::EnergyRay && super::energy_ray::job(c, job, task, data) {
        return;
    }
    if c.eg.layout.dll == super::ego::Dll::WaterPlunge
        && super::event_effects_bjyt::plunge_job(c, job, task, data)
    {
        return;
    }
    if c.eg.layout.dll == super::ego::Dll::StoneBody && super::stone_body::job(c, job, task, data) {
        return;
    }
    if c.eg.layout.dll == super::ego::Dll::FoeEnd && super::ego_events::job(c, job, task, data) {
        return;
    }
    if super::ego_foes::job(c, job, task, data) {
        return;
    }
    if c.eg.layout.dll == super::ego::Dll::Throw {
        match job {
            m0178::JOB if kimahris(c) => return job_0420(c, task),
            m0178::JOB => return job_0178(c, task),
            m0178::THROWN_JOB => return job_thrown_0178(c, task, data),
            _ => {}
        }
    }
    if c.eg.layout.dll == super::ego::Dll::Ultima {
        return super::ultima::job(c, task, data);
    }
    if c.eg.layout.dll == super::ego::Dll::UltimaFury {
        return super::ultima_fury::job(c, job, task, data);
    }
    match (m, job) {
        (262, m0262::CARRY_JOB) => return job_carry_0262(c, task, data),
        (263, m0263::CARRY_JOB) => return job_carry_0263(c, task, data),
        _ => {}
    }
    if job == c.eg.layout.file.job {
        if let Some(v) = burst_a_values(m) {
            return job_burst_a(c, v, task, data);
        }
        if let Some(v) = burst_b_values(m) {
            return job_burst_b(c, v, task, data);
        }
        if let Some(v) = burst_c_values(m) {
            return job_burst_c(c, v, task, data);
        }
        if let Some(v) = burst_d_values(m) {
            return job_burst_d(c, v, task, data);
        }
        if let Some(v) = burst_e_values(m) {
            return job_burst_e(c, v, task, data);
        }
        if let Some(v) = burst_f_values(m) {
            return job_burst_f(c, v, task, data);
        }
        if let Some(v) = burst_g_values(m) {
            return job_burst_g(c, v, task, data);
        }
        if let Some(v) = burst_h_values(m) {
            return job_burst_h(c, v, false, task, data);
        }
        if let Some(v) = burst_i_values(m) {
            return job_burst_h(c, v, true, task, data);
        }
        if let Some(v) = burst_j_values(m) {
            return job_burst_h(c, v, false, task, data);
        }
        if let Some(v) = hits_values(m) {
            return job_hits(c, v, task, data);
        }
        if m == 144 {
            return job_0144(c, task, data);
        }
        if m == 295 {
            return job_0295(c, task, data);
        }
        if m == 343 {
            return super::ego_events::job_0343(c, task, data);
        }
        if m == 257 {
            return job_0257(c, task, data);
        }
        if m == 262 {
            return job_0262(c, task, data);
        }
        if m == 263 {
            return job_0263(c, task, data);
        }
        if m == 333 {
            return job_0333(c, task, data);
        }
    }
    if let Some(v) = hits_values(m)
        && v.spawn_kind == SPAWN_FIRA
        && job == FIRA_RAISED
    {
        return hit_burst_fira_run(c, v, task, data, false);
    }
    if let Some(v) = hits_values(m)
        && job == v.sub_job
    {
        return match v.spawn_kind {
            1 => hit_burst_end(c, task, data),
            4 | 7 => hit_burst_bolt_run(c, v, task, data),
            SPAWN_FOUR => hit_burst_four_run(c, task, data),
            SPAWN_FIRA => hit_burst_fira_run(c, v, task, data, true),
            _ => hit_burst_end_late(c, task, data, f32::from_bits(v.late)),
        };
    }
    let what = format!("task job {job:#x} is not ported");
    c.gap(&what);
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
        let attacker = c.u32(f.attacker) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
    }
    let place = o + (i + 0x18) * 0x2c;
    c.node_init(place, Class::Vec, f.roots[0]);
    let Some(a) = fire::addrs(c.eg.layout.magic) else { return };
    let at = c.vec(a.point + 0x1c);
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
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    let part = o + 0x20 + i * 0x100;
    let group = c.eg.group;
    c.part_init(part, f.roots[1], m, group, f.env, 0);
    let i = i + 1;
    c.set_u32(o + 0xae0, i);
    if 3 < i {
        c.item_remove(task);
    }
}

// The burst jobs of 0405's shape (seven files: 0400, 0401, 0404, 0405, 0426, 0427, 0428).

/// One file's values for [`job_burst_a`] (read from its job by re/tools/ego_layouts.py).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstA {
    /// The targets node, the colour ramp, the bursts' places (+i·0x2c), scales, matrices (+i·0x14c), parts
    /// (+i·0x100) and sounds (+i·0x38).
    pub tgts: u32,
    pub colour: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
    /// The bursts' scale w (bits).
    pub scale_w: u32,
}

/// The burst job (10006960 in 0405): the targets and a colour ramp to half (0.1 a frame); then one burst per
/// target every 16 frames (its place at the target's option point 0x11, scale (1, 1, 1, w), matrix order 1 under
/// the parts' matrix, part 0 of the group, sound 0 of the file); 80 frames after the last the colours back
/// (0.025 a frame, to 1) and the task ends. Its object: +0x18 the state, +0x1c / +0x20 times, +0x24 the burst,
/// +0x28 the frames.
fn job_burst_a(c: &mut Ctx, v: JobBurstA, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    match state {
        0..=11 => {
            if state != 11 {
                if state == 0 {
                    let id = c.u32(f.id);
                    c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                    c.colour_init(v.colour, f.roots[1]);
                    for k in 0..3 {
                        c.set_f32(v.colour + 0x2c + 4 * k, 0.5);
                    }
                    for k in 0..4 {
                        c.set_f32(v.colour + 0x5c + 4 * k, 0.5);
                    }
                    c.colour_ramp(v.colour, 0.1);
                    c.set_u32(o + 0x18, 10);
                } else if state != 10 {
                    end(c);
                    return;
                }
                let s = c.u32(o + 0x18).wrapping_add(1);
                c.set_u32(o + 0x18, s);
                c.set_u32(o + 0x28, 100);
                c.set_u32(o + 0x24, 0);
            }
            if 0xf < c.u32(o + 0x28) as i32 {
                burst_a(c, v, c.u32(o + 0x24));
                let i = c.u32(o + 0x24) + 1;
                c.set_u32(o + 0x24, i);
                if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
                    let s = c.u32(o + 0x18).wrapping_add(1);
                    c.set_u32(o + 0x18, s);
                }
                c.set_u32(o + 0x28, 1);
                return;
            }
        }
        12 => {
            if 0x50 < c.u32(o + 0x28) as i32 {
                for k in 0..3 {
                    c.set_f32(v.colour + 0x2c + 4 * k, 1.0);
                }
                for k in 0..4 {
                    c.set_f32(v.colour + 0x5c + 4 * k, 1.0);
                }
                c.colour_ramp_end(v.colour, 0.025, 1.0);
                c.set_u32(o + 0x18, 10000);
            }
        }
        10000 => {
            c.item_remove(task);
            end(c);
            return;
        }
        _ => {}
    }
    end(c);
}

/// One burst (target `i`).
fn burst_a(c: &mut Ctx, v: JobBurstA, i: u32) {
    let f = c.eg.layout.file;
    let place = v.places + i * 0x2c;
    c.node_init(place, Class::Vec, f.roots[0]);
    let h = c.u32(v.tgts + 0x1c + i * 0x98 + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
    let scale = v.scales + i * 0x2c;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(v.scale_w)]);
    let m = v.mats + i * 0x14c;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    c.set_u8(m + 0x148, 1);
    let group = c.eg.group;
    c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
    let se = v.sounds + i * 0x38;
    c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
}

/// The burst-shaped files' values.
pub fn burst_a_values(magic: u32) -> Option<JobBurstA> {
    super::ego_layouts::JOBS_BURSTA.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The burst jobs of 0003's shape.

/// One file's values for [`job_burst_b`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstB {
    pub tgts: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0003 (10006540): the targets, then one burst per target every 46 frames (its place 12.5
/// below the target's option point 0x11, scale (1, 1, 1, the target's reach (0x3ec) kept in 0–100, × 0.2),
/// matrix order 1 under the parts' matrix, part 0 of the group, sound 0 of the file); the task ends with the
/// last.
fn job_burst_b(c: &mut Ctx, v: JobBurstB, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if state < 12 {
        if state != 11 {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                c.set_u32(o + 0x18, 10);
            } else if state != 10 {
                end(c);
                return;
            }
            let s = c.u32(o + 0x18).wrapping_add(1);
            c.set_u32(o + 0x18, s);
            c.set_u32(o + 0x28, 0x2d);
            c.set_u32(o + 0x24, 0);
        }
        if 0x2d < c.u32(o + 0x28) as i32 {
            let i = c.u32(o + 0x24);
            let place = v.places + i * 0x2c;
            c.node_init(place, Class::Vec, f.roots[0]);
            let chr = v.tgts + 0x1c + i * 0x98;
            let h = c.u32(chr + 0x54);
            let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
            c.set_vec(place + 0x1c, [p[0], p[1] + 12.5, p[2], 1.0]);
            let scale = v.scales + i * 0x2c;
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
            let slot = c.u32(chr + 0x50) as u8;
            // (Below 0: 0, above 100: 100; a NaN stays, as the two compares leave it.)
            let w = c.h.api.as_deref().map_or(0.0, |x| x.reach(slot)).clamp(0.0, 100.0);
            c.set_f32(scale + 0x28, w * 0.2);
            let m = v.mats + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            c.set_u8(m + 0x148, 1);
            let group = c.eg.group;
            c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
            let se = v.sounds + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            let i = i + 1;
            c.set_u32(o + 0x24, i);
            if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
                c.set_u32(o + 0x18, 10000);
            }
            c.set_u32(o + 0x28, 1);
            return;
        }
    } else if state == 10000 {
        c.item_remove(task);
    }
    end(c);
}

/// The 0003-shaped files' values.
pub fn burst_b_values(magic: u32) -> Option<JobBurstB> {
    super::ego_layouts::JOBS_BURSTB.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The burst jobs of 0004's shape (0004, 0005).

/// One file's values for [`job_burst_c`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstC {
    /// The targets node, the bursts' places (EgoChrPos2 nodes, +i·0x44), scales, matrices, parts and sounds.
    pub tgts: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
    /// The frames between bursts and the places' height offset (bits).
    pub delay: u32,
    pub offset_y: u32,
}

/// The burst job of 0004 (100065b0): the targets, then one burst per target every `delay` frames (its place
/// the target's centre (EgoChrPos2 mode 3) at the height offset, scale (1, 1, 1, its reach (0x3ec) kept in
/// 1–20, × 0.135), matrix order 1 under the parts' matrix, part 0 of the group, sound 0 of the file); the task
/// ends with the last.
fn job_burst_c(c: &mut Ctx, v: JobBurstC, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if state < 12 {
        if state != 11 {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                c.set_u32(o + 0x18, 10);
            } else if state != 10 {
                end(c);
                return;
            }
            let s = c.u32(o + 0x18).wrapping_add(1);
            c.set_u32(o + 0x18, s);
            c.set_u32(o + 0x28, 100);
            c.set_u32(o + 0x24, 0);
        }
        if (v.delay as i32) < c.u32(o + 0x28) as i32 {
            let i = c.u32(o + 0x24);
            let chr = v.tgts + 0x1c + i * 0x98;
            let place = v.places + i * 0x44;
            c.chr_pos2_init(place, f.roots[0], chr);
            c.set_u8(place + 0x40, 3);
            c.set_f32(place + 0x30, f32::from_bits(v.offset_y));
            let scale = v.scales + i * 0x2c;
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
            let slot = c.u32(chr + 0x50) as u8;
            // (Below 1: 1, above 20: 20; a NaN stays.)
            let w = c.h.api.as_deref().map_or(0.0, |x| x.reach(slot)).clamp(1.0, 20.0);
            c.set_f32(scale + 0x28, w * 0.135);
            let m = v.mats + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            c.set_u8(m + 0x148, 1);
            let group = c.eg.group;
            c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
            let se = v.sounds + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            let i = i + 1;
            c.set_u32(o + 0x24, i);
            if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
                c.set_u32(o + 0x18, 10000);
            }
            c.set_u32(o + 0x28, 1);
            return;
        }
    } else if state == 10000 {
        c.item_remove(task);
    }
    end(c);
}

/// The 0004-shaped files' values.
pub fn burst_c_values(magic: u32) -> Option<JobBurstC> {
    super::ego_layouts::JOBS_BURSTC.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The burst job of 0006's shape.

/// One file's values for [`job_burst_d`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstD {
    /// The targets node, the bursts' places (EgoChrPos2, +i·0x44), angles (EgoIVec, +i·0x2c), scales,
    /// matrices, parts and sounds.
    pub tgts: u32,
    pub places: u32,
    pub angles: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0006 (10006640): the targets, then one burst per target every 16 frames (its place the
/// target's centre 5 up, turned to the target's facing, scale (1, 1, 1, its reach (0x3ec) kept in 1–18,
/// × 0.008), matrix order 1 under the parts' matrix, part 0 of the group, sound 0 of the file); the task ends
/// with the last.
fn job_burst_d(c: &mut Ctx, v: JobBurstD, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if state < 12 {
        if state != 11 {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                c.set_u32(o + 0x18, 10);
            } else if state != 10 {
                end(c);
                return;
            }
            let s = c.u32(o + 0x18).wrapping_add(1);
            c.set_u32(o + 0x18, s);
            c.set_u32(o + 0x28, 100);
            c.set_u32(o + 0x24, 0);
        }
        if 0xf < c.u32(o + 0x28) as i32 {
            let i = c.u32(o + 0x24);
            let chr = v.tgts + 0x1c + i * 0x98;
            let place = v.places + i * 0x44;
            c.chr_pos2_init(place, f.roots[0], chr);
            c.set_u8(place + 0x40, 3);
            c.set_f32(place + 0x30, -5.0);
            let angles = v.angles + i * 0x2c;
            c.node_init(angles, Class::IVec, f.roots[0]);
            c.facing_angles(chr, angles + 0x1c);
            let scale = v.scales + i * 0x2c;
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
            let slot = c.u32(chr + 0x50) as u8;
            // (Below 1: 1, above 18: 18; a NaN stays.)
            let w = c.h.api.as_deref().map_or(0.0, |x| x.reach(slot)).clamp(1.0, 18.0);
            c.set_f32(scale + 0x28, w * 0.008);
            let m = v.mats + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, angles, scale);
            c.set_u8(m + 0x148, 1);
            let group = c.eg.group;
            c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
            let se = v.sounds + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            let i = i + 1;
            c.set_u32(o + 0x24, i);
            if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
                c.set_u32(o + 0x18, 10000);
            }
            c.set_u32(o + 0x28, 1);
            return;
        }
    } else if state == 10000 {
        c.item_remove(task);
    }
    end(c);
}

/// The 0006-shaped files' values.
pub fn burst_d_values(magic: u32) -> Option<JobBurstD> {
    super::ego_layouts::JOBS_BURSTD.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The burst job of 0007's shape.

/// One file's values for [`job_burst_e`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstE {
    pub tgts: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0007 (10006540): the targets, then one burst per target every 31 frames: its place the
/// target's top (MsGetChrTopPos 0xa64, a slot's only), lowered by its reach (0x3ec, kept in 1–18) · 10.5 / 5 and
/// by the target's kind (0x618: 0x3002 4, 0x3003 −3, 0x3006 5, 0x3007 2.5), scale w the reach × 0.008 (0x3003
/// × 0.0056); matrix order 1 under the parts' matrix, part 0 of the group, sound 0 of the file; the task ends
/// with the last.
fn job_burst_e(c: &mut Ctx, v: JobBurstE, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if 0xb < state {
        if state == 10000 {
            c.item_remove(task);
        }
        return end(c);
    }
    if state != 11 {
        if state == 0 {
            let id = c.u32(f.id);
            c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
            c.set_u32(o + 0x18, 10);
        } else if state != 10 {
            return end(c);
        }
        let s = c.u32(o + 0x18).wrapping_add(1);
        c.set_u32(o + 0x18, s);
        c.set_u32(o + 0x28, 100);
        c.set_u32(o + 0x24, 0);
    }
    if (c.u32(o + 0x28) as i32) < 0x1f {
        return end(c);
    }
    let i = c.u32(o + 0x24);
    let chr = v.tgts + 0x1c + i * 0x98;
    let slot = c.u32(chr + 0x50) as u8;
    let place = v.places + i * 0x2c;
    c.node_init(place, Class::Vec, f.roots[0]);
    if c.u16(chr + 0x90) & 1 == 0 {
        let p = c.centre_place(slot, 1.0);
        c.set_vec(place + 0x1c, p);
    }
    let scale = v.scales + i * 0x2c;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
    // (Below 1: 1, above 18: 18; a NaN stays.)
    let w = c.h.api.as_deref().map_or(0.0, |x| x.reach(slot)).clamp(1.0, 18.0);
    c.set_f32(scale + 0x28, w);
    let kind = c.h.api.as_deref().map_or(0, |x| x.chr_id(slot));
    let y = c.f32(place + 0x20);
    let lowered = (w * 10.5) / 5.0 + y;
    let k = match kind {
        0x3002 => {
            c.set_f32(place + 0x20, lowered + 4.0);
            w * 0.008
        }
        0x3003 => {
            c.set_f32(place + 0x20, lowered - 3.0);
            w * 0.005_600_000_3
        }
        0x3006 => {
            c.set_f32(place + 0x20, lowered + 5.0);
            w * 0.008
        }
        0x3007 => {
            c.set_f32(place + 0x20, lowered + 2.5);
            w * 0.008
        }
        _ => {
            c.set_f32(place + 0x20, lowered);
            w * 0.008
        }
    };
    c.set_f32(scale + 0x28, k);
    let m = v.mats + i * 0x14c;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    c.set_u8(m + 0x148, 1);
    let group = c.eg.group;
    c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
    let se = v.sounds + i * 0x38;
    c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    let i = i + 1;
    c.set_u32(o + 0x24, i);
    if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
        c.set_u32(o + 0x18, 10000);
    }
    c.set_u32(o + 0x28, 1);
}

/// The 0007-shaped files' values.
pub fn burst_e_values(magic: u32) -> Option<JobBurstE> {
    super::ego_layouts::JOBS_BURSTE.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The burst job of 0008's shape.

/// One file's values for [`job_burst_f`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstF {
    pub tgts: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0008 (10006540): as 0007's, its place the target's top raised by its kind (0x618: 0x3002
/// 4, 0x3003 −3, 0x3006 5, 0x3007 2.5; 0x108c its option point 0x11 then 2.5), scale w the reach (kept in
/// 1–18) × 0.014 (0x3003 × 0.0098), kept in 0.1–0.5.
fn job_burst_f(c: &mut Ctx, v: JobBurstF, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if 0xb < state {
        if state == 10000 {
            c.item_remove(task);
        }
        return end(c);
    }
    if state != 11 {
        if state == 0 {
            let id = c.u32(f.id);
            c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
            c.set_u32(o + 0x18, 10);
        } else if state != 10 {
            return end(c);
        }
        let s = c.u32(o + 0x18).wrapping_add(1);
        c.set_u32(o + 0x18, s);
        c.set_u32(o + 0x28, 100);
        c.set_u32(o + 0x24, 0);
    }
    if (c.u32(o + 0x28) as i32) < 0x1f {
        return end(c);
    }
    let i = c.u32(o + 0x24);
    let chr = v.tgts + 0x1c + i * 0x98;
    let slot = c.u32(chr + 0x50) as u8;
    let place = v.places + i * 0x2c;
    c.node_init(place, Class::Vec, f.roots[0]);
    if c.u16(chr + 0x90) & 1 == 0 {
        let p = c.centre_place(slot, 1.0);
        c.set_vec(place + 0x1c, p);
    }
    let scale = v.scales + i * 0x2c;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
    // (Below 1: 1, above 18: 18; a NaN stays.)
    let w = c.h.api.as_deref().map_or(0.0, |x| x.reach(slot)).clamp(1.0, 18.0);
    c.set_f32(scale + 0x28, w);
    let kind = c.h.api.as_deref().map_or(0, |x| x.chr_id(slot)) as i32;
    let raise = |c: &mut Ctx, by: f32| {
        let y = c.f32(place + 0x20) + by;
        c.set_f32(place + 0x20, y);
    };
    let mut k = w * 0.014;
    match kind {
        0x3002 => raise(c, 4.0),
        0x108c => {
            let h = c.u32(chr + 0x54);
            let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
            c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
            raise(c, 2.5);
        }
        0x3003 => {
            raise(c, -3.0);
            k = w * 0.0098;
        }
        0x3006 => raise(c, 5.0),
        0x3007 => raise(c, 2.5),
        _ => {}
    }
    // (At least 0.1 (a NaN too), at most 0.5.)
    let k = if 0.1 <= k { if 0.5 < k { 0.5 } else { k } } else { f32::from_bits(0x3dcc_cccd) };
    c.set_f32(scale + 0x28, k);
    let m = v.mats + i * 0x14c;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    c.set_u8(m + 0x148, 1);
    let group = c.eg.group;
    c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
    let se = v.sounds + i * 0x38;
    c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    let i = i + 1;
    c.set_u32(o + 0x24, i);
    if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
        c.set_u32(o + 0x18, 10000);
    }
    c.set_u32(o + 0x28, 1);
}

/// The 0008-shaped files' values.
pub fn burst_f_values(magic: u32) -> Option<JobBurstF> {
    super::ego_layouts::JOBS_BURSTF.iter().find(|j| j.0 == magic).map(|j| j.1)
}

/// The files whose job is ported on its own (one file of its shape).
pub fn own_job(magic: u32) -> bool {
    super::ego_foes::task_of(magic).is_some() || matches!(magic, 144 | 257 | 262 | 263 | 295 | 333 | 343)
}

// 0257 (Geosgaeno's Death).

mod m0257 {
    pub const TGTS: u32 = 0x1032_0600;
    pub const CHR: u32 = 0x1032_0b00;
    /// The two bursts' place nodes (EgoVec: the attacker's centre, the second 10 lower), scales (EgoVec), matrices
    /// (EgoStdMat) and parts; the sound.
    pub const PLACES: [u32; 2] = [0x1032_0320, 0x1032_0378];
    pub const SCALES: [u32; 2] = [0x1032_034c, 0x1032_03a4];
    pub const MATS: [u32; 2] = [0x1032_0dc0, 0x1032_0f0c];
    pub const PARTS: [u32; 2] = [0x1009_ffd0, 0x100a_00d0];
    pub const SOUND: u32 = 0x1032_0d40;
}

/// 0257's job (10006690), a state machine (+0x18; +0x2c counts the frames since a state began):
/// - 0: the targets (flags 1) and a character node for the attacker; then as 10: its effect motion 0x4a; at its
///   centre (a slot's: MsGetChrCenterPos) part 0 (scale w 0.26) with the file's sound 0; its body's effect level's
///   low two bits cleared;
/// - 0x1e: past 169 frames the attacker fades to nothing over 10 (100023f0); then (0x3c) at its centre 10 lower
///   part 1 (scale w 1.8);
/// - 0x3d: past 199 frames the node let go (10006630), the character node's end, the task gone.
fn job_0257(c: &mut Ctx, task: u32, o: u32) {
    use m0257::*;
    let f = c.eg.layout.file;
    let frames = |c: &mut Ctx, n: u32| c.set_u32(o + 0x2c, n);
    let tick = |c: &mut Ctx| {
        let n = c.u32(o + 0x2c).wrapping_add(1);
        c.set_u32(o + 0x2c, n);
    };
    // A burst: the place (the character's centre, `lower` further down), the scale, the matrix, the part.
    let burst = |c: &mut Ctx, k: usize, lower: f32, w: f32, part: u32| {
        c.node_init(PLACES[k], Class::Vec, f.roots[0]);
        if c.u16(CHR + 0x90) & 1 == 0 {
            let slot = c.u32(CHR + 0x50) as u8;
            let p = c.centre_place(slot, 0.5);
            c.set_vec(PLACES[k] + 0x1c, p);
        }
        let y = c.f32(PLACES[k] + 0x20) + lower;
        c.set_f32(PLACES[k] + 0x20, y);
        c.set_f32(PLACES[k] + 0x28, 1.0);
        c.vec_init(SCALES[k], Class::Vec, f.roots[0], [1.0, 1.0, 1.0, w]);
        c.std_mat_init(MATS[k], f.roots[0], f.parts_mat, PLACES[k], f.parts_angles, SCALES[k]);
        c.set_u8(MATS[k] + 0x148, 1);
        let group = c.eg.group;
        c.part_init(PARTS[k], f.roots[1], MATS[k], group, f.env, part);
    };
    match c.u32(o + 0x18) {
        state @ (0 | 10) => {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(TGTS, f.roots[0], id, 0, 1);
                let attacker = c.u32(f.attacker);
                c.chr_init(CHR, f.roots[0], attacker, 0);
                c.set_u32(o + 0x18, 10);
            }
            let attacker = c.u32(f.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_motion(attacker, 0x4a);
            }
            burst(c, 0, 0.0, f32::from_bits(0x3e85_1eb8), 0);
            let h = c.u32(CHR + 0x54);
            if let Some(api) = c.h.api.as_deref_mut() {
                let level = api.chr_effect_level(h);
                api.set_chr_effect_level(h, level & 0xffff_fffc);
            }
            c.se_init(SOUND, f.roots[0], MATS[0], f.parts_place, f.oef2, 0);
            let fl = c.u32(SOUND + 0x2c) | 1;
            c.set_u32(SOUND + 0x2c, fl);
            c.set_u32(SOUND + 0x30, 0);
            frames(c, 1);
            c.set_u32(o + 0x18, 0x1e);
        }
        0x1e if (c.u32(o + 0x2c) as i32) > 0xa9 => {
            c.chr_fade(CHR, 0.0, 10);
            frames(c, 1);
            c.set_u32(o + 0x18, 0x3c);
        }
        0x3c => {
            burst(c, 1, 10.0, f32::from_bits(0x3fe6_6666), 1);
            c.set_u32(o + 0x18, 0x3d);
            frames(c, 1);
        }
        0x3d => {
            if (c.u32(o + 0x2c) as i32) > 199 {
                c.set_u32(o + 0x18, 10000);
            }
            tick(c);
        }
        10000 => {
            c.unlink(CHR);
            c.chr_end(CHR);
            c.item_remove(task);
            tick(c);
        }
        _ => tick(c),
    }
}

// 0262 and 0263 (Geosgaeno's Swallow and Regurgitate): the shared nodes and character calls.

impl Ctx<'_, '_, '_> {
    /// EgoBoneMat's construction (10002360 in 0262): its place, angle and scale nodes, no parent matrix, order 0;
    /// then the body and its element the file sets.
    pub(super) fn bone_mat_init(&mut self, n: u32, parent: u32, nodes: [u32; 3], handle: u32, element: u32) {
        self.node_init(n, Class::BoneMat, parent);
        self.set_u32(n + mat::PLACE_NODE, nodes[0]);
        self.set_u32(n + mat::ANGLE_NODE, nodes[1]);
        self.set_u32(n + mat::SCALE_NODE, nodes[2]);
        self.set_u32(n + mat::PARENT, 0);
        self.set_u8(n + mat::ORDER, 0);
        self.set_u32(n + mat::HANDLE, handle);
        self.set_u32(n + mat::ELEMENT, element);
    }

    /// EgoBonePos's construction (100023e0 in 0262): a body's element place, w 1, no offset.
    pub(super) fn bone_pos_init(&mut self, n: u32, parent: u32, handle: u32, element: u32) {
        self.node_init(n, Class::BonePos, parent);
        self.set_f32(n + 0x28, 1.0);
        self.set_u32(n + 0x3c, handle);
        self.set_u32(n + 0x40, element);
        self.set_vec(n + 0x2c, [0.0; 4]);
    }

    /// An EgoRtPos (10006dc0 in 0262): `v` carried by matrix `m`.
    fn rt_pos_init(&mut self, n: u32, parent: u32, v: u32, m: u32) {
        self.node_init(n, Class::RtPos, parent);
        self.set_u32(n + 0x2c, v);
        self.set_u32(n + 0x30, m);
    }

    /// An EgoChrAng (10006c50 in 0262) for `slot`, its values 0.
    pub(super) fn chr_ang_init(&mut self, n: u32, parent: u32, slot: u8) {
        self.node_init(n, Class::ChrAng, parent);
        self.set_u32(n + 0x2c, 0);
        self.set_u32(n + 0x20, 0);
        self.set_u32(n + 0x1c, 0);
        self.set_u32(n + 0x24, 0);
        self.set_u8(n + 0x30, slot);
    }

    /// An EgoOfsIVec (10006cc0 in 0262): `op`'s angles and an offset.
    fn ofs_ivec_init(&mut self, n: u32, parent: u32, op: u32, v: [u32; 3]) {
        self.node_init(n, Class::OfsIVec, parent);
        self.set_u32(n + 0x38, op);
        for (k, x) in v.iter().enumerate() {
            self.set_u32(n + 0x2c + 4 * k as u32, *x);
        }
    }

    /// An EgoMoveVec (10006e90 in 0262) toward `goal`: no start, way, speed, quickening or frames, w 1.
    fn move_vec_init(&mut self, n: u32, parent: u32, goal: u32) {
        self.node_init(n, Class::MoveVec, parent);
        self.set_u32(n + 0x3c, goal);
        for at in [0x40, 0x44, 0x48, 0x4c, 0x50] {
            self.set_u32(n + at, 0);
        }
        self.set_f32(n + 0x28, 1.0);
    }

    /// A move begun again (10006f40 in 0263, inline in 0262): from where its value is (`start`) toward `goal`,
    /// way `way`, speed `speed`, its frames and part of the way 0, no quickening.
    fn move_vec_again(&mut self, n: u32, start: [f32; 4], goal: u32, way: f32, speed: f32) {
        self.set_vec(n + 0x2c, start);
        self.set_u32(n + 0x3c, goal);
        self.set_u32(n + 0x40, 0);
        self.set_u32(n + 0x50, 0);
        self.set_f32(n + 0x44, way);
        self.set_u32(n + 0x4c, 0);
        self.set_f32(n + 0x48, speed);
    }

    /// An EgoSpinAng (10006f50 in 0262) easing by `k`: its start a ChrAng's angles, its turn ±`turns` by three
    /// draws of the master generator (bit 1 of each: the minus sign for the first and last, the plus for the second).
    fn spin_ang_init(&mut self, n: u32, parent: u32, k: f32, from: u32, turns: [i32; 3]) {
        self.node_init(n, Class::SpinAng, parent);
        self.set_f32(n + 0x44, k);
        for i in 0..3 {
            let v = self.u32(from + 0x1c + 4 * i);
            self.set_u32(n + 0x2c + 4 * i, v);
        }
        let signs = [-1, 1, -1];
        for (i, t) in turns.iter().enumerate() {
            let r = self.h.api.as_deref_mut().map_or(0, |x| x.effect_random());
            let v = (r & 2) as i32 * signs[i] * t + -signs[i] * t;
            self.set_u32(n + 0x38 + 4 * i as u32, v as u32);
        }
    }

    /// The character's effect motion (10006af0 in 0262): a slot's 0x390, an actor's body's 0x90 (+0x90 |= 0x200);
    /// +0x60 the motion, +0x90 |= 0x120 (its end watched, then played again).
    fn chr_effect_motion(&mut self, chr: u32, motion: u32) {
        let (slot, body) = (self.u32(chr + 0x50) as u8, self.u32(chr + 0x54));
        let mut f = self.u16(chr + 0x90);
        if let Some(api) = self.h.api.as_deref_mut() {
            if f & 1 == 0 {
                api.effect_motion(slot, motion);
            } else {
                api.chr_set_motion(body, motion);
                f |= 0x200;
            }
        }
        self.set_u16(chr + 0x90, f | 0x120);
        self.set_u32(chr + 0x60, motion);
    }

    /// The character's pull (10006b60 in 0262), a slot's only: from where its body is (+0x1c, 0x364) toward that
    /// place raised by `by` (w 0) at `rate` of the way a frame (+0x2c, +0x74, flag 8).
    fn chr_pull(&mut self, chr: u32, by: [f32; 3], rate: f32) {
        if self.u16(chr + 0x90) & 1 != 0 {
            return;
        }
        let slot = self.u32(chr + 0x50) as u8;
        let at = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(slot));
        self.set_vec(chr + 0x1c, at);
        self.set_vec(chr + 0x2c, add4(at, [by[0], by[1], by[2], 0.0]));
        let f = self.u16(chr + 0x90) | 8;
        self.set_u16(chr + 0x90, f);
        self.set_f32(chr + 0x74, rate);
    }

    /// How far the character's place must rise to look at `to` along angle `a` (100024d0 in 0262): the distance
    /// from `to` over the angle's cosine times its tangent (the engine's sine table), less the height between them.
    fn chr_lift(&mut self, chr: u32, to: [f32; 4], a: u32) -> f32 {
        if self.u16(chr + 0x90) & 1 != 0 {
            self.gap("100024d0 for an actor's character (its height is left as it was)");
            return 0.0;
        }
        let t = crate::traced_tables::sine();
        let c = t[(a.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
        let tan = t[(a >> 4 & 0xfff) as usize] / c;
        let slot = self.u32(chr + 0x50) as u8;
        let at = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(slot));
        let d = sub4(at, to);
        let len = (f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt()) as f32;
        len / c * tan - d[1]
    }

    /// The character held by matrix node `m` (0x34c: the body follows its world matrix, read each frame; +0x90
    /// |= 0x10, +0x4c the node).
    pub(super) fn chr_hold_by(&mut self, chr: u32, m: u32) {
        let body = self.u32(chr + 0x54);
        let world = self.mat(m + mat::WORLD);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_org(body, Some(world));
        }
        self.eg.orgs.push((body, m + mat::WORLD));
        let f = self.u16(chr + 0x90) | 0x10;
        self.set_u16(chr + 0x90, f);
        self.set_u32(chr + 0x4c, m);
    }

    /// The character let go (10006aa0 in 0262), a slot's only: the body its own again (0x34c 0), flag 0x10 off,
    /// the record's place where the holding matrix put it (0x3fc, its world place).
    fn chr_let_go(&mut self, chr: u32) {
        if self.u16(chr + 0x90) & 1 != 0 {
            return;
        }
        let (slot, body) = (self.u32(chr + 0x50) as u8, self.u32(chr + 0x54));
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_org(body, None);
        }
        self.eg.orgs.retain(|o| o.0 != body);
        let f = self.u16(chr + 0x90) & 0xffef;
        self.set_u16(chr + 0x90, f);
        let at = self.vec(self.u32(chr + 0x4c) + mat::WORLD_PLACE);
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_place(slot, at);
        }
    }

    /// 0xaf8 MsSetBindToElem(slot, parent, key) (795c90): a record's body hung on `parent`'s option point `key`
    /// and put there (0x3fc); parent below 0: hung on nothing.
    fn bind_to_element(&mut self, slot: u8, parent: i32, key: u32) {
        let Some(api) = self.h.api.as_deref_mut() else { return };
        if usize::from(slot) >= crate::battle::records::FULL_SLOTS {
            return;
        }
        let h = api.chr_handle(slot);
        if h == 0 {
            return;
        }
        if parent < 0 {
            api.chr_attach(h, 0, key);
            return;
        }
        let hp = api.chr_handle(parent as u8);
        if hp != 0 {
            api.chr_attach(h, hp, key);
            let p = api.chr_point(hp, key);
            api.set_place(slot, p);
        }
    }

    /// The targets' character nodes, then the targets node, taken off their parents (10006290 in 0262).
    fn tgts_let_go(&mut self, tgts: u32) {
        for i in 0..self.u32(tgts + 0x4dc) {
            self.unlink(tgts + 0x1c + i * 0x98);
        }
        self.unlink(tgts);
    }

    /// The middle of the targets' battle places (100061c0 in 0263): each one's way from `base` (0x84c) averaged,
    /// `base` added back, w 1.
    fn targets_middle(&mut self, tgts: u32, base: [f32; 4]) -> [f32; 4] {
        let count = self.u32(tgts + 0x4dc) as i32;
        let mut sum = [0.0f32; 3];
        for i in 0..count.max(0) as u32 {
            let slot = self.u32(tgts + 0x6c + i * 0x98) as u8;
            let p = self.h.api.as_deref().map_or([0.0; 4], |x| x.home_place(slot));
            for k in 0..3 {
                sum[k] += p[k] - base[k];
            }
        }
        let k = 1.0 / count as f32;
        [base[0] + sum[0] * k, base[1] + sum[1] * k, base[2] + sum[2] * k, 1.0]
    }

    /// A sound of the file's under root 0 at matrix `m` and the parts' place, flag 1, no wait.
    fn file_se(&mut self, n: u32, m: u32, index: u32) {
        let f = self.eg.layout.file;
        self.se_init(n, f.roots[0], m, f.parts_place, f.oef2, index);
        let fl = self.u32(n + 0x2c) | 1;
        self.set_u32(n + 0x2c, fl);
        self.set_u32(n + 0x30, 0);
    }

    /// A part of the group under root 1 at matrix `m`.
    fn file_part(&mut self, n: u32, m: u32, index: u32) {
        let f = self.eg.layout.file;
        let group = self.eg.group;
        self.part_init(n, f.roots[1], m, group, f.env, index);
    }

    /// A state's frame count begun again at 1.
    fn frames_from_one(&mut self, o: u32) {
        self.set_u32(o + 0x2c, 1);
    }
}

mod m0262 {
    /// Geosgaeno's character node, the bone matrix of its mouth (element 0xc), the point 15 in front of it (its
    /// offset and the carried point), the mouth's place, Geosgaeno's facing and the angles from it.
    pub const CHR: u32 = 0x1030_60e0;
    pub const MOUTH_MAT: u32 = 0x1030_6820;
    pub const FRONT_OFFSET: u32 = 0x1030_5978;
    pub const FRONT: u32 = 0x1030_5aa0;
    pub const MOUTH: u32 = 0x1030_6300;
    pub const FACING: u32 = 0x1030_6980;
    pub const ANGLES: u32 = 0x1030_6a20;
    /// The targets, the first target's character node; the carrying task and its job.
    pub const TGTS: u32 = 0x1030_5be0;
    pub const TARGET: u32 = 0x1030_5bfc;
    pub const CARRY_TASK: u32 = 0x1030_6740;
    pub const CARRY_JOB: u32 = 0x1000_7010;
    /// The burst at the mouth: scale, matrix, part, sounds.
    pub const BURST_SCALE: u32 = 0x1030_5920;
    pub const BURST_MAT: u32 = 0x1030_64a0;
    pub const BURST_PART: u32 = 0x1008_56d0;
    pub const SOUNDS: [u32; 2] = [0x1030_63e0, 0x1030_6418];
    /// The carried target's move, scale (its w eased), matrix; the point inside Geosgaeno (option 0xf) and the spin.
    pub const MOVE: u32 = 0x1030_6780;
    pub const CARRY_SCALE: u32 = 0x1030_594c;
    pub const CARRY_MAT: u32 = 0x1030_65ec;
    pub const INSIDE: u32 = 0x1030_6460;
    pub const SPIN: u32 = 0x1030_6380;
}

/// 0262's job (100074e0), Geosgaeno's side:
/// - 0: its character node; the bone matrix of its mouth (element 0xc), the point 15 in front of it, the mouth's
///   place, its facing (ChrAng) and those angles turned 0x1555; the carrying task (10007440) with the targets;
/// - 10: its effect motion 0xb2; its body pulled up (0.02 a frame) by what it takes to look down on the first
///   target at angle −1820 (100024d0);
/// - 0xb: past 24 frames the burst at the mouth (scale w 0.15, part 0, sounds 0 and 1); 0xc: past 4, → 0x3c;
/// - 0x3c: past 134 frames its body pulled back down (to where it is, 0.01 a frame); 0x3d: once its motion ends,
///   the motion ended (0x354 0) and the task gone.
fn job_0262(c: &mut Ctx, task: u32, o: u32) {
    use m0262::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let tick = |c: &mut Ctx| {
        let n = c.u32(o + 0x2c).wrapping_add(1);
        c.set_u32(o + 0x2c, n);
    };
    let state = c.u32(o + 0x18);
    match state {
        0 | 10 => {
            let attacker = c.u32(f.attacker);
            if state == 0 {
                c.chr_init(CHR, root, attacker, 0);
                let body = c.u32(CHR + 0x54);
                c.bone_mat_init(MOUTH_MAT, root, [f.parts_place, f.parts_angles, f.parts_scale], body, 0xc);
                c.vec_init(FRONT_OFFSET, Class::Vec, root, [0.0, 0.0, 15.0, 1.0]);
                c.rt_pos_init(FRONT, root, FRONT_OFFSET, MOUTH_MAT);
                let h = c.h.api.as_deref().map_or(0, |x| x.chr_handle(attacker as u8));
                c.bone_pos_init(MOUTH, root, h, 0xc);
                c.chr_ang_init(FACING, root, attacker as u8);
                c.ofs_ivec_init(ANGLES, root, FACING, [0x1555, 0, 0]);
                c.task_add(CARRY_TASK, CARRY_JOB, CARRY_TASK);
                let id = c.u32(f.id);
                c.tgts_init(TGTS, root, id, 0, 1);
                c.set_u32(CARRY_TASK + 0x18, 0);
                c.set_u32(o + 0x18, 10);
            }
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_motion(attacker as u8, 0xb2);
            }
            let target = c.u32(TARGET + 0x50) as u8;
            let to = c.h.api.as_deref().map_or([0.0; 4], |x| x.home_place_now(target));
            let h = c.chr_lift(CHR, to, 0xffff_f8e4);
            c.chr_pull(CHR, [0.0, h, 0.0], f32::from_bits(0x3ca3_d70a));
            c.set_u32(o + 0x18, 0xb);
            c.set_u32(o + 0x2c, 0);
            tick(c);
        }
        0xb => {
            if (c.u32(o + 0x2c) as i32) >= 0x19 {
                c.vec_init(BURST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3e19_999a)]);
                c.std_mat_init(BURST_MAT, root, f.parts_mat, MOUTH, ANGLES, BURST_SCALE);
                c.set_u8(BURST_MAT + 0x148, 1);
                c.file_part(BURST_PART, BURST_MAT, 0);
                c.file_se(SOUNDS[0], BURST_MAT, 0);
                c.file_se(SOUNDS[1], BURST_MAT, 1);
                c.set_u32(o + 0x2c, 0);
                c.set_u32(o + 0x18, 0xc);
            }
            tick(c);
        }
        0xc if (c.u32(o + 0x2c) as i32) > 4 => {
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 0x3c);
        }
        0x3c => {
            if (c.u32(o + 0x2c) as i32) >= 0x87 {
                if c.u16(CHR + 0x90) & 1 == 0 {
                    let at = c.vec(CHR + 0x1c);
                    c.set_vec(CHR + 0x2c, at);
                    let fl = c.u16(CHR + 0x90) | 8;
                    c.set_u16(CHR + 0x90, fl);
                    c.set_f32(CHR + 0x74, f32::from_bits(0x3c23_d70a));
                }
                c.set_u32(o + 0x18, 0x3d);
            }
            tick(c);
        }
        0x3d => {
            let attacker = c.u32(f.attacker) as u8;
            if c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) != 0 {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(attacker, 0);
                }
                tick(c);
                c.set_u32(o + 0x18, 10000);
                return;
            }
            tick(c);
        }
        10000 => {
            c.item_remove(task);
            tick(c);
        }
        _ => tick(c),
    }
}

/// 0262's carrying job (10007010), the first target's side (+0x18 the state, +0x2c the frames):
/// - 0 → 1; 1: past 29 frames → 10 → 0xb; 0xb: past 44 its move from where its body is into the mouth (way
///   0, speed 0.0005, quickening 0.000005), its scale (0.001, w 1), its matrix (the move, Geosgaeno's angles)
///   holding its body; its effect motion 0x51 and the motion again, its speed 0x200;
/// - 0xc: past 89 its speed 0x300 and the quickening 0.00008; 0xd: its scale's w less 1/60 a frame; past 29 →
///   0x14: the move again from the point in front of the mouth to the point inside Geosgaeno (option 0xf of its
///   body; way 0.4), the matrix turned by a spin from Geosgaeno's facing (±0x10000, ∓0x8000, ±0x4000 eased 0.95),
///   its effect motion 0x10;
/// - 0x15: the w back up by 0.1 a frame to 1; past 9 → 0x16: past 49 its body let go (10006aa0) → 10000: hung
///   on Geosgaeno's option point 0xf (0xaf8), the targets taken off, their nodes' ends, the task gone.
fn job_carry_0262(c: &mut Ctx, task: u32, o: u32) {
    use m0262::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let tick = |c: &mut Ctx| {
        let n = c.u32(o + 0x2c).wrapping_add(1);
        c.set_u32(o + 0x2c, n);
    };
    let frames = c.u32(o + 0x2c) as i32;
    let slot = c.u32(TARGET + 0x50) as u8;
    match c.u32(o + 0x18) {
        0 => {
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 1);
        }
        1 if frames > 0x1d => {
            c.set_u32(o + 0x18, 10);
            tick(c);
        }
        state @ (10 | 0xb) => {
            if state == 10 {
                c.set_u32(o + 0x18, 0xb);
            }
            if frames > 0x2c {
                c.move_vec_init(MOVE, root, MOUTH);
                let body = c.u32(TARGET + 0x54);
                let at = c.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(body));
                for (k, v) in at.iter().enumerate() {
                    c.set_f32(MOVE + 0x2c + 4 * k as u32, *v);
                }
                c.set_f32(MOVE + 0x48, f32::from_bits(0x3a03_126f));
                let small = f32::from_bits(0x3a83_126f);
                c.vec_init(CARRY_SCALE, Class::Vec, root, [small, small, small, 1.0]);
                c.std_mat_init(CARRY_MAT, root, f.parts_mat, MOVE, ANGLES, CARRY_SCALE);
                c.set_u8(CARRY_MAT + 0x148, 1);
                c.chr_hold_by(TARGET, CARRY_MAT);
                c.chr_effect_motion(TARGET, 0x51);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.effect_motion(slot, 0x51);
                    api.effect_speed(slot, 0x200);
                }
                c.set_f32(MOVE + 0x4c, f32::from_bits(0x36a7_c5ac));
                c.set_u32(o + 0x18, 0xc);
                c.frames_from_one(o);
                return;
            }
            tick(c);
        }
        0xc if frames > 0x59 => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_speed(slot, 0x300);
            }
            c.set_f32(MOVE + 0x4c, f32::from_bits(0x38a7_c5ac));
            c.set_u32(o + 0x18, 0xd);
            c.frames_from_one(o);
        }
        0xd => {
            let w = c.f32(CARRY_SCALE + 0x28) - f32::from_bits(0x3c88_8889);
            c.set_f32(CARRY_SCALE + 0x28, w);
            if frames > 0x1d {
                c.set_u32(o + 0x18, 0x14);
            }
            tick(c);
        }
        0x14 => {
            let h = c.u32(CHR + 0x54);
            c.node_init(INSIDE, Class::Optpos, root);
            c.set_f32(INSIDE + 0x28, 1.0);
            c.set_u32(INSIDE + 0x2c, h);
            c.set_u32(INSIDE + 0x30, 0xf);
            let start = c.vec(FRONT + 0x1c);
            c.move_vec_again(MOVE, start, INSIDE, f32::from_bits(0x3ecc_cccd), 0.0);
            c.spin_ang_init(SPIN, root, f32::from_bits(0x3f73_3333), FACING, [0x10000, 0x8000, 0x4000]);
            c.set_u32(CARRY_MAT + mat::ANGLE_NODE, SPIN);
            c.chr_effect_motion(TARGET, 0x10);
            c.set_u32(o + 0x18, 0x15);
            c.frames_from_one(o);
        }
        0x15 => {
            let w = c.f32(CARRY_SCALE + 0x28) + 0.1;
            c.set_f32(CARRY_SCALE + 0x28, if 1.0 <= w { 1.0 } else { w });
            if frames > 9 {
                c.set_u32(o + 0x18, 0x16);
                c.set_u32(o + 0x2c, 0);
            }
            tick(c);
        }
        0x16 if frames > 0x31 => {
            c.chr_let_go(TARGET);
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 10000);
        }
        10000 => {
            let (first, attacker) = (c.u8(f.targets), c.u32(f.attacker) as i32);
            c.bind_to_element(first, attacker, 0xf);
            c.tgts_let_go(TGTS);
            for i in 0..c.u32(TGTS + 0x4dc) {
                c.chr_end(TGTS + 0x1c + i * 0x98);
            }
            c.item_remove(task);
            tick(c);
        }
        _ => tick(c),
    }
}

mod m0263 {
    /// As 0262's: Geosgaeno's character node, its mouth's bone matrix, the point 15 in front of the mouth, the
    /// mouth's place, its facing and the angles from it; the point 15 behind the mouth in the model's size.
    pub const CHR: u32 = 0x1036_3e00;
    pub const MOUTH_MAT: u32 = 0x1036_48e0;
    pub const FRONT_OFFSET: u32 = 0x1036_361c;
    pub const FRONT: u32 = 0x1036_3780;
    pub const MOUTH: u32 = 0x1036_4020;
    pub const FACING: u32 = 0x1036_4a40;
    pub const ANGLES: u32 = 0x1036_4ae0;
    pub const OUT_OFFSET: u32 = 0x1036_3598;
    pub const OUT: u32 = 0x1036_37b4;
    /// The targets, the swallowed one's character node (found by the record's +0xe0c), the carrying task.
    pub const TGTS: u32 = 0x1036_3900;
    pub const SWALLOWED: u32 = 0x100e_2fec;
    pub const CARRY_TASK: u32 = 0x1036_4800;
    pub const CARRY_JOB: u32 = 0x1000_7030;
    /// The first burst at the mouth: scale, matrix, part, sounds; the big burst out of it; the last at the mouth.
    pub const BURST_SCALE: u32 = 0x1036_3540;
    pub const BURST_MAT: u32 = 0x1036_4180;
    pub const BURST_PART: u32 = 0x100e_2ff0;
    pub const SOUNDS: [u32; 2] = [0x1036_4100, 0x1036_4138];
    pub const OUT_SCALE: u32 = 0x1036_356c;
    pub const OUT_MAT: u32 = 0x1036_4418;
    pub const OUT_PART: u32 = 0x100e_30f0;
    pub const LAST_SCALE: u32 = 0x1036_35c4;
    pub const LAST_MAT: u32 = 0x1036_4564;
    pub const LAST_PART: u32 = 0x100e_31f0;
    /// The carried one's move, scale, matrix, spin; the middle of the targets, its burst.
    pub const MOVE: u32 = 0x1036_4840;
    pub const CARRY_SCALE: u32 = 0x1036_35f0;
    pub const CARRY_MAT: u32 = 0x1036_42cc;
    pub const SPIN: u32 = 0x1036_40a0;
    pub const MIDDLE: u32 = 0x1036_3648;
    pub const LAND_SCALE: u32 = 0x1036_3674;
    pub const LAND_MAT: u32 = 0x1036_46b0;
    pub const LAND_PART: u32 = 0x100e_32f0;
}

/// 0263's job (10007630), Geosgaeno's side:
/// - 0: as 0262's nodes, and the point 15 behind the mouth over the model's size (Ch_GetDataScale); the carrying
///   task (10007530) with the targets and the swallowed one's node;
/// - 10: its effect motion 0xba; its body pulled up (0.02) by what it takes to look at the targets' middle;
/// - 0xb: past 4 the first burst at the mouth (w 0.05, part 3, sounds 0 and 1); 0xc: past 24 → 0x3c: past 19 the
///   big burst at the point behind the mouth (w 1, part 0); 0x3d: past 44 the last burst at the mouth (w 0.12,
///   part 1) and the point behind the mouth taken off; 0x3e: past 11 → 0x3f: once its motion ends, the motion
///   ended (0x354 0) and the task gone.
fn job_0263(c: &mut Ctx, task: u32, o: u32) {
    use m0263::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let tick = |c: &mut Ctx| {
        let n = c.u32(o + 0x2c).wrapping_add(1);
        c.set_u32(o + 0x2c, n);
    };
    let frames = c.u32(o + 0x2c) as i32;
    let state = c.u32(o + 0x18);
    match state {
        0 | 10 => {
            let attacker = c.u32(f.attacker);
            if state == 0 {
                c.chr_init(CHR, root, attacker, 0);
                let body = c.u32(CHR + 0x54);
                c.bone_mat_init(MOUTH_MAT, root, [f.parts_place, f.parts_angles, f.parts_scale], body, 0xc);
                c.vec_init(FRONT_OFFSET, Class::Vec, root, [0.0, 0.0, 15.0, 1.0]);
                c.rt_pos_init(FRONT, root, FRONT_OFFSET, MOUTH_MAT);
                let h = c.h.api.as_deref().map_or(0, |x| x.chr_handle(attacker as u8));
                c.bone_pos_init(MOUTH, root, h, 0xc);
                c.chr_ang_init(FACING, root, attacker as u8);
                c.ofs_ivec_init(ANGLES, root, FACING, [0x1555, 0, 0]);
                let size = c.h.api.as_deref().map_or(1.0, |x| x.data_scale(body));
                c.vec_init(OUT_OFFSET, Class::Vec, root, [0.0, 0.0, -15.0 / size, 1.0]);
                c.rt_pos_init(OUT, root, OUT_OFFSET, MOUTH_MAT);
                carry_start_0263(c);
                c.set_u32(o + 0x18, 10);
            }
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_motion(attacker as u8, 0xba);
            }
            let base = c.vec(f.parts_place + 0x1c);
            let middle = c.targets_middle(TGTS, base);
            let h = c.chr_lift(CHR, middle, 0xffff_f8e4);
            c.chr_pull(CHR, [0.0, h, 0.0], f32::from_bits(0x3ca3_d70a));
            c.set_u32(o + 0x18, 0xb);
            c.set_u32(o + 0x2c, 0);
            tick(c);
        }
        0xb if frames > 4 => {
            c.vec_init(BURST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3d4c_cccd)]);
            c.std_mat_init(BURST_MAT, root, f.parts_mat, MOUTH, ANGLES, BURST_SCALE);
            c.set_u8(BURST_MAT + 0x148, 1);
            c.file_part(BURST_PART, BURST_MAT, 3);
            c.file_se(SOUNDS[0], BURST_MAT, 0);
            c.file_se(SOUNDS[1], BURST_MAT, 1);
            c.set_u32(o + 0x18, 0xc);
            c.frames_from_one(o);
        }
        0xc if frames > 0x18 => {
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 0x3c);
        }
        0x3c if frames > 0x13 => {
            c.vec_init(OUT_SCALE, Class::Vec, root, [1.0; 4]);
            c.std_mat_init(OUT_MAT, root, f.parts_mat, OUT, f.parts_angles, OUT_SCALE);
            c.set_u8(OUT_MAT + 0x148, 1);
            c.file_part(OUT_PART, OUT_MAT, 0);
            c.set_u32(o + 0x18, 0x3d);
            c.frames_from_one(o);
        }
        0x3d if frames > 0x2c => {
            c.vec_init(LAST_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3df5_c28f)]);
            c.std_mat_init(LAST_MAT, root, f.parts_mat, MOUTH, ANGLES, LAST_SCALE);
            c.set_u8(LAST_MAT + 0x148, 1);
            c.file_part(LAST_PART, LAST_MAT, 1);
            c.unlink(OUT);
            c.set_u32(o + 0x18, 0x3e);
            c.frames_from_one(o);
        }
        0x3e if frames > 0xb => {
            tick(c);
            c.set_u32(o + 0x18, 0x3f);
        }
        0x3f => {
            let attacker = c.u32(f.attacker) as u8;
            if c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) != 0 {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(attacker, 0);
                }
                tick(c);
                c.set_u32(o + 0x18, 10000);
                return;
            }
            tick(c);
        }
        10000 => {
            c.item_remove(task);
            tick(c);
        }
        _ => tick(c),
    }
}

/// 0263's carrying task (10007530): its targets (flags 1); the swallowed one the target whose slot is the
/// attacker's record's +0xe0c (0xafc).
fn carry_start_0263(c: &mut Ctx) {
    use m0263::*;
    let f = c.eg.layout.file;
    c.task_add(CARRY_TASK, CARRY_JOB, CARRY_TASK);
    let id = c.u32(f.id);
    c.tgts_init(TGTS, f.roots[0], id, 0, 1);
    let attacker = c.u32(f.attacker) as u8;
    let held = c.h.api.as_deref().map_or(0, |x| x.record_u8(attacker, 0xe0c));
    for i in 0..c.u32(TGTS + 0x4dc) {
        if c.u32(TGTS + 0x6c + i * 0x98) == u32::from(held) {
            c.set_u32(SWALLOWED, TGTS + 0x1c + i * 0x98);
            break;
        }
    }
    c.set_u32(CARRY_TASK + 0x18, 0);
}

/// 0263's carrying job (10007030), the swallowed one's side:
/// - 0 → 1; 1: past 29 → 10: past 44 its move from Geosgaeno's option point 0xf (0x430) to the point in front of
///   the mouth (speed 0.02), its scale (0.001, w 1), its matrix (the move, Geosgaeno's facing) holding its body,
///   no longer hung on Geosgaeno (0xaf8 −1);
/// - 0xb: the w less 1/15 a frame; past 14 → 0x14: the move again from the mouth to the point behind it (way 0.4),
///   the matrix turned by a spin (±0x40000, ∓0x20000, ±0x10000 eased 0.95), its effect motion 0x10;
/// - 0x15: the w back to 1 by 0.1; past 9 → 0x16: past 24 → 0x1e: the move again from where it is to the
///   targets' middle (way 0.4, speed −0.001); 0x32: past 5 a burst there (w 0.28, part 2) and its body let go;
/// - 0x33: past 4 the hits land (0x3bc(attacker, −5, 0)); 0x34: the big burst's w halved each frame; past 29 →
///   10000: the node off its parent, its end, the task gone.
fn job_carry_0263(c: &mut Ctx, task: u32, o: u32) {
    use m0263::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let tick = |c: &mut Ctx| {
        let n = c.u32(o + 0x2c).wrapping_add(1);
        c.set_u32(o + 0x2c, n);
    };
    let frames = c.u32(o + 0x2c) as i32;
    let state = c.u32(o + 0x18);
    let held = c.u32(SWALLOWED);
    if held == 0 && state >= 10 {
        // (The original reads through a null node here.)
        c.gap("0263: no target is the record's swallowed one (+0xe0c); its carrying task ends");
        c.item_remove(task);
        return;
    }
    match state {
        0 => {
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 1);
        }
        1 if frames > 0x1d => {
            c.set_u32(o + 0x18, 10);
            tick(c);
        }
        10 if frames > 0x2c => {
            c.move_vec_init(MOVE, root, FRONT);
            let h = c.u32(CHR + 0x54);
            let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0xf));
            c.set_vec(MOVE + 0x2c, p);
            c.set_f32(MOVE + 0x48, f32::from_bits(0x3ca3_d70a));
            let small = f32::from_bits(0x3a83_126f);
            c.vec_init(CARRY_SCALE, Class::Vec, root, [small, small, small, 1.0]);
            c.std_mat_init(CARRY_MAT, root, f.parts_mat, MOVE, FACING, CARRY_SCALE);
            c.set_u8(CARRY_MAT + 0x148, 1);
            let slot = c.u32(held + 0x50) as u8;
            c.bind_to_element(slot, -1, 0xf);
            c.chr_hold_by(held, CARRY_MAT);
            c.set_u32(o + 0x18, 0xb);
            c.frames_from_one(o);
        }
        0xb => {
            let w = c.f32(CARRY_SCALE + 0x28) - f32::from_bits(0x3d88_8889);
            c.set_f32(CARRY_SCALE + 0x28, w);
            if frames > 0xe {
                c.set_u32(o + 0x18, 0x14);
            }
            tick(c);
        }
        0x14 => {
            let start = c.vec(MOUTH + 0x1c);
            c.move_vec_again(MOVE, start, OUT, f32::from_bits(0x3ecc_cccd), 0.0);
            c.spin_ang_init(SPIN, root, f32::from_bits(0x3f73_3333), FACING, [0x40000, 0x20000, 0x10000]);
            c.set_u32(CARRY_MAT + mat::ANGLE_NODE, SPIN);
            c.chr_effect_motion(held, 0x10);
            c.set_u32(o + 0x18, 0x15);
            c.frames_from_one(o);
        }
        0x15 => {
            let w = c.f32(CARRY_SCALE + 0x28) + 0.1;
            c.set_f32(CARRY_SCALE + 0x28, if 1.0 <= w { 1.0 } else { w });
            if frames > 9 {
                c.set_u32(o + 0x18, 0x16);
                c.frames_from_one(o);
                return;
            }
            tick(c);
        }
        0x16 if frames > 0x18 => {
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 0x1e);
        }
        0x1e => {
            c.node_init(MIDDLE, Class::Vec, root);
            // (The base is the parts' place node itself, not its value: its first words as floats.)
            let base = c.vec(f.parts_place);
            let m = c.targets_middle(TGTS, base);
            c.set_vec(MIDDLE + 0x1c, m);
            let start = c.vec(MOVE + 0x1c);
            c.move_vec_again(MOVE, start, MIDDLE, f32::from_bits(0x3ecc_cccd), f32::from_bits(0xba83_126f));
            c.frames_from_one(o);
            c.set_u32(o + 0x18, 0x32);
        }
        0x32 if frames > 5 => {
            c.vec_init(LAND_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3e8f_5c29)]);
            c.std_mat_init(LAND_MAT, root, f.parts_mat, MIDDLE, f.parts_angles, LAND_SCALE);
            c.file_part(LAND_PART, LAND_MAT, 2);
            c.chr_let_go(held);
            c.set_u32(o + 0x18, 0x33);
            c.frames_from_one(o);
        }
        0x33 if frames > 4 => {
            let attacker = c.u32(f.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, -5, 0);
            }
            c.set_u32(o + 0x18, 0x34);
            c.frames_from_one(o);
        }
        0x34 => {
            let w = c.f32(OUT_SCALE + 0x28) * 0.5;
            c.set_f32(OUT_SCALE + 0x28, w);
            if frames > 0x1d {
                c.set_u32(o + 0x18, 10000);
            }
            tick(c);
        }
        10000 => {
            c.unlink(held);
            c.chr_end(held);
            c.item_remove(task);
            tick(c);
        }
        _ => tick(c),
    }
}

// 0144.

mod m0144 {
    pub const TGTS: u32 = 0x1030_85c0;
    pub const COLOUR: u32 = 0x1030_8ac0;
    /// The place nodes (EgoChrPos2), scales (EgoVec), matrices (EgoStdMat), parts and the sound.
    pub const PLACES: [u32; 3] = [0x1030_8d00, 0x1030_8d44, 0x1030_8d88];
    pub const SCALES: [u32; 4] = [0x1030_8320, 0x1030_834c, 0x1030_8378, 0x1030_83a4];
    pub const MATS: [u32; 4] = [0x1030_8e40, 0x1030_8f8c, 0x1030_90d8, 0x1030_9224];
    pub const PARTS: [u32; 4] = [0x1008_7dd0, 0x1008_7ed0, 0x1008_7fd0, 0x1008_80d0];
    pub const SOUND: u32 = 0x1030_8e00;
}

/// 0144's job (10006780), a state machine (a wait that is over runs the next state in the same frame):
/// - 0: the targets (+0x4ec 1) and a colour ramp easing the multipliers to 1/3 (0.03 a frame); then 10: at the
///   current target's +0x694 place 26 up, part 3 (scale w 1.5) and the file's sound 0;
/// - 20 frames later (0x14): at its top, part 0 (scale 1); 25 later (0x1e): at its centre 1.5 up, part 1
///   (scale w 1.2); 30 later (0x28): at its top again, part 2 (scale 1);
/// - 25 later (0x29): the colours back (0.025 a frame, to 1) and the task ends.
fn job_0144(c: &mut Ctx, task: u32, o: u32) {
    use m0144::*;
    let f = c.eg.layout.file;
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    let done = |c: &mut Ctx| {
        let s = c.u32(o + 0x18).wrapping_add(1);
        c.set_u32(o + 0x18, s);
        c.set_u32(o + 0x28, 1);
    };
    let chr = |c: &Ctx| TGTS + 0x1c + c.u32(o + 0x24).wrapping_mul(0x98);
    let wait = |c: &mut Ctx, n: i32, next: u32| -> bool {
        if (c.u32(o + 0x28) as i32) < n {
            return false;
        }
        c.set_u32(o + 0x18, next);
        true
    };
    loop {
        let state = c.u32(o + 0x18);
        if state > 10000 {
            return end(c);
        }
        if state == 10000 {
            c.item_remove(task);
            return end(c);
        }
        match state {
            0 | 10 => {
                if state == 0 {
                    let id = c.u32(f.id);
                    c.tgts_init(TGTS, f.roots[0], id, 0, 1);
                    c.colour_init(COLOUR, f.roots[0]);
                    let fl = c.u32(COLOUR + 0xac) | 1;
                    c.set_u32(COLOUR + 0xac, fl);
                    c.set_vec(COLOUR + 0x1c, [1.0; 4]);
                    c.set_vec(COLOUR + 0x2c, [f32::from_bits(0x3eaa_aaab); 4]);
                    c.set_f32(COLOUR + 0x9c, f32::from_bits(0x3cf5_c28f));
                    c.set_f32(COLOUR + 0xa0, 0.0);
                    c.set_u32(o + 0x18, 10);
                }
                let target = chr(c);
                let place = PLACES[0];
                c.chr_pos2_init(place, f.roots[0], target);
                c.set_u8(place + 0x40, 0);
                c.set_f32(place + 0x30, -26.0);
                c.vec_init(SCALES[0], Class::Vec, f.roots[0], [1.0, 1.0, 1.0, 1.5]);
                c.std_mat_init(MATS[0], f.roots[0], f.parts_mat, place, f.parts_angles, SCALES[0]);
                c.set_u8(MATS[0] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[0], f.roots[1], MATS[0], group, f.env, 3);
                c.se_init(SOUND, f.roots[0], MATS[0], f.parts_place, f.oef2, 0);
                c.set_u32(SOUND + 0x30, 0);
                c.set_u32(SOUND + 0x2c, 1);
                return done(c);
            }
            11 => {
                if !wait(c, 0x14, 0x14) {
                    return end(c);
                }
            }
            0x14 => {
                let place = PLACES[1];
                c.chr_pos2_init(place, f.roots[0], chr(c));
                c.set_u8(place + 0x40, 4);
                c.set_f32(place + 0x30, -0.0);
                c.vec_init(SCALES[1], Class::Vec, f.roots[0], [1.0; 4]);
                c.std_mat_init(MATS[1], f.roots[0], f.parts_mat, place, f.parts_angles, SCALES[1]);
                c.set_u8(MATS[1] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[1], f.roots[1], MATS[1], group, f.env, 0);
                return done(c);
            }
            0x15 => {
                if !wait(c, 0x19, 0x1e) {
                    return end(c);
                }
            }
            0x1e => {
                let place = PLACES[2];
                c.chr_pos2_init(place, f.roots[0], chr(c));
                c.set_u8(place + 0x40, 3);
                c.set_f32(place + 0x30, -1.5);
                c.vec_init(SCALES[2], Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(0x3f99_999a)]);
                c.std_mat_init(MATS[2], f.roots[0], f.parts_mat, place, f.parts_angles, SCALES[2]);
                c.set_u8(MATS[2] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[2], f.roots[1], MATS[2], group, f.env, 1);
                return done(c);
            }
            0x1f => {
                if !wait(c, 0x1e, 0x28) {
                    return end(c);
                }
            }
            0x28 => {
                c.vec_init(SCALES[3], Class::Vec, f.roots[0], [1.0; 4]);
                c.std_mat_init(MATS[3], f.roots[0], f.parts_mat, PLACES[1], f.parts_angles, SCALES[3]);
                c.set_u8(MATS[3] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[3], f.roots[1], MATS[3], group, f.env, 2);
                return done(c);
            }
            0x29 => {
                if (c.u32(o + 0x28) as i32) < 0x19 {
                    return end(c);
                }
                c.set_vec(COLOUR + 0x2c, [1.0; 4]);
                c.colour_ramp_end(COLOUR, f32::from_bits(0x3ccc_cccd), 1.0);
                c.set_u32(o + 0x18, 10000);
            }
            0x2a => {
                if !wait(c, 0x41, 10000) {
                    return end(c);
                }
            }
            _ => return end(c),
        }
    }
}

// 0295.

mod m0295 {
    /// The first target's centre (EgoChrPos), slot 0x14's option point 13 (EgoOptpos) and its snapshot, the
    /// unused angle node, the bursts' scales, matrices and parts, the two sounds.
    pub const CENTRE: u32 = 0x1032_e720;
    pub const POINT: u32 = 0x1032_e980;
    pub const SNAPSHOT: u32 = 0x1032_e498;
    pub const ANGLES: u32 = 0x1032_e4e0;
    pub const SCALES: [u32; 2] = [0x1032_e440, 0x1032_e46c];
    pub const MATS: [u32; 2] = [0x1032_e9c0, 0x1032_eb0c];
    pub const PARTS: [u32; 2] = [0x100a_e0f0, 0x100a_e1f0];
    pub const SOUNDS: [u32; 2] = [0x1032_e900, 0x1032_e938];
    /// The handle of slot 0x14 kept.
    pub const HANDLE: u32 = 0x1032_ec58;
}

/// 0295's job (100075d0): slot 0x14 (the first enemy) plays motions 0xb0..0xb5 in turn, each after the last
/// ends (0x66c), with a timed move toward the first target (0xaf4 kind 0xb over 30 frames, short 70, then kind 1
/// over 28) and a turn to it (0x864); a second after 0xb1, part 1 at its option point 13 with sounds 0 and 1;
/// on 0xb2 the point is kept where it is; 0.4 s later part 0 at the target's centre and the hits (0x3bc
/// (attacker, −5, 0)); after 0xb5 the motion ends (0x354) and the task with it. +0x20 is the time.
fn job_0295(c: &mut Ctx, task: u32, o: u32) {
    use m0295::*;
    let f = c.eg.layout.file;
    c.set_u32(o + 0x28, c.u32(o + 0x28).wrapping_add(1));
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let target = c.u8(f.targets);
    let motion = |c: &mut Ctx, m: u32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(0x14, m);
        }
    };
    let ended = |c: &Ctx| c.h.api.as_deref().map_or(0, |x| x.motion_check(0x14)) != 0;
    let time = |c: &Ctx| c.f32(o + 0x20);
    let mut state = c.u32(o + 0x18);
    if state > 10000 {
        return;
    }
    loop {
        match state {
            10000 => {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(0x14, 0);
                }
                c.item_remove(task);
                return;
            }
            0 | 10 => {
                if state == 0 {
                    c.node_init(CENTRE, Class::ChrPos, f.roots[0]);
                    c.set_f32(CENTRE + 0x28, 1.0);
                    c.set_u8(CENTRE + 0x2d, 0);
                    c.set_u8(CENTRE + 0x2c, target);
                    let b = c.u8(CENTRE + 0x2d) | 1;
                    c.set_u8(CENTRE + 0x2d, b);
                    let h = c.h.api.as_deref().map_or(0, |x| x.chr_handle(0x14));
                    c.set_u32(HANDLE, h);
                    c.node_init(POINT, Class::Optpos, f.roots[0]);
                    c.set_f32(POINT + 0x28, 1.0);
                    c.set_u32(POINT + 0x2c, h);
                    c.set_u32(POINT + 0x30, 0xd);
                    c.set_u32(o + 0x18, 10);
                }
                motion(c, 0xb0);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.timed_move(0x14, 0xb, target, 0.0, 0x1e, 0x40, 0x10, 70.0, 1.0, 0.0, 0.0);
                    api.turn(0x14, 2, 0, target, 5, 0xf);
                }
                state = 0x14;
                c.set_u32(o + 0x18, state);
            }
            0x14 => {
                if !ended(c) {
                    return;
                }
                motion(c, 0xb1);
                state = 0x1e;
                c.set_u32(o + 0x18, state);
                c.set_f32(o + 0x20, 0.0);
            }
            0x1e => {
                if 1.0 > time(c) {
                    return;
                }
                c.node_init(ANGLES, Class::IVec, f.roots[0]);
                c.vec_init(
                    SCALES[0],
                    Class::Vec,
                    f.roots[0],
                    [0x3f8c_cccd, 0x3fa6_6666, 0x3f8c_cccd, 0x3e2e_147b].map(f32::from_bits),
                );
                c.std_mat_init(MATS[0], f.roots[0], f.parts_mat, POINT, f.parts_angles, SCALES[0]);
                c.set_u8(MATS[0] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[0], f.roots[1], MATS[0], group, f.env, 1);
                for (i, &se) in SOUNDS.iter().enumerate() {
                    c.se_init(se, f.roots[0], MATS[0], f.parts_place, f.oef2, i as u32);
                    let fl = c.u32(se + 0x2c) | 1;
                    c.set_u32(se + 0x2c, fl);
                    c.set_u32(se + 0x30, 0);
                }
                c.set_f32(o + 0x20, 0.0);
                state = 0x28;
                c.set_u32(o + 0x18, state);
            }
            0x28 => {
                if !ended(c) {
                    return;
                }
                motion(c, 0xb2);
                c.node_init(SNAPSHOT, Class::Vec, f.roots[0]);
                let p = c.vec(POINT + 0x1c);
                c.set_vec(SNAPSHOT + 0x1c, p);
                c.set_u32(MATS[0] + 0x13c, SNAPSHOT);
                state = 0x32;
                c.set_u32(o + 0x18, state);
            }
            0x29 | 0x32 => {
                if 0.4 > time(c) {
                    return;
                }
                c.vec_init(SCALES[1], Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(0x3e23_d70a)]);
                c.std_mat_init(MATS[1], f.roots[0], f.parts_mat, CENTRE, f.parts_angles, SCALES[1]);
                c.set_u8(MATS[1] + 0x148, 1);
                let group = c.eg.group;
                c.part_init(PARTS[1], f.roots[1], MATS[1], group, f.env, 0);
                let attacker = c.u32(f.attacker) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, -5, 0);
                }
                state += 1;
                c.set_u32(o + 0x18, state);
                c.set_f32(o + 0x20, 0.0);
            }
            0x33 => {
                if 1.0 > time(c) {
                    return;
                }
                motion(c, 0xb3);
                state = 0x3c;
                c.set_u32(o + 0x18, state);
            }
            0x3c => {
                if !ended(c) {
                    return;
                }
                motion(c, 0xb4);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.timed_move(
                        0x14,
                        1,
                        target,
                        0.0,
                        0x1c,
                        0x40,
                        0x10,
                        0.0,
                        f32::from_bits(0x3f33_3333),
                        0.0,
                        0.0,
                    );
                }
                state += 1;
                c.set_u32(o + 0x18, state);
            }
            0x3d => {
                if !ended(c) {
                    return;
                }
                motion(c, 0xb5);
                state += 1;
                c.set_u32(o + 0x18, state);
            }
            0x3e => {
                if !ended(c) {
                    return;
                }
                state = 10000;
                c.set_u32(o + 0x18, state);
            }
            _ => return,
        }
    }
}

// The burst job of 0332's shape.

/// One file's values for [`job_burst_g`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstG {
    pub tgts: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0332 (10006550): the targets, then every 26 frames a target's hits (0x3bc(id, its slot,
/// 0)) and a burst at its option point 0x11 (scale (1, 1, 1, 0.3), matrix order 1, part 0, sound 0); the task
/// ends with the last.
fn job_burst_g(c: &mut Ctx, v: JobBurstG, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let state = c.u32(o + 0x18);
    c.set_u32(o + 0x28, c.u32(o + 0x28).wrapping_add(1));
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    if state < 12 {
        if state != 11 {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                c.set_u32(o + 0x18, 10);
            } else if state != 10 {
                return end(c);
            }
            let s = c.u32(o + 0x18).wrapping_add(1);
            c.set_u32(o + 0x18, s);
            c.set_u32(o + 0x28, 0x19);
            c.set_u32(o + 0x24, 0);
        }
        if 0x19 < c.u32(o + 0x28) as i32 {
            let i = c.u32(o + 0x24);
            let chr = v.tgts + 0x1c + i * 0x98;
            let (id, slot) = (c.u32(f.id) as u8, c.u32(chr + 0x50) as i32);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(id, slot, 0);
            }
            let place = v.places + i * 0x2c;
            c.node_init(place, Class::Vec, f.roots[0]);
            let h = c.u32(chr + 0x54);
            let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
            c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
            let scale = v.scales + i * 0x2c;
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(0x3e99_999a)]);
            let m = v.mats + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            c.set_u8(m + 0x148, 1);
            let group = c.eg.group;
            c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, 0);
            let se = v.sounds + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            let i = i + 1;
            c.set_u32(o + 0x24, i);
            if (c.u32(v.tgts + 0x4dc) as i32) <= i as i32 {
                c.set_u32(o + 0x18, 10000);
            }
            c.set_u32(o + 0x28, 1);
            return;
        }
    } else if state == 10000 {
        c.item_remove(task);
    }
    end(c);
}

/// The 0332-shaped files' values.
pub fn burst_g_values(magic: u32) -> Option<JobBurstG> {
    super::ego_layouts::JOBS_BURSTG.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// 0333.

mod m0333 {
    pub const TGTS: u32 = 0x1030_5f80;
    pub const PLACES: u32 = 0x1030_52a0;
    pub const SCALES: u32 = 0x1030_47a0;
    pub const MATS: u32 = 0x1030_9560;
    pub const PARTS: u32 = 0x1008_0650;
    pub const SOUNDS: u32 = 0x1030_8760;
}

/// 0333's job (10006650): per target, 26 frames apart: a burst at its option point 0x11 (a target on the
/// ground (not one of the kinds 0x1071 0x1081 0x1083 0x1088–0x108a 0x108c, not kept at a height (0x858))
/// at its ground 0.2 up, part 0; else part 1), scale 1, matrix order 1 under the parts' matrix, sound 0; 21
/// frames later its hits (0x3bc(id, its slot, 0)); the task ends after the last target's.
fn job_0333(c: &mut Ctx, task: u32, o: u32) {
    use m0333::*;
    let f = c.eg.layout.file;
    c.set_u32(o + 0x28, c.u32(o + 0x28).wrapping_add(1));
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    let state = c.u32(o + 0x18);
    match state {
        0 | 10 | 0xb => {
            if state == 0 {
                let id = c.u32(f.id);
                c.tgts_init(TGTS, f.roots[0], id, 0, 0);
                c.set_u32(o + 0x18, 10);
            }
            if state != 0xb {
                c.set_u32(o + 0x18, 0xb);
                c.set_u32(o + 0x28, 0x19);
                c.set_u32(o + 0x24, 0);
            }
            if c.u32(o + 0x28) as i32 <= 0x19 {
                return end(c);
            }
            let i = c.u32(o + 0x24);
            let place = PLACES + i * 0x2c;
            let scale = SCALES + i * 0x2c;
            c.node_init(place, Class::Vec, f.roots[0]);
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
            let m = MATS + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            c.set_u8(m + 0x148, 1);
            let chr = TGTS + 0x1c + i * 0x98;
            let slot = c.u32(chr + 0x50) as u8;
            let h = c.u32(chr + 0x54);
            let raised = c.h.api.as_deref().is_some_and(|x| {
                matches!(x.chr_id(slot), 0x1071 | 0x1081 | 0x1083 | 0x1088 | 0x1089 | 0x108a | 0x108c)
                    || x.height_mode(slot) != 0
            });
            let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
            c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
            if !raised {
                let g = c.h.api.as_deref().map_or(0.0, |x| x.chr_ground(h));
                c.set_f32(place + 0x20, g - 0.2);
            }
            let group = c.eg.group;
            c.part_init(PARTS + i * 0x100, f.roots[1], m, group, f.env, u32::from(raised));
            let se = SOUNDS + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            c.set_u32(o + 0x18, 0xc);
            c.set_u32(o + 0x28, 1);
        }
        0xc => {
            if 0x14 < c.u32(o + 0x28) as i32 {
                let i = c.u32(o + 0x24);
                let (id, slot) = (c.u32(f.id) as u8, c.u32(TGTS + 0x1c + i * 0x98 + 0x50) as i32);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(id, slot, 0);
                }
                let i = i + 1;
                c.set_u32(o + 0x24, i);
                if (c.u32(TGTS + 0x4dc) as i32) <= i as i32 {
                    c.item_remove(task);
                }
                c.set_u32(o + 0x18, 0xb);
            }
            end(c);
        }
        _ => end(c),
    }
}

// The burst jobs of 0398's shape (0398, 0402).

/// One file's values for [`job_burst_h`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstH {
    pub tgts: u32,
    pub colour: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
    /// The frames before each burst, its scale w (bits), its part.
    pub delay: u32,
    pub scale_w: u32,
    pub part: u32,
}

/// One file's values for 0399's shape: 0398's with the targets on the ground placed at it (part 0, else 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBurstI {
    pub tgts: u32,
    pub colour: u32,
    pub places: u32,
    pub scales: u32,
    pub mats: u32,
    pub parts: u32,
    pub sounds: u32,
}

/// The burst job of 0398 (10006960): the targets and a colour ramp to half (0.1 a frame); per target a burst
/// (`delay` frames on: at its option point 0x11, scale (1, 1, 1, w), matrix order 1, the part, sound 0) and 21
/// frames later its hits (0x3bc(attacker, its slot, 0)); 80 frames after the last the colours back (0.025 a
/// frame, to 1) and the task ends.
fn job_burst_h(c: &mut Ctx, v: JobBurstH, ground: bool, task: u32, o: u32) {
    let f = c.eg.layout.file;
    let frames = c.u32(o + 0x28).wrapping_add(1);
    c.set_u32(o + 0x28, frames);
    let state = c.u32(o + 0x18);
    for at in [0x1c, 0x20] {
        let t = c.f32(o + at) + 0.033_333_335;
        c.set_f32(o + at, t);
    }
    let end = |c: &mut Ctx| {
        let n = c.u32(o + 0x28).wrapping_add(1);
        c.set_u32(o + 0x28, n);
    };
    let frames = frames as i32;
    match state {
        0 | 10 | 11 => {
            if state != 11 {
                if state == 0 {
                    let id = c.u32(f.id);
                    c.tgts_init(v.tgts, f.roots[0], id, 0, 0);
                    c.colour_init(v.colour, f.roots[1]);
                    for k in 0..3 {
                        c.set_f32(v.colour + 0x2c + 4 * k, 0.5);
                    }
                    for k in 0..4 {
                        c.set_f32(v.colour + 0x5c + 4 * k, 0.5);
                    }
                    c.colour_ramp(v.colour, 0.1);
                    c.set_u32(o + 0x18, 10);
                }
                c.set_u32(o + 0x18, 11);
                c.set_u32(o + 0x28, 100);
                c.set_u32(o + 0x24, 0);
            }
            if c.u32(o + 0x28) as i32 <= v.delay as i32 {
                return end(c);
            }
            let i = c.u32(o + 0x24);
            let chr = v.tgts + 0x1c + i * 0x98;
            let place = v.places + i * 0x2c;
            c.node_init(place, Class::Vec, f.roots[0]);
            let h = c.u32(chr + 0x54);
            let scale = v.scales + i * 0x2c;
            if !ground {
                let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
                c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
            }
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(v.scale_w)]);
            let m = v.mats + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            c.set_u8(m + 0x148, 1);
            let mut part = v.part;
            if ground {
                part = u32::from(raised_place(c, chr, place));
            }
            let group = c.eg.group;
            c.part_init(v.parts + i * 0x100, f.roots[1], m, group, f.env, part);
            let se = v.sounds + i * 0x38;
            c.se_init(se, f.roots[0], m, f.parts_place, f.oef2, 0);
            let fl = c.u32(se + 0x2c) | 1;
            c.set_u32(se + 0x2c, fl);
            c.set_u32(se + 0x30, 0);
            c.set_u32(o + 0x18, 12);
            c.set_u32(o + 0x28, 1);
        }
        12 => {
            if frames <= 0x14 {
                return end(c);
            }
            let i = c.u32(o + 0x24);
            let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(v.tgts + 0x1c + i * 0x98 + 0x50) as i32);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, slot, 0);
            }
            let i = i + 1;
            c.set_u32(o + 0x24, i);
            c.set_u32(o + 0x18, if (i as i32) < c.u32(v.tgts + 0x4dc) as i32 { 11 } else { 13 });
            end(c);
        }
        13 => {
            if frames <= 0x50 {
                return end(c);
            }
            for k in 0..3 {
                c.set_f32(v.colour + 0x2c + 4 * k, 1.0);
            }
            for k in 0..4 {
                c.set_f32(v.colour + 0x5c + 4 * k, 1.0);
            }
            c.colour_ramp_end(v.colour, 0.025, 1.0);
            end(c);
            c.set_u32(o + 0x18, 10000);
        }
        10000 => {
            c.item_remove(task);
            end(c);
        }
        _ => end(c),
    }
}

/// Whether the target is kept up (its kind 0x1071 0x1081 0x1083 0x1088–0x108a 0x108c, or a height mode (0x858)).
fn kept_up(c: &Ctx, slot: u8) -> bool {
    c.h.api.as_deref().is_some_and(|x| {
        matches!(x.chr_id(slot), 0x1071 | 0x1081 | 0x1083 | 0x1088 | 0x1089 | 0x108a | 0x108c)
            || x.height_mode(slot) != 0
    })
}

/// 100064a0 in 0399 (100062b0 in 0333): whether the target is kept up ([`kept_up`]); the place its option point 0x11, a target on the ground's
/// lowered to its ground 0.2 up.
fn raised_place(c: &mut Ctx, chr: u32, place: u32) -> bool {
    let slot = c.u32(chr + 0x50) as u8;
    let h = c.u32(chr + 0x54);
    let raised = kept_up(c, slot);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
    if !raised {
        let g = c.h.api.as_deref().map_or(0.0, |x| x.chr_ground(h));
        c.set_f32(place + 0x20, g - 0.2);
    }
    raised
}

/// The 0459-shaped files' values (as 0398's: delay 15, scale 1, part 0).
pub fn burst_j_values(magic: u32) -> Option<JobBurstH> {
    let v = super::ego_layouts::JOBS_BURSTJ.iter().find(|j| j.0 == magic)?.1;
    Some(JobBurstH {
        tgts: v.tgts,
        colour: v.colour,
        places: v.places,
        scales: v.scales,
        mats: v.mats,
        parts: v.parts,
        sounds: v.sounds,
        delay: 0xf,
        scale_w: 0x3f80_0000,
        part: 0,
    })
}

/// The 0399-shaped files' values (as 0398's: delay 25, scale 1).
pub fn burst_i_values(magic: u32) -> Option<JobBurstH> {
    let v = super::ego_layouts::JOBS_BURSTI.iter().find(|j| j.0 == magic)?.1;
    Some(JobBurstH {
        tgts: v.tgts,
        colour: v.colour,
        places: v.places,
        scales: v.scales,
        mats: v.mats,
        parts: v.parts,
        sounds: v.sounds,
        delay: 0x19,
        scale_w: 0x3f80_0000,
        part: 0,
    })
}

/// The 0398-shaped files' values.
pub fn burst_h_values(magic: u32) -> Option<JobBurstH> {
    super::ego_layouts::JOBS_BURSTH.iter().find(|j| j.0 == magic).map(|j| j.1)
}

// The hit jobs of 0620's shape (10 files; their spawners differ: 0620 / 0676's ported).

/// One file's values for [`job_hits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobHits {
    /// The targets node and the colour ramp; the spawner (its kind by file) and its bursts' task job.
    pub tgts: u32,
    pub colour: u32,
    pub spawner: u32,
    /// The colour ramp's target (bits).
    pub dim: u32,
    /// The frames from a hit to the next and from the last one to the colours back; the attacker's motion after
    /// the last hit (0 for none: the job ends at once instead of with the motion).
    pub wait: u32,
    pub end: u32,
    pub motion: u32,
    pub sub_job: u32,
    /// The spawner's kind (by its shape; 0 unknown) and the burst slots' geometry in the task object (the first
    /// slot, the stride, the free marker's offset in a slot).
    pub spawn_kind: u32,
    pub slot_base: u32,
    pub slot_stride: u32,
    pub slot_free: u32,
    /// The burst's size factor (its scale's w: the size times this; bits) and its late hit's time (s; bits; 0
    /// for kind 1, whose hit is at once).
    pub size: u32,
    pub late: u32,
}

/// The hit-shaped files' values (0620's shape; 0412's: a motion of the attacker's after the last hit, the end once
/// it is over).
pub fn hits_values(magic: u32) -> Option<JobHits> {
    let (a, b) = (super::ego_layouts::JOBS_HITS, super::ego_layouts::JOBS_HITS2);
    a.iter().chain(b).chain(&FURIES).find(|j| j.0 == magic).map(|j| j.1)
}

/// The hit jobs of Lulu's Fira Fury and the Heat Blaster (10007210 in 0411 and 0674: the hit-shaped files' with a burst
/// of its own; the Heat Blaster without the closing motion), and of Fire, Thunder and Water Fury (10006c30 in 0493, 10006960 in 0495, 10006a20 in 0500): as the
/// hit-shaped files' with no colour ramp (`colour` 0), the attacker's motion right after the last hit.
const FURIES: [(u32, JobHits); 5] = [
    (
        411,
        JobHits {
            tgts: 0x102f_bf20,
            colour: 0x102f_c420,
            spawner: 0x1000_6d30,
            dim: 0.5f32.to_bits(),
            wait: 0x16,
            end: 0x28,
            motion: 0x6a,
            sub_job: 0x1000_6af0,
            spawn_kind: SPAWN_FIRA,
            slot_base: 0x70,
            slot_stride: 0x5c0,
            slot_free: 0x574,
            size: 0,
            late: 0.25f32.to_bits(),
        },
    ),
    (
        674,
        JobHits {
            tgts: 0x102f_bf20,
            colour: 0x102f_c420,
            spawner: 0x1000_6d30,
            dim: 0.5f32.to_bits(),
            wait: 0x16,
            end: 0x28,
            motion: 0,
            sub_job: 0x1000_6af0,
            spawn_kind: SPAWN_FIRA,
            slot_base: 0x70,
            slot_stride: 0x5c0,
            slot_free: 0x574,
            size: 0,
            late: 0.25f32.to_bits(),
        },
    ),
    (
        493,
        JobHits {
            tgts: 0x102d_4be0,
            colour: 0,
            spawner: 0x1000_6ae0,
            dim: 0,
            wait: 0x14,
            end: 0,
            motion: 0x6a,
            sub_job: 0x1000_65a0,
            spawn_kind: SPAWN_FOUR,
            slot_base: 0x70,
            slot_stride: 0xb30,
            slot_free: 0xae8,
            size: 0,
            late: 0,
        },
    ),
    (
        495,
        JobHits {
            tgts: 0x1030_b200,
            colour: 0,
            spawner: 0x1000_6640,
            dim: 0,
            wait: 0x11,
            end: 0,
            motion: 0x6a,
            sub_job: 0x1000_65b0,
            spawn_kind: 1,
            slot_base: 0x70,
            slot_stride: 0x310,
            slot_free: 0x2d0,
            size: 0.2f32.to_bits(),
            late: 0,
        },
    ),
    (
        500,
        JobHits {
            tgts: 0x1030_8740,
            colour: 0,
            spawner: 0x1000_6680,
            dim: 0,
            wait: 0x11,
            end: 0,
            motion: 0x6a,
            sub_job: 0x1000_65b0,
            spawn_kind: 2,
            slot_base: 0x70,
            slot_stride: 0x310,
            slot_free: 0x2d0,
            size: 1.1f32.to_bits(),
            late: 0.5f32.to_bits(),
        },
    ),
];

/// 0493's spawner (a burst of four parts; the generated kinds end at 8), 0411's (a part, on the ground a second).
const SPAWN_FOUR: u32 = 9;
const SPAWN_FIRA: u32 = 10;
/// The task 0411's spawner gives a burst on a target kept up (one on the ground has the values' `sub_job`).
const FIRA_RAISED: u32 = 0x1000_6a20;

/// 0493's globals: the generated ones with its task and job (its start, 10006f10, binds group 2 and the generator
/// reads the task of group 0's starts only).
pub fn fire_fury_file(file: super::ego::EgoFile) -> super::ego::EgoFile {
    super::ego::EgoFile { task: 0x1005_0570, job: 0x1000_6c30, ..file }
}

/// 0411's and 0674's (their start, 100075e0, binds group 3), as [`fire_fury_file`].
pub fn fira_fury_file(file: super::ego::EgoFile) -> super::ego::EgoFile {
    super::ego::EgoFile { task: 0x1007_9950, job: 0x1000_7210, ..file }
}

/// The hit job (10006d80 in 0620): the targets and a colour ramp to `dim` (0.1 a frame); each target's hits
/// (0x48c's count) weight a random choice of target, and every `wait` frames one hit's burst starts in one of five
/// burst slots (the task object +0x70 + k·the stride, k the hits left mod 5) when it is free; after the last, `end`
/// frames later the colours back (0.05 a frame, to 1) and the task ends. Its object: +0x18 the state, +0x1c..
/// the weights, +0x3c the wait, +0x40 the frames, +0x44 the hits left, +0x48.. each target's (a Fury counts no
/// frames: the hits left at +0x40, each target's from +0x44).
fn job_hits(c: &mut Ctx, v: JobHits, task: u32, o: u32) {
    let (motion, colours) = (v.motion != 0, v.colour != 0);
    let left_at = if colours { o + 0x44 } else { o + 0x40 };
    let each_at = left_at + 4;
    let f = c.eg.layout.file;
    let end = |c: &mut Ctx| {
        if !colours {
            return;
        }
        let n = c.u32(o + 0x40).wrapping_add(1);
        c.set_u32(o + 0x40, n);
    };
    let count = |c: &Ctx| c.u32(v.tgts + 0x4dc) as i32;
    let weights = |c: &mut Ctx| {
        let total = c.u32(left_at) as i32 as f32;
        for i in 0..count(c).max(0) as u32 {
            let w = c.u32(each_at + 4 * i) as i32 as f32 / total;
            c.set_f32(o + 0x1c + 4 * i, w);
        }
    };
    let state = c.u32(o + 0x18);
    match state {
        0 | 10 | 11 => {
            if state != 11 {
                if state == 0 {
                    let id = c.u32(f.id);
                    c.tgts_init(v.tgts, f.roots[0], id, 0, 1);
                    if colours {
                        c.colour_init(v.colour, f.roots[1]);
                        let dim = f32::from_bits(v.dim);
                        for k in 0..3 {
                            c.set_f32(v.colour + 0x2c + 4 * k, dim);
                        }
                        for k in 0..4 {
                            c.set_f32(v.colour + 0x5c + 4 * k, dim);
                        }
                        c.colour_ramp(v.colour, 0.1);
                    }
                    c.set_u32(o + 0x18, 10);
                }
                c.set_u32(left_at, 0);
                let attacker = c.u32(f.attacker) as u8;
                for i in 0..count(c).max(0) as u32 {
                    let slot = c.u32(v.tgts + 0x1c + i * 0x98 + 0x50) as u8;
                    let n = c.h.api.as_deref().map_or(0, |x| x.damage_info(attacker, slot)[0]);
                    c.set_u32(each_at + 4 * i, n as u32);
                    let t = c.u32(left_at).wrapping_add(n as u32);
                    c.set_u32(left_at, t);
                }
                weights(c);
                for k in 0..6 {
                    c.set_u32(o + v.slot_base + v.slot_free + k * v.slot_stride, 0xff);
                }
                c.set_u32(o + 0x18, 11);
                c.set_u32(o + 0x3c, 0);
            }
            let wait = c.u32(o + 0x3c) as i32;
            c.set_u32(o + 0x3c, (wait - 1) as u32);
            if wait > 0 {
                return end(c);
            }
            let k = (c.u32(left_at) as i32).wrapping_rem(5);
            let slot = o + v.slot_base + (k as u32).wrapping_mul(v.slot_stride);
            if c.u32(slot + v.slot_free) != 0xff {
                return end(c);
            }
            let mut r = random_unit(c) - 0.99;
            let mut pick = 0;
            while pick < count(c) - 1 {
                let w = c.f32(o + 0x1c + 4 * pick as u32);
                if w > r {
                    break;
                }
                pick += 1;
                r -= w;
            }
            let scale = (random_unit(c) - 0.99) * 0.4 + 0.8;
            let chr = v.tgts + 0x1c + pick as u32 * 0x98;
            match v.spawn_kind {
                1 | 3 | 8 => hit_burst_a(c, v, slot, chr, scale),
                2 | 5 | 6 => hit_burst_b(c, v, slot, chr, scale),
                4 | 7 => hit_burst_bolt(c, v, slot, chr, scale),
                SPAWN_FOUR => hit_burst_four(c, v, slot, chr, scale),
                SPAWN_FIRA => hit_burst_fira(c, v, slot, chr, scale),
                _ => c.gap("a hit burst's spawner of this kind"),
            }
            let left = c.u32(left_at).wrapping_sub(1);
            c.set_u32(left_at, left);
            if left == 0 {
                if motion {
                    let attacker = c.u32(f.attacker) as u8;
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.effect_motion(attacker, v.motion);
                    }
                }
                if !colours {
                    c.set_u32(o + 0x18, 10000);
                    return;
                }
                c.set_u32(o + 0x18, 12);
                c.set_u32(o + 0x40, 1);
                return;
            }
            let at = each_at + 4 * pick as u32;
            c.set_u32(at, c.u32(at).wrapping_sub(1));
            c.set_u32(o + 0x3c, v.wait);
            weights(c);
            end(c);
        }
        12 => {
            if (c.u32(o + 0x40) as i32) >= v.end as i32 {
                for k in 0..3 {
                    c.set_f32(v.colour + 0x2c + 4 * k, 1.0);
                }
                for k in 0..4 {
                    c.set_f32(v.colour + 0x5c + 4 * k, 1.0);
                }
                c.colour_ramp_end(v.colour, 0.05, 1.0);
                c.set_u32(o + 0x18, 10000);
            }
            end(c);
        }
        10000 => {
            if motion {
                let attacker = c.u32(f.attacker) as u8;
                if c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) == 0 {
                    return end(c);
                }
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(attacker, 0);
                }
            }
            c.item_remove(task);
            end(c);
        }
        _ => end(c),
    }
}

/// 0x4cc: a float in [1, 2) from the master generator.
pub(super) fn random_unit(c: &mut Ctx) -> f32 {
    let r = c.h.api.as_deref_mut().map_or(0, |x| x.effect_random());
    f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000)
}

/// A hit's burst (10006a60 in 0620; kind 3 (0678's) the same with no hit of its own (its task's, late) and
/// part 1; kind 8 (0685's) as kind 3 not shaken in y) in burst slot `s` on character node `chr`, its size `k`:
/// the slot's own task (its job the files' 100069d0: its end), its place at the target's option point 0x11
/// shaken (x, z ±5, y ±2), its scale (1, 1, 1, the file's factor·k), its matrix under the parts' matrix, part 0
/// of the group, sound 0 of the file at the place; the target's hits (0x3bc(attacker, its slot, 0x20)). Slot: +0x20 the part, +0x120 the place,
/// +0x14c the scale, +0x178 the matrix, +0x2c4 its time, +0x2c8 k, +0x2d0 0 while busy (0xff free), +0x2d4 the
/// character node, +0x2d8 the sound.
fn hit_burst_a(c: &mut Ctx, v: JobHits, s: u32, chr: u32, k: f32) {
    let f = c.eg.layout.file;
    let (hit_now, part, shake_y) = (v.spawn_kind == 1, u32::from(v.spawn_kind != 1), v.spawn_kind != 8);
    let job = v.sub_job;
    c.set_u32(s + 8, s);
    c.set_u32(s + 4, s);
    c.task_add(s, job, s);
    let place = s + 0x120;
    c.node_init(place, Class::Vec, f.roots[0]);
    let h = c.u32(chr + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
    let scale = s + 0x14c;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, k * f32::from_bits(v.size)]);
    let m = s + 0x178;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    let group = c.eg.group;
    c.part_init(s + 0x20, f.roots[1], m, group, f.env, part);
    let se = s + 0x2d8;
    c.se_init(se, f.roots[0], f.parts_mat, place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    if hit_now {
        let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(chr + 0x50) as i32);
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_damage_all(attacker, slot, 0x20);
        }
    }
    let jitter = |c: &mut Ctx, at: u32, span: f32, half: f32| {
        let v = ((random_unit(c) - 0.99) * span - half) + c.f32(at);
        c.set_f32(at, v);
    };
    jitter(c, place + 0x1c, 10.0, 5.0);
    if shake_y {
        jitter(c, place + 0x20, 4.0, 2.0);
    }
    jitter(c, place + 0x24, 10.0, 5.0);
    c.set_u32(s + 0x2d4, chr);
    c.set_f32(s + 0x2c8, k);
    c.set_u32(s + 0x2c4, 0);
    c.set_u32(s + 0x2cc, 0);
    c.set_u32(s + 0x2d0, 0);
}

/// A hit burst's end (100069d0 in 0620): its time on; once its part is done (+0x108 bit 2) its nodes out of
/// the tree, its task gone and the slot free.
fn hit_burst_end(c: &mut Ctx, task: u32, s: u32) {
    let t = c.f32(s + 0x2c4) + 0.033_333_335;
    c.set_f32(s + 0x2c4, t);
    if c.u32(s + 0x2d0) == 0 && c.u8(s + 0x108) & 4 != 0 {
        for n in [0x120, 0x14c, 0x178, 0x2d8] {
            c.unlink(s + n);
        }
        c.item_remove(task);
        c.set_u32(s + 0x2d0, 0xff);
    }
}

/// A hit's burst of spawner kinds 2, 5 and 6 (10006aa0 in 0677, 0684, 0621): as kind 1's (its task, place,
/// scale, matrix, part 0, sound 0) with a target on the ground (see [`raised_place`]) at its ground 0.2 up, the
/// place shaken in x and z only, and the hits left to its task (the file's time on, [`hit_burst_end_late`]).
fn hit_burst_b(c: &mut Ctx, v: JobHits, s: u32, chr: u32, k: f32) {
    let f = c.eg.layout.file;
    c.set_u32(s + 8, s);
    c.set_u32(s + 4, s);
    c.task_add(s, v.sub_job, s);
    let place = s + 0x120;
    c.node_init(place, Class::Vec, f.roots[0]);
    let scale = s + 0x14c;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, k * f32::from_bits(v.size)]);
    let m = s + 0x178;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    raised_place(c, chr, place);
    let group = c.eg.group;
    c.part_init(s + 0x20, f.roots[1], m, group, f.env, 0);
    let se = s + 0x2d8;
    c.se_init(se, f.roots[0], f.parts_mat, place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    let x = ((random_unit(c) - 0.99) * 10.0 - 5.0) + c.f32(place + 0x1c);
    c.set_f32(place + 0x1c, x);
    let r = random_unit(c);
    c.set_u32(s + 0x2d4, chr);
    c.set_u32(s + 0x2c4, 0);
    c.set_u32(s + 0x2cc, 0);
    c.set_u32(s + 0x2d0, 0);
    let z = ((r - 0.99) * 10.0 - 5.0) + c.f32(place + 0x24);
    c.set_f32(place + 0x24, z);
    c.set_f32(s + 0x2c8, k);
}

/// A late-hit burst's task (100069d0 in 0677): `late` s on (the file's), its target's hits (0x3bc(attacker,
/// its slot, 0x20)); once its part is done its nodes out of the tree, its task gone and the slot free.
fn hit_burst_end_late(c: &mut Ctx, task: u32, s: u32, late: f32) {
    let f = c.eg.layout.file;
    let t = c.f32(s + 0x2c4) + 0.033_333_335;
    c.set_f32(s + 0x2c4, t);
    match c.u32(s + 0x2d0) {
        0 => {
            if late <= t {
                let chr = c.u32(s + 0x2d4);
                let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(chr + 0x50) as i32);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, slot, 0x20);
                }
                c.set_u32(s + 0x2d0, 1);
            }
        }
        1 if c.u8(s + 0x108) & 4 != 0 => {
            for n in [0x120, 0x14c, 0x178, 0x2d8] {
                c.unlink(s + n);
            }
            c.item_remove(task);
            c.set_u32(s + 0x2d0, 0xff);
        }
        _ => {}
    }
}

/// A lightning hit's burst (spawner kinds 4 and 7: 10006cd0 in 0682 and 0439, 10006c30 in 0683): its task, its place at
/// the target's option point 0x11, its scale, its matrix, the bolt's part and sound 0. A target kept up (kind 7:
/// every one) has the place's height shaken by ±10, the size k · 1.2 · 0.9 and part 2; one on the ground its ground
/// 0.2 up, the size k · 0.3 · 0.8 and part 1. The place is then shaken in x and z by ±10. Slot: +0x20 the bolt's part, +0x120
/// the flash's, +0x220 and +0x24c their places, +0x278 and +0x2a4 their scales, +0x2d0 and +0x41c their matrices,
/// +0x568 the time, +0x56c k, +0x574 the state (0xff free), +0x578 the character node, +0x57c the sound.
fn hit_burst_bolt(c: &mut Ctx, v: JobHits, s: u32, chr: u32, k: f32) {
    let f = c.eg.layout.file;
    c.set_u32(s + 8, s);
    c.set_u32(s + 4, s);
    c.task_add(s, v.sub_job, s);
    let place = s + 0x220;
    c.node_init(place, Class::Vec, f.roots[0]);
    let scale = s + 0x278;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0; 4]);
    let m = s + 0x2d0;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    let raised = if v.spawn_kind == 7 {
        let h = c.u32(chr + 0x54);
        let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
        c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
        true
    } else {
        raised_place(c, chr, place)
    };
    let shake = |c: &mut Ctx, at: u32| {
        let v = ((random_unit(c) - 0.99) * 20.0 - 10.0) + c.f32(at);
        c.set_f32(at, v);
    };
    let (size, part) = if raised {
        shake(c, place + 0x20);
        (k * 1.2 * 0.9, 2)
    } else {
        (k * 0.3 * 0.8, 1)
    };
    c.set_f32(scale + 0x28, size);
    let group = c.eg.group;
    c.part_init(s + 0x20, f.roots[1], m, group, f.env, part);
    let se = s + 0x57c;
    c.se_init(se, f.roots[0], f.parts_mat, place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    shake(c, place + 0x1c);
    shake(c, place + 0x24);
    c.set_u32(s + 0x578, chr);
    c.set_u32(s + 0x568, 0);
    c.set_u32(s + 0x570, 0);
    c.set_u32(s + 0x574, 0);
    c.set_f32(s + 0x56c, k);
}

/// A lightning burst's task (10006a90 in 0682 and 0439, 10006a20 in 0683): `late` s on, the flash (part 0, its size
/// k · 0.3 · 0.8) under the bolt's place, 20 down for a target kept up (kind 7: every one) and 4 for one on the
/// ground, and the target's hits (0x3bc(attacker, its slot, 0x20)); once both parts are done its nodes out of the
/// tree, its task gone and the slot free.
fn hit_burst_bolt_run(c: &mut Ctx, v: JobHits, task: u32, s: u32) {
    let f = c.eg.layout.file;
    let t = c.f32(s + 0x568) + 0.033_333_335;
    c.set_f32(s + 0x568, t);
    match c.u32(s + 0x574) {
        0 if f32::from_bits(v.late) <= t => {
            let place = s + 0x24c;
            c.node_init(place, Class::Vec, f.roots[0]);
            let at = c.vec(s + 0x220 + 0x1c);
            c.set_vec(place + 0x1c, at);
            let chr = c.u32(s + 0x578);
            let down = if v.spawn_kind == 7 || kept_up(c, c.u32(chr + 0x50) as u8) { 20.0 } else { 4.0 };
            c.set_f32(place + 0x20, at[1] + down);
            let scale = s + 0x2a4;
            let size = c.f32(s + 0x56c) * 0.3 * 0.8;
            c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
            let m = s + 0x41c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            let group = c.eg.group;
            c.part_init(s + 0x120, f.roots[1], m, group, f.env, 0);
            let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(chr + 0x50) as i32);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, slot, 0x20);
            }
            c.set_u32(s + 0x574, 1);
        }
        1 if c.u8(s + 0x108) & 4 != 0 && c.u8(s + 0x208) & 4 != 0 => {
            for n in [0x220, 0x278, 0x2d0, 0x24c, 0x2a4, 0x41c, 0x57c] {
                c.unlink(s + n);
            }
            c.item_remove(task);
            c.set_u32(s + 0x574, 0xff);
        }
        _ => {}
    }
}

/// Fira Fury's burst (10006d30 in 0411): its task, its place at the target's option point 0x11 shaken (x, z ±5, y
/// ±2), its scale (1, 1, 1, k), its matrix, part 2 of the group on a target on the ground and part 3 on one kept
/// up, sound 0 at the place. Slot: +0x20 and +0x120 the parts, +0x220 and +0x24c the places, +0x278 and +0x2a4 the
/// scales, +0x2d0 and +0x41c the matrices, +0x568 the time, +0x56c k, +0x574 the state (0xff free), +0x578 the
/// character node, +0x57c the sound.
fn hit_burst_fira(c: &mut Ctx, v: JobHits, s: u32, chr: u32, k: f32) {
    let f = c.eg.layout.file;
    let slot = c.u32(chr + 0x50) as u8;
    let raised = kept_up(c, slot);
    c.set_u32(s + 8, s);
    c.set_u32(s + 4, s);
    c.task_add(s, if raised { FIRA_RAISED } else { v.sub_job }, s);
    let place = s + 0x220;
    c.node_init(place, Class::Vec, f.roots[0]);
    let h = c.u32(chr + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
    let scale = s + 0x278;
    c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, k]);
    let m = s + 0x2d0;
    c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
    let group = c.eg.group;
    c.part_init(s + 0x20, f.roots[1], m, group, f.env, if raised { 3 } else { 2 });
    let se = s + 0x57c;
    c.se_init(se, f.roots[0], f.parts_mat, place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    for (at, span, half) in [(0x1c, 10.0, 5.0), (0x20, 4.0, 2.0), (0x24, 10.0, 5.0)] {
        let x = ((random_unit(c) - 0.99) * span - half) + c.f32(place + at);
        c.set_f32(place + at, x);
    }
    c.set_u32(s + 0x578, chr);
    c.set_u32(s + 0x568, 0);
    c.set_u32(s + 0x570, 0);
    c.set_u32(s + 0x574, 0);
    c.set_f32(s + 0x56c, k);
}

/// A Fira Fury burst's task (10006af0, for a target kept up 10006a20): 0.25 s on the target's hits, on the ground
/// with part 1 under the burst's place, the ground 0.2 up; once its parts are done their nodes out of the tree, the
/// task gone and the slot free.
fn hit_burst_fira_run(c: &mut Ctx, v: JobHits, task: u32, s: u32, ground: bool) {
    let f = c.eg.layout.file;
    let t = c.f32(s + 0x568) + 0.033_333_335;
    c.set_f32(s + 0x568, t);
    match c.u32(s + 0x574) {
        0 if t >= f32::from_bits(v.late) => {
            let chr = c.u32(s + 0x578);
            if ground {
                let h = c.u32(chr + 0x54);
                let g = c.h.api.as_deref().map_or(0.0, |x| x.chr_ground(h));
                let at = c.vec(s + 0x220 + 0x1c);
                let place = s + 0x24c;
                c.vec_init(place, Class::Vec, f.roots[0], [at[0], g - 0.2, at[2], 1.0]);
                let k = c.f32(s + 0x56c);
                let scale = s + 0x2a4;
                c.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, k]);
                let m = s + 0x41c;
                c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
                let group = c.eg.group;
                c.part_init(s + 0x120, f.roots[1], m, group, f.env, 1);
            }
            let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(chr + 0x50) as i32);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_damage_all(attacker, slot, 0x20);
            }
            c.set_u32(s + 0x574, 1);
        }
        1 if c.u8(s + 0x108) & 4 != 0 && (!ground || c.u8(s + 0x208) & 4 != 0) => {
            let both = [0x220, 0x278, 0x2d0, 0x24c, 0x2a4, 0x41c, 0x57c];
            let one = [0x220, 0x278, 0x2d0, 0x57c];
            for &n in if ground { &both[..] } else { &one[..] } {
                c.unlink(s + n);
            }
            c.item_remove(task);
            c.set_u32(s + 0x574, 0xff);
        }
        _ => {}
    }
}

/// Fire Fury's burst (10006ae0 in 0493): its task, its place at the target's option point 0x11 and sound 0 there; its four
/// parts are the task's. Slot: +0x20.. the parts (0x100 each), +0x420.. their places, +0x4d0.. their scales (0x2c
/// each), +0x580 the place, +0x5ac.. the matrices (0x14c each), +0xadc the time, +0xae0 k, +0xae4 the parts
/// started, +0xae8 the state (0xff free), +0xaec the character node, +0xaf0 the sound.
fn hit_burst_four(c: &mut Ctx, v: JobHits, s: u32, chr: u32, k: f32) {
    let f = c.eg.layout.file;
    c.set_u32(s + 8, s);
    c.set_u32(s + 4, s);
    c.task_add(s, v.sub_job, s);
    let place = s + 0x580;
    c.node_init(place, Class::Vec, f.roots[0]);
    let h = c.u32(chr + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(place + 0x1c, [p[0], p[1], p[2], 1.0]);
    let se = s + 0xaf0;
    c.se_init(se, f.roots[0], f.parts_mat, place, f.oef2, 0);
    let fl = c.u32(se + 0x2c) | 1;
    c.set_u32(se + 0x2c, fl);
    c.set_u32(se + 0x30, 0);
    c.set_f32(s + 0xae0, k);
    c.set_u32(s + 0xaec, chr);
    c.set_u32(s + 0xadc, 0);
    c.set_u32(s + 0xae4, 0);
    c.set_u32(s + 0xae8, 0);
}

/// When each of a Fire Fury burst's parts starts (s; DAT 1000a5b4 in 0493).
const FOUR_TIMES: [f32; 4] = [0.0, 0.3, 0.35, 0.5];

/// A Fire Fury burst's task (100065a0 in 0493): at each part's time (one a frame at most) part 0 at the burst's place
/// shaken by k · (±4, 2.5 down to −4.5, ±4), its scale (k, k, k, 0.9 to 1.5); the target's hits
/// (0x3bc(attacker, its slot, 0x20)) with the third; once all four are done their nodes out of the tree, the
/// task gone and the slot free.
fn hit_burst_four_run(c: &mut Ctx, task: u32, s: u32) {
    let f = c.eg.layout.file;
    let t = c.f32(s + 0xadc) + 0.033_333_335;
    c.set_f32(s + 0xadc, t);
    match c.u32(s + 0xae8) {
        0 => {
            let i = c.u32(s + 0xae4);
            if FOUR_TIMES.get(i as usize).is_none_or(|&at| t < at) {
                return;
            }
            if i == 2 {
                let chr = c.u32(s + 0xaec);
                let (attacker, slot) = (c.u32(f.attacker) as u8, c.u32(chr + 0x50) as i32);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, slot, 0x20);
                }
            }
            let k = c.f32(s + 0xae0);
            let x = (random_unit(c) - 1.0) * 8.0 - 4.0;
            let y = 2.5 - (random_unit(c) - 1.0) * 7.0;
            let z = (random_unit(c) - 1.0) * 8.0 - 4.0;
            let middle = c.vec(s + 0x580 + 0x1c);
            let place = s + 0x420 + i * 0x2c;
            c.vec_init(
                place,
                Class::Vec,
                f.roots[0],
                [x * k + middle[0], y * k + middle[1], z * k + middle[2], 1.0],
            );
            let size = (random_unit(c) - 1.0) * 0.6 + 0.9;
            let scale = s + 0x4d0 + i * 0x2c;
            c.vec_init(scale, Class::Vec, f.roots[0], [k, k, k, size]);
            let m = s + 0x5ac + i * 0x14c;
            c.std_mat_init(m, f.roots[0], f.parts_mat, place, f.parts_angles, scale);
            let group = c.eg.group;
            c.part_init(s + 0x20 + i * 0x100, f.roots[1], m, group, f.env, 0);
            c.set_u32(s + 0xae4, i + 1);
            if i + 1 >= 4 {
                c.set_u32(s + 0xae8, 1);
            }
        }
        1 if (0..4).all(|i| c.u8(s + 0x108 + i * 0x100) & 4 != 0) => {
            for i in 0..4 {
                c.unlink(s + 0x420 + i * 0x2c);
                c.unlink(s + 0x4d0 + i * 0x2c);
                c.unlink(s + 0x5ac + i * 0x14c);
            }
            c.unlink(s + 0x580);
            c.unlink(s + 0xaf0);
            c.item_remove(task);
            c.set_u32(s + 0xae8, 0xff);
        }
        _ => {}
    }
}

// 0178: the attacker throws a model at the first target. 0420: Kimahri does, from a shot of three motions.

/// 0420's globals: its data and working memory its own, the rest laid out as 0178's (nothing in its data points there).
pub fn seed_cannon_file(own: super::ego::EgoFile, of_178: super::ego::EgoFile) -> super::ego::EgoFile {
    let super::ego::EgoFile { oef2, table, env, heap, heap_size, held, state, .. } = own;
    super::ego::EgoFile { oef2, table, env, heap, heap_size, held, state, ..of_178 }
}

/// Whether the file is 0420.
fn kimahris(c: &Ctx) -> bool {
    c.eg.layout.magic == 420
}

/// The file's pad shake on or off.
fn throw_vibration(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = super::sdk::vibration_bytes(&c.e.space, table, 0);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

mod m0178 {
    /// The attacker's and the first target's character nodes.
    pub const ATTACKER: u32 = 0x102e_f5a0;
    pub const TARGET: u32 = 0x102e_f638;
    /// The attacker's place, angles, scale and matrix (EgoChrPos, EgoChrAng, EgoChrScl, EgoStdMat).
    pub const ATTACKER_PLACE: u32 = 0x102e_f200;
    pub const ATTACKER_ANGLES: u32 = 0x102e_f1a0;
    pub const ATTACKER_SCALE: u32 = 0x102e_f920;
    pub const ATTACKER_MAT: u32 = 0x102e_f280;
    /// The target's option point 0x11 (an EgoVec), its angles, scale and matrix.
    pub const TARGET_POINT: u32 = 0x102e_f3e0;
    pub const TARGET_ANGLES: u32 = 0x102e_f980;
    pub const TARGET_SCALE: u32 = 0x102e_fa00;
    pub const TARGET_MAT: u32 = 0x102e_f040;
    /// The landing part's scale (1, 1, 1, 0.8).
    pub const LANDING_SCALE: u32 = 0x102e_faa0;
    /// The task and its job; the job's time.
    pub const TASK: u32 = 0x102e_f1e0;
    pub const JOB: u32 = 0x1000_7020;
    pub const TIME: u32 = 0x102e_f964;
    /// The hand: its place (the attacker's matrix by (0, −7.5, −10)), scale, matrix and part. (From here to the speed 0x280000
    /// up from 0178's own, over the buffer nothing uses, clear of 0420's data.)
    pub const HAND: u32 = 0x102e_e830;
    pub const HAND_SCALE: u32 = 0x102e_e85c;
    pub const HAND_MAT: u32 = 0x102e_e888;
    pub const HAND_PART: u32 = 0x102e_e730;
    /// The thrown model: its place, scale, angles (and their spin), matrix, its aim, the throw, the launch speed
    /// kept, the model node, its task and job.
    pub const THROWN_PLACE: u32 = 0x102e_ea14;
    pub const THROWN_SCALE: u32 = 0x102e_ea40;
    pub const THROWN_ANGLES: u32 = 0x102e_ea6c;
    pub const THROWN_SPIN: u32 = 0x102e_ea98;
    pub const THROWN_MAT: u32 = 0x102e_eac4;
    pub const AIM: u32 = 0x102e_ec58;
    pub const THROW: u32 = 0x102e_ec10;
    pub const SPEED: u32 = 0x102e_ef18;
    pub const MODEL: u32 = 0x102e_e9ec;
    pub const THROWN_TASK: u32 = 0x102e_e9d4;
    pub const THROWN_JOB: u32 = 0x1000_66e0;
    /// The thrown task's fields, from the hand part (its data): the time, the state, the landing place,
    /// angles, matrix and part.
    pub const THROWN_TIME: u32 = 0x7e4;
    pub const THROWN_STATE: u32 = 0x538;
    pub const LANDING_PLACE: u32 = 0x640;
    pub const LANDING_ANGLES: u32 = 0x66c;
    pub const LANDING_MAT: u32 = 0x698;
    pub const LANDING_PART: u32 = 0x540;
    /// The sounds: the throw's at the target (0) and at the hand (2), the landing's at the target (1).
    pub const THROW_SOUND: u32 = 0x102e_f898;
    pub const HAND_SOUND: u32 = 0x102e_f860;
    pub const LANDING_SOUND: u32 = 0x102e_f8d0;
}

/// The arc tangent 0178's start inlines (of (x, z)): 2π at the origin.
pub(super) fn angle_0178(x: f32, z: f32) -> f32 {
    let pi = f32::from_bits(0x4049_0fdb);
    let half = f32::from_bits(0x3fc9_0fdb);
    if x * z > 0.0 {
        let base = if x > 0.0 { 0.0 } else { -pi };
        return (f64::from(z / x).atan() as f32) + base;
    }
    if x * z < 0.0 {
        let base = if z > 0.0 { half } else { -half };
        return base - f64::from(x / z).atan() as f32;
    }
    if x == 0.0 {
        return if z == 0.0 {
            f32::from_bits(0x40c9_0fdb)
        } else if z > 0.0 {
            half
        } else {
            -half
        };
    }
    if x > 0.0 { 0.0 } else { pi }
}

/// A character's angle and scale nodes (EgoChrAng / EgoChrScl of `slot`: angles 0, scale 1) under the first root.
pub(super) fn chr_angles_scale(c: &mut Ctx, angles: u32, scale: u32, slot: u8) {
    let root = c.eg.layout.file.roots[0];
    c.node_init(angles, Class::ChrAng, root);
    c.set_ints(angles + 0x1c, [0, 0, 0, c.u32(angles + 0x28)]);
    c.set_u32(angles + 0x2c, 0);
    c.set_u8(angles + 0x30, slot);
    c.node_init(scale, Class::ChrScl, root);
    c.set_vec(scale + 0x2c, [1.0; 4]);
    c.set_u8(scale + 0x3c, slot);
}

/// 0178's start (10007100): the targets (10006530), the task tag and the roots; the attacker's and the first
/// target's characters; the attacker's place, angles, scale and matrix; the target's option point 0x11, its
/// angles, scale and matrix; the attacker turned to face the target (0xa68 MsSetChrDir by the arc tangent of
/// their places' difference); the landing scale; the file; the task.
pub fn throw_start(c: &mut Ctx, id: u32) {
    use m0178::*;
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    let attacker = c.u32(f.attacker);
    let target = u32::from(c.u8(f.targets));
    c.chr_init(ATTACKER, f.roots[0], attacker, 0);
    c.chr_init(TARGET, f.roots[0], target, 0);
    c.node_init(ATTACKER_PLACE, Class::ChrPos, f.roots[0]);
    c.set_f32(ATTACKER_PLACE + 0x28, 1.0);
    c.set_u8(ATTACKER_PLACE + 0x2d, 0);
    chr_angles_scale(c, ATTACKER_ANGLES, ATTACKER_SCALE, attacker as u8);
    c.set_u8(ATTACKER_PLACE + 0x2c, attacker as u8);
    c.std_mat_init(ATTACKER_MAT, f.roots[0], f.parts_mat, ATTACKER_PLACE, ATTACKER_ANGLES, ATTACKER_SCALE);
    c.node_init(TARGET_POINT, Class::Vec, f.roots[0]);
    let h = c.u32(TARGET + 0x54);
    let p = c.h.api.as_deref().map_or([0.0; 4], |x| x.chr_point(h, 0x11));
    c.set_vec(TARGET_POINT + 0x1c, [p[0], p[1], p[2], 1.0]);
    chr_angles_scale(c, TARGET_ANGLES, TARGET_SCALE, target as u8);
    c.std_mat_init(TARGET_MAT, f.roots[0], f.parts_mat, TARGET_POINT, TARGET_ANGLES, TARGET_SCALE);
    if let Some(api) = c.h.api.as_deref_mut() {
        let a = api.home_place_now(attacker as u8);
        let t = api.home_place_now(target as u8);
        let d: [f32; 4] = std::array::from_fn(|i| a[i] - t[i]);
        let angle = angle_0178(d[0], d[2]);
        // MsSetChrDir: the slot's body's facing, when it has one.
        let handle = api.chr_handle(attacker as u8);
        if handle != 0 {
            api.set_chr_facing(handle, angle);
        }
    }
    let landing = if kimahris(c) { 2.0 } else { f32::from_bits(0x3f4c_cccd) };
    c.vec_init(LANDING_SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, landing]);
    c.file_init();
    c.task_add(TASK, JOB, 0);
    c.set_u32(f.id + 4, 0);
}

/// The ready sequence without a wait (0178's 10007990): the effect system free (0x384), the textures in (0x4e4), the sounds in
/// (0x894), then MsEffectReady(id, 0).
pub fn ready_at_once(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let id = c.u32(f.id);
    loop {
        match c.u32(f.state) {
            0 => {
                if c.h.api.as_deref().is_some_and(|x| x.busy()) {
                    return;
                }
            }
            1 => log::trace!("Ego effect {}: its palettes (0x4e4) are the renderer's", c.e.magic),
            2 => {
                if c.h.api.as_deref().is_some_and(|x| x.sounds_loading()) {
                    return;
                }
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.effect_ready(id, 0);
                }
                c.set_u32(f.state, 4);
                return;
            }
            _ => return,
        }
        let s = c.u32(f.state);
        c.set_u32(f.state, s + 1);
    }
}

/// 0178's stop (10007950): the target's and the attacker's characters end (100024b0).
pub fn throw_stop(c: &mut Ctx) {
    c.chr_end(m0178::TARGET);
    c.chr_end(m0178::ATTACKER);
}

/// 0178's task (10007020): the attacker's motion 0xb2 (0xae0), then 0.85 s later the throw; once the motion
/// ends (0x3c0), MsEffectEndMotion(attacker, 0) and the task ends.
fn job_0178(c: &mut Ctx, task: u32) {
    use m0178::*;
    let f = c.eg.layout.file;
    let attacker = c.u32(f.attacker) as u8;
    let state = f.id + 4;
    match c.u32(state) {
        0 => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_motion(attacker, 0xb2);
            }
            c.set_f32(TIME, 0.0);
            c.set_u32(state, 2);
        }
        2 => {
            let t = c.f32(TIME) + 0.033_333_335;
            c.set_f32(TIME, t);
            if 0.85 <= t {
                throw_0178(c);
                c.set_u32(state, 3);
            }
        }
        3 => {
            if c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) != 0 {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.end_motion(attacker, 0);
                }
                c.item_remove(task);
            }
        }
        _ => {}
    }
}

/// 0420's task (10007040): the attacker's motions 0xb8, 0xb9 with the throw once that is over, 0xba 0.8 s after the
/// first began, and the end.
fn job_0420(c: &mut Ctx, task: u32) {
    use m0178::*;
    let f = c.eg.layout.file;
    let attacker = c.u32(f.attacker) as u8;
    let state = f.id + 4;
    let over = c.h.api.as_deref().map_or(0, |x| x.motion_check(attacker)) != 0;
    let play = |c: &mut Ctx, motion: u32| {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(attacker, motion);
        }
    };
    match c.u32(state) {
        0 | 1 => {
            play(c, 0xb8);
            c.set_f32(TIME, 0.0);
            c.set_u32(state, 2);
        }
        2 if over => {
            play(c, 0xb9);
            throw_0178(c);
            c.set_u32(state, 3);
        }
        3 if 0.8 <= c.f32(TIME) => {
            play(c, 0xba);
            c.set_u32(state, 4);
        }
        4 if over => {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(attacker, 0);
            }
            c.item_remove(task);
        }
        _ => {}
    }
    let t = c.f32(TIME) + 0.033_333_335;
    c.set_f32(TIME, t);
}

/// 0178's throw (100069a0): the hand (the attacker's matrix by (0, −7.5, −10)) with its part (record 1, scale
/// 0.6); the thrown model from there (scale 0.002, spun 0x2000 / 0x1000 a frame) on a throw to the target's
/// option point (gravity 0.63, longer than 3 frames, ground the target's, bounces halved) drawn as the file's
/// model 0 (colour 0x80808080), its task; the throw's sounds 0 (at the target) and 2 (at the hand). (0420: from element 0xb
/// of the attacker, the model at 0.0015, and the pad shaken.)
fn throw_0178(c: &mut Ctx) {
    use m0178::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.node_init(HAND, Class::Vec, root);
    let kimahris = kimahris(c);
    let at = if kimahris {
        let body = c.u32(ATTACKER + 0x54);
        let place = c.h.api.as_deref().and_then(|x| x.element_place(body, 0xb));
        let Some(p) = place else { return c.gap("0x3b4: the shooter's element place") };
        [p[0], p[1], p[2], 1.0]
    } else {
        crate::chr::elements::apply4(&c.mat(ATTACKER_MAT + 0x9c), [0.0, -7.5, -10.0, 1.0])
    };
    c.set_vec(HAND + 0x1c, at);
    c.vec_init(HAND_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3f19_999a)]);
    c.std_mat_init(HAND_MAT, root, f.parts_mat, HAND, ATTACKER_ANGLES, HAND_SCALE);
    let (group, env) = (c.eg.group, f.env);
    c.part_init(HAND_PART, f.roots[1], HAND_MAT, group, env, 1);
    if kimahris {
        throw_vibration(c, 0);
    }
    let size = f32::from_bits(if kimahris { 0x3ac4_9ba6 } else { 0x3b03_126f });
    c.node_init(THROWN_PLACE, Class::Vec, root);
    c.set_vec(THROWN_PLACE + 0x1c, at);
    c.vec_init(THROWN_SCALE, Class::Vec, root, [1.0, 1.0, 1.0, size]);
    c.node_init(THROWN_ANGLES, Class::IVec, root);
    c.set_u32(THROWN_ANGLES + 0x1c, 0);
    c.set_u32(THROWN_ANGLES + 0x24, 0);
    c.node_init(THROWN_SPIN, Class::AddIVec, THROWN_ANGLES);
    c.set_u32(THROWN_SPIN + 0x24, 0);
    c.set_u32(THROWN_SPIN + 0x1c, 0x2000);
    c.set_u32(THROWN_SPIN + 0x20, 0x1000);
    c.std_mat_init(THROWN_MAT, root, f.parts_mat, THROWN_PLACE, THROWN_ANGLES, THROWN_SCALE);
    let aim = c.vec(TARGET_POINT + 0x1c);
    c.set_vec(AIM, aim);
    let target = c.u8(f.targets);
    let ground = c.h.api.as_deref().map_or(0.0, |x| match x.chr_handle(target) {
        0 => 0.0,
        h => x.chr_ground(h),
    });
    c.throw_init(THROW, THROWN_PLACE, AIM, ground, f32::from_bits(0x3f21_47ae), false, 3.0, SPEED);
    c.set_f32(THROW + 0x2c, 0.5);
    c.set_f32(THROW + 0x30, 0.5);
    let model = relocate::oef2_get(&c.e.space, f.oef2, 4, 0);
    c.omd_init(MODEL, f.roots[1], THROWN_MAT, model, 0x8080_8080);
    c.task_add(THROWN_TASK, THROWN_JOB, HAND_PART);
    c.set_u16(HAND_PART + THROWN_STATE, 0);
    for (se, mat, index) in [(THROW_SOUND, TARGET_MAT, 0), (HAND_SOUND, HAND_MAT, 2)] {
        c.se_init(se, root, mat, f.parts_place, f.oef2, index);
        let fl = c.u32(se + 0x2c) | 1;
        c.set_u32(se + 0x2c, fl);
        c.set_u32(se + 0x30, 0);
    }
    c.set_f32(HAND_PART + THROWN_TIME, 0.0);
}

/// The thrown model's task (100066e0, its data the hand part): after 3 s (or once it lands, state 0) the
/// landing: a part (record 0, scale 0.8) at the target's option point turned as the attacker plus a half turn,
/// the throw's speeds across × −0.2, the landing sound (1, at the target) and the hits (0x3bc(attacker, −5,
/// 0)); then, once it has bounced, the model fades (its alpha 16 less a frame) and ends with the task.
fn job_thrown_0178(c: &mut Ctx, task: u32, o: u32) {
    use m0178::*;
    let f = c.eg.layout.file;
    let t = c.f32(o + THROWN_TIME) + 0.033_333_335;
    c.set_f32(o + THROWN_TIME, t);
    if 3.0 <= t {
        c.set_u16(o + THROWN_STATE, 2);
    }
    match c.u16(o + THROWN_STATE) {
        0 if c.u16(THROW + 0x44) == 0 => return,
        0 | 1 => {}
        2 => {
            if c.u16(THROW + 0x40) == 0 {
                return;
            }
            let alpha = c.u8(MODEL + 0x27).wrapping_sub(0x10);
            c.set_u8(MODEL + 0x27, alpha);
            if alpha == 0 {
                c.omd_end(MODEL);
                c.item_remove(task);
            }
            return;
        }
        _ => return,
    }
    let root = f.roots[0];
    let place = o + LANDING_PLACE;
    c.node_init(place, Class::Vec, root);
    let p = c.vec(TARGET_POINT + 0x1c);
    c.set_vec(place + 0x1c, p);
    let angles = o + LANDING_ANGLES;
    c.node_init(angles, Class::IVec, root);
    let a = c.ints(ATTACKER_ANGLES + 0x1c);
    c.set_u32(angles + 0x1c, a[0]);
    c.set_u32(angles + 0x20, a[1].wrapping_add(0x8000));
    c.set_u32(angles + 0x24, a[2]);
    let mat = o + LANDING_MAT;
    c.std_mat_init(mat, root, f.parts_mat, place, angles, LANDING_SCALE);
    let (group, env) = (c.eg.group, f.env);
    c.part_init(o + LANDING_PART, f.roots[1], mat, group, env, 0);
    if kimahris(c) {
        throw_vibration(c, 1);
    }
    let k = f32::from_bits(0xbe4c_cccd);
    for at in [0x1c, 0x24] {
        let v = c.f32(THROW + at) * k;
        c.set_f32(THROW + at, v);
    }
    c.se_init(LANDING_SOUND, root, TARGET_MAT, f.parts_place, f.oef2, 1);
    let fl = c.u32(LANDING_SOUND + 0x2c) | 1;
    c.set_u32(LANDING_SOUND + 0x2c, fl);
    c.set_u32(LANDING_SOUND + 0x30, 0);
    let attacker = c.u32(f.attacker) as u8;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_damage_all(attacker, -5, 0);
    }
    c.set_u16(o + THROWN_STATE, 2);
}

/// 0042's globals (its shared code differs from Fire's, so the generator reads none; traced in the private repo's
/// re/spec/effect-0042.md). Two OEF2s: the particle group's (A) and the sounds', models' and vibrations' (B).
pub const RISING_FILE: super::ego::EgoFile = super::ego::EgoFile {
    oef2: 0x1000_ee20,
    table: 0x1000_e708,
    env: 0x1011_9034,
    heap: 0x1011_9070,
    heap_size: 0x10_0000,
    group: 0,
    stream: u32::MAX,
    tag: 0x1039_9d20,
    roots: [0x1039_97e0, 0x1039_9d40],
    parts_mat: 0x1039_9bc0,
    frame: 0x1039_aeac,
    held: 0x1011_6404,
    state: 0x1011_6408,
    id: 0x1039_9d34,
    screen: 0x1039_b0c0,
    view: 0x1039_b080,
    view_copy: 0x1039_b100,
    fog: 0x1039_b170,
    light: 0x1039_b140,
    lights: [0x1039_b140, 0x1039_b150, 0x1039_b160],
    parts_place: 0x1039_9800,
    parts_angles: 0x1039_a3e0,
    parts_scale: 0x1039_98c0,
    attacker: 0,
    target_count: 0,
    targets: 0,
    places: 0,
    ground: 0,
    task: 0,
    job: 0,
};

mod m0042 {
    /// OEF2 B: the sounds, the models (kind 4) and the vibrations (kind 5).
    pub const OEF2_B: u32 = 0x100e_3e50;
    /// The actor's character (actor 0x14) and the one carried up (actor 0x15); their bodies (+0x54).
    pub const ACTOR: u32 = 0x1039_99c0;
    pub const CARRIED: u32 = 0x1039_9a58;
    /// The actor's place as the start read it (a plain vector).
    pub const PLACE_KEPT: u32 = 0x1039_9e40;
    /// 600 below the actor; the actor's place; its matrix.
    pub const BELOW: u32 = 0x1039_a360;
    pub const ACTOR_PLACE: u32 = 0x1039_97a0;
    pub const ACTOR_MAT: u32 = 0x1039_a0a0;
    /// The actor's place, scale (w its model size / 1000), facing and their matrix; the point on its element 0x6b.
    pub const PLACE2: u32 = 0x1039_ae00;
    pub const SCALE2: u32 = 0x1039_ae40;
    pub const ANGLES2: u32 = 0x1039_ae80;
    pub const MAT2: u32 = 0x1039_aca0;
    pub const BONE: u32 = 0x1039_b020;
    /// The facing and its matrix; the rising body's spin, scale, rise (and its sum with `BELOW`) and matrix.
    pub const FACING: u32 = 0x1039_9720;
    pub const FACING_MAT: u32 = 0x1039_9f40;
    pub const SPIN: u32 = 0x1039_9760;
    pub const BODY_SCALE: u32 = 0x1039_9980;
    pub const RISE: u32 = 0x1039_a3a0;
    pub const RISE_SUM: u32 = 0x1039_9680;
    pub const RISE_MAT: u32 = 0x1039_a200;
    /// The camera task (its data is itself) and its job; its nodes; the camera script's state.
    pub const CAMERA_TASK: u32 = 0x1039_90e0;
    pub const CAMERA_JOB: u32 = 0x1000_85b0;
    pub const CAMERA_STATE: u32 = 0x1039_97fc;
    pub const CAM_ANGLES: u32 = 0x1039_93a4;
    pub const CAM_EYE_MAT: u32 = 0x1039_9258;
    pub const CAM_EYE: u32 = 0x1039_93fc;
    pub const CAM_FOCUS: u32 = 0x1039_9428;
    pub const CAM: u32 = 0x1039_9480;
    pub const BLUR: u32 = 0x1039_9454;
    pub const BLUR2: u32 = 0x1039_9840;
    pub const BGVAL: u32 = 0x1039_9b00;
    /// The camera task's own matrix (0x3c), spin (0xb) and fields.
    pub const CAM_OWN_MAT: u32 = 0x2c;
    pub const CAM_SPIN: u32 = 0x2f0;
    /// The event task, its job and its data.
    pub const EVENT_TASK: u32 = 0x1011_8f80;
    pub const EVENT_JOB: u32 = 0x1000_9490;
    pub const DATA: u32 = 0x1011_6510;
    /// The event's sounds.
    pub const SE_START: u32 = 0x1039_9d60;
    pub const SE_RISE: u32 = 0x1039_9d98;
    pub const SE_LAND: u32 = 0x1039_9dd0;
    pub const SE_CAMERA: u32 = 0x1039_9e08;
    /// 0xca's matrix.
    pub const LATE_MAT: u32 = 0x1039_aec0;
    /// The trail chains (two): offset vectors, sums, placed points, stacks, trails.
    pub const CHAIN_VEC: u32 = 0x1039_96c0;
    pub const CHAIN_SUM: u32 = 0x1039_ac20;
    pub const CHAIN_POINT: u32 = 0x1039_9900;
    pub const CHAIN_STACK: u32 = 0x1039_9ec0;
    pub const CHAIN_BUFFER: u32 = 0x1039_a420;
    pub const CHAIN_TRAIL: u32 = 0x1039_9e60;
}

/// 3π/2 less a facing in the sine table's turn units (10003de0).
pub(super) fn facing_units(facing: f32) -> u32 {
    ((((4.712_389 - facing) * 32768.0) / std::f32::consts::PI) as i32) as u32
}

impl Ctx<'_, '_, '_> {
    /// An IVec node with three ints (w left as it was).
    pub(super) fn ivec_init(&mut self, n: u32, parent: u32, v: [u32; 3]) {
        self.node_init(n, Class::IVec, parent);
        for (k, x) in v.iter().enumerate() {
            self.set_u32(n + 0x1c + 4 * k as u32, *x);
        }
    }

    /// 10008400: an actor character's motion (0x78 stop, 0x90 set; +0x90 |= 0x300, +0x60 the motion).
    pub(super) fn chr_motion(&mut self, chr: u32, motion: u32) {
        let body = self.u32(chr + 0x54);
        if self.u16(chr + 0x90) & 1 == 0 {
            self.gap("10008400 for a slot's character (0x390 MsEffectSetMotion)");
        } else if let Some(api) = self.h.api.as_deref_mut() {
            api.chr_motion_stop(body);
            api.chr_set_motion(body, motion);
        }
        let f = self.u16(chr + 0x90) | 0x300;
        self.set_u16(chr + 0x90, f);
        self.set_u32(chr + 0x60, motion);
    }

    /// A sound of OEF2 B (10008570) under root 0 at a matrix and place, its flags or'd.
    fn rising_se(&mut self, n: u32, mat: u32, index: u32, flags: u32) {
        let (root, place) = (self.eg.layout.file.roots[0], self.eg.layout.file.parts_place);
        self.se_init(n, root, mat, place, m0042::OEF2_B, index);
        let f = self.u32(n + 0x2c) | flags;
        self.set_u32(n + 0x2c, f);
        self.set_u32(n + 0x30, 0);
    }

    /// A part of the group (100083c0) under root 1 at a matrix.
    fn rising_part(&mut self, n: u32, mat: u32, record: u32) {
        let f = self.eg.layout.file;
        let group = self.eg.group;
        self.part_init(n, f.roots[1], mat, group, f.env, record);
    }

    fn body_of(&self, chr: u32) -> u32 {
        self.u32(chr + 0x54)
    }
}

/// 0042's start (1000a610): the parts' matrix (10007e90), the file (OEF2s A and B, the group of A with its
/// programs, the environment; A's textures, B's sounds cued with mask 2), the task tag and the roots; the actor's
/// character (actor 0x14) and the nodes around it (its place 600 lower, its matrix, its scale and facing, the
/// point on its element 0x6b, the rising body's place, spin, scale and matrix); the camera task (10009040) and the
/// event task (1000a580).
pub fn rising_start(c: &mut Ctx, id: u32) {
    use m0042::*;
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.vec_init(f.parts_place, Class::Vec, 0, [0.0, 0.0, 0.0, 1.0]);
    c.ivec_init(f.parts_angles, 0, [0; 3]);
    c.vec_init(f.parts_scale, Class::Vec, 0, [1.0; 4]);
    c.std_mat_init(f.parts_mat, 0, 0, f.parts_place, f.parts_angles, f.parts_scale);
    relocate::oef2_set(&mut c.e.space, f.oef2);
    relocate::oef2_set(&mut c.e.space, OEF2_B);
    let g = relocate::oef2_get(&c.e.space, f.oef2, 8, f.group);
    relocate::bind(&mut c.e.space, g, f.table);
    let lists = [c.u32(g + 0x14), c.u32(g + 0x18), c.u32(g + 0x1c)];
    for (k, v) in lists.iter().enumerate() {
        c.set_u32(f.env + 0x20 + 4 * k as u32, *v);
    }
    c.e.env = super::Env::new(&mut c.e.space, g, lists, f.heap, f.heap_size);
    c.set_u32(f.env + 0x14, 0);
    c.eg.group = g;
    log::trace!("Ego effect {}: its textures (0x378, OEF2 A 0..0xb) are the renderer's", c.e.magic);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.sounds_cue(&super::sdk::EffectSound::sequences(&c.e.space, OEF2_B, 0, 1000), 2);
    }
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    let root = f.roots[0];
    c.chr_init(ACTOR, root, 0x14, 1);
    let body = c.body_of(ACTOR);
    let at = c.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(body));
    c.set_vec(PLACE_KEPT, [at[0], at[1], at[2], 1.0]);
    c.vec_init(BELOW, Class::Vec, root, [at[0], at[1] - 600.0, at[2], 1.0]);
    c.vec_init(ACTOR_PLACE, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    c.std_mat_init(ACTOR_MAT, root, f.parts_mat, ACTOR_PLACE, f.parts_angles, f.parts_scale);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_chr_clip(body, false);
    }
    c.vec_init(PLACE2, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    // 10003d30: the body's scale (an actor's: 0x3c / 0x40 / 0x44), w its model size / 1000 (0x454).
    let (s, size) = c.h.api.as_deref().map_or(([0.0; 3], 0.0), |x| (x.body_scale(body), x.data_scale(body)));
    c.vec_init(SCALE2, Class::Vec, root, [s[0], s[1], s[2], size * 0.001]);
    let facing = c.h.api.as_deref().map_or(0.0, |x| x.chr_facing(body));
    c.ivec_init(ANGLES2, root, [0, facing_units(facing), 0]);
    c.std_mat_init(MAT2, root, f.parts_mat, PLACE2, ANGLES2, SCALE2);
    c.set_u8(MAT2 + 0x148, 1);
    c.node_init(BONE, Class::BonePos, root);
    c.set_f32(BONE + 0x28, 1.0);
    c.set_vec(BONE + 0x2c, [0.0; 4]);
    c.set_u32(BONE + 0x3c, body);
    c.set_u32(BONE + 0x40, 0x6b);
    let a = c.ints(ANGLES2 + 0x1c);
    c.ivec_init(FACING, root, [a[0], a[1], a[2]]);
    c.std_mat_init(FACING_MAT, root, f.parts_mat, ACTOR_PLACE, FACING, f.parts_scale);
    c.ivec_init(SPIN, root, [0; 3]);
    let s2 = c.vec(SCALE2 + 0x1c);
    c.vec_init(BODY_SCALE, Class::Vec, root, s2);
    c.vec_init(RISE, Class::Vec, root, [0.0, s2[1] * -350.0, 0.0, 0.0]);
    c.node_init(RISE_SUM, Class::SumVec, root);
    c.set_u32(RISE_SUM + 0x2c, RISE);
    c.set_u32(RISE_SUM + 0x30, BELOW);
    c.std_mat_init(RISE_MAT, root, f.parts_mat, RISE_SUM, SPIN, BODY_SCALE);
    c.set_u8(RISE_MAT + 0x148, 1);
    rising_camera_init(c);
    c.task_add(EVENT_TASK, EVENT_JOB, DATA);
    c.set_u32(EVENT_TASK + 0x18, 0);
    c.set_u32(EVENT_TASK + 0x20, 0);
    c.set_u32(EVENT_TASK + 0x1c, 0);
}

/// 10009040: the camera task (first in the list; its data is itself); the eye's turn and matrix (on the actor's
/// matrix), the camera's eye and focus as they are now (0xa80), the camera matrix (10003960); the blur on root 1
/// (strength 1), the radial blur (10008470: the bone point and the parts' matrix, flags 2); map group 2 not drawn;
/// the colour ramps (root 1); the camera script at 0.
fn rising_camera_init(c: &mut Ctx) {
    use m0042::*;
    let f = c.eg.layout.file;
    let (root, root1) = (f.roots[0], f.roots[1]);
    c.task_add(CAMERA_TASK, CAMERA_JOB, CAMERA_TASK);
    c.ivec_init(CAM_ANGLES, root, [0; 3]);
    c.std_mat_init(CAM_EYE_MAT, root, ACTOR_MAT, f.parts_place, CAM_ANGLES, f.parts_scale);
    c.set_u8(CAM_EYE_MAT + 0x148, 1);
    let (eye, focus) =
        c.h.api.as_deref().map_or(([0.0; 3], [0.0; 3]), |x| (x.camera_shown(1), x.camera_shown(0)));
    c.vec_init(CAM_EYE, Class::Vec, root, [eye[0], eye[1], eye[2], 1.0]);
    c.vec_init(CAM_FOCUS, Class::Vec, root, [focus[0], focus[1], focus[2], 1.0]);
    // 10003960: the camera matrix with its own place, scale and turn nodes as children.
    c.std_mat_init(CAM, root, f.parts_mat, CAM + 0x17c, CAM + 0x1d4, CAM + 0x1a8);
    let d = c.descriptor(Class::CamMat);
    c.set_u32(CAM, d);
    c.ivec_init(CAM + 0x1d4, CAM, [0; 3]);
    c.set_u32(CAM + 0x1fc, 1);
    c.vec_init(CAM + 0x1a8, Class::Vec, CAM, [1.0; 4]);
    c.vec_init(CAM + 0x17c, Class::Vec, CAM, [0.0, 0.0, 0.0, 1.0]);
    c.set_u32(CAM + 0x15c, RISE_MAT);
    c.set_u32(CAM + 0x164, CAM_FOCUS);
    c.set_u32(CAM + 0x160, f.parts_mat);
    c.set_u32(CAM + 0x168, CAM_EYE);
    c.set_u8(CAM + 0x178, 0);
    let cam = c.h.api.as_deref().map_or(0, |x| x.camera_active(0));
    c.set_u32(CAM + 0x170, cam);
    c.set_f32(CAM + 0x16c, 1.0);
    c.node_init(BLUR, Class::EgdBlur, root1);
    c.set_u8(BLUR + 0x1c, 1);
    c.set_u32(BLUR + 0x24, 0);
    c.node_init(BLUR2, Class::EgdBlur2, root1);
    c.set_u32(BLUR2 + 0x70, f.parts_mat);
    c.set_u32(BLUR2 + 0x6c, BONE);
    c.set_u32(BLUR2 + 0x74, 0);
    c.set_u32(BLUR2 + 0x68, 2);
    if let Some(api) = c.h.api.as_deref_mut() {
        let v = api.map_groups() & !4;
        api.set_map_groups(v);
    }
    c.colour_init(BGVAL, root1);
    c.set_u32(CAMERA_STATE, 0);
    c.set_u32(CAMERA_TASK + 0x18, 0);
    c.set_u32(CAMERA_TASK + 0x1c, 0);
}

/// 0042's stop (1000b060): the actor's clip flag back on (0x28(body, 1)); both characters end.
pub fn rising_stop(c: &mut Ctx) {
    use m0042::*;
    let body = c.body_of(ACTOR);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_chr_clip(body, true);
    }
    c.chr_end(ACTOR);
    c.chr_end(CARRIED);
}

/// A frame's time (1/30 s as the files add it).
pub(super) const FRAME_TIME: f32 = 0.033_333_335;

impl Ctx<'_, '_, '_> {
    fn set_xyz(&mut self, at: u32, v: [f32; 3]) {
        for (k, x) in v.iter().enumerate() {
            self.set_f32(at + 4 * k as u32, *x);
        }
    }

    /// The camera matrix's focus and eye: their matrices and values (x, y, z).
    fn rising_view(&mut self, focus_mat: u32, focus: [f32; 3], eye_mat: u32, eye: [f32; 3]) {
        use m0042::*;
        self.set_u32(CAM + 0x15c, focus_mat);
        self.set_xyz(CAM_FOCUS + 0x1c, focus);
        self.set_u32(CAM + 0x160, eye_mat);
        self.set_xyz(CAM_EYE + 0x1c, eye);
    }

    fn rising_camera_call(&mut self, f: impl FnOnce(&mut dyn super::sdk::EffectApi, u32)) {
        let cam = self.u32(m0042::CAM + 0x170);
        if let Some(api) = self.h.api.as_deref_mut() {
            f(api, cam);
        }
    }

    /// The colour ramps' targets (+0x2c.. the colour, +0x5c.. the light): the ones given.
    fn bgval_targets(&mut self, at: &[(u32, f32)]) {
        for &(o, v) in at {
            self.set_f32(m0042::BGVAL + o, v);
        }
    }
}

/// 0042's camera script (100085b0; the state at 1039_97fc, set by the event task): each frame its time and
/// frame count; per state the camera matrix's focus and eye (their matrices and points), its ease, the roll and
/// screen distance, the blurs, the colour ramps, the screen shake and the vibration; 10000 ends it.
fn job_rising_camera(c: &mut Ctx, task: u32) {
    use m0042::*;
    let d = task;
    let frames = c.u32(d + 0x20).wrapping_add(1);
    c.set_u32(d + 0x20, frames);
    let t = c.f32(d + 0x1c) + FRAME_TIME;
    c.set_f32(d + 0x18, c.f32(d + 0x18) + FRAME_TIME);
    c.set_f32(d + 0x1c, t);
    let state = c.u32(CAMERA_STATE);
    if state > 10000 {
        return;
    }
    if state == 10000 {
        c.item_remove(task);
        return;
    }
    let parts = c.eg.layout.file.parts_mat;
    let eye = CAM_EYE + 0x1c;
    let focus = CAM_FOCUS + 0x1c;
    let blur_strength = BLUR + 0x1c;
    // The eye's sway (0xb, 100): y −40 − (1 − d)·20, z (1 − d)·90 + 80, the decay d × 0.85.
    let sway = |c: &mut Ctx| {
        let k = c.f32(d + 0x28);
        c.set_f32(eye + 4, -40.0 - (1.0 - k) * 20.0);
        c.set_f32(eye + 8, (1.0 - k) * 90.0 + 80.0);
        k
    };
    match state {
        0 => {
            c.set_u32(CAM + 0x15c, parts);
            c.set_u32(CAM + 0x160, parts);
            c.set_f32(CAM + 0x16c, 1.0);
            c.bgval_targets(&[
                (0x68, 0.0),
                (0x64, 0.0),
                (0x60, 0.0),
                (0x5c, 0.0),
                (0x34, 0.0),
                (0x30, 0.0),
                (0x2c, 0.0),
            ]);
            c.colour_ramp(BGVAL, 0.02);
            c.set_u32(CAMERA_STATE, 1);
            c.set_u32(d + 0x20, 0);
        }
        1 => {
            if frames > 0x27 {
                c.set_u32(CAMERA_STATE, 2);
            }
        }
        2 => {
            let y = c.f32(focus + 4) - 4.0;
            c.set_f32(focus + 4, y);
        }
        10 | 0xb => {
            if state == 10 {
                if let Some(api) = c.h.api.as_deref_mut() {
                    let v = api.map_groups() | 4;
                    api.set_map_groups(v);
                }
                c.set_u32(CAM + 0x15c, ACTOR_MAT);
                c.set_xyz(focus, [0.0, -5.0, 0.0]);
                c.set_u32(CAM + 0x160, ACTOR_MAT);
                c.set_f32(eye, 0.0);
                c.set_f32(CAM + 0x16c, 1.0);
                c.rising_camera_call(|api, cam| api.camera_set_roll(cam, 0.0));
                c.set_u32(CAM_ANGLES + 0x20, 0x1800);
                c.set_f32(d + 0x28, 1.0);
                c.set_f32(d + 0x24, 30.0);
                c.set_f32(d + 0x1c, 0.0);
                c.set_u8(blur_strength, 1);
                c.set_f32(BLUR + 0x20, 1.0);
            }
            c.node_init(d + CAM_SPIN, Class::AddIVec, CAM_ANGLES);
            c.set_u32(CAM + 0x160, CAM_EYE_MAT);
            c.set_u32(CAMERA_STATE, if state == 10 { 12 } else { 0xc });
            let k = sway(c);
            c.set_u8(blur_strength, 0x55);
            c.set_f32(d + 0x28, k * 0.85);
        }
        0x14 => {
            c.rising_camera_call(|api, cam| {
                api.camera_set_roll(cam, f32::from_bits(0x3e20_d97c));
                api.camera_set_distance(cam, 400.0);
            });
            c.rising_view(ACTOR_MAT, [-18.0, -55.0, 0.0], ACTOR_MAT, [18.0, -50.0, 68.0]);
            c.set_f32(CAM + 0x16c, 1.0);
            c.set_u32(CAMERA_STATE, 0x15);
            c.set_u8(blur_strength, 0x70);
            c.set_u32(BLUR + 0x24, 1);
        }
        0x15 => {
            let x = c.f32(focus) - 0.05;
            c.set_f32(focus, x);
            let x = c.f32(eye) + 0.05;
            c.set_f32(eye, x);
        }
        0x3c => {
            c.rising_se(SE_CAMERA, parts, 3, 7);
            let b = relocate::oef2_get(&c.e.space, OEF2_B, 5, 0);
            let b = super::sdk::vibration_bytes(&c.e.space, b, 2);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.vibration(7, 2, b);
            }
            c.unlink(BLUR);
            c.rising_camera_call(|api, cam| {
                api.camera_set_roll(cam, 0.0);
                api.camera_set_distance(cam, 1024.0);
            });
            let (root, scale) = (c.eg.layout.file.roots[0], c.eg.layout.file.parts_scale);
            c.std_mat_init(d + CAM_OWN_MAT, root, parts, BONE, ANGLES2, scale);
            c.set_u32(CAM + 0x15c, d + CAM_OWN_MAT);
            c.set_xyz(focus, [0.0; 3]);
            c.set_u32(CAM_EYE_MAT + 0x144, ANGLES2);
            c.set_u32(CAM + 0x160, CAM_EYE_MAT);
            c.set_u32(CAMERA_STATE, 0x3d);
            c.set_xyz(eye, [60.0, -90.0, -50.0]);
            c.set_f32(CAM + 0x16c, 1.0);
        }
        0x3d | 0x3e => {
            let f = c.u32(BLUR2 + 0x68) | 3;
            c.set_u32(BLUR2 + 0x68, f);
            c.set_u32(BLUR2 + 0x74, 0);
            c.set_vec(BLUR2 + 0x1c, [128.0, 128.0, 128.0, 0.0]);
            c.set_vec(BLUR2 + 0x2c, [128.0, 128.0, 128.0, 78.0]);
            c.set_f32(BLUR2 + 0x5c, 1.0);
            c.set_f32(BLUR2 + 0x60, f32::from_bits(0x3f79_999a));
            c.set_f32(BLUR2 + 0x4c, 0.05);
            c.set_f32(BLUR2 + 0x54, 0.05);
            c.set_u32(CAMERA_STATE, 0x3f);
        }
        0x46 => {
            c.set_f32(focus + 4, 0.0);
            c.set_xyz(eye, [30.0, -20.0, -80.0]);
            c.set_u32(CAMERA_STATE, 0x47);
        }
        0x50 => {
            let all = [0x68, 0x64, 0x60, 0x5c, 0x38, 0x34, 0x30, 0x2c].map(|o| (o, 1.0));
            c.bgval_targets(&all);
            c.colour_ramp_end(BGVAL, f32::from_bits(0x3da3_d70a), 1.0);
            let f = c.u32(BLUR2 + 0x68) & !1;
            c.set_u32(BLUR2 + 0x68, f);
            c.unlink(BLUR2);
            c.rising_view(ACTOR_MAT, [0.0, -90.0, 0.0], ACTOR_MAT, [80.0, 50.0, -100.0]);
            c.set_u32(CAMERA_STATE, 0x51);
        }
        0x51 => c.set_u32(CAMERA_STATE, 0x52),
        0x5a => {
            c.rising_view(RISE_MAT, [0.0, 90000.0, 0.0], ACTOR_MAT, [0.0, -500.0, -35.0]);
            let f = c.u32(BGVAL + 0xac) | 1;
            c.set_u32(BGVAL + 0xac, f);
            c.bgval_targets(&[
                (0x5c, 0.6),
                (0x2c, 0.6),
                (0x64, 0.5),
                (0x34, 0.5),
                (0x68, 0.45),
                (0x60, 0.45),
                (0x30, 0.45),
            ]);
            c.set_f32(BGVAL + 0x9c, 0.01);
            c.set_f32(BGVAL + 0xa0, 0.0);
            c.set_f32(CAM + 0x16c, 1.0);
            c.set_u32(CAMERA_STATE, 0x5b);
        }
        0x5b => {
            c.set_f32(CAM + 0x16c, 0.2);
            c.set_f32(d + 0x1c, 0.0);
            c.rising_camera_call(|api, cam| api.camera_set_roll(cam, f32::from_bits(0x3ef1_463b)));
            c.set_u32(CAMERA_STATE, 0x5c);
            c.set_f32(BLUR + 0x20, f32::from_bits(0x3f73_3333));
        }
        0x5c => {
            let y = c.f32(eye + 4) + 2.2;
            c.set_f32(eye + 4, y);
            if 2.0 <= t {
                c.set_u8(blur_strength, ((t - 2.0) * 37.0) as i32 as u8);
                if 3.0 <= t {
                    c.set_u32(CAMERA_STATE, 0x5d);
                }
            }
        }
        100 | 0x65 => {
            let mut next = state;
            if state == 100 {
                let k = sway(c);
                c.set_f32(d + 0x28, k * 0.85);
                let spin = c.u32(d + 0x310).wrapping_add(1);
                c.set_u32(d + 0x310, spin);
                let strength = c.u8(blur_strength);
                if 2 < strength {
                    let v = (random_unit(c) - f32::from_bits(0x3fbe_b852)) * c.f32(d + 0x24);
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.screen_offset(v.to_bits(), v.to_bits());
                    }
                    c.set_u8(blur_strength, (f32::from(strength) * f32::from_bits(0x3f7a_e148)) as i32 as u8);
                    let s = c.f32(d + 0x24) * f32::from_bits(0x3f66_6666);
                    c.set_f32(d + 0x24, s);
                    return;
                }
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.screen_offset(0, 0);
                }
                next = 101;
                c.set_u8(blur_strength, 1);
                c.set_u32(CAMERA_STATE, next);
            }
            let spin = c.u32(d + 0x310).wrapping_add(1);
            c.set_u32(d + 0x310, spin);
            if 0x7f < spin as i32 {
                c.set_u32(CAMERA_STATE, next + 1);
            }
        }
        0x6e => {
            c.rising_camera_call(|api, cam| api.camera_set_distance(cam, 1024.0));
            if let Some(api) = c.h.api.as_deref_mut() {
                api.screen_offset(0, 0);
            }
            c.rising_view(ACTOR_MAT, [0.0, -70.0, 0.0], ACTOR_MAT, [40.0, -120.0, -50.0]);
            c.set_f32(CAM + 0x16c, 0.1);
            c.set_u32(CAMERA_STATE, 0x6f);
            c.set_f32(d + 0x28, 1.0);
            c.set_u32(d + 0x20, 0);
        }
        0x6f => {
            if frames > 0xe {
                let k = c.f32(d + 0x28);
                c.set_f32(eye + 8, k * 75.0 - 125.0);
                c.set_f32(d + 0x28, k * 0.9);
            }
        }
        _ => {}
    }
}

/// 0042's event task (10009490, its data 1011_6510: +0x2a88 its state, +0x2a8c / +0x2a90 two times, +0x2a94 the
/// models made, +0x2a98 its frames): the actor's motions and parts, the body carried up out of the ground on the
/// rising matrix with four models trailing about it, its landing, and the camera script's states; 10000 ends it
/// (and the camera script).
fn job_rising_event(c: &mut Ctx, task: u32, d: u32) {
    use m0042::*;
    let f = c.eg.layout.file;
    let (root, parts) = (f.roots[0], f.parts_mat);
    let t2 = c.f32(d + 0x2a90) + FRAME_TIME;
    let frames = c.u32(d + 0x2a98).wrapping_add(1);
    c.set_u32(d + 0x2a98, frames);
    c.set_f32(d + 0x2a8c, c.f32(d + 0x2a8c) + FRAME_TIME);
    c.set_f32(d + 0x2a90, t2);
    let state_at = d + 0x2a88;
    let next = |c: &mut Ctx| {
        let s = c.u32(state_at) + 1;
        c.set_u32(state_at, s);
    };
    let actor_body = c.body_of(ACTOR);
    loop {
        let state = c.u32(state_at);
        if state > 10000 {
            return;
        }
        if state == 10000 {
            c.set_u32(CAMERA_STATE, 10000);
            c.item_remove(task);
            return;
        }
        match state {
            0 => c.set_u32(state_at, 100),
            0x1e => {
                next(c);
                return;
            }
            0x1f => {
                if c.f32(RISE + 0x20) < c.f32(PLACE2 + 0x20) {
                    return;
                }
                c.set_f32(RISE + 0x20, 0.0);
                c.set_f32(d + 0x4c, 0.0);
                c.set_f32(d + 0x20, 0.0);
                let p = c.vec(PLACE_KEPT);
                c.set_vec(d + 0xed8, p);
                c.set_f32(d + 0xf10, f32::from_bits(0x3e4c_cccd));
                let y = c.f32(d + 0xedc) - 0.1;
                c.set_f32(d + 0xedc, y);
                c.part_free(d + 0xc70);
                c.rising_part(d + 0xc70, d + 0xd70, 1);
                c.rising_se(SE_RISE, d + 0xd70, 1, 7);
                next(c);
                c.set_u32(CAMERA_STATE, 100);
                return;
            }
            0x20 => {
                if 0 <= c.u32(d + 0x78) as i32 {
                    let v = c.u32(d + 0x78).wrapping_sub(0x40);
                    c.set_u32(d + 0x78, v);
                    return;
                }
                let carried = c.body_of(CARRIED);
                if c.h.api.as_deref().map_or(0, |x| x.wait_motion(carried)) != 0 {
                    return;
                }
                c.unlink(d + 0x58);
                let y = c.f32(RISE + 0x20) - c.f32(SCALE2 + 0x20) * 150.0;
                c.set_f32(RISE + 0x20, y);
                c.set_f32(d + 0x4c, f32::from_bits(0xbc13_74bc));
                c.set_f32(d + 0x20, 0.0);
                c.chr_motion(CARRIED, 0x300f_1000);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.chr_motion_blend(carried, 0);
                }
                c.rising_se(SE_LAND, d + 0xd70, 2, 7);
                c.set_u32(CAMERA_STATE, 0x14);
                c.set_f32(d + 0x2a90, 0.0);
                c.set_u32(state_at, 0x28);
                return;
            }
            0x28 | 0x32 => {
                if state == 0x28 {
                    if t2 < 1.6 {
                        return;
                    }
                    c.unlink(d + 0x2c);
                    c.set_f32(d + 0x20, f32::from_bits(0xbf33_3333));
                    c.part_free(d + 0xc70);
                    c.rising_part(d + 0xc70, d + 0xd70, 3);
                    c.set_u32(state_at, 0x32);
                }
                if !c.h.api.as_deref().is_some_and(|x| x.sounds_loading()) {
                    c.set_u32(state_at, 200);
                }
                return;
            }
            0x46..=0x48 => {
                if state == 0x46 {
                    next(c);
                    c.set_f32(d + 0x2a90, 0.0);
                }
                if state <= 0x47 {
                    next(c);
                    c.set_u32(CAMERA_STATE, 0x50);
                }
                if c.h.api.as_deref().map_or(0, |x| x.wait_motion(actor_body)) != 0 {
                    return;
                }
                if !c.h.api.as_deref().is_some_and(|x| x.sounds_loading()) {
                    c.chr_motion(ACTOR, 0x3007_105b);
                    if let Some(api) = c.h.api.as_deref_mut() {
                        api.chr_motion_blend(actor_body, 0);
                    }
                    c.set_u32(CAMERA_STATE, 0x6e);
                    c.set_u32(state_at, 0x50);
                }
                return;
            }
            0x50 | 0x51 => {
                if state == 0x50 {
                    next(c);
                    c.set_f32(d + 0x2a90, 0.0);
                }
                if c.f32(d + 0x2a90) < 4.0 {
                    return;
                }
                c.set_u32(state_at, 10000);
            }
            0x5a | 0x5b => {
                if state == 0x5a {
                    let below = c.vec(BELOW + 0x1c);
                    c.vec_init(d + 0xebc, Class::Vec, root, below);
                    c.vec_init(d + 0xee8, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(0x3f66_6666)]);
                    c.std_mat_init(d + 0xd70, root, parts, d + 0xebc, f.parts_angles, d + 0xee8);
                    c.rising_part(d + 0xc70, d + 0xd70, 4);
                    next(c);
                    c.set_u32(CAMERA_STATE, 0x5a);
                }
                if c.f32(d + 0x2a8c) < 2.2 {
                    return;
                }
                rising_carry(c, d);
            }
            0x14 => {
                if !rising_models(c, d) {
                    return;
                }
            }
            100 => {
                c.rising_se(SE_START, ACTOR_MAT, 0, 1);
                let at = c.h.api.as_deref().map_or([0.0; 3], |x| x.chr_position(x.actor_handle(0x16)));
                c.vec_init(d + 0x9c4, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                c.vec_init(d + 0x9f0, Class::Vec, root, [1.0; 4]);
                c.std_mat_init(d + 0xa1c, root, parts, d + 0x9c4, f.parts_angles, d + 0x9f0);
                c.rising_part(d + 0xb70, d + 0xa1c, 5);
                c.set_u32(d + 0x2a98, 0);
                next(c);
                return;
            }
            0x65 => {
                if (frames as i32) < 0x19 {
                    return;
                }
                let b = relocate::oef2_get(&c.e.space, OEF2_B, 5, 0);
                let b = super::sdk::vibration_bytes(&c.e.space, b, 1);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.vibration(7, 1, b);
                }
                next(c);
                return;
            }
            0x66 => {
                if (frames as i32) < 0x55 {
                    return;
                }
                c.set_f32(d + 0x2a8c, 0.0);
                c.set_u32(state_at, 0x5a);
            }
            200 => {
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.chr_hold(actor_body, false);
                }
                c.chr_motion(ACTOR, 0x3007_105a);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.chr_motion_blend(actor_body, 0);
                }
                c.set_f32(d + 0x2a90, 0.0);
                c.set_u32(d + 0x2a98, 0);
                next(c);
                return;
            }
            0xc9 => {
                if (frames as i32) < 2 {
                    return;
                }
                c.set_u32(CAMERA_STATE, 0x3c);
                next(c);
                return;
            }
            0xca..=0xcc => {
                if state == 0xca {
                    rising_late(c, d);
                }
                if state <= 0xcb {
                    if c.f32(d + 0x2a90) < 2.0 {
                        return;
                    }
                    c.set_u32(state_at, 0xcc);
                    c.set_u32(CAMERA_STATE, 0x46);
                }
                if c.f32(d + 0x2a90) < f32::from_bits(0x4089_999a) {
                    return;
                }
                c.set_f32(d + 0x24, f32::from_bits(0xbecc_cccd));
                c.set_f32(d + 0x20, -1.0);
                c.set_u32(state_at, 0x46);
                return;
            }
            _ => return,
        }
    }
}

/// 0042's 0x5b (2.2 s on): the carried character (actor 0x15) drawn by the rising matrix (its motion stopped,
/// clip off, origin matrix 1039_a200's world, hold off, motion 0x300f1002, blend 0); the rise (3 a frame, more by
/// 0.45 each frame) and the spin (0x400 a frame); the two trails about it; → 0x14 (the same frame).
fn rising_carry(c: &mut Ctx, d: u32) {
    use m0042::*;
    let f = c.eg.layout.file;
    let (root, root1) = (f.roots[0], f.roots[1]);
    c.chr_init(CARRIED, root, 0x15, 1);
    let body = c.body_of(CARRIED);
    let org = c.mat(RISE_MAT + 0x9c);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_motion_stop(body);
        api.set_chr_clip(body, false);
        api.set_org(body, Some(org));
    }
    c.eg.orgs.push((body, RISE_MAT + 0x9c));
    let fl = c.u16(CARRIED + 0x90) | 0x10;
    c.set_u16(CARRIED + 0x90, fl);
    c.set_u32(CARRIED + 0x4c, RISE_MAT);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_hold(body, false);
    }
    c.chr_motion(CARRIED, 0x300f_1002);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_motion_blend(body, 0);
    }
    c.node_init(d + 0x58, Class::AddIVec, SPIN);
    c.set_ints(d + 0x74, [0, 0x400, 0, c.u32(d + 0x80)]);
    c.node_init(d, Class::AddVec, RISE);
    c.set_vec(d + 0x1c, [0.0, 3.0, 0.0, 0.0]);
    c.node_init(d + 0x2c, Class::AddVec, d);
    c.set_vec(d + 0x48, [0.0, f32::from_bits(0x3ee6_6667), 0.0, 0.0]);
    for k in 0..2u32 {
        let v = CHAIN_VEC + k * 0x2c;
        c.node_init(v, Class::Vec, root);
        c.set_f32(v + 0x20, f32::from_bits(0x479e_b100));
        c.set_f32(v + 0x28, 1.0);
        let sum = CHAIN_SUM + k * 0x34;
        c.node_init(sum, Class::SumVec, root);
        c.set_u32(sum + 0x2c, v);
        c.set_u32(sum + 0x30, RISE_SUM);
        let point = CHAIN_POINT + k * 0x34;
        c.node_init(point, Class::RtPos, root);
        c.set_u32(point + 0x2c, v);
        c.set_u32(point + 0x30, RISE_MAT);
        let stack = CHAIN_STACK + k * 0x3c;
        c.node_init(stack, Class::VecStk, root);
        c.set_u32(stack + 0x20, CHAIN_BUFFER + k * 0x400);
        c.set_u32(stack + 0x30, 0);
        c.set_u16(stack + 0x34, 0);
        c.set_u32(stack + 0x1c, 0x10_0040);
        c.set_u32(stack + 0x38, point);
        let trail = CHAIN_TRAIL + k * 0x24;
        c.node_init(trail, Class::DttTail, root1);
        c.set_u32(trail + 0x1c, stack);
        c.set_u16(trail + 0x20, (k * 3 + 4) as u16);
    }
    c.set_f32(CHAIN_VEC + 0x1c, -6000.0);
    c.set_f32(CHAIN_VEC + 0x24, 3000.0);
    c.set_f32(CHAIN_VEC + 0x2c + 0x1c, 4000.0);
    c.set_f32(CHAIN_VEC + 0x2c + 0x24, 0.0);
    c.set_u32(d + 0x2a94, 0);
    c.set_u32(d + 0x2a98, 0);
    c.set_f32(d + 0x2a90, 0.0);
    c.set_u32(d + 0x2a88, 0x14);
}

/// 0042's 0x14: a model every 0.17 s (four): its place 320 above the rising matrix's, its scale (1, 2, 1) growing
/// by a random w, its turn (half round on X, random on Y) spinning, its matrix and the model (OEF2 B kind 4 entry
/// 0, alpha 0x40). Once the carried body's motion is done: the rise from 200 below the parts' place, the camera
/// script at 10, the rising matrix on the actor's, motion 0x300f1003, the four models and the two trails gone;
/// → 0x1e.
/// False while it waits.
fn rising_models(c: &mut Ctx, d: u32) -> bool {
    use m0042::*;
    let f = c.eg.layout.file;
    let (root, root1, parts) = (f.roots[0], f.roots[1], f.parts_mat);
    let k = c.u32(d + 0x2a94);
    if (k as i32) < 4 && f32::from_bits(0x3e2e_147b) <= c.f32(d + 0x2a90) {
        let rnd = c.h.api.as_deref_mut().map_or(0, |x| x.effect_random());
        let place = d + (k + 3) * 0x2c;
        let p = c.vec(RISE_MAT + 0xcc);
        c.vec_init(place, Class::Vec, root, [p[0], p[1] + 320.0, p[2], p[3]]);
        let size = d + (k + 7) * 0x2c;
        let s = c.vec(f.parts_scale + 0x1c);
        c.vec_init(size, Class::Vec, root, [s[0], 2.0, s[2], 0.0]);
        let turn = d + (k + 0xf) * 0x2c;
        c.ivec_init(turn, root, [0x8000, rnd & 0xffff, 0]);
        let spin = d + (k + 0x13) * 0x2c;
        c.node_init(spin, Class::AddIVec, turn);
        c.set_u32(spin + 0x1c, 0);
        c.set_u32(spin + 0x20, (rnd & 0x400) + 0x200);
        c.set_u32(spin + 0x24, 0);
        let grow = d + (k + 0xb) * 0x2c;
        c.node_init(grow, Class::AddVec, size);
        let pp = c.vec(f.parts_place + 0x1c);
        let w = (random_unit(c) - f32::from_bits(0x3f7d_70a4)) * f32::from_bits(0x39d1_b717)
            + f32::from_bits(0x38d1_b717);
        c.set_vec(grow + 0x1c, [pp[0], pp[1], pp[2], w]);
        let mat = d + 0x3f4 + k * 0x14c;
        c.std_mat_init(mat, root, parts, place, turn, size);
        let model = relocate::oef2_get(&c.e.space, OEF2_B, 4, 0);
        let omd = d + 0x924 + k * 0x28;
        c.omd_init(omd, root1, mat, model, 0x8080_8080);
        c.set_u8(omd + 0x27, 0x40);
        c.set_u32(d + 0x2a94, k + 1);
        c.set_f32(d + 0x2a90, 0.0);
    }
    let carried = c.body_of(CARRIED);
    if c.h.api.as_deref().map_or(0, |x| x.wait_motion(carried)) != 0 {
        return false;
    }
    let pp = c.vec(f.parts_place + 0x1c);
    c.set_f32(RISE + 0x1c, pp[0]);
    c.set_f32(RISE + 0x24, pp[2]);
    c.set_f32(RISE + 0x20, pp[1] - 200.0);
    c.set_u32(CAMERA_STATE, 10);
    c.set_u32(RISE_SUM + 0x30, f.parts_place);
    c.set_u32(RISE_MAT + 0x128, ACTOR_MAT);
    c.chr_motion(CARRIED, 0x300f_1003);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_motion_blend(carried, 0);
    }
    for k in 0..4 {
        c.omd_end(d + 0x924 + k * 0x28);
    }
    for k in 0..2 {
        c.unlink(CHAIN_VEC + k * 0x2c);
        c.unlink(CHAIN_SUM + k * 0x34);
        c.unlink(CHAIN_POINT + k * 0x34);
        c.unlink(CHAIN_STACK + k * 0x3c);
        c.unlink(CHAIN_TRAIL + k * 0x24);
    }
    c.set_f32(d + 0x2a90, 0.0);
    c.set_u32(d + 0x2a98, 0);
    c.set_u32(d + 0x2a88, 0x1e);
    true
}

/// 0042's 0xca: a matrix at the actor's element point (1039_aec0) the rising matrix now hangs on, the spin off, the
/// rise at (scale x·2, scale y·−317, scale z·15) from the parts' place, motion 0x300f1001 (blend 0), the part
/// again (record 2), A's texture 0xc cued.
fn rising_late(c: &mut Ctx, d: u32) {
    use m0042::*;
    let f = c.eg.layout.file;
    c.std_mat_init(LATE_MAT, f.roots[0], f.parts_mat, BONE, ANGLES2, f.parts_scale);
    c.set_u32(SPIN + 0x20, 0);
    c.set_u32(RISE_MAT + 0x128, LATE_MAT);
    c.set_f32(d + 0x20, 0.0);
    let s = c.vec(SCALE2 + 0x1c);
    c.set_f32(RISE + 0x1c, s[0] * 2.0);
    c.set_f32(RISE + 0x24, s[2] * 15.0);
    c.set_u32(RISE_SUM + 0x30, f.parts_place);
    c.set_f32(RISE + 0x20, s[1] * -317.0);
    c.chr_motion(CARRIED, 0x300f_1001);
    let carried = c.body_of(CARRIED);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.chr_motion_blend(carried, 0);
    }
    c.set_f32(d + 0xf10, f32::from_bits(0x3eb3_3333));
    c.part_free(d + 0xc70);
    c.rising_part(d + 0xc70, d + 0xd70, 2);
    log::trace!("Ego effect {}: texture 0xc of OEF2 A cued (0x378) is the renderer's", c.e.magic);
    c.set_u32(d + 0x2a88, 0xcb);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppp::driver::Effect;

    /// The elemental items' and spells' files load with every program they name, hold the part records their parts
    /// take, and their sounds.
    /// The files with an EgoTgts keep the engine's target list in their memory, and a lightning burst's parts exist.
    #[test]
    fn the_hit_files_hold_their_targets() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [
            411, 412, 414, 425, 439, 441, 493, 495, 500, 674, 620, 621, 676, 677, 678, 679, 682, 683, 684,
            685,
        ] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let mut e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = super::super::ego::TARGET_LISTS;
            e.space.set_u8(list + 0x1f * 0x20 + 0x1f, 0x14);
            assert_eq!((e.space.u8(list + 0x1f * 0x20 + 0x1f), e.space.faults.get()), (0x14, 0), "{magic}");
            let v = hits_values(magic).unwrap();
            let f = super::super::ego_layouts::EGO_GLOBALS.iter().find(|g| g.0 == magic).unwrap().1.unwrap();
            relocate::oef2_set(&mut e.space, f.oef2);
            let group = relocate::oef2_get(&e.space, f.oef2, 8, f.group);
            relocate::bind(&mut e.space, group, f.table);
            let records = e.space.u32(group + 0x10);
            let parts = match v.spawn_kind {
                1 | 2 | 5 | 6 | SPAWN_FOUR => 0..1,
                SPAWN_FIRA => 1..4,
                3 | 8 => 1..2,
                _ => 0..3,
            };
            for k in parts {
                assert_ne!(e.space.u32(records + 4 * k), 0, "{magic}: part record {k}");
            }
        }
    }

    #[test]
    fn the_elemental_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [82, 83, 86, 87, 88, 89, 90, 91, 94, 95, 96, 97] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let mut e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let v = element_values(magic).unwrap();
            let f = super::super::ego_layouts::EGO_GLOBALS.iter().find(|g| g.0 == magic).unwrap().1.unwrap();
            relocate::oef2_set(&mut e.space, f.oef2);
            let group = relocate::oef2_get(&e.space, f.oef2, 8, f.group);
            relocate::bind(&mut e.space, group, f.table);
            let records = e.space.u32(group + 0x10);
            let later: &[u32] = match v.later {
                Later::No => &[],
                Later::Ground => &[0],
                Later::Shared { .. } => &[2, 1],
                Later::Fresh { .. } => &[0, 2],
            };
            for &k in v.record.iter().chain(later) {
                assert_ne!(e.space.u32(records + 4 * k), 0, "{magic}: part record {k}");
            }
            for i in 0..v.sounds {
                assert_ne!(relocate::oef2_get(&e.space, f.oef2, 6, i), 0, "{magic}: sound {i}");
            }
        }
    }
}
