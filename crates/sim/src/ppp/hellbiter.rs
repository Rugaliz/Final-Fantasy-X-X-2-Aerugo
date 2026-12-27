//! Hellbiter: three serpents of the effect's own come out of the ground under the targets and bite them, one from the one side and
//! the other, twice each. 0349: the attacker rises and sinks among dust round it; 0591: without that.
//!
//! Decompiles: work/decomp/magic0349, magic0591.

use super::battle_magic::{Callback, Job, Light, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::overdrives::{MotionSeq, OverdriveState, Shake, turned};
use super::sdk::TaskEnd;
use super::timeline::Script;
use crate::chr::elements::{IDENTITY, Mat, rot_x, rot_y, rot_z};

/// Its tasks: the timeline with all motions; a bite (its number); the parts and the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiteJob {
    Timeline,
    Bite(usize),
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiteStep {
    Serpents,
    Dark,
    Bites,
    Light,
}

impl BiteStep {
    pub fn of(magic: u32, f: u32) -> Option<BiteStep> {
        Some(match (magic, f) {
            (349, 0x1000_4980) | (591, 0x1000_48d0) => BiteStep::Serpents,
            (349, 0x1000_4b00) | (591, 0x1000_4a50) => BiteStep::Dark,
            (349, 0x1000_54c0) | (591, 0x1000_4f30) => BiteStep::Bites,
            (349, 0x1000_4ed0) | (591, 0x1000_5110) => BiteStep::Light,
            _ => return None,
        })
    }
}

/// The part callbacks: the bite's part at its serpent's mouth, once; the target staggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiteCall {
    Mouth(u32),
    Staggers,
}

/// What differs from file to file: the timeline, a bite's sounds, a serpent's motions; the dust as the attacker goes and as it
/// comes back (its delays and places), the frames before the light does.
struct Bites {
    script: u32,
    sounds: u32,
    serpent: u32,
    dust: Option<[(u32, u32); 2]>,
    light_waits: i32,
}

impl Bites {
    fn of(magic: u32) -> Bites {
        if magic == 591 {
            Bites {
                script: 0x1000_71e0,
                sounds: 0x1000_71b8,
                serpent: 0x1000_71d0,
                dust: None,
                light_waits: 0,
            }
        } else {
            Bites {
                script: 0x1000_82a0,
                sounds: 0x1000_81c8,
                serpent: 0x1000_8290,
                dust: Some([(0x1000_8174, 0x1000_81e0), (0x1000_8850, 0x1000_8240)]),
                light_waits: 0x28,
            }
        }
    }
}

const SERPENTS: usize = 3;
const SERPENT_MODEL: u16 = 0x10af;
/// The element of a serpent its bite's part is at.
const MOUTH: u32 = 0x10;
/// The particle records: a bite's hit and its light at the mouth, the dust as the attacker goes and comes.
const HIT: u32 = 0;
const AT_MOUTH: u32 = 2;
const DUST: [u32; 2] = [2, 3];
const PUFFS: u32 = 5;
/// The scene's light while they bite.
const DARK: [f32; 4] = [0.5, f32::from_bits(0x3f26_6666), 0.5, 1.0];
const FULL: [f32; 4] = [1.0; 4];
const STAGGERS: i32 = 0xe;

#[derive(Debug, Clone, PartialEq, Default)]
struct Serpent {
    body: u32,
    matrix: Mat,
    place: [f32; 3],
    motions: MotionSeq,
}

/// A bite to come: the frames before it, the serpent and target it is of, whether it is the target's second.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bite {
    wait: i32,
    of: usize,
    again: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hellbiter {
    turn: f32,
    /// The attacker's place on the ground.
    place: [f32; 4],
    serpents: Vec<Serpent>,
    bites: Vec<Bite>,
    told: bool,
}

