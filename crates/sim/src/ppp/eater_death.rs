//! 0253 (mihn02_00, the Chocobo Eater's death): the body drawn back along a curve to the cliff's edge, bursts about it,
//! then it drops 300 down the cliff under a camera of the effect's and a growing screen shake. One timeline, the
//! toolkit's camera (record 0), a mover task with the body's motions, five parts. Decompile: work/decomp/magic0253
//! (100018a0 / 100018e0 / 10001930 need decomp_dll.py's forced function starts).

use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{MotionSeq, OverdriveState, Shake, motion, path_point_by, turned};
use super::sdk::TaskEnd;
use super::timeline::Script;

const SCRIPT: u32 = 0x1000_8620;
/// The mover's motions; its curve's first middle (the second and third are the set-up's constants).
const MOTIONS: u32 = 0x1000_8040;
const FIRST_MIDDLE: u32 = 0x1000_72b8;
/// The parts' scales (0.48, 0.8, 0.6, 0.5); half; the burst's drops.
const SCALE_A: u32 = 0x1000_72a8;
const SCALE_B: u32 = 0x1000_72bc;
const SCALE_C: u32 = 0x1000_72b4;
const HALF: u32 = 0x1000_72b0;
const LOWER: u32 = 0x1000_72e0;
const HIGHER: u32 = 0x1000_72d8;
/// The camera's two ways (three floats a point; the eye's and the target's).
const EYE_WAY: u32 = 0x1000_8024;
const TARGET_WAY: u32 = 0x1000_85f8;

/// The functions its timeline calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EaterStep {
    /// The five parts about the body (100013d0).
    Bursts,
    /// The mover again: down 300 over 50 frames; gravity and the walk mesh off (10001710).
    Drop,
    /// The camera's eye and target (100018a0).
    Close,
    /// The frame callback: a shake ramp each frame on one shared record (100018e0).
    Shakes,
    /// The camera's eye and target along their ways (10001930).
    Ways,
}

impl EaterStep {
    pub(super) fn of(addr: u32) -> Option<EaterStep> {
        Some(match addr {
            0x1000_13d0 => EaterStep::Bursts,
            0x1000_1710 => EaterStep::Drop,
            0x1000_18a0 => EaterStep::Close,
            0x1000_18e0 => EaterStep::Shakes,
            0x1000_1930 => EaterStep::Ways,
            _ => return None,
        })
    }
}

/// A camera channel's way (kind 3, 10002520): the file's points from `from`, `n` of them, `along` going on by
/// `step` for `left` frames (the curve reads the file's words as the original does).
#[derive(Debug, Clone, PartialEq)]
struct Way {
    from: u32,
    n: i32,
    along: f32,
    step: f32,
    left: i32,
}

/// The body's mover (10004370's record at 100c9e70, run by 10004620): from `start` along the quartic of `points`
/// (offsets from it) to `end`, its motions run along.
#[derive(Debug, Clone, PartialEq)]
struct Mover {
    slot: u8,
    start: [f32; 4],
    end: [f32; 4],
    points: [[f32; 4]; 5],
    along: f32,
    step: f32,
    frames: i32,
    wait: i32,
    flags: u16,
    motions: MotionSeq,
    /// Its task still runs (it frees itself once its curve and motions are both over).
    running: bool,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct EaterDeath {
    camera: u32,
    /// The camera task runs (freed at the end).
    filming: bool,
    eye: [f32; 4],
    target: [f32; 4],
    eye_way: Option<Way>,
    target_way: Option<Way>,
    mover: Mover,
    /// The shared shake record's index once the frame callback has made it.
    shake: Option<usize>,
}

/// 10004620's curve: u⁴·p0 + 4u³t·p1 + 4u²t²·p2 + 4ut³·p3 + t⁴·p4 (the file's own weights), x, y and z.
fn quartic(p: &[[f32; 4]; 5], k: f32) -> [f32; 3] {
    let r = 1.0 - k;
    let (kk, rr) = (k * k, r * r);
    std::array::from_fn(|c| {
        r * k * rr * 4.0 * p[1][c]
            + rr * rr * p[0][c]
            + kk * rr * 4.0 * p[2][c]
            + kk * r * k * 4.0 * p[3][c]
            + kk * kk * p[4][c]
    })
}

impl Effect {
    /// One step of a kind-3 way (10002520): its last frame puts the last point (the way ends), else the curve.
    fn eater_way(&self, w: &mut Way, out: &mut [f32; 4]) -> bool {
        w.left -= 1;
        let point =
            |e: &Effect, k: i32, c: usize| e.space.f32(w.from.wrapping_add((0xc * k + 4 * c as i32) as u32));
        if w.left == 0 {
            for (c, o) in out.iter_mut().enumerate().take(3) {
                *o = point(self, w.n - 1, c);
            }
            return false;
        }
        w.along += w.step;
        for (c, o) in out.iter_mut().enumerate().take(3) {
            *o = path_point_by(|k| point(self, k, c), w.n, w.along);
        }
        true
    }

