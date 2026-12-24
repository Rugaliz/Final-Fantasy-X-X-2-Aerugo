//! 0385 Rainbow and Photon Wings: a light and a feather's glow on each of the 22 elements of the attacker's wings, the
//! attacker flashing bright; then three hits on every target one after another while dust goes up about them, the picture
//! shaking and blurred. Decompile: work/decomp/magic0385.

use super::battle_magic::{Callback, Job, Toolkit, element_frame};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, Shake, motion, turned};
use super::party_skills::Flash;
use super::sdk::{EffectApi, TaskEnd};
use super::sins_pull::BlurRamp;
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, apply4, mul, rot_y, rot_z};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const MOTIONS: u32 = 0x1000_70dc;
/// What sounds at the attacker, and between the targets.
const SOUNDS: [u32; 2] = [0x1000_70fc, 0x1000_7768];
/// The wings' elements, from the roots out, one side's then the other's.
const FEATHERS: u32 = 0x1000_7710;
const FEATHER_COUNT: u32 = 22;
/// The scales of a feather's part and of a hit's.
const SCALES: [u32; 2] = [0x1000_62dc, 0x1000_62e0];
/// How far a hit's part leans.
const LEAN: f32 = f32::from_bits(0x3e32_b8c3);
/// The frame the dust starts at, and its frames.
const DUST: [i32; 2] = [0x8c, 0x40];
/// How far to the sides of the targets the dust goes up.
const DUST_REACH: f32 = 58.0;

/// The glow of one feather: its element, and how it comes (frames in, held, out, those of the step it is in).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Glow {
    element: u32,
    comes: i32,
    held: i32,
    goes: i32,
    count: i32,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PhotonWings {
    glows: Vec<Glow>,
    /// The dust: the frames before it, those left of it, those since the last.
    wait: i32,
    left: i32,
    since: i32,
}

/// 10001260: the place between the targets.
fn between(t: &Toolkit, api: &dyn EffectApi) -> [f32; 4] {
    let n = t.frame.targets.slots.len();
    let mut sum = [0.0f32; 3];
    for i in 0..n {
        let at = api.chr_position(t.frame.targets.handle(i as i32));
        (0..3).for_each(|c| sum[c] += at[c]);
    }
    let [x, y, z] = sum.map(|v| v / n as f32);
    [x, y, z, 1.0]
}

impl Glow {
    /// The glow's size this frame (10001ed0): from nothing to its own, held, to nothing.
    fn size(&mut self) -> f32 {
        if 0 < self.comes {
            let k = self.count as f32 / self.comes as f32;
            self.count += 1;
            if self.comes < self.count {
                (self.comes, self.count) = (0, 0);
            }
            k
        } else if 0 < self.held {
            self.count += 1;
            if self.held < self.count {
                (self.held, self.count) = (0, 0);
            }
            1.0
        } else if 0 < self.goes {
            let k = self.count as f32 / self.goes as f32;
            self.count += 1;
            if self.goes < self.count {
                self.goes = 0;
            }
            1.0 - k
        } else {
            0.0
        }
    }
}

