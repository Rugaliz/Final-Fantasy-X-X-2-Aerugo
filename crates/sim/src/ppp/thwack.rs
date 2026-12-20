//! The Chocobo Eater's two Thwacks (0250 and 0251, the Mi'ihen Highroad): it runs into its targets. 0250 knocks each back
//! to its side's next row, every row moved, and goes back to its own place; 0251 knocks them off the road, turning over as
//! they go. Decompiles: work/decomp/magic0250, magic0251.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::lunge::along_curve;
use super::overdrives::{MotionSeq, OverdriveState, motion, sized_body_matrix, turned};
use super::relocate;
use super::sdk::TaskEnd;
use super::sins_pull::BlurRamp;
use super::timeline::{Sprite, SpritePool};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
use std::f32::consts::PI;

/// What differs between the two files.
struct Data {
    /// The scales of the dust where they stand and of a target's hit; how near its start the run's first middle lies.
    scales: [u32; 2],
    near: u32,
    /// The attacker's motions, the targets'; the sounds.
    motions: [u32; 2],
    sounds: u32,
    off_the_road: bool,
}

fn data(magic: u32) -> Data {
    if magic == 250 {
        Data {
            scales: [0x1000_6248, 0x1000_6244],
            near: 0x1000_6238,
            motions: [0x1000_70ec, 0x1000_70dc],
            sounds: 0x1000_7114,
            off_the_road: false,
        }
    } else {
        Data {
            scales: [0x1000_724c, 0x1000_7248],
            near: 0x1000_723c,
            motions: [0x1000_80ec, 0x1000_80dc],
            sounds: 0x1000_8124,
            off_the_road: true,
        }
    }
}
/// The first middles of 0250's knocks and of its way back.
const KNOCK_NEAR: u32 = 0x1000_624c;
const BACK_NEAR: u32 = 0x1000_6240;

/// The frame the targets are hit on, and the last of the run's frames, in which it raises dust.
const HIT: i32 = 0x25;
const DUST: i32 = 0x13;
const POOL: usize = 0x80;

/// What a body on its way raises.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Raises {
    Nothing,
    Dust,
    Puffs,
}

/// A body pushed along a curve (10002630's record).
#[derive(Debug, Clone, PartialEq)]
struct Push {
    slot: u8,
    from: [f32; 4],
    way: [f32; 3],
    middles: [f32; 3],
    wait: i32,
    left: i32,
    along: f32,
    step: f32,
    motions: MotionSeq,
    /// Its motions run while it waits too.
    moves_early: bool,
    raises: Raises,
    /// At its end the attacker goes back.
    back: bool,
    done: bool,
}

/// A target thrown off the road (100051d0's record).
#[derive(Debug, Clone, PartialEq)]
struct Thrown {
    k: usize,
    from: [f32; 4],
    /// The curve's second and third points from there, the last one under the third.
    out: [[f32; 3]; 3],
    turn: [f32; 3],
    spin: f32,
    wait: i32,
    left: i32,
    along: f32,
    motions: MotionSeq,
    done: bool,
}

/// What the two keep beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Thwack {
    pushes: Vec<Push>,
    thrown: Vec<Thrown>,
    chips: SpritePool,
}

impl Push {
    fn new(slot: u8, from: [f32; 4], to: [f32; 4], middles: [f32; 3], frames: i32) -> Push {
        Push {
            slot,
            from,
            way: std::array::from_fn(|c| to[c] - from[c]),
            middles,
            wait: 0,
            left: frames,
            along: 0.0,
            step: 1.0 / frames as f32,
            motions: MotionSeq { done: true, ..MotionSeq::default() },
            moves_early: false,
            raises: Raises::Nothing,
            back: false,
            done: false,
        }
    }
}

impl Effect {
    /// A puff's scale: up to 1.4 times `k`.
    fn puff_scale(&mut self, h: &mut Host, k: f32) -> f32 {
        (self.reel_unit(h, 0.4) + 1.0) * k
    }

