//! 0171 (Breath, a monster of the highroad's, mihn04 and mihn05): for each target in turn, the nearest first, the attacker
//! faces it, breathes, and a ball with a smoking trail goes over to it; a part where it lands with that target's hits.
//! Decompile: work/decomp/magic0171.

use super::RenderCall;
use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, Trail, turned};
use super::sdk::TaskEnd;
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
use std::f32::consts::PI;

/// The scales: the breath at the mouth, the ball, the burst on its target.
const MOUTH_SCALE: u32 = 0x1000_6298;
const BALL_SCALE: u32 = 0x1000_629c;
const BURST_SCALE: u32 = 0x1000_62a0;
const SOUNDS: u32 = 0x1000_7024;
/// The attacker's motions at the last target, and at the ones before it.
const LAST: u32 = 0x1000_703c;
const NEXT: u32 = 0x1000_7098;
/// The ball's way in a frame, and the sprites of its trail.
const SPEED: f32 = 6.0;
const TRAIL: u32 = 0x38;
/// The smoke's sprites; the trails' render entries start past theirs.
const SMOKE: usize = 0x100;

/// What the attacker does next.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Doing {
    Turn,
    Breathe,
    Shoot,
    Over,
}

#[derive(Debug, Clone, PartialEq)]
struct Ball {
    part: usize,
    to: [f32; 4],
    step: [f32; 4],
    there: bool,
    trail: Trail,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Breath {
    doing: Doing,
    wait: i32,
    /// The targets taken so far.
    taken: usize,
    balls: Vec<Ball>,
}

/// The pitch and yaw from `from` to `to`.
fn aim(from: [f32; 4], to: [f32; 4]) -> (f32, f32) {
    let d: [f32; 3] = std::array::from_fn(|c| to[c] - from[c]);
    let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
    (f64::from(d[1]).atan2(level) as f32, turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32))
}

