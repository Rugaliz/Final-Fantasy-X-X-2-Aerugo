//! Event effects of the route with a program of their own: 0489 (the S.S. Liki, slik1100), 0641 (the S.S. Winno,
//! swin0000 / swin0200: the Jecht Shot) and 0244 (the Kilika Temple, klyt0100). Their particle framework is the
//! one every event effect file carries; the schedules, parts and sprite pools below are each file's.
//!
//! A schedule (0x110 bytes: the frame, the entry count, the live count, each entry's live word, the entry table)
//! steps as those of [`super::bit_parts`]: from its start frame an entry updates every step (started on that
//! frame); an entry of length −1 ends when its update returns 0; the frame moves on on ticking frames. Every
//! entry of these files has length −1.
//!
//! 0489 (overlay 10078fc0: set-up 10001e20, run 100021b0, draw 10002240; neither waits for a ticking frame): five
//! schedules, one under each of the bits 0–4, the end of them all and of the effect on bit 5; the parts' places
//! come from its actors' bodies. Schedule 1 (its two sprite pools, flung back along the path of actor 0x17's
//! element 0) steps only before its frame 0xaa.
//!
//! 0641 (overlay 1004efb0: set-up 10001c70, run 10001e80, draw 10001f20): nine marks before the camera, one for
//! each of the bits 0–8, drawn by a callback of the frame's end (100013a0, list 0x40) while bit 9 is set, over the
//! picture (the depth cleared first): a mark shows while its bit is set; when the bit goes, the mark fades over
//! eight frames and its burst plays for 24. Bit 10 drops every mark without a burst. Bit 11 steps a pool of sparks
//! at actor 0x14 (the draw entry's); bit 12 ends both schedules and the effect, bit 13 (tested first) the marks'
//! and the effect.
//!
//! 0244 (overlay 10005028: set-up 10001000, stop 10001120, draw 10001210) is on the effect toolkit ([`super::sdk`]),
//! but with two particle groups, each with its program table, its environment and its part list; it plays one part
//! of each, the second 140 frames after the first, and is done three frames after both ended.

use super::battle_magic::{Kept, Kind, Toolkit, ToolkitLayout};
use super::bit_parts::{place_frame, radians};
use super::driver::{Effect, Host, Layout, Signals, rigid_inverse};
use super::sdk::Frame;
use super::{Env, Part, Program, RenderCall, Space, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_z};
use aerugo_formats::magic::DllData;

/// The files of this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteEvent {
    /// 0489.
    LikiWaters,
    /// 0641.
    JechtShot,
    /// 0244.
    KilikaTemple,
}

/// The file's driver and data layout.
pub fn layout(magic: u32) -> Option<(RouteEvent, Layout)> {
    let (work, work_size) = (super::driver::BIT_PARTS_WORK, 0x8_0000);
    Some(match magic {
        489 => (RouteEvent::LikiWaters, Layout { oef2: 0x1000_6020, table: 0x1007_9000, work, work_size }),
        641 => (RouteEvent::JechtShot, Layout { oef2: 0x1000_5020, table: 0x1004_f080, work, work_size }),
        244 => (
            RouteEvent::KilikaTemple,
            Layout { oef2: TEMPLE_OEF2, table: 0x1000_5068, work: 0x1009_0388, work_size },
        ),
        _ => return None,
    })
}

/// What a schedule entry runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// 0489's 10001d00, its parts by their block's index: record 4, the first at element 0x25 of actor 0, the
    /// others at the file's places.
    Opening(usize),
    /// 0489's 10001c20: record 2 at element 5 of actors 0x15 and 0x16.
    OnPair(usize),
    /// 0489's 100018e0: record 3, following element 7 of actors 0x18 and 0x19.
    Following(usize),
    /// 0489's 10001a80: records 0 and 1 at the height of element 0x6e of actor 0x14.
    Overhead(usize),
    /// 0489's 10001200: the motes flung back along the path.
    Motes,
    /// 0489's 10001680: the wake, grown and faded from its start colour.
    Wake,
    /// 0641's 100019b0: the marks (record 1 nine times).
    Marks,
    /// 0641's 10001870: their bursts (record 0 nine times).
    Bursts,
    /// 0641's 10001280: the sparks at actor 0x14.
    Sparks,
}

/// 0489's schedules by the bit that steps them: each entry table and its jobs (the tables' start functions and
/// arguments).
const LIKI_SCHEDULES: [(u32, &[Job]); 5] = [
    (0x1007_95a0, &[Job::Opening(0), Job::Opening(1), Job::Opening(2), Job::Opening(3)]),
    (0x1007_8f90, &[Job::Motes, Job::Wake]),
    (0x1007_8f60, &[Job::OnPair(0), Job::OnPair(1)]),
    (0x1007_9570, &[Job::Following(0), Job::Following(1)]),
    (0x1007_9500, &[Job::Overhead(0), Job::Overhead(1)]),
];
const LIKI_END_BIT: u32 = 5;
/// The schedule of the pools, and the frame it stops stepping at.
const PATH_SCHEDULE: usize = 1;
const PATH_FRAMES: u32 = 0xaa;
/// The actors whose bodies 0489 looks up at its set-up (0x410).
const LIKI_LEAD: i32 = 0;
const LIKI_OVERHEAD: i32 = 0x14;
const LIKI_PAIR: [i32; 2] = [0x15, 0x16];
const LIKI_PATH: i32 = 0x17;
const LIKI_FOLLOWED: [i32; 2] = [0x18, 0x19];
/// 10001d00's places of its second, third and fourth parts.
const OPENING_PLACES: [[u32; 3]; 3] = [
    [0xc19b_80b3, 0xc2d4_e8c0, 0xc2ee_3b6f],
    [0xc19b_80b3, 0xc2d4_e8c0, 0xc2fc_3b6e],
    [0xc195_eccd, 0xc2d7_7fa7, 0xc2f2_bfcc],
];
/// The motes' alpha by their frames left (a table of the file read backwards from here).
const MOTE_ALPHAS: u32 = 0x1007_9570;
/// The depth of the path's history (1007a260..1007a300).
const PATH_PLACES: usize = 10;

