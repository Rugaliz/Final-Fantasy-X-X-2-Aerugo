//! Death (0098) and Doom (0188): the scene goes dark, the Reaper rises before the first target out of a circle on the ground
//! and strikes, and dissolves again. Both files run a list of schedules by the frame; Death's has two, for a target it kills and
//! one it does not. Decompiles: work/decomp/magic0098, magic0188.

use super::battle_magic::element_point;
use super::bit_parts::place_frame;
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::own_commands::Ready;
use super::rcef::{cross, vu0_normalize};
use super::sdk::{EffectSound, vibration_bytes};
use super::{Part, RenderCall, SpecularDraw, SpecularParameters, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul};

/// The Reaper's model, and its motions: Death's on a kill and else, Doom's.
pub(super) const MODEL: u16 = 0x3015;
const KILLS: [u32; 3] = [0xc1, 0xc3, 0xc4];
const FAILS: [u32; 2] = [0xc1, 0xc2];
pub(super) const DOOMS: [u32; 3] = [0xb1, 0xbb, 0xbc];
/// The option point of a body the Reaper looks at.
pub(super) const MIDDLE: u32 = 0x10;
/// A thousandth: the size of a model as its file has it.
const MODEL_UNIT: f32 = f32::from_bits(0x3a83_126f);
/// How far the scene goes dark, and by how much a frame.
pub(super) const DARK: f32 = 0.3;
pub(super) const DARKER: f32 = f32::from_bits(0x3d3f_258c);
pub(super) const LIGHTER: f32 = 0.035;
/// What dissolves over the Reaper: its colour, and how fast Doom's runs.
const OVER: [f32; 3] = [200.0 / 128.0, 30.0 / 128.0, 50.0 / 128.0];
pub(super) const OVER_SPEED: i32 = 0x3_9990;
const OVER_TEXTURE: u32 = 3;
/// The colour of the screen as the blow falls.
const FLASH: [u8; 3] = [0x60; 3];

/// Which of the two a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaps {
    Death,
    Doom,
}

/// What a schedule does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Light,
    Circle,
    Reaper,
    Dissolve,
    Hits,
    /// Death's cut, and what gathers at the Reaper's hand and bursts there.
    Cut,
    Hand,
    HandBursts,
    /// Doom's sign before the Reaper, and the mark on the target.
    Sign,
    Mark,
}

/// A schedule: the frame it begins at, its frames (none: until it says it is over), what it does.
type Schedule = (i32, Option<i32>, Act);

/// 10006028, 10006768 and 0188's 100cb000.
const DEATH_FAILS: [Schedule; 6] = [
    (15, None, Act::Light),
    (0, None, Act::Circle),
    (15, None, Act::Reaper),
    (80, None, Act::Dissolve),
    (65, Some(1), Act::Hits),
    (66, None, Act::Cut),
];
const DEATH_KILLS: [Schedule; 8] = [
    (15, None, Act::Light),
    (0, None, Act::Circle),
    (15, None, Act::Reaper),
    (175, None, Act::Dissolve),
    (66, None, Act::Cut),
    (96, Some(65), Act::Hand),
    (143, None, Act::HandBursts),
    (148, None, Act::Hits),
];
const DOOM: [Schedule; 7] = [
    (0, None, Act::Sign),
    (15, None, Act::Light),
    (0, None, Act::Circle),
    (15, None, Act::Reaper),
    (131, None, Act::Dissolve),
    (88, None, Act::Mark),
    (138, Some(1), Act::Hits),
];

/// A command's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaper {
    kind: Reaps,
    id: u32,
    pub(super) ready: Ready,
    attacker: u8,
    target: u8,
    target_body: u32,
    /// Whether the attacker and its target are of one side.
    one_side: bool,
    /// Whether the command does to the target what it is for (its hits put the status on).
    works: bool,
    /// Where the Reaper stands, the target as it stood, its middle.
    place: [f32; 4],
    stood: [f32; 4],
    middle: [f32; 4],
    /// The Reaper: its body, its matrix, the motion it plays and that one's frames; whether it has dissolved.
    body: u32,
    stand: Mat,
    motion: usize,
    length: i32,
    gone: bool,
    shown: f32,
    scroll: i32,
    /// The scene's light as it goes, as it was last set, and the fog's limit as it was.
    light: f32,
    lit: f32,
    fog: f32,
    /// The cut's matrix, the screen's colour.
    cut: Mat,
    flash: i32,
    frame: i32,
    /// The schedules still to run or running, and their parts.
    on: Vec<bool>,
    parts: Vec<Part>,
}

