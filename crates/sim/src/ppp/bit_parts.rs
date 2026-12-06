//! Effect 505 (the blitzball events, bltz…): two particle parts and a pool of sparks, switched by the event
//! bits the scripts set. Its driver is the only one of its shape.
//!
//! - Set-up (the overlay's first entry): the file's OEF2 and its particle group bound to its program table, the
//!   particle instance over the first half megabyte of a 16 MB work buffer (the second pool after it), two
//!   schedules, the body of actor 0x14 (looked up once) and the spark shape (the OEF2's kind 4, entry 0).
//! - Run (after the scripts): the ready sequence every simple driver shares (once the effect system is free,
//!   the ready call; ready when it is answered).
//! - Draw (the draw phase), on ticking frames once ready: while event bit 0 is set, schedule A steps (the first
//!   part); while bit 1 is set, schedule B steps (the second part, then the sparks). Bit 2 ends both schedules
//!   (each part freed), switches to the file's second OEF2 (its textures: the renderer's) and reports the effect
//!   done.
//!
//! A schedule (10002e40) keeps a frame count and its entries (start frame, length, start / update / end
//! functions): an entry starts on its start frame and updates every step; an entry of length −1 ends when its
//! update returns 0, which none of this file's does, so they run until bit 2.
//!
//! The parts (10001180 / 10001380 start, 10001210 / 10001410 update): placed at a fixed point under the
//! stadium's middle and scaled small, through the engine's part matrix (pppSetMatrix): world = the camera view,
//! frame = the part's matrix, camera = view = world · frame; then the part's step with the effect's own flag.
//! A finished part is not started again (the update ignores what the step returns).
//!
//! The sparks (10001580 start, 10001600 update): each frame six sparks start near element 0 of actor 0x14's
//! body (each axis within ±1.7, a random turn, a random size under 0.00625) and live 20 frames, fading out,
//! falling under gravity (0.1 a frame); every live spark is drawn as the spark shape's frames (one 0x200 step
//! of the frame's time each draw; the frames loop) through the engine's shape entries. Trace:
//! re/spec/blitzball.md.

use super::driver::{Effect, Host, Signals};
use super::{Part, RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, mul, rot_z};

/// The sparks the pool holds (10002af0).
const SPARKS: usize = 100;
/// The OEF2 table kind and entry of the spark shape (0xb3c(file, 4, 0)).
const SPARK_SHAPE_KIND: u32 = 4;
/// The actor whose body the sparks start at (0x410(0x14) at the set-up).
const SPARK_ACTOR: i32 = 0x14;
/// A spark's life and its fade (flag 2: alpha = life left / life).
const SPARK_LIFE: i32 = 0x14;
const SPARK_FADES: u32 = 2;
/// How far from the element a spark starts (each axis), its largest size factors, the gravity.
const SPARK_SPREAD: f32 = 1.7;
const SPARK_SIZE: [f32; 2] = [0.0625, 0.1];
const GRAVITY: f32 = 0.1;
/// The draw parameters' flags word (the parameter block cleared, its byte +2 0x80).
const PARAM_FLAGS: u32 = 0x0080_0000;
/// The first and the second particle part: which record of the group's first list, where it is placed and its
/// scale.
const PARTS: [PartPlace; 2] = [
    PartPlace { record: 0, at: [0.0, -503.5, 0.0], scale: [0.01875, 0.01875, 0.01875] },
    PartPlace { record: 1, at: [0.0, -505.0, 0.0], scale: [0.03125, 0.0375, 0.03125] },
];

/// Where the driver puts a part.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PartPlace {
    record: u32,
    at: [f32; 3],
    scale: [f32; 3],
}

/// What a schedule entry runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    Part(usize),
    Sparks,
}

/// A schedule: its frame count and its entries (start frame 0, length −1), each on until it ends.
#[derive(Debug, Clone, PartialEq)]
struct Schedule {
    frame: u32,
    jobs: Vec<(Job, bool)>,
}

