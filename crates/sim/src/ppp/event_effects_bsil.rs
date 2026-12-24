//! Event effects with drivers of their own in Besaid and on the salvage ship: 0477 (bsil0000: Tidus
//! coming to in the sea) and 0481 (cdsp0000: Sin beside the ship). Trace: re/spec/event-effects.md.
//!
//! Their run entry is the ready sequence every simple driver shares (0x384, MsEffectReady(id, 0), the motion
//! level), with no test of the frame; every part steps with the own flag up.
//!
//! 0477 (overlay 100495d8: set-up 10001f10, run 100022c0, draw 10002350): five schedules of the bit-parts kind
//! (10003700), each stepped while its event bit (1 to 5) is set; everything is placed on actor 0's body. Bit 5's
//! schedule running out, or bit 6, ends the effect. Every drawn frame the file's two sprite pools step and draw
//! (the second is never filled). The parts are in [`WAKING_PARTS`].
//!
//! 0481 (overlay 100cf0b0: set-up 10001390, free 100014f0, run 10001560, draw 10001920): no schedules; each drawn
//! frame one stage runs, the first event bit set in the order 10, 11, 8, 7, 6, 5, 9, 4, 3, 2, 1, 0 (4 only once
//! stage 3 has run 48 frames, 2 only once stage 1 has seen it; 8 and 9 show nothing), each with its own frame
//! count and its parts made on its first frame, the stage before's freed. Bit 15 ends the effect. The particle
//! group is the file's own (10005020), bound on the first drawn frame. See [`Effect::deck_draw`].

use super::battle_magic::{Job, Toolkit};
use super::bit_parts::{Spark, place_frame, radians};
use super::driver::{Effect, FieldAsk, Host, Signals};
use super::overdrives::OverdriveState;
use super::timeline::Script;
use super::{Part, relocate};
use crate::chr::elements::{Mat, mul};

/// The files of this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// 0477 (bsil0000).
    SeaWaking,
    /// 0481 (cdsp0000).
    ShipWaters,
    /// 0341 (mtgz0200, [`super::flux`]).
    Flux,
    /// 0519 (sins0600, [`super::final_aeon`]).
    FinalAeon,
}

impl EventKind {
    /// The file's own particle group (none: the OEF2's entry of kind 8, 0xb3c(oef2, 8, 0) at the set-up).
    pub fn group(self) -> Option<u32> {
        match self {
            EventKind::SeaWaking => None,
            EventKind::ShipWaters | EventKind::Flux => Some(0x1000_5020),
            EventKind::FinalAeon => Some(0x1012_9a60),
        }
    }

    /// Where the second pool lies in the work buffer.
    pub fn second_pool(self) -> u32 {
        match self {
            EventKind::SeaWaking => 0x8_0000,
            EventKind::ShipWaters | EventKind::Flux | EventKind::FinalAeon => 0x8_0400,
        }
    }
}

/// The driver's state.
#[derive(Debug, Clone, PartialEq)]
pub enum EventEffect {
    SeaWaking(Box<SeaWaking>),
    ShipWaters(Box<ShipWaters>),
    Flux(Box<super::flux::Flux>),
    FinalAeon(Box<super::final_aeon::FinalAeon>),
}

impl EventEffect {
    pub fn new(kind: EventKind, space: &super::Space) -> EventEffect {
        match kind {
            EventKind::SeaWaking => EventEffect::SeaWaking(Box::new(SeaWaking::new(space))),
            EventKind::ShipWaters => EventEffect::ShipWaters(Box::default()),
            EventKind::Flux => EventEffect::Flux(Box::default()),
            EventKind::FinalAeon => EventEffect::FinalAeon(Box::default()),
        }
    }
}

/// Where a 0477 part is placed: an element of actor 0's body (Ch_ElemGetPos, 0x3b4) read every frame or at the
/// part's start, an option point of it (Ch_OptposGet, 0x430) read at the start, or a fixed x and z at the height
/// of an option point read at the start.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Anchor {
    Element(i32),
    ElementAtStart(i32),
    Point(usize),
    FixedAtPointHeight { x: f32, z: f32, point: usize },
}

/// A 0477 part: its start function in the schedule tables, its record, its scale, where it is placed, what is
/// added to the height at the start and (in this order) every frame, and to z every frame. `until_done`: its
/// update frees the finished part and ends the entry; else the update goes on and the entry's end frees it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct WakingPart {
    start: u32,
    record: u32,
    scale: f32,
    anchor: Anchor,
    rise_at_start: f32,
    rise: &'static [f32],
    forward: f32,
    until_done: bool,
}

