//! Stone Breath (0417): the attacker breathes out dust for 89 frames, sweeping a little wider as it goes, that falls to
//! the ground and rolls on; a part at its mouth, and one on every target with its hits once the dust is there. The dust
//! keeps its own rules beside the shared sprites'. Decompile: work/decomp/magic0417.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::TaskEnd;
use super::timeline::shape_frame_step;
use super::{RenderCall, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y, rot_z};
use std::f32::consts::{PI, TAU};

const DUST: usize = 0x200;
/// The scales of the part at the mouth and of those on the targets, their sounds, and the attacker's motions.
const MOUTH_SCALE: u32 = 0x1000_6268;
const TARGET_SCALE: u32 = 0x1000_626c;
const MOUTH_SOUNDS: u32 = 0x1000_7100;
const TARGET_SOUNDS: u32 = 0x1000_7578;
const MOTIONS: u32 = 0x1000_70e0;
/// The frames before the breath, those it lasts, and those its sweep takes to its widest.
const WAIT: i32 = 0x1d;
const BREATH: i32 = 0x59;
const SWEEP: i32 = 0x3c;
/// The attacker's element the breath comes from.
const MOUTH: u32 = 0xb;
/// The light's way down and back up.
const DIM: i32 = 0x20;

/// A piece of the dust.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Dust {
    live: bool,
    shape: u32,
    animating: bool,
    frame: i16,
    frame_time: i16,
    position: [f32; 4],
    velocity: [f32; 3],
    acceleration: [f32; 3],
    angle: f32,
    /// Its colour stays the first for `hold` frames, then goes to the second over `fade_frames`, and it is gone.
    colour_from: [u8; 4],
    colour_to: [u8; 4],
    hold: f32,
    fade_frames: i32,
    faded: i32,
    /// It grows from `grow_from` to `grow_to` of its scale over `grow_frames`.
    scale: f32,
    grow_from: f32,
    grow_to: f32,
    grow_frames: i32,
    grown: i32,
    /// The lift of its work matrix, and the height it does not fall below.
    lift: f32,
    floor: f32,
    delay: i32,
    /// It goes with its last frame.
    once: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoneBreath {
    wait: i32,
    left: i32,
    sweep: i32,
    /// The frames a piece flies: a sixth of the way to the farthest target.
    flight: i32,
    dust: Vec<Dust>,
    cursor: usize,
    /// The pieces drawn in its last frame.
    drawn: usize,
}

impl StoneBreath {
    /// A free piece (searching on from the cursor), reset.
    fn take(&mut self) -> Option<usize> {
        let n = self.dust.len();
        let i = (0..n).map(|k| (self.cursor + k) % n).find(|&i| !self.dust[i].live)?;
        self.cursor = (i + 1) % n;
        let d = &mut self.dust[i];
        d.once = false;
        d.faded = 0;
        d.grow_frames = 0;
        d.colour_from = [0x80; 4];
        d.colour_to = [0x80; 4];
        d.grow_to = 1.0;
        d.live = true;
        Some(i)
    }
}

