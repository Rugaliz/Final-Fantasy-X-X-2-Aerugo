//! Death Fury (0443) and 0686: the Reaper of Death and Doom ([`super::reaper`]) rises behind the attacker out of a circle on the
//! ground, two lights about it, and one target after another is struck; then the Reaper goes. 0686 leaves the attacker's motion
//! alone, takes the scene's lights and fog down too, and has the Reaper stay where it rose.
//!
//! Decompiles: work/decomp/magic0443, magic0686.

use super::Part;
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::own_commands::Ready;
use super::rcef::vu0_normalize;
use super::reaper::{DARK, DARKER, DOOMS, LIGHTER, MIDDLE, MODEL, sized};
use crate::chr::elements::{IDENTITY, Mat, apply4};

/// Which of the two a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Furies {
    DeathFury,
    Foes,
}

/// What a schedule does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Light,
    Circle,
    Reaper,
    /// The lights about the Reaper: at its feet, at its hand.
    Glow,
    HandGlow,
    Hits,
    Attacker,
    Fades,
}

/// 10098b48: the frame a schedule begins at, what it does until it says it is over (0686 has all but the attacker's).
const SCHEDULES: [(i32, Act); 8] = [
    (15, Act::Light),
    (0, Act::Circle),
    (15, Act::Reaper),
    (15, Act::Glow),
    (15, Act::HandGlow),
    (75, Act::Hits),
    (15, Act::Attacker),
    (15, Act::Fades),
];
/// The attacker's motion as the last target is struck.
const LAST_BLOW: u32 = 0x72;
/// How far behind the attacker, by more than its thickness, and how high the Reaper stands; its size.
const BEHIND: f32 = f32::from_bits(0x41b0_cc0f);
const ABOVE: f32 = f32::from_bits(0x41a9_9972);
const SIZE: f32 = 0.75 * 0.001;
/// Where its hand's light is, in its matrix.
const HAND: [f32; 4] = [0.0, f32::from_bits(0x409f_fff6), f32::from_bits(0xc109_994d), 1.0];
/// The particle records: the circle, a target's blow, the two lights.
const CIRCLE: u32 = 0;
const BLOW: u32 = 1;
const GLOW: u32 = 2;
const HAND_GLOW: u32 = 3;
/// What the lights lose a frame of their colour once the last blow has fallen.
const PALER: i16 = 0x88;
/// A target's blow: its frames, and those left when it hits and the next target's begins.
const BLOW_FRAMES: i32 = 0x23;
const BLOW_HITS: i32 = 0x14;

#[derive(Debug, Clone, PartialEq)]
struct Blow {
    slot: u8,
    left: i32,
    at: [f32; 4],
    part: Part,
}

/// A command's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Fury {
    kind: Furies,
    id: u32,
    pub(super) ready: Ready,
    attacker: u8,
    attacker_body: u32,
    /// Where the Reaper stands, facing as the attacker does.
    stand: Mat,
    body: u32,
    motion: usize,
    length: i32,
    /// The last blow has fallen; the Reaper is gone; how much of it is there.
    struck: bool,
    gone: bool,
    shown: f32,
    /// The attacker plays its last motion.
    plays: bool,
    /// The targets' blows, how many of them have begun.
    blows: Vec<Blow>,
    begun: usize,
    /// The scene's light as it goes, as it was last set, and the fog's limit as it was.
    light: f32,
    lit: f32,
    fog: f32,
    frame: i32,
    on: [bool; 8],
    parts: [Part; 8],
}

