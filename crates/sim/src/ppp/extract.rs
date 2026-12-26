//! The four Extract abilities' lights (magic_0700 Power, 0701 Mana, 0702 Speed, 0703 Ability; decompiles
//! work/decomp/magic0700 to magic0703): one program, one particle part of its own each. When the attacker's motion strikes,
//! the hit lands, the sound plays and the part runs at the target's option point 0x10, while the target's colours go pale
//! and bright (its saturation down and value up by 0x40 in 15 frames, back in 30).

use super::Part;
use super::bit_parts::place_frame;
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::own_commands::Ready;

/// Which of the four a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extracts {
    Power,
    Mana,
    Speed,
    Ability,
}

impl Extracts {
    /// Its part's record among the group's four (every file holds all).
    fn record(self) -> u32 {
        match self {
            Extracts::Power => 3,
            Extracts::Mana => 2,
            Extracts::Speed => 1,
            Extracts::Ability => 0,
        }
    }

    /// 0700 and 0701 draw from the strike on; the other two from when the attacker moves, which counts the first frame off.
    fn waits_to_draw(self) -> bool {
        matches!(self, Extracts::Power | Extracts::Mana)
    }
}

/// The target's option point the light is at, and the light's size.
const POINT: u32 = 0x10;
const SIZE: f32 = 0.04;
/// How far the colours go, and the frames there and back.
const PALE: i32 = 0x40;
const PALER: i32 = 0xf;
const BACK: i32 = 0x1e;

#[derive(Debug, Clone, PartialEq)]
pub struct Extract {
    kind: Extracts,
    id: u32,
    pub(super) ready: Ready,
    /// The target's body.
    target: u32,
    part: Part,
    on: bool,
    /// The frames since the strike (−1 before it).
    frame: i32,
}

impl Extract {
    pub(super) fn part(&mut self) -> &mut Part {
        &mut self.part
    }

    pub(super) fn new(kind: Extracts) -> Extract {
        Extract { kind, id: 0, ready: Ready::with(1), target: 0, part: Part::default(), on: false, frame: -1 }
    }
}

/// How pale the target is at a frame (none: its colours are left).
fn pale(frame: i32) -> Option<i32> {
    match frame {
        1..=PALER => Some(frame * PALE / PALER),
        0x10..=0x2d => Some(PALE - (frame - PALER) * PALE / BACK),
        _ => None,
    }
}

impl Effect {
    /// 10001110.
    pub(super) fn extract_start(&mut self, e: &mut Extract, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let target = api.target_list(id as u8).first().copied().unwrap_or(0);
        e.id = id;
        e.target = api.chr_handle(target);
        let [x, y, z, _] = api.chr_point(e.target, POINT);
        api.clut_copy(e.target, true);
        api.hsv_make(e.target);
        e.part = self.event_part(h, e.kind.record());
        e.part.place = place_block([x, y, z], [0; 3], SIZE);
        e.on = true;
    }

    /// 10001320.
    pub(super) fn extract_run(&mut self, e: &mut Extract, h: &mut Host) {
        if !e.ready.step(h, e.id) {
            return;
        }
        if e.frame < 0 {
            let Some(api) = h.api.as_deref_mut() else { return };
            if api.motion_signals(e.id as u8) & 1 == 0 {
                return;
            }
            api.set_damage_all(e.id as u8, -5, 0);
            e.frame = 0;
            self.own_sound(h, 0);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        api.hsv_make(e.target);
        if let Some(k) = pale(e.frame) {
            api.hsv_set(e.target, 0, -k, k, 0);
        }
    }

    /// 100014d0.
    pub(super) fn extract_draw(&mut self, e: &mut Extract, h: &mut Host) {
        if !e.ready.moving || (e.kind.waits_to_draw() && e.frame < 0) {
            return;
        }
        if e.on {
            let frame = place_frame(&e.part.place);
            e.on = !self.event_part_step(h, &mut e.part, frame);
        }
        if h.ticking {
            if !e.on
                && let Some(api) = h.api.as_deref_mut()
            {
                api.clut_copy(e.target, false);
                api.effect_done(e.id);
            }
            e.frame += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_pales_and_comes_back() {
        assert_eq!([0, 1, 15, 16, 45, 46].map(pale), [None, Some(4), Some(64), Some(62), Some(0), None]);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in 700..=703 {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..4 {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic} {n}");
            }
        }
    }
}
