//! Geneaux's own commands (klyt01_00), battle effects on the toolkit's frame: 0246 Venom (a shot thrown over to the
//! first target, which bursts there and spatters the ground), 0247 Staccato (six sprays on every target) and 0248
//! Transform (the shell opening). Decompiles: work/decomp/magic0246..0248.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{MotionSeq, Overdrive, OverdriveState, turned};
use super::sdk::{Frame, SoundSeq, Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_y};

/// Spatters on the ground at most (101cd730: 0x130 bytes each).
const SPATTERS: usize = 12;
/// The program index of the burst's drops (the function table 1008d0d0's +0x24).
const DROPS: u8 = 9;

/// What the three keep beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Geneaux {
    /// Staccato's hits have landed (100667ec); Venom's shot has (101cd728).
    pub landed: bool,
    /// Venom's shot (101ce59c..): the frames before it flies, the frames to its burst (−1 burst), how far along its
    /// way it is, from and to where, the shot's and the burst's part.
    wait: i32,
    burst_in: i32,
    along: f32,
    from: [f32; 4],
    to: [f32; 4],
    shot: usize,
    burst: usize,
    /// The ground at the target (1008d1fc) and the spatters on it so far (101ce590).
    ground: f32,
    spatters: usize,
}

/// 10001810's arc: the way from `from` to `to` at `t` (0x518), lifted by 60 · t(1 − t).
pub(super) fn arc(from: [f32; 4], to: [f32; 4], t: f32) -> [f32; 4] {
    let mut p = super::overdrives::inter_xyz(to, from, t);
    let back = 1.0 - t;
    p[1] -= t * back * 2.0 * 30.0 + back * back * 0.0 + t * t * 0.0;
    p
}

/// The attacker's motion sequence at `list`.
pub(super) fn motions(t: &Toolkit, list: u32) -> MotionSeq {
    MotionSeq {
        list,
        target: -1,
        slot: t.frame.targets.attacker,
        handle: t.frame.targets.attacker_handle,
        at: -1,
        done: false,
        wait: 1,
        mode: u16::from(t.frame.targets.actor),
        ..MotionSeq::default()
    }
}

