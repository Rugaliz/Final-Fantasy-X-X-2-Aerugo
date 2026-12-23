//! The scripts' Death (magic_0429, its own driver): one part at the first target with its sound, the hits landing on
//! the part's second frame; over with the part. Decompile: work/decomp/magic0429.

use super::Part;
use super::driver::{Effect, Host};
use super::sdk::EffectSound;
use crate::chr::elements::mul;

/// Its group's part record, and the part's scale.
const RECORD: u32 = 3;
const SCALE: f32 = f32::from_bits(0x3d95_182a);
/// The target's option point the part lies at, no nearer above the target's own place than this (whole parts of the
/// distance compared).
const POINT: u32 = 0x10;
const NEAREST: f64 = 8.996_623;
/// The frame the hits land on.
const HITS: i32 = 1;

/// The driver's state (the file's globals).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OnePart {
    id: u32,
    /// The first target and its body.
    target: u8,
    body: u32,
    not_busy: bool,
    ready_sent: bool,
    moving: bool,
    part: Part,
    part_on: bool,
    hits_on: bool,
    frame: i32,
    over: bool,
}

/// How high the part lies: at the point, unless that is too near the body's own height.
fn part_height(point: f32, body: f32) -> f32 {
    if f64::from(((point - body) as i32).wrapping_abs()) < NEAREST {
        (f64::from(body) - NEAREST) as f32
    } else {
        point
    }
}

impl Effect {
    /// 10001240 (the start, with the effect's id): the sounds cued, the first target.
    pub(super) fn one_part_start(&mut self, s: &mut OnePart, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("GAP: effect {}: a battle effect's driver runs without the battle", self.magic);
            return;
        };
        log::trace!("effect {}: its textures (7e4830) come from its HD texture folder", self.magic);
        api.sounds_cue(&EffectSound::sequences(&self.space, self.layout.oef2, 0, 1000), 0x2000);
        let target = api.target_list(id as u8).first().copied().unwrap_or(0);
        let body = api.chr_handle(target);
        *s = OnePart { id, target, body, part_on: true, hits_on: true, ..OnePart::default() };
    }

    /// 10001450 (entry 3, ticking frames): the ready sequence.
    pub(super) fn one_part_run(&mut self, s: &mut OnePart, h: &mut Host) {
        if !h.ticking {
            return;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if !s.not_busy {
            if api.busy() {
                return;
            }
            s.not_busy = true;
        }
        if !s.ready_sent {
            s.ready_sent = true;
            api.effect_ready(s.id, 0);
        }
        if !s.moving && api.motion_level(s.id) >= 1 {
            s.moving = true;
        }
    }

    /// 100014f0 (entry 4) with the file's schedule (100020f0): the part and the hits, then the effect done.
    pub(super) fn one_part_draw(&mut self, s: &mut OnePart, h: &mut Host) {
        if !s.moving || s.over {
            return;
        }
        self.world = h.view;
        if s.part_on {
            if s.frame == 0 {
                self.one_part_begin(s, h);
            }
            let mut part = std::mem::take(&mut s.part);
            self.frame = super::bit_parts::place_frame(&part.place);
            self.camera = mul(&self.world, &self.frame);
            self.view = self.camera;
            if self.run_part(h, true, &mut part, |r, p| p.update(r, 0x30)) {
                self.run_part(h, false, &mut part, |r, p| p.free(r));
                s.part_on = false;
            }
            s.part = part;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if s.hits_on && s.frame == HITS {
            api.set_damage_all(s.id as u8, i32::from(s.target), 0);
            s.hits_on = false;
        }
        if !s.part_on && !s.hits_on {
            s.over = true;
            api.effect_done(s.id);
            return;
        }
        if h.ticking {
            s.frame += 1;
        }
    }

    /// 10001030: the part started at the target's point, and its sound there.
    fn one_part_begin(&mut self, s: &mut OnePart, h: &mut Host) {
        let group = self.group;
        let mut part = std::mem::take(&mut s.part);
        self.run_part(h, true, &mut part, |r, p| {
            let record = r.m.u32(r.m.u32(group + 0x10) + RECORD * 4);
            *p = Part::start(r, 0x1000, record);
        });
        let Some(api) = h.api.as_deref_mut() else { return };
        let mut at = api.chr_point(s.body, POINT);
        let place = api.chr_root(s.body).map_or(0.0, |m| m[13]);
        at[1] = part_height(at[1], place);
        part.place = [at[0], at[1], at[2], at[3], 0.0, 0.0, 0.0, f32::from_bits(1), SCALE, SCALE, SCALE, 1.0];
        s.part = part;
        let sound = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, 0);
        api.sound_play(EffectSound::of(&self.space, sound), at, 0x100);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight whole units from the body's height are too near, nine are not.
    #[test]
    fn the_part_keeps_off_the_ground() {
        assert_eq!(part_height(-20.0, 0.0), -20.0);
        assert_eq!(part_height(-9.0, 0.0), -9.0);
        assert_eq!(part_height(-8.999, 0.0), -8.996_623);
    }

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0429.dll")).unwrap();
        let e = Effect::load(429, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + RECORD * 4), 0);
    }
}