const WAKING_PARTS: [WakingPart; 7] = [
    // Bit 1 (100495c0): frames 0 to 31 (10001000 / 10001070 / 10001190).
    WakingPart {
        start: 0x1000_1000,
        record: 0,
        scale: f32::from_bits(0x3c4c_cccd),
        anchor: Anchor::Element(0x66),
        rise_at_start: 0.0,
        rise: &[-0.2],
        forward: 0.0,
        until_done: false,
    },
    // Bit 2 (10049590): from frame 3 (100011c0 / 10001250) and from frame 0x1f (100013a0 / 10001430).
    WakingPart {
        start: 0x1000_11c0,
        record: 6,
        scale: 0.031_25,
        anchor: Anchor::Point(6),
        rise_at_start: 0.0,
        rise: &[-0.5, 0.2],
        forward: 1.0,
        until_done: true,
    },
    WakingPart {
        start: 0x1000_13a0,
        record: 4,
        scale: f32::from_bits(0x3cc0_0000),
        anchor: Anchor::Point(6),
        rise_at_start: 0.0,
        rise: &[-0.2, -0.1],
        forward: 1.0,
        until_done: true,
    },
    // Bit 3 (10049a48): from frame 7 (100017b0 / 10001850) and from frame 0x1d8 (10001580 / 10001670; it also
    // reads option point 4, which nothing uses).
    WakingPart {
        start: 0x1000_17b0,
        record: 1,
        scale: 0.031_25,
        anchor: Anchor::Point(1),
        rise_at_start: 1.0,
        rise: &[],
        forward: 0.0,
        until_done: true,
    },
    WakingPart {
        start: 0x1000_1580,
        record: 7,
        scale: f32::from_bits(0x3d1b_a5e4),
        anchor: Anchor::FixedAtPointHeight {
            x: f32::from_bits(0xc359_4610),
            z: f32::from_bits(0x42d1_4096),
            point: 6,
        },
        rise_at_start: -0.5,
        rise: &[-0.5],
        forward: 0.0,
        until_done: true,
    },
    // Bit 4 (10049a00): from frame 0 (10001980 / 10001a20), beside the sprites (10001b50 / 10001b60).
    WakingPart {
        start: 0x1000_1980,
        record: 2,
        scale: 0.031_25,
        anchor: Anchor::Point(1),
        rise_at_start: -5.0,
        rise: &[],
        forward: 0.0,
        until_done: true,
    },
    // Bit 5 (10049a30): frames 8 to 27 (10001d50 / 10001de0 / 10001ed0).
    WakingPart {
        start: 0x1000_1d50,
        record: 3,
        scale: 0.0625,
        anchor: Anchor::ElementAtStart(0x55),
        rise_at_start: 0.0,
        rise: &[],
        forward: 0.0,
        until_done: false,
    },
];

/// The schedules by event bit 1 to 5: the entry table and how many entries it has (10001f10).
const WAKING_SCHEDULES: [(u32, usize); 5] =
    [(0x1004_95c0, 1), (0x1004_9590, 2), (0x1004_9a48, 2), (0x1004_9a00, 2), (0x1004_9a30, 1)];
/// The sprites' start in the tables (10001b50: nothing; its update 10001b60 spawns them).
const WAKING_SPRITES_START: u32 = 0x1000_1b50;
/// The first sprite pool (1005c800): its size, the gravity it adds a frame, how many sprites start a frame, their
/// life, how far from option point 6 they start (each axis), their largest size.
const WAKING_SPRITES: usize = 0xfa;
const WAKING_GRAVITY: f32 = 0.1;
const WAKING_SPRITES_A_FRAME: usize = 5;
const WAKING_SPRITE_LIFE: i32 = 0x19;
const WAKING_SPRITE_SPREAD: f32 = 7.0;
const WAKING_SPRITE_SIZE: f64 = 0.02;

/// What a 0477 schedule entry runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WakingJob {
    Part(usize),
    Sprites,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct WakingEntry {
    first: u32,
    frames: i32,
    job: Option<WakingJob>,
    live: bool,
}

/// 0477's state: its schedules' frames and entries, its parts and the places they keep, its sprites and their
/// shape (the OEF2's kind 4, entry 0), actor 0's worker.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaWaking {
    schedules: Vec<(u32, Vec<WakingEntry>)>,
    parts: [Part; WAKING_PARTS.len()],
    kept: [[f32; 3]; WAKING_PARTS.len()],
    sprites: Vec<Spark>,
    shape: u32,
    body: Option<usize>,
    looked_up: bool,
}

impl SeaWaking {
    fn new(space: &super::Space) -> SeaWaking {
        let entry = |at: u32| {
            let start = space.u32(at + 8);
            WakingEntry {
                first: space.u32(at),
                frames: space.u32(at + 4) as i32,
                job: if start == WAKING_SPRITES_START {
                    Some(WakingJob::Sprites)
                } else {
                    WAKING_PARTS.iter().position(|p| p.start == start).map(WakingJob::Part)
                },
                live: true,
            }
        };
        SeaWaking {
            schedules: WAKING_SCHEDULES
                .iter()
                .map(|&(table, n)| (0, (0..n as u32).map(|i| entry(table + i * 0x18)).collect()))
                .collect(),
            parts: [Part::default(); WAKING_PARTS.len()],
            kept: [[0.0; 3]; WAKING_PARTS.len()],
            sprites: vec![Spark::default(); WAKING_SPRITES],
            shape: 0,
            body: None,
            looked_up: false,
        }
    }
}

/// A part's place block: a place (w 1), the angles as integers (the fourth 1), one scale (the fourth 1).
pub(super) fn place_block(place: [f32; 3], angles: [i32; 3], scale: f32) -> [f32; 12] {
    let angle = |a: i32| f32::from_bits(a as u32);
    [
        place[0],
        place[1],
        place[2],
        1.0,
        angle(angles[0]),
        angle(angles[1]),
        angle(angles[2]),
        f32::from_bits(1),
        scale,
        scale,
        scale,
        1.0,
    ]
}

impl Effect {
    /// The draw entry.
    pub(super) fn event_effect_draw(&mut self, e: &mut EventEffect, h: &mut Host) -> Signals {
        match e {
            EventEffect::SeaWaking(b) => self.sea_waking_draw(b, h),
            EventEffect::ShipWaters(d) => self.deck_draw(d, h),
            EventEffect::Flux(f) => self.flux_draw(f, h),
            EventEffect::FinalAeon(o) => self.aeon_draw(o, h),
        }
    }

    fn actor_missing(&self, what: &str) {
        log::error!(
            "GAP: effect {}: actor 0 has no body for its {what} (the original reads through a null body)",
            self.magic
        );
    }