impl Effect {
    /// 10001340.
    pub(super) fn breath_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(api) = h.api.as_deref_mut() else { return };
        // 0x65c: the targets nearest the line between the sides first, their hits with them.
        let sorted = api.target_sort_list(t.frame.targets.attacker, 0);
        let targets = &mut t.frame.targets;
        targets.hits = sorted.iter().map(|&s| api.damage_info(targets.attacker, s)).collect();
        targets.slots = sorted;
        od.motions = super::overdrives::MotionSeq { done: true, ..Default::default() };
        od.sprites = Some(SpritePool::with_size(SMOKE));
        od.breath = Some(Box::new(Breath { doing: Doing::Turn, wait: 0, taken: 0, balls: Vec::new() }));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Breath);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::BreathEnd);
    }

    /// 100014d0.
    pub(super) fn breath_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(mut b) = od.breath.take() else { return TaskEnd::Free };
        if b.wait > 0 {
            b.wait -= 1;
        }
        if b.wait == 0 {
            let targets = &t.frame.targets;
            match b.doing {
                Doing::Turn => {
                    if let Some(&slot) = targets.slots.get(b.taken) {
                        if let Some(api) = h.api.as_deref_mut() {
                            api.turn(targets.attacker, 2, 0, slot, 2, 0xb);
                        }
                        b.taken += 1;
                        b.doing = Doing::Breathe;
                        b.wait = 0xf;
                    } else {
                        b.doing = Doing::Over;
                    }
                }
                Doing::Breathe => {
                    let list = if b.taken < targets.slots.len() { NEXT } else { LAST };
                    od.motions = motions_of(t.frame.targets.attacker, t.frame.targets.attacker_handle, list);
                    b.doing = Doing::Shoot;
                    b.wait = 0xe;
                }
                Doing::Shoot => {
                    self.breath_shoot(t, h, &mut b);
                    b.doing = Doing::Turn;
                }
                Doing::Over => {}
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.breath = Some(b);
        }
        TaskEnd::Keep
    }

    /// The breath at the mouth, the ball on its way, the burst waiting for it.
    fn breath_shoot(&mut self, t: &mut Toolkit, h: &mut Host, b: &mut Breath) {
        let n = b.taken - 1;
        let attacker = t.frame.targets.attacker_handle;
        let target = t.frame.targets.handle(n as i32);
        let Some(api) = h.api.as_deref() else { return };
        let p = api.chr_position(attacker);
        let half = api.body_scale(attacker)[1] * api.chr_model_height(attacker) * 0.5;
        let middle = [p[0], api.chr_point(attacker, 6)[1] - half, p[2], 1.0];
        let yaw = turned(api.chr_facing(attacker));
        let q = api.chr_position(target);
        let to = [q[0], api.chr_point(target, 6)[1], q[2], 1.0];
        let there = turned(api.chr_facing(target));

        let scale = self.file_f32(MOUTH_SCALE);
        let mut p = self.start_sdk_part(h, 2, scale, 0, None);
        p.offset = middle;
        p.offset[1] += 11.0;
        p.turn[1] = yaw;
        p.origin[2] = -17.0;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);

        // The ball 17 ahead of it on the way to the target.
        let (_, way) = aim(middle, to);
        let o = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), way), [0.0, 0.0, -17.0, 1.0]);
        let from = [middle[0] + o[0], middle[1] + o[1] + 11.0, middle[2] + o[2], 1.0];
        let (pitch, way) = aim(from, to);
        let step = apply4(&rot_y(&rot_x(&IDENTITY, pitch), way), [0.0, 0.0, -SPEED, 0.0]);
        let scale = self.file_f32(BALL_SCALE);
        let mut p = self.start_sdk_part(h, 0, scale, 0, None);
        p.offset = from;
        p.turn = [pitch, way, 0.0];
        p.sounds = Some(self.file_sounds(&mut t.frame, SOUNDS));
        t.frame.parts.push(p);
        let part = t.frame.parts.len() - 1;
        t.frame.list_part(part);
        b.balls.push(Ball {
            part,
            to,
            step,
            there: false,
            trail: Trail {
                shape: self.space.u32(self.space.u32(self.group + 0x18)),
                animating: true,
                frame: -1,
                frame_time: 0x200,
                places: vec![from; 32],
                known: 32,
                colour_from: [0x80, 0x80, 0x80, 0x10],
                colour_to: [0; 4],
                width_from: 1.4,
                width_to: 0.5,
                spacing: 0.8,
                head: 0,
                count: TRAIL as i32,
            },
        });
        t.frame.tasks.add(0, Job::BreathBall(b.balls.len() - 1));

        let d: [f32; 3] = std::array::from_fn(|c| from[c] - to[c]);
        let frames = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32 / SPEED;
        let frames = frames as i32;
        let scale = self.file_f32(BURST_SCALE);
        let mut p = self.start_sdk_part(h, 1, scale, 0, Some(Callback::TargetHits));
        p.delay = if frames > 1 { frames - 1 } else { frames };
        p.offset = to;
        p.turn[1] = there;
        p.value = u32::from(t.frame.targets.slots[n]);
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
    }

    /// A ball's frame: a step on, smoking, until it is within one of its target; then its trail runs out there.
    pub(super) fn breath_ball(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let Some(mut all) = od.breath.take() else { return TaskEnd::Free };
        let width = self.file_f32(BALL_SCALE);
        let first = SMOKE as u32 + n as u32 * TRAIL;
        let b = &mut all.balls[n];
        let mut end = TaskEnd::Keep;
        if b.there {
            if b.trail.count < 1 {
                end = TaskEnd::Free;
            } else {
                b.trail.count = (b.trail.count as f32 * 0.5) as i32;
                self.draw_trail_back(&mut b.trail, width, first, flags, b.to, h);
            }
        } else {
            let at = t.frame.parts[b.part].offset;
            let next: [f32; 4] = std::array::from_fn(|c| at[c] + b.step[c]);
            let d: [f32; 3] = std::array::from_fn(|c| next[c] - b.to[c]);
            let away = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
            if away <= SPEED {
                t.frame.parts[b.part].offset = b.to;
                let mut frame = std::mem::take(&mut t.frame);
                self.free_sdk_part(&mut frame, h, b.part);
                t.frame = frame;
                b.there = true;
                self.draw_trail_back(&mut b.trail, width, first, flags, b.to, h);
            } else {
                t.frame.parts[b.part].offset = next;
                if let Some(mut pool) = t.overdrive.as_mut().and_then(|od| od.sprites.take()) {
                    self.breath_smoke(&mut pool, h, next, b.step);
                    if let Some(od) = t.overdrive.as_mut() {
                        od.sprites = Some(pool);
                    }
                }
                self.draw_trail_back(&mut b.trail, width, first, flags, next, h);
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.breath = Some(all);
        }
        end
    }

    /// 10001ad0: six sparks at the ball, and six puffs along the step it takes.
    fn breath_smoke(&mut self, pool: &mut SpritePool, h: &mut Host, at: [f32; 4], step: [f32; 4]) {
        let shapes = self.space.u32(self.group + 0x18);
        for k in 0..12 {
            let Some(i) = pool.take() else { return };
            let puff = k >= 6;
            // 0x4cc: a float in [1, 2) from the master generator.
            let mut apart = || {
                let r = h.api.as_deref_mut().map_or(0, |x| x.effect_random());
                f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000) - 1.5
            };
            let mut place = at;
            if puff {
                for c in 0..3 {
                    place[c] += apart() * step[c];
                }
            }
            let velocity = [apart() * 0.6, apart() * 0.6, apart() * 0.6];
            let angle = if puff { self.reel_random(h, PI) } else { 0.0 };
            let s = &mut pool.sprites[i];
            s.shape = self.space.u32(shapes + if puff { 4 } else { 0 });
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = place;
            s.velocity = velocity;
            s.acceleration = [0.0; 3];
            s.angle = angle;
            s.scale = if puff { 0.15 } else { f32::from_bits(0x3c03_126f) };
            s.life = 0x10;
            s.fade_frames = 0x10;
            s.colour_to[3] = 0;
        }
    }

    /// 10001a80: the motions and the parts; with every target taken and both done, the end.
    pub(super) fn breath_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let Some(b) = t.overdrive.as_ref().and_then(|od| od.breath.as_ref()) else { return true };
        if !(none && moved && b.doing == Doing::Over) {
            return false;
        }
        for (n, ball) in b.balls.iter().enumerate() {
            for i in 0..TRAIL {
                let index = SMOKE as u32 + n as u32 * TRAIL + i;
                self.render.push(RenderCall::SpriteRelease { index, shape: ball.trail.shape });
            }
        }
        true
    }
}

/// [`motions`] for an attacker named by itself.
fn motions_of(slot: u8, handle: u32, list: u32) -> super::overdrives::MotionSeq {
    super::overdrives::MotionSeq { list, target: -1, slot, handle, at: -1, wait: 1, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::super::geneaux::motions;
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0171.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(171, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..3).all(|k| e.space.u32(records + 4 * k) != 0));
        let shapes = e.space.u32(e.group + 0x18);
        assert!((0..2).all(|k| e.space.u32(shapes + 4 * k) != 0));
        assert_eq!([MOUTH_SCALE, BALL_SCALE, BURST_SCALE].map(|a| e.space.f32(a)), [0.1, 0.11, 0.14]);
        assert_eq!([NEXT, LAST, LAST + 8].map(|a| e.space.u32(a)), [0xb2, 0xb2, 0xb3]);
        assert_eq!([0, 12].map(|o| e.space.u32(SOUNDS + o)), [1, 5]);
        // The hand-made sequence is the one the other files' drivers take.
        let t = Toolkit::new(super::super::battle_magic::layout(108).unwrap().0);
        assert_eq!(motions_of(0, 0, LAST), motions(&t, LAST));
    }
}