impl Effect {
    /// 100056a0 with 100047a0.
    pub(super) fn hellbiter_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let mut s = Hellbiter::default();
        if let Some(api) = h.api.as_deref_mut() {
            let body = t.frame.targets.attacker_handle;
            let at = api.chr_position(body);
            s.turn = turned(api.chr_facing(body));
            s.place = [at[0], api.chr_ground(body), at[2], 1.0];
            api.display_set(4);
        }
        od.hellbiter = Some(Box::new(s));
        // (No motions until the timeline has some.)
        od.motions.done = true;
        od.script = Script { pc: Bites::of(self.magic).script, ..Script::default() };
        t.frame.tasks.add(1, Job::Hellbiter(BiteJob::Timeline));
        t.frame.tasks.add(2, Job::Hellbiter(BiteJob::Parts));
    }

    pub(super) fn hellbiter_job(&mut self, t: &mut Toolkit, h: &mut Host, job: BiteJob) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let end = match job {
            BiteJob::Timeline => self.hellbiter_timeline(t, &mut od, h),
            BiteJob::Bite(n) => self.hellbiter_bite(t, &mut od, h, n),
            BiteJob::Parts => {
                let mut frame = std::mem::take(&mut t.frame);
                let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| {
                    let Callback::Hellbiter(call) = c else { return e.toolkit_callback(f, h, i, c) };
                    let Some(api) = h.api.as_deref_mut() else { return };
                    match call {
                        BiteCall::Mouth(body) => {
                            let ground = f.parts[i].offset[1];
                            match element_point(api, body, MOUTH, [0.0, 0.0, 0.0, 1.0]) {
                                Some(p) => f.parts[i].offset = [p[0], ground, p[2], 1.0],
                                None => log::error!("GAP: effect {}: a serpent has no mouth yet", e.magic),
                            }
                            f.parts[i].each_frame = None;
                        }
                        BiteCall::Staggers => api.damage_motion(f.parts[i].value as u8, STAGGERS, 1),
                    }
                });
                t.frame = frame;
                if none
                    && od.hellbiter.as_ref().is_some_and(|s| s.told)
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                TaskEnd::Keep
            }
        };
        t.overdrive = Some(od);
        end
    }

    /// 100046c0: the timeline, the attacker's motions and the serpents', each serpent where it is; all over, they go (100048a0).
    fn hellbiter_timeline(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> TaskEnd {
        let told = self.step_overdrive_script(t, od, h);
        let moved = self.step_motions(t, od, h);
        let Some(mut s) = od.hellbiter.take() else { return TaskEnd::Free };
        for serpent in &mut s.serpents {
            let mut list = serpent.motions;
            self.step_motion_list(t, &mut list, h);
            serpent.motions = list;
            serpent.matrix[12..15].copy_from_slice(&serpent.place);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_org(serpent.body, Some(serpent.matrix));
            }
        }
        s.told = told && moved;
        let over = s.told;
        if over && let Some(api) = h.api.as_deref_mut() {
            for serpent in s.serpents.drain(..) {
                api.hide_effect(serpent.body, true);
                api.free_effect_body(serpent.body);
            }
        }
        od.hellbiter = Some(s);
        if over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    pub(super) fn hellbiter_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: BiteStep,
    ) {
        let Some(mut s) = od.hellbiter.take() else { return };
        let file = Bites::of(self.magic);
        match step {
            BiteStep::Serpents => {
                if let Some(api) = h.api.as_deref_mut() {
                    for _ in 0..SERPENTS {
                        let body = api.effect_body(SERPENT_MODEL);
                        api.set_chr_clip(body, false);
                        let matrix = api.chr_root(body).unwrap_or(IDENTITY);
                        api.set_org(body, Some(matrix));
                        api.hide_effect(body, true);
                        let motions = MotionSeq { done: true, ..MotionSeq::default() };
                        s.serpents.push(Serpent { body, matrix, place: [0.0; 3], motions });
                    }
                }
            }
            BiteStep::Dark => {
                if let Some([dust, _]) = file.dust {
                    self.hellbiter_dust(t, &s, h, DUST[0], dust);
                    od.shakes.push(Shake {
                        x: [0.0, 0.2, 0.0],
                        y: [5.0, 5.0, 0.0],
                        t: 0.0,
                        step: 0.04,
                        delay: 0xc,
                        frames: 0x19,
                        flags: 3,
                    });
                    t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
                }
                light_goes(t, FULL, DARK, 0);
            }
            BiteStep::Bites => {
                // A serpent and two bites for each target.
                for k in 0..t.frame.targets.slots.len().min(s.serpents.len()) {
                    for again in [false, true] {
                        let n = k as i32 + if again { SERPENTS as i32 } else { 0 };
                        s.bites.push(Bite { wait: h.crt.rand() % 6 + n * 10, of: k, again });
                        t.frame.tasks.add(1, Job::Hellbiter(BiteJob::Bite(s.bites.len() - 1)));
                    }
                }
            }
            BiteStep::Light => {
                if let Some([_, dust]) = file.dust {
                    self.hellbiter_dust(t, &s, h, DUST[1], dust);
                }
                light_goes(t, DARK, FULL, file.light_waits);
            }
        }
        od.hellbiter = Some(s);
    }

    /// Five puffs of dust before the attacker.
    fn hellbiter_dust(
        &mut self,
        t: &mut Toolkit,
        s: &Hellbiter,
        h: &mut Host,
        record: u32,
        (delays, places): (u32, u32),
    ) {
        for n in 0..PUFFS {
            let size = (self.reel_unit(h, 0.5) + 1.0) * 0.15;
            let mut p = self.start_sdk_part(h, record, size, 0, None);
            p.delay = self.space.u32(delays + 4 * n) as i32;
            p.turn[1] = s.turn;
            p.offset = s.place;
            p.origin = std::array::from_fn(|k| self.space.f32(places + 0x10 * n + 4 * k as u32));
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
    }

    /// 100050e0: a bite: the serpent under its target, from the one side or the other, its light, the hit six frames on.
    fn hellbiter_bite(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        n: usize,
    ) -> TaskEnd {
        let Some(mut s) = od.hellbiter.take() else { return TaskEnd::Free };
        let file = Bites::of(self.magic);
        let bite = &mut s.bites[n];
        if 0 < bite.wait {
            bite.wait -= 1;
            od.hellbiter = Some(s);
            return TaskEnd::Keep;
        }
        let Bite { of, again, .. } = *bite;
        let (target, slot) = (t.frame.targets.handle(of as i32), t.frame.targets.slots[of]);
        let (turn, ground) = (s.turn, s.place[1]);
        // (Its place's y waits for the mouth.)
        let mut p = self.start_sdk_part(h, AT_MOUTH, 0.1, 0, None);
        p.delay = 2;
        p.turn[1] = turn;
        p.offset[1] = ground - 0.5;
        let (at, under) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(target), a.chr_ground(target)));
        let Some(serpent) = s.serpents.get_mut(of) else { return TaskEnd::Free };
        p.each_frame = Some(Callback::Hellbiter(BiteCall::Mouth(serpent.body)));
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);

        serpent.place = [at[0], under, at[2]];
        let other_side = h.crt.rand() & 1 == 0;
        serpent.motions = MotionSeq {
            list: file.serpent,
            target: -1,
            slot: t.frame.targets.attacker,
            handle: serpent.body,
            at: -1,
            wait: 1,
            mode: 2,
            ..MotionSeq::default()
        };
        let round = self.reel_random(h, std::f32::consts::FRAC_PI_4)
            + if other_side { std::f32::consts::PI } else { 0.0 };
        if let Some(api) = h.api.as_deref_mut() {
            // 10001390: the model's own size.
            let (size, body) = (api.data_scale(serpent.body) * 0.001, api.body_scale(serpent.body));
            let mut m = IDENTITY;
            (m[0], m[5], m[10]) = (size * body[0], size * body[1], size * body[2]);
            serpent.matrix = rot_y(&rot_x(&rot_z(&m, 0.0), 0.0), super::machines::wrapped(round));
            api.set_org(serpent.body, Some(serpent.matrix));
            api.hide_effect(serpent.body, false);
        }

        let call = match (again, other_side) {
            (true, _) => Callback::TargetHits,
            (false, true) => Callback::Hellbiter(BiteCall::Staggers),
            (false, false) => Callback::TargetHitsHeld,
        };
        let size = (self.reel_random(h, 0.2) + 1.0) * 0.13;
        let mut p = self.start_sdk_part(h, HIT, size, 0, Some(call));
        p.delay = 6;
        p.turn[1] = turn;
        p.offset = [at[0], under - 10.0, at[2], 1.0];
        p.value = u32::from(slot);
        p.sounds = Some(self.file_sounds(&mut t.frame, file.sounds));
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        od.hellbiter = Some(s);
        TaskEnd::Free
    }
}

/// The scene's light goes from one level to another in thirty frames.
fn light_goes(t: &mut Toolkit, from: [f32; 4], to: [f32; 4], delay: i32) {
    t.lights.push(Light {
        from,
        to,
        offsets_from: [0; 4],
        offsets_to: [0; 4],
        offsets: false,
        delay,
        left: 0x1e,
        frames: 0x1e,
    });
    t.frame.tasks.add(1, Job::Light(t.lights.len() - 1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load_and_their_timelines_are_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, calls) in [(349, vec![1, 9, 12, 21]), (591, vec![1, 3, 6, 9])] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in [0, 2, 3] {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            let b = Bites::of(magic);
            let steps: Vec<_> =
                calls.iter().map(|n| BiteStep::of(magic, e.space.u32(b.script + 4 * n))).collect();
            let all = [BiteStep::Serpents, BiteStep::Dark, BiteStep::Bites, BiteStep::Light];
            assert_eq!(steps, all.map(Some).to_vec(), "{magic}");
            assert_eq!([0, 4].map(|k| e.space.u32(b.serpent + k)), [0xb4, 0xffff_fffe], "{magic}");
            assert_eq!([0, 12].map(|k| e.space.u32(b.sounds + k)), [1, 5], "{magic}");
        }
    }
}