impl Reaper {
    pub(super) fn new(kind: Reaps) -> Reaper {
        Reaper {
            kind,
            id: 0,
            ready: Ready::with(1),
            attacker: 0,
            target: 0,
            target_body: 0,
            one_side: false,
            works: false,
            place: [0.0; 4],
            stood: [0.0; 4],
            middle: [0.0; 4],
            body: 0,
            stand: IDENTITY,
            motion: 0,
            length: 0,
            gone: false,
            shown: 1.0,
            scroll: 0,
            light: 1.0,
            lit: 1.0,
            fog: 0.0,
            cut: IDENTITY,
            flash: 0,
            frame: 0,
            on: Vec::new(),
            parts: Vec::new(),
        }
    }

    /// The run entry: the effect said ready.
    pub(super) fn ready_step(&mut self, h: &mut Host) -> bool {
        self.ready.step(h, self.id)
    }

    fn schedules(&self) -> &'static [Schedule] {
        match (self.kind, self.works) {
            (Reaps::Death, false) => &DEATH_FAILS,
            (Reaps::Death, true) => &DEATH_KILLS,
            (Reaps::Doom, _) => &DOOM,
        }
    }

    /// How far before a target the Reaper stands, by the target's model where its thickness is no measure of it (100011a0,
    /// 0188's 100014b0).
    fn further(&self, model: u32) -> f32 {
        match (self.kind, model) {
            (Reaps::Death, 0x1015 | 0x1127) => 20.0,
            (Reaps::Death, 0x1077) => -40.0,
            (Reaps::Doom, 0x111a) => 25.0,
            (Reaps::Doom, 0x1015) => 18.0,
            (Reaps::Doom, 0x102d) => 45.0,
            (Reaps::Doom, 0x108c) => 110.0,
            (Reaps::Doom, 0x1127) => 20.0,
            (Reaps::Doom, 0x112c) => 40.0,
            _ => 0.0,
        }
    }

    /// 100018e0, 0188's 10001940: the Reaper's matrix: its face from the target, or from the target's side to the attacker's.
    fn stands(&self, h: &Host) -> Mat {
        let (away, size) = match self.kind {
            Reaps::Death => (less(self.place, self.middle), MODEL_UNIT),
            Reaps::Doom => {
                let level = [self.middle[0], self.place[1], self.middle[2], 1.0];
                let away = match h.api.as_deref().filter(|_| !self.one_side) {
                    Some(a) => less(a.home_place_now(self.attacker), a.home_place_now(self.target)),
                    None => less(self.place, level),
                };
                (away, 0.75 * 0.001)
            }
        };
        sized(facing(away, self.place), size)
    }

    /// 10003fc0: the Reaper's motions one after the other.
    fn step_motions(&mut self, h: &mut Host) {
        let list: &[u32] = match (self.kind, self.works) {
            (Reaps::Death, true) => &KILLS,
            (Reaps::Death, false) => &FAILS,
            (Reaps::Doom, _) => &DOOMS,
        };
        let Some(api) = h.api.as_deref_mut().filter(|_| self.motion < list.len()) else { return };
        if self.length == 0 {
            self.length = api.own_body_motion(self.body, list[self.motion]);
            if self.length == -1 {
                self.motion = list.len();
                return;
            }
        }
        if self.length == (api.motion_clock(self.body) >> 8) + 1 {
            self.motion += 1;
            if let Some(&motion) = list.get(self.motion) {
                self.length = api.own_body_motion(self.body, motion);
            }
        }
    }

    /// 10001f10, 0188's 100023b0: the scene's light down, and up again once the Reaper goes. Whether it goes on.
    fn step_light(&mut self, h: &mut Host) -> bool {
        let dark_until = if self.schedules().len() == DEATH_FAILS.len() { 0x50 } else { 0xaf };
        if self.frame <= dark_until {
            self.light = (self.light - DARKER).clamp(DARK, 1.0);
        } else {
            self.light += LIGHTER;
            if 1.0 <= self.light {
                self.light = 1.0;
                return false;
            }
            self.light = self.light.max(DARK);
        }
        let Some(api) = h.api.as_deref_mut() else { return true };
        api.set_colour_mul([self.light; 4]);
        api.set_colour_add([0x80; 4]);
        api.scale_light_colour([self.light / self.lit; 3]);
        self.lit = self.light;
        api.set_fog_limit(self.fog * self.light);
        true
    }
}

