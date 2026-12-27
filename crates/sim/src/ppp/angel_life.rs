//! 0205: Auto-Life in the last battles (the scripts put it in 0114's place): the scene goes dark, an angel stands in the air before
//! the one it is for, sinks to it among sparkles and fades away; then Auto-Life's own lights.
//!
//! Decompile: work/decomp/magic0205.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{MotionSeq, OverdriveState, turned};
use super::relocate;
use super::sdk::{SoundSeq, TaskEnd};
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, Mat, rot_y};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngelJob {
    /// 10001610 (kind 1): the angel, the parts begun.
    Angel,
    /// 100015c0, 10001400 (kind 2): the parts, the end.
    Parts,
}

/// The angel's model and its motions.
const MODEL: u16 = 0x3014;
const MOTIONS: u32 = 0x1000_7570;
/// The parts: record, size, how far over the place, the frames before it, its sounds. The first two at the angel's place, the third at
/// the one it is for: as it begins the hits land.
const HALO: (u32, f32, f32, i32, u32) = (2, 0.035, 70.0, 0, 0x1000_7080);
const UNDER: (u32, f32, f32, i32, u32) = (0, 0.03, 1.5, 0x7d, 0x1000_75c0);
const LIFE: (u32, f32, f32, i32, u32) = (1, 0.5, 1.0, 0xbd, 0x1000_7068);
/// How far over the target the angel comes to, and how much higher it begins.
const OVER: f32 = 20.0;
const HIGHER: f32 = 50.0;
/// The frames it stands, sinks, stays, and fades in; the sparkles' pool.
const STANDS: i32 = 0x2d;
const SINKS: i32 = 0x50;
const STAYS: i32 = 0x46;
const FADES: i32 = 0x18;
const SPARKLES: usize = 0x100;
/// How dark the scene is meanwhile, the frames it takes, those before it is light again; the frames after the end.
const DARK: f32 = 0.3;
const DARKENS: i32 = 0x1e;
const LIGHT_LATER: i32 = 10;
const AFTER: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Does {
    #[default]
    Comes,
    Sinks,
    Stays,
    Fades,
    Gone,
}

/// 0205's state: the angel's body, its size and turn, where it comes to; how high it is; what it does and the frames left of it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AngelLife {
    body: u32,
    stand: Mat,
    to: [f32; 4],
    y: f32,
    does: Does,
    stands: i32,
    left: i32,
    /// The light on its way back, and the frames until the effect says it is over.
    light: Option<usize>,
    after: Option<i32>,
}

/// How high it is with this part of the way left: from `HIGHER` over `to`, slower and slower.
fn height(left: f32, to: f32) -> f32 {
    let gone = 1.0 - left;
    gone * left * gone * 3.0 * to
        + gone * gone * gone * to
        + left * left * gone * 3.0 * (to - 5.0)
        + left * left * left * (to - HIGHER)
}