impl Fury {
    pub(super) fn new(kind: Furies) -> Fury {
        Fury {
            kind,
            // (MsEffectReady's second: Death Fury with 0, 0686 with 1.)
            ready: Ready::with(i32::from(kind == Furies::Foes)),
            id: 0,
            attacker: 0,
            attacker_body: 0,
            stand: IDENTITY,
            body: 0,
            motion: 0,
            length: 0,
            struck: false,
            gone: false,
            shown: 1.0,
            plays: false,
            blows: Vec::new(),
            begun: 0,
            light: 1.0,
            lit: 1.0,
            fog: 0.0,
            frame: 0,
            on: SCHEDULES.map(|(_, act)| act != Act::Attacker || kind == Furies::DeathFury),
            parts: std::array::from_fn(|_| Part::default()),
        }
    }

    /// The run entry: the effect said ready.
    pub(super) fn ready_step(&mut self, h: &mut Host) -> bool {
        self.ready.step(h, self.id)
    }

    fn place(&self) -> [f32; 3] {
        [self.stand[12], self.stand[13], self.stand[14]]
    }

    /// 100010f0: the Reaper's matrix: the attacker's, behind it and over it.
    fn stands(&mut self, h: &Host) {
        let Some(api) = h.api.as_deref() else { return };
        let Some(root) = api.chr_root(self.attacker_body) else {
            log::error!("GAP: effect Death Fury: the attacker has no matrix yet");
            return;
        };
        let mut m = root;
        for row in 0..3 {
            let v = vu0_normalize([root[4 * row], root[4 * row + 1], root[4 * row + 2], root[4 * row + 3]]);
            m[4 * row..4 * row + 4].copy_from_slice(&v);
        }
        let back = -(api.chr_thickness(self.attacker_body) + BEHIND);
        for k in 0..3 {
            m[12 + k] += m[8 + k] * back;
        }
        m[13] -= ABOVE;
        self.stand = m;
    }

    /// 10002ed0: the Reaper's motions one after the other.
    fn step_motions(&mut self, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut().filter(|_| self.motion < DOOMS.len()) else { return };
        if self.length == 0 {
            self.length = api.own_body_motion(self.body, DOOMS[self.motion]);
            if self.length == -1 {
                self.motion = DOOMS.len();
                return;
            }
        }
        if self.length == (api.motion_clock(self.body) >> 8) + 1 {
            self.motion += 1;
            if let Some(&motion) = DOOMS.get(self.motion) {
                self.length = api.own_body_motion(self.body, motion);
            }
        }
    }

    /// 10001ae0, 0686's 10001c10: the scene's light down until the last blow, then up again. Whether it goes on.
    fn step_light(&mut self, h: &mut Host) -> bool {
        if self.struck {
            self.light += LIGHTER;
            if 1.0 <= self.light {
                self.light = 1.0;
                return false;
            }
            self.light = self.light.max(DARK);
        } else {
            self.light = (self.light - DARKER).clamp(DARK, 1.0);
        }
        let Some(api) = h.api.as_deref_mut() else { return true };
        api.set_colour_mul([self.light; 4]);
        api.set_colour_add([0x80; 4]);
        if self.kind == Furies::Foes {
            api.scale_light_colour([self.light / self.lit; 3]);
            self.lit = self.light;
            api.set_fog_limit(self.fog * self.light);
        }
        true
    }
}

impl Effect {
    /// 10001f10, 0686's 100020c0.
    pub(super) fn fury_start(&mut self, s: &mut Fury, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        *s = Fury::new(s.kind);
        s.id = id;
        s.attacker = id as u8;
        s.attacker_body = api.chr_handle(s.attacker);
        s.blows = api
            .target_random_list(s.attacker)
            .into_iter()
            .map(|slot| Blow { slot, left: 0, at: [0.0; 4], part: Part::default() })
            .collect();
        s.stands(h);
    }