/// 0641's schedules: the marks' (stepped by the frame's final callback) and the sparks' (bit 11).
const JECHT_SCHEDULES: [(u32, &[Job]); 2] =
    [(0x1004_ef5c, &[Job::Marks, Job::Bursts]), (0x1004_ef40, &[Job::Sparks])];
const JECHT_ACTOR: i32 = 0x14;
const MARKS: usize = 9;
/// The marks' widths (a float each) and their places before the camera (four floats each).
const MARK_WIDTHS: u32 = 0x1004_ef8c;
const MARK_PLACES: u32 = 0x1004_eff0;
/// The marks' distance from the camera, their height and the bursts' size.
const MARK_DISTANCE: f32 = 20.0;
const MARK_HEIGHT: f32 = f32::from_bits(0x3d4c_cccd);
const BURST_SIZE: f32 = f32::from_bits(0x3cc4_9ba6);
/// A burst's frames, and the frame count it starts its part at.
const BURST_FRAMES: i32 = 0x18;
/// 0641's bits past the marks'.
const SHOWN_BIT: u32 = 9;
const DROP_BIT: u32 = 10;
const SPARKS_BIT: u32 = 11;
const END_BIT: u32 = 12;
const END_MARKS_BIT: u32 = 13;

/// 0244's OEF2 file and its second group's program table, its work buffer, its part's delay; the two parts' scales (floats of the
/// file) and place.
const TEMPLE_OEF2: u32 = 0x1000_5f20;
const TEMPLE_TABLE: u32 = 0x1000_5460;
const TEMPLE_WORK: u32 = 0x1019_0388;
const TEMPLE_SCALES: [u32; 2] = [0x1000_4284, 0x1000_4288];
const TEMPLE_DELAY: i32 = 0x8c;
const TEMPLE_PLACE: [f32; 3] =
    [f32::from_bits(0xc2b4_0000), f32::from_bits(0xc31f_4ccd), f32::from_bits(0x440d_8000)];
const TEMPLE_TURN: f32 = f32::from_bits(0xbfc9_0fdb);

/// 0244's toolkit layout (only the stop's kept state is the toolkit's: the file has no targets, sounds or ramps).
const NO_TARGETS: ToolkitLayout = ToolkitLayout {
    kind: Kind::Overdrive,
    ready_arg: 0,
    scale: TEMPLE_SCALES[0],
    sounds: 0,
    own_sounds: 0,
    point_ids: 0,
    own_ids: 0,
    ground_drop: 0,
    light_low: 0,
    light_high: 0,
};

/// The sprites a pool of these files holds.
const POOL_SPRITES: usize = 100;
/// The OEF2 kind of the pools' shapes.
const SHAPE_KIND: u32 = 4;
/// The draw parameters' flags word (the block cleared, its byte +2 0x80).
const PARAM_FLAGS: u32 = 0x0080_0000;
/// A sprite's flags: its colour and alpha go from one colour to another over its life, its size from one to another.
const BLENDS_COLOUR: u32 = 4;
const BLENDS_SIZE: u32 = 8;

/// A sprite of a pool (0x94 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sprite {
    live: bool,
    place: [f32; 4],
    velocity: [f32; 4],
    life: i32,
    left: i32,
    flags: u32,
    frame: i16,
    frame_time: i16,
    size: f32,
    angle: f32,
    colour: [i32; 3],
    alpha: f32,
    /// The colours (the alpha out of 127) and the sizes the two blends go between.
    colours: [[i32; 4]; 2],
    sizes: [f32; 2],
}

/// A sprite pool: its shape and its sprites. (None of these files sets a pool's gravity, drag or matrix.)
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpritePool {
    shape: u32,
    sprites: Vec<Sprite>,
}

impl SpritePool {
    /// A pool entry's start (10001200 / 10001680, 0641's 10001280): the shape, the sprites cleared.
    fn reset(&mut self, shape: u32) {
        *self = SpritePool { shape, sprites: vec![Sprite::default(); POOL_SPRITES] };
    }

    /// A free sprite taken (100038e0 / 0641's 10003060): live, its shape's first frame, at the origin, still.
    fn take(&mut self, m: &Space) -> Option<&mut Sprite> {
        let frame_time = m.u16(self.shape + 0x12) as i16;
        let s = self.sprites.iter_mut().find(|s| !s.live)?;
        *s = Sprite {
            live: true,
            place: [0.0, 0.0, 0.0, 1.0],
            left: 0x3c,
            frame_time,
            colour: [0x80; 3],
            alpha: 1.0,
            size: 1.0,
            ..Sprite::default()
        };
        Some(s)
    }

    /// The pool's step (10003770 / 0641's 10002ee0): each live sprite's frame (10003580 / 10002cd0); a spent
    /// sprite's shape entry is given back.
    fn step(&mut self, render: &mut Vec<RenderCall>) {
        for (i, s) in self.sprites.iter_mut().enumerate().filter(|(_, s)| s.live) {
            if !s.step() {
                render.push(RenderCall::SpriteRelease { index: i as u32, shape: self.shape });
                *s = Sprite::default();
            }
        }
    }

    /// Every live sprite drawn (10003960 → 10003190, 0641's 100030e0 → 100028e0): as [`super::bit_parts`]'s sparks.
    fn draw(&mut self, m: &Space, h: &Host, render: &mut Vec<RenderCall>) {
        let shape = self.shape;
        for (i, s) in self.sprites.iter_mut().enumerate().filter(|(_, s)| s.live) {
            let mut sized = IDENTITY;
            sized[0] = s.size;
            sized[5] = s.size;
            sized[10] = s.size;
            let mut matrix = rot_z(&sized, s.angle);
            matrix[12..16].copy_from_slice(&apply4(&h.view, s.place));
            s.frame_time = s.frame_time.wrapping_sub(0x200);
            let record = |frame: i16| shape.wrapping_add((i32::from(frame) * 8 + 0x10) as u32);
            if s.frame_time == 0 {
                s.frame = s.frame.wrapping_add(1);
                if m.u16(shape + 4) as i16 <= s.frame {
                    s.frame = 0;
                }
                s.frame_time = s.frame_time.wrapping_add(m.u16(record(s.frame) + 2) as i16);
            }
            let sprites = shape.wrapping_add(m.u16(record(s.frame)) as i16 as i32 as u32);
            let blend = m.u8(sprites.wrapping_add(m.u32(sprites + 4)) + 4);
            let [r, g, b] = s.colour.map(|c| c as u8);
            render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: i as u32,
                shape,
                frame: s.frame as u16,
                param_flags: PARAM_FLAGS,
                colour: [r, g, b, (s.alpha * 127.0) as i32 as u8],
                matrix,
                work_matrix: Some(matrix),
                create: super::programs::blend_state(blend) | 1,
            })));
        }
    }
}