impl Schedule {
    fn new(jobs: &[Job]) -> Schedule {
        Schedule { frame: 0, jobs: jobs.iter().map(|&j| (j, true)).collect() }
    }

    fn live(&self) -> usize {
        self.jobs.iter().filter(|j| j.1).count()
    }
}

/// One spark (0x94 bytes in the original's pool).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spark {
    pub live: bool,
    /// Its place (w 1) and its move per frame (w 0).
    pub place: [f32; 4],
    pub velocity: [f32; 4],
    /// Its life and the frames left.
    pub life: i32,
    pub left: i32,
    pub flags: u32,
    /// Its shape, the frame (its record and its sprites follow it) and the frame's time left (0x200 steps).
    pub shape: u32,
    pub frame: i16,
    pub frame_time: i16,
    /// Its size and turn about Z.
    pub size: f32,
    pub angle: f32,
    /// Its colour (bytes) and alpha (0–1).
    pub colour: [u8; 3],
    pub alpha: f32,
}

/// The driver's state.
#[derive(Debug, Clone, PartialEq)]
pub struct BitParts {
    schedules: [Schedule; 2],
    parts: [Part; 2],
    pub sparks: Vec<Spark>,
    /// The worker whose body the sparks start at (looked up once, at the first run), and the spark shape.
    pub set_up: bool,
    pub body: Option<usize>,
    pub shape: u32,
    /// Frames drawn without a bit (the original's idle count).
    pub idle: u32,
}

impl BitParts {
    pub fn new() -> BitParts {
        BitParts {
            schedules: [Schedule::new(&[Job::Part(0)]), Schedule::new(&[Job::Part(1), Job::Sparks])],
            parts: [Part::default(); 2],
            sparks: vec![Spark::default(); SPARKS],
            set_up: false,
            body: None,
            shape: 0,
            idle: 0,
        }
    }
}

impl Default for BitParts {
    fn default() -> Self {
        BitParts::new()
    }
}

/// 889b80: degrees to radians (the x87's double factor), then 88bc20: into [−π, π] (2π steps, as doubles).
fn radians(deg: f32) -> f32 {
    let mut a = (f64::from(deg) * 0.017_453_292_384_743_69) as f32;
    let pi = f64::from(std::f32::consts::PI);
    let tau = f64::from(std::f32::consts::TAU);
    while f64::from(a) < -pi {
        a = (f64::from(a) + tau) as f32;
    }
    while f64::from(a) > pi {
        a = (f64::from(a) - tau) as f32;
    }
    a
}

impl Effect {
    /// The set-up's own part, at the first run (the rest is [`Effect::load`]'s): the body the sparks start at
    /// and the spark shape.
    pub(super) fn bit_parts_set_up(&mut self, b: &mut BitParts, h: &Host) {
        if b.set_up {
            return;
        }
        b.set_up = true;
        b.body = h.bodies.actor_body(SPARK_ACTOR);
        b.shape = relocate::oef2_get(&self.space, self.layout.oef2, SPARK_SHAPE_KIND, 0);
    }

    /// The draw entry (10001a20).
    pub(super) fn bit_parts_draw(&mut self, b: &mut BitParts, h: &mut Host) -> Signals {
        let mut s = Signals::default();
        if !h.ticking || !self.ready {
            return s;
        }
        self.render.clear();
        for (i, bit) in [1, 2].into_iter().enumerate() {
            if h.event_bits & bit != 0 {
                self.schedule_step(b, i, h);
            }
        }
        if h.event_bits & 4 == 0 {
            b.idle = b.idle.wrapping_add(1);
            return s;
        }
        for i in 0..2 {
            self.schedule_end(b, i, h);
        }
        log::trace!(
            "effect {}: the second OEF2's textures (0xb38 / 0x378 / 0x5e8) are the renderer's",
            self.magic
        );
        s.done = true;
        s
    }

