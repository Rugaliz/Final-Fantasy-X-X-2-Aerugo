//! 0351 Mega Death: the Reaper of Death and Doom ([`super::reaper`]) rises before the attacker; one after another the targets it
//! kills are struck and a light leaves each for the Reaper's hand; when all are there it bursts, and the Reaper dissolves.
//!
//! Decompile: work/decomp/magic0351.

use super::Part;
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::own_commands::Ready;
use super::rcef::{cross, vu0_normalize};
use super::reaper::{DOOMS, MIDDLE, MODEL, OVER_SPEED, sized};
use super::sdk::EffectSound;
use crate::chr::elements::{IDENTITY, Mat};
use crate::et::ops::SplinePath;

/// What a schedule does; those of a target say which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Sign,
    Circle,
    Reaper,
    Light,
    Dissolve,
    Struck(usize),
    Soul(usize),
    Staggers(usize),
    Burst,
    Hits,
}

/// 100cafd8: the frame a schedule begins at, whether it lasts one frame (else until it says it is over), what it does.
const SCHEDULES: [(i32, bool, Act); 16] = [
    (0, false, Act::Sign),
    (20, false, Act::Circle),
    (35, false, Act::Reaper),
    (35, false, Act::Light),
    (135, false, Act::Dissolve),
    (135, false, Act::Struck(0)),
    (150, false, Act::Struck(1)),
    (165, false, Act::Struck(2)),
    (135, false, Act::Soul(0)),
    (150, false, Act::Soul(1)),
    (165, false, Act::Soul(2)),
    (135, true, Act::Staggers(0)),
    (150, true, Act::Staggers(1)),
    (165, true, Act::Staggers(2)),
    (135, false, Act::Burst),
    (135, false, Act::Hits),
];
/// Where the Reaper stands; its hand from there; its size, and the sign's.
const PLACE: [f32; 4] = [0.0, -30.0, -54.0, 0.0];
const HAND: [f32; 3] = [0.0, -10.0, -10.0];
const SIZE: f32 = 0.75 * 0.001;
const SIGN_SIZE: f32 = f32::from_bits(0x3d5a_e148);
const SIGN_UNDER: f32 = 7.593_75;
/// The particle records and their sizes: the sign, the circle, a blow, a soul, the burst.
const SIGN: u32 = 0;
const CIRCLE: (u32, u32) = (1, 0x3d2f_1aa0);
const BLOW: (u32, u32) = (2, 0x3e19_999a);
const SOUL: (u32, u32) = (3, 0x3db6_45a2);
const BURST: (u32, u32) = (4, 0x3d0f_5c29);
/// How far the scene goes dark, and by how much a frame; how much lighter.
const DARK: f32 = 0.8;
const DARKER: f32 = 0.013_333_333;
const LIGHTER: f32 = 0.01;
/// The texture that runs over the Reaper as it goes, and how much of it goes a frame.
const OVER_TEXTURE: u32 = 5;
const LESS: f32 = 0.022_222_223;
/// A soul's way a frame, and how far off its line it goes to the sides and up and down.
const PACE: f32 = 0.05;
const ASIDE: f32 = 22.0;
const UP: f32 = 10.0;
/// The burst's frames until the hits land and the screen's colour goes, and until the Reaper does.
const HITS_AT: i32 = 0x28;
const GOES_AT: i32 = 0x3c;
/// With no one to kill: the frames after which the Reaper goes and the light comes back.
const IDLE_GOES: i32 = 0xb9;
const IDLE_LIGHT: i32 = 0xdd;
const FLASH: [u8; 3] = [0x60; 3];

/// A target: whether it dies, the light that leaves it: its way, how far along, where.
#[derive(Debug, Clone, PartialEq)]
struct Target {
    slot: u8,
    dies: bool,
    way: SplinePath,
    along: f32,
    at: [f32; 4],
}

/// A command's state.
#[derive(Debug, Clone, PartialEq)]
pub struct MegaDeath {
    id: u32,
    pub(super) ready: Ready,
    targets: Vec<Target>,
    /// None of them dies.
    idle: bool,
    body: u32,
    motion: usize,
    length: i32,
    gone: bool,
    shown: f32,
    scroll: i32,
    light: f32,
    lit: f32,
    fog: f32,
    flash: i32,
    /// The frames since every light is at the hand.
    there: i32,
    frame: i32,
    on: [bool; 16],
    parts: [Part; 16],
}

