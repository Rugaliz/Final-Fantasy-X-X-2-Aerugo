//! magic_0072 on the toolkit's frame: a spray from the attacker's mouth whose drops splash on the ground, then each
//! target's part with its hits. Its drops are a pool of their own: they stop on the ground and drift apart there.
//! Decompile: work/decomp/magic0072.

use super::battle_magic::{Callback, Job, Toolkit, element_frame};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::{Frame, Task, TaskEnd};
use super::timeline::shape_frame_step;
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Its parts' sizes (the mouth's, a target's), the attacker's motions, the parts' sounds.
const MOUTH_SCALE: u32 = 0x1000_6268;
const HIT_SCALE: u32 = 0x1000_626c;
const SPRAY_MOTIONS: u32 = 0x1000_7024;
const MOUTH_SOUNDS: u32 = 0x1000_7088;
const HIT_SOUNDS: u32 = 0x1000_7500;
/// The element of the attacker's mouth.
const MOUTH: u32 = 0x10;
/// The drops there can be; the frames before the spray, of it, and after it until every drop fades.
const DROPS: usize = 0x200;
const BEFORE: i32 = 0x1d;
const SPRAYS: i32 = 0x59;
const AFTER: i32 = 0x1e;
/// How far a drop goes in a frame, as its life counts it.
const A_FRAME: f32 = 2.5;

/// A drop (0x6c bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Drop {
    live: bool,
    shape: u32,
    animating: bool,
    frame: i16,
    frame_time: i16,
    place: [f32; 3],
    velocity: [f32; 3],
    fall: f32,
    angle: f32,
    /// The frames before it fades; the fade's, those faded.
    life: f32,
    fade: i32,
    faded: i32,
    colour: [u8; 4],
    faded_to: [u8; 4],
    scale: f32,
    /// How far the work matrix is brought nearer; the height it stops at.
    lift: f32,
    floor: f32,
    /// It goes when its frames have played.
    once: bool,
}

/// What the file keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Spray {
    drops: Vec<Drop>,
    next: usize,
    /// The drops drawn in the last frame.
    drawn: usize,
    before: i32,
    left: i32,
    after: i32,
    /// A drop's life: the frames to the farthest target.
    life: i32,
}

impl Spray {
    /// 100026f0: a free drop from where the last was found, in the default colours.
    fn take(&mut self) -> Option<&mut Drop> {
        let n = self.drops.len();
        let i = (0..n).map(|k| (self.next + k) % n).find(|&i| !self.drops[i].live)?;
        self.next = (i + 1) % n;
        self.drops[i] = Drop {
            live: true,
            animating: true,
            frame: -1,
            frame_time: 0x200,
            colour: [0x80; 4],
            faded_to: [0x80, 0x80, 0x80, 0],
            life: self.life as f32,
            fade: 8,
            ..Drop::default()
        };
        Some(&mut self.drops[i])
    }
}

