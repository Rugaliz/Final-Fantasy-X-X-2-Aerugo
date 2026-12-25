//! The Oblitzerator's balls (cdsp02_00, Luca), four files of one program: 0284 (Blitzball Rush: fourteen balls shot wide and
//! one more for each hit, at whichever target's turn it is), 0285, 0286 and 0287 (Doze, Blind and Mute Ball: one at the
//! target, two wide). A ball flies straight, a sprite with a short trail; where it lands, and where a wide one meets the
//! pool's floor, a part, and a ball that bounces away. Decompiles: work/decomp/magic0284 to magic0287.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, Trail, turned};
use super::sdk::TaskEnd;
use super::timeline::{SpritePool, shape_frame_step};
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y, rot_z};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

/// Where a file keeps its tables, and what differs in what the four do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallData {
    motions: u32,
    sounds: u32,
    /// The heights the balls leave at, over the machine's mouth (five floats).
    heights: u32,
    /// The part records of a shot leaving and of one landing on its target, and the bounce's.
    leaving: u32,
    landing: u32,
    bounce: u32,
    /// The parts' scales: leaving, and landing or bouncing.
    scales: [f32; 2],
    /// The mouth's height over the body's place.
    mouth: f32,
    /// How many bounced balls there can be.
    debris: usize,
    rush: bool,
}

const SMALL: BallData = BallData {
    motions: 0x1000_70dc,
    sounds: 0x1000_70ec,
    heights: 0x1000_7104,
    leaving: 0,
    landing: 1,
    bounce: 2,
    scales: [0.12, 0.1],
    mouth: 40.0,
    debris: 3,
    rush: false,
};

pub fn data(magic: u32) -> Option<BallData> {
    Some(match magic {
        284 => BallData {
            motions: 0x1000_7024,
            sounds: 0x1000_7098,
            heights: 0x1000_7044,
            leaving: 1,
            landing: 0,
            bounce: 0,
            scales: [0.12, 0.12],
            mouth: 41.0,
            debris: 0x18,
            rush: true,
        },
        285 => BallData { leaving: 1, landing: 0, ..SMALL },
        286 => BallData { motions: 0x1000_7024, sounds: 0x1000_7088, heights: 0x1000_7034, ..SMALL },
        287 => SMALL,
        _ => return None,
    })
}

/// The balls' way in a frame, their size, and the sprites of a trail.
const SPEED: f32 = 10.0;
const SIZE: f32 = 0.07;
const TRAIL: u32 = 8;
/// Where the trails' render entries start, past the balls' own.
const TRAIL_ENTRIES: u32 = 0x100;
/// The pool's floor: the sides, and the end a ball flies out over.
const SIDE: f32 = 55.0;
const FAR: f32 = -91.0;
/// The quarter turn's float the files hold.
const THREE_QUARTERS: f32 = 4.712_389;

/// What a ball does where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lands {
    Nothing,
    /// Every target's hits.
    All,
    /// The hits of the target at this place in the list (−1: the attacker's).
    One(i32),
}

/// A frame of a shape playing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Playing {
    shape: u32,
    animating: bool,
    frame: i16,
    time: i16,
}

impl Playing {
    fn new(shape: u32) -> Playing {
        Playing { shape, animating: true, frame: -1, time: 0x200 }
    }
}

/// A ball in flight.
#[derive(Debug, Clone, PartialEq)]
struct Ball {
    sprite: Playing,
    at: [f32; 4],
    to: [f32; 4],
    step: [f32; 4],
    /// The frames before it leaves (−1 once it moves).
    wait: i32,
    /// It may meet the floor on its way.
    wide: bool,
    lands: Lands,
    /// It trails; its sprite is not drawn; it is there (its trail runs out).
    trails: bool,
    hidden: bool,
    there: bool,
    trail: Trail,
}

/// A ball bouncing away.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bounced {
    sprite: Playing,
    at: [f32; 4],
    velocity: [f32; 3],
    fall: f32,
    gravity: f32,
    angle: f32,
    life: i32,
    fade: i32,
    faded: i32,
    /// Still over the floor.
    over_floor: bool,
    live: bool,
}

