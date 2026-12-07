//! Event effects of particle parts placed on actors' bodies, each file with its own timing: 0483 (cdsp0200, after
//! the salvage ship's battle) and 0499 (lchb0200, Luca's docks).
//!
//! Both start alike (0483's 10001040, 0499's 100012b0): a 1 MB work buffer (0xc8c), the OEF2 copied to its start
//! (0xd74 is memcpy; nothing reads the copy), 0x40c (an empty function), the actors' bodies (0x410), the OEF2's
//! textures and sounds. The particle group is the file's own (not the OEF2's): bound to the file's program table
//! (0xb1c) with the particle environment over the work buffer's first half megabyte (0xb18) at the first draw or
//! run, the second pool at work + 0x80400. Their run is the ready sequence (0x384(id), MsEffectReady(id, 0), the
//! motion level). Each frame's draw sets the held flag (1 while the engine's frames do not run: 0x3f4 0) and
//! the matrices; the frame counters move on only when not held. Every part's step runs with the own flag up
//! through the engine's part matrix (pppSetMatrix of its place block, camera = view = world · frame).
//!
//! 0483's draw (10001390), by the highest event bit set:
//! - bit 0 (counter a00, parts start at 0): at 0, from actor 0x14's place (0x418), part record 2 (scale 0.08,
//!   each frame at its element 0xe less (1, 3, 2), until done) and record 3 (scale 0.078, turned 0x4000 about Y,
//!   at the actor's place plus constant sums of the file, from frame 0x3c until done); nothing past 0x50;
//! - bit 1 (counter 75c): at 0 the first two parts freed and record 1 (scale 0.1333, turned −0x2000 about Y) at
//!   the actor's element 0x15 less (6, 0, 2), stepped from frame 10;
//! - bit 2 (counter a24): at 0 that part freed, record 0 (scale 0.1, at the middle of elements 0x34 and 0x3a,
//!   each frame) and record 4 twice (from frame 0x3a, 10001260: at elements 0xc and 8 less (−2 / 2, 4, 6),
//!   scale 0.25, not turned); the effect done at frame 0x8c.
//!
//! 0499: actors 0x14 and 0x15, five parts each (records 0, 0, 0 from frame 1 of bit 0, scale 0.16; records 1, 1
//! from frame 0x1e, scale 0.05) on the elements 6, 0x5b, 0x6d, 0x5b, 0x6d (the file's table 1000_6484); the
//! first three by the element's matrix turned half a turn about X (0x3cc), its rows scaled by the part's scale
//! and its place the element's; the other two at the element's place by their place block. The counter (bit 0,
//! in the run entry 10001400) restarts the first parts on each run while it stays 1 and the bit is off; the
//! effect is done at 100.

use super::Part;
use super::driver::{Effect, Host, Signals};
use crate::chr::elements::{Mat, mul};

/// The files of this shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    /// 0483 (cdsp0200).
    SalvageShip,
    /// 0499 (lchb0200).
    LucaDocks,
}

impl ActorKind {
    /// The file's own particle group.
    pub fn group(self) -> u32 {
        match self {
            ActorKind::SalvageShip => 0x1000_5020,
            ActorKind::LucaDocks => 0x1000_4020,
        }
    }

    fn actors(self) -> &'static [i32] {
        match self {
            ActorKind::SalvageShip => &[0x14],
            ActorKind::LucaDocks => &[0x14, 0x15],
        }
    }

    fn parts(self) -> usize {
        match self {
            ActorKind::SalvageShip => 6,
            ActorKind::LucaDocks => 10,
        }
    }
}

/// Where the second pool lies in the work buffer.
pub const SECOND_POOL: u32 = 0x8_0400;
/// The work buffer's size (0xc8c(0x100000)).
pub const WORK_SIZE: u32 = 0x10_0000;

/// The driver's state.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorParts {
    pub kind: ActorKind,
    pub parts: Vec<Part>,
    pub live: Vec<bool>,
    /// The actors' workers (0x410 at the start; looked up at the first run here).
    pub bodies: Vec<Option<usize>>,
    pub looked_up: bool,
    /// The engine's frames do not run (set by the draw).
    pub held: bool,
    /// The frame counters (0483: bits 0, 1, 2; 0499: bit 0) and what has started.
    pub counters: [u32; 3],
    pub made: [bool; 3],
    /// 0483: the actor's place at bit 0's start.
    pub origin: [f32; 3],
}