fn less(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] - b[k])
}

/// A matrix whose Z is along `ahead`, at `at`.
fn facing(ahead: [f32; 4], at: [f32; 4]) -> Mat {
    let z = vu0_normalize(ahead);
    let x = cross([0.0, 1.0, 0.0, 1.0], z);
    let y = vu0_normalize(cross(z, x));
    let x = vu0_normalize(x);
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, at[0], at[1], at[2], 1.0]
}

pub(super) fn sized(mut m: Mat, k: f32) -> Mat {
    m[..12].iter_mut().for_each(|v| *v *= k);
    m
}

impl Effect {
    /// 10002ba0, 0188's 10002860.
    pub(super) fn reaper_start(&mut self, s: &mut Reaper, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        *s = Reaper::new(s.kind);
        s.id = id;
        s.attacker = id as u8;
        let Some(&target) = api.target_list(s.attacker).first() else { return };
        s.target = target;
        s.target_body = api.chr_handle(target);
        let side = |slot: u8| match (api.battle_list(9).contains(&slot), api.battle_list(0xb).contains(&slot))
        {
            (true, _) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
        s.one_side = side(s.attacker).is_some() && side(s.attacker) == side(target);
        let Some(root) = api.chr_root(s.target_body) else {
            log::error!("GAP: effect {}: the target has no matrix yet", self.magic);
            return;
        };
        s.stood = [root[12], root[13], root[14], root[15]];
        s.middle = api.chr_point(s.target_body, MIDDLE);
        let before = if s.one_side {
            vu0_normalize([root[8], root[9], root[10], root[11]]).map(|v| -v)
        } else {
            vu0_normalize(less(api.home_place_now(s.attacker), api.home_place_now(target)))
        };
        let thick = api.chr_thickness(s.target_body) + s.further(api.chr_id(target));
        match s.kind {
            Reaps::Death => {
                let far = (f64::from(thick + 6.0) + 6.0) as f32;
                s.place = std::array::from_fn(|k| s.middle[k] + before[k] * far);
                // Above the ground by the height of its middle, or a little over its feet when that is low.
                let up = ((s.middle[1] - s.stood[1]) as i32).abs() as f32;
                s.place[1] = if up < 19.2 { s.stood[1] - 19.2 } else { s.place[1] - 8.0 };
            }
            Reaps::Doom => {
                let far = thick + f32::from_bits(0x4133_32ff);
                s.place = std::array::from_fn(|k| s.stood[k] + before[k] * far);
                s.place[1] -= f32::from_bits(0x41a9_9972);
            }
        }
        s.place[3] = 1.0;
        let damage = api.damage_status(s.attacker, target);
        match s.kind {
            Reaps::Death => {
                s.works = damage.words_on[0] & 1 != 0;
                s.stand = s.stands(h);
                self.death_camera(s, h);
            }
            Reaps::Doom => {
                s.works = damage.words_on[1] >> 14 & 1 != 0;
                let told = [f32::from_bits(0x4133_32ff), thick, s.place[0], s.place[1], s.place[2]];
                for (n, v) in told.into_iter().enumerate() {
                    api.set_camera_float(n as u32, v);
                }
            }
        }
        s.on = vec![true; s.schedules().len()];
        s.parts = vec![Part::default(); s.on.len()];
    }

    /// 100013c0 and the start's end: what Death's camera scripts are told: the Reaper, the target's middle, a place behind and
    /// before the Reaper and to its sides, how far it leans.
    fn death_camera(&self, s: &Reaper, h: &mut Host) {
        const BESIDE: f32 = f32::from_bits(0x4126_6625);
        let row = [s.stand[8], s.stand[9], s.stand[10], s.stand[11]];
        let level = facing([row[0], 0.0, row[2], row[3]], s.place);
        let at = |x: f32, z: f32| {
            let p = apply4(&level, [x, 0.0, z, 1.0]);
            [p[0], p[2]]
        };
        let (a, b) = (vu0_normalize(row), &level[8..11]);
        let dot = a[2] * b[2] + a[0] * b[0] + a[1] * b[1];
        let lean = (f64::from(dot) / f64::from(1.0 - dot * dot).sqrt()).atan() as f32;
        let lean = (std::f32::consts::FRAC_PI_2 - lean) * 180.0 / std::f32::consts::PI;
        let Some(api) = h.api.as_deref_mut() else { return };
        let beside = [at(0.0, -BESIDE), at(0.0, BESIDE), at(BESIDE, 0.0), at(-BESIDE, 0.0)];
        let told = s.place[..3].iter().chain(&s.middle[..3]).chain(beside.as_flattened()).chain([&lean]);
        for (n, &v) in told.enumerate() {
            api.set_camera_float(n as u32, v);
        }
    }

    /// 10003340, 0188's 10002c90: the schedules' frame; all of them over, the effect is.
    pub(super) fn reaper_draw(&mut self, s: &mut Reaper, h: &mut Host) {
        self.world = h.view;
        if s.on.iter().all(|on| !on) {
            return;
        }
        for (n, &(from, frames, act)) in s.schedules().iter().enumerate() {
            if !s.on[n] || s.frame < from {
                continue;
            }
            let mut part = std::mem::take(&mut s.parts[n]);
            if s.frame == from && h.ticking {
                self.reaper_begin(s, &mut part, act, h);
            }
            let goes_on = self.reaper_step(s, &mut part, act, h);
            if frames.map_or(!goes_on, |f| s.frame == from + f - 1) {
                self.reaper_finish(s, &mut part, act, h);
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
            if s.kind == Reaps::Death && s.frame == 5 {
                self.reaper_sound(h, 0, s.place);
            }
        }
    }

    /// 10003260, 0188's 10002bb0: the Reaper let go (and whatever part a stopped effect still had).
    pub(super) fn reaper_stop(&mut self, s: &mut Reaper, h: &mut Host) {
        for part in &mut s.parts {
            self.event_part_free(h, part);
        }
        if let Some(api) = h.api.as_deref_mut().filter(|_| s.body != 0) {
            api.free_effect_body(std::mem::take(&mut s.body));
        }
    }

    pub(super) fn reaper_sound(&self, h: &mut Host, n: u32, at: [f32; 4]) {
        let sound = relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_play(EffectSound::of(&self.space, sound), at, 0x100);
        }
    }

    pub(super) fn reaper_part(&mut self, h: &mut Host, record: u32, at: [f32; 4], size: f32) -> Part {
        let mut part = self.event_part(h, record);
        part.place = place_block([at[0], at[1], at[2]], [0; 3], size);
        part
    }

    /// The point `local` of an element of the Reaper's.
    fn reaper_point(&self, s: &Reaper, h: &Host, element: u32, local: [f32; 4]) -> [f32; 4] {
        h.api.as_deref().and_then(|a| element_point(a, s.body, element, local)).unwrap_or_else(|| {
            log::error!("GAP: effect {}: the Reaper has no matrices yet", self.magic);
            s.place
        })
    }

    /// A schedule's first call.
    fn reaper_begin(&mut self, s: &mut Reaper, part: &mut Part, act: Act, h: &mut Host) {
        let death = s.kind == Reaps::Death;
        match act {
            Act::Light => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_set(4);
                    s.fog = api.fog_limit();
                }
                (s.light, s.lit) = (1.0, 1.0);
            }
            Act::Circle => {
                let (record, size) = if death { (0, 0x3d69_78d5) } else { (2, 0x3d2f_1aa0) };
                let at = [s.place[0], s.place[1] + 1.0, s.place[2], 1.0];
                *part = self.reaper_part(h, record, at, f32::from_bits(size));
                if !death {
                    let table = relocate::oef2_get(&self.space, self.layout.oef2, 5, 0);
                    let bytes = vibration_bytes(&self.space, table, 0);
                    if let Some(api) = h.api.as_deref_mut() {
                        api.vibration(7, 0, bytes);
                    }
                }
            }
            Act::Reaper => {
                s.gone = false;
                if let Some(api) = h.api.as_deref_mut() {
                    if s.body == 0 {
                        s.body = api.effect_body(MODEL);
                        api.stand_free(s.body);
                    }
                    if !death {
                        s.middle = api.chr_point(s.target_body, MIDDLE);
                    }
                }
                (s.motion, s.length) = (0, 0);
            }
            Act::Dissolve => {
                (s.shown, s.scroll) = (1.0, 0);
                if let Some(api) = h.api.as_deref_mut().filter(|_| death) {
                    api.set_draw_situation(s.body, 1);
                }
            }
            Act::Hits => {
                if let Some(api) = h.api.as_deref_mut().filter(|_| death || !s.works) {
                    api.set_damage_all(s.attacker, i32::from(s.target), 0);
                }
            }
            Act::Cut => self.death_cut(s, part, h),
            Act::Hand => *part = self.reaper_part(h, 2, s.place, 0.04),
            Act::HandBursts => {
                let at = self.reaper_point(s, h, 0x2a, [0.0, 0.0, 2000.0, 1.0]);
                *part = self.reaper_part(h, 3, at, f32::from_bits(0x3d65_6041));
                s.flash = 0x80;
            }
            Act::Sign => {
                *part = self.reaper_part(h, 0, s.place, f32::from_bits(0x3d91_eb85));
                let at = [s.place[0], s.place[1] + 7.59375, s.place[2], s.place[3]];
                self.reaper_sound(h, 0, at);
            }
            Act::Mark => {
                let at = h.api.as_deref().map_or(s.middle, |a| a.chr_point(s.target_body, MIDDLE));
                *part = self.reaper_part(h, 1, at, 0.05);
            }
        }
    }

    /// 100023d0: the target staggers under the cut, which lies between two of the Reaper's elements, turned as the one.
    fn death_cut(&mut self, s: &mut Reaper, part: &mut Part, h: &mut Host) {
        *part = self.reaper_part(h, 1, [0.0; 4], 0.04);
        if let Some(api) = h.api.as_deref_mut() {
            api.damage_motion(s.target, 5, 1);
        }
        let blade = self.reaper_point(s, h, 0x2e, [0.0, 0.0, 0.0, 1.0]);
        let api = h.api.as_deref();
        let turn = api.and_then(|a| Some(mul(&a.chr_root(s.body)?, &a.element_base(s.body, 0x25)?)));
        let turn = sized(turn.unwrap_or(IDENTITY), 1000.0);
        let out = apply4(&turn, [1.5, 0.0, 0.0, 0.0]);
        let m = sized(turn, f32::from_bits(0x3d44_9ba6));
        s.cut = m;
        s.cut[..4].copy_from_slice(&m[8..12]);
        s.cut[8..12].copy_from_slice(&m[..4]);
        for k in 0..3 {
            s.cut[12 + k] = out[k] + blade[k];
        }
        self.reaper_sound(h, if s.works { 1 } else { 3 }, s.place);
    }

    /// A schedule's call of every frame: whether it goes on.
    fn reaper_step(&mut self, s: &mut Reaper, part: &mut Part, act: Act, h: &mut Host) -> bool {
        match act {
            Act::Light => s.step_light(h),
            Act::Reaper => {
                if s.kind == Reaps::Doom {
                    s.stand = s.stands(h);
                }
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_org(s.body, Some(s.stand));
                }
                s.step_motions(h);
                !s.gone
            }
            Act::Dissolve => self.reaper_dissolve(s, h),
            Act::Hits => false,
            Act::Cut => {
                let frame = s.cut;
                !self.event_part_step(h, part, frame)
            }
            Act::Hand => {
                let at = self.reaper_point(s, h, 0x2a, [0.0, 0.0, 2000.0, 1.0]);
                part.place[..4].copy_from_slice(&at);
                self.reaper_placed(part, h)
            }
            Act::HandBursts => {
                if s.flash == 0x80 {
                    self.reaper_sound(h, 2, s.place);
                }
                s.flash = (s.flash - 0xc).clamp(0, 0x80);
                if let Some(api) = h.api.as_deref_mut() {
                    api.screen_filter(FLASH, s.flash as i16);
                }
                self.reaper_placed(part, h)
            }
            Act::Mark if !s.works => false,
            Act::Circle | Act::Mark => self.reaper_placed(part, h),
            Act::Sign => {
                // 100020e0: over the Reaper's place, its face to the target.
                let at = [s.place[0], s.place[1] + 7.59375, s.place[2], 1.0];
                let mut to = less(s.stood, s.place);
                to[1] = 0.0;
                let frame = sized(facing(to, at), f32::from_bits(0x3d5a_e148));
                !self.event_part_step(h, part, frame)
            }
        }
    }

    pub(super) fn reaper_placed(&mut self, part: &mut Part, h: &mut Host) -> bool {
        let frame = place_frame(&part.place);
        !self.event_part_step(h, part, frame)
    }

    /// 10002160 with 10001b00, 0188's 10001db0 with 10001220: the Reaper less and less there, the file's texture over it.
    /// (The copy of the body's PS2 models Doom takes, 803360, is read by nothing in the remaster.)
    fn reaper_dissolve(&mut self, s: &mut Reaper, h: &mut Host) -> bool {
        let death = s.kind == Reaps::Death;
        if !death && s.works && s.frame <= 0x98 {
            return true;
        }
        if h.ticking {
            s.shown -= if death && !s.works { 0.04 } else { f32::from_bits(0x3d08_8889) };
        }
        s.shown = s.shown.clamp(0.0, 1.0);
        let Some(api) = h.api.as_deref_mut() else { return false };
        api.chr_transparency(s.body, s.shown, 0);
        let body = api.body_key(s.body);
        if death {
            self.draw_situation(h, 1);
        }
        let at = s.scroll;
        if !death {
            s.scroll = at.wrapping_add(OVER_SPEED);
        }
        if let Some(body) = body {
            self.reaper_over(body, OVER_TEXTURE, at, s.shown, if death { 1.0 } else { s.shown });
        }
        if s.shown == 0.0 {
            s.gone = true;
            return false;
        }
        true
    }

    /// 10001b00: a texture of the file over the Reaper, `at` its run, as much there as the Reaper is.
    pub(super) fn reaper_over(&mut self, body: usize, texture: u32, at: i32, shown: f32, float1: f32) {
        let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, texture);
        let texture = super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4));
        let there = (shown * 128.0) as i32 as f32 / 128.0;
        self.render.push(RenderCall::Specular(Box::new(SpecularDraw {
            last: false,
            body,
            mode: 0,
            texture,
            parameters: SpecularParameters {
                uv_offset: [crate::et::own::scroll(at, texture.width), 0.0],
                float1,
                matrix: sized(IDENTITY, MODEL_UNIT),
                vector1: Some([OVER[0], OVER[1], OVER[2], there]),
                vector2: [texture.width as f32, texture.height as f32, 1.0, 0.0],
                lit: None,
            },
        })));
    }

    /// A schedule's last call.
    fn reaper_finish(&mut self, s: &mut Reaper, part: &mut Part, act: Act, h: &mut Host) {
        match act {
            Act::Light => {
                // 100020d0: (the fog's colours and distances are put back too; nothing here changes them.)
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_clear(4);
                    api.scale_light_colour([1.0 / s.lit; 3]);
                    api.set_fog_limit(s.fog);
                }
                s.lit = 1.0;
            }
            Act::Dissolve => {
                if let Some(api) = h.api.as_deref_mut().filter(|_| s.kind == Reaps::Death) {
                    api.set_draw_situation(s.body, 0);
                }
            }
            Act::Reaper | Act::Hits => {}
            _ => self.event_part_free(h, part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load_and_their_schedules_are_these() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let lists: [(u32, u32, &[Schedule], u32, &[u32]); 4] = [
            (98, 0x1000_6028, &DEATH_FAILS, 0x1000_682c, &FAILS),
            (98, 0x1000_6768, &DEATH_KILLS, 0x1000_6710, &KILLS),
            (188, 0x100c_b000, &DOOM, 0x100c_afb0, &DOOMS),
            (188, 0x100c_b000, &DOOM, 0x100c_afb0, &DOOMS),
        ];
        for (magic, at, list, motions, played) in lists {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for (n, &(from, frames, _)) in list.iter().enumerate() {
                let row = at + 0x18 * n as u32;
                assert_eq!(e.space.u32(row) as i32, from, "{magic} {n}");
                assert_eq!(e.space.u32(row + 4) as i32, frames.unwrap_or(-1), "{magic} {n}");
            }
            for (n, &motion) in played.iter().chain(&[0]).enumerate() {
                assert_eq!(e.space.u32(motions + 0x10 * n as u32), motion, "{magic} motion {n}");
            }
            for n in 0..if magic == 98 { 4 } else { 3 } {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic} part {n}");
            }
        }
    }

    #[test]
    fn a_matrix_faces_where_it_is_told() {
        let m = facing([3.0, 0.0, 4.0, 0.0], [1.0, 2.0, 3.0, 1.0]);
        let ahead = apply4(&m, [0.0, 0.0, 5.0, 1.0]);
        for (got, want) in ahead.into_iter().zip([4.0, 2.0, 7.0, 1.0]) {
            assert!((got - want).abs() < 1e-5, "{ahead:?}");
        }
    }
}