    /// 10004260 (0250), 10004470 (0251).
    pub(super) fn thwack_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let data = data(self.magic);
        let targets = t.frame.targets.clone();
        let n = targets.slots.len();
        let Some(api) = h.api.as_deref_mut() else { return };
        let mut sum = [0.0f32; 3];
        for k in 0..n {
            let p = api.chr_position(targets.handle(k as i32));
            (0..3).for_each(|c| sum[c] += p[c]);
        }
        let middle = [sum[0] / n as f32, sum[1] / n as f32, sum[2] / n as f32, 1.0];
        let yaw = turned(api.chr_facing(targets.attacker_handle));
        let from = api.home_place_now(targets.attacker);
        let scale = self.file_f32(data.scales[0]);
        let mut p = self.start_sdk_part(h, 1, scale, 0, None);
        p.delay = 0x1d;
        p.offset = [middle[0], middle[1] - 4.0, middle[2], 1.0];
        p.turn[1] = yaw;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        let near = self.file_f32(data.near);
        let run = Push {
            wait: 0xe,
            raises: Raises::Dust,
            back: !data.off_the_road,
            ..Push::new(
                targets.attacker,
                from,
                middle,
                [near, f32::from_bits(0x3cf5_c28f), f32::from_bits(0x3f7d_70a4)],
                0x1e,
            )
        };
        let mut thwack = Thwack { pushes: vec![run], thrown: Vec::new(), chips: SpritePool::with_size(POOL) };
        if data.off_the_road {
            // (The attacker's motions go with its run.)
            thwack.pushes[0].motions = motion(t, data.motions[0], 0);
            thwack.pushes[0].moves_early = true;
            od.motions = MotionSeq { done: true, ..MotionSeq::default() };
        } else {
            od.motions = motion(t, data.motions[0], 0);
            if let Some(api) = h.api.as_deref_mut() {
                api.step_back_rows();
            }
        }
        for k in 0..n {
            let (slot, handle) = (targets.slots[k], targets.handle(k as i32));
            let Some(api) = h.api.as_deref() else { return };
            let p = api.chr_position(handle);
            let up = api.chr_point(handle, 6)[1];
            let facing = turned(api.chr_facing(handle));
            let (now, to) = (api.home_place_now(slot), api.home_place(slot));
            let scale = self.file_f32(data.scales[1]);
            // (Each lands every target's hits, with flag 2.)
            let mut part = self.start_sdk_part(h, 0, scale, 0, Some(Callback::AllHitsPushed));
            part.delay = HIT;
            part.offset = [p[0], up, p[2], 1.0];
            part.turn[1] = facing;
            t.frame.parts.push(part);
            t.frame.list_part(t.frame.parts.len() - 1);
            let motions = MotionSeq { target: k as i32, slot, handle, ..motion(t, data.motions[1], 0) };
            if !data.off_the_road {
                let middles = [self.file_f32(KNOCK_NEAR), f32::from_bits(0x3f99_999a), 1.0];
                thwack.pushes.push(Push {
                    wait: HIT,
                    motions,
                    raises: Raises::Puffs,
                    ..Push::new(slot, now, to, middles, 0x10)
                });
                continue;
            }
            if let Some(api) = h.api.as_deref_mut() {
                api.hold_body(slot, true);
            }
            let aside = self.reel_random(h, 20.0);
            let far = self.reel_unit(h, 30.0) + 60.0;
            let round = rot_y(&rot_x(&IDENTITY, 0.0), facing);
            let way = |z: f32| {
                let o = apply4(&round, [aside, 0.0, z, 1.0]);
                [o[0], o[1], o[2]]
            };
            let mut out = [way(far), way(far * 0.6 + far), way(far * 0.6 + far)];
            out[0][1] -= self.reel_random(h, 20.0) + 90.0;
            out[2][1] += 400.0;
            let spin = self.reel_unit(h, 1.0) * f32::from_bits(0xbe32_b8c3) - f32::from_bits(0x3dd6_7750);
            thwack.thrown.push(Thrown {
                k,
                from: [p[0], p[1], p[2], 1.0],
                out,
                turn: [0.0, facing, 0.0],
                spin,
                wait: HIT,
                left: 0x32,
                along: 0.0,
                motions,
                done: false,
            });
        }
        for k in 0..thwack.pushes.len() {
            t.frame.tasks.add(1, Job::ThwackPush(k));
        }
        for k in 0..thwack.thrown.len() {
            t.frame.tasks.add(0, Job::ThwackThrown(k));
        }
        let sounds = self.file_sounds(&mut t.frame, data.sounds);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.sprites = Some(SpritePool::with_size(POOL));
        od.thwack = Some(Box::new(thwack));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(0, Job::ThwackChips);
        if data.off_the_road {
            Self::add_blur(
                t,
                od,
                BlurRamp { from: 0x3c, to: 0, delay: HIT, left: 0x3c, frames: 0x3c, flags: 0 },
            );
        }
        t.frame.tasks.add(2, Job::ThwackEnd);
    }

    /// A body's own motions, as the attacker's are stepped.
    fn step_own_motions(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        own: &mut MotionSeq,
    ) -> bool {
        std::mem::swap(&mut od.motions, own);
        let done = self.step_motions(t, od, h);
        std::mem::swap(&mut od.motions, own);
        done
    }

    /// 10002630.
    pub(super) fn thwack_push(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut all) = od.thwack.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let mut p = all.pushes[n].clone();
        if p.wait > 0 {
            if p.moves_early {
                self.step_own_motions(t, &mut od, h, &mut p.motions);
            }
            p.wait -= 1;
        } else {
            if p.left > 0 {
                p.left -= 1;
            }
            let mut place = [p.from[0] + p.way[0], p.from[1] + p.way[1], p.from[2] + p.way[2], 1.0];
            if p.left > 0 {
                p.along += p.step;
                for c in 0..3 {
                    place[c] = p.from[c] + along_curve(p.way[c], p.middles, p.along);
                }
            }
            if let Some(api) = h.api.as_deref_mut() {
                api.set_place(p.slot, place);
            }
            if p.left >= 0 {
                match p.raises {
                    Raises::Dust if p.left < DUST => self.thwack_dust(&mut od, &mut all, h, p.slot, place),
                    Raises::Puffs if p.left & 1 == 0 => self.thwack_puff(&mut od, h, place),
                    _ => {}
                }
                if p.left == 0 {
                    if p.back
                        && let Some(api) = h.api.as_deref()
                    {
                        // 100052c0: back to its own place.
                        let near = self.file_f32(BACK_NEAR);
                        let to = api.home_place(p.slot);
                        all.pushes.push(Push {
                            wait: 0x13,
                            ..Push::new(p.slot, api.home_place_now(p.slot), to, [near, 0.5, 0.75], 0xc)
                        });
                        t.frame.tasks.add(1, Job::ThwackPush(all.pushes.len() - 1));
                    }
                    p.left = -1;
                }
            }
            let moved = self.step_own_motions(t, &mut od, h, &mut p.motions);
            p.done = p.left < 1 && moved;
        }
        let done = p.done;
        all.pushes[n] = p;
        od.thwack = Some(all);
        t.overdrive = Some(od);
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 100049c0: a puff where a knocked body is.
    fn thwack_puff(&mut self, od: &mut OverdriveState, h: &mut Host, at: [f32; 4]) {
        let Some(mut pool) = od.sprites.take() else { return };
        if let Some(i) = pool.take() {
            let shape = self.space.u32(self.space.u32(self.group + 0x18) + 0xc);
            let angle = self.reel_random(h, PI);
            let scale = self.puff_scale(h, 0.3);
            puff(
                &mut pool.sprites[i],
                shape,
                [at[0], at[1] - 4.0, at[2], 1.0],
                [0.0, -0.2, 0.0],
                angle,
                scale,
            );
            let s = &mut pool.sprites[i];
            (s.life, s.fade_frames, s.faded) = (0x10, 8, -8);
            s.colour_from[3] = 0x40;
        }
        od.sprites = Some(pool);
    }

    /// 10004af0: three puffs about the running body, four chips falling behind it, three streaks of dust.
    fn thwack_dust(
        &mut self,
        od: &mut OverdriveState,
        all: &mut Thwack,
        h: &mut Host,
        slot: u8,
        at: [f32; 4],
    ) {
        let facing = turned(h.api.as_deref().and_then(|a| a.facing(slot)).unwrap_or(0.0));
        let round = rot_y(&rot_x(&IDENTITY, 0.0), facing);
        let about = |e: &mut Effect, h: &mut Host, wide: f32, behind: f32| {
            let x = e.reel_random(h, wide);
            let z = e.reel_random(h, 5.0) - behind;
            let o = apply4(&round, [x, 0.0, z, 1.0]);
            [at[0] + o[0], at[1] - 4.0, at[2] + o[2], 1.0]
        };
        let Some(mut pool) = od.sprites.take() else { return };
        let shape = |e: &Effect, n: u32| relocate::oef2_get(&e.space, e.layout.oef2, 9, n);
        'all: {
            for _ in 0..3 {
                let Some(i) = pool.take() else { break 'all };
                let place = about(self, h, 25.0, 0.0);
                let angle = self.reel_random(h, PI);
                let scale = self.puff_scale(h, 0.6);
                puff(&mut pool.sprites[i], shape(self, 0), place, [0.0, -0.2, 0.0], angle, scale);
                let s = &mut pool.sprites[i];
                (s.life, s.fade_frames, s.faded) = (0xc, 8, -4);
                s.colour_from[3] = 0x40;
            }
            for _ in 0..4 {
                let Some(i) = all.chips.take() else { break 'all };
                let place = about(self, h, 20.0, 10.0);
                let x = self.reel_random(h, 2.0);
                let z = self.reel_random(h, 2.0);
                let angle = self.reel_random(h, PI);
                let scale = self.puff_scale(h, 0.006);
                puff(&mut all.chips.sprites[i], shape(self, 1), place, [x, -5.0, z], angle, scale);
                let s = &mut all.chips.sprites[i];
                // (Its bounce off the attacker's height never comes in its six frames.)
                s.acceleration = [0.0, 1.0, 0.0];
                (s.life, s.fade_frames) = (6, 6);
            }
            for _ in 0..3 {
                let Some(i) = pool.take() else { break 'all };
                let place = about(self, h, 20.0, 10.0);
                let x = self.reel_random(h, 2.0);
                let z = self.reel_random(h, 2.0);
                let angle = self.reel_random(h, PI);
                let scale = self.puff_scale(h, 0.05);
                puff(&mut pool.sprites[i], shape(self, 2), place, [x, -2.0, z], angle, scale);
                let s = &mut pool.sprites[i];
                (s.life, s.fade_frames) = (6, 6);
            }
        }
        od.sprites = Some(pool);
    }

    /// 10001ee0: the chips.
    pub(super) fn thwack_chips(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut all) = t.overdrive.as_mut().and_then(|od| od.thwack.take()) else {
            return TaskEnd::Free;
        };
        self.update_sprite_pool(&mut all.chips, h);
        if let Some(od) = t.overdrive.as_mut() {
            od.thwack = Some(all);
        }
        TaskEnd::Keep
    }

    /// 100051d0: a target on its way off the road, turning over.
    pub(super) fn thwack_thrown(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut all) = od.thwack.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let b = &mut all.thrown[n];
        if b.wait > 0 {
            b.wait -= 1;
        } else {
            if b.left > 0 {
                b.left -= 1;
            }
            let s = if b.left < 1 {
                1.0
            } else {
                b.along += 0.02;
                b.along
            };
            let u = 1.0 - s;
            b.turn[0] = wrapped(b.spin + b.turn[0]);
            let handle = t.frame.targets.handle(b.k as i32);
            if let Some(api) = h.api.as_deref_mut() {
                let mut m = sized_body_matrix(api, handle, b.turn, 1.0);
                for c in 0..3 {
                    m[12 + c] = u * s * u * 3.0 * b.out[0][c]
                        + s * s * u * 3.0 * b.out[1][c]
                        + s * s * s * b.out[2][c]
                        + b.from[c];
                }
                m[15] = 1.0;
                api.set_org(handle, Some(m));
            }
            let mut own = b.motions;
            let over = b.left < 1;
            let moved = self.step_own_motions(t, &mut od, h, &mut own);
            let b = &mut all.thrown[n];
            b.motions = own;
            b.done = moved && over;
        }
        let done = all.thrown[n].done;
        od.thwack = Some(all);
        t.overdrive = Some(od);
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 10004940 (0250: the bodies there, the motions, the parts; the way back is not waited for), 100050e0 (0251: the
    /// parts, the run and the thrown; then they are let go and out of sight).
    pub(super) fn thwack_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let bodies = 1 + t.frame.targets.slots.len();
        let Some(mut od) = t.overdrive.take() else { return true };
        let there = od
            .thwack
            .as_ref()
            .is_none_or(|a| a.pushes.iter().take(bodies).all(|p| p.done) && a.thrown.iter().all(|b| b.done));
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        let none = self.toolkit_parts(t, h);
        if !(none && there && moved) {
            return false;
        }
        if data(self.magic).off_the_road
            && let Some(api) = h.api.as_deref_mut()
        {
            for (k, &slot) in t.frame.targets.slots.iter().enumerate() {
                api.hold_body(slot, false);
                if !t.frame.targets.actor && slot < 0x20 {
                    api.set_visible(slot, 2, 0);
                } else {
                    api.hide_effect(t.frame.targets.handle(k as i32), true);
                }
            }
        }
        true
    }
}