impl ActorParts {
    pub fn new(kind: ActorKind) -> ActorParts {
        let n = kind.parts();
        ActorParts {
            kind,
            parts: vec![Part::default(); n],
            live: vec![false; n],
            bodies: Vec::new(),
            looked_up: false,
            held: false,
            counters: [0; 3],
            made: [false; 3],
            origin: [0.0; 3],
        }
    }
}

/// 0499's elements by part (1000_6484).
const LUCA_ELEMENTS: [i32; 5] = [6, 0x5b, 0x6d, 0x5b, 0x6d];

impl Effect {
    fn ap_body(&self, a: &ActorParts, actor: usize) -> Option<usize> {
        a.bodies.get(actor).copied().flatten()
    }

    fn ap_element(&self, a: &ActorParts, h: &Host, actor: usize, element: i32) -> Option<Mat> {
        let m = self.ap_body(a, actor).and_then(|w| h.bodies.body_element_matrix(w, element));
        if m.is_none() {
            log::error!(
                "GAP: effect {}: actor {:#x} has no body for its element {element:#x} (the original reads through a null body)",
                self.magic,
                a.kind.actors()[actor]
            );
        }
        m
    }

    /// 0x3b4: the place of an element (w 1).
    fn ap_element_place(&self, a: &ActorParts, h: &Host, actor: usize, element: i32) -> [f32; 4] {
        self.ap_element(a, h, actor, element).map_or([0.0, 0.0, 0.0, 1.0], |m| [m[12], m[13], m[14], 1.0])
    }

    /// The part start (the own flag up) from record `record` of the group's first list, its place block.
    fn ap_start(
        &mut self,
        a: &mut ActorParts,
        h: &mut Host,
        i: usize,
        record: u32,
        angles: [u32; 3],
        scale: f32,
    ) {
        let group = a.kind.group();
        let mut part = Part::default();
        self.run_part(h, true, &mut part, |r, part| {
            let rec = r.m.u32(r.m.u32(group + 0x10) + 4 * record);
            *part = Part::start(r, 0x1000, rec);
        });
        part.place = [
            0.0,
            0.0,
            0.0,
            1.0,
            f32::from_bits(angles[0]),
            f32::from_bits(angles[1]),
            f32::from_bits(angles[2]),
            f32::from_bits(1),
            scale,
            scale,
            scale,
            1.0,
        ];
        a.parts[i] = part;
        a.live[i] = true;
    }

    fn ap_free(&mut self, a: &mut ActorParts, h: &mut Host, i: usize) {
        let mut part = a.parts[i];
        self.run_part(h, false, &mut part, |r, part| part.free(r));
        a.parts[i] = part;
    }

    /// A part's step through the matrices with `frame` (the own flag up); a finished part is no longer live.
    fn ap_step(&mut self, a: &mut ActorParts, h: &mut Host, i: usize, frame: Mat) {
        self.world = h.view;
        self.frame = frame;
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        let mut part = a.parts[i];
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        a.parts[i] = part;
        if done {
            a.live[i] = false;
        }
    }

    fn ap_step_placed(&mut self, a: &mut ActorParts, h: &mut Host, i: usize) {
        let frame = super::bit_parts::place_frame(&a.parts[i].place);
        self.ap_step(a, h, i, frame);
    }

    fn ap_look_up(&mut self, a: &mut ActorParts, h: &Host) {
        if !a.looked_up {
            a.looked_up = true;
            a.bodies = a.kind.actors().iter().map(|&actor| h.bodies.actor_body(actor)).collect();
        }
    }