    /// Part record `record` started (0xb28 through the file's wrapper: the own flag up).
    pub(super) fn event_part(&mut self, h: &mut Host, record: u32) -> Part {
        let group = self.group;
        let mut part = Part::default();
        self.run_part(h, true, &mut part, |r, part| {
            let rec = r.m.u32(r.m.u32(group + 0x10) + 4 * record);
            *part = Part::start(r, 0x1000, rec);
        });
        #[cfg(test)]
        tests::log(format!("start {record}"));
        part
    }

    /// A part's step (0xb20(part, 0x30), the own flag up) in the matrices set.
    fn event_part_run(&mut self, h: &mut Host, part: &mut Part) -> bool {
        let done = self.run_part(h, true, part, |r, part| part.update(r, 0x30));
        #[cfg(test)]
        tests::log_step(self, part, done);
        done
    }

    pub(super) fn event_part_free(&mut self, h: &mut Host, part: &mut Part) {
        #[cfg(test)]
        tests::log("free".into());
        self.run_part(h, false, part, |r, part| part.free(r));
    }

    /// A part's step in the world under `frame` (camera = view = world · frame); whether it is done.
    pub(super) fn event_part_step(&mut self, h: &mut Host, part: &mut Part, frame: Mat) -> bool {
        self.world = h.view;
        self.frame = frame;
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        self.event_part_run(h, part)
    }

    /// A part's step with its place block in front of the camera (camera = view = frame).
    pub(super) fn event_part_before_camera(&mut self, h: &mut Host, part: &mut Part) -> bool {
        self.world = h.view;
        self.frame = place_frame(&part.place);
        self.camera = self.frame;
        self.view = self.frame;
        self.event_part_run(h, part)
    }

    /// 0477's draw (10002350).
    fn sea_waking_draw(&mut self, b: &mut SeaWaking, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !h.ticking || !self.ready {
            return s;
        }
        self.render.clear();
        if !b.looked_up {
            b.looked_up = true;
            b.body = h.bodies.actor_body(0);
            b.shape = relocate::oef2_get(&self.space, self.layout.oef2, 4, 0);
        }
        for i in 0..b.schedules.len() {
            let set = h.event_bits & (2 << i) != 0;
            let running = !set || self.waking_schedule_step(b, i, h);
            if i == 4 && !running {
                s.done = true;
                return s;
            }
        }
        if h.event_bits & 1 << 6 != 0 {
            // 100037e0: the fifth schedule's entries ended.
            if b.schedules[4].1[0].live {
                b.schedules[4].1[0].live = false;
                self.waking_part_end(b, WAKING_PARTS.len() - 1, h);
            }
            s.done = true;
            return s;
        }
        // 10003460 / 10003650 on the first pool (the second, with no gravity, stays empty).
        self.sparks_step(&mut b.sprites, Some(WAKING_GRAVITY));
        self.sparks_draw(&mut b.sprites, h);
        s
    }

    /// 10003700: the live entries whose first frame has come, started on it; an entry of −1 frames ends when its
    /// update says so, the others on their last frame; then the frame moves on. False once none is live.
    fn waking_schedule_step(&mut self, b: &mut SeaWaking, i: usize, h: &mut Host) -> bool {
        if b.schedules[i].1.iter().all(|e| !e.live) {
            return false;
        }
        let frame = b.schedules[i].0;
        for k in 0..b.schedules[i].1.len() {
            let e = b.schedules[i].1[k];
            if !e.live || frame < e.first {
                continue;
            }
            let going = match e.job {
                Some(WakingJob::Part(p)) => {
                    if frame == e.first {
                        self.waking_part_start(b, p, h);
                    }
                    self.waking_part_update(b, p, h)
                }
                Some(WakingJob::Sprites) => {
                    self.waking_sprites_spawn(b, h);
                    true
                }
                None => {
                    log::error!("GAP: effect {}: a schedule entry runs a function not ported", self.magic);
                    true
                }
            };
            let ended = if e.frames == -1 { !going } else { frame + 1 == e.first + e.frames as u32 };
            if ended {
                if let Some(WakingJob::Part(p)) = e.job {
                    self.waking_part_end(b, p, h);
                }
                b.schedules[i].1[k].live = false;
                if b.schedules[i].1.iter().all(|e| !e.live) {
                    return false;
                }
            }
        }
        if h.ticking {
            b.schedules[i].0 += 1;
        }
        true
    }

    /// An entry's end (10001190 / 10001ed0; the entries that end with their part have none: their update has freed
    /// it).
    fn waking_part_end(&mut self, b: &mut SeaWaking, p: usize, h: &mut Host) {
        if !WAKING_PARTS[p].until_done {
            let mut part = b.parts[p];
            self.event_part_free(h, &mut part);
            b.parts[p] = part;
        }
    }

