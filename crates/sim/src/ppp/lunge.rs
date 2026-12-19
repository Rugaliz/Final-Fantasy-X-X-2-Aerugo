//! The piranhas' Gnaw (0199; m069 and m070: bsil03, cdsp00, cdsp07_01), a battle effect on the toolkit's frame: the
//! attacker's body lunges through its first target while three bites splash there. Decompile: work/decomp/magic0199.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::{Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};

/// The lunge's frames (10002160: +0xa4) and its step (+0x9c: 1/28).
const FRAMES: i32 = 0x1c;
const STEP: f32 = f32::from_bits(0x3d12_4925);
/// How far along the way the curve's three middle points lie.
const MIDDLE: [f32; 3] = [0.5, f32::from_bits(0x3f99_999a), f32::from_bits(0x3f7d_70a4)];

/// A body's way along the curve (10002160's record): where it starts, its whole way, how far along it is (+0x98), the
/// frames left (+0xa4, −1 there) and whether it is done (+0xb0 bit 15).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lunge {
    from: [f32; 3],
    to: [f32; 3],
    along: f32,
    left: i32,
    done: bool,
}

/// 100023d0's curve: the points 0, [`MIDDLE`] of the way and all of it, weighed u⁴, 4u³t, 4u²t², 4ut³ and t⁴ (the file's
/// own weights: the middle one is 4, not 6).
fn along_curve(way: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    let (tt, uu) = (t * t, u * u);
    u * t * uu * 4.0 * (way * MIDDLE[0])
        + uu * uu * 0.0
        + tt * uu * 4.0 * (way * MIDDLE[1])
        + tt * u * t * 4.0 * (way * MIDDLE[2])
        + tt * tt * way
}

impl Lunge {
    /// A frame: the body's place now, and whether the task is over.
    fn step(&mut self) -> [f32; 3] {
        if self.left > 0 {
            self.left -= 1;
        }
        let place = if self.left < 1 {
            self.to
        } else {
            self.along += STEP;
            std::array::from_fn(|k| self.from[k] + along_curve(self.to[k] - self.from[k], self.along))
        };
        if self.left == 0 {
            self.left = -1;
        }
        self.done = self.left < 1;
        place
    }
}

impl Effect {
    /// 10001340: two bites (part record 0, after 0x1c frames and up to 7 more) about the first target at its option point
    /// 6's height and a third on it, with every target's hits; all turned 3π/2 less its facing. The attacker's body goes
    /// to 4 beyond the target, seen from it; the sounds (10006080) follow it, its motions are 10006024.
    pub(super) fn gnaw_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let (facing, height) = (api.chr_facing(target), api.chr_point(target, 6)[1]);
        let from = api.home_place_now(attacker);
        for n in 0..3 {
            let hits = (n == 2).then_some((0, Callback::AllHits));
            let i = self.file_part(&mut t.frame, h, 0, 0x1000_5254, 0x1c, hits);
            let mut at = [there[0], height, there[2], 1.0];
            let mut later = 0;
            if n < 2 {
                let mut dummy = super::Part::default();
                let about = self.run_part(h, false, &mut dummy, |r, _| {
                    let x = r.vu_sym(2.0) as f32;
                    let y = r.vu_sym(4.0) as f32;
                    [x, y, r.vu_sym(2.0) as f32]
                });
                at = [at[0] + about[0], at[1] + about[1], at[2] + about[2], 1.0];
                later = h.crt.rand() & 7;
            }
            let p = &mut t.frame.parts[i];
            p.offset = at;
            p.turn[1] = turned(facing);
            p.delay += later;
        }
        let (dx, dy, dz) = (there[0] - here[0], there[1] - here[1], there[2] - here[2]);
        let flat = f64::from(dz * dz + dx * dx).sqrt();
        let pitch = f64::from(dy).atan2(flat) as f32;
        let yaw = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
        let past = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, 4.0, 1.0]);
        od.lunge = Some(Box::new(Lunge {
            from: [from[0], from[1], from[2]],
            to: std::array::from_fn(|k| there[k] + past[k]),
            left: FRAMES,
            ..Lunge::default()
        }));
        t.frame.tasks.add(0, Job::Lunge);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6080);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 100023d0: the attacker's body along its way.
    pub(super) fn lunge_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let Some(lunge) = t.overdrive.as_mut().and_then(|od| od.lunge.as_mut()) else { return TaskEnd::Free };
        let place = lunge.step();
        let done = lunge.done;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(attacker, [place[0], place[1], place[2], 1.0]);
        }
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0x4c8(7, `entry`, the file's OEF2 kind 9 entry 0): the pad shakes.
    fn pad_shake(&mut self, h: &mut Host, entry: u32) {
        let table = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let bytes = super::sdk::vibration_bytes(&self.space, table, entry);
        if let Some(api) = h.api.as_deref_mut() {
            api.vibration(7, entry, bytes);
        }
    }

    /// 10001960: the attacker's motions and the parts every frame; with both done and the lunge over, three frames more.
    pub(super) fn plain_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        // The pad's shakes whose frame has come: entries of the file's table (OEF2 kind 9).
        for (left, entry) in &mut od.pad_shakes {
            if *left > 0 {
                *left -= 1;
                if *left == 0 {
                    self.pad_shake(h, *entry);
                }
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        let there = od.lunge.as_ref().is_none_or(|l| l.done);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if moved && none && there {
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_lunges_to_the_end_in_28_frames() {
        let mut l = Lunge { to: [100.0, 0.0, -50.0], left: FRAMES, ..Lunge::default() };
        let mut frames = 0;
        let mut last = [0.0; 3];
        while !l.done {
            last = l.step();
            frames += 1;
        }
        assert_eq!((frames, last), (28, [100.0, 0.0, -50.0]));
        assert_eq!(along_curve(100.0, 0.0), 0.0);
        assert_eq!(along_curve(100.0, 1.0), 100.0);
    }

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0199.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = super::super::driver::Effect::load(199, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_ne!(e.space.u32(e.space.u32(e.group + 0x10)), 0, "part record 0");
    }
}