/// An angle past half a turn, brought back by a whole one.
fn wrapped(a: f32) -> f32 {
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

impl Effect {
    /// 10003290.
    pub(super) fn stone_breath_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let here = api.chr_position(handle);
        let (height, yaw) = (api.chr_point(handle, 6)[1], turned(api.chr_facing(handle)));
        let i = self.file_part(&mut t.frame, h, 0, MOUTH_SCALE, WAIT, Some((0, Callback::PadShake(2))));
        let sounds = self.file_sounds(&mut t.frame, MOUTH_SOUNDS);
        let p = &mut t.frame.parts[i];
        p.offset = [here[0], height, here[2], 1.0];
        p.turn[1] = yaw;
        p.origin[2] = -0.5;
        p.each_frame = Some(Callback::ElementPlace { handle, element: MOUTH });
        p.sounds = Some(sounds);

        let n = t.frame.targets.slots.len();
        let Some(api) = h.api.as_deref() else { return };
        let places: Vec<([f32; 3], f32)> = (0..n)
            .map(|k| {
                let target = t.frame.targets.handle(k as i32);
                (api.chr_position(target), api.chr_point(target, 6)[1])
            })
            .collect();
        let far = places.iter().fold(0.0f32, |far, (p, _)| {
            let d: [f32; 3] = std::array::from_fn(|c| here[c] - p[c]);
            far.max(f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32)
        });
        let flight = (far / 6.0) as i32;
        let there = flight + 0x49;
        for (k, (p, height)) in places.into_iter().enumerate() {
            let delay = h.crt.rand() % 10 + there;
            let i = self.file_part(&mut t.frame, h, 1, TARGET_SCALE, delay, Some((0, Callback::TargetHits)));
            let sounds = self.file_sounds(&mut t.frame, TARGET_SOUNDS);
            let value = u32::from(t.frame.targets.slots[k]);
            let part = &mut t.frame.parts[i];
            part.offset = [p[0], height, p[2], 1.0];
            part.turn[1] = turned(f64::from(here[2] - p[2]).atan2(f64::from(here[0] - p[0])) as f32);
            part.value = value;
            part.sounds = Some(sounds);
        }
        self.add_light(t, 1.0, 0.5, DIM, 0);
        self.add_light(t, 0.5, 1.0, DIM, there + 0x2c);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.motions = motions(t, MOTIONS);
        od.stone_breath = Some(Box::new(StoneBreath {
            wait: WAIT,
            left: BREATH,
            sweep: SWEEP,
            flight,
            dust: vec![Dust::default(); DUST],
            cursor: 0,
            drawn: 0,
        }));
        t.frame.tasks.add(0, Job::StoneDust);
        t.frame.tasks.add(2, Job::StoneBreathEnd);
    }

    /// 10003cc0: a frame of the breath: two puffs, two clouds and a grain, thrown the attacker's way within the sweep.
    fn stone_breathe(&mut self, t: &Toolkit, h: &mut Host, b: &mut StoneBreath) {
        if b.wait > 0 {
            b.wait -= 1;
            return;
        }
        if b.left < 1 {
            return;
        }
        b.left -= 1;
        b.sweep = (b.sweep - 1).max(0);
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let Some(p) = api.element_place(handle, MOUTH) else {
            log::error!("GAP: effect {}: the attacker's mouth is not placed yet", self.magic);
            return;
        };
        let at = [p[0], p[1], p[2], 1.0];
        let facing = turned(api.chr_facing(handle));
        let k = b.sweep as f32 / SWEEP as f32;
        const TILT: f32 = f32::from_bits(0x3e20_d97c);
        let about = self.reel_random(h, TILT);
        let pitch = wrapped(self.reel_unit(h, TILT) + about);
        let wide = (1.0 - k) * f32::from_bits(0x3f49_0fdb) + k * f32::from_bits(0x3ea0_d97c);
        let yaw = wrapped(self.reel_random(h, wide) + facing + PI);
        let way = rot_y(&rot_x(&IDENTITY, pitch), yaw);

        let list = self.space.u32(self.group + 0x18);
        let puff = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let (cloud, grain) = (self.space.u32(list + 4), self.space.u32(list + 8));
        for kind in [0, 1, 0, 1, 2] {
            let Some(i) = b.take() else { return };
            let (shape, about, speed) =
                [(puff, 1.5, 6.0), (cloud, 1.0, 4.8), (grain, 1.0, f32::from_bits(0x4186_6666))][kind];
            let ahead = self.reel_random(h, about) + speed;
            let v = apply4(&way, [0.0, 0.0, ahead, 0.0]);
            let angle = self.reel_random(h, PI);
            let alpha = if kind == 0 { Some((h.crt.rand() % 0x41 + 0x20) as u8) } else { None };
            let size = self.reel_unit(h, if kind == 2 { 0.5 } else { 1.0 }) + 1.0;
            let d = &mut b.dust[i];
            d.shape = shape;
            d.animating = true;
            d.frame = -1;
            d.frame_time = 0x200;
            d.position = at;
            d.velocity = [v[0], v[1], v[2]];
            d.angle = angle;
            d.acceleration = [0.0; 3];
            d.hold = b.flight as f32;
            d.fade_frames = 8;
            d.colour_to[3] = 0;
            d.delay = 0;
            if let Some(alpha) = alpha {
                d.colour_from[2] = 0x60;
                d.colour_from[3] = alpha;
            }
            if kind == 2 {
                d.acceleration[1] = 0.2;
                d.scale = size * 0.01;
                d.lift = 0.0;
                d.floor = 1000.0;
                d.once = true;
            } else {
                d.scale = size * if kind == 0 { 0.3 } else { 0.7 };
                d.grow_from = 0.1;
                d.grow_to = 1.0;
                d.grow_frames = 10;
                d.grown = 0;
                d.lift = -5.0;
                d.floor = d.scale * if kind == 0 { -18.0 } else { -10.0 };
            }
        }
    }

    /// 100044a0: the dust's frame: every piece moves, takes its colour, lands (it slides on faster, and fades slower),
    /// grows and is drawn.
    pub(super) fn stone_dust(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut b) = t.overdrive.as_mut().and_then(|od| od.stone_breath.take()) else {
            return TaskEnd::Free;
        };
        b.drawn = 0;
        for i in 0..b.dust.len() {
            let mut d = b.dust[i];
            if !d.live {
                continue;
            }
            if d.delay > 0 {
                b.dust[i].delay -= 1;
                continue;
            }
            for c in 0..3 {
                d.velocity[c] += d.acceleration[c];
                d.position[c] += d.velocity[c];
            }
            let colour = if d.hold > 0.0 {
                d.hold -= 1.0;
                d.colour_from
            } else if d.fade_frames < 1 {
                d.live = false;
                d.colour_to
            } else {
                let (n, k) = (d.fade_frames, d.faded.abs());
                d.faded += 1;
                if d.fade_frames < d.faded {
                    d.fade_frames = 0;
                }
                std::array::from_fn(|c| {
                    ((i32::from(d.colour_from[c]) * (n - k) + i32::from(d.colour_to[c]) * k) / n) as u8
                })
            };
            if d.floor < d.position[1] {
                d.position[1] = d.floor;
                d.velocity[1] = 0.0;
                d.acceleration[1] = 0.0;
                d.fade_frames *= 2;
                d.velocity[0] *= self.reel_unit(h, 0.5) + 1.0;
                d.velocity[2] *= self.reel_unit(h, 0.5) + 1.0;
            }
            let size = if d.grow_frames < 1 {
                d.grow_to * d.scale
            } else {
                let f = d.grown as f32 / d.grow_frames as f32;
                d.grown += 1;
                if d.grow_frames < d.grown {
                    d.grow_frames = 0;
                }
                ((1.0 - f) * d.grow_from + d.grow_to * f) * d.scale
            };
            let mut sized = IDENTITY;
            for c in [0, 5, 10] {
                sized[c] = size;
            }
            let mut matrix = rot_z(&sized, d.angle);
            matrix[12..16].copy_from_slice(&apply4(&h.view, d.position));
            let mut lifted = matrix;
            lifted[14] += d.lift;
            let record =
                shape_frame_step(&self.space, d.shape, &mut d.animating, &mut d.frame, &mut d.frame_time);
            if d.once && !d.animating {
                d.live = false;
            }
            let sprites = d.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
            let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: i as u32,
                shape: d.shape,
                frame: d.frame as u16,
                param_flags: 0x0080_0000,
                colour,
                matrix,
                work_matrix: Some(lifted),
                create: super::programs::blend_state(blend) | 1,
            })));
            b.drawn += 1;
            b.dust[i] = d;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.stone_breath = Some(b);
        }
        TaskEnd::Keep
    }

    /// 10003b70: the breath, the parts and the motions; with all of them over, no dust left and the light back, every
    /// piece's entries given back and the end.
    pub(super) fn stone_breath_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(mut od) = t.overdrive.take() else { return true };
        let Some(mut b) = od.stone_breath.take() else {
            t.overdrive = Some(od);
            return true;
        };
        self.stone_breathe(t, h, &mut b);
        let none = self.toolkit_parts(t, h);
        let moved = self.step_motions(t, &mut od, h);
        let over = moved && none && b.drawn == 0 && t.lights.last().is_none_or(|l| l.left < 1);
        if over {
            let list = self.space.u32(self.group + 0x18);
            let shapes = [
                relocate::oef2_get(&self.space, self.layout.oef2, 9, 0),
                self.space.u32(list + 4),
                self.space.u32(list + 8),
            ];
            for index in 0..b.dust.len() as u32 {
                for shape in shapes {
                    self.render.push(RenderCall::SpriteRelease { index, shape });
                }
            }
        }
        od.stone_breath = Some(b);
        t.overdrive = Some(od);
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0417.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(417, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((0..2).all(|k| e.space.u32(records + 4 * k) != 0));
        let list = e.space.u32(e.group + 0x18);
        assert!((1..3).all(|k| e.space.u32(list + 4 * k) != 0));
        assert_ne!(relocate::oef2_get(&e.space, 0x1000_8c60, 9, 0), 0);
        assert_eq!([MOUTH_SCALE, TARGET_SCALE].map(|a| e.space.f32(a)), [0.03, 0.2]);
        assert_eq!([0, 8, 16].map(|o| e.space.u32(MOTIONS + o)), [0xb8, 0xb9, 0xba]);
        assert_eq!([MOUTH_SOUNDS, TARGET_SOUNDS].map(|a| e.space.u32(a)), [2, 1]);
    }

    #[test]
    fn the_dust_is_taken_in_turn() {
        let mut b = StoneBreath {
            wait: 0,
            left: 0,
            sweep: 0,
            flight: 0,
            dust: vec![Dust::default(); 3],
            cursor: 0,
            drawn: 0,
        };
        assert_eq!([b.take(), b.take(), b.take(), b.take()], [Some(0), Some(1), Some(2), None]);
        b.dust[1].live = false;
        assert_eq!(b.take(), Some(1));
    }
}