    /// 10002280 with 10003010: the schedules' frame; all of them over, the effect is.
    pub(super) fn fury_draw(&mut self, s: &mut Fury, h: &mut Host) {
        self.world = h.view;
        if s.on.iter().all(|on| !on) {
            return;
        }
        for (n, (from, act)) in SCHEDULES.into_iter().enumerate() {
            if !s.on[n] || s.frame < from {
                continue;
            }
            let mut part = std::mem::take(&mut s.parts[n]);
            if s.frame == from && h.ticking {
                self.fury_begin(s, &mut part, act, h);
            }
            if !self.fury_step(s, &mut part, act, h) {
                self.fury_finish(s, &mut part, act, h);
                s.on[n] = false;
                if s.on.iter().all(|on| !on) {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.effect_done(s.id);
                    }
                    return;
                }
            }
            s.parts[n] = part;
        }
        if h.ticking {
            s.frame += 1;
            if s.frame == 5 {
                let [x, y, z] = s.place();
                self.reaper_sound(h, 0, [x, y, z, 1.0]);
            }
        }
    }

    /// 100021a0: the Reaper let go (and whatever part a stopped effect still had).
    pub(super) fn fury_stop(&mut self, s: &mut Fury, h: &mut Host) {
        for part in s.parts.iter_mut().chain(s.blows.iter_mut().map(|b| &mut b.part)) {
            self.event_part_free(h, part);
        }
        if let Some(api) = h.api.as_deref_mut().filter(|_| s.body != 0) {
            api.free_effect_body(std::mem::take(&mut s.body));
        }
    }

    /// A schedule's first call.
    fn fury_begin(&mut self, s: &mut Fury, part: &mut Part, act: Act, h: &mut Host) {
        let [x, y, z] = s.place();
        match act {
            Act::Light => {
                (s.light, s.lit) = (1.0, 1.0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_set(4);
                    s.fog = api.fog_limit();
                }
            }
            Act::Circle => {
                *part = self.reaper_part(h, CIRCLE, [x, y + 1.0, z, 1.0], f32::from_bits(0x3d2f_1aa0));
            }
            Act::Reaper => {
                s.gone = false;
                if let Some(api) = h.api.as_deref_mut().filter(|_| s.body == 0) {
                    s.body = api.effect_body(MODEL);
                    api.stand_free(s.body);
                }
                (s.motion, s.length) = (0, 0);
            }
            Act::Glow => *part = self.reaper_part(h, GLOW, [x, y + 1.809_998, z, 1.0], 0.0375),
            Act::HandGlow => *part = self.reaper_part(h, HAND_GLOW, [x, y, z, 1.0], 0.075),
            Act::Hits => {
                s.begun = 1;
                for blow in &mut s.blows {
                    blow.left = BLOW_FRAMES;
                    if let Some(api) = h.api.as_deref() {
                        blow.at = api.chr_point(api.chr_handle(blow.slot), MIDDLE);
                    }
                    blow.part = self.reaper_part(h, BLOW, blow.at, 0.1875);
                }
            }
            Act::Attacker => s.plays = false,
            Act::Fades => s.shown = 1.0,
        }
    }

    /// A schedule's call of every frame: whether it goes on.
    fn fury_step(&mut self, s: &mut Fury, part: &mut Part, act: Act, h: &mut Host) -> bool {
        match act {
            Act::Light => s.step_light(h),
            Act::Circle => self.reaper_placed(part, h),
            Act::Reaper => {
                if s.kind == Furies::DeathFury {
                    s.stands(h);
                }
                let m = sized(s.stand, SIZE);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_org(s.body, Some(m));
                }
                s.step_motions(h);
                !s.gone
            }
            Act::Glow => {
                let [x, y, z] = s.place();
                part.place = place_block([x, y + 1.809_998, z], [0; 3], 0.0375);
                self.fury_glow(s, part, GLOW, h)
            }
            Act::HandGlow => {
                let at = apply4(&s.stand, HAND);
                part.place[..4].copy_from_slice(&at);
                self.fury_glow(s, part, HAND_GLOW, h)
            }
            Act::Hits => self.fury_blows(s, h),
            Act::Attacker => {
                let Some(api) = h.api.as_deref_mut() else { return false };
                if s.plays {
                    return api.motion_check(s.attacker) != -1;
                }
                // Both are none until the first blow.
                let all = if s.begun == 0 { 0 } else { s.blows.len() };
                if all == 1 && s.begun == 1 || all as i32 - 1 == s.begun as i32 {
                    api.effect_motion(s.attacker, LAST_BLOW);
                    s.plays = true;
                }
                true
            }
            Act::Fades => {
                if !s.struck {
                    return true;
                }
                if h.ticking {
                    s.shown -= f32::from_bits(0x3d08_8889);
                }
                s.shown = s.shown.clamp(0.0, 1.0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.chr_transparency(s.body, s.shown, 0);
                }
                s.gone = s.gone || s.shown == 0.0;
                s.shown != 0.0
            }
        }
    }

    /// 10001630, 10001860: a light begins again as often as it is over, and pales after the last blow until nothing is left.
    fn fury_glow(&mut self, s: &Fury, part: &mut Part, record: u32, h: &mut Host) -> bool {
        if !self.reaper_placed(part, h) {
            self.event_part_free(h, part);
            let place = part.place;
            *part = self.event_part(h, record);
            part.place = place;
        }
        if s.struck {
            part.colour[3] = part.colour[3].wrapping_sub(PALER as u16);
        }
        !s.struck || 0 < part.colour[3] as i16
    }

    /// 10001470: the blows begun go on; at a blow's fifteenth frame it hits and the next begins, the same frame.
    fn fury_blows(&mut self, s: &mut Fury, h: &mut Host) -> bool {
        let mut n = 0;
        while n < s.begun.min(s.blows.len()) {
            let blow = &mut s.blows[n];
            n += 1;
            if blow.left == 0 {
                continue;
            }
            if blow.left == BLOW_FRAMES {
                self.reaper_sound(h, 1, blow.at);
            }
            self.reaper_placed(&mut blow.part, h);
            blow.left -= 1;
            if blow.left == BLOW_HITS {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(s.attacker, i32::from(blow.slot), 0);
                }
                s.begun = (s.begun + 1).min(s.blows.len());
            } else if blow.left == 0 {
                self.event_part_free(h, &mut blow.part);
            }
        }
        let goes_on = s.blows.iter().any(|b| b.left != 0);
        s.struck = !goes_on;
        goes_on
    }

    /// A schedule's last call.
    fn fury_finish(&mut self, s: &mut Fury, part: &mut Part, act: Act, h: &mut Host) {
        match act {
            Act::Light => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_clear(4);
                    if s.kind == Furies::Foes {
                        // 10001090: (the fog's colours and distances are put back too; nothing here changes them.)
                        api.scale_light_colour([1.0 / s.lit; 3]);
                        api.set_fog_limit(s.fog);
                    }
                }
                s.lit = 1.0;
            }
            Act::Fades => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_calc_norm(s.body, false);
                }
            }
            Act::Reaper | Act::Hits | Act::Attacker => {}
            Act::Circle | Act::Glow | Act::HandGlow => self.event_part_free(h, part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load_and_their_schedules_are_these() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, at, kind) in [(443, 0x1009_8b48, Furies::DeathFury), (686, 0x1009_8b50, Furies::Foes)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let on = Fury::new(kind).on;
            for (n, (from, _)) in
                SCHEDULES.into_iter().zip(on).filter(|(_, on)| *on).map(|(s, _)| s).enumerate()
            {
                let row = at + 0x18 * n as u32;
                assert_eq!(e.space.u32(row) as i32, from, "{magic} {n}");
                assert_eq!(e.space.u32(row + 4) as i32, -1, "{magic} {n}");
            }
            for (n, &motion) in DOOMS.iter().chain(&[0]).enumerate() {
                assert_eq!(e.space.u32(0x1009_8b00 + 0x10 * n as u32), motion, "{magic} motion {n}");
            }
            for n in 0..4 {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic} part {n}");
            }
        }
    }
}
