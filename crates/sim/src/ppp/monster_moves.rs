//! Moves on the toolkit's frame that only place their file's parts and wait: Valefor's Sonic Wings (0149), 0182 Sonic Boom (m044, m157,
//! m230), 0189 Sonic Wave (m051) and 0288, the crane on Oblitzerator (cdsp02_00). Decompiles:
//! work/decomp/magic0149, magic0182, magic0189, magic0288.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{MotionSeq, OverdriveState, turned};
use super::sdk::Task;

/// 0288's counts and what plays beside its parts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Crane {
    /// The frames to its two parts (101bc280, 101bc2cc) and to its shake (1007bf98, on into the negative).
    first: i32,
    second: i32,
    shake: i32,
    /// The attacker's motions (the toolkit's own are the target's) and the sounds that follow the attacker.
    attacker: MotionSeq,
    sounds: usize,
}

/// The turn that faces (dx, dz): 3π/2 less its angle.
pub(super) fn toward(dx: f32, dz: f32) -> f32 {
    turned(f64::from(dz).atan2(f64::from(dx)) as f32)
}

/// An angle and half a turn, within ±π.
pub(super) fn half_turned(a: f32) -> f32 {
    let v = a + std::f32::consts::PI;
    if v > std::f32::consts::PI {
        v - std::f32::consts::TAU
    } else if v < -std::f32::consts::PI {
        v + std::f32::consts::TAU
    } else {
        v
    }
}