impl Default for MegaDeath {
    fn default() -> MegaDeath {
        MegaDeath {
            id: 0,
            ready: Ready::with(1),
            targets: Vec::new(),
            idle: true,
            body: 0,
            motion: 0,
            length: 0,
            gone: false,
            shown: 1.0,
            scroll: 0,
            light: 1.0,
            lit: 1.0,
            fog: 0.0,
            flash: 0x80,
            there: 0,
            frame: 0,
            on: [true; 16],
            parts: std::array::from_fn(|_| Part::default()),
        }
    }
}

impl MegaDeath {
    pub(super) fn ready_step(&mut self, h: &mut Host) -> bool {
        self.ready.step(h, self.id)
    }

    /// The target that dies, if there is one of that number.
    fn dying(&self, k: usize) -> Option<&Target> {
        self.targets.get(k).filter(|t| t.dies)
    }

    /// 100024b0: the scene's light down until the lights are at the hand, then up again, a little red in it. Whether it goes on.
    fn step_light(&mut self, h: &mut Host) -> bool {
        if self.there < 1 && !(self.idle && IDLE_LIGHT <= self.frame) {
            self.light = (self.light - DARKER).clamp(DARK, 1.0);
        } else {
            self.light = (self.light + LIGHTER).clamp(DARK, 1.0);
            if self.light == 1.0 {
                return false;
            }
        }
        let Some(api) = h.api.as_deref_mut() else { return true };
        api.set_colour_mul([self.light; 4]);
        api.scale_light_colour([self.light / self.lit; 3]);
        self.lit = self.light;
        api.set_fog_limit(self.fog * self.light);
        api.set_colour_add([((1.0 - self.light) * 128.0 + 128.0) as i32, 0x80, 0x80, 0x80]);
        true
    }

    /// 10003a80: the Reaper's motions one after the other.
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
}

/// 10001310: a light's way to the Reaper's hand: a line whose two middle points lie off it at random.
fn way_of(h: &mut Host, from: [f32; 4]) -> SplinePath {
    let hand: [f32; 4] = std::array::from_fn(|k| PLACE[k] + if k < 3 { HAND[k] } else { 0.0 });
    let way: [f32; 4] = std::array::from_fn(|k| hand[k] - from[k]);
    let mut off = |far: f32| {
        let r = h.api.as_deref_mut().map_or(0, |a| a.effect_random());
        ((r & 0x7fff) as f32 / 32767.0 - 0.5) * 2.0 * far
    };
    let mut points = [[0.0f32; 4]; 4];
    let mut part = 0.0f32;
    for (n, p) in points.iter_mut().enumerate() {
        *p = std::array::from_fn(|k| from[k] + way[k] * part);
        if n == 1 || n == 2 {
            let side = vu0_normalize(cross([0.0, 1.0, 0.0, 1.0], way));
            let far = off(ASIDE);
            (0..3).for_each(|k| p[k] += far * side[k]);
            p[1] += off(UP);
        }
        part += 0.333_333_34;
    }
    SplinePath::new(&points)
}

fn at_reaper(size: f32, under: f32) -> Mat {
    let mut m = sized(IDENTITY, size);
    (m[12], m[13], m[14]) = (PLACE[0], PLACE[1] + under, PLACE[2]);
    m
}

impl Effect {
    /// 100027d0.
    pub(super) fn mega_death_start(&mut self, s: &mut MegaDeath, h: &mut Host, id: u32) {
        *s = MegaDeath { id, ..MegaDeath::default() };
        let Some(api) = h.api.as_deref_mut() else { return };
        let attacker = id as u8;
        // 0x65c: the targets nearest the line between the sides first.
        for slot in api.target_sort_list(attacker, 0) {
            let dies = api.damage_status(attacker, slot).words_on[0] & 1 != 0;
            s.targets.push(Target { slot, dies, way: SplinePath::default(), along: 0.0, at: [0.0; 4] });
        }
        s.idle = s.targets.iter().all(|t| !t.dies);
        for (n, v) in PLACE[..3].iter().enumerate() {
            api.set_camera_float(n as u32, *v);
        }
    }