impl Effect {
    /// 10001430.
    pub(super) fn angel_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        od.angel = Some(AngelLife::default());
        od.sprites = Some(SpritePool::with_size(SPARKLES));
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(1, Job::Angel(AngelJob::Angel));
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::Angel(AngelJob::Parts));
    }

    pub(super) fn angel_job(&mut self, t: &mut Toolkit, h: &mut Host, job: AngelJob) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut s) = od.angel.take() else { return TaskEnd::Free };
        match job {
            AngelJob::Angel => {
                self.angel_step(t, &mut od, &mut s, h);
                self.step_motions(t, &mut od, h);
                od.angel = Some(s);
                t.overdrive = Some(od);
            }
            AngelJob::Parts => {
                od.angel = Some(s);
                t.overdrive = Some(od);
                self.angel_parts(t, h);
            }
        }
        TaskEnd::Keep
    }

    /// The parts; once none is left, the angel is gone and it is light again, three frames more.
    fn angel_parts(&mut self, t: &mut Toolkit, h: &mut Host) {
        let after = t.overdrive.as_ref().and_then(|od| od.angel).and_then(|s| s.after);
        let next = match after {
            Some(n) => {
                if n < 1
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                Some(n - 1)
            }
            None => {
                let none = self.toolkit_parts(t, h);
                let light = t.overdrive.as_ref().and_then(|od| od.angel).and_then(|s| s.light);
                let over = none && light.is_some_and(|n| t.lights[n].left < 1);
                if over && let Some(pool) = t.overdrive.as_ref().and_then(|od| od.sprites.as_ref()) {
                    self.release_sprite_pool(pool);
                }
                over.then_some(AFTER)
            }
        };
        if let Some(s) = t.overdrive.as_mut().and_then(|od| od.angel.as_mut()) {
            s.after = next;
        }
    }

    fn angel_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut AngelLife, h: &mut Host) {
        if s.does == Does::Comes {
            self.angel_comes(t, od, s, h);
        }
        match s.does {
            Does::Sinks => {
                if s.left < 1 {
                    (s.does, s.left) = (Does::Stays, STAYS);
                } else if s.stands < 1 {
                    s.left -= 1;
                    s.y = height(s.left as f32 / SINKS as f32, s.to[1]);
                } else {
                    s.stands -= 1;
                }
            }
            Does::Stays => {
                s.left -= 1;
                if s.left < 1 {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.chr_transparency(s.body, 0.0, FADES);
                    }
                    (s.does, s.left) = (Does::Fades, FADES + 1);
                }
            }
            Does::Fades => {
                s.left -= 1;
                if s.left < 1 {
                    od.motions.done = true;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.free_effect_body(std::mem::take(&mut s.body));
                    }
                    self.add_light(t, DARK, 1.0, DARKENS, LIGHT_LATER);
                    s.light = Some(t.lights.len() - 1);
                    s.does = Does::Gone;
                }
            }
            Does::Comes | Does::Gone => {}
        }
        if s.does != Does::Gone {
            self.angel_sparkles(od, s, h);
            s.stand[12..16].copy_from_slice(&[s.to[0], s.y, s.to[2], s.to[3]]);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_org(s.body, Some(s.stand));
            }
        }
    }

    /// 10001a80, and the parts begun with it.
    fn angel_comes(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut AngelLife, h: &mut Host) {
        let target = t.frame.targets.handle(0);
        let Some(api) = h.api.as_deref_mut() else { return };
        s.body = api.effect_body(MODEL);
        // (Turned to the one it is for.)
        let turn = turned(api.chr_facing(target)) + PI;
        let turn = if PI < turn { turn - 2.0 * PI } else { turn };
        let at = api.chr_position(target);
        s.to = [at[0], at[1] - OVER, at[2], 1.0];
        s.y = s.to[1] - HIGHER;
        let size = api.data_scale(s.body) * 0.001;
        let scale = api.chr_scale(s.body, 0, false);
        s.stand = IDENTITY;
        for (k, v) in scale.into_iter().enumerate() {
            s.stand[k * 5] = size * v;
        }
        s.stand = rot_y(&s.stand, turn);
        od.motions = MotionSeq {
            list: MOTIONS,
            target: -1,
            slot: t.frame.targets.attacker,
            handle: s.body,
            at: -1,
            wait: 1,
            mode: 2,
            ..MotionSeq::default()
        };
        self.add_light(t, 1.0, DARK, DARKENS, 0);
        let target = [at[0], at[1], at[2], 1.0];
        for (part, at) in [(HALO, s.to), (UNDER, s.to), (LIFE, target)] {
            let (record, size, over, delay, events) = part;
            let hits = (record == LIFE.0).then_some(Callback::AllHits);
            let mut p = self.start_sdk_part(h, record, size, 0, hits);
            p.delay = delay;
            p.offset = [at[0], at[1] - over, at[2], at[3]];
            p.turn[1] = turn;
            if record == UNDER.0 {
                p.origin[2] = -3.0;
            }
            t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() });
            p.sounds = Some(t.frame.sounds.len() - 1);
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        (s.does, s.left, s.stands) = (Does::Sinks, SINKS, STANDS);
    }

    /// 10001d10: a sparkle about the angel.
    fn angel_sparkles(&mut self, od: &mut OverdriveState, s: &AngelLife, h: &mut Host) {
        let Some((pool, i)) = od.sprites.as_mut().and_then(|p| p.take().map(|i| (p, i))) else { return };
        let tiny = f32::from_bits(0x3a83_126f);
        let at = [s.to[0], s.y, s.to[2]].map(|v| v + self.reel_random(h, 4.0));
        let velocity = [self.reel_random(h, tiny), -self.reel_unit(h, tiny), self.reel_random(h, tiny)];
        let pull = self.reel_random(h, f32::from_bits(0x3ba3_d70a)) - 0.01;
        let scale = (self.reel_random(h, 0.3) + 0.7) * 0.01;
        let p = &mut pool.sprites[i];
        p.shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        p.animating = true;
        p.frame = -1;
        p.frame_time = 0x200;
        p.position = [at[0], at[1], at[2], s.to[3]];
        p.velocity = velocity;
        p.angle = 0.0;
        p.acceleration = [0.0, pull, 0.0];
        p.damping = 1.0;
        p.scale = scale;
        p.grow_to = 0.5;
        (p.grow_frames, p.grown) = (0x18, 0);
        p.life = 0x18;
        p.fade_frames = 0x18;
        p.colour_to[3] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0205.dll")).unwrap();
        let e = Effect::load(205, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for part in [HALO, UNDER, LIFE] {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + part.0 * 4), 0, "record {}", part.0);
            assert_eq!(e.space.u32(part.4), 2, "a sound that follows its part");
        }
        assert!(0 < e.space.u16(relocate::oef2_get(&e.space, e.layout.oef2, 9, 0) + 6) as i16);
    }

    #[test]
    fn it_sinks_from_above_to_its_place() {
        assert_eq!(height(1.0, -20.0), -70.0);
        assert_eq!(height(0.0, -20.0), -20.0);
        assert!(height(0.5, -20.0) < -20.0);
    }
}