impl Effect {
    /// 0149's (10003450), all along the way from the attacker's option point 6 to the first target's: part record 3 after
    /// 0x26 frames at the attacker, 8 back; record 1 after 0x2b half way; record 2 after 0x30 at the target, turned back,
    /// 10 off it, with its sounds (10006638) and every target's hits on its frame 2; record 0 after 0x30 over the target's
    /// ground. The sounds 100060ec follow the attacker, its motions are 100060dc; the pad shakes on frames 0x19 and 0x30.
    pub(super) fn sonic_wings_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (attacker, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let Some(api) = h.api.as_deref() else { return };
        let point = |handle| {
            let at = api.chr_position(handle);
            [at[0], api.chr_point(handle, 6)[1], at[2], 1.0]
        };
        let (from, to) = (point(attacker), point(target));
        let ground = api.chr_ground(target);
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let pitch = f64::from(dy).atan2(f64::from(dz * dz + dx * dx).sqrt()) as f32;
        let yaw = toward(dx, dz);
        let f = &mut t.frame;
        let i = self.file_part(f, h, 3, 0x1000_52a0, 0x26, None);
        f.parts[i].offset = from;
        f.parts[i].turn = [pitch, yaw, 0.0];
        f.parts[i].origin[2] = -8.0;
        let follow = self.file_sounds(f, 0x1000_60ec);
        f.tasks.add(0, Job::FollowSounds(follow));
        let i = self.file_part(f, h, 2, 0x1000_52a0, 0x30, Some((2, Callback::AllHits)));
        let sounds = self.file_sounds(f, 0x1000_6638);
        f.parts[i].offset = to;
        f.parts[i].turn = [half_turned(pitch), yaw, 0.0];
        f.parts[i].origin[2] = -10.0;
        f.parts[i].sounds = Some(sounds);
        let i = self.file_part(f, h, 0, 0x1000_529c, 0x30, None);
        f.parts[i].offset = [to[0], ground - 12.0, to[2], 1.0];
        f.parts[i].turn = [std::f32::consts::FRAC_PI_2, half_turned(yaw), 0.0];
        f.parts[i].origin[1] = -15.0;
        let i = self.file_part(f, h, 1, 0x1000_529c, 0x2b, None);
        f.parts[i].offset = super::overdrives::inter_xyz(from, to, 0.5);
        f.parts[i].turn = [pitch, yaw, 0.0];
        od.pad_shakes = vec![(0x19, 0), (0x30, 1)];
        od.motions = motions(t, 0x1000_60dc);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0182's (10003100): part record 0 after 0x14 frames with every target's hits, amid the targets and 6 over the
    /// attacker's ground, facing them from it, its origin 45 ahead, its depth 0.7 of its size; its sounds 100050ec, the
    /// motions 100050dc.
    pub(super) fn sonic_boom_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_428c, 0x14, Some((0, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_50ec);
        let attacker = t.frame.targets.attacker_handle;
        let n = t.frame.targets.slots.len();
        let Some(api) = h.api.as_deref() else { return };
        // 10001080: the targets' middle.
        let mut amid = [0.0f32; 3];
        for k in 0..n {
            let at = api.chr_position(t.frame.targets.handle(k as i32));
            amid = std::array::from_fn(|c| at[c] + amid[c]);
        }
        let amid = amid.map(|v| v / n as f32);
        let from = api.chr_position(attacker);
        let p = &mut t.frame.parts[i];
        p.offset = [amid[0], api.chr_ground(attacker) - 6.0, amid[2], 1.0];
        p.turn[1] = toward(amid[0] - from[0], amid[2] - from[2]);
        p.origin[2] = 45.0;
        p.part.place[10] *= self.space.f32(0x1000_4290);
        p.sounds = Some(sounds);
        od.motions = motions(t, 0x1000_50dc);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0189's (10002d90): part record 0 after 4 frames at the attacker's option point 6, 3 up and 5 back, turned 3π/2
    /// less its facing, with the sounds 100050fc; record 1 after 0x13 at each target's, facing the attacker, each with
    /// every target's hits; the motions 100050dc.
    pub(super) fn sonic_wave_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_421c, 4, None);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_50fc);
        let attacker = t.frame.targets.attacker_handle;
        let (from, height, facing) = h.api.as_deref().map_or(([0.0; 3], 0.0, 0.0), |a| {
            (a.chr_position(attacker), a.chr_point(attacker, 6)[1], a.chr_facing(attacker))
        });
        let p = &mut t.frame.parts[i];
        p.offset = [from[0], height - 3.0, from[2], 1.0];
        p.turn[1] = turned(facing);
        p.origin[2] -= 5.0;
        p.sounds = Some(sounds);
        for k in 0..t.frame.targets.slots.len() {
            let i = self.file_part(&mut t.frame, h, 1, 0x1000_4218, 0x13, Some((0, Callback::AllHits)));
            let target = t.frame.targets.handle(k as i32);
            let (at, height) = h
                .api
                .as_deref()
                .map_or(([0.0; 3], 0.0), |a| (a.chr_position(target), a.chr_point(target, 6)[1]));
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], height, at[2], 1.0];
            p.turn[1] = toward(from[0] - at[0], from[2] - at[2]);
        }
        od.motions = motions(t, 0x1000_50dc);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0288's (10001340): the first target's motions 10005024, the attacker's 10005468, the sounds 10005078 and the counts.
    pub(super) fn crane_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let _ = h;
        od.ended = false;
        let target = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        od.motions = MotionSeq {
            target: 0,
            slot: target,
            handle: t.frame.targets.handle(0),
            ..motions(t, 0x1000_5024)
        };
        od.crane = Some(Box::new(Crane {
            first: 0x19a,
            second: 0x1b8,
            shake: 0x1b8,
            attacker: motions(t, 0x1000_5468),
            sounds: self.file_sounds(&mut t.frame, 0x1000_5078),
        }));
        t.frame.tasks.add(0, Job::Crane);
    }

    /// 10001540 (0288's task): part record 0 on frame 0x19a 65 over the target, record 1 on 0x1b8 10 over its ground; from
    /// there the screen shakes 2 to either side for sixteen frames; the parts, the two motions and the sounds. With all
    /// done the target's parts 0, 1 and 2 are hidden, the screen is put back and three frames are left.
    pub(super) fn crane_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let Some(mut c) = od.crane.take() else {
            t.overdrive = Some(od);
            return;
        };
        let target = t.frame.targets.handle(0);
        let (at, ground) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(target), a.chr_ground(target)));
        if c.first > 0 {
            c.first -= 1;
            if c.first == 0 {
                let i = self.file_part(&mut t.frame, h, 0, 0x1000_4218, 0, None);
                t.frame.parts[i].offset = [at[0], at[1] - 65.0, at[2], 1.0];
            }
        }
        if c.second > 0 {
            c.second -= 1;
            if c.second == 0 {
                let i = self.file_part(&mut t.frame, h, 1, 0x1000_4218, 0, None);
                t.frame.parts[i].offset = [at[0], ground - 10.0, at[2], 1.0];
            }
        }
        if c.shake < 1 && c.shake > -0x10 {
            let side: f32 = if c.shake & 1 == 0 { 2.0 } else { -2.0 };
            if let Some(api) = h.api.as_deref_mut() {
                api.screen_offset(side.to_bits(), 0);
            }
        }
        c.shake -= 1;
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let target_done = self.step_motions(t, &mut od, h);
        std::mem::swap(&mut od.motions, &mut c.attacker);
        let attacker_done = self.step_motions(t, &mut od, h);
        std::mem::swap(&mut od.motions, &mut c.attacker);
        let from = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
        let mut seq = std::mem::take(&mut t.frame.sounds[c.sounds]);
        seq.place = [from[0], from[1], from[2], 1.0];
        self.step_sounds(&mut seq, h);
        let quiet = seq.flags & 0x4000 != 0;
        t.frame.sounds[c.sounds] = seq;
        od.crane = Some(c);
        t.overdrive = Some(od);
        if none && quiet && target_done && attacker_done {
            if let Some(api) = h.api.as_deref_mut() {
                for part in 0..3 {
                    api.set_part_hidden(target, part, 1);
                }
                api.screen_offset(0, 0);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_faces_its_way() {
        // Along +x the angle is 0: 3π/2, wrapped to −π/2.
        assert!((toward(1.0, 0.0) + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((toward(0.0, 1.0) - std::f32::consts::PI).abs() < 1e-6);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, records) in [(149, 4), (182, 1), (189, 2), (288, 2)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            for k in 0..records {
                assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
            }
        }
    }
}
