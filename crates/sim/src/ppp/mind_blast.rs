//! 0352 Mind Blast: a light gathers at the attacker's two eyes, then before the camera; the picture as it stands is kept, the
//! screen goes white, and the kept picture bursts away before the camera with a blur from its middle.
//!
//! Decompile: work/decomp/magic0352.

use super::RenderCall;
use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, OverdriveState, turned};
use super::sdk::{Frame, TaskEnd};
use super::sins_pull::{Zoom, rigid_inverse};
use super::timeline::Script;
use super::vfx::Flash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MindJob {
    /// 10004c10 (kind 1): the timeline and the motions.
    Timeline,
    /// 10005020 (kind 0): the white screen.
    White,
    /// 10004c90 (kind 2): the parts, the end.
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MindStep {
    /// 10004db0, 10004f00, 10005410, 100056e0.
    Eyes,
    Gathers,
    Bursts,
    Hits,
}

impl MindStep {
    pub fn of(f: u32) -> Option<MindStep> {
        Some(match f {
            0x1000_4db0 => MindStep::Eyes,
            0x1000_4f00 => MindStep::Gathers,
            0x1000_5410 => MindStep::Bursts,
            0x1000_56e0 => MindStep::Hits,
            _ => return None,
        })
    }
}

/// A part five before the camera, every frame (10004e60); the one that shows the kept picture (10004f60).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MindCall {
    BeforeCamera,
    KeptBeforeCamera,
}

const SCRIPT: u32 = 0x1000_8780;
/// The attacker's eyes, and the size of the light there.
const EYES: [u32; 2] = [0x17, 0x1a];
const EYE_SIZE: u32 = 0x1000_72f0;
/// The sizes before the camera, times 1024 over the screen's distance.
const GATHER_SIZE: u32 = 0x1000_72ec;
const BURST_SIZE: u32 = 0x1000_72d4;
const WIDER: f32 = f32::from_bits(0x3faa_aaab);
/// The particle records: at the eyes, what gathers, what bursts (the first shows the kept picture).
const EYE: u32 = 0;
const GATHERING: u32 = 5;
const BURSTING: [u32; 4] = [4, 3, 2, 1];
/// The frames the screen is white, and those it goes in (of sixty from all of it).
const WHITE: i32 = 12;
const WHITE_GOES: i32 = 30;
/// The models whose drawing words the file sets.
const MODELS: std::ops::Range<u32> = 3..0x36;
const MODEL_WORDS: [u32; 2] = [0x64a2_1a00, 6];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MindBlast {
    turn: f32,
    gathering: Option<usize>,
    /// The picture is to be kept this frame.
    keeps: bool,
    white: i32,
    white_goes: i32,
    told: bool,
}

