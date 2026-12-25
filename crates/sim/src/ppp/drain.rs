//! Drain (0132 and 0133) and Osmose (0134 and 0135), with the items that cast them: a part on the target with its hits, a
//! streak that comes over to the attacker along a wide bend with puffs about it, and there a burst of sprites and a part
//! with the attacker's own hits (what it gains), both by how much that is. Decompile: work/decomp/magic0132 to 0135.
//! Drain Fury (0347) and Osmose Fury (0491): the same for every hit, 25 frames apart.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, Trail, turned};
use super::sdk::TaskEnd;
use super::timeline::SpritePool;
use super::{RenderCall, relocate};
use crate::chr::elements::{IDENTITY, apply4, rot_y};

/// The puffs' and the burst's sprites, and those of the streak's trail (their render entries past the pool's).
const SPRITES: usize = 0x200;
const TRAIL: u32 = 0x80;
/// The streak's size; the way it goes in a frame.
const WIDTH: f32 = 0.03;
const STEP: f32 = f32::from_bits(0x3daa_aaab);
const FRAMES: i32 = 0xc;

/// What the files differ in.
struct DrainFile {
    /// The parts' records: on the target, on the attacker for a small gain, and for more.
    taken: u32,
    small: u32,
    more: u32,
    scale: u32,
    sounds: u32,
    /// The trail's sprite in the file's list.
    streak: u32,
    /// The gain is of MP, the damage's second sum.
    mp: bool,
    /// The puffs rise.
    rising: bool,
    /// A Fury: a streak for every hit, the attacker's closing motions at this list, and a gain weighed in all.
    fury: Option<u32>,
}

fn file(magic: u32) -> DrainFile {
    let base = DrainFile {
        taken: 0,
        small: 2,
        more: 1,
        scale: 0x1000_6264,
        sounds: 0x1000_74f0,
        streak: 8,
        mp: false,
        rising: false,
        fury: None,
    };
    match magic {
        132 => base,
        133 => DrainFile { taken: 1, small: 0, more: 2, sounds: 0x1000_7568, rising: true, ..base },
        347 => DrainFile { sounds: 0x1000_7528, fury: Some(0x1000_7540), ..base },
        134 => DrainFile {
            small: 1,
            more: 2,
            scale: 0x1000_628c,
            sounds: 0x1000_7568,
            streak: 4,
            mp: true,
            ..base
        },
        491 => DrainFile {
            small: 1,
            more: 2,
            scale: 0x1000_628c,
            sounds: 0x1000_75a0,
            streak: 4,
            mp: true,
            fury: Some(0x1000_75b8),
            ..base
        },
        _ => DrainFile {
            small: 1,
            more: 2,
            scale: 0x1000_6298,
            sounds: 0x1000_7608,
            streak: 4,
            mp: true,
            rising: true,
            ..base
        },
    }
}

/// The streak on its way.
#[derive(Debug, Clone, PartialEq)]
pub struct Drain {
    /// The target it comes from.
    target: usize,
    /// The frames before the part on the target, then before the streak starts, then until it is there.
    wait: i32,
    start: i32,
    left: i32,
    /// The bend's four points and how far along it the streak is.
    points: [[f32; 4]; 4],
    along: f32,
    trail: Trail,
}

/// How strong a gain is: under 100 a hit, under 500, or more. (Damage is positive, a gain below 0.)
fn strength(sum: i32, hits: i32) -> usize {
    if sum > 0 || hits < 1 {
        return 0;
    }
    match -(sum / hits) {
        500.. => 2,
        100.. => 1,
        _ => 0,
    }
}

/// The point `t` along the bend.
fn bend(p: &[[f32; 4]; 4], t: f32) -> [f32; 4] {
    let r = 1.0 - t;
    let mut o = [1.0; 4];
    for c in 0..3 {
        o[c] =
            r * t * r * 3.0 * p[1][c] + r * r * r * p[0][c] + t * t * r * 3.0 * p[2][c] + t * t * t * p[3][c];
    }
    o
}

