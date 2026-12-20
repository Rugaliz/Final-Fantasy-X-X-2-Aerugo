//! 0303 (cdsp0700, after the battle with Tros): its body drifts and fades, bubbling, before a camera of the effect's that
//! goes round it. Two timelines, the body's motions, two parts. Decompile: work/decomp/magic0303.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, motion, path_point};
use super::sdk::TaskEnd;
use super::sins_pull::BlurRamp;
use super::timeline::Script;

const MOTIONS: u32 = 0x1000_8024;
const SOUNDS: u32 = 0x1000_80c0;
const SCALE: u32 = 0x1000_730c;
/// The body's timeline, and the camera's and the blur's.
const BODY_TIMELINE: u32 = 0x1000_877c;
const CAMERA_TIMELINE: u32 = 0x1000_8730;
/// The camera's two ways (three floats a point), each taken in as many frames.
const FIRST_WAY: (u32, usize) = (0x1000_8044, 5);
const SECOND_WAY: (u32, usize) = (0x1000_87a4, 4);
const WAY_FRAMES: i32 = 0x78;

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrosStep {
    /// The motion blur in over 0x50 frames, then held at 0x28.
    BlurIn,
    BlurHold,
    FirstWay,
    SecondWay,
    /// The camera before the body, then its target going up and easing.
    Front,
    LookUp,
    /// Each frame: the body up by 0.09, then down ever faster.
    Rise,
    Fall,
    Burst,
}

impl TrosStep {
    pub(super) fn of(addr: u32) -> Option<TrosStep> {
        Some(match addr {
            0x1000_1480 => TrosStep::BlurIn,
            0x1000_14b0 => TrosStep::BlurHold,
            0x1000_1660 => TrosStep::FirstWay,
            0x1000_16a0 => TrosStep::SecondWay,
            0x1000_16e0 => TrosStep::Front,
            0x1000_1730 => TrosStep::LookUp,
            0x1000_14d0 => TrosStep::Rise,
            0x1000_1540 => TrosStep::Fall,
            0x1000_15c0 => TrosStep::Burst,
            _ => return None,
        })
    }
}

/// A way the camera takes: its points, how far along it is, the step and the frames left.
#[derive(Debug, Clone, PartialEq)]
struct Way {
    points: Vec<[f32; 4]>,
    along: f32,
    step: f32,
    left: i32,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TrosEnd {
    body: Script,
    camera: u32,
    /// (Let go at the end: the camera stays where it was put last.)
    filming: bool,
    eye: [f32; 4],
    target: [f32; 4],
    way: Option<Way>,
    /// The target's speed, its change a frame, the frames left.
    look: ([f32; 3], [f32; 3], i32),
    fall: f32,
}

impl Effect {
    /// 100017a0.
    pub(super) fn tros_end_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let middle = [at[0], api.chr_point(handle, 6)[1], at[2], 1.0];
        // (The battle's special camera is left alone: the body is an actor's, not a battle record's.)
        let camera = api.camera_get(0, 0, 7);
        api.camera_move_stop(camera, 0);
        api.camera_move_stop(camera, 1);
        let scale = self.file_f32(SCALE);
        let mut p = self.start_sdk_part(h, 1, scale, 0, None);
        p.offset = middle;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        od.motions = motion(t, MOTIONS, 1);
        od.script = Script { pc: CAMERA_TIMELINE, ..Script::default() };
        od.tros_end = Some(Box::new(TrosEnd {
            body: Script { pc: BODY_TIMELINE, ..Script::default() },
            camera,
            filming: true,
            eye: [f32::from_bits(0xc2b1_6666), 5.0, f32::from_bits(0x425a_eb85), 1.0],
            target: middle,
            way: None,
            look: ([0.0; 3], [0.0; 3], 0),
            fall: 0.0,
        }));
        t.frame.tasks.add(1, Job::TrosCamera);
        let sounds = self.file_sounds(&mut t.frame, SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        // (Its pool of 0x200 sprites: nothing in the file takes one.)
        t.frame.tasks.add(2, Job::TrosEnd);
    }

    /// 10001f60.
    pub(super) fn tros_camera(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(c) = t.overdrive.as_mut().and_then(|od| od.tros_end.as_mut()) else { return TaskEnd::Free };
        if !c.filming {
            return TaskEnd::Free;
        }
        let (speed, change, left) = &mut c.look;
        if *left > 0 {
            for k in 0..3 {
                speed[k] += change[k];
                c.target[k] += speed[k];
            }
            *left -= 1;
        }
        if let Some(w) = c.way.as_mut() {
            w.left -= 1;
            let n = w.points.len();
            if w.left == 0 {
                c.eye[..3].copy_from_slice(&w.points[n - 1][..3]);
                c.way = None;
            } else {
                w.along += w.step;
                for k in 0..3 {
                    c.eye[k] = path_point(&w.points, k, n, w.along);
                }
            }
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.camera_set_vec(c.camera, 1, c.eye);
            api.camera_set_vec(c.camera, 0, c.target);
            api.camera_set_roll(c.camera, 0.0);
            api.camera_set_distance(c.camera, 1024.0);
        }
        TaskEnd::Keep
    }