impl Effect {
    /// 10005700 with 10004cd0.
    pub(super) fn mind_blast_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let list = self.space.u32(self.group + 0x14);
        for n in MODELS {
            let model = self.space.u32(list + 0x20 * n + 0x1c);
            crate::et::ops::batch_words(&mut self.space, model, MODEL_WORDS);
        }
        let mut m = MindBlast::default();
        if let Some(api) = h.api.as_deref_mut() {
            m.turn = turned(api.chr_facing(t.frame.targets.attacker_handle));
            api.display_set(4);
        }
        od.mind = Some(m);
        // (No motions until the timeline has some.)
        od.motions.done = true;
        od.script = Script { pc: SCRIPT, ..Script::default() };
        t.frame.tasks.add(1, Job::Mind(MindJob::Timeline));
        t.frame.tasks.add(2, Job::Mind(MindJob::Parts));
    }

    pub(super) fn mind_job(&mut self, t: &mut Toolkit, h: &mut Host, job: MindJob) -> TaskEnd {
        match job {
            MindJob::Timeline => {
                let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
                let told = self.step_overdrive_script(t, &mut od, h);
                let moved = self.step_motions(t, &mut od, h);
                let over = told && moved;
                if let Some(m) = od.mind.as_mut() {
                    m.told = over;
                }
                t.overdrive = Some(od);
                if over { TaskEnd::Free } else { TaskEnd::Keep }
            }
            MindJob::White => {
                let Some(m) = t.overdrive.as_mut().and_then(|od| od.mind.as_mut()) else {
                    return TaskEnd::Free;
                };
                if std::mem::take(&mut m.keeps) {
                    self.render.push(RenderCall::KeepFrame);
                }
                if 0 < m.white {
                    m.white -= 1;
                } else if m.white_goes < 1 {
                    return TaskEnd::Free;
                } else {
                    m.white_goes -= 1;
                }
                // (A quad one before the eye that covers all it sees, in its place among the unsorted effects.)
                let there = (m.white_goes * 0xff / 0x3c) as f32 * 0.007_812_5;
                let blend = super::programs::blend_state(0x48);
                self.render.push(RenderCall::Flash(Flash { rgba: [1.0, 1.0, 1.0, there], blend }));
                TaskEnd::Keep
            }
            MindJob::Parts => {
                let mut frame = std::mem::take(&mut t.frame);
                let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
                    Callback::Mind(call) => e.mind_call(f, h, i, call),
                    _ => e.toolkit_callback(f, h, i, c),
                });
                t.frame = frame;
                let told = t.overdrive.as_ref().and_then(|od| od.mind.as_ref()).is_some_and(|m| m.told);
                if none
                    && told
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                TaskEnd::Keep
            }
        }
    }

    fn mind_call(&mut self, f: &mut Frame<Job, Callback>, h: &Host, i: usize, call: MindCall) {
        let m = rigid_inverse(&h.view);
        let p = &mut f.parts[i];
        p.matrix = m;
        p.offset = [m[8] * 5.0 + m[12], m[9] * 5.0 + m[13], m[10] * 5.0 + m[14], 1.0];
        if call == MindCall::KeptBeforeCamera {
            self.render.push(RenderCall::ShowKeptFrame);
        }
    }

    /// A part before the camera of a size of the file's (its x `wider`), as far as the screen is now.
    fn mind_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        (record, size, wider): (u32, u32, f32),
        call: MindCall,
    ) -> usize {
        let far = h.api.as_deref().map_or(0.0, |a| a.camera_distance());
        let size = 1024.0 / far * self.file_f32(size);
        let mut p = self.start_sdk_part(h, record, size, 0, None);
        p.part.place[8] *= wider;
        p.each_frame = Some(Callback::Mind(call));
        p.mode = 2;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        i
    }

    pub(super) fn mind_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: MindStep,
    ) {
        let Some(m) = od.mind.as_mut() else { return };
        match step {
            MindStep::Eyes => {
                for element in EYES {
                    let i = self.file_part(&mut t.frame, h, EYE, EYE_SIZE, 0, None);
                    t.frame.parts[i].turn[1] = m.turn;
                    self.part_on_element(&mut t.frame, h, i, element, [0.0, 0.0, 0.0, 1.0]);
                }
            }
            MindStep::Gathers => {
                let part = (GATHERING, GATHER_SIZE, 1.0);
                m.gathering = Some(self.mind_part(t, h, part, MindCall::BeforeCamera));
            }
            MindStep::Bursts => {
                m.keeps = true;
                if let Some(i) = m.gathering.take() {
                    self.free_sdk_part(&mut t.frame, h, i);
                }
                for (n, record) in BURSTING.into_iter().enumerate() {
                    let call = if n == 0 { MindCall::KeptBeforeCamera } else { MindCall::BeforeCamera };
                    self.mind_part(t, h, (record, BURST_SIZE, WIDER), call);
                }
                od.fades.push(Fade {
                    from: [0xff, 0xff, 0xff, 0x80],
                    to: [0xff, 0xff, 0xff, 0],
                    delay: 0,
                    left: 12,
                    frames: 12,
                    hold: 0,
                    blend: 0x48,
                });
                t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
                od.zoom = Some(Zoom {
                    colour: [0x80, 0x80, 0x80, 0x30],
                    curve: [0.0, 0.05, 0.0],
                    frames: 0x32,
                    left: 0x32,
                    fades: 8,
                    delay: 0,
                    size: [0x100, 0xd0],
                    about: None,
                });
                t.frame.tasks.add(0, Job::PullZoom);
                (m.white, m.white_goes) = (WHITE, WHITE_GOES);
                t.frame.tasks.add(0, Job::Mind(MindJob::White));
            }
            MindStep::Hits => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(t.frame.targets.attacker, -5, 0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_timeline_is_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0352.dll")).unwrap();
        let e = Effect::load(352, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for n in 0..6 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "record {n}");
        }
        assert_eq!([EYE_SIZE, GATHER_SIZE, BURST_SIZE].map(|a| e.space.f32(a)), [0.35, 0.008, 0.000_157]);
        // Its calls (opcode 7) among its waits.
        let calls: Vec<_> = [8, 11, 14, 17].map(|n| MindStep::of(e.space.u32(SCRIPT + 4 * n))).to_vec();
        assert_eq!(
            calls,
            [MindStep::Eyes, MindStep::Gathers, MindStep::Bursts, MindStep::Hits].map(Some).to_vec()
        );
    }
}
