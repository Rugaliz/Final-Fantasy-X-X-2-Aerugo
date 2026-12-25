//! 0009 (Lancet, and the Soul Spring): what is drawn out of the target comes over to the attacker. A part (record 1) on the
//! target, its hits at once; four streaks, each a sprite with a trail behind it, winding about the way across in an arc
//! over twenty frames; after 0x12 of them a part (record 0) on the attacker with its own hits (what it gains).
//! Decompile: work/decomp/magic0009.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, Trail, turned};
use super::sdk::{SoundSeq, TaskEnd};
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z};

/// The scales of the part on the attacker and of the one on the target.
const GAIN_SCALE: u32 = 0x1000_5290;
const DRAIN_SCALE: u32 = 0x1000_5294;
/// The streaks' sound events, and where each starts about the way (four floats).
const SOUNDS: u32 = 0x1000_6068;
const ANGLES: u32 = 0x1000_6580;
const FRAMES: i32 = 0x14;
/// The sprites of one trail.
const TRAIL: u32 = 0x46;
/// How far a streak turns about the way in a frame.
const WIND: f32 = 0.157_079_64;

/// One streak: its sprite (shape, the frame it plays, size), its angle about the way, its place, its trail.
#[derive(Debug, Clone, PartialEq)]
struct Streak {
    shape: u32,
    animating: bool,
    frame: i16,
    frame_time: i16,
    angle: f32,
    place: [f32; 4],
    trail: Trail,
}

/// The four on their way: the way's turn, start and length, the frames left.
#[derive(Debug, Clone, PartialEq)]
pub struct Streaks {
    turn: Mat,
    from: [f32; 4],
    length: f32,
    left: i32,
    all: Vec<Streak>,
    sounds: SoundSeq,
}

/// The pitch and yaw of a way, as the file takes them.
fn aim(d: [f32; 3]) -> (f32, f32) {
    let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
    let pitch = f64::from(d[1]).atan2(level) as f32;
    (pitch, turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32))
}