    /// The run entry past the ready sequence (0499's 10001400 runs its timing there; 0483's has none).
    pub(super) fn actor_parts_run(&mut self, a: &mut ActorParts, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        self.ap_look_up(a, h);
        if a.kind != ActorKind::LucaDocks || !self.ready {
            return s;
        }
        if h.event_bits & 1 != 0 {
            if a.held {
                return s;
            }
            a.counters[0] += 1;
        }
        if a.held {
            return s;
        }
        match a.counters[0] {
            1 => {
                for actor in 0..2 {
                    for k in 0..3 {
                        self.ap_start(a, h, actor * 5 + k, 0, [0; 3], f32::from_bits(0x3e23_d70a));
                    }
                }
            }
            0x1e => {
                for actor in 0..2 {
                    for k in 3..5 {
                        self.ap_start(a, h, actor * 5 + k, 1, [0; 3], f32::from_bits(0x3d4c_cccd));
                    }
                }
            }
            100 => s.done = true,
            _ => {}
        }
        s
    }

    /// The draw entry.
    pub(super) fn actor_parts_draw(&mut self, a: &mut ActorParts, h: &mut Host) -> Signals {
        if !self.ready {
            return Signals::default();
        }
        self.render.clear();
        self.ap_look_up(a, h);
        a.held = !h.ticking;
        match a.kind {
            ActorKind::SalvageShip => self.salvage_ship_draw(a, h),
            ActorKind::LucaDocks => {
                for actor in 0..2 {
                    self.luca_actor(a, h, actor);
                }
                Signals::default()
            }
        }
    }

    /// 0499's 100010a0 for one actor's five parts.
    fn luca_actor(&mut self, a: &mut ActorParts, h: &mut Host, actor: usize) {
        for (k, &element) in LUCA_ELEMENTS.iter().enumerate() {
            let i = actor * 5 + k;
            if !a.live[i] {
                continue;
            }
            if k < 3 {
                let m = self.ap_element(a, h, actor, element).unwrap_or(crate::chr::elements::IDENTITY);
                let m = mul(&m, &turn_x(0x8000));
                let place = a.parts[i].place;
                let mut frame = m;
                for row in 0..3 {
                    for c in 0..4 {
                        frame[row * 4 + c] = m[row * 4 + c] * place[8 + row];
                    }
                }
                let p = self.ap_element_place(a, h, actor, element);
                frame[12..16].copy_from_slice(&p);
                self.ap_step(a, h, i, frame);
            } else {
                let p = self.ap_element_place(a, h, actor, element);
                a.parts[i].place[0..4].copy_from_slice(&p);
                self.ap_step_placed(a, h, i);
            }
        }
    }