    /// 10002e40: the live entries' starts (on their start frame) and updates; the frame count moves on.
    fn schedule_step(&mut self, b: &mut BitParts, i: usize, h: &mut Host) {
        if b.schedules[i].live() == 0 {
            return;
        }
        let frame = b.schedules[i].frame;
        for k in 0..b.schedules[i].jobs.len() {
            let (job, live) = b.schedules[i].jobs[k];
            if !live {
                continue;
            }
            if frame == 0 {
                self.job_start(b, job, h);
            }
            self.job_update(b, job, h);
        }
        if h.ticking {
            b.schedules[i].frame += 1;
        }
    }

    /// 10002f20: each live entry's end, the entry off.
    fn schedule_end(&mut self, b: &mut BitParts, i: usize, h: &mut Host) {
        for k in 0..b.schedules[i].jobs.len() {
            let (job, live) = b.schedules[i].jobs[k];
            if live {
                if let Job::Part(p) = job {
                    // 10001350 / 10001550: the part freed.
                    let mut part = b.parts[p];
                    self.run_part(h, false, &mut part, |r, part| part.free(r));
                    b.parts[p] = part;
                }
                b.schedules[i].jobs[k].1 = false;
            }
        }
    }

    fn job_start(&mut self, b: &mut BitParts, job: Job, h: &mut Host) {
        match job {
            Job::Part(p) => {
                // 10001180 / 10001380: the part from its record (the own flag up), its place and scale.
                let group = self.group;
                let place = PARTS[p];
                let mut part = Part::default();
                self.run_part(h, true, &mut part, |r, part| {
                    let record = r.m.u32(r.m.u32(group + 0x10) + 4 * place.record);
                    *part = Part::start(r, 0x1000, record);
                });
                let [x, y, z] = place.scale;
                part.place = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, f32::from_bits(1), x, y, z, 1.0];
                b.parts[p] = part;
            }
            Job::Sparks => {
                // 10001580: the pool cleared (its old entries are not given back), gravity on.
                b.shape = relocate::oef2_get(&self.space, self.layout.oef2, SPARK_SHAPE_KIND, 0);
                b.sparks = vec![Spark::default(); SPARKS];
            }
        }
    }

    fn job_update(&mut self, b: &mut BitParts, job: Job, h: &mut Host) {
        match job {
            Job::Part(p) => self.bit_part_update(b, p, h),
            Job::Sparks => self.sparks_update(b, h),
        }
    }

    /// 10001210 / 10001410: the part at its point, its matrices (pppSetMatrix), its step with the own flag.
    fn bit_part_update(&mut self, b: &mut BitParts, p: usize, h: &mut Host) {
        let mut part = b.parts[p];
        part.place[0..3].copy_from_slice(&PARTS[p].at);
        let angles = [part.place[4].to_bits(), part.place[5].to_bits(), part.place[6].to_bits()];
        let mut frame = super::programs::set_matrix(0, angles);
        for row in 0..3 {
            for c in 0..3 {
                frame[row * 4 + c] *= part.place[8 + row];
            }
        }
        frame[12..15].copy_from_slice(&part.place[0..3]);
        self.world = h.view;
        self.frame = frame;
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
        b.parts[p] = part;
    }

    /// 10001600: six sparks at the body's element 0, the pool's step, every live spark drawn.
    fn sparks_update(&mut self, b: &mut BitParts, h: &mut Host) {
        let base = match b.body.and_then(|w| h.bodies.body_element_matrix(w, 0)) {
            Some(m) => [m[12], m[13], m[14]],
            None => {
                log::error!(
                    "GAP: effect {}: actor {SPARK_ACTOR:#x} has no body for the sparks (the original reads through a null body)",
                    self.magic
                );
                [0.0; 3]
            }
        };
        for _ in 0..6 {
            self.spark_spawn(b, h, base);
        }
        self.sparks_step(b);
        self.sparks_draw(b, &*h);
    }

    /// 10001000 (10002cf0 / 100024b0): a free spark, when there is one, near `base`.
    fn spark_spawn(&mut self, b: &mut BitParts, h: &mut Host, base: [f32; 3]) {
        let Some(i) = b.sparks.iter().position(|s| !s.live) else { return };
        let shape = b.shape;
        let mut unit = || (h.master_random() & 0x7fff) as f32 / 32767.0;
        let mut place = [0.0, 0.0, 0.0, 1.0];
        for (k, p) in place.iter_mut().take(3).enumerate() {
            *p = (unit() - 0.5) * 2.0 * SPARK_SPREAD + base[k];
        }
        let angle = radians(unit() * 360.0);
        let size = unit() * SPARK_SIZE[0] * SPARK_SIZE[1];
        let m = &self.space;
        b.sparks[i] = Spark {
            live: true,
            place,
            velocity: [0.0; 4],
            life: SPARK_LIFE,
            left: SPARK_LIFE,
            flags: SPARK_FADES,
            shape,
            frame: 0,
            frame_time: m.u16(shape + 0x12) as i16,
            size,
            angle,
            colour: [0x80; 3],
            alpha: 1.0,
        };
    }

    /// 10002b70 (10002960): each live spark's frame (its life runs down, its alpha fades, it moves); a spent
    /// spark's shape entry is given back, the others fall.
    fn sparks_step(&mut self, b: &mut BitParts) {
        for (i, s) in b.sparks.iter_mut().enumerate() {
            if !s.live {
                continue;
            }
            // (Flags 4 and 8, a colour and a size blend over the life, are never set by this file.)
            let spent = s.flags & 1 == 0 && {
                s.left -= 1;
                s.left < 1
            };
            let alive = !spent && {
                if s.flags & 2 != 0 {
                    s.alpha = s.left as f32 / s.life as f32;
                }
                for k in 0..4 {
                    s.place[k] += s.velocity[k];
                }
                true
            };
            if alive {
                s.velocity[1] += GRAVITY;
            } else {
                self.render.push(RenderCall::SpriteRelease { index: i as u32, shape: s.shape });
                *s = Spark::default();
            }
        }
    }

    /// 10002d70 (10002570): every live spark drawn: scaled, turned about Z, at its place through the camera
    /// view (the work matrix the same, lifted by 0), its frame stepped.
    fn sparks_draw(&mut self, b: &mut BitParts, h: &Host) {
        let m = &self.space;
        for (i, s) in b.sparks.iter_mut().enumerate() {
            if !s.live {
                continue;
            }
            let mut sized = IDENTITY;
            sized[0] = s.size;
            sized[5] = s.size;
            sized[10] = s.size;
            let mut matrix = rot_z(&sized, s.angle);
            matrix[12..16].copy_from_slice(&apply4(&h.view, s.place));
            let work = matrix;
            let shape = s.shape;
            s.frame_time = s.frame_time.wrapping_sub(0x200);
            if s.frame_time == 0 {
                s.frame = s.frame.wrapping_add(1);
                if m.u16(shape + 4) as i16 <= s.frame {
                    s.frame = 0;
                }
                let record = shape.wrapping_add((i32::from(s.frame) * 8 + 0x10) as u32);
                s.frame_time = s.frame_time.wrapping_add(m.u16(record + 2) as i16);
            }
            let record = shape.wrapping_add((i32::from(s.frame) * 8 + 0x10) as u32);
            let sprites = shape.wrapping_add(m.u16(record) as i16 as i32 as u32);
            let blend = m.u8(sprites.wrapping_add(m.u32(sprites + 4)) + 4);
            let [r, g, bl] = s.colour;
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: i as u32,
                shape,
                frame: s.frame as u16,
                param_flags: PARAM_FLAGS,
                colour: [r, g, bl, (s.alpha * 127.0) as i32 as u8],
                matrix,
                work_matrix: Some(work),
                create: super::programs::blend_state(blend) | 1,
            })));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radians_wrap_into_a_half_turn_either_way() {
        assert_eq!(radians(0.0), 0.0);
        assert!((radians(90.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((radians(270.0) + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }
}