fn wrapped(a: f32) -> f32 {
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

/// The attacker's mouth turned about X and Y.
fn mouth(h: &Host, handle: u32, pitch: f32, yaw: f32) -> Option<Mat> {
    let m = h.api.as_deref().and_then(|a| element_frame(a, handle, MOUTH))?;
    Some(mul(&m, &rot_y(&rot_x(&IDENTITY, pitch), yaw)))
}

/// `v` through `m`'s turn, from its place.
fn from_mouth(m: &Mat, v: [f32; 3]) -> [f32; 3] {
    let p = apply4(m, [v[0], v[1], v[2], 0.0]);
    std::array::from_fn(|c| m[12 + c] + p[c])
}

impl Effect {
    /// 10001460: 0x1d frames on part record 0 at the attacker's mouth; record 1 on each target with its hits once the spray
    /// is there (0x49 frames, up to 9 more, and the farthest target's distance at 2.5 a frame), turned to the attacker; the
    /// light down to a half and, from the 148th frame, up again, over 32 each.
    pub(super) fn spray_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let targets = t.frame.targets.clone();
        let own = self.file_part(&mut t.frame, h, 0, MOUTH_SCALE, 0x1d, None);
        let sounds = self.file_sounds(&mut t.frame, MOUTH_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let place = |handle: u32| {
            let at = api.chr_position(handle);
            [at[0], api.chr_point(handle, 6)[1], at[2], 1.0]
        };
        let here = place(targets.attacker_handle);
        let there: Vec<[f32; 4]> =
            (0..targets.slots.len()).map(|k| place(targets.handle(k as i32))).collect();
        let p = &mut t.frame.parts[own];
        p.offset = here;
        p.each_frame = Some(Callback::Mouth);
        p.sounds = Some(sounds);
        let mut farthest = 0.0f32;
        for at in &there {
            let d: [f32; 3] = std::array::from_fn(|c| here[c] - at[c]);
            farthest = farthest.max(f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32);
        }
        let life = (farthest / A_FRAME) as i32;
        for (&at, &slot) in there.iter().zip(&targets.slots) {
            let delay = h.crt.rand() % 10 + life + 0x49;
            let i = self.file_part(&mut t.frame, h, 1, HIT_SCALE, delay, Some((0, Callback::TargetHits)));
            let sounds = self.file_sounds(&mut t.frame, HIT_SOUNDS);
            let p = &mut t.frame.parts[i];
            p.offset = at;
            p.value = u32::from(slot);
            p.turn[1] = turned(f64::from(here[2] - at[2]).atan2(f64::from(here[0] - at[0])) as f32);
            p.sounds = Some(sounds);
        }
        self.add_light(t, 1.0, 0.5, 0x20, 0);
        self.add_light(t, 0.5, 1.0, 0x20, 0x94);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.motions = motions(t, SPRAY_MOTIONS);
        od.spray = Some(Box::new(Spray {
            drops: vec![Drop::default(); DROPS],
            next: 0,
            drawn: 0,
            before: BEFORE,
            left: SPRAYS,
            after: AFTER,
            life,
        }));
        t.frame.tasks.add(0, Job::SprayDrops);
        t.frame.tasks.add(2, Job::SprayEnd);
    }

    /// 10002af0: the mouth's part 2 under and 2 behind the mouth, as it is turned.
    pub(super) fn mouth_place(&self, f: &mut Frame<Job, Callback>, h: &Host, i: usize) {
        let Some(m) = mouth(h, f.targets.attacker_handle, f32::from_bits(0x3f5f_66f3), -FRAC_PI_2) else {
            log::error!("GAP: effect {}: the attacker's mouth has no matrix yet", self.magic);
            return;
        };
        let at = from_mouth(&m, [0.0, 2.0, -2.0]);
        f.parts[i].offset = [at[0], at[1], at[2], m[15]];
    }

    /// 10001e80: after its wait the spray sheds five drops a frame from the mouth: two thick, two thin and a fast one that
    /// falls and never lands.
    fn shed_drops(&mut self, s: &mut Spray, h: &mut Host, attacker: u32) {
        if s.before > 0 {
            s.before -= 1;
            return;
        }
        if s.left == 0 {
            if s.after > 0 {
                s.after -= 1;
            }
            return;
        }
        s.left -= 1;
        let pitch = h.vu.sym(f32::from_bits(0x3e20_d97c)) - f32::from_bits(0x4011_361e);
        let yaw = h.vu.sym(FRAC_PI_2) - FRAC_PI_2;
        let Some(m) = mouth(h, attacker, wrapped(pitch), wrapped(yaw)) else {
            log::error!("GAP: effect {}: the attacker's mouth has no matrix yet", self.magic);
            return;
        };
        let from = from_mouth(&m, [0.0, 0.0, 7.0]);
        let toward = |speed: f32| {
            let v = apply4(&m, [0.0, 0.0, speed, 0.0]);
            [v[0], v[1], v[2]]
        };
        let shapes = self.spray_shapes();
        for _ in 0..2 {
            let Some(d) = s.take() else { return };
            d.shape = shapes[0];
            d.place = from;
            d.velocity = toward(h.vu.sym(1.5) + 2.5);
            d.angle = h.vu.sym(PI);
            d.colour[2] = 0x60;
            d.colour[3] = (h.crt.rand() % 0x41) as u8 + 0x20;
            d.scale = (h.vu.unit(1.0) + 1.0) * 0.3;
            (d.lift, d.floor) = (-20.0, -6.0);
            let Some(d) = s.take() else { return };
            d.shape = shapes[1];
            d.place = from;
            d.velocity = toward(h.vu.sym(1.0) + 2.0);
            d.angle = h.vu.sym(PI);
            d.scale = (h.vu.unit(1.0) + 1.0) * 0.5;
            (d.lift, d.floor) = (-20.0, -6.0);
        }
        let Some(d) = s.take() else { return };
        d.shape = shapes[2];
        d.place = from;
        d.velocity = toward(h.vu.sym(1.0) + 7.0);
        d.angle = h.vu.sym(PI);
        d.fall = f32::from_bits(0x3e4c_cccd);
        d.scale = (h.vu.unit(0.5) + 1.0) * 0.01;
        d.floor = 1000.0;
        d.once = true;
    }

    /// The drops' three shapes: the file's own table's, and the group's second and third.
    fn spray_shapes(&self) -> [u32; 3] {
        let list = self.space.u32(self.group + 0x18);
        [
            relocate::oef2_get(&self.space, self.layout.oef2, 9, 0),
            self.space.u32(list + 4),
            self.space.u32(list + 8),
        ]
    }

    /// 10002760: every drop falls, stops on its floor (drifting on a little faster, fading twice as long), fades once its
    /// life is over (every one's is, with the spray's last frame) and is drawn through the camera.
    pub(super) fn spray_drops(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut s) = t.overdrive.as_mut().and_then(|od| od.spray.take()) else { return TaskEnd::Free };
        s.drawn = 0;
        let over = s.after == 0;
        for (index, d) in s.drops.iter_mut().enumerate().filter(|(_, d)| d.live) {
            if over {
                d.life = 0.0;
            }
            d.velocity[1] += d.fall;
            for c in 0..3 {
                d.place[c] += d.velocity[c];
            }
            let colour = if d.life > 0.0 {
                d.life -= 1.0;
                d.colour
            } else if d.fade < 1 {
                d.live = false;
                d.faded_to
            } else {
                let (n, k) = (d.fade, d.faded.abs());
                d.faded += 1;
                if d.fade < d.faded {
                    d.fade = 0;
                }
                std::array::from_fn(|c| {
                    ((i32::from(d.colour[c]) * (n - k) + i32::from(d.faded_to[c]) * k) / n) as u8
                })
            };
            if d.floor < d.place[1] {
                d.place[1] = d.floor;
                d.velocity[1] = 0.0;
                d.fall = 0.0;
                d.fade *= 2;
                d.velocity[0] *= h.vu.unit(0.5) + 1.0;
                d.velocity[2] *= h.vu.unit(0.5) + 1.0;
            }
            let mut sized = IDENTITY;
            (sized[0], sized[5], sized[10]) = (d.scale, d.scale, d.scale);
            let mut matrix = rot_z(&sized, d.angle);
            matrix[12..16].copy_from_slice(&apply4(&h.view, [d.place[0], d.place[1], d.place[2], 1.0]));
            let mut work = matrix;
            work[14] += d.lift;
            let record =
                shape_frame_step(&self.space, d.shape, &mut d.animating, &mut d.frame, &mut d.frame_time);
            if d.once && !d.animating {
                d.live = false;
            }
            let sprites = d.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
            let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: index as u32,
                shape: d.shape,
                frame: d.frame as u16,
                param_flags: 0x0080_0000,
                colour,
                matrix,
                work_matrix: Some(work),
                create: super::programs::blend_state(blend) | 1,
            })));
            s.drawn += 1;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.spray = Some(s);
        }
        TaskEnd::Keep
    }

    /// 10001d30: the spray, the parts, the motions; with those done and no drop left the drops' entries are given back, and
    /// three frames are left.
    pub(super) fn spray_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let attacker = t.frame.targets.attacker_handle;
        let Some(mut s) = t.overdrive.as_mut().and_then(|od| od.spray.take()) else { return };
        self.shed_drops(&mut s, h, attacker);
        let none = self.toolkit_parts(t, h);
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        if none && moved && s.drawn == 0 {
            for index in 0..DROPS as u32 {
                for shape in self.spray_shapes() {
                    self.render.push(RenderCall::SpriteRelease { index, shape });
                }
            }
            task.count = 3;
            task.job = Job::Ending;
        }
        od.spray = Some(s);
        t.overdrive = Some(od);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0072.dll").unwrap();
        let e = Effect::load(72, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_eq!([MOUTH_SCALE, HIT_SCALE].map(|a| e.space.f32(a)), [0.12, 0.2]);
        assert_eq!([0, 8, 16, 24].map(|o| e.space.u32(SPRAY_MOTIONS + o)), [0xb0, 0xb1, 0xb2, u32::MAX]);
        assert!(e.spray_shapes().iter().all(|&s| s != 0));
    }

    /// The pool goes round from the last drop taken, and is full when every drop is live.
    #[test]
    fn drops_are_taken_in_turn() {
        let mut s = Spray {
            drops: vec![Drop::default(); 3],
            next: 2,
            drawn: 0,
            before: 0,
            left: 0,
            after: 0,
            life: 4,
        };
        assert_eq!(s.take().map(|d| (d.life, d.colour, d.faded_to[3])), Some((4.0, [0x80; 4], 0)));
        assert!(s.drops[2].live && s.next == 0);
        assert!(s.take().is_some() && s.take().is_some() && s.take().is_none());
        s.drops[1].live = false;
        assert!(s.take().is_some() && s.drops[1].live && s.next == 2);
    }
}
