//! Ifrit's Meteor Strike (0305): fire gathers at the attacker's element 0x5c; a ball of it appears before the attacker, 13 up
//! and 12 ahead of the way to the target, and after 0x2d frames flies there at 10 a frame, shedding four sparks a frame;
//! the burst lands every target's hits. Decompile: work/decomp/magic0305.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::TaskEnd;
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
use std::f32::consts::PI;

const MOTIONS: u32 = 0x1000_7024;
const BALL_SOUNDS: u32 = 0x1000_7078;
const BURST_SOUNDS: u32 = 0x1000_76f8;
/// The attacker's element the fire gathers at.
const GATHER: u32 = 0x5c;
const SPEED: f32 = 10.0;
const SPARKS: usize = 0x100;

/// The ball: its part, where it goes, its step, the frames before it leaves (−1 once it moves), whether it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct MeteorStrike {
    ball: usize,
    to: [f32; 4],
    step: [f32; 4],
    wait: i32,
    there: bool,
}

/// The pitch and the yaw of the way `d`.
fn way(d: [f32; 3]) -> (f32, f32) {
    let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
    let pitch = f64::from(d[1]).atan2(level) as f32;
    (pitch, turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32))
}

impl Effect {
    /// 100013e0.
    pub(super) fn meteor_strike_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (attacker, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let Some(api) = h.api.as_deref() else { return };
        let here = api.chr_position(attacker);
        let p = api.chr_point(target, 0x10);
        // The target's middle, at least 10 over its ground (y goes down).
        let to = [p[0], (p[1] - 2.0).min(api.chr_ground(target) - 10.0), p[2], 1.0];
        let (pitch, yaw) = way(std::array::from_fn(|c| to[c] - here[c]));
        let ahead = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, -13.0, -12.0, 1.0]);
        let from = [here[0] + ahead[0], here[1] + ahead[1], here[2] + ahead[2], 1.0];

        let f = &mut t.frame;
        let i = self.file_part(f, h, 2, 0x1000_6318, 0, None);
        f.parts[i].offset = [here[0], here[1], here[2], 1.0];
        f.parts[i].turn[1] = yaw;
        f.parts[i].each_frame = Some(Callback::ElementFollow { handle: attacker, element: GATHER });

        let ball = self.file_part(f, h, 4, 0x1000_6324, 0x18, None);
        let sounds = self.file_sounds(f, BALL_SOUNDS);
        f.parts[ball].offset = from;
        f.parts[ball].turn[1] = yaw;
        f.parts[ball].sounds = Some(sounds);
        // 10002c20: its step along its own way.
        let d: [f32; 3] = std::array::from_fn(|c| to[c] - from[c]);
        let (up, about) = way(d);
        let step = apply4(&rot_y(&rot_x(&IDENTITY, up), about), [0.0, 0.0, -SPEED, 0.0]);
        f.tasks.add(0, Job::MeteorBall);

        let i = self.file_part(f, h, 3, 0x1000_6320, 0x2d, None);
        f.parts[i].offset = from;
        f.parts[i].turn[1] = yaw;

        // The frame it lands on.
        let away = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        let lands = 0x2c - (away / -SPEED) as i32;
        let back = if yaw + PI > PI { yaw + PI - std::f32::consts::TAU } else { yaw + PI };
        let i = self.file_part(f, h, 1, 0x1000_6324, lands, Some((0, Callback::AllHits)));
        let sounds = self.file_sounds(f, BURST_SOUNDS);
        f.parts[i].offset = to;
        f.parts[i].turn[1] = back;
        f.parts[i].origin[2] = -6.0;
        f.parts[i].sounds = Some(sounds);
        let i = self.file_part(f, h, 0, 0x1000_6328, lands + 2, None);
        f.parts[i].offset = to;
        f.parts[i].origin[2] = -6.0;
        f.parts[i].turn[1] = back;

        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        self.add_light(t, 0.5, 1.0, 0x10, lands + 0xc);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.pad_shakes = vec![(0x18, 0), (lands, 1)];
        od.motions = motions(t, MOTIONS);
        t.frame.tasks.add(1, Job::SpriteParams);
        od.sprites = Some(SpritePool::with_size(SPARKS));
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::PlainEnd);
        od.meteor = Some(Box::new(MeteorStrike { ball, to, step, wait: 0x2d, there: false }));
    }

    /// 10002e30: the ball's frame.
    pub(super) fn meteor_ball(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(m) = od.meteor.as_deref_mut() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let mut end = TaskEnd::Keep;
        if m.wait > 0 {
            m.wait -= 1;
        } else {
            let at = t.frame.parts[m.ball].offset;
            let next = if m.wait == 0 { at } else { std::array::from_fn(|c| at[c] + m.step[c]) };
            let d: [f32; 3] = std::array::from_fn(|c| next[c] - m.to[c]);
            let away = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
            if away <= SPEED {
                t.frame.parts[m.ball].offset = m.to;
                self.free_sdk_part(&mut t.frame, h, m.ball);
                m.there = true;
                end = TaskEnd::Free;
            } else {
                m.wait = -1;
                t.frame.parts[m.ball].offset = next;
                if let Some(mut pool) = od.sprites.take() {
                    self.shed_sparks(&mut pool, next, h);
                    od.sprites = Some(pool);
                }
            }
        }
        t.overdrive = Some(od);
        end
    }

    /// 10001cf0: four sparks about the ball, shrinking to nothing in 16 frames.
    fn shed_sparks(&mut self, pool: &mut SpritePool, at: [f32; 4], h: &mut Host) {
        let shape = self.space.u32(self.space.u32(self.group + 0x18) + 0xc);
        for _ in 0..4 {
            let Some(i) = pool.take() else { return };
            let mut s = pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = at;
            for c in 0..3 {
                s.position[c] += self.reel_random(h, 4.0);
            }
            s.velocity = std::array::from_fn(|_| self.reel_random(h, 0.5));
            s.angle = self.reel_random(h, PI);
            s.acceleration = [0.0, -0.05, 0.0];
            s.damping = 1.0;
            s.scale = (self.reel_random(h, 0.2) + 1.0) * 0.06;
            s.grow_to = 0.0;
            s.grow_frames = 0x10;
            s.grown = 0;
            s.life = 0x10;
            s.fade_frames = 0;
            pool.sprites[i] = s;
        }
    }

    /// Whether the ball is there (10001bf0 ends only then).
    pub(super) fn meteor_there(&mut self, od: &OverdriveState) -> bool {
        od.meteor.as_deref().is_none_or(|m| m.there)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0305.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(305, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..5).all(|k| e.space.u32(records + 4 * k) != 0));
        assert_ne!(e.space.u32(e.space.u32(e.group + 0x18) + 0xc), 0);
        assert_eq!(
            [0x1000_6318, 0x1000_6324, 0x1000_6320, 0x1000_6328].map(|a| e.space.f32(a)),
            [0.03, 0.1, 0.08, 0.25]
        );
        assert_eq!([0, 4, 8, 12].map(|o| e.space.u32(MOTIONS + o) as i32), [0xb0, -2, -1, -1]);
        assert_eq!([BALL_SOUNDS, BURST_SOUNDS].map(|a| e.space.u32(a)), [2, 2]);
    }
}