    /// A function of its timelines.
    pub(super) fn tros_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: TrosStep,
    ) {
        let handle = t.frame.targets.attacker_handle;
        if step == TrosStep::BlurIn {
            Self::add_blur(
                t,
                od,
                BlurRamp { from: 0, to: 0x50, delay: 0, left: 0x50, frames: 0x50, flags: 0 },
            );
            return;
        }
        let Some(c) = od.tros_end.as_mut() else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        match step {
            TrosStep::BlurIn => {}
            TrosStep::BlurHold => api.blur(0x28),
            TrosStep::FirstWay | TrosStep::SecondWay => {
                let (from, n) = if step == TrosStep::FirstWay { FIRST_WAY } else { SECOND_WAY };
                let point = |k: u32| {
                    let at = |c: u32| self.space.f32(from + 0xc * k + 4 * c);
                    [at(0), at(1), at(2), 1.0]
                };
                c.way = Some(Way {
                    points: (0..n as u32).map(point).collect(),
                    along: 0.0,
                    step: n as f32 / WAY_FRAMES as f32,
                    left: WAY_FRAMES,
                });
            }
            TrosStep::Front => {
                c.way = None;
                c.eye = [f32::from_bits(0xbd94_e3bd), 14.0, f32::from_bits(0xc2a9_f206), 1.0];
                c.target[1] += 4.0;
            }
            TrosStep::LookUp => {
                c.look =
                    ([0.0, f32::from_bits(0xbeb8_51ec), 0.0], [0.0, f32::from_bits(0x3b44_9ba6), 0.0], 0x78);
            }
            TrosStep::Rise | TrosStep::Fall => {
                let p = api.chr_position(handle);
                let y = if step == TrosStep::Rise {
                    p[1] - 0.09
                } else {
                    c.fall += 0.005;
                    c.fall + p[1]
                };
                api.place_chr(handle, [p[0], y, p[2]]);
            }
            TrosStep::Burst => {
                let at = api.chr_position(handle);
                let up = api.chr_point(handle, 6)[1];
                let scale = self.file_f32(SCALE);
                // (At its frame 8 the body fades out over 16 and its bind effect is reset.)
                let mut p = self.start_sdk_part(h, 0, scale, 8, Some(Callback::ShadeFade(0x10)));
                p.offset = [at[0], up + 5.0, at[2], 1.0];
                t.frame.parts.push(p);
                t.frame.list_part(t.frame.parts.len() - 1);
            }
        }
    }

    /// 10001370: the motions, the two timelines and the parts; all done, the camera let go and the body hidden.
    pub(super) fn tros_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(c) = od.tros_end.as_mut() {
                std::mem::swap(&mut od.script, &mut c.body);
            }
        };
        swap(&mut od);
        let body = self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let camera = self.step_overdrive_script(t, &mut od, h);
        let aim = od.aim;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        if !(none && moved && body && camera) {
            return false;
        }
        if let Some(c) = t.overdrive.as_mut().and_then(|od| od.tros_end.as_mut()) {
            c.filming = false;
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.hide_effect(t.frame.targets.attacker_handle, true);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file holds its two parts, motions, sounds and ways, and every function its timelines call is known.
    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0303.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(303, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..2).all(|k| e.space.u32(records + 4 * k) != 0));
        assert_eq!(e.space.f32(SCALE), 0.4);
        assert_eq!(e.space.u32(MOTIONS), 0x1065_1014);
        assert_eq!([0, 12, 24].map(|o| e.space.u32(SOUNDS + o)), [2, 3, 2]);
        for (way, (from, n)) in [FIRST_WAY, SECOND_WAY].into_iter().enumerate() {
            let heights = (0..n as u32).map(|k| e.space.f32(from + 0xc * k + 4));
            assert!(heights.into_iter().all(|y| y == [-15.0, -7.0][way]));
        }
        // (Opcodes 7 and 9 call a function; 0 waits; 12 ends.)
        for mut pc in [BODY_TIMELINE, CAMERA_TIMELINE] {
            loop {
                match e.space.u16(pc) {
                    0 => pc += 4,
                    7 | 9 => {
                        assert!(TrosStep::of(e.space.u32(pc + 4)).is_some(), "{pc:#x}");
                        pc += 8;
                    }
                    12 => break,
                    op => panic!("opcode {op} at {pc:#x}"),
                }
            }
        }
    }
}