impl Effect {
    /// 100013e0 (0133: 10003c90, 0135: 10003d90).
    pub(super) fn drain_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        if t.frame.targets.slots.is_empty() {
            return;
        }
        let list = self.space.u32(self.group + 0x18);
        let f = file(self.magic);
        od.sprites = Some(SpritePool::with_size(SPRITES));
        let streak = |target: usize, wait: i32| Drain {
            target,
            wait,
            start: 0,
            left: FRAMES,
            points: [[0.0; 4]; 4],
            along: 0.0,
            trail: Trail {
                shape: self.space.u32(list + 4 * f.streak),
                animating: true,
                frame: -1,
                frame_time: 0x200,
                places: vec![[0.0; 4]; 32],
                known: 32,
                colour_from: [0x40; 4],
                colour_to: [0; 4],
                width_from: 1.0,
                width_to: 1.0,
                spacing: 0.5,
                head: 0,
                count: TRAIL as i32,
            },
        };
        let mut back = 0x36;
        if let Some(motions) = f.fury {
            let order =
                h.api.as_deref().map_or_else(Vec::new, |api| api.drain_order(t.frame.targets.attacker));
            let mut wait = 1;
            for slot in order {
                let target = t.frame.targets.slots.iter().position(|&s| s == slot).unwrap_or(0);
                od.drains.push(streak(target, wait));
                t.frame.tasks.add(0, Job::Drain(od.drains.len() - 1));
                wait += 0x19;
            }
            self.close_after(t, motions, wait - 0x19);
            back = wait + 0x14;
        } else {
            od.drains.push(streak(0, 1));
            t.frame.tasks.add(0, Job::Drain(0));
        }
        self.dim_scene(t, h, [0.5; 3], back);
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::DrainEnd);
    }

    /// 10002210 (0133: 10004ac0, 0135: 10004bc0).
    pub(super) fn drain_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let (Some(mut d), Some(mut pool)) = (od.drains.get(n).cloned(), od.sprites.take()) else {
            return TaskEnd::Free;
        };
        let first = SPRITES as u32 + n as u32 * TRAIL;
        let end = self.drain_frame(t, h, &mut d, &mut pool, first);
        if let Some(od) = t.overdrive.as_mut() {
            od.drains[n] = d;
            od.sprites = Some(pool);
        }
        end
    }

    fn drain_frame(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        d: &mut Drain,
        pool: &mut SpritePool,
        first: u32,
    ) -> TaskEnd {
        if d.wait > 0 {
            d.wait -= 1;
            if d.wait == 0 {
                self.drain_take(t, h, d);
            }
            return TaskEnd::Keep;
        }
        if d.start > 0 {
            d.start -= 1;
            return TaskEnd::Keep;
        }
        d.along = (d.along + STEP).min(1.0);
        let at = bend(&d.points, d.along);
        if d.left == 0 {
            if d.trail.count < 1 {
                return TaskEnd::Free;
            }
            d.trail.count /= 2;
        } else {
            d.left -= 1;
            if d.left == 0 {
                self.drain_gain(t, h, pool);
            }
            self.drain_puffs(h, pool, at);
        }
        self.draw_trail_back(&mut d.trail, WIDTH, first, pool.param_flags, at, h);
        TaskEnd::Keep
    }

    /// 10001980 (0133: 10004230, 0135: 10004330): the part on the target, its hits on the frame 0x10, and the bend from
    /// there: out by up to 40 to a side and up to 20 down a third of the way, as far the other way at two thirds.
    fn drain_take(&mut self, t: &mut Toolkit, h: &mut Host, d: &mut Drain) {
        let f = file(self.magic);
        let (target, attacker) = (t.frame.targets.handle(d.target as i32), t.frame.targets.attacker_handle);
        let Some(api) = h.api.as_deref() else { return };
        let point = |handle: u32| {
            let p = api.chr_point(handle, 0x11);
            [p[0], p[1], p[2], 1.0]
        };
        let (from, to) = (point(target), point(attacker));
        let (yaw, ground) = (turned(api.chr_facing(t.frame.targets.handle(0))), api.chr_ground(target));
        let scale = self.file_f32(f.scale);
        let mut p = self.start_sdk_part(h, f.taken, scale, 0x10, Some(Callback::TargetHits));
        p.offset = from;
        p.turn[1] = yaw;
        p.value = u32::from(t.frame.targets.slots[d.target]);
        p.sounds = Some(self.file_sounds(&mut t.frame, f.sounds));
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);

        let third: [f32; 3] = std::array::from_fn(|c| (to[c] - from[c]) / 3.0);
        let off = [self.reel_random(h, 40.0), self.reel_unit(h, 20.0), 0.0, 1.0];
        let way = turned(f64::from(to[2] - from[2]).atan2(f64::from(to[0] - from[0])) as f32);
        let off = apply4(&rot_y(&IDENTITY, way), off);
        let (mut near, mut far) = ([1.0f32; 4], [1.0f32; 4]);
        for c in 0..3 {
            near[c] = from[c] + third[c] + off[c];
            far[c] = (third[c] * 2.0 + from[c]) - off[c];
        }
        if ground < near[1] {
            near[1] = ground - 1.0;
        }
        d.points = [from, near, far, to];
        d.along = 0.0;
        d.left = FRAMES;
        d.start = 0x10;
        d.trail.places = vec![from; 32];
    }

    /// Six puffs about the streak.
    fn drain_puffs(&mut self, h: &mut Host, pool: &mut SpritePool, at: [f32; 4]) {
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 1);
        let rising = file(self.magic).rising;
        for _ in 0..6 {
            let Some(i) = pool.take() else { return };
            let x = (random_one(h) - 1.5) * 0.5;
            let y = random_one(h);
            let y = if rising { (y - 1.0) * 0.4 } else { (y - 1.5) * 0.5 };
            let z = (random_one(h) - 1.5) * 0.5;
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = at;
            s.velocity = [x, y, z];
            s.angle = 0.0;
            s.acceleration = [0.0, if rising { -0.02 } else { 0.0 }, 0.0];
            s.scale = 0.015;
            s.life = 0x20;
            s.fade_frames = 0x20;
            s.colour_to[3] = 0;
        }
    }

    /// 10001ec0 (0133: 10004770, 0135: 10004870): the part on the attacker with its own hits, and sprites flung off it
    /// that rise, four more each frame.
    fn drain_gain(&mut self, t: &mut Toolkit, h: &mut Host, pool: &mut SpritePool) {
        let f = file(self.magic);
        let (attacker, handle) = (t.frame.targets.attacker, t.frame.targets.attacker_handle);
        let Some(api) = h.api.as_deref() else { return };
        let info = api.damage_info(attacker, attacker);
        let hits = if f.fury.is_some() { 1 } else { t.frame.targets.total_hits };
        let strong = strength(info[if f.mp { 2 } else { 1 }], hits);
        let p = api.chr_point(handle, 0x11);
        let at = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(handle));
        log::trace!("effect {}: the attacker gains {info:?}, strength {strong}", self.magic);
        let scale = self.file_f32(f.scale);
        let record = if strong == 0 { f.small } else { f.more };
        let mut p = self.start_sdk_part(h, record, scale, 0, Some(Callback::TargetHits));
        p.offset = at;
        p.turn[1] = yaw;
        p.value = u32::from(attacker);
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);

        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        for k in 0..[0x18, 0x20, 0x40][strong] {
            let Some(i) = pool.take() else { return };
            let way: [f32; 3] = std::array::from_fn(|_| random_one(h) - 1.5);
            let way = super::rcef::vu0_normalize([way[0], way[1], way[2], 1.0]);
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [way[0] * 6.0 + at[0], way[1] * 6.0 + at[1], way[2] * 6.0 + at[2], 1.0];
            s.velocity = [way[0] * 0.01, way[1] * 0.01, way[2] * 0.01];
            s.angle = 0.0;
            s.acceleration = [0.0, -0.01, 0.0];
            s.scale = 0.06;
            s.life = -1;
            s.fade_frames = 0;
            s.delay = k / 4 + 1;
        }
    }

    /// 10001930 (0133: 100041e0, 0135: 100042e0): the parts; with none left, the light back and no sprite living, every
    /// sprite given back and the end.
    pub(super) fn drain_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let mut motions = std::mem::take(&mut t.motions);
        let moved = file(self.magic).fury.is_none() || self.step_motion_list(t, &mut motions, h);
        t.motions = motions;
        let Some(od) = t.overdrive.as_ref() else { return true };
        let Some(pool) = od.sprites.as_ref() else { return true };
        if !none || !moved || t.lights.last().is_some_and(|l| l.left > 0) || pool.live != 0 {
            return false;
        }
        self.release_sprite_pool(pool);
        for (n, d) in od.drains.iter().enumerate() {
            for i in 0..TRAIL {
                let index = SPRITES as u32 + n as u32 * TRAIL + i;
                self.render.push(RenderCall::SpriteRelease { index, shape: d.trail.shape });
            }
        }
        true
    }
}