fn wrapped(a: f32) -> f32 {
    if a > PI {
        a - 6.283_185_5
    } else if a < -PI {
        a + 6.283_185_5
    } else {
        a
    }
}

/// A sprite as these files start one, fading to nothing.
fn puff(s: &mut Sprite, shape: u32, at: [f32; 4], velocity: [f32; 3], angle: f32, scale: f32) {
    s.shape = shape;
    s.animating = true;
    s.frame = -1;
    s.frame_time = 0x200;
    s.position = at;
    s.velocity = velocity;
    s.acceleration = [0.0; 3];
    s.angle = angle;
    s.scale = scale;
    s.colour_to[3] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each file holds its two parts, its sprites' shapes, its motions and sounds.
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, hurt) in [(250, 0x40), (251, 0x38)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let records = e.space.u32(e.group + 0x10);
            assert!((0..2).all(|k| e.space.u32(records + 4 * k) != 0));
            for n in 0..3 {
                let shape = relocate::oef2_get(&e.space, e.layout.oef2, 9, n);
                assert!((1..64).contains(&e.space.u16(shape + 6)), "{magic}: shape {n}");
            }
            let d = data(magic);
            assert_eq!(d.scales.map(|a| e.space.f32(a)), [0.5, 0.3]);
            assert_eq!(e.space.f32(d.near), 0.02);
            assert_eq!(d.motions.map(|a| e.space.u32(a)), [0xb2, hurt]);
            assert_eq!(e.space.u32(d.sounds), 2);
        }
    }
}