impl Sprite {
    /// Its frame: its life runs down (false once spent), its colour and size go on to the second ones, it moves.
    fn step(&mut self) -> bool {
        self.left -= 1;
        if self.left < 1 {
            return false;
        }
        if self.flags & BLENDS_COLOUR != 0 {
            let done = 1.0 - self.left as f32 / self.life as f32;
            let [from, to] = self.colours;
            let at = |k: usize| (to[k] - from[k]) as f32 * done + from[k] as f32;
            self.colour = [at(0) as i32, at(1) as i32, at(2) as i32];
            self.alpha = (at(3) / 127.0).clamp(0.0, 1.0);
        }
        if self.flags & BLENDS_SIZE != 0 {
            let done = 1.0 - self.left as f32 / self.life as f32;
            self.size = done * (self.sizes[1] - self.sizes[0]) + self.sizes[0];
        }
        for (p, v) in self.place.iter_mut().zip(self.velocity) {
            *p += v;
        }
        true
    }
}

/// A random unit of the master generator (its low 15 bits over 32767).
fn unit(random: u32) -> f32 {
    (random & 0x7fff) as f32 / 32767.0
}

/// A random number within ±1.
fn spread(random: u32) -> f32 {
    (unit(random) - 0.5) * 2.0
}

/// 0489's 10001000 over a taken sprite: a mote within ±1.5 of `base`, flung along `back` at 0.9 to 2.9, small, for
/// 16 frames.
fn mote(s: &mut Sprite, mut random: impl FnMut() -> u32, base: [f32; 3], back: [f32; 3]) {
    let speed = spread(random()) + f32::from_bits(0x3ff3_89ad);
    s.left = 0x10;
    for k in 0..3 {
        s.place[k] = (f64::from(spread(random())) * 1.5 + f64::from(base[k])) as f32;
        s.velocity[k] = back[k] * speed;
    }
    s.size = (f64::from(unit(random()) * 0.00625) + 0.001) as f32;
    s.colour = [0x80; 3];
    s.alpha = 1.0;
}

/// 0489's 10001430 over a taken sprite: a puff of the wake within ±1 of `base`, drifting along `back`, turned at
/// random, doubling in size as it fades over 24 frames.
fn wake_puff(s: &mut Sprite, mut random: impl FnMut() -> u32, base: [f32; 3], back: [f32; 3]) {
    let speed = spread(random()) * 0.1 + 0.1;
    (s.life, s.left, s.flags) = (0x18, 0x18, BLENDS_COLOUR | BLENDS_SIZE);
    for k in 0..3 {
        s.place[k] = spread(random()) + base[k];
        s.velocity[k] = back[k] * speed;
    }
    s.angle = radians(unit(random()) * 360.0);
    s.colours = [[0x81, 0x86, 0x8d, 8], [0x71, 0x84, 0xa7, 0]];
    let size = (unit(random()) * 0.03125 + 0.0625) * 1.4;
    s.sizes = [size, size * 2.0];
}

/// 0641's 10001000 over a taken sprite: a spark within ±1 of `base`, moving up to 1 a frame on each axis, turned at
/// random, growing to four times its size as it fades over 16 frames.
fn jecht_spark(s: &mut Sprite, mut random: impl FnMut() -> u32, base: [f32; 3]) {
    (s.life, s.left, s.flags) = (0x10, 0x10, BLENDS_COLOUR | BLENDS_SIZE);
    for k in 0..3 {
        s.place[k] = spread(random()) + base[k];
    }
    for k in 0..3 {
        s.velocity[k] = spread(random());
    }
    s.angle = radians(unit(random()) * 360.0);
    s.size = unit(random()) * 0.0625;
    let size = unit(random()) * 0.0625;
    s.colours = [[0x62, 0x74, 0xba, 0x10], [0x2b, 0x2a, 0x6b, 0]];
    s.sizes = [size, size * 4.0];
}

/// A schedule: its frame and its entries (the start frame, the job, whether it is live).
#[derive(Debug, Clone, PartialEq)]
struct Schedule {
    frame: u32,
    entries: Vec<(u32, Job, bool)>,
}

/// A mark's state: its bit now and the frame before, shown, fading, its alpha, its burst on and the frames it has
/// left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Mark {
    on: bool,
    was_on: bool,
    shown: bool,
    fading: bool,
    alpha: f32,
    burst: bool,
    burst_left: i32,
}

impl Mark {
    /// 10001550 for one mark; `bursts`: a mark whose bit went starts its burst.
    fn step(&mut self, bursts: bool) {
        if self.on && !self.shown {
            self.shown = true;
            self.alpha = 1.0;
        } else if !self.on && self.was_on {
            self.fading = true;
            if bursts {
                self.burst = true;
                self.burst_left = BURST_FRAMES;
            }
        }
        if self.fading {
            self.alpha = (self.alpha - 0.125).clamp(0.0, 1.0);
            if self.alpha == 0.0 {
                self.shown = false;
                self.fading = false;
            }
        }
        if self.burst {
            self.burst_left -= 1;
            self.burst = self.burst_left != 0;
        }
    }
}

/// 0244's second particle group, its environment and its part list (the first group's are the effect's own).
#[derive(Debug, Clone)]
struct SecondGroup {
    group: u32,
    table_at: u32,
    table: Vec<Program>,
    env: Env,
}