    /// 0483's draw (10001390).
    fn salvage_ship_draw(&mut self, a: &mut ActorParts, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        // The parts: 0 record 2, 1 record 3, 2 record 1, 3 record 0, 4 and 5 record 4.
        let c = |e: &Effect, at: u32| e.space.f32(at);
        if h.event_bits & 4 != 0 {
            if a.counters[2] == 0 && !a.made[2] {
                self.ap_free(a, h, 2);
                self.ap_start(a, h, 3, 0, [0; 3], f32::from_bits(0x3dcc_cccd));
                self.ap_start(a, h, 4, 4, [0; 3], 0.0);
                self.ap_start(a, h, 5, 4, [0; 3], 0.0);
                a.made[2] = true;
            }
            if a.live[3] {
                let p = self.ap_element_place(a, h, 0, 0x34);
                let q = self.ap_element_place(a, h, 0, 0x3a);
                for k in 0..3 {
                    a.parts[3].place[k] = (p[k] + q[k]) * 0.5;
                }
                self.ap_step_placed(a, h, 3);
            }
            if a.counters[2] > 0x39 {
                let left = c(self, 0x1000_4334);
                let right = c(self, 0x1000_42e0);
                self.salvage_ship_tail(a, h, 4, 0xc, left);
                self.salvage_ship_tail(a, h, 5, 8, right);
            }
            if !a.held {
                a.counters[2] += 1;
            }
        } else if h.event_bits & 2 != 0 {
            let frame = a.counters[1];
            if frame == 0 && !a.made[1] {
                self.ap_free(a, h, 0);
                self.ap_free(a, h, 1);
                let p = self.ap_element_place(a, h, 0, 0x15);
                self.ap_start(a, h, 2, 1, [0, 0xffff_e000, 0], f32::from_bits(0x3e08_8889));
                a.made[1] = true;
                a.parts[2].place[0] = p[0] - c(self, 0x1000_4318);
                a.parts[2].place[1] = p[1];
                a.parts[2].place[2] = p[2] - c(self, 0x1000_42e0);
            } else if frame > 9 && a.live[2] {
                self.ap_step_placed(a, h, 2);
            }
            if !a.held {
                a.counters[1] = frame + 1;
            }
        } else if h.event_bits & 1 != 0 {
            let frame = a.counters[0];
            if frame < 0x51 {
                if frame == 0 && !a.made[0] {
                    let pos =
                        self.ap_body(a, 0).and_then(|w| h.bodies.body_position(w)).unwrap_or_else(|| {
                            log::error!(
                                "GAP: effect {}: actor 0x14 has no body for its place (0x418)",
                                self.magic
                            );
                            [0.0; 3]
                        });
                    a.origin = pos;
                    self.ap_start(a, h, 0, 2, [0; 3], f32::from_bits(0x3da3_d70b));
                    self.ap_start(a, h, 1, 3, [0, 0x4000, 0], f32::from_bits(0x3d9f_be76));
                    a.made[0] = true;
                    // The constant sums of the file (single, then double precision, as the code adds them).
                    let d = |e: &Effect, at: u32| {
                        f64::from_bits(u64::from(e.space.u32(at)) | u64::from(e.space.u32(at + 4)) << 32)
                    };
                    let x = (pos[0] - c(self, 0x1000_4328)) - c(self, 0x1000_4324);
                    let x =
                        ((f64::from(x) + d(self, 0x1000_4300)) + d(self, 0x1000_42d8)) + d(self, 0x1000_42f0);
                    let y = ((pos[1] - c(self, 0x1000_4330)) + c(self, 0x1000_42c0)) + c(self, 0x1000_4320);
                    let y = (f64::from(y) + d(self, 0x1000_42d0)) + d(self, 0x1000_42e8);
                    let z = ((((pos[2] - c(self, 0x1000_432c)) - c(self, 0x1000_4314))
                        + c(self, 0x1000_4310))
                        + c(self, 0x1000_431c))
                        - c(self, 0x1000_4308);
                    a.parts[1].place[0] = x as f32;
                    a.parts[1].place[1] = y as f32;
                    a.parts[1].place[2] = z;
                }
                if a.live[0] {
                    let p = self.ap_element_place(a, h, 0, 0xe);
                    a.parts[0].place[0] = p[0] - c(self, 0x1000_42c8);
                    a.parts[0].place[1] = p[1] - c(self, 0x1000_42f8);
                    a.parts[0].place[2] = p[2] - c(self, 0x1000_42e0);
                    a.parts[0].place[3] = p[3];
                    self.ap_step_placed(a, h, 0);
                }
                if frame > 0x3b && a.live[1] {
                    self.ap_step_placed(a, h, 1);
                }
            }
            if !a.held {
                a.counters[0] = frame + 1;
            }
        }
        if a.counters[2] == 0x8c {
            s.done = true;
        }
        s
    }

    /// 0483's 10001260: a part at an element less (`dx`, 4, 6), not turned, scale 0.25.
    fn salvage_ship_tail(&mut self, a: &mut ActorParts, h: &mut Host, i: usize, element: i32, dx: f32) {
        if !a.live[i] {
            return;
        }
        let p = self.ap_element_place(a, h, 0, element);
        let place = &mut a.parts[i].place;
        for k in 8..11 {
            place[k] = 0.25;
        }
        place[11] = 1.0;
        for k in 4..7 {
            place[k] = 0.0;
        }
        place[0] = p[0] - dx;
        place[1] = p[1] - self.space.f32(0x1000_430c);
        place[2] = p[2] - self.space.f32(0x1000_4318);
        place[3] = p[3];
        self.ap_step_placed(a, h, i);
    }
}

/// 0x3cc (72c730): a turn about X by the engine's sine table (0x10000 a turn).
fn turn_x(a: u32) -> Mat {
    let t = crate::traced_tables::sine();
    let s = t[(a >> 4 & 0xfff) as usize];
    let c = t[(a.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
    [1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0]
}