impl Effect {
    /// 10003f00.
    pub(super) fn photon_wings_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let feathers: Vec<u32> = (0..FEATHER_COUNT).map(|n| self.space.u32(FEATHERS + 4 * n)).collect();
        let [wing, hit] = SCALES.map(|a| self.space.f32(a));
        for (n, &element) in feathers.iter().enumerate() {
            let mut p = self.start_sdk_part(h, 1, wing, 0, None);
            p.delay = 0x28 + 4 * (n as i32 / 2);
            p.mode = 2;
            p.each_frame = Some(Callback::Feather(element));
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        for i in 0..t.frame.targets.slots.len() {
            let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.handle(i as i32)));
            let mut delay = DUST[0];
            for n in 0..3 {
                delay += h.crt.rand() % 8 + 0xd;
                let hits = if n == 2 { Callback::TargetHits } else { Callback::TargetHitsHeld };
                let mut p = self.start_sdk_part(h, 0, hit, 0, Some(hits));
                p.delay = delay;
                p.turn = [LEAN, TAU, LEAN].map(|reach| h.vu.sym(reach));
                p.offset = [at[0], at[1], at[2], 1.0];
                p.value = u32::from(t.frame.targets.slots[i]);
                t.frame.parts.push(p);
                t.frame.list_part(t.frame.parts.len() - 1);
            }
        }
        let shape = self.space.u32(self.space.u32(self.group + 0x18) + 0xc);
        let mut pool = SpritePool::with_size(0x20);
        for (n, s) in pool.sprites.iter_mut().take(feathers.len()).enumerate() {
            s.live = true;
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.grow_to = 1.0;
            s.life = 0x28;
            s.delay = n as i32 / 2 * 2;
            s.colour_from = [0x80; 4];
            s.colour_to = [0x80; 4];
        }
        od.sprites = Some(pool);
        let glows = feathers.iter().map(|&element| Glow { element, comes: 15, held: 10, goes: 15, count: 0 });
        od.photon_wings =
            Some(Box::new(PhotonWings { glows: glows.collect(), wait: DUST[0], left: DUST[1], since: 0 }));
        t.frame.tasks.add(0, Job::WingGlows);
        let ramp = BlurRamp { from: 0x50, to: 0, delay: 0x90, left: 0x4c, frames: 0x4c, flags: 0 };
        Self::add_blur(t, od, ramp);
        od.shakes.push(Shake {
            x: [1.0, 1.0, 0.0],
            y: [4.0, 4.0, 0.0],
            t: 0.0,
            step: f32::from_bits(0x3c57_9436),
            delay: 0x90,
            frames: 0x4c,
            flags: 3,
        });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        t.flashes.push(Flash::new(-1, [2.0; 3], [0x20, 0, 0x10, 0x6e]));
        t.frame.tasks.add(0, Job::Flash(t.flashes.len() - 1));
        let sounds = SOUNDS.map(|list| self.file_sounds(&mut t.frame, list));
        t.frame.tasks.add(0, Job::FollowSounds(sounds[0]));
        t.frame.tasks.add(0, Job::SoundsBetween(sounds[1]));
        od.motions = motion(t, MOTIONS, 0);
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::WingDust);
        t.frame.tasks.add(2, Job::PhotonWingsEnd);
    }

    /// 10001ed0: the glows at their elements.
    pub(super) fn wing_glows(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let (Some(mut pool), Some(wings)) = (od.sprites.take(), od.photon_wings.as_mut()) else {
            return TaskEnd::Free;
        };
        for (s, glow) in pool.sprites.iter_mut().zip(&mut wings.glows) {
            if !s.live || 0 < s.delay {
                continue;
            }
            let Some(at) = h.api.as_deref().and_then(|a| a.element_place(handle, glow.element)) else {
                log::error!("GAP: effect 385: the body its feathers glow on has no matrices yet");
                continue;
            };
            s.position = [at[0], at[1], at[2], 1.0];
            s.scale = glow.size() * 0.2;
        }
        self.update_sprite_pool(&mut pool, h);
        od.sprites = Some(pool);
        TaskEnd::Keep
    }

    /// 100022b0 (mode 2): sounds between the targets.
    pub(super) fn sounds_between(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(at) = h.api.as_deref().map(|a| between(t, a)) else { return TaskEnd::Free };
        let mut seq = std::mem::take(&mut t.frame.sounds[n]);
        seq.place = at;
        self.step_sounds(&mut seq, h);
        let done = seq.flags & 0x4000 != 0;
        t.frame.sounds[n] = seq;
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 10004b00: every fourth frame three parts of dust in a line across the attacker's way.
    pub(super) fn wing_dust(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.photon_wings.as_mut()) else {
            return TaskEnd::Free;
        };
        if 0 < s.wait {
            s.wait -= 1;
            return TaskEnd::Keep;
        }
        if s.left < 1 {
            return TaskEnd::Keep;
        }
        s.left -= 1;
        s.since += 1;
        if s.since < 4 {
            return TaskEnd::Keep;
        }
        s.since = 0;
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let mut about = between(t, api);
        about[1] = api.chr_ground(t.frame.targets.handle(0)) - 12.0;
        let from = api.chr_position(t.frame.targets.attacker_handle);
        let way = f64::from(from[2] - about[2]).atan2(f64::from(from[0] - about[0])) as f32;
        let mut flat = IDENTITY;
        flat[10] = 0.5;
        let flat = rot_y(&flat, turned(way));
        let scale = self.space.f32(SCALES[1]);
        for _ in 0..3 {
            let out = [0.0, 0.0, h.vu.sym(DUST_REACH), 1.0];
            let turn = rot_y(&IDENTITY, h.vu.sym(PI));
            let out = apply4(&mul(&flat, &turn), out);
            let mut p = self.start_sdk_part(h, 0, scale, 0, None);
            p.turn = [LEAN, TAU, LEAN].map(|reach| h.vu.sym(reach));
            for c in 0..3 {
                p.offset[c] = about[c] + out[c];
            }
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        TaskEnd::Keep
    }

    /// 10004aa0: the motions and the parts; over with those, the dust, the shake and the blur.
    pub(super) fn photon_wings_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            // 10004e50: the part by the element's matrix, a quarter turn about its Z.
            Callback::Feather(element) => {
                let handle = f.targets.attacker_handle;
                let Some(m) = h.api.as_deref().and_then(|a| element_frame(a, handle, element)) else {
                    log::error!("GAP: effect 385: the body its feathers are on has no matrices yet");
                    return;
                };
                let p = &mut f.parts[i];
                p.matrix = mul(&m, &rot_z(&IDENTITY, FRAC_PI_2));
                p.offset = [m[12], m[13], m[14], m[15]];
            }
            c => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        let settled = od.photon_wings.as_ref().is_none_or(|s| s.left < 1)
            && od.shakes.iter().all(|s| s.flags & 0x8000 != 0)
            && od.blurs.iter().all(|b| b.flags & 0x8000 != 0);
        t.overdrive = Some(od);
        moved && none && settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0385.dll")).unwrap();
        let e = Effect::load(385, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for n in 0..2 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "record {n}");
        }
        let shape = e.space.u32(e.space.u32(e.group + 0x18) + 0xc);
        assert!((1..64).contains(&e.space.u16(shape + 6)), "the glow's shape");
        assert_eq!(SCALES.map(|a| e.space.f32(a)), [0.15, 0.2]);
        assert_eq!([0, 1, 21].map(|n| e.space.u32(FEATHERS + 4 * n)), [0x49, 0xbf, 0xab]);
        assert_eq!([0, 4, 8].map(|o| e.space.u32(MOTIONS + o)), [0xba, 0xffff_fffe, 0xbb]);
    }

    /// A glow comes, stays and goes in its frames, its last ones before the sprite's life is over.
    #[test]
    fn a_glow_comes_and_goes() {
        let mut g = Glow { element: 0, comes: 15, held: 10, goes: 15, count: 0 };
        let sizes: Vec<f32> = (0..45).map(|_| g.size()).collect();
        assert_eq!(sizes[0], 0.0);
        assert_eq!(sizes[15..27], [1.0; 12]);
        assert_eq!(sizes[42..], [0.0; 3]);
    }
}
