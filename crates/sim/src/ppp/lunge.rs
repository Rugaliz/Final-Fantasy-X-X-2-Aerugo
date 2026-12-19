//! Battle effects on the toolkit's frame whose attacker's body lunges at its first target: the piranhas' Gnaw (0199; m069
//! and m070: bsil03, cdsp00, cdsp07_01), through it while three bites splash there, and the Bomb's Self Destruct (0311;
//! m193: mihn00, mihn04), to blow up there. Decompiles: work/decomp/magic0199, magic0311.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{Fade, OverdriveState, turned};
use super::sdk::{Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};

/// The lunges' frames (+0xa4) and their steps (+0x9c): Gnaw's 28, Self Destruct's 30.
const GNAW: (i32, f32) = (0x1c, f32::from_bits(0x3d12_4925));
const BOMB: (i32, f32) = (0x1e, f32::from_bits(0x3d08_8889));
/// How far along the way the curve's three middle points lie.
const MIDDLE: [f32; 3] = [0.5, f32::from_bits(0x3f99_999a), f32::from_bits(0x3f7d_70a4)];

/// A body's way along the curve (10002160's record): where it starts, its whole way, how far along it is (+0x98), the
/// frames left (+0xa4, −1 there) and whether it is done (+0xb0 bit 15).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lunge {
    from: [f32; 3],
    to: [f32; 3],
    along: f32,
    step: f32,
    left: i32,
    done: bool,
    /// The attacker's motions run with the lunge, which then ends with them too (the Bomb's: +0 its list).
    moves: bool,
    /// The frames before the attacker is hidden (10064404; 0 never).
    hide_in: i32,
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
    fn new(from: [f32; 4], to: [f32; 3], (left, step): (i32, f32)) -> Lunge {
        Lunge { from: [from[0], from[1], from[2]], to, left, step, ..Lunge::default() }
    }

    /// A frame: the body's place now.
    fn advance(&mut self) -> [f32; 3] {
        if self.left > 0 {
            self.left -= 1;
        }
        let place = if self.left < 1 {
            self.to
        } else {
            self.along += self.step;
            std::array::from_fn(|k| self.from[k] + along_curve(self.to[k] - self.from[k], self.along))
        };
        if self.left == 0 {
            self.left = -1;
        }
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
        od.lunge = Some(Box::new(Lunge::new(from, std::array::from_fn(|k| there[k] + past[k]), GNAW)));
        t.frame.tasks.add(0, Job::Lunge);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6080);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 100023d0: the attacker's body along its way.
    pub(super) fn lunge_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut lunge) = od.lunge.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let place = lunge.advance();
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(attacker, [place[0], place[1], place[2], 1.0]);
        }
        let moved = !lunge.moves || self.step_motions(t, &mut od, h);
        lunge.done = lunge.left < 1 && moved;
        let done = lunge.done;
        od.lunge = Some(lunge);
        t.overdrive = Some(od);
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0311's (100013e0): the attacker's body goes to 10 beyond its first target, at its own height, with its motions
    /// (100064d8); part record 0 there after 0x1e frames, 20 over the attacker's ground, with its sounds (10006528) and
    /// every target's hits on its frame 2. After 0x20 frames the attacker is hidden and the screen flashes from half white
    /// over 10; the light goes down to a half over 30 frames and up again over 16 from the 54th.
    pub(super) fn self_destruct_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let (facing, ground) = (api.chr_facing(handle), api.chr_ground(handle));
        let from = api.home_place_now(attacker);
        let way = f64::from(there[2] - here[2]).atan2(f64::from(there[0] - here[0])) as f32;
        let past = apply4(&rot_y(&IDENTITY, turned(way)), [0.0, 0.0, 10.0, 1.0]);
        let to = [there[0] + past[0], here[1] + past[1], there[2] + past[2]];
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_5278, 0x1e, Some((2, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6528);
        let p = &mut t.frame.parts[i];
        p.offset = [to[0], ground - 20.0, to[2], 1.0];
        p.turn[1] = turned(facing);
        p.sounds = Some(sounds);
        od.lunge = Some(Box::new(Lunge { moves: true, hide_in: 0x20, ..Lunge::new(from, to, BOMB) }));
        od.motions = motions(t, 0x1000_64d8);
        t.frame.tasks.add(0, Job::Lunge);
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: 0x20,
            left: 10,
            frames: 10,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        self.add_light(t, 0.5, 1.0, 0x10, 0x36);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(0, Job::BombEnd);
    }

    /// 100018a0 (0311's end): the attacker hidden on its frame; the parts; with them done and the lunge over, three frames
    /// more.
    pub(super) fn bomb_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(lunge) = t.overdrive.as_mut().and_then(|od| od.lunge.as_mut()) else { return };
        let there = lunge.done;
        if lunge.hide_in > 0 {
            lunge.hide_in -= 1;
            if lunge.hide_in == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                let tg = &t.frame.targets;
                if !tg.actor && tg.attacker < 0x20 {
                    // 0x4a0 MsSetMonVisible(attacker, 0).
                    api.set_visible(tg.attacker, 2, 0);
                } else {
                    api.hide_effect(tg.attacker_handle, true);
                }
            }
        }
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none && there {
            task.count = 3;
            task.job = Job::Ending;
        }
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
    fn the_body_lunges_to_the_end_in_its_frames() {
        for (way, count) in [(GNAW, 28), (BOMB, 30)] {
            let mut l = Lunge::new([0.0; 4], [100.0, 0.0, -50.0], way);
            let mut frames = 0;
            let mut last = [0.0; 3];
            while l.left > 0 {
                last = l.advance();
                frames += 1;
            }
            assert_eq!((frames, last), (count, [100.0, 0.0, -50.0]));
        }
        assert_eq!(along_curve(100.0, 0.0), 0.0);
        assert_eq!(along_curve(100.0, 1.0), 100.0);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [199, 311] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10)), 0, "{magic}: part record 0");
        }
    }
}