    /// 10002c40 with 10003bc0: the schedules' frame; all of them over, the effect is.
    pub(super) fn mega_death_draw(&mut self, s: &mut MegaDeath, h: &mut Host) {
        self.world = h.view;
        if s.on.iter().all(|on| !on) {
            return;
        }
        for (n, (from, once, act)) in SCHEDULES.into_iter().enumerate() {
            if !s.on[n] || s.frame < from {
                continue;
            }
            let mut part = std::mem::take(&mut s.parts[n]);
            if s.frame == from && h.ticking {
                self.mega_death_begin(s, &mut part, act, h);
            }
            if once || !self.mega_death_step(s, &mut part, act, h) {
                self.mega_death_finish(s, &mut part, act, h);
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
        }
    }

    /// 10002b60: the Reaper let go (and whatever part a stopped effect still had).
    pub(super) fn mega_death_stop(&mut self, s: &mut MegaDeath, h: &mut Host) {
        for part in &mut s.parts {
            self.event_part_free(h, part);
        }
        if let Some(api) = h.api.as_deref_mut().filter(|_| s.body != 0) {
            api.free_effect_body(std::mem::take(&mut s.body));
        }
    }

    fn mega_death_sound(&self, n: u32) -> EffectSound {
        EffectSound::of(&self.space, super::relocate::oef2_get(&self.space, self.layout.oef2, 6, n))
    }

    /// A schedule's first call.
    fn mega_death_begin(&mut self, s: &mut MegaDeath, part: &mut Part, act: Act, h: &mut Host) {
        let middle = |h: &Host, slot: u8| {
            h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(a.chr_handle(slot), MIDDLE))
        };
        let sized_part = |e: &mut Effect, h: &mut Host, (record, size): (u32, u32), at: [f32; 4]| {
            e.reaper_part(h, record, at, f32::from_bits(size))
        };
        match act {
            Act::Sign => {
                *part = self.event_part(h, SIGN);
                let sound = self.mega_death_sound(0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_on(sound, 0x40, 0x100);
                }
            }
            Act::Circle => {
                *part = sized_part(self, h, CIRCLE, [PLACE[0], PLACE[1] + 1.0, PLACE[2], 1.0]);
            }
            Act::Reaper => {
                s.gone = false;
                if let Some(api) = h.api.as_deref_mut().filter(|_| s.body == 0) {
                    s.body = api.effect_body(MODEL);
                    api.stand_free(s.body);
                }
                (s.motion, s.length) = (0, 0);
            }
            Act::Light => {
                (s.light, s.lit) = (1.0, 1.0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_set(4);
                    s.fog = api.fog_limit();
                }
            }
            Act::Dissolve => {
                (s.shown, s.scroll) = (1.0, 0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_calc_norm(s.body, true);
                }
            }
            Act::Struck(k) => {
                let Some(target) = s.targets.get(k) else { return };
                if target.dies {
                    let at = middle(h, target.slot);
                    *part = sized_part(self, h, BLOW, at);
                } else if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(s.id as u8, i32::from(target.slot), 0);
                }
            }
            Act::Soul(k) => {
                let Some(target) = s.targets.get_mut(k).filter(|t| t.dies) else { return };
                let from = middle(h, target.slot);
                *part = sized_part(self, h, SOUL, from);
                target.way = way_of(h, from);
                target.along = 0.0;
                let [x, y, z] = target.way.at(0.0);
                target.at = [x, y, z, 1.0];
                let sound = self.mega_death_sound(1);
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_play(sound, target.at, 0x100);
                }
            }
            Act::Staggers(k) => {
                if let Some(target) = s.dying(k)
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.damage_motion(target.slot, 5, 1);
                }
            }
            Act::Burst => {
                let hand = [PLACE[0] + HAND[0], PLACE[1] + HAND[1], PLACE[2] + HAND[2], 1.0];
                *part = sized_part(self, h, BURST, hand);
                s.flash = 0x80;
            }
            Act::Hits => {}
        }
    }

    /// A schedule's call of every frame: whether it goes on.
    fn mega_death_step(&mut self, s: &mut MegaDeath, part: &mut Part, act: Act, h: &mut Host) -> bool {
        match act {
            Act::Sign => !self.event_part_step(h, part, at_reaper(SIGN_SIZE, SIGN_UNDER)),
            Act::Circle => self.reaper_placed(part, h),
            Act::Reaper => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_org(s.body, Some(at_reaper(SIZE, 0.0)));
                }
                s.step_motions(h);
                !s.gone
            }
            Act::Light => s.step_light(h),
            Act::Dissolve => {
                if s.there <= GOES_AT && !(s.idle && IDLE_GOES < s.frame) {
                    return true;
                }
                if h.ticking {
                    s.shown -= LESS;
                }
                s.shown = s.shown.clamp(0.0, 1.0);
                let Some(api) = h.api.as_deref_mut() else { return false };
                api.chr_transparency(s.body, s.shown, 0);
                let at = s.scroll;
                s.scroll = at.wrapping_add(OVER_SPEED);
                if let Some(body) = api.body_key(s.body) {
                    self.reaper_over(body, OVER_TEXTURE, at, s.shown, s.shown);
                }
                s.gone = s.gone || s.shown == 0.0;
                s.shown != 0.0
            }
            Act::Struck(k) => s.dying(k).is_some() && self.reaper_placed(part, h),
            Act::Soul(k) => self.mega_death_soul(s, part, k, h),
            Act::Staggers(_) => false,
            Act::Burst => {
                if s.idle {
                    return false;
                }
                if s.targets.iter().take(3).any(|t| t.dies && t.along < 0.9) {
                    return true;
                }
                if s.there == 0 {
                    let sound = self.mega_death_sound(2);
                    if let Some(api) = h.api.as_deref_mut() {
                        api.sound_on(sound, 0x40, 0x100);
                    }
                }
                s.there += 1;
                if HITS_AT < s.there {
                    s.flash = (s.flash - 0xc).clamp(0, 0x80);
                    if let Some(api) = h.api.as_deref_mut() {
                        api.screen_filter(FLASH, s.flash as i16);
                    }
                }
                self.reaper_placed(part, h)
            }
            Act::Hits => {
                if s.idle {
                    return false;
                }
                if s.there < HITS_AT {
                    return true;
                }
                if let Some(api) = h.api.as_deref_mut() {
                    for target in s.targets.iter().take(3).filter(|t| t.dies) {
                        api.set_damage_all(s.id as u8, i32::from(target.slot), 0);
                    }
                }
                false
            }
        }
    }

    /// 100019c0: a light on its way, begun again as often as it is over, until all of them are at the hand.
    fn mega_death_soul(&mut self, s: &mut MegaDeath, part: &mut Part, k: usize, h: &mut Host) -> bool {
        let Some(target) = s.targets.get_mut(k).filter(|t| t.dies) else { return false };
        target.along = (target.along + PACE).min(1.0);
        let [x, y, z] = target.way.at(target.along);
        target.at = [x, y, z, 1.0];
        part.place = place_block([x, y, z], [0; 3], f32::from_bits(SOUL.1));
        if s.there != 0 {
            part.colour[3] = (f32::from(part.colour[3]) * 0.8) as i32 as u16;
        }
        if !self.reaper_placed(part, h) {
            self.event_part_free(h, part);
            let place = part.place;
            *part = self.event_part(h, SOUL.0);
            part.place = place;
        }
        // (The sound's place then follows one past the last target's, which no one hears move.)
        s.targets.iter().take(3).any(|t| t.dies && t.along != 1.0)
    }

    /// A schedule's last call.
    fn mega_death_finish(&mut self, s: &mut MegaDeath, part: &mut Part, act: Act, h: &mut Host) {
        match act {
            Act::Light => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_clear(4);
                    api.scale_light_colour([1.0 / s.lit; 3]);
                    api.set_fog_limit(s.fog);
                }
                s.lit = 1.0;
            }
            Act::Dissolve => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_calc_norm(s.body, false);
                }
            }
            Act::Reaper | Act::Staggers(_) | Act::Hits => {}
            Act::Struck(k) | Act::Soul(k) => {
                if s.dying(k).is_some() {
                    self.event_part_free(h, part);
                }
            }
            Act::Sign | Act::Circle | Act::Burst => self.event_part_free(h, part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_schedules_are_these() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0351.dll")).unwrap();
        let e = Effect::load(351, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for (n, (from, once, _)) in SCHEDULES.into_iter().enumerate() {
            let row = 0x100c_afd8 + 0x18 * n as u32;
            assert_eq!(e.space.u32(row) as i32, from, "{n}");
            assert_eq!(e.space.u32(row + 4) as i32, if once { 1 } else { -1 }, "{n}");
        }
        for (n, &motion) in DOOMS.iter().chain(&[0]).enumerate() {
            assert_eq!(e.space.u32(0x100c_af50 + 0x10 * n as u32), motion, "motion {n}");
        }
        for n in 0..5 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "record {n}");
        }
    }
}
