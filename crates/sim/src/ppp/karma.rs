//! 0271 Karma (the Tonberries'): eight beads, each trailing a ribbon of sprites that bend the
//! picture behind them, leave the attacker's element 0x18 by turns and go over to the first target on wide curves; the last
//! one gone, the burst that lands the hits. The scene down to a half meanwhile. Decompile: work/decomp/magic0271.

use super::battle_magic::{Callback, Job, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, inter_xyz, motion, turned};
use super::reels::{Ribbon, RibbonStyle};
use super::relocate;
use super::sdk::TaskEnd;
use crate::chr::elements::{IDENTITY, apply4, rot_y, rot_z};

const MOTIONS: u32 = 0x1000_7024;
const SOUNDS: u32 = 0x1000_7510;
/// The parts' scales: the light at the attacker, the burst, where a bead ends.
const SCALES: [f32; 3] = [0.055, 0.18, 0.15];
/// The attacker's element the beads leave, and how far along it.
const LEAVES: u32 = 0x18;
const AHEAD: i32 = -2000;
const BEADS: i32 = 8;
/// A bead's frames on its way, its ribbon's sprites and their size.
const WAY: i32 = 30;
const SPRITES: i32 = 0x10;
const SIZE: f32 = 0.12;
/// How wide the curves are about the target.
const ASIDE: f32 = f32::from_bits(0x3fb4_f4ab);

