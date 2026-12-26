//! Heavenly Strike (0163), Shiva's: a block of ice comes down on the target from high above while the scene goes dim, three
//! rings on its way; where it lands it breaks, the ground too for those who stand on it. Decompile: work/decomp/magic0163.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, MotionSeq, OverdriveState, Shake, turned};

/// Who has no ground under it to break, beside those off the ground (0x858).
const NO_GROUND: [u32; 7] = [0x1088, 0x1089, 0x108c, 0x1083, 0x108a, 0x1081, 0x1071];
/// The one whose option point 0x11 is struck, not its place.
const BY_POINT: u32 = 0x108c;
const POINT: u32 = 0x11;

/// The part records.
const BREAKS: u32 = 0;
const BLOCK: u32 = 1;
const RING: u32 = 2;
const GROUND: u32 = 3;
const DUST: u32 = 4;
const SMALL: f32 = 0.06;
const LARGE: f32 = 0.08;

/// How far over the place all of it is, and how much higher the block starts.
const OVER: f32 = 14.0;
const HIGH: f32 = 150.0;
/// The frame it lands on; the block's way down a frame until then, and two frames into the ground.
const LANDS: i32 = 0x10;
const FALLS: f32 = 9.375;
const SINKS: i32 = 0x12;
/// The rings: the first's height under the block's start, the room between two.
const RINGS_FROM: f32 = 75.0;
const RINGS_APART: f32 = 18.75;

/// The sounds where it breaks, and those that follow the target.
const BREAK_SOUNDS: u32 = 0x1000_65a8;
const TARGET_SOUNDS: u32 = 0x1000_6068;

/// 10001d10: the block's way down in a frame of its own; none once it is in the ground.
pub(super) fn falls(frame: i32) -> Option<f32> {
    if frame < LANDS {
        Some(FALLS)
    } else if frame < SINKS {
        Some(frame as f32 / 18.0 * 2.0)
    } else {
        None
    }
}

impl Effect {
    /// 10001430.
    pub(super) fn heavenly_strike_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions = MotionSeq { done: true, ..MotionSeq::default() };
        let Some(&slot) = t.frame.targets.slots.first() else { return };
        let handle = t.frame.targets.handle(0);
        let Some(api) = h.api.as_deref() else { return };
        let turn = turned(api.chr_facing(handle));
        let id = api.chr_id(slot);
        let [x, y, z] = if id == BY_POINT {
            let p = api.chr_point(handle, POINT);
            [p[0], p[1], p[2]]
        } else {
            api.chr_position(handle)
        };
        let grounded = !NO_GROUND.contains(&id) && api.height_mode(slot) == 0;
        let above = y - OVER;
        let high = above - HIGH;
        let mut list = |e: &mut Effect, h: &mut Host, record, scale, delay, y, call| {
            let mut p = e.start_sdk_part(h, record, scale, 0, call);
            p.delay = delay;
            p.offset = [x, y, z, 1.0];
            p.turn[1] = turn;
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            k
        };
        let block = list(self, h, BLOCK, LARGE, 0, high, None);
        let breaks = list(self, h, BREAKS, SMALL, LANDS, above, Some(Callback::AllHits));
        if grounded {
            list(self, h, GROUND, SMALL, LANDS, y - 0.5, None);
            list(self, h, DUST, LARGE, LANDS - 2, above, None);
        }
        let mut ring = high + RINGS_FROM;
        for k in 1..=3 {
            ring += RINGS_APART;
            list(self, h, RING, LARGE, 8 + 2 * k, ring, None);
        }
        t.frame.parts[block].each_frame = Some(Callback::BlockFalls);
        t.frame.parts[breaks].sounds = Some(self.file_sounds(&mut t.frame, BREAK_SOUNDS));
        od.pad_shakes = vec![(LANDS - 2, 0)];
        od.shakes.push(Shake {
            x: [1.0, 1.0, 0.0],
            y: [4.0, 4.0, 0.0],
            step: f32::from_bits(0x3daa_aaab),
            delay: LANDS,
            frames: 0xc,
            flags: 3,
            ..Shake::default()
        });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        self.add_light(t, 1.0, 0.5, 8, 0);
        self.add_light(t, 0.5, 1.0, 0x10, 0x37);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.fades.push(Fade {
            from: [0x80, 0x80, 0x80, 0x60],
            to: [0x80, 0x80, 0x80, 0],
            delay: LANDS,
            left: 0x20,
            frames: 0x20,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        let sounds = self.file_sounds(&mut t.frame, TARGET_SOUNDS);
        t.frame.tasks.add(0, Job::TargetSounds(sounds));
        t.frame.tasks.add(2, Job::PlainEnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_its_parts_and_lists() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0163.dll")).unwrap();
        let e = Effect::load(163, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..5).all(|k| e.space.u32(records + 4 * k) != 0));
        let ids: Vec<u32> = (0..8).map(|k| e.space.u32(0x1000_65c4 + 4 * k)).collect();
        assert_eq!(ids[..7], NO_GROUND);
        assert_eq!(ids[7], u32::MAX);
    }

    #[test]
    fn the_block_lands_a_little_into_the_ground() {
        let down: f32 = (0..20).map_while(falls).sum();
        assert!((down - HIGH - (16.0 + 17.0) / 9.0).abs() < 1e-3, "{down}");
        assert_eq!(falls(SINKS), None);
    }
}
