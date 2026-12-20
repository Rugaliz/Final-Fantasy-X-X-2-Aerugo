//! 0243 (Nautilus Charge, cdsp07_00, and Bash): the attacker swims a loop along a path of the file's points and comes
//! through the targets, bubbles streaming from it; a part ahead of it, one on each target with its hits. Decompile:
//! work/decomp/magic0243.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::TaskEnd;
use super::timeline::SpritePool;
use crate::chr::elements::{apply4, mul};
use std::f32::consts::{PI, TAU};

const SCALE: u32 = 0x1000_526c;
const MOTIONS: u32 = 0x1000_64ac;
const SOUNDS: u32 = 0x1000_6508;
/// The path's points (four floats each).
const PATH: u32 = 0x1000_6520;
const PATH_POINTS: u32 = 14;
/// The attacker's element the bubbles stream from.
const BODY: u32 = 6;
/// The bubbles there can be, and the frames they stream for.
const BUBBLES: usize = 0x200;
const STREAM: i32 = 0x5a;

impl Effect {
    /// 10001340.
    pub(super) fn charge_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let targets = t.frame.targets.clone();
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(targets.handle(0));
        let on: Vec<[f32; 4]> = (0..targets.slots.len())
            .map(|k| {
                let handle = targets.handle(k as i32);
                let p = api.chr_position(handle);
                [p[0], api.chr_point(handle, 6)[1], p[2], 1.0]
            })
            .collect();
        // The path: from where it is (twice), round the file's points, to its battle place (twice).
        let own = targets.attacker;
        api.path_clear(0);
        for _ in 0..2 {
            api.path_add(0, own, 6, None);
        }
        for k in 0..PATH_POINTS {
            let p = std::array::from_fn(|c| self.space.f32(PATH + 0x10 * k + 4 * c as u32));
            api.path_add(0, own, 0, Some(p));
        }
        for _ in 0..2 {
            api.path_add(0, own, 1, None);
        }
        api.path_move(0, own, 0x80, 0.5, 0);
        let scale = self.file_f32(SCALE);
        let mut p = self.start_sdk_part(h, 2, scale, 10, Some(Callback::ChargeThrough));
        p.delay = 0x30;
        p.offset = [at[0], at[1], at[2], 1.0];
        p.each_frame = Some(Callback::ChargeAhead);
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        for (k, at) in on.into_iter().enumerate() {
            let mut p = self.start_sdk_part(h, 1, scale, 0, Some(Callback::TargetHits));
            p.delay = 0x3a;
            p.offset = at;
            p.value = u32::from(targets.slots[k]);
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        let sounds = self.file_sounds(&mut t.frame, SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, MOTIONS);
        od.sprites = Some(SpritePool::with_size(BUBBLES));
        od.counter = STREAM;
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::ChargeBubbles);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::PlainEnd);
    }

    /// 10001880: eight bubbles and two glows a frame, about the body's element and about a point behind it.
    pub(super) fn charge_bubbles(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        if od.counter <= 0 {
            return TaskEnd::Keep;
        }
        od.counter -= 1;
        // 0x3b4 (833d10): the body's matrix times the element's.
        let frame = h
            .api
            .as_deref()
            .and_then(|a| Some(mul(&a.chr_root(attacker)?, &a.element_base(attacker, BODY)?)));
        let Some(m) = frame else {
            log::error!("GAP: effect {}: the body its bubbles stream from has no place yet", self.magic);
            return TaskEnd::Keep;
        };
        let front = [m[12], m[13] + 5.0, m[14]];
        let behind = apply4(&m, [-800.0, 0.0, 0.0, 1.0]);
        let behind = [behind[0], behind[1], behind[2]];
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
        let shapes = self.space.u32(self.group + 0x18);
        for k in 0..10 {
            // (The eight bubbles count from 0, and so do the two glows.)
            let (glow, side) = if k < 8 { (false, k) } else { (true, k - 8) };
            let Some(i) = pool.take() else { break };
            let about = if side % 2 == 0 { front } else { behind };
            let shape = self.space.u32(shapes + if glow { 0 } else { 4 });
            let off: [f32; 3] = std::array::from_fn(|_| self.reel_random(h, 5.0));
            // 0x4cc: a float in [1, 2) from the master generator.
            let drift: [f32; 3] = std::array::from_fn(|_| {
                let r = h.api.as_deref_mut().map_or(0, |x| x.effect_random());
                f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000) - 1.5
            });
            let angle = self.reel_random(h, PI);
            let size = (self.reel_random(h, 1.0) + 1.0) * if glow { 0.15 } else { 0.03 };
            let life = (h.crt.rand() & 0xf) + 0x10;
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [off[0] + about[0], off[1] + about[1], off[2] + about[2], 1.0];
            s.velocity = [drift[0] * 0.6, drift[1] * 0.8 - 0.38, drift[2] * 0.6];
            s.acceleration = [0.0; 3];
            s.angle = angle;
            s.scale = size;
            s.life = life;
            s.fade_frames = life;
            s.colour_to[3] = 0;
            if glow {
                s.colour_from[1] = 0xa0;
                s.colour_from[3] = 0x40;
                s.colour_to[1] = 0xa0;
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = Some(pool);
        }
        TaskEnd::Keep
    }
}

/// 10001d50: the way the targets' parts turn: half round from the attacker's.
pub(super) fn through(facing: f32) -> f32 {
    let a = turned(facing) + PI;
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0243.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(243, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((1..3).all(|k| e.space.u32(records + 4 * k) != 0));
        let shapes = e.space.u32(e.group + 0x18);
        assert!((0..2).all(|k| e.space.u32(shapes + 4 * k) != 0));
        assert_eq!(e.space.f32(SCALE), 0.4);
        assert_eq!([0, 12].map(|o| e.space.u32(SOUNDS + o)), [2, 5]);
        assert_eq!([0, 8, 16].map(|o| e.space.u32(MOTIONS + o)), [0xc2, 0xc3, u32::MAX]);
        // The path's points all have their w, and nothing follows them that looks like one more.
        assert!((0..PATH_POINTS).all(|k| e.space.f32(PATH + 0x10 * k + 12) == 1.0));
    }
}