/// A bead: its curve, the frames left of it (below 0 there), of its ribbon, and that.
#[derive(Debug, Clone, PartialEq)]
struct Bead {
    curve: [[f32; 4]; 4],
    left: i32,
    fades: i32,
    ribbon: Ribbon,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Karma {
    /// The way from the target to the attacker.
    yaw: f32,
    wait: i32,
    still: i32,
    beads: Vec<Bead>,
}

impl Effect {
    /// 10001460.
    pub(super) fn karma_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let attacker = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(attacker);
        let facing = api.chr_facing(attacker);
        let target = api.chr_position(t.frame.targets.handle(0));
        api.display_set(4);
        let yaw = f64::from(at[2] - target[2]).atan2(f64::from(at[0] - target[0])) as f32;
        let mut p = self.start_sdk_part(h, 0, SCALES[0], 0, None);
        p.delay = 0x1e;
        p.offset = [at[0], at[1], at[2], 1.0];
        p.turn[1] = turned(facing);
        p.each_frame = Some(Callback::ElementAhead { element: LEAVES, ahead: AHEAD });
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        self.karma_light(t, 1.0, 0.5, 0x3c, 0);
        let sound = relocate::oef2_get(&self.space, self.layout.oef2, 6, 0);
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_on(super::sdk::EffectSound::of(&self.space, sound), 0x40, 0x100);
        }
        od.motions = motion(t, MOTIONS, 0);
        od.karma = Some(Box::new(Karma { yaw: turned(yaw), wait: 0x32, still: BEADS, beads: Vec::new() }));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::KarmaBeads);
        t.frame.tasks.add(2, Job::MotionEnd);
    }

    /// A light ramp whose red and blue go no lower than 0.7.
    fn karma_light(&mut self, t: &mut Toolkit, from: f32, to: f32, frames: i32, delay: i32) {
        self.add_light(t, from, to, frames, delay);
        if let Some(l) = t.lights.last_mut() {
            let end = if from < to { &mut l.from } else { &mut l.to };
            (end[0], end[2]) = (0.7, 0.7);
        }
    }

    /// 10001810: the next bead after its wait; with the eighth the burst, 0x23 frames on, and the light back.
    pub(super) fn karma_beads(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut k) = t.overdrive.as_mut().and_then(|od| od.karma.take()) else { return TaskEnd::Free };
        k.wait -= 1;
        let mut end = TaskEnd::Keep;
        if k.wait < 1 {
            k.still -= 1;
            let target = t.frame.targets.handle(0);
            if let Some(bead) = self.karma_bead(t, h, k.yaw, target) {
                k.beads.push(bead);
                t.frame.tasks.add(0, Job::KarmaBead(k.beads.len() - 1));
            }
            k.wait = h.crt.rand() % 6 + 1;
            if k.still < 1 {
                let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(target));
                let mut p = self.start_sdk_part(h, 1, SCALES[1], 0, Some(Callback::AllHits));
                p.delay = 0x23;
                p.offset = [at[0], at[1] - 3.0, at[2], 1.0];
                p.turn[1] = k.yaw;
                p.sounds = Some(self.file_sounds(&mut t.frame, SOUNDS));
                t.frame.parts.push(p);
                t.frame.list_part(t.frame.parts.len() - 1);
                self.karma_light(t, 0.5, 1.0, 0x10, 0x3c);
                end = TaskEnd::Free;
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.karma = Some(k);
        }
        end
    }

    /// A bead as it leaves: its curve's ends (about the target, up to 3 behind it) and the two points that bend it to one
    /// side at a third and back at two, neither under the target's ground.
    fn karma_bead(&mut self, t: &Toolkit, h: &mut Host, yaw: f32, target: u32) -> Option<Bead> {
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 1);
        let ribbon = Ribbon {
            shape,
            animating: true,
            frame: -1,
            frame_time: 0x200,
            colour_from: [0x80; 4],
            width_from: 1.0,
            width_to: 0.7,
            spacing: 1.5,
            seed: h.crt.rand() as u32 & 0xffff,
            ..Ribbon::default()
        };
        let api = h.api.as_deref()?;
        let attacker = t.frame.targets.attacker_handle;
        let Some(from) = element_point(api, attacker, LEAVES, [AHEAD as f32, 0.0, 0.0, 1.0]) else {
            log::error!("GAP: effect 271: the body its beads leave has no matrices yet");
            return None;
        };
        let at = api.chr_position(target);
        let mut to = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
        let ground = api.chr_ground(target) + 5.0;
        to[1] += self.reel_random(h, 5.0);
        let behind = self.reel_unit(h, 2.0) + 1.0;
        let aside = self.reel_random(h, ASIDE);
        let out = apply4(&rot_y(&IDENTITY, turned_on(yaw + aside)), [0.0, 0.0, behind, 1.0]);
        to[0] += out[0];
        to[2] += out[2];
        let way = turned(f64::from(to[2] - from[2]).atan2(f64::from(to[0] - from[0])) as f32);
        let lean = self.reel_random(h, std::f32::consts::FRAC_PI_2);
        let wide = self.reel_random(h, 40.0);
        let bend = apply4(&rot_y(&rot_z(&IDENTITY, lean), way), [0.0, wide, 0.0, 1.0]);
        let point = |near: f32, side: f32| {
            let mut p = inter_xyz(from, to, near);
            for c in 0..3 {
                p[c] += bend[c] * side;
            }
            p[1] = p[1].min(ground);
            p[3] = 1.0;
            p
        };
        let curve = [from, point(0.33, 1.0), point(0.66, -1.0), to];
        Some(Bead { curve, left: WAY, fades: SPRITES, ribbon })
    }

    /// 10001e80: a bead on its way; there, a part where it is, and its ribbon runs out.
    pub(super) fn karma_bead_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(mut k) = t.overdrive.as_mut().and_then(|od| od.karma.take()) else { return TaskEnd::Free };
        let mut end = TaskEnd::Keep;
        let b = &mut k.beads[n];
        if 0 < b.left {
            b.left -= 1;
        }
        let left = if b.left < 1 { 0.0 } else { b.left as f32 / WAY as f32 };
        let gone = 1.0 - left;
        let weights =
            [left * left * left, left * left * gone * 3.0, gone * left * gone * 3.0, gone * gone * gone];
        let mut at = [0.0, 0.0, 0.0, 1.0];
        for (p, w) in b.curve.iter().zip(weights) {
            for c in 0..3 {
                at[c] += p[c] * w;
            }
        }
        if b.left == 0 {
            let mut p = self.start_sdk_part(h, 2, SCALES[2], 0, None);
            p.offset = b.curve[3];
            p.turn[1] = k.yaw;
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
            b.left = -1;
        }
        if b.left < 1 {
            if b.fades < 1 {
                end = TaskEnd::Free;
            } else {
                b.fades -= 1;
            }
        }
        if end == TaskEnd::Keep {
            let style = RibbonStyle {
                unit: SIZE,
                turns: [f32::from_bits(0x3800_0000), std::f32::consts::PI],
                keyed: true,
                bends: Some(1.5),
                ..RibbonStyle::default()
            };
            self.draw_ribbon(&mut b.ribbon, &style, b.fades, at, &h.view, &h.screen);
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.karma = Some(k);
        }
        end
    }
}

/// An angle brought back between −π and π.
fn turned_on(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0271.dll")).unwrap();
        let e = Effect::load(271, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for n in 0..3 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "record {n}");
        }
        assert_eq!([0, 4, 8].map(|o| e.space.u32(MOTIONS + o)), [0xb2, 0xffff_fffe, 0xb3]);
        assert_ne!(relocate::oef2_get(&e.space, e.layout.oef2, 9, 1), 0);
    }
}