    fn waking_element(&self, b: &SeaWaking, h: &Host, element: i32) -> [f32; 3] {
        match b.body.and_then(|w| h.bodies.body_element_matrix(w, element)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                self.actor_missing("element");
                [0.0; 3]
            }
        }
    }

    fn waking_point(&self, b: &SeaWaking, h: &Host, point: usize) -> [f32; 3] {
        match b.body.and_then(|w| h.bodies.body_option_point(w, point)) {
            Some(p) => [p[0], p[1], p[2]],
            None => {
                self.actor_missing("option point");
                [0.0; 3]
            }
        }
    }

    fn waking_part_start(&mut self, b: &mut SeaWaking, p: usize, h: &mut Host) {
        let def = WAKING_PARTS[p];
        let mut part = self.event_part(h, def.record);
        part.place = place_block([0.0; 3], [0; 3], def.scale);
        b.parts[p] = part;
        let mut at = match def.anchor {
            Anchor::Element(_) => return,
            Anchor::ElementAtStart(e) => self.waking_element(b, h, e),
            Anchor::Point(k) => self.waking_point(b, h, k),
            Anchor::FixedAtPointHeight { x, z, point } => [x, self.waking_point(b, h, point)[1], z],
        };
        at[1] += def.rise_at_start;
        b.kept[p] = at;
    }

    /// Whether the entry goes on (false only when its part ends it).
    fn waking_part_update(&mut self, b: &mut SeaWaking, p: usize, h: &mut Host) -> bool {
        let def = WAKING_PARTS[p];
        let mut at = match def.anchor {
            Anchor::Element(e) => self.waking_element(b, h, e),
            _ => b.kept[p],
        };
        for rise in def.rise {
            at[1] += rise;
        }
        at[2] += def.forward;
        let mut part = b.parts[p];
        part.place[0..3].copy_from_slice(&at);
        let frame = place_frame(&part.place);
        let done = self.event_part_step(h, &mut part, frame);
        let going = !(done && def.until_done);
        if !going {
            self.event_part_free(h, &mut part);
        }
        b.parts[p] = part;
        going
    }

    /// 10001b60 over the pool's taking of a free slot (100035d0): five sprites around option point 6, falling at
    /// up to 1 a frame to begin with, turned at random, up to 0.02 the size, fading over their 25 frames.
    fn waking_sprites_spawn(&mut self, b: &mut SeaWaking, h: &mut Host) {
        let base = self.waking_point(b, h, 6);
        for _ in 0..WAKING_SPRITES_A_FRAME {
            let Some(i) = b.sprites.iter().position(|s| !s.live) else { return };
            let mut unit = || (h.master_random() & 0x7fff) as f32 / 32767.0;
            let mut place = [0.0, 0.0, 0.0, 1.0];
            for (k, p) in place.iter_mut().take(3).enumerate() {
                *p = (unit() - 0.5) * 2.0 * WAKING_SPRITE_SPREAD + base[k];
            }
            let fall = unit();
            let angle = radians(unit() * 360.0);
            let size = (f64::from(unit()) * WAKING_SPRITE_SIZE) as f32;
            b.sprites[i] = Spark {
                live: true,
                place,
                velocity: [0.0, fall, 0.0, 0.0],
                life: WAKING_SPRITE_LIFE,
                left: WAKING_SPRITE_LIFE,
                flags: 2,
                shape: b.shape,
                frame: 0,
                frame_time: self.space.u16(b.shape + 0x12) as i16,
                size,
                angle,
                colour: [0x80; 3],
                alpha: 1.0,
            };
        }
    }
}

/// 0481's parts (its part records 100cfb70 ..), by what starts them.
mod deck {
    /// Stage 0's (100cfb70) and stage 1's along the first path (100cfec0).
    pub const FIRST: usize = 0;
    pub const PATH: usize = 1;
    /// Stage 2's eight along the second path, taken in turn (100d0060, 0x80 apart).
    pub const WAKE: usize = 2;
    pub const WAKE_COUNT: usize = 8;
    /// Stage 3's along the third path (100cfbf0), stage 4's (100d0530), stage 5's (100cfae0).
    pub const LAST_PATH: usize = 10;
    pub const FOURTH: usize = 11;
    pub const FIFTH: usize = 12;
    /// Stage 6's: the one that fades out (100cfd80) and the two in front of the camera (100cff50, 100cfc70).
    pub const FADING: usize = 13;
    pub const CAMERA: [usize; 2] = [14, 15];
    /// Stage 7's two (100d0460, 100cfcf0), stage 11's (100cfe40), stage 10's (100cffd0).
    pub const SEVENTH: [usize; 2] = [16, 17];
    pub const ELEVENTH: usize = 18;
    pub const TENTH: usize = 19;
    pub const COUNT: usize = 20;
}

/// A 0481 part's start (100015f0): its record, its place, its turn about Y (as an integer), its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DeckPart {
    record: u32,
    place: [f32; 3],
    turn: i32,
    scale: f32,
}

const fn deck_part(record: u32, place: [u32; 3], turn: i32, scale: u32) -> DeckPart {
    DeckPart {
        record,
        place: [f32::from_bits(place[0]), f32::from_bits(place[1]), f32::from_bits(place[2])],
        turn,
        scale: f32::from_bits(scale),
    }
}

const DECK_FIRST: DeckPart = deck_part(1, [0xc4e2_676c, 0x4233_b264, 0xc34f_8b28], 0, 0x3f66_6666);
const DECK_FOURTH: DeckPart = deck_part(6, [0xc1f3_3d7c, 0x4190_94fd, 0xc377_203a], 0, 0x3fc0_0000);
const DECK_FIFTH: DeckPart = deck_part(2, [0, 0, 0], -0x4000, 0x3f00_0000);
const DECK_FADING: DeckPart = deck_part(7, [0xc214_0000, 0xbf00_0000, 0xc28c_0000], -0x4000, 0x3d23_d70a);
const DECK_CAMERA: [DeckPart; 2] = [
    deck_part(8, [0x4000_0000, 0x4100_0000, 0x4170_0000], -0x8e00, 0x3dcc_cccd),
    deck_part(9, [0x4019_9ba2, 0xc020_3f4b, 0x41c6_420a], -0x600, 0x3dcc_cccd),
];
const DECK_SEVENTH: [DeckPart; 2] = [
    deck_part(10, [0xc15e_a2d1, 0xc08d_5287, 0xc291_7eba], -0x4c00, 0x3e23_d684),
    deck_part(11, [0xc248_0000, 0xbfc0_0000, 0xc228_0000], -0x4000, 0x3cf5_c28f),
];
const DECK_ELEVENTH: DeckPart = deck_part(12, [0xc250_ba10, 0x3fc0_0000, 0xc126_2f28], -0x3e00, 0x3cc4_9ba6);
const DECK_TENTH: DeckPart = deck_part(5, [0xc323_a588, 0x4378_9380, 0xc28c_cc4a], -0x4000, 0x3f00_0000);
/// The record of the parts that fly along a path, their scales (stage 1, stage 3) and the wake's record and scale.
const DECK_PATH_RECORD: u32 = 14;
const DECK_PATH_SCALE: [f32; 2] = [f32::from_bits(0x3f0a_3d71), f32::from_bits(0x3eb8_51ec)];
const DECK_WAKE_RECORD: u32 = 0;
const DECK_WAKE_SCALE: f32 = f32::from_bits(0x3ecc_cccd);