/// What a file keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Balls {
    data: BallData,
    balls: Vec<Ball>,
    bounced: Vec<Option<Bounced>>,
    next: usize,
    /// 0284's sounds follow the attacker.
    sounds: Option<super::sdk::SoundSeq>,
}

fn wrapped(a: f32) -> f32 {
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

/// On the way back to the floor: how much of the last step was past it.
fn past(y: f32, v: f32) -> f32 {
    1.0 - -((y - v) / v)
}

impl Ball {
    /// 10001f70 (0284), 10004e70 (0285): a ball at `at` bound for `to` after `wait` frames.
    fn new(shape: u32, at: [f32; 4], to: [f32; 4], wait: i32, wide: bool, lands: Lands) -> Ball {
        let d: [f32; 3] = std::array::from_fn(|c| to[c] - at[c]);
        let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
        let pitch = f64::from(d[1]).atan2(level) as f32;
        let yaw = wrapped(THREE_QUARTERS - f64::from(d[2]).atan2(f64::from(d[0])) as f32);
        let step = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, -SPEED, 0.0]);
        Ball {
            sprite: Playing::new(shape),
            at,
            to,
            step,
            wait,
            wide,
            lands,
            trails: true,
            hidden: false,
            there: false,
            trail: Trail {
                shape,
                animating: true,
                frame: -1,
                frame_time: 0x200,
                places: vec![at; 32],
                known: 32,
                colour_from: [0x80, 0x80, 0x80, 0x40],
                colour_to: [0x80, 0x80, 0x80, 0],
                width_from: 1.0,
                width_to: 0.8,
                spacing: 3.0,
                head: 0,
                count: TRAIL as i32,
            },
        }
    }
}

