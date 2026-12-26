//! Three foes' commands with drivers of their own (decompiles work/decomp/magic0707, magic0704, magic0198).
//!
//! 0707 Separation: the attacker's body splits (its first part shown while it lasts), splinters of light rising about its
//! head for five seconds. 0704 Immolation: a body and its two others move together; light gathers at its element 0x26 while
//! the picture goes dark, a white flash, then the fire at the target. 0198 Self Destruct: the attacker flies at its target,
//! swells red and bursts.

use super::bit_parts::place_frame;
use super::driver::{Effect, Host};
use super::own_commands::{OwnPart, Ready, element_matrix, turns};
use super::swallow::turn_y;
use super::vfx::Flash;
use crate::chr::elements::apply4;

/// A body and the effect motion it plays: its length and its frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Mover {
    slot: u8,
    body: u32,
    /// Its battle facing in turns.
    facing: i32,
    motion: u32,
    length: i32,
    at: i32,
}

impl Mover {
    fn new(h: &Host, slot: u8) -> Mover {
        let Some(api) = h.api.as_deref() else { return Mover::default() };
        Mover { slot, body: api.chr_handle(slot), facing: turns(api.battle_facing(slot)), ..Mover::default() }
    }

    fn play(&mut self, h: &mut Host, motion: u32) {
        (self.at, self.motion) = (0, motion);
        if let Some(api) = h.api.as_deref_mut() {
            self.length = api.effect_motion(self.slot, motion);
        }
    }

    /// Whether `motion` plays and is at its end.
    fn ended(&self, motion: u32) -> bool {
        self.motion == motion && self.at == self.length
    }
}

/// How much more than white a flash is.
const MORE_THAN_WHITE: f32 = f32::from_bits(0x3fff_0000);

/// A flash over the picture of this strength (to 0x80).
pub(super) fn white_flash(h: &mut Host, strength: i32) {
    if let Some(m) = h.et.as_deref_mut() {
        let a = (strength & 0xff) as f32 * 0.007_812_5;
        let white = MORE_THAN_WHITE;
        m.screen_fade([white, white, white, a], super::programs::blend_state(0x44));
    }
}

/// Separation's splinters: how many at once, their first frame, the frames they come for and between.
const SPLINTERS: usize = 16;
const SPLINTERS_FROM: i32 = 5;
const SPLINTERS_FOR: i32 = 300;
const HEAD: u32 = 6;

/// 0707's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Separation {
    id: u32,
    ready: Ready,
    mover: Mover,
    frame: i32,
    /// Each with its place in the head's frame.
    splinters: [([f32; 3], OwnPart); SPLINTERS],
}

/// Immolation's motions, one after the other.
const GATHERS: u32 = 0xb0;
const HOLDS: u32 = 0xb1;
const RELEASES: u32 = 0xb2;
/// The element the light gathers at.
const LIGHT_AT: u32 = 0x26;

/// 0704's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Immolation {
    id: u32,
    ready: Ready,
    target: u8,
    /// The attacker and the two after it.
    movers: [Mover; 3],
    frame: i32,
    light: OwnPart,
    fire: OwnPart,
}

/// Self Destruct's clock: where it starts, the flight's start and frames, the burst.
const CLOCK_FROM: i32 = 0x10;
const FLIES_AT: i32 = 0x1e;
const FLIGHT: i32 = 0x26;
const LIGHT_FROM: i32 = 0x53;
const BURSTS_AT: i32 = 0x55;

/// 0198's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SelfDestruct {
    id: u32,
    ready: Ready,
    slot: u8,
    body: u32,
    target: u32,
    /// The flight's ends.
    from: [f32; 4],
    to: [f32; 4],
    clock: i32,
    burst: OwnPart,
}

/// The dark over the picture at a frame of Immolation's light (to 0x40 over half a second).
fn darkness(frame: i32) -> i32 {
    if frame < 0x1e { frame * 0x40 / 0x1e } else { 0x40 }
}

impl Effect {
    /// 10001210.
    pub(super) fn separation_start(&mut self, s: &mut Separation, h: &mut Host, id: u32) {
        *s = Separation { id, mover: Mover::new(h, id as u8), ..Separation::default() };
    }