/// The driver's state.
#[derive(Debug, Clone)]
pub struct RouteEffect {
    pub event: RouteEvent,
    schedules: Vec<Schedule>,
    /// The parts of each job, by its index (0489: 0–3 the opening's, 4–5 the pair's, 6–7 the followers', 8–9 the
    /// overhead ones; 0641: the marks', then the bursts').
    parts: Vec<Part>,
    /// The pools: 0489's motes and wake, 0641's sparks.
    pools: [SpritePool; 2],
    set_up: bool,
    /// The bodies the set-up looked up, by their actor.
    bodies: Vec<(i32, Option<usize>)>,
    /// 0489: the last places of actor 0x17's element 0, the newest first.
    path: [[f32; 3]; PATH_PLACES],
    marks: [Mark; MARKS],
    /// 0641: its render calls from this one on are its final callback's.
    finals_from: Option<usize>,
    /// 0641: the depth clears asked for since the load (op_zbuf_clear's render data are five, taken in turn: the
    /// first use of each only makes it).
    depth_clears: u8,
    /// 0244: the second group, the two part lists, the toolkit's state for the start and the stop.
    second: Option<SecondGroup>,
    frames: [Frame<(), ()>; 2],
    toolkit: Toolkit,
    /// 0244: the frames left before the end, once both parts are over.
    ending: Option<i32>,
    /// Frames drawn without the end (the original's idle count).
    idle: u32,
}

impl RouteEffect {
    /// The set-up's schedules (the start frames read from the file's tables).
    fn schedules(space: &Space, tables: &[(u32, &[Job])]) -> Vec<Schedule> {
        let entry = |table: u32, i: usize, job: Job| (space.u32(table + i as u32 * 0x18), job, true);
        tables
            .iter()
            .map(|&(table, jobs)| Schedule {
                frame: 0,
                entries: jobs.iter().enumerate().map(|(i, &job)| entry(table, i, job)).collect(),
            })
            .collect()
    }

    /// The load's state (0244: its second group bound, its environment over its own work buffer).
    pub(super) fn new(
        event: RouteEvent,
        space: &mut Space,
        dll: &DllData,
        missing: &mut Vec<String>,
    ) -> RouteEffect {
        let (schedules, parts) = match event {
            RouteEvent::LikiWaters => (RouteEffect::schedules(space, &LIKI_SCHEDULES), 10),
            RouteEvent::JechtShot => (RouteEffect::schedules(space, &JECHT_SCHEDULES), 2 * MARKS),
            RouteEvent::KilikaTemple => (Vec::new(), 0),
        };
        let second = (event == RouteEvent::KilikaTemple).then(|| {
            let group = relocate::oef2_particle(space, TEMPLE_OEF2, 1);
            relocate::bind(space, group, TEMPLE_TABLE);
            let lists = [0x14, 0x18, 0x1c].map(|o| space.u32(group + o));
            // (The second pools the file keeps too, 10110388 and 10210388, are unused: both groups' byte +1 is 0.)
            let env = Env::new(space, group, lists, TEMPLE_WORK, 0x8_0000);
            let (table, unknown) = super::driver::program_table(dll, TEMPLE_TABLE);
            if !unknown.is_empty() {
                log::error!("GAP: the second group's particle programs not ported: {unknown:?}");
            }
            missing.extend(unknown);
            SecondGroup { group, table_at: TEMPLE_TABLE, table, env }
        });
        RouteEffect {
            event,
            schedules,
            parts: vec![Part::default(); parts],
            pools: Default::default(),
            set_up: false,
            bodies: Vec::new(),
            path: [[0.0; 3]; PATH_PLACES],
            marks: [Mark::default(); MARKS],
            finals_from: None,
            depth_clears: 0,
            second,
            frames: Default::default(),
            toolkit: Toolkit::new(NO_TARGETS),
            ending: None,
            idle: 0,
        }
    }

    /// Where its final callback's render calls start, of `calls` (none: there is no callback's).
    pub fn finals_from(&self) -> Option<usize> {
        self.finals_from
    }
}

impl Effect {
    /// The run entry: 0489's 100021b0 and 0641's 10001e80 (on ticking frames) are the ready sequence every simple
    /// driver shares; 0244's, once set up (10001290), hands the screen offsets over (none of its tasks sets them).
    pub(super) fn route_run(&mut self, r: &mut RouteEffect, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if r.event == RouteEvent::KilikaTemple {
            if r.set_up
                && let Some(api) = h.api.as_deref_mut()
            {
                api.screen_offset(0, 0);
            }
            return s;
        }
        if !r.set_up {
            r.set_up = true;
            let actors: &[i32] = match r.event {
                RouteEvent::LikiWaters => &[
                    LIKI_LEAD,
                    LIKI_PAIR[0],
                    LIKI_PAIR[1],
                    LIKI_OVERHEAD,
                    LIKI_FOLLOWED[0],
                    LIKI_FOLLOWED[1],
                    LIKI_PATH,
                ],
                _ => &[],
            };
            r.bodies = actors.iter().map(|&a| (a, h.bodies.actor_body(a))).collect();
        }
        if r.event == RouteEvent::JechtShot && !h.ticking {
            return s;
        }
        if !self.checked {
            if h.busy {
                return s;
            }
            self.checked = true;
        }
        if !self.ready_sent {
            self.ready_sent = true;
            s.ready = true;
        }
        self.ready = true;
        s
    }

    /// The draw entry and, for 0641, the final callback after it.
    pub(super) fn route_draw(&mut self, r: &mut RouteEffect, h: &mut Host) -> Signals {
        self.render.clear();
        r.finals_from = None;
        match r.event {
            RouteEvent::LikiWaters => self.liki_draw(r, h),
            RouteEvent::JechtShot => {
                let s = self.jecht_draw(r, h);
                // (The end takes the callback off before the frame's finals run.)
                if !s.done {
                    r.finals_from = Some(self.render.len());
                    self.jecht_final(r, h);
                }
                s
            }
            RouteEvent::KilikaTemple => {
                self.temple_draw(r, h);
                Signals::default()
            }
        }
    }