    /// 100019c0: the mover toward the cliff's edge (10004370: (−194, 0, 60) over 28 frames, middles 0.7, 1.3,
    /// 0.99, the motions at 10008040), the attacker's bind effects reset (0x834), the toolkit's camera (10001bc0;
    /// record 0 from (−376, 65, 199) at (−199, −5, 64)), the timeline, the main task.
    pub(super) fn eater_death_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let f = t.frame.targets.clone();
        let Some(api) = h.api.as_deref_mut() else { return };
        let start = api.home_place_now(f.attacker);
        let end = [f32::from_bits(0xc342_0000), 0.0, f32::from_bits(0x4270_0000), 1.0];
        let d: [f32; 4] = std::array::from_fn(|c| end[c] - start[c]);
        let scaled = |k: f32| [d[0] * k, d[1] * k, d[2] * k, 1.0];
        let middle = self.file_f32(FIRST_MIDDLE);
        let mover = Mover {
            slot: f.attacker,
            start: [start[0], start[1], start[2], start[3]],
            end,
            points: [
                [0.0, 0.0, 0.0, 1.0],
                scaled(middle),
                scaled(f32::from_bits(0x3fa6_6666)),
                scaled(f32::from_bits(0x3f7d_70a4)),
                [d[0], d[1], d[2], 1.0],
            ],
            along: 0.0,
            step: f32::from_bits(0x3d12_4925),
            frames: 0x1c,
            wait: 0,
            flags: 0,
            motions: motion(t, MOTIONS, u16::from(f.actor)),
            running: true,
        };
        t.frame.tasks.add(1, Job::EaterMover);
        if let Some(m) = h.et.as_deref_mut() {
            m.reset_bind_effect(f.attacker_handle);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        let camera = api.camera_get(0, 0, 7);
        api.camera_move_stop(camera, 0);
        api.camera_move_stop(camera, 1);
        if !f.actor {
            api.special_camera_pause(1);
        }
        t.frame.tasks.add(1, Job::EaterCamera);
        od.script = Script { pc: SCRIPT, ..Script::default() };
        od.eater = Some(Box::new(EaterDeath {
            camera,
            filming: true,
            eye: [f32::from_bits(0xc3bc_0000), f32::from_bits(0x4282_0000), f32::from_bits(0x4347_0000), 1.0],
            target: [
                f32::from_bits(0xc347_0000),
                f32::from_bits(0xc0a0_0000),
                f32::from_bits(0x4280_0000),
                1.0,
            ],
            eye_way: None,
            target_way: None,
            mover,
            shake: None,
        }));
        t.frame.tasks.add(0, Job::EaterEnd);
    }

    /// 10001f20 for record 0 (the toolkit's camera; the others are never on): its ways, then the eye and target,
    /// no roll, the distance 1024.
    pub(super) fn eater_camera(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut c) = t.overdrive.as_mut().and_then(|od| od.eater.take()) else { return TaskEnd::Free };
        if !c.filming {
            if let Some(od) = t.overdrive.as_mut() {
                od.eater = Some(c);
            }
            return TaskEnd::Free;
        }
        if let Some(mut w) = c.target_way.take() {
            let mut out = c.target;
            if self.eater_way(&mut w, &mut out) {
                c.target_way = Some(w);
            }
            c.target[..3].copy_from_slice(&out[..3]);
        }
        if let Some(mut w) = c.eye_way.take() {
            let mut out = c.eye;
            if self.eater_way(&mut w, &mut out) {
                c.eye_way = Some(w);
            }
            c.eye[..3].copy_from_slice(&out[..3]);
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.camera_set_vec(c.camera, 1, c.eye);
            api.camera_set_vec(c.camera, 0, c.target);
            api.camera_set_roll(c.camera, 0.0);
            api.camera_set_distance(c.camera, 1024.0);
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.eater = Some(c);
        }
        TaskEnd::Keep
    }