/// A path of four points in the file and where its spline tables go (0x434), both the file's.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DeckPath {
    points: u32,
    tables: u32,
}

const DECK_FIRST_PATH: DeckPath = DeckPath { points: 0x100c_f070, tables: 0x100c_fa70 };
const DECK_WAKE_PATH: DeckPath = DeckPath { points: 0x100c_f618, tables: 0x100d_04e0 };
const DECK_LAST_PATH: DeckPath = DeckPath { points: 0x100c_f030, tables: 0x100c_fe00 };
const DECK_PATH_POINTS: i32 = 4;

/// The display flag stage 1 puts up and stage 10 takes down (yiRenderEnable, 0x43c / 0x42c); nothing tests it.
const DECK_DISPLAY_FLAG: u32 = 0x400;
/// The motes' records (100d06a0, 0x30 bytes each) and their life.
const DECK_MOTES: usize = 0x80;
const DECK_MOTE_LIFE: u16 = 8;

/// 0481's state: its parts, which are running (+0x1e), each stage's frames and whether it has started.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipWaters {
    parts: [Part; deck::COUNT],
    running: [bool; deck::COUNT],
    frames: [i32; 12],
    started: [bool; 12],
    /// Stage 1 has run with bit 2 set (100cfa6c).
    wake_asked: bool,
    /// The wake's next part (100cf9dc).
    wake_next: usize,
    /// The motes' frames left (+0x28).
    motes: [u16; DECK_MOTES],
}

impl Default for ShipWaters {
    fn default() -> ShipWaters {
        ShipWaters {
            parts: [Part::default(); deck::COUNT],
            running: [false; deck::COUNT],
            frames: [0; 12],
            started: [false; 12],
            wake_asked: false,
            wake_next: 0,
            motes: [0; DECK_MOTES],
        }
    }
}

impl ShipWaters {
    /// The stage the event bits ask for this frame, when it shows anything.
    fn stage(&self, bits: u32) -> Option<usize> {
        let set = |b: usize| bits & 1 << b != 0;
        match [10, 11, 8, 7, 6, 5, 9].into_iter().find(|&b| set(b)) {
            Some(8 | 9) => None,
            Some(b) => Some(b),
            None if set(4) && self.frames[3] >= 0x30 => Some(4),
            None if set(3) => Some(3),
            None if set(2) && self.wake_asked => Some(2),
            None => [1, 0].into_iter().find(|&b| set(b)),
        }
    }
}

/// 100017f0: the axes of a thing flying along the way from `here` to `back` (z along it, x level).
fn path_axes(here: [f32; 3], back: [f32; 3]) -> Mat {
    use super::rcef::{cross, vu0_normalize};
    let z = vu0_normalize([back[0] - here[0], back[1] - here[1], back[2] - here[2], 0.0]);
    let x = vu0_normalize([z[2], 0.0, -z[0], 0.0]);
    let y = vu0_normalize(cross(z, x));
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, here[0], here[1], here[2], 1.0]
}