    /// 10001310.
    pub(super) fn separation_run(&mut self, s: &mut Separation, h: &mut Host) {
        if !s.ready.step(h, s.id) {
            return;
        }
        if s.frame == 0 {
            s.mover.play(h, 0xc8);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_part_hidden(s.mover.body, 0, 0);
                api.set_part_hidden(s.mover.body, 3, 0);
            }
        }
        if s.mover.ended(0xc8) {
            s.mover.play(h, 0xc9);
        } else if s.mover.motion == 0xc9 && s.mover.at == 0x5a {
            s.mover.play(h, 0xca);
        }
        let since = s.frame - SPLINTERS_FROM;
        if (0..SPLINTERS_FOR).contains(&since) && since & 7 == 0 {
            for (place, p) in s.splinters.iter_mut().filter(|(_, p)| !p.on) {
                let far = h.draw() * 1000.0 + 5000.0;
                let angle = h.draw() * 65536.0;
                let out = apply4(&turn_y(-(angle as i32)), [far, 0.0, 0.0, 1.0]);
                // (The head's first axis runs along the body.)
                *place = [h.draw() * 25000.0, out[0], out[2]];
                let size = h.draw() * 0.075 + 0.15;
                *p = self.own_part(h, 0, *place, [0, angle as i32, 0], size);
            }
            if since == 0 {
                self.own_sound(h, 0);
            }
        }
        s.mover.at += 1;
    }

    /// 10001670.
    pub(super) fn separation_draw(&mut self, s: &mut Separation, h: &mut Host) {
        if !s.ready.moving {
            return;
        }
        let head = element_matrix(h, s.mover.body, HEAD);
        for (at, p) in s.splinters.iter_mut().filter(|(_, p)| p.on) {
            let placed = apply4(&head, [at[0], at[1], at[2], 1.0]);
            p.part.place[..3].copy_from_slice(&placed[..3]);
            let frame = place_frame(&p.part.place);
            self.own_step(h, p, frame);
        }
        if s.mover.ended(0xca)
            && let Some(api) = h.api.as_deref_mut()
        {
            api.set_part_hidden(s.mover.body, 0, 1);
            api.set_part_hidden(s.mover.body, 3, 0);
            api.end_motion(s.mover.slot, 0);
            api.effect_done(s.id);
        }
        if h.ticking {
            s.frame += 1;
        }
    }

    pub(super) fn separation_stop(&mut self, s: &mut Separation, h: &mut Host) {
        for (_, p) in &mut s.splinters {
            self.event_part_free(h, &mut p.part);
        }
    }

    /// 100011d0.
    pub(super) fn immolation_start(&mut self, s: &mut Immolation, h: &mut Host, id: u32) {
        let slot = id as u8;
        let movers = [0, 1, 2].map(|k| Mover::new(h, slot + k));
        let Some(api) = h.api.as_deref_mut() else { return };
        let target = api.target_list(slot).first().copied().unwrap_or(0);
        api.set_part_hidden(movers[0].body, 0, 1);
        *s = Immolation { id, target, movers, ..Immolation::default() };
    }

    /// 10001400.
    pub(super) fn immolation_run(&mut self, s: &mut Immolation, h: &mut Host) {
        if !s.ready.step(h, s.id) {
            return;
        }
        if s.frame == 0 {
            self.own_sound(h, 0);
            s.movers.iter_mut().for_each(|m| m.play(h, GATHERS));
        }
        for (k, m) in s.movers.iter_mut().enumerate() {
            if m.ended(GATHERS) {
                m.play(h, HOLDS);
            } else if m.motion == HOLDS {
                if k == 0 && m.at == 0x22 {
                    let at =
                        h.api.as_deref().and_then(|a| a.element_place(m.body, LIGHT_AT)).unwrap_or_default();
                    let ahead = apply4(&turn_y(-m.facing), [10.0, 0.0, 0.0, 1.0]);
                    let at = [at[0] + ahead[0], at[1] - 20.0, at[2] + ahead[2]];
                    s.light = self.own_part(h, 0, at, [0, -0x4000 - m.facing, 0], 0.15);
                    self.own_sound(h, 1);
                }
                if m.at == 0x5a {
                    m.play(h, RELEASES);
                }
            }
        }
        if s.light.on && s.light.part.time as u32 == 0x5_0000 {
            self.own_sound(h, 2);
            s.fire = self.own_part(h, 1, [0.0; 3], [0; 3], 0.3);
        }
        if s.fire.on
            && let Some(api) = h.api.as_deref_mut()
        {
            let body = api.chr_handle(s.target);
            let [x, _, z] = api.chr_position(body);
            s.fire.part.place[..3].copy_from_slice(&[x, api.chr_ground(body) - 1.0, z]);
            if s.fire.part.time as u32 == 0xf000 {
                api.set_damage_all(s.id as u8, -5, 0);
            }
        }
        s.movers.iter_mut().for_each(|m| m.at += 1);
    }

    /// 100018e0.
    pub(super) fn immolation_draw(&mut self, s: &mut Immolation, h: &mut Host) {
        if !s.ready.moving {
            return;
        }
        if s.light.on {
            let n = (s.light.part.time as u32 >> 12) as i32;
            if n < 0x50 {
                let dark = Flash::new([0, 0, 0, darkness(n) as u8], 0x44, 0, Some(self.magic));
                self.render.push(super::RenderCall::Flash(dark));
            } else {
                // 10001000.
                match n - 0x50 {
                    1 => white_flash(h, 0x80),
                    n @ 2..9 => white_flash(h, (9 - n) * 0x80 / 8),
                    _ => {}
                }
            }
        }
        for p in [&mut s.light, &mut s.fire] {
            let frame = place_frame(&p.part.place);
            self.own_step(h, p, frame);
        }
        if s.movers[0].ended(RELEASES)
            && let Some(api) = h.api.as_deref_mut()
        {
            s.movers.iter().for_each(|m| api.end_motion(m.slot, 0));
            api.effect_done(s.id);
        }
        s.frame += 1;
    }

    pub(super) fn immolation_stop(&mut self, s: &mut Immolation, h: &mut Host) {
        for p in [&mut s.light, &mut s.fire] {
            self.event_part_free(h, &mut p.part);
        }
    }

    /// 100010e0.
    pub(super) fn self_destruct_start(&mut self, s: &mut SelfDestruct, h: &mut Host, id: u32) {
        let slot = id as u8;
        let Some(api) = h.api.as_deref_mut() else { return };
        let target = api.target_list(slot).first().copied().unwrap_or(0);
        let (body, target_body) = (api.chr_handle(slot), api.chr_handle(target));
        let whole = |[x, y, z]: [f32; 3]| [x, y, z, 1.0];
        let (from, to) = (whole(api.chr_position(body)), whole(api.chr_position(target_body)));
        // Its own width before the target, at half the target's height above.
        let away = crate::chr::elements::normalize(std::array::from_fn(|k| from[k] - to[k]));
        let width = api.chr_width(slot);
        let up = api.chr_height(target) * 0.5;
        let to = [to[0] + away[0] * width, up + away[1] * width + to[1], to[2] + away[2] * width, to[3]];
        let burst = self.own_part(h, 0, [0.0; 3], [0; 3], 0.8);
        *s = SelfDestruct {
            id,
            slot,
            body,
            target: target_body,
            from,
            to,
            clock: CLOCK_FROM,
            burst,
            ..SelfDestruct::default()
        };
    }

    /// 10001360.
    pub(super) fn self_destruct_run(&mut self, s: &mut SelfDestruct, h: &mut Host) {
        if !s.ready.step(h, s.id) {
            return;
        }
        if s.clock == BURSTS_AT {
            self.own_sound(h, 0);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if s.clock == CLOCK_FROM {
            api.effect_motion(s.slot, 0xb0);
        }
        let n = s.clock - FLIES_AT;
        if n == 0 {
            api.take_pushes(s.body, false);
            api.take_pushes(s.target, false);
            api.effect_motion(s.slot, 0xb1);
        }
        if (0..=FLIGHT).contains(&n) {
            let angle = n * 0x8000 / FLIGHT + 0x4000;
            let left = (crate::traced_tables::sine()[(angle >> 4 & 0xfff) as usize] + 1.0) * 0.5;
            let come = 1.0 - left;
            api.set_place(s.slot, std::array::from_fn(|k| s.to[k] * come + s.from[k] * left));
            if n == FLIGHT {
                api.set_body_motion_speed(s.body, 0);
                let at = api.element_place(s.body, 0x24).unwrap_or_default();
                s.burst.part.place[..3].copy_from_slice(&at);
                api.shade_rgb(s.body, [1.0, 0.5, 0.5], 0xf);
            }
        } else if s.clock == BURSTS_AT {
            api.hide_effect(s.body, true);
            api.set_damage_all(s.id as u8, -5, 0);
        }
    }

    /// 10001670.
    pub(super) fn self_destruct_draw(&mut self, s: &mut SelfDestruct, h: &mut Host) {
        if !s.ready.moving {
            return;
        }
        if LIGHT_FROM <= s.clock && s.burst.on {
            let frame = place_frame(&s.burst.part.place);
            self.own_step(h, &mut s.burst, frame);
            if !s.burst.on
                && let Some(api) = h.api.as_deref_mut()
            {
                api.take_pushes(s.body, true);
                api.take_pushes(s.target, true);
                api.set_body_motion_speed(s.body, 0x100);
                api.shade_rgb(s.body, [1.0; 3], 0);
                api.end_motion(s.slot, 1);
                api.effect_done(s.id);
            }
        }
        if h.ticking {
            s.clock += 1;
        }
    }

    pub(super) fn self_destruct_stop(&mut self, s: &mut SelfDestruct, h: &mut Host) {
        self.event_part_free(h, &mut s.burst.part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_goes_dark_over_half_a_second() {
        assert_eq!([0, 15, 29, 30, 79].map(darkness), [0, 32, 61, 64, 64]);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, parts) in [(707, 1), (704, 2), (198, 1)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..parts {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic} {n}");
            }
        }
    }
}