    /// 10004620: the mover's frame — after its wait (its motions run then with flag 1), the frames count down;
    /// the body at the end, or along the curve (0x3fc); its motions; both over, it frees itself.
    pub(super) fn eater_mover(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut c) = od.eater.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let m = &mut c.mover;
        let mut end = TaskEnd::Keep;
        if m.wait > 0 {
            if m.flags & 1 != 0 {
                std::mem::swap(&mut od.motions, &mut m.motions);
                self.step_motions(t, &mut od, h);
                std::mem::swap(&mut od.motions, &mut m.motions);
            }
            m.wait -= 1;
        } else {
            if m.frames > 0 {
                m.frames -= 1;
            }
            let place = if m.frames < 1 {
                m.end
            } else {
                m.along += m.step;
                let b = quartic(&m.points, m.along);
                // (Its w is the start's plus a word the original leaves unset; 0x3fc reads x, y and z only.)
                [m.start[0] + b[0], m.start[1] + b[1], m.start[2] + b[2], m.start[3]]
            };
            if let Some(api) = h.api.as_deref_mut() {
                api.set_place(m.slot, place);
            }
            if m.frames == 0 {
                m.frames = -1;
            }
            std::mem::swap(&mut od.motions, &mut m.motions);
            let moved = self.step_motions(t, &mut od, h);
            std::mem::swap(&mut od.motions, &mut m.motions);
            if m.frames < 1 && moved {
                m.flags |= 0x8000;
                m.running = false;
                end = TaskEnd::Free;
            }
        }
        od.eater = Some(c);
        t.overdrive = Some(od);
        end
    }

    /// A function of its timeline.
    pub(super) fn eater_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: EaterStep,
    ) {
        let Some(mut c) = od.eater.take() else { return };
        let f = t.frame.targets.clone();
        let handle = f.attacker_handle;
        match step {
            EaterStep::Bursts => {
                // Each: the part, then its offset at the body's place (0x418), turned as the body faces (0x534).
                let facing = |h: &mut Host| turned(h.api.as_deref().map_or(0.0, |a| a.chr_facing(handle)));
                let at = |h: &mut Host| h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
                let point_y = |h: &mut Host| h.api.as_deref().map_or(0.0, |a| a.chr_point(handle, 6)[1]);
                let scale = self.file_f32(SCALE_A);
                let mut a = self.start_sdk_part(h, 2, scale, 0, None);
                let p = at(h);
                // (10002bf0: the model's height times its y scale.)
                let tall =
                    h.api.as_deref().map_or(0.0, |x| x.body_scale(handle)[1] * x.chr_model_height(handle));
                let y = point_y(h) - tall * self.file_f32(HALF);
                a.offset = [p[0], y, p[2], 1.0];
                a.turn[1] = facing(h);
                a.offset[1] -= self.file_f32(LOWER);
                a.origin[0] = f32::from_bits(0xc1a0_0000);
                a.origin[2] = f32::from_bits(0x41a0_0000);
                self.eater_part(t, a);
                let scale = self.file_f32(SCALE_B);
                let mut b = self.start_sdk_part(h, 0, scale, 0, None);
                b.delay = 0x30;
                let p = at(h);
                b.offset = [p[0], point_y(h), p[2], 1.0];
                b.turn[1] = facing(h);
                b.offset[1] += self.file_f32(HIGHER);
                b.origin[2] = f32::from_bits(0x41a0_0000);
                self.eater_part(t, b);
                let scale = self.file_f32(SCALE_C);
                let mut p4 = self.start_sdk_part(h, 4, scale, 0, None);
                p4.delay = 0x30;
                let p = at(h);
                p4.offset = [p[0], point_y(h), p[2], 1.0];
                p4.turn[1] = facing(h);
                self.eater_part(t, p4);
                let mut d = self.start_sdk_part(h, 1, scale, 0, None);
                d.delay = 100;
                d.offset[..3].copy_from_slice(&[
                    f32::from_bits(0xc342_0000),
                    f32::from_bits(0x4248_0000),
                    f32::from_bits(0x4270_0000),
                ]);
                self.eater_part(t, d);
                let scale = self.file_f32(HALF);
                let mut e = self.start_sdk_part(h, 5, scale, 0, None);
                e.delay = 0x8a;
                e.offset[..3].copy_from_slice(&[
                    f32::from_bits(0xc360_0000),
                    f32::from_bits(0x41f0_0000),
                    f32::from_bits(0x4270_0000),
                ]);
                self.eater_part(t, e);
            }
            EaterStep::Drop => {
                // The mover's record taken up again (its task may already have freed itself).
                let m = &mut c.mover;
                let p = h.api.as_deref().map_or([0.0; 4], |a| a.home_place_now(m.slot));
                m.start = [p[0], p[1], p[2], 1.0];
                m.end = [p[0], p[1] + 300.0, p[2], 1.0];
                let down = [0.0, 300.0, 0.0, 1.0];
                m.points[4] = down;
                m.points[1] = down;
                m.points[2] = down;
                m.points[3] = down;
                m.frames = 0x32;
                m.along = 0.0;
                m.step = f32::from_bits(0x3ca3_d70a);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_gravity(f.attacker, 0);
                    api.chr_map_id(handle, 0);
                }
            }
            EaterStep::Close => {
                c.eye[..3].copy_from_slice(&[
                    f32::from_bits(0x4300_0000),
                    f32::from_bits(0xc180_0000),
                    f32::from_bits(0x4278_0000),
                ]);
                c.target[..3].copy_from_slice(&[
                    f32::from_bits(0xc387_0000),
                    f32::from_bits(0xc150_0000),
                    f32::from_bits(0x4278_0000),
                ]);
            }
            EaterStep::Shakes => {
                // 100048d0 and 100018e0: the one record (100c9f68) set again — x through 2, no y, 48 frames —
                // and one more shake task on it; every such task steps the same record.
                let ramp = Shake {
                    x: [0.0, 2.0, 0.0],
                    y: [0.0; 3],
                    t: 0.0,
                    step: f32::from_bits(0x3caa_aaab),
                    delay: 0,
                    frames: 0x30,
                    flags: 0,
                };
                let n = match c.shake {
                    Some(n) => {
                        od.shakes[n] = ramp;
                        n
                    }
                    None => {
                        od.shakes.push(ramp);
                        od.shakes.len() - 1
                    }
                };
                c.shake = Some(n);
                t.frame.tasks.add(1, Job::Shake(n));
            }
            EaterStep::Ways => {
                let way =
                    |from: u32| Way { from, n: 2, along: 0.0, step: f32::from_bits(0x3ccc_cccd), left: 0x50 };
                c.eye_way = Some(way(EYE_WAY));
                c.target_way = Some(way(TARGET_WAY));
            }
        }
        od.eater = Some(c);
    }

    fn eater_part(&mut self, t: &mut Toolkit, p: super::sdk::SdkPart<super::battle_magic::Callback>) {
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
    }

    /// 10001340: the timeline, then the parts; both over, the motion ended (0x354 1, a battle slot's), the
    /// attacker hidden (0x3b8 0), the camera task freed.
    pub(super) fn eater_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let script = self.step_overdrive_script(t, &mut od, h);
        let aim = od.aim;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        if !(none && script) {
            return false;
        }
        let f = &t.frame.targets;
        if let Some(api) = h.api.as_deref_mut() {
            if !f.actor {
                api.end_motion(f.attacker, 1);
            }
            api.set_visible(f.attacker, 1, 0);
        }
        if let Some(c) = t.overdrive.as_mut().and_then(|od| od.eater.as_mut()) {
            c.filming = false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file holds its ways, motions and constants, and every function its timeline calls is known.
    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0253.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(253, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_eq!(e.space.f32(FIRST_MIDDLE), 0.7);
        assert_eq!([SCALE_A, SCALE_B, SCALE_C, HALF].map(|a| e.space.f32(a)), [0.48, 0.8, 0.6, 0.5]);
        assert_eq!([0, 4, 8].map(|o| e.space.f32(EYE_WAY + o)), [128.0, -16.0, 62.0]);
        assert_eq!([0, 4, 8].map(|o| e.space.f32(TARGET_WAY + 0xc + o)), [-270.0, -43.0, 62.0]);
        assert_eq!(e.space.u32(MOTIONS), 0x42);
        // (Opcodes 7 and 9 call a function; 0 waits; 15 / 16 the textures; 35 a sound; 12 ends.)
        let mut pc = SCRIPT;
        loop {
            match e.space.u16(pc) {
                0 | 16 => pc += 4,
                7 | 9 => {
                    assert!(EaterStep::of(e.space.u32(pc + 4)).is_some(), "{pc:#x}");
                    pc += 8;
                }
                15 | 35 => pc += 0xc,
                12 => break,
                op => panic!("opcode {op} at {pc:#x}"),
            }
        }
    }

    /// The curve's weights are the file's (4 on the middle term, not 6): at the middle each weighs 1/16, 4/16,
    /// 4/16, 4/16, 1/16.
    #[test]
    fn the_curve_weighs_the_middle_by_four() {
        let p = [[16.0, 0.0, 0.0, 1.0], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]];
        assert_eq!(quartic(&p, 0.5)[0], 1.0);
        let p = [[0.0; 4], [0.0; 4], [16.0, 0.0, 0.0, 1.0], [0.0; 4], [0.0; 4]];
        assert_eq!(quartic(&p, 0.5)[0], 4.0);
    }
}