impl Effect {
    /// 0481's draw (10001920).
    fn deck_draw(&mut self, d: &mut ShipWaters, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !self.ready {
            return s;
        }
        self.render.clear();
        // The particle runtime's pause ([0230fd34]) while the engine's frames do not run.
        *h.paused = !h.ticking;
        if let Some(stage) = d.stage(h.event_bits) {
            let first = !std::mem::replace(&mut d.started[stage], true);
            let frame = d.frames[stage];
            match stage {
                0 => {
                    if first {
                        self.deck_start(d, h, deck::FIRST, &DECK_FIRST);
                    }
                    if frame >= 0xaa {
                        self.deck_step(d, h, deck::FIRST);
                    }
                }
                1 => {
                    if first {
                        self.field_asks.push(FieldAsk::DisplayFlags { on: true, flags: DECK_DISPLAY_FLAG });
                        self.deck_free(d, h, deck::FIRST);
                        self.deck_path_start(d, h, deck::PATH, DECK_FIRST_PATH, DECK_PATH_SCALE[0]);
                    }
                    let at = frame as f32 * 0.007_812_5;
                    self.deck_fly(d, h, deck::PATH, DECK_FIRST_PATH, at, at - f32::from_bits(0x3bfc_0fc1));
                }
                2 => self.deck_wake(d, h, first, frame - 0xdc),
                3 => {
                    if first {
                        self.deck_wake_free(d, h);
                        self.deck_path_start(d, h, deck::LAST_PATH, DECK_LAST_PATH, DECK_PATH_SCALE[1]);
                    }
                    let at = frame as f32 / 48.0;
                    self.deck_fly(d, h, deck::LAST_PATH, DECK_LAST_PATH, at, at - 0.02);
                }
                4 => {
                    if first {
                        self.deck_wake_free(d, h);
                        self.deck_start(d, h, deck::FOURTH, &DECK_FOURTH);
                    }
                    if frame >= 0x19 {
                        self.deck_step(d, h, deck::FOURTH);
                    }
                }
                5 => {
                    if first {
                        self.deck_free(d, h, deck::FOURTH);
                        self.deck_start(d, h, deck::FIFTH, &DECK_FIFTH);
                    }
                    self.deck_step(d, h, deck::FIFTH);
                }
                6 => {
                    if first {
                        self.deck_free(d, h, deck::FIFTH);
                        self.deck_start(d, h, deck::FADING, &DECK_FADING);
                        for k in 0..2 {
                            self.deck_start(d, h, deck::CAMERA[k], &DECK_CAMERA[k]);
                        }
                    }
                    if frame < 0x22 {
                        // (It also puts the alpha and option point 6 of actor 0 in a part it never starts,
                        // 100d05b0.)
                        let t = frame as f32 / 34.0;
                        d.parts[deck::FADING].colour[3] = ((1.0 - t * t) * 4096.0) as i32 as u16;
                        self.deck_step(d, h, deck::FADING);
                    }
                    for k in deck::CAMERA {
                        self.deck_camera_step(d, h, k);
                    }
                    self.deck_motes(d, h, 8);
                }
                7 => {
                    if first {
                        for k in [deck::FADING, deck::CAMERA[0], deck::CAMERA[1]] {
                            self.deck_free(d, h, k);
                        }
                        for k in 0..2 {
                            self.deck_start(d, h, deck::SEVENTH[k], &DECK_SEVENTH[k]);
                        }
                    }
                    for k in deck::SEVENTH {
                        self.deck_step(d, h, k);
                    }
                    self.deck_motes(d, h, 3);
                }
                11 => {
                    if first {
                        for k in deck::SEVENTH {
                            self.deck_free(d, h, k);
                        }
                        self.deck_start(d, h, deck::ELEVENTH, &DECK_ELEVENTH);
                    }
                    self.deck_step(d, h, deck::ELEVENTH);
                }
                _ => {
                    if first {
                        self.field_asks.push(FieldAsk::DisplayFlags { on: false, flags: DECK_DISPLAY_FLAG });
                        self.deck_free(d, h, deck::ELEVENTH);
                        self.deck_start(d, h, deck::TENTH, &DECK_TENTH);
                    }
                    if frame >= 0x5a {
                        self.deck_step(d, h, deck::TENTH);
                    }
                }
            }
            if h.ticking {
                d.frames[stage] += 1;
                d.wake_asked |= stage == 1 && h.event_bits & 1 << 2 != 0;
            }
        }
        s.done = h.event_bits & 1 << 15 != 0;
        s
    }

    /// 100015f0: a part made and placed, running.
    fn deck_start(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize, def: &DeckPart) {
        let mut part = self.event_part(h, def.record);
        part.place = place_block(def.place, [0, def.turn, 0], def.scale);
        d.parts[k] = part;
        d.running[k] = true;
    }

    /// 0xb24 (whether the part is running stays as it was).
    fn deck_free(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize) {
        let mut part = d.parts[k];
        self.event_part_free(h, &mut part);
        d.parts[k] = part;
    }

    fn deck_wake_free(&mut self, d: &mut ShipWaters, h: &mut Host) {
        for k in 0..deck::WAKE_COUNT {
            self.deck_free(d, h, deck::WAKE + k);
        }
    }

    fn deck_step_under(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize, frame: Mat) {
        let mut part = d.parts[k];
        let done = self.event_part_step(h, &mut part, frame);
        d.parts[k] = part;
        d.running[k] &= !done;
    }

    /// 100016c0: a running part's step at its place block.
    fn deck_step(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize) {
        if d.running[k] {
            let frame = place_frame(&d.parts[k].place);
            self.deck_step_under(d, h, k, frame);
        }
    }

    /// 10001760: a part's step, running or not, with its place block in front of the camera (camera = view =
    /// frame).
    fn deck_camera_step(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize) {
        let mut part = d.parts[k];
        let done = self.event_part_before_camera(h, &mut part);
        d.parts[k] = part;
        d.running[k] &= !done;
    }