impl Effect {
    /// A sprite drawn turned about Z at its place through the camera.
    fn draw_ball(
        &mut self,
        p: &mut Playing,
        at: [f32; 4],
        turn: f32,
        colour: [u8; 4],
        index: u32,
        flags: u32,
        h: &Host,
    ) {
        let record = shape_frame_step(&self.space, p.shape, &mut p.animating, &mut p.frame, &mut p.time);
        let mut sized = IDENTITY;
        for d in [0, 5, 10] {
            sized[d] = SIZE;
        }
        let mut matrix = if turn == 0.0 { sized } else { rot_z(&sized, turn) };
        matrix[12..16].copy_from_slice(&apply4(&h.view, at));
        let sprites = p.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
        let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
        self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
            index,
            shape: p.shape,
            frame: p.frame as u16,
            param_flags: flags,
            colour,
            matrix,
            work_matrix: None,
            create: super::programs::blend_state(blend),
        })));
    }

    /// 10002d30 (0284): which target each hit's ball goes for: drawn at random from the hits each has left.
    fn hit_order(&mut self, t: &Toolkit, h: &mut Host) -> Vec<i32> {
        let n = t.frame.targets.total_hits.max(0) as usize;
        if t.frame.targets.slots.len() < 2 {
            return vec![0; n];
        }
        let mut left: Vec<i32> = t.frame.targets.hits.iter().map(|k| k[0]).collect();
        (0..n)
            .map(|_| {
                let pot: Vec<usize> =
                    (0..left.len()).flat_map(|k| vec![k; left[k].max(0) as usize]).collect();
                let r = h.api.as_deref_mut().map_or(0, |a| a.effect_random());
                let k = pot[r as usize % pot.len()];
                left[k] -= 1;
                k as i32
            })
            .collect()
    }

    /// 10001340 (0284, 0286), 10004490 (0285), 10004460 (0287).
    pub(super) fn balls_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(data) = data(self.magic) else { return };
        od.ended = false;
        let attacker = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let yaw = turned(api.chr_facing(attacker));
        let p = api.chr_position(attacker);
        let o = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), [0.0, 0.0, -13.0, 1.0]);
        let mouth = [p[0] + o[0], p[1] - data.mouth + o[1], p[2] + o[2], 1.0];
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let height = |e: &Effect, k: i32| e.space.f32(data.heights + 4 * k as u32);
        let mut balls = Vec::new();
        let leave = |e: &mut Effect, t: &mut Toolkit, h: &mut Host, delay: i32, up: i32| {
            let mut p = e.start_sdk_part(h, data.leaving, data.scales[0], 0, None);
            p.delay = delay;
            p.offset = mouth;
            p.offset[1] += height(e, up);
            p.turn[1] = yaw;
            let at = p.offset;
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            (k, at)
        };
        if data.rush {
            // Fourteen wide, three frames apart, off to one side of the way the machine faces.
            let aside = wrapped(yaw - FRAC_PI_4);
            for k in 0..14 {
                let wait = 0x14 + 3 * k;
                let (_, at) = leave(self, t, h, wait, k % 5);
                let up = 60.0 - self.reel_unit(h, 50.0);
                let turn = wrapped(self.reel_unit(h, FRAC_PI_2) + aside);
                let to = apply4(&rot_y(&IDENTITY, turn), [0.0, up, -150.0, 1.0]);
                balls.push(Ball::new(shape, at, to, wait, true, Lands::Nothing));
            }
            let mut wait = 0x17;
            for k in self.hit_order(t, h) {
                let mut at = mouth;
                at[1] += height(self, h.crt.rand() % 5);
                let handle = t.frame.targets.handle(k);
                let Some(api) = h.api.as_deref() else { return };
                let p = api.chr_position(handle);
                let mut to = [p[0], api.chr_point(handle, 6)[1], p[2], 1.0];
                for (c, r) in [1.0, 4.0, 1.0].into_iter().enumerate() {
                    to[c] += self.reel_random(h, r);
                }
                balls.push(Ball::new(shape, at, to, wait, false, Lands::One(k)));
                wait += 2 + h.crt.rand() % 3;
            }
        } else {
            let target = t.frame.targets.handle(0);
            let up = h.crt.rand() % 5;
            let (k, at) = leave(self, t, h, 4, up);
            let sounds = self.file_sounds(&mut t.frame, data.sounds);
            t.frame.parts[k].sounds = Some(sounds);
            let Some(api) = h.api.as_deref() else { return };
            let p = api.chr_position(target);
            let to = [p[0], api.chr_point(target, 6)[1], p[2], 1.0];
            balls.push(Ball::new(shape, at, to, 4, false, Lands::All));
            let ground = [p[0], api.chr_ground(target), p[2]];
            // Two wide: up to 15 aside, 10 under the target's ground, up to 35 short of it or 5 past.
            for wait in [6, 8] {
                let up = h.crt.rand() % 5;
                let (_, at) = leave(self, t, h, wait, up);
                let x = self.reel_random(h, 15.0);
                let z = 5.0 - self.reel_unit(h, 40.0);
                let o = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), [x, 10.0, z, 1.0]);
                let to = [ground[0] + o[0], ground[1] + o[1], ground[2] + o[2], 1.0];
                balls.push(Ball::new(shape, at, to, wait, true, Lands::Nothing));
            }
        }
        for n in 0..balls.len() {
            t.frame.tasks.add(0, Job::Ball(n));
        }
        od.motions = motions(t, data.motions);
        od.sprites = Some(SpritePool::with_size(0));
        od.balls = Some(Box::new(Balls {
            data,
            balls,
            bounced: vec![None; data.debris],
            next: 0,
            sounds: data.rush.then(|| super::sdk::SoundSeq {
                file: self.layout.oef2,
                events: data.sounds,
                ..Default::default()
            }),
        }));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::BouncedBalls);
        t.frame.tasks.add(2, Job::BallsEnd);
    }

    /// Part `record` at `at`, from this frame on.
    fn ball_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        data: &BallData,
        record: u32,
        at: [f32; 4],
        lands: Lands,
    ) {
        let hits = match lands {
            Lands::Nothing => None,
            Lands::All => Some(Callback::AllHits),
            Lands::One(_) => Some(Callback::TargetHits),
        };
        let mut p = self.start_sdk_part(h, record, data.scales[1], 0, hits);
        p.offset = at;
        if let Lands::One(k) = lands {
            let targets = &t.frame.targets;
            p.value = match usize::try_from(k) {
                Ok(k) => u32::from(targets.slots[k]),
                Err(_) => u32::from(targets.attacker),
            };
        }
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
    }

    pub(super) fn ball_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let Some(mut b) = od.balls.take() else { return TaskEnd::Free };
        let end = self.ball_frame(t, h, &mut b, n, flags);
        if let Some(od) = t.overdrive.as_mut() {
            od.balls = Some(b);
        }
        end
    }

    /// 10003c50 and 10003e90 (0284), 100028e0 and 10002b20 (0285): a ball's frame.
    fn ball_frame(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        all: &mut Balls,
        n: usize,
        flags: u32,
    ) -> TaskEnd {
        let data = all.data;
        let mut b = all.balls[n].clone();
        let first = TRAIL_ENTRIES + n as u32 * TRAIL;
        if b.there {
            if b.trail.count < 1 {
                return TaskEnd::Free;
            }
            b.trail.count = (b.trail.count as f32 * 0.5) as i32;
            self.draw_trail_back(&mut b.trail, SIZE, first, flags, b.to, h);
            all.balls[n] = b;
            return TaskEnd::Keep;
        }
        if b.wait > 0 {
            all.balls[n].wait -= 1;
            return TaskEnd::Keep;
        }
        let next: [f32; 4] = if b.wait == 0 { b.at } else { std::array::from_fn(|c| b.at[c] + b.step[c]) };
        let d: [f32; 3] = std::array::from_fn(|c| next[c] - b.to[c]);
        let away = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        if away <= SPEED {
            b.at = b.to;
            if b.lands != Lands::Nothing {
                self.ball_part(t, h, &data, data.landing, b.to, b.lands);
                self.bounce_ball(h, all, &b);
            }
            if !b.trails {
                return TaskEnd::Free;
            }
            b.there = true;
        } else {
            if b.wait == 0 {
                b.wait = -1;
            } else {
                b.at = next;
            }
            if b.wide && b.at[0] > -SIDE && b.at[0] < SIDE && b.at[2] > FAR && b.at[1] >= 0.0 {
                // On the floor: back to where it met it, and there it ends.
                b.hidden = true;
                if b.step[1] != 0.0 {
                    let k = past(b.at[1], b.step[1]);
                    b.at[0] -= b.step[0] * k;
                    b.at[2] -= b.step[2] * k;
                }
                b.at[1] = 0.0;
                b.to = b.at;
                self.ball_part(t, h, &data, data.bounce, b.to, Lands::Nothing);
                b.wide = false;
                self.bounce_ball(h, all, &b);
            }
            if !b.hidden {
                self.draw_ball(&mut b.sprite, b.at, 0.0, [0x80; 4], 0, flags, h);
            }
        }
        if b.trails {
            self.draw_trail_back(&mut b.trail, SIZE, first, flags, b.at, h);
        }
        all.balls[n] = b;
        TaskEnd::Keep
    }

    /// 10002040 (0284), 10004f40 (0285): a ball bouncing off where `b` came down, when there is room for one.
    fn bounce_ball(&mut self, h: &mut Host, all: &mut Balls, b: &Ball) {
        let n = all.bounced.len();
        let Some(i) = (0..n).map(|k| (all.next + k) % n).find(|&i| !all.bounced[i].is_some_and(|s| s.live))
        else {
            return;
        };
        all.next = (i + 1) % n;
        let mut at = b.to;
        if at[1] >= -0.5 {
            at[1] = -0.5;
        }
        let x = (self.reel_random(h, 0.02) + 0.3) * b.step[0];
        let y = self.reel_random(h, 0.2) - 3.8;
        let z = (self.reel_random(h, 0.02) + 0.3) * b.step[2];
        let gravity = self.reel_random(h, 0.01) + 0.5;
        all.bounced[i] = Some(Bounced {
            sprite: Playing::new(b.sprite.shape),
            at,
            velocity: [x, y, z],
            fall: 0.0,
            gravity,
            angle: 0.0,
            life: 0x10,
            fade: 0x10,
            faded: 0,
            over_floor: true,
            live: true,
        });
    }

    /// 10003580 (0284), 10002210 (0285): the balls bouncing away, each off the floor while it is over it, fading.
    pub(super) fn bounced_balls(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        const FLOOR: f32 = -0.5;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let Some(all) = od.balls.as_mut() else { return TaskEnd::Free };
        for (i, s) in all.bounced.iter_mut().enumerate() {
            let Some(s) = s.as_mut().filter(|s| s.live) else { continue };
            s.fall += s.gravity;
            let down = s.fall + s.velocity[1];
            s.at[0] += s.velocity[0];
            s.at[1] += down;
            s.at[2] += s.velocity[2];
            if s.at[0] <= -SIDE || SIDE <= s.at[0] || s.at[2] <= FAR {
                s.over_floor = false;
            }
            if s.over_floor && FLOOR <= s.at[1] {
                if s.velocity[1] != 0.0 && down != 0.0 {
                    let k = past(s.at[1], down);
                    s.at[0] -= s.velocity[0] * k;
                    s.at[2] -= s.velocity[2] * k;
                }
                s.at[1] = FLOOR;
                s.gravity *= 2.0;
                if s.velocity[1].abs() < s.gravity.abs() {
                    s.velocity[1] = 0.0;
                    s.gravity = 2.0;
                }
                s.fall = 0.0;
                s.velocity[0] *= 0.9;
                s.velocity[2] *= 0.9;
            }
            let colour = if s.fade < 1 {
                [0x80; 4]
            } else {
                let gone = s.faded.abs();
                let to = [0x80, 0x80, 0x80, 0];
                let c = std::array::from_fn(|c| ((0x80 * (s.fade - gone) + to[c] * gone) / s.fade) as u8);
                s.faded += 1;
                if s.fade < s.faded {
                    s.fade = 0;
                }
                c
            };
            self.draw_ball(&mut s.sprite, s.at, s.angle, colour, i as u32, flags, h);
            s.life -= 1;
            if s.life == 0 {
                s.live = false;
            }
        }
        TaskEnd::Keep
    }

    /// 10001bd0 (0284), 10004c00 (0285): the motions, 0284's sounds at the attacker, the parts; all done, the balls still
    /// on their way stop where they were bound and the sprites are given back.
    pub(super) fn balls_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        let mut heard = true;
        if let Some(s) = od.balls.as_mut().and_then(|b| b.sounds.as_mut()) {
            let p = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
            s.place = [p[0], p[1], p[2], 1.0];
            self.step_sounds(s, h);
            heard = s.flags & 0x4000 != 0;
        }
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if !(moved && heard && none) {
            return false;
        }
        let Some(all) = t.overdrive.as_mut().and_then(|od| od.balls.as_mut()) else { return true };
        for (n, b) in all.balls.iter_mut().enumerate() {
            b.step = [0.0; 4];
            b.at = b.to;
            b.trails = false;
            b.wide = false;
            b.lands = Lands::Nothing;
            for i in 0..TRAIL {
                let index = TRAIL_ENTRIES + n as u32 * TRAIL + i;
                self.render.push(RenderCall::SpriteRelease { index, shape: b.trail.shape });
            }
        }
        let shape = all.balls.first().map(|b| b.sprite.shape);
        for index in 0..all.bounced.len() as u32 {
            if let Some(shape) = shape {
                self.render.push(RenderCall::SpriteRelease { index, shape });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each file has the part records its balls take, the ball's shape, five heights and a whole sound list.
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in 284..=287 {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let d = data(magic).unwrap();
            let records = e.space.u32(e.group + 0x10);
            for k in [d.leaving, d.landing, d.bounce] {
                assert_ne!(e.space.u32(records + 4 * k), 0, "{magic}: part record {k}");
            }
            let heights: [f32; 5] = std::array::from_fn(|k| e.space.f32(d.heights + 4 * k as u32));
            assert_eq!(heights, [0.0, 3.0, 6.0, 9.0, 12.0], "{magic}");
            assert!((0..32).any(|k| e.space.u32(d.sounds + 12 * k) == 5), "{magic}: sounds");
            let first = if d.rush { 0xba } else { 0xb2 };
            assert_eq!(e.space.u32(d.motions), first, "{magic}: motions");
            let shape = relocate::oef2_get(&e.space, e.layout.oef2, 9, 0);
            assert!((1..64).contains(&e.space.u16(shape + 6)), "{magic}: the ball's shape");
        }
    }
}