fn wrapped(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

impl Streaks {
    /// Where the way is with `t` of it left: along it, raised by the arc.
    fn along(&self, t: f32) -> [f32; 4] {
        let mut p = super::overdrives::inter_xyz([0.0, 0.0, 0.0, 1.0], [0.0, 0.0, self.length, 1.0], t);
        let gone = 1.0 - t;
        p[1] -= gone * t * 2.0 * 30.0 + gone * gone * 0.0 + t * t * 0.0;
        p
    }
}

impl Effect {
    /// 10001340.
    pub(super) fn lancet_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(&first) = t.frame.targets.slots.first() else { return };
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        // Three over the option point 0x11 of each.
        let over = |handle: u32| {
            let p = api.chr_point(handle, 0x11);
            [p[0], p[1] - 3.0, p[2], 1.0]
        };
        let (target, own) = (over(t.frame.targets.handle(0)), over(t.frame.targets.attacker_handle));
        let (pitch, yaw) = aim([target[0] - own[0], target[1] - own[1], target[2] - own[2]]);
        let way = rot_y(&rot_x(&IDENTITY, pitch), yaw);
        // The target's end 6 nearer the attacker, the attacker's as much as 3 behind it.
        let moved = |p: [f32; 4], z: f32| {
            let o = apply4(&way, [0.0, 0.0, z, 1.0]);
            [p[0] + o[0], p[1] + o[1], p[2] + o[2], 1.0]
        };
        let from = moved(target, 6.0);
        let to = moved(own, 3.0);

        let scale = self.file_f32(DRAIN_SCALE);
        let mut drain = self.start_sdk_part(h, 1, scale, 0, Some(Callback::TargetHits));
        drain.offset = from;
        drain.turn[1] = wrapped(yaw + std::f32::consts::PI);
        drain.value = u32::from(first);
        t.frame.parts.push(drain);
        t.frame.list_part(t.frame.parts.len() - 1);
        let scale = self.file_f32(GAIN_SCALE);
        let mut gain = self.start_sdk_part(h, 0, scale, 0, Some(Callback::TargetHits));
        gain.delay = 0x12;
        gain.offset = own;
        gain.turn[1] = yaw;
        gain.value = u32::from(attacker);
        t.frame.parts.push(gain);
        t.frame.list_part(t.frame.parts.len() - 1);

        // 100019d0: the streaks, all at the target's end.
        let shape = |n: u32| relocate::oef2_get(&self.space, self.layout.oef2, 9, n);
        let (head, tail) = (shape(0), shape(1));
        let all = (0..4)
            .map(|k| Streak {
                shape: head,
                animating: true,
                frame: -1,
                frame_time: 0x200,
                angle: self.space.f32(ANGLES + 4 * k),
                place: from,
                trail: Trail {
                    shape: tail,
                    animating: true,
                    frame: -1,
                    frame_time: 0x200,
                    places: vec![from; 32],
                    known: 32,
                    colour_from: [0x96, 0x78, 0x50, 0x30],
                    colour_to: [0x78, 0x3c, 0x64, 0x08],
                    width_from: 1.0,
                    width_to: 1.0,
                    spacing: 0.55,
                    head: 0,
                    count: TRAIL as i32,
                },
            })
            .collect();
        let d: [f32; 3] = std::array::from_fn(|c| from[c] - to[c]);
        let length = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        od.streaks = Some(Box::new(Streaks {
            turn: rot_y(&rot_x(&rot_z(&IDENTITY, 0.0), pitch), yaw),
            from,
            length,
            left: FRAMES,
            all,
            sounds: SoundSeq { file: self.layout.oef2, events: SOUNDS, ..SoundSeq::default() },
        }));
        od.sprites = Some(super::timeline::SpritePool::with_size(0));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Streaks);
        t.frame.tasks.add(2, Job::StreaksEnd);
    }

    /// 10001c70: a frame on; each streak wound about the way (its distance from it by a quartic of the way left), its
    /// sprite and its trail; over, the trails halve until they are gone.
    pub(super) fn streaks_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let Some(mut s) = od.streaks.take() else { return TaskEnd::Free };
        let end = self.streaks_frame(&mut s, h, flags);
        od.streaks = Some(s);
        end
    }

    fn streaks_frame(&mut self, s: &mut Streaks, h: &mut Host, flags: u32) -> TaskEnd {
        const WIDTH: f32 = 0.05;
        if s.left > 0 {
            s.left -= 1;
        }
        if s.left == 0 {
            if s.all[0].trail.count < 1 {
                return TaskEnd::Free;
            }
            for (n, k) in s.all.iter_mut().enumerate() {
                k.trail.count /= 2;
                self.draw_trail_back(&mut k.trail, WIDTH, n as u32 * TRAIL, flags, k.place, h);
            }
            return TaskEnd::Keep;
        }
        let left = s.left as f32 / 20.0;
        let at = s.along(left);
        let before = s.along((s.left + 1) as f32 / 20.0);
        let (pitch, yaw) = aim([at[0] - before[0], at[1] - before[1], at[2] - before[2]]);
        let way = rot_y(&rot_x(&rot_z(&IDENTITY, 0.0), pitch), yaw);
        let gone = 1.0 - left;
        let (g2, l2) = (gone * gone, left * left);
        let off = gone * left * g2 * 4.0 * 3.0
            + g2 * g2 * 0.0
            + l2 * g2 * 4.0 * 8.0
            + l2 * gone * left * 4.0 * 25.0
            + l2 * l2 * 0.0;
        let mut last = [0.0; 4];
        for (n, k) in s.all.iter_mut().enumerate() {
            k.angle = wrapped(k.angle + WIND);
            let wound = mul(&way, &rot_z(&IDENTITY, k.angle));
            let o = apply4(&wound, [0.0, off, 0.0, 1.0]);
            let p = apply4(&s.turn, [o[0] + at[0], o[1] + at[1], o[2] + at[2], o[3]]);
            k.place = [p[0] + s.from[0], p[1] + s.from[1], p[2] + s.from[2], s.from[3]];
            last = k.place;
            let record = super::timeline::shape_frame_step(
                &self.space,
                k.shape,
                &mut k.animating,
                &mut k.frame,
                &mut k.frame_time,
            );
            let mut matrix = IDENTITY;
            for d in [0, 5, 10] {
                matrix[d] = 0.2;
            }
            matrix[12..16].copy_from_slice(&apply4(&h.view, k.place));
            let sprites = k.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
            let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: n as u32,
                shape: k.shape,
                frame: k.frame as u16,
                param_flags: flags,
                colour: [0x80; 4],
                // (Through the screen matrix here; the trails stop at the camera.)
                matrix: mul(&h.screen, &matrix),
                work_matrix: None,
                create: super::programs::blend_state(blend),
            })));
            self.draw_trail_back(&mut k.trail, WIDTH, n as u32 * TRAIL, flags, k.place, h);
        }
        s.sounds.place = last;
        self.step_sounds(&mut s.sounds, h);
        TaskEnd::Keep
    }

    /// 10001930: the parts; with none left, the streaks' sprites given back and the end.
    pub(super) fn streaks_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none && let Some(s) = t.overdrive.as_ref().and_then(|od| od.streaks.as_ref()) {
            for (n, k) in s.all.iter().enumerate() {
                self.render.push(RenderCall::SpriteRelease { index: n as u32, shape: k.shape });
                for i in 0..TRAIL {
                    let index = n as u32 * TRAIL + i;
                    self.render.push(RenderCall::SpriteRelease { index, shape: k.trail.shape });
                }
            }
        }
        none
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0009.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(9, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..2).all(|k| e.space.u32(records + 4 * k) != 0));
        assert_eq!((e.space.f32(GAIN_SCALE), e.space.f32(DRAIN_SCALE)), (0.06, 0.07));
        assert_eq!(e.space.f32(ANGLES + 4), std::f32::consts::FRAC_PI_2);
        // One sound, then the list's end.
        assert_eq!([0, 12].map(|o| e.space.u32(SOUNDS + o)), [2, 5]);
        for n in 0..2 {
            let shape = relocate::oef2_get(&e.space, e.layout.oef2, 9, n);
            assert!((1..64).contains(&e.space.u16(shape + 6)), "shape {n}");
        }
    }
}