    /// A path's tables (0x434) and the part that flies along it.
    fn deck_path_start(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize, path: DeckPath, scale: f32) {
        crate::et::ops::spline_tables(&mut self.space, path.tables, path.points, DECK_PATH_POINTS);
        let mut part = self.event_part(h, DECK_PATH_RECORD);
        part.place = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, scale, scale, scale, 0.0];
        d.parts[k] = part;
        d.running[k] = true;
    }

    /// A path's place at `at` of its length (0x438).
    fn deck_path_place(&self, path: DeckPath, at: f32) -> [f32; 3] {
        crate::et::ops::spline_point(&self.space, at, path.points, path.tables, DECK_PATH_POINTS)
    }

    /// The running part that flies along `path`, at `at`, its back toward where it was at `before`.
    fn deck_fly(&mut self, d: &mut ShipWaters, h: &mut Host, k: usize, path: DeckPath, at: f32, before: f32) {
        if d.running[k] {
            let here = self.deck_path_place(path, at);
            let back = self.deck_path_place(path, before);
            self.deck_step_under(d, h, k, path_axes(here, back));
        }
    }

    /// Stage 2: from its frame 0xdc on (`frame` 0), every fifth frame the next of the eight parts at the second
    /// path's place a fiftieth of its length a frame on; each running one stepped.
    fn deck_wake(&mut self, d: &mut ShipWaters, h: &mut Host, first: bool, frame: i32) {
        if first {
            crate::et::ops::spline_tables(
                &mut self.space,
                DECK_WAKE_PATH.tables,
                DECK_WAKE_PATH.points,
                DECK_PATH_POINTS,
            );
            self.deck_free(d, h, deck::PATH);
            d.running[deck::WAKE..][..deck::WAKE_COUNT].fill(false);
        }
        if frame < 0 {
            return;
        }
        if frame % 5 == 0 {
            let k = deck::WAKE + d.wake_next;
            if d.running[k] {
                self.deck_free(d, h, k);
            }
            let place = self.deck_path_place(DECK_WAKE_PATH, frame as f32 / 50.0);
            let def = DeckPart { record: DECK_WAKE_RECORD, place, turn: 0, scale: DECK_WAKE_SCALE };
            self.deck_start(d, h, k, &def);
            d.wake_next = (d.wake_next + 1) % deck::WAKE_COUNT;
        }
        for k in 0..deck::WAKE_COUNT {
            self.deck_step(d, h, deck::WAKE + k);
        }
    }

    /// The motes about actor 0's body: `n` more a frame (10001070: each takes five numbers from the vector
    /// unit's generator — its element, its size and its drift) and their frame (100011c0). The file draws them
    /// with the engine's plain sprite (0x3c8, 7ed0c0) alone, not the remaster's shape entries: on the PC that
    /// works out the sprite's corners and puts them nowhere, so a mote is never seen; what is left of them are
    /// the numbers they take and the records they fill.
    fn deck_motes(&mut self, d: &mut ShipWaters, h: &mut Host, n: usize) {
        if !h.ticking {
            return;
        }
        for _ in 0..n {
            let Some(mote) = d.motes.iter_mut().find(|m| **m == 0) else { break };
            *mote = DECK_MOTE_LIFE;
            #[cfg(test)]
            tests::log("mote".into());
            self.run_part(h, false, &mut Part::default(), |r, _| {
                for _ in 0..5 {
                    r.vu_draw();
                }
            });
        }
        for m in &mut d.motes {
            *m = m.saturating_sub(1);
        }
    }
}

/// 0479's part records (10085dd0, 0x130 apart), the scale they are shown at (10005288) and where (+0xd8).
const BLAST_PARTS: u32 = 0x1008_5dd0;
const BLAST_PART_SIZE: u32 = 0x130;
const BLAST_SCALE: f32 = 0.03;
const BLAST_Z: f32 = -190.0;