impl Effect {
    /// The set-ups: 0246 10001340, 0247 10001340, 0248 10001340.
    pub(super) fn geneaux_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.geneaux = Some(Box::default());
        match od.layout.kind {
            Overdrive::VenomShot => self.venom_set_up(t, od, h),
            Overdrive::StaccatoSprays => self.staccato_set_up(t, od, h),
            _ => self.transform_set_up(t, od, h),
        }
    }

    /// A part of the file's record `record` in the list, `delay` frames on.
    pub(super) fn file_part(
        &mut self,
        f: &mut Frame<Job, Callback>,
        h: &mut Host,
        record: u32,
        scale_at: u32,
        delay: i32,
        at_frame: Option<(i32, Callback)>,
    ) -> usize {
        let scale = self.space.f32(scale_at);
        let (frame, callback) = at_frame.map_or((0, None), |(n, c)| (n, Some(c)));
        let mut p = self.start_sdk_part(h, record, scale, frame, callback);
        p.delay = delay;
        f.parts.push(p);
        let i = f.parts.len() - 1;
        f.list_part(i);
        i
    }

    /// A sound sequence of the file.
    pub(super) fn file_sounds(&self, f: &mut Frame<Job, Callback>, events: u32) -> usize {
        f.sounds.push(SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() });
        f.sounds.len() - 1
    }

    /// 0248's: part record 0 three times (after 10, 40 and 55 frames) and record 1 (after 0x5f) at the attacker, turned
    /// 3π/2 less its facing; the sounds (1000503c) following it; its motions (10005024).
    fn transform_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let (at, facing) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(handle), a.chr_facing(handle)));
        for (record, scale, delay) in
            [(0, 0x1000_41f8, 10), (0, 0x1000_41f8, 40), (0, 0x1000_41f8, 55), (1, 0x1000_41fc, 0x5f)]
        {
            let i = self.file_part(&mut t.frame, h, record, scale, delay, None);
            t.frame.parts[i].offset = [at[0], at[1], at[2], 1.0];
            t.frame.parts[i].turn[1] = turned(facing);
        }
        // (0660, the shell's other way out: the same with these two elsewhere.)
        let (events, sequence) =
            if self.magic == 660 { (0x1000_50f4, 0x1000_50dc) } else { (0x1000_503c, 0x1000_5024) };
        let sounds = self.file_sounds(&mut t.frame, events);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, sequence);
        t.frame.tasks.add(0, Job::GeneauxEnd);
    }

    /// 0247's: on every target six sprays (part record 0) around its option point 6's height, each a random 5 about it
    /// and 8 to 11 frames after the one before, from frame 0x54, or 0x5c for a target within 100; each with its own
    /// sounds (100064b0) and its target's hits held (flag 8) as it starts. The sounds 10006088 follow the attacker, its
    /// motions are 10006024.
    fn staccato_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let attacker = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.attacker_handle));
        for target in 0..t.frame.targets.slots.len() {
            let handle = t.frame.targets.handle(target as i32);
            let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
            let (dx, dz) = (at[0] - attacker[0], at[2] - attacker[2]);
            let distance = f64::from(dz * dz + dx * dx).sqrt() as f32;
            let mut delay = if distance <= 100.0 { 0x5c } else { 0x54 };
            for _ in 0..6 {
                let hits = Some((0, Callback::TargetHitsHeld));
                let i = self.file_part(&mut t.frame, h, 0, 0x1000_5240, delay, hits);
                let height = h.api.as_deref().map_or(0.0, |a| a.chr_point(handle, 6)[1]);
                let mut dummy = super::Part::default();
                let about = self.run_part(h, false, &mut dummy, |r, _| {
                    let x = r.vu_sym(5.0) as f32;
                    let y = r.vu_sym(5.0) as f32;
                    [x, y, r.vu_sym(5.0) as f32]
                });
                let sounds = self.file_sounds(&mut t.frame, 0x1000_64b0);
                let value = u32::from(t.frame.targets.slots[target]);
                let p = &mut t.frame.parts[i];
                p.offset = [at[0] + about[0], height + about[1], at[2] + about[2], 1.0];
                p.turn[0] += 0.349_065_87;
                p.value = value;
                p.sounds = Some(sounds);
                delay += 8 + (h.crt.rand() & 3);
            }
        }
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6088);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(0, Job::GeneauxEnd);
    }

    /// 0246's: part record 0 after 0xc frames before the attacker's mouth (40 ahead, 45 up) with its sounds (100060a8);
    /// the shot, part record 1, from there after 0x10 frames with its own (10006044), every target's hits on its frame
    /// 0x14; the motions (10006024), the shot's flight and the end.
    fn venom_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let (at, facing) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(handle), a.chr_facing(handle)));
        let turn = turned(facing);
        let ahead = apply4(&rot_y(&IDENTITY, turn), [0.0, 0.0, -40.0, 1.0]);
        let from = [at[0] + ahead[0], at[1] + ahead[1] - 45.0, at[2] + ahead[2], 1.0];
        let mouth = self.file_part(&mut t.frame, h, 0, 0x1000_52a8, 0xc, None);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_60a8);
        let p = &mut t.frame.parts[mouth];
        p.offset = from;
        p.turn[1] = turn;
        p.sounds = Some(sounds);
        // The target's middle: half its height under its option point 6, 4 lower.
        let to = h.api.as_deref().map_or([0.0, 0.0, 0.0, 1.0], |a| {
            let place = a.chr_position(target);
            let height = a.chr_scale(target, 0xff, false)[1] * a.chr_model_height(target);
            [place[0], (a.chr_point(target, 6)[1] - height * 0.5) + 4.0, place[2], 1.0]
        });
        let shot = self.file_part(&mut t.frame, h, 1, 0x1000_52a0, 0x10, Some((0x14, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6044);
        t.frame.parts[shot].offset = from;
        t.frame.parts[shot].sounds = Some(sounds);
        od.geneaux =
            Some(Box::new(Geneaux { wait: 0x10, burst_in: 0x13, from, to, shot, ..Geneaux::default() }));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(0, Job::VenomFlight);
        t.frame.tasks.add(0, Job::GeneauxEnd);
    }

    /// 10001810 (0246's flight): after the wait the shot goes a twentieth of its way a frame along the arc; 0x13 frames
    /// on it bursts at its end (part record 2, its drops watched by [`Self::venom_drop`]); there, it has landed.
    pub(super) fn venom_flight(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut g) = t.overdrive.as_mut().and_then(|od| od.geneaux.take()) else { return TaskEnd::Free };
        let mut end = TaskEnd::Keep;
        if g.wait != 0 {
            g.wait -= 1;
        } else {
            if g.burst_in > 0 {
                g.burst_in -= 1;
            }
            if g.burst_in == 0 {
                g.burst = self.file_part(&mut t.frame, h, 2, 0x1000_52a4, 0, None);
                let p = &mut t.frame.parts[g.burst];
                p.offset = g.to;
                p.object_call = Some(([DROPS; 2], Callback::VenomDrop));
                let target = t.frame.targets.handle(0);
                g.ground = h.api.as_deref().map_or(0.0, |a| a.chr_position(target)[1]);
                g.spatters = 0;
                g.burst_in = -1;
            }
            t.frame.parts[g.shot].offset = arc(g.from, g.to, g.along);
            g.along += self.space.f32(0x1000_529c);
            if g.along >= 1.0 {
                g.landed = true;
                end = TaskEnd::Free;
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.geneaux = Some(g);
        }
        end
    }

    /// 100019d0 (0246): a drop of the burst that has reached the ground goes, and leaves a spatter (part record 3) there
    /// while fewer than twelve do.
    pub(super) fn venom_drop(
        &mut self,
        f: &mut Frame<Job, Callback>,
        g: &mut Geneaux,
        h: &mut Host,
        i: usize,
        drop: u32,
    ) {
        let p = &f.parts[i];
        let (scale, offset) = (&p.part.place[8..11], p.offset);
        let of = |k: usize| self.space.f32(drop + 0xe0 + k as u32 * 4) * scale[k] + offset[k];
        let at = [of(0), of(1), of(2)];
        if at[1] < g.ground {
            return;
        }
        if g.spatters < SPATTERS {
            g.spatters += 1;
            let below = self.space.f32(0x1000_52b8);
            let n = self.file_part(f, h, 3, 0x1000_52ac, 0, None);
            f.parts[n].offset = [at[0], g.ground - below, at[2], 1.0];
        }
        self.space.set_u32(drop + 0xc, 0xffff_0000);
    }

    /// The end tasks (0246 100017d0, 0247 100017a0, 0248 10001650): the attacker's motions and the parts, each every
    /// frame. Staccato's held hits land once its sprays are done (0x3bc with 2). With both done (and Venom's shot
    /// landed) three frames more.
    pub(super) fn geneaux_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let Some(mut g) = od.geneaux.take() else {
            t.overdrive = Some(od);
            return;
        };
        let moved = self.step_motions(t, &mut od, h);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::VenomDrop => {
                let drop = f.object;
                e.venom_drop(f, &mut g, h, i, drop);
            }
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        let kind = od.layout.kind;
        if kind == Overdrive::StaccatoSprays && none && !g.landed {
            if let Some(api) = h.api.as_deref_mut() {
                api.set_damage_all(t.frame.targets.attacker, -5, 2);
            }
            g.landed = true;
        }
        let there = kind != Overdrive::VenomShot || g.landed;
        od.geneaux = Some(g);
        t.overdrive = Some(od);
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
    fn the_shot_flies_over_and_lands() {
        let (from, to) = ([0.0, -45.0, 0.0, 1.0], [100.0, -5.0, 20.0, 1.0]);
        assert_eq!(arc(from, to, 0.0), from);
        assert_eq!(arc(from, to, 1.0), to);
        // Half way: the middle, 15 higher (y goes down).
        assert_eq!(arc(from, to, 0.5), [50.0, -40.0, 10.0, 1.0]);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, records) in [(246, 4), (247, 1), (248, 2)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert_ne!(e.group, 0, "{magic}: particle group");
            let list = e.space.u32(e.group + 0x10);
            for k in 0..records {
                assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
            }
        }
    }
}