    /// The place of element `element` of actor `actor`'s body (0x3b4 over the body its set-up looked up).
    fn route_element(&self, r: &RouteEffect, h: &Host, actor: i32, element: i32) -> [f32; 3] {
        let body = r.bodies.iter().find(|b| b.0 == actor).and_then(|b| b.1);
        match body.and_then(|w| h.bodies.body_element_matrix(w, element)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!(
                    "GAP: effect {}: actor {actor:#x} has no body for its element {element:#x} (the original reads \
                     through a null body)",
                    self.magic
                );
                [0.0; 3]
            }
        }
    }

    /// A schedule's step (10003a10 / 100031b0).
    fn route_schedule_step(&mut self, r: &mut RouteEffect, i: usize, h: &mut Host) {
        if !r.schedules[i].entries.iter().any(|e| e.2) {
            return;
        }
        let frame = r.schedules[i].frame;
        for k in 0..r.schedules[i].entries.len() {
            let (start, job, live) = r.schedules[i].entries[k];
            if !live || frame < start {
                continue;
            }
            if frame == start {
                self.route_job_start(r, job, h);
            }
            if !self.route_job_update(r, job, h) {
                self.route_job_end(r, job, h);
                r.schedules[i].entries[k].2 = false;
                if !r.schedules[i].entries.iter().any(|e| e.2) {
                    return;
                }
            }
        }
        if h.ticking {
            r.schedules[i].frame += 1;
        }
    }

    /// A schedule's end (10003af0 / 10003290): each live entry's end, the entry off.
    fn route_schedule_end(&mut self, r: &mut RouteEffect, i: usize, h: &mut Host) {
        for k in 0..r.schedules[i].entries.len() {
            let (_, job, live) = r.schedules[i].entries[k];
            if live {
                self.route_job_end(r, job, h);
                r.schedules[i].entries[k].2 = false;
            }
        }
    }

    /// A part from the group's record `record` (the own flag up) with its place block; the part there before is not
    /// freed.
    fn route_part(&mut self, h: &mut Host, record: u32, place: [f32; 3], scale: f32) -> Part {
        let group = self.group;
        let mut part = Part::default();
        self.run_part(h, true, &mut part, |r, part| {
            let at = r.m.u32(r.m.u32(group + 0x10) + 4 * record);
            *part = Part::start(r, 0x1000, at);
        });
        let [x, y, z] = place;
        part.place = [x, y, z, 1.0, 0.0, 0.0, 0.0, f32::from_bits(1), scale, scale, scale, 1.0];
        part
    }

    fn route_job_start(&mut self, r: &mut RouteEffect, job: Job, h: &mut Host) {
        let shape = |e: &Effect, entry: u32| relocate::oef2_get(&e.space, e.layout.oef2, SHAPE_KIND, entry);
        match job {
            Job::Opening(i) => {
                // (10001d00 reads the element for every part, then places all but the first.)
                let element = self.route_element(r, h, LIKI_LEAD, 0x25);
                let place = match i {
                    0 => element,
                    _ => OPENING_PLACES[i - 1].map(f32::from_bits),
                };
                r.parts[i] = self.route_part(h, 4, place, f32::from_bits(0x3e30_a3d7));
            }
            Job::OnPair(i) => {
                let place = self.route_element(r, h, LIKI_PAIR[i], 5);
                r.parts[4 + i] = self.route_part(h, 2, place, 0.0625);
            }
            Job::Following(i) => {
                r.parts[6 + i] = self.route_part(h, 3, [0.0; 3], f32::from_bits(0x3ccc_cccd));
            }
            Job::Overhead(i) => {
                let y = self.route_element(r, h, LIKI_OVERHEAD, 0x6e)[1];
                let y = if i == 0 { y } else { y - 10.0 - 10.0 };
                let place = [f32::from_bits(0x3f6a_dfc6), y, f32::from_bits(0xc1e5_dd21)];
                r.parts[8 + i] = self.route_part(h, i as u32, place, if i == 0 { 0.1875 } else { 0.625 });
            }
            Job::Motes => r.pools[0].reset(shape(self, 0)),
            Job::Wake => r.pools[1].reset(shape(self, 1)),
            Job::Marks => {
                for i in 0..MARKS {
                    r.parts[i] = self.route_part(h, 1, [0.0; 3], 1.0);
                }
            }
            Job::Bursts => {
                for i in MARKS..2 * MARKS {
                    r.parts[i] = self.route_part(h, 0, [0.0; 3], 1.0);
                }
            }
            Job::Sparks => {
                r.bodies = vec![(JECHT_ACTOR, h.bodies.actor_body(JECHT_ACTOR))];
                r.pools[0].reset(shape(self, 0));
            }
        }
    }

    /// An entry's update; false: the entry ends.
    fn route_job_update(&mut self, r: &mut RouteEffect, job: Job, h: &mut Host) -> bool {
        match job {
            Job::Opening(i) => self.liki_part(r, i, true, h),
            Job::OnPair(i) => self.liki_part(r, 4 + i, true, h),
            Job::Following(i) => {
                // 10001980: while the particles are not paused the part goes to its element.
                if !*h.paused {
                    let place = self.route_element(r, h, LIKI_FOLLOWED[i], 7);
                    r.parts[6 + i].place[0..3].copy_from_slice(&place);
                }
                self.liki_part(r, 6 + i, false, h)
            }
            Job::Overhead(i) => self.liki_part(r, 8 + i, true, h),
            Job::Motes => {
                self.liki_motes(r, h);
                true
            }
            Job::Wake => {
                self.liki_wake(r, h);
                true
            }
            Job::Marks => {
                self.jecht_marks(r, h);
                true
            }
            Job::Bursts => {
                self.jecht_bursts(r, h);
                true
            }
            Job::Sparks => {
                let base = self.route_element(r, h, JECHT_ACTOR, 0);
                for _ in 0..2 {
                    if let Some(s) = r.pools[0].take(&self.space) {
                        jecht_spark(s, || h.master_random(), base);
                    }
                }
                r.pools[0].step(&mut self.render);
                r.pools[0].draw(&self.space, h, &mut self.render);
                true
            }
        }
    }

    /// An entry's end: its parts freed (10001a50, 0641's 10001970); the pools have none.
    fn route_job_end(&mut self, r: &mut RouteEffect, job: Job, h: &mut Host) {
        let parts = match job {
            Job::Opening(i) => i..i + 1,
            Job::OnPair(i) => 4 + i..5 + i,
            Job::Following(i) => 6 + i..7 + i,
            Job::Overhead(i) => 8 + i..9 + i,
            Job::Marks => 0..MARKS,
            Job::Bursts => MARKS..2 * MARKS,
            Job::Motes | Job::Wake | Job::Sparks => 0..0,
        };
        for part in &mut r.parts[parts] {
            self.run_part(h, false, part, |run, part| part.free(run));
        }
    }

    /// 0489's draw (10002240).
    fn liki_draw(&mut self, r: &mut RouteEffect, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !self.ready {
            return s;
        }
        for i in 0..LIKI_SCHEDULES.len() {
            if h.event_bits & (1 << i) == 0 {
                continue;
            }
            if i == PATH_SCHEDULE {
                let frame = r.schedules[i].frame;
                if frame == 0 {
                    r.path = [self.route_element(r, h, LIKI_PATH, 0); PATH_PLACES];
                }
                if frame >= PATH_FRAMES {
                    continue;
                }
                r.path.rotate_right(1);
                r.path[0] = self.route_element(r, h, LIKI_PATH, 0);
            }
            self.route_schedule_step(r, i, h);
        }
        if h.event_bits & (1 << LIKI_END_BIT) == 0 {
            r.idle = r.idle.wrapping_add(1);
            return s;
        }
        for i in 0..LIKI_SCHEDULES.len() {
            self.route_schedule_end(r, i, h);
        }
        s.done = true;
        s
    }

    /// 0489's part `i` stepped (10001b80: the draw matrix through the screen matrix; 10001980, not `through`: the
    /// camera's); false once it is done.
    fn liki_part(&mut self, r: &mut RouteEffect, i: usize, through: bool, h: &mut Host) -> bool {
        let mut part = r.parts[i];
        self.world = h.view;
        self.frame = place_frame(&part.place);
        self.camera = mul(&self.world, &self.frame);
        self.view = if through { mul(&h.screen, &self.camera) } else { self.camera };
        let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        r.parts[i] = part;
        !done
    }

    /// The direction actor 0x17's element moved in this frame, made unit (the length through the double square
    /// root; a zero move stays).
    fn liki_heading(r: &RouteEffect) -> [f32; 3] {
        let [x, y, z]: [f32; 3] = std::array::from_fn(|k| r.path[0][k] - r.path[1][k]);
        let length = f64::from(y * y + x * x + z * z).sqrt() as f32;
        if length == 0.0 {
            return [x, y, z];
        }
        let inverse = 1.0 / length;
        [x * inverse, y * inverse, z * inverse]
    }

    /// 0489's motes (10001260): five a frame at actor 0x17's element 0, flung back; every live mote's alpha from the
    /// file's table by its frames left; the pool's step and draw.
    fn liki_motes(&mut self, r: &mut RouteEffect, h: &mut Host) {
        let base = self.route_element(r, h, LIKI_PATH, 0);
        let back = Effect::liki_heading(r).map(|v| v * -1.0);
        for _ in 0..5 {
            if let Some(s) = r.pools[0].take(&self.space) {
                mote(s, || h.master_random(), base, back);
            }
        }
        for s in r.pools[0].sprites.iter_mut().filter(|s| s.live) {
            s.alpha = self.space.f32(MOTE_ALPHAS.wrapping_sub(4 * s.left as u32));
        }
        r.pools[0].step(&mut self.render);
        r.pools[0].draw(&self.space, h, &mut self.render);
    }

    /// 0489's wake (100016e0): a puff a frame at actor 0x17's element 0, 18 ahead of it until bit 2 is set, then
    /// three a frame at it; the pool's step and draw.
    fn liki_wake(&mut self, r: &mut RouteEffect, h: &mut Host) {
        let mut base = self.route_element(r, h, LIKI_PATH, 0);
        let heading = Effect::liki_heading(r);
        let back = heading.map(|v| v * -1.0);
        let met = h.event_bits & 4 != 0;
        if !met {
            for k in 0..3 {
                base[k] += heading[k] * 18.0;
            }
        }
        for _ in 0..if met { 3 } else { 1 } {
            if let Some(s) = r.pools[1].take(&self.space) {
                wake_puff(s, || h.master_random(), base, back);
            }
        }
        r.pools[1].step(&mut self.render);
        r.pools[1].draw(&self.space, h, &mut self.render);
    }

    /// 0641's draw entry (10001f20).
    fn jecht_draw(&mut self, r: &mut RouteEffect, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !self.ready {
            return s;
        }
        let bit = |n: u32| h.event_bits & (1 << n) != 0;
        let (end_marks, sparks, end) = (bit(END_MARKS_BIT), bit(SPARKS_BIT), bit(END_BIT));
        if end_marks {
            self.route_schedule_end(r, 0, h);
            s.done = true;
            return s;
        }
        if sparks {
            self.route_schedule_step(r, 1, h);
        }
        if end {
            self.route_schedule_end(r, 0, h);
            self.route_schedule_end(r, 1, h);
            s.done = true;
            return s;
        }
        r.idle = r.idle.wrapping_add(1);
        s
    }

    /// 0641's final callback (100013a0): while the marks are shown, the effects' depth cleared, each mark's bit
    /// taken (none with the drop bit) and its state stepped, the marks' schedule.
    fn jecht_final(&mut self, r: &mut RouteEffect, h: &mut Host) {
        if h.event_bits & (1 << SHOWN_BIT) == 0 {
            return;
        }
        if r.depth_clears < 5 {
            r.depth_clears += 1;
        } else {
            self.render.push(RenderCall::DepthClear(1.0));
        }
        let dropped = h.event_bits & (1 << DROP_BIT) != 0;
        for (i, mark) in r.marks.iter_mut().enumerate() {
            mark.was_on = mark.on;
            mark.on = !dropped && h.event_bits & (1 << i) != 0;
            mark.step(!dropped);
        }
        self.route_schedule_step(r, 0, h);
    }

    /// The frame of a mark or a burst: the camera's turn undone, at the mark's place before the camera, scaled.
    fn mark_frame(&self, view: &Mat, mark: usize, scale: [f32; 3]) -> Mat {
        let mut m = rigid_inverse(view);
        let at = MARK_PLACES + 0x10 * mark as u32;
        let offset = [self.space.f32(at), self.space.f32(at + 4), MARK_DISTANCE, self.space.f32(at + 0xc)];
        let moved = apply4(&m, offset);
        for k in 0..4 {
            m[12 + k] += moved[k];
        }
        let mut sized = IDENTITY;
        sized[0] = scale[0];
        sized[5] = scale[1];
        sized[10] = scale[2];
        mul(&m, &sized)
    }

    /// A mark's or a burst's part placed and stepped (what the step says is not read: a part over goes on as it is).
    fn jecht_part(&mut self, part: &mut Part, mark: usize, scale: [f32; 3], h: &mut Host) {
        part.place[8..12].copy_from_slice(&[scale[0], scale[1], scale[2], 1.0]);
        self.world = h.view;
        self.frame = self.mark_frame(&h.view, mark, scale);
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        self.run_part(h, true, part, |r, part| part.update(r, 0x30));
    }

    /// 0641's marks (10001a60): each shown mark at its width, its alpha its part's.
    fn jecht_marks(&mut self, r: &mut RouteEffect, h: &mut Host) {
        for i in 0..MARKS {
            if !r.marks[i].shown {
                continue;
            }
            let width = self.space.f32(MARK_WIDTHS + 4 * i as u32);
            let mut part = r.parts[i];
            part.colour[3] = (r.marks[i].alpha * 4096.0) as i32 as u16;
            self.jecht_part(&mut part, i, [width, MARK_HEIGHT, MARK_HEIGHT], h);
            r.parts[i] = part;
        }
    }

    /// 0641's bursts (10001920): each playing burst's part, started again on its first frame (10001640).
    fn jecht_bursts(&mut self, r: &mut RouteEffect, h: &mut Host) {
        for i in 0..MARKS {
            if !r.marks[i].burst {
                continue;
            }
            if r.marks[i].burst_left == BURST_FRAMES - 1 {
                r.parts[MARKS + i] = self.route_part(h, 0, [0.0; 3], 1.0);
            }
            let mut part = r.parts[MARKS + i];
            self.jecht_part(&mut part, i, [BURST_SIZE; 3], h);
            r.parts[MARKS + i] = part;
        }
    }

    /// 0244's start (10001000): the display state it puts back at its stop, the file's sounds.
    pub(super) fn route_start(&mut self, r: &mut RouteEffect, h: &mut Host, id: u32) {
        if r.event != RouteEvent::KilikaTemple {
            return;
        }
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("effect {}: started without the engine's calls", self.magic);
            return;
        };
        r.toolkit.id = id;
        r.toolkit.kept = Kept {
            colour_mul: api.colour_mul(),
            colour_add: api.colour_add(),
            back: api.back_colour(),
            fog_limit: api.fog_limit(),
        };
        api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, self.layout.oef2, 0, 1000), 1);
    }

    /// 0244's stop (10001120); the others' only gives the work buffer back.
    pub(super) fn route_stop(&mut self, r: &mut RouteEffect, h: &mut Host) {
        if r.event == RouteEvent::KilikaTemple {
            self.toolkit_stop(&mut r.toolkit, h);
        }
    }

    /// 0244's draw entry: before its set-up the ready sequence (10001210); after it (100012e0) its one task.
    fn temple_draw(&mut self, r: &mut RouteEffect, h: &mut Host) {
        if !r.set_up {
            let Some(api) = h.api.as_deref_mut() else { return };
            if api.busy() {
                return;
            }
            if !r.toolkit.ready_sent {
                api.effect_ready(r.toolkit.id, 0);
                r.toolkit.ready_sent = true;
            }
            if api.motion_level(r.toolkit.id) >= 1 {
                self.temple_set_up(r, h);
                r.set_up = true;
            }
            return;
        }
        // 10001310: the frames after the parts, then the effect is done.
        if let Some(left) = r.ending.as_mut() {
            if *left < 1 {
                if let Some(api) = h.api.as_deref_mut() {
                    api.effect_done(r.toolkit.id);
                }
            } else {
                *left -= 1;
            }
            return;
        }
        // 10001560: both part lists' frames.
        let first = self.update_sdk_parts(&mut r.frames[0], h, |_, _, _, _, ()| {});
        self.swap_group(r);
        let second = self.update_sdk_parts(&mut r.frames[1], h, |_, _, _, _, ()| {});
        self.swap_group(r);
        if first && second {
            r.ending = Some(3);
        }
    }

    /// 0244's set-up (10001340): a part of each group at the one place, the second turned a quarter back about Y and
    /// held 140 frames.
    fn temple_set_up(&mut self, r: &mut RouteEffect, h: &mut Host) {
        for i in 0..2 {
            let scale = self.space.f32(TEMPLE_SCALES[i]);
            if i == 1 {
                self.swap_group(r);
            }
            let mut part = self.start_sdk_part(h, 0, scale, 0, None);
            if i == 1 {
                self.swap_group(r);
                part.delay = TEMPLE_DELAY;
                part.turn[1] = TEMPLE_TURN;
            }
            part.offset[..3].copy_from_slice(&TEMPLE_PLACE);
            r.frames[i].parts.push(part);
            r.frames[i].list_part(0);
        }
    }

    /// The particle runtime turned to 0244's other group (its table, its environment).
    fn swap_group(&mut self, r: &mut RouteEffect) {
        let Some(other) = r.second.as_mut() else { return };
        std::mem::swap(&mut self.group, &mut other.group);
        std::mem::swap(&mut self.layout.table, &mut other.table_at);
        std::mem::swap(&mut self.table, &mut other.table);
        std::mem::swap(&mut self.env, &mut other.env);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).ok()?;
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(magic, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        Some(e)
    }

    /// The emulated runs' master generator (re/tools/emu/route_effects.py).
    fn sequence() -> impl FnMut() -> u32 {
        let mut n = 0u32;
        move || {
            n += 1;
            ((n - 1) * 7919 + 123) & 0x7fff
        }
    }

    const BASE: [f32; 3] = [12.5, -3.25, 101.0];
    const BACK: [f32; 3] = [0.6, -0.48, 0.64];

    fn bits(v: &[f32]) -> Vec<u32> {
        v.iter().map(|f| f.to_bits()).collect()
    }

    /// Against the files' own code: 0489's 10001000 / 10001430 and 0641's 10001000, then five steps (10003580 /
    /// 10002cd0).
    #[test]
    fn sprites_start_and_step_as_the_files_do() {
        let mut s = Sprite { live: true, ..Sprite::default() };
        mote(&mut s, sequence(), BASE, BACK);
        assert_eq!(bits(&s.place[..3]), [0x413b_c7d8, 0xc052_79c5, 0x42cb_5f69]);
        assert_eq!(bits(&s.velocity[..3]), [0x3f0b_cc6c, 0xbedf_ad79, 0x3f15_1e50]);
        assert_eq!((s.size.to_bits(), s.left, s.flags), (0x3be7_8490, 0x10, 0));
        (0..5).for_each(|_| assert!(s.step()));
        assert_eq!(bits(&s.place[..3]), [0x4167_77bb, 0xc0af_231a, 0x42d1_329a]);

        let mut s = Sprite { live: true, size: 1.0, ..Sprite::default() };
        wake_puff(&mut s, sequence(), BASE, BACK);
        assert_eq!(bits(&s.place[..3]), [0x413f_da90, 0xc051_a683, 0x42ca_ea46]);
        assert_eq!(bits(&s.velocity[..3]), [0x39ec_2b01, 0xb9bc_ef33, 0x39fb_e999]);
        assert_eq!(bits(&[s.angle, s.sizes[0], s.sizes[1]]), [0xbe3e_12a0, 0x3dc6_3459, 0x3e46_3459]);
        (0..5).for_each(|_| assert!(s.step()));
        assert_eq!(bits(&s.place[..3]), [0x413f_e3c8, 0xc051_c406, 0x42ca_eb81]);
        assert_eq!((s.colour, bits(&[s.size, s.alpha])), ([125, 133, 146], vec![0x3def_7f40, 0x3d4c_4331]));

        let mut s = Sprite { live: true, ..Sprite::default() };
        jecht_spark(&mut s, sequence(), BASE);
        assert_eq!(bits(&s.place[..3]), [0x4138_1ec0, 0xc070_95c1, 0x42c9_f2cc]);
        assert_eq!(bits(&s.velocity[..3]), [0x3eea_45d4, 0x3f70_dfe2, 0xbf13_6727]);
        assert_eq!(bits(&[s.size, s.angle]), [0x3d32_0964, 0x4036_79c5]);
        (0..5).for_each(|_| assert!(s.step()));
        assert_eq!(bits(&s.place[..3]), [0x415c_b9ab, 0x3f72_0868, 0x42c4_30c6]);
        assert_eq!((s.colour, bits(&[s.size, s.alpha])), ([80, 92, 161], vec![0x3de8_68a1, 0x3db1_62c6]));
    }

    /// 0641's 10001550 over the same bits: on at frames 2–5, 9–12 and 30, everything dropped at 31.
    #[test]
    fn a_mark_fades_and_bursts_as_the_file_does() {
        let mut m = Mark::default();
        let rows: Vec<(u32, u32, u32, i32)> = (0..40)
            .map(|f| {
                let dropped = f == 31;
                m.was_on = m.on;
                m.on = !dropped && (matches!(f, 2..=5 | 9..=12) || f == 30);
                m.step(!dropped);
                (u32::from(m.shown), (m.alpha * 8.0) as u32, u32::from(m.burst), m.burst_left)
            })
            .collect();
        let mut expected = vec![(0, 0, 0, 0); 2];
        expected.extend([(1, 8, 0, 0); 4]);
        expected.extend((0..7).map(|k| (1, 7 - k, 1, 23 - k as i32)));
        expected.extend((0..17).map(|k| (0, 0, 1, 23 - k)));
        expected.push((1, 8, 1, 6));
        expected.extend((0..5).map(|k| (1, 7 - k, 1, 5 - k as i32)));
        expected.extend([(1, 2, 0, 0), (1, 1, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0)]);
        assert_eq!(rows, expected);
    }

    /// 0641's 100016d0: a burst's frame before a turned camera.
    #[test]
    fn a_burst_stands_before_the_camera_as_the_file_places_it() {
        let Some(e) = effect(641) else { return };
        let view = [0.8, 0.36, 0.48, 0.0, 0.0, 0.8, -0.6, 0.0, -0.6, 0.48, 0.64, 0.0, 5.0, -3.0, 40.0, 1.0];
        let turn = [
            0x3c9d_4952u32,
            0,
            0xbc6b_edfb,
            0,
            0x3c0d_8eca,
            0x3c9d_4952,
            0x3c3c_be62,
            0,
            0x3c3c_be62,
            0xbc6b_edfb,
            0x3c7b_a882,
            0,
        ];
        let places = [
            (0, [0xc1a2_f1aau32, 0x4135_c290, 0xc0aa_5e34]),
            (4, [0xc144_6a7e, 0x4171_eb86, 0xc0fb_c6a8]),
            (8, [0xc09f_1758, 0x4194_6a80, 0xc122_0f91]),
        ];
        for (mark, place) in places {
            let m = e.mark_frame(&view, mark, [BURST_SIZE; 3]);
            for (got, want) in m[..12].iter().zip(turn) {
                assert!((got - f32::from_bits(want)).abs() < 1e-8, "mark {mark}: {got}");
            }
            for (got, want) in m[12..15].iter().zip(place) {
                assert!((got - f32::from_bits(want)).abs() < 4e-6, "mark {mark}: {got}");
            }
        }
    }

    /// The schedules' tables start at the traced frames, and every entry runs until its update says done.
    #[test]
    fn the_schedules_are_the_files() {
        let starts = |e: &Effect| -> Vec<Vec<u32>> {
            let r = e.route.as_ref().unwrap();
            r.schedules.iter().map(|s| s.entries.iter().map(|e| e.0).collect()).collect()
        };
        if let Some(e) = effect(489) {
            assert_eq!(
                starts(&e),
                [vec![0x3f, 0x69, 0x75, 0x98], vec![2, 2], vec![0x23, 0x2e], vec![0, 0], vec![0, 0xf]]
            );
            for (table, jobs) in LIKI_SCHEDULES {
                (0..jobs.len() as u32).for_each(|i| assert_eq!(e.space.u32(table + i * 0x18 + 4), u32::MAX));
            }
        }
        if let Some(e) = effect(641) {
            assert_eq!(starts(&e), [vec![0, 0], vec![0]]);
        }
    }

    /// 0244's two groups are bound each to its own table, and its parts scaled by the file's floats.
    #[test]
    fn the_temples_second_group_has_its_own_table() {
        let Some(e) = effect(244) else { return };
        let r = e.route.as_ref().unwrap();
        let second = r.second.as_ref().unwrap();
        assert_ne!(second.group, e.group);
        assert!(!second.table.is_empty() && !e.table.is_empty());
        assert_eq!(TEMPLE_SCALES.map(|a| e.space.f32(a)), [0.01, 0.09]);
    }
}