impl Effect {
    /// 0479's set-up (10003c60): the timeline (100066b8) and its task with the parts' (kind 0, 10003b70).
    pub(super) fn door_blast_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState) {
        od.ended = false;
        od.motions.done = true;
        od.script = Script { pc: od.layout.script, ..Script::default() };
        t.frame.tasks.add(0, Job::EventTimeline);
    }

    /// 10003ba0: the slot of register 0 takes part record 0 (10002670), at (0, 0, −190), turned π about Y.
    pub(super) fn door_blast_show(&mut self, t: &mut Toolkit, od: &OverdriveState, h: &mut Host) {
        let mut p = self.start_sdk_part(h, 0, BLAST_SCALE, 0, None);
        p.addr = BLAST_PARTS + od.script.registers[0] * BLAST_PART_SIZE;
        p.offset[2] = BLAST_Z;
        p.turn[1] = std::f32::consts::PI;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
    }

    /// 10003c00: the part of register 0's slot out of the list and freed, when it is still listed.
    pub(super) fn door_blast_hide(&mut self, t: &mut Toolkit, od: &OverdriveState, h: &mut Host) {
        let addr = BLAST_PARTS + od.script.registers[0] * BLAST_PART_SIZE;
        if let Some(i) = t.frame.order.iter().copied().find(|&i| t.frame.parts[i].addr == addr) {
            self.free_sdk_part(&mut t.frame, h, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// What the parts do, in the words of re/tools/emu/event_effects_bsil.py.
        static LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub fn log(line: String) {
        LOG.with_borrow_mut(|l| l.push(line));
    }

    /// (−0 as 0.)
    fn hexes(v: &[f32]) -> String {
        v.iter().map(|x| format!("{:08x}", (x + 0.0).to_bits())).collect::<Vec<_>>().join(" ")
    }

    pub fn log_step(e: &Effect, part: &Part, done: bool) {
        let c = part.colour;
        log(format!(
            "step {} F {} C {} V {} S {} K {:04x}{:04x} {:04x}{:04x}",
            u8::from(done),
            hexes(&e.frame),
            hexes(&e.camera),
            hexes(&e.view),
            hexes(&part.place[8..12]),
            c[1],
            c[0],
            c[3],
            c[2]
        ));
    }

    /// The emulation's body: actor 0 alone, its elements and option points by a formula of the frame.
    #[derive(Debug)]
    struct TestBody(u32);

    impl TestBody {
        fn place(&self, n: f64) -> [f32; 3] {
            let f = f64::from(self.0);
            [(n * 1.5 + f * 0.25) as f32, (n * -0.3 - f * 0.01) as f32, (f * 0.5 - n) as f32]
        }
    }

    impl crate::ppp::driver::Bodies for TestBody {
        fn actor_body(&self, actor: i32) -> Option<usize> {
            (actor == 0).then_some(0)
        }
        fn body_element_matrix(&self, _: usize, element: i32) -> Option<Mat> {
            let mut m = crate::chr::elements::IDENTITY;
            m[12..15].copy_from_slice(&self.place(f64::from(element)));
            Some(m)
        }
        fn body_position(&self, _: usize) -> Option<[f32; 3]> {
            None
        }
        fn body_root_matrix(&self, _: usize) -> Option<Mat> {
            None
        }
        fn body_option_point(&self, _: usize, key: usize) -> Option<[f32; 4]> {
            let p = self.place(key as f64 + 1000.0);
            Some([p[0], p[1], p[2], 1.0])
        }
    }

    const VIEW: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 0.8, 0.6, 0.0, 0.0, -0.6, 0.8, 0.0, 5.0, -3.0, 40.0, 1.0];

    /// The driver's draws over the emulation's script: each event bit set from its frame on, until the effect says
    /// it is done or `frames` are drawn. The lines' digest (FNV-1a), the last line the master generator as it is
    /// left; with AERUGO_EVENT_DUMP they are written to port<magic>.txt there.
    fn run(e: &mut Effect, script: &[(u32, u32)], frames: u32) -> u64 {
        let mut vu = crate::ppp::VuRand::default();
        let mut crt = crate::field::face::CrtRand(1);
        let mut streams = crate::field::rng_streams::RngStreams::default();
        streams.master = 0x1234_5678;
        let mut lines = Vec::new();
        let mut paused = false;
        for frame in 0..frames {
            let body = TestBody(frame);
            let mut h = Host {
                ticking: true,
                busy: false,
                event_bits: script.iter().filter(|s| s.0 <= frame).map(|s| 1 << s.1).sum(),
                view: VIEW,
                screen: crate::chr::elements::IDENTITY,
                paused: &mut paused,
                vu: &mut vu,
                crt: &mut crt,
                event: 0,
                map_id: 0,
                bodies: &body,
                api: None,
                et: None,
                streams: Some(&mut streams),
            };
            assert_eq!(e.run(&mut h).ready, frame == 0);
            LOG.take();
            let done = e.draw(&mut h).done;
            lines.push(format!("frame {frame}"));
            lines.extend(LOG.take());
            for c in &e.render {
                match c {
                    crate::ppp::RenderCall::SpriteRelease { index, .. } => {
                        lines.push(format!("release {index}"))
                    }
                    crate::ppp::RenderCall::Sprite(s) => lines.push(format!(
                        "sprite {} frame {} colour {:08x} M {}",
                        s.index,
                        s.frame,
                        u32::from_le_bytes(s.colour),
                        hexes(&s.matrix)
                    )),
                    _ => {}
                }
            }
            if done {
                lines.push("done".into());
                break;
            }
        }
        lines.push(format!("master {:08x}", streams.master));
        let text = lines.join("\n") + "\n";
        if let Ok(dir) = std::env::var("AERUGO_EVENT_DUMP") {
            std::fs::write(format!("{dir}/port{}.txt", e.magic), &text).unwrap();
        }
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, c| (h ^ u64::from(c)).wrapping_mul(0x100_0000_01b3))
    }

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).ok()?;
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(magic, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        Some(e)
    }

    /// 0477's five schedules (10001f10's tables) run its seven parts and its sprites at the file's frames.
    #[test]
    fn effect_477_schedules_run_its_parts_and_sprites() {
        let Some(e) = load(477) else { return };
        let Some(EventEffect::SeaWaking(b)) = &e.event_effect else { panic!("no driver state") };
        let got: Vec<Vec<_>> =
            b.schedules.iter().map(|s| s.1.iter().map(|e| (e.first, e.frames, e.job)).collect()).collect();
        let part = |p| Some(WakingJob::Part(p));
        assert_eq!(
            got,
            [
                vec![(0, 32, part(0))],
                vec![(3, -1, part(1)), (0x1f, -1, part(2))],
                vec![(7, -1, part(3)), (0x1d8, -1, part(4))],
                vec![(0, -1, part(5)), (0, 25, Some(WakingJob::Sprites))],
                vec![(8, 20, part(6))],
            ]
        );
    }

    /// 0477's draw over a script of its bits, as the file's own code does it (re/tools/emu/event_effects_bsil.py).
    #[test]
    fn effect_477_draws_as_the_file() {
        let Some(mut e) = load(477) else { return };
        assert_eq!(run(&mut e, &[(0, 1), (10, 2), (20, 3), (60, 4), (600, 5)], 640), 0x9e04_fdb7_2735_2102);
    }

    /// 0481's draw over a script of its bits, as the file's own code does it.
    #[test]
    fn effect_481_draws_as_the_file() {
        let Some(mut e) = load(481) else { return };
        let script = [
            (0, 0),
            (190, 1),
            (230, 2),
            (560, 3),
            (580, 4),
            (700, 5),
            (740, 6),
            (790, 7),
            (820, 8),
            (822, 9),
            (830, 11),
            (850, 10),
            (1000, 15),
        ];
        assert_eq!(run(&mut e, &script, 1001), 0x36a3_4299_0abf_0957);
    }

    /// 0479's file binds every program, and its timeline shows and hides the parts at its slots 0 to 3.
    #[test]
    fn effect_479_shows_its_part_four_times() {
        let Some(e) = load(479) else { return };
        let words: Vec<u32> = (0..26).map(|k| e.space.u32(0x1000_66b8 + 4 * k)).collect();
        let (show, hide) = (0x1000_3ba0, 0x1000_3c00);
        let cut = |slot, frames: u32| vec![10, slot, 7, show, frames << 16, 7, hide];
        let last = vec![10, 3, 7, show, 12];
        assert_eq!(words, [cut(0, 15), cut(1, 40), cut(2, 16), last].concat());
        assert!(e.toolkit.is_some());
    }
}