/// 0x4cc: a float in [1, 2) from the master generator.
pub(super) fn random_one(h: &mut Host) -> f32 {
    let r = h.api.as_deref_mut().map_or(0, |x| x.effect_random());
    f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gain_is_weighed_by_the_hit() {
        assert_eq!(strength(300, 1), 0);
        assert_eq!(strength(-99, 1), 0);
        assert_eq!(strength(-100, 1), 1);
        assert_eq!(strength(-999, 2), 1);
        assert_eq!(strength(-1000, 2), 2);
        assert_eq!(strength(-1000, 0), 0);
    }

    #[test]
    fn the_bend_runs_from_end_to_end() {
        let p = [[1.0, 2.0, 3.0, 1.0], [9.0; 4], [-9.0; 4], [4.0, 5.0, 6.0, 1.0]];
        assert_eq!(bend(&p, 0.0), p[0]);
        assert_eq!(bend(&p, 1.0), p[3]);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [132, 133, 134, 135, 347, 491] {
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let f = file(magic);
            assert_eq!(e.space.f32(f.scale), 0.06, "{magic}");
            let records = e.space.u32(e.group + 0x10);
            for k in [f.taken, f.small, f.more] {
                assert_ne!(e.space.u32(records + 4 * k), 0, "{magic}: record {k}");
            }
            let streak = e.space.u32(e.space.u32(e.group + 0x18) + 4 * f.streak);
            for shape in [streak, 0, 1]
                .iter()
                .enumerate()
                .map(|(n, &v)| if n == 0 { v } else { relocate::oef2_get(&e.space, e.layout.oef2, 9, v) })
            {
                assert!((1..64).contains(&e.space.u16(shape + 6)), "{magic}: a shape");
            }
            // A sound at once, looped by the caller's place, then the list's end.
            assert_eq!(e.space.u32(f.sounds + 12), 5, "{magic}: sounds");
        }
    }
}
