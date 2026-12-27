//! Foes' commands whose file has a driver of its own (as [`super::swallow`]'s): a ready sequence, a run step that counts
//! the bodies' motions out, a draw step with the particle parts.
//!
//! 0705 Obliteration (decompile work/decomp/magic0705): the attacker's five motions; twelve shards about its head, a light
//! gathered between its hands, then sixteen bursts among the targets in a flash; the colours down to a third meanwhile.
//!
//! 0185 Earthquake (work/decomp/magic0185): the attacker's three motions, dust where its hand goes, then the ground breaks
//! before it: the targets are thrown up and stand still in the air, the picture shakes.
//!
//! 0098 Death and 0188 Doom: see [`super::reaper`]. 0515 and 0611 Delta Attack: see [`super::delta_attack`]. 0700 to
//! 0703, the Extract abilities: see [`super::extract`]. 0707 Separation, 0704 Immolation, 0198 Self Destruct, 0530 and 0531 Blaster: see
//! [`super::foe_commands`].

use super::bit_parts::place_frame;
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::sdk::EffectSound;
use super::swallow::{Dust, turn_y};
use super::{Part, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul};

/// Which command a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnKind {
    Obliteration,
    Earthquake,
    Reaper(super::reaper::Reaps),
    Fury(super::death_fury::Furies),
    MegaDeath,
    RolledUp,
    Delta(super::delta_attack::DeltaForm),
    Extract(super::extract::Extracts),
    Separation,
    Immolation,
    SelfDestruct,
    Blaster(super::foe_commands::Blasts),
}

impl OwnKind {
    /// The file's particle group (0xb1c's first argument), when it is not its sound and part file's own.
    pub(super) fn group(self) -> Option<u32> {
        match self {
            OwnKind::Obliteration => Some(0x1000_5020),
            OwnKind::Earthquake => Some(0x1000_5620),
            OwnKind::Reaper(_) | OwnKind::Fury(_) | OwnKind::MegaDeath | OwnKind::Blaster(_) => None,
            OwnKind::Delta(form) => Some(form.file().group),
            OwnKind::Extract(_) | OwnKind::Separation | OwnKind::SelfDestruct => Some(0x1000_4020),
            OwnKind::Immolation | OwnKind::RolledUp => Some(0x1000_5020),
        }
    }

    pub(super) fn state(self) -> OwnCommand {
        match self {
            OwnKind::Obliteration => OwnCommand::Obliteration(Box::default()),
            OwnKind::Earthquake => OwnCommand::Earthquake(Box::default()),
            OwnKind::Reaper(k) => OwnCommand::Reaper(Box::new(super::reaper::Reaper::new(k))),
            OwnKind::MegaDeath => OwnCommand::MegaDeath(Box::default()),
            OwnKind::RolledUp => OwnCommand::RolledUp(Box::default()),
            OwnKind::Fury(k) => OwnCommand::Fury(Box::new(super::death_fury::Fury::new(k))),
            OwnKind::Delta(form) => OwnCommand::Delta(Box::new(super::delta_attack::DeltaAttack::new(form))),
            OwnKind::Extract(k) => OwnCommand::Extract(Box::new(super::extract::Extract::new(k))),
            OwnKind::Separation => OwnCommand::Separation(Box::default()),
            OwnKind::Immolation => OwnCommand::Immolation(Box::default()),
            OwnKind::SelfDestruct => OwnCommand::SelfDestruct(Box::default()),
            OwnKind::Blaster(k) => OwnCommand::Blaster(Box::new(super::foe_commands::Blaster::new(k))),
        }
    }
}

/// The drivers' states.
#[derive(Debug, Clone, PartialEq)]
pub enum OwnCommand {
    Obliteration(Box<Obliteration>),
    Earthquake(Box<Earthquake>),
    Reaper(Box<super::reaper::Reaper>),
    Fury(Box<super::death_fury::Fury>),
    MegaDeath(Box<super::mega_death::MegaDeath>),
    RolledUp(Box<super::rolled_up::RolledUp>),
    Delta(Box<super::delta_attack::DeltaAttack>),
    Extract(Box<super::extract::Extract>),
    Separation(Box<super::foe_commands::Separation>),
    Immolation(Box<super::foe_commands::Immolation>),
    SelfDestruct(Box<super::foe_commands::SelfDestruct>),
    Blaster(Box<super::foe_commands::Blaster>),
}

/// The ready sequence each run step begins with: the effect system free, the effect said ready, its motion level up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Ready {
    not_busy: bool,
    sent: bool,
    pub(super) moving: bool,
    /// What the effect is said ready with.
    with: i32,
}

impl Ready {
    pub(super) fn with(n: i32) -> Ready {
        Ready { with: n, ..Ready::default() }
    }

    pub(super) fn step(&mut self, h: &mut Host, id: u32) -> bool {
        let Some(api) = h.api.as_deref_mut() else { return false };
        if !self.not_busy {
            if api.busy() {
                return false;
            }
            self.not_busy = true;
        }
        if !std::mem::replace(&mut self.sent, true) {
            api.effect_ready(id, self.with);
        }
        self.moving = self.moving || 1 <= api.motion_level(id);
        self.moving
    }
}

/// A file's part and whether it plays.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct OwnPart {
    pub(super) part: Part,
    pub(super) on: bool,
}

/// An angle in turns of 0x10000.
pub(super) fn turns(radians: f32) -> i32 {
    (radians * 32768.0 / std::f32::consts::PI) as i32
}

/// An element's own matrix (0x3b0).
pub(super) fn element_matrix(h: &Host, body: u32, n: u32) -> Mat {
    h.api
        .as_deref()
        .and_then(|a| Some(mul(&a.chr_root(body)?, &a.element_base(body, n)?)))
        .unwrap_or(IDENTITY)
}

/// The middle of two elements.
fn between(h: &Host, body: u32, a: u32, b: u32) -> [f32; 3] {
    let (a, b) = (element_matrix(h, body, a), element_matrix(h, body, b));
    std::array::from_fn(|k| (a[12 + k] + b[12 + k]) * 0.5)
}

const HANDS: [u32; 2] = [0x11, 0x14];
/// 0705's parts by their record.
const BURST: u32 = 0;
const RELEASED: u32 = 1;
const GATHERED: u32 = 2;
const SHARD: u32 = 3;
const SHARDS: usize = 12;
const BURSTS: usize = 16;
/// The shards' places in the head's element (1008a3e0, four floats each).
const SHARD_PLACES: u32 = 0x1008_a3e0;
const HEAD: u32 = 6;
/// How much of its size a part has, how much of the colours goes.
const HANDS_SCALE: f32 = 0.3;
const SHARD_SCALE: f32 = 0.4;
const DARKER: f32 = f32::from_bits(0x3f28_f5c3);
/// The gathered light's frame the released one starts at.
const RELEASE: u32 = 0x3c;

/// 0705's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Obliteration {
    id: u32,
    ready: Ready,
    slot: u8,
    body: u32,
    /// The attacker's battle facing.
    facing: i32,
    /// The middle of the targets' places, on their ground.
    middle: [f32; 3],
    /// The motion that plays, its length and its frame.
    motion: u32,
    length: i32,
    at: i32,
    /// The frames drawn; those since the light was released (none before).
    frame: i32,
    released: Option<i32>,
    gathered: OwnPart,
    release: OwnPart,
    shards: Vec<([f32; 3], OwnPart)>,
    bursts: Vec<OwnPart>,
}

/// 0185's sounds and dust and the frames of its script.
const HAND: u32 = 0x11;
const DUST_FROM: i32 = 0x28;
const DUST_MOST: usize = 0x80;
const CRACKS_AT: i32 = 0x65;
const BREAKS_AT: i32 = 0x6f;
const QUAKE_ENDS: i32 = 0xde;
/// Its three parts' sizes.
const CRACK_SCALES: [f32; 3] = [0.12, 0.2, 0.2];

/// A target in the air: its slot, its body and its matrix as it stood.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Thrown {
    slot: u8,
    body: u32,
    stand: Mat,
}

/// 0185's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Earthquake {
    id: u32,
    ready: Ready,
    slot: u8,
    body: u32,
    facing: i32,
    targets: Vec<Thrown>,
    frame: i32,
    parts: Vec<(Mat, OwnPart)>,
    dust: Vec<Option<Dust>>,
}

impl Effect {
    /// The start entry, with the effect's id.
    pub(super) fn own_start(&mut self, o: &mut OwnCommand, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("GAP: effect {}: a battle effect's driver runs without the battle", self.magic);
            return;
        };
        let mask = if matches!(o, OwnCommand::Reaper(_) | OwnCommand::Fury(_) | OwnCommand::MegaDeath(_)) {
            0x2000
        } else {
            0x100
        };
        api.sounds_cue(&EffectSound::sequences(&self.space, self.layout.oef2, 0, 1000), mask);
        match o {
            OwnCommand::Reaper(s) => self.reaper_start(s, h, id),
            OwnCommand::Fury(s) => self.fury_start(s, h, id),
            OwnCommand::MegaDeath(s) => self.mega_death_start(s, h, id),
            OwnCommand::RolledUp(s) => self.rolled_start(s, h, id),
            OwnCommand::Delta(d) => self.delta_start(d, h, id),
            OwnCommand::Extract(e) => self.extract_start(e, h, id),
            OwnCommand::Separation(s) => self.separation_start(s, h, id),
            OwnCommand::Immolation(s) => self.immolation_start(s, h, id),
            OwnCommand::SelfDestruct(s) => self.self_destruct_start(s, h, id),
            OwnCommand::Blaster(s) => self.blaster_start(s, h, id),
            OwnCommand::Obliteration(o) => {
                let slot = id as u8;
                let targets = api.target_list(slot);
                let mut middle = [0.0f32; 3];
                for &t in &targets {
                    let p = api.home_place_now(t);
                    let ground = api.chr_ground(api.chr_handle(t));
                    middle = [middle[0] + p[0], middle[1] + ground, middle[2] + p[2]];
                }
                **o = Obliteration {
                    id,
                    slot,
                    body: api.chr_handle(slot),
                    facing: i32::from(turns(api.battle_facing(slot)) as i16),
                    middle: middle.map(|v| v / targets.len() as f32),
                    ..Obliteration::default()
                };
                api.display_set(4);
            }
            OwnCommand::Earthquake(q) => {
                let slot = id as u8;
                let body = api.chr_handle(slot);
                let targets = api
                    .target_list(slot)
                    .into_iter()
                    .map(|slot| {
                        let body = api.chr_handle(slot);
                        Thrown { slot, body, stand: api.chr_root(body).unwrap_or(IDENTITY) }
                    })
                    .collect();
                let mut turn = api.chr_root(body).unwrap_or(IDENTITY);
                let at = [turn[12], turn[13], turn[14]];
                turn[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
                turn[..12].iter_mut().for_each(|v| *v *= 100.0);
                let facing = turns(api.chr_heading(body));
                // The cracks: over the attacker, and two before it, a side each.
                let places = [
                    [at[0], at[1] - 25.0, at[2]],
                    ahead(&turn, at, [50.0, 0.0, -50.0]),
                    ahead(&turn, at, [-50.0, 0.0, -50.0]),
                ];
                let parts = (0..3).zip(places).zip(CRACK_SCALES);
                let parts = parts
                    .map(|((record, p), k)| {
                        let mut m = turn;
                        m[..12].iter_mut().for_each(|v| *v *= k);
                        m[12..15].copy_from_slice(&p);
                        let mut part = self.event_part(h, record);
                        part.place[8..12].fill(k);
                        (m, OwnPart { part, on: true })
                    })
                    .collect();
                **q = Earthquake {
                    id,
                    slot,
                    body,
                    facing,
                    targets,
                    parts,
                    dust: vec![None; DUST_MOST],
                    ..Earthquake::default()
                };
            }
        }
    }

    /// The run entry.
    pub(super) fn own_run(&mut self, o: &mut OwnCommand, h: &mut Host) {
        if !h.ticking {
            return;
        }
        match o {
            OwnCommand::Obliteration(o) => {
                if o.ready.step(h, o.id) {
                    self.obliteration_run(o, h);
                }
            }
            OwnCommand::Earthquake(q) => {
                if q.ready.step(h, q.id) {
                    q.run(h);
                }
            }
            OwnCommand::Reaper(s) => _ = s.ready_step(h),
            OwnCommand::Fury(s) => _ = s.ready_step(h),
            OwnCommand::MegaDeath(s) => _ = s.ready_step(h),
            OwnCommand::RolledUp(s) => self.rolled_run(s, h),
            OwnCommand::Delta(d) => self.delta_run(d, h),
            OwnCommand::Extract(e) => self.extract_run(e, h),
            OwnCommand::Separation(s) => self.separation_run(s, h),
            OwnCommand::Immolation(s) => self.immolation_run(s, h),
            OwnCommand::SelfDestruct(s) => self.self_destruct_run(s, h),
            OwnCommand::Blaster(s) => self.blaster_run(s, h),
        }
    }

    /// The draw entry.
    pub(super) fn own_draw(&mut self, o: &mut OwnCommand, h: &mut Host) {
        match o {
            OwnCommand::Obliteration(o) if o.ready.moving => self.obliteration_draw(o, h),
            OwnCommand::Earthquake(q) if q.ready.moving => self.earthquake_draw(q, h),
            OwnCommand::Reaper(s) if s.ready.moving => self.reaper_draw(s, h),
            OwnCommand::Fury(s) if s.ready.moving => self.fury_draw(s, h),
            OwnCommand::MegaDeath(s) if s.ready.moving => self.mega_death_draw(s, h),
            OwnCommand::RolledUp(s) if s.ready.moving => self.rolled_draw(s, h),
            OwnCommand::Delta(d) => self.delta_draw(d, h),
            OwnCommand::Extract(e) => self.extract_draw(e, h),
            OwnCommand::Separation(s) => self.separation_draw(s, h),
            OwnCommand::Immolation(s) => self.immolation_draw(s, h),
            OwnCommand::SelfDestruct(s) => self.self_destruct_draw(s, h),
            OwnCommand::Blaster(s) => self.blaster_draw(s, h),
            _ => {}
        }
    }

    /// The stop entry: the parts freed.
    pub(super) fn own_stop(&mut self, o: &mut OwnCommand, h: &mut Host) {
        match o {
            OwnCommand::Earthquake(q) => {
                for (_, p) in &mut q.parts {
                    self.event_part_free(h, &mut p.part);
                }
            }
            OwnCommand::Reaper(s) => self.reaper_stop(s, h),
            OwnCommand::Fury(s) => self.fury_stop(s, h),
            OwnCommand::MegaDeath(s) => self.mega_death_stop(s, h),
            OwnCommand::RolledUp(s) => self.rolled_stop(s, h),
            OwnCommand::Delta(d) => self.delta_stop(d),
            OwnCommand::Extract(e) => self.event_part_free(h, e.part()),
            OwnCommand::Separation(s) => self.separation_stop(s, h),
            OwnCommand::Immolation(s) => self.immolation_stop(s, h),
            OwnCommand::SelfDestruct(s) => self.self_destruct_stop(s, h),
            OwnCommand::Blaster(s) => self.blaster_stop(s, h),
            OwnCommand::Obliteration(_) => {}
        }
    }

    pub(super) fn own_sound(&self, h: &mut Host, n: u32) {
        let sound = relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_on(EffectSound::of(&self.space, sound), 0x40, 0x100);
        }
    }

    pub(super) fn own_part(
        &mut self,
        h: &mut Host,
        record: u32,
        at: [f32; 3],
        turn: [i32; 3],
        size: f32,
    ) -> OwnPart {
        let mut part = self.event_part(h, record);
        part.place = place_block(at, turn, size);
        OwnPart { part, on: true }
    }

    pub(super) fn own_step(&mut self, h: &mut Host, p: &mut OwnPart, frame: Mat) {
        if p.on {
            p.on = !self.event_part_step(h, &mut p.part, frame);
        }
    }

    /// 100017e0.
    fn obliteration_run(&mut self, o: &mut Obliteration, h: &mut Host) {
        if o.frame == 0 {
            self.own_sound(h, 0);
            o.motion_on(h, 0xc0);
        }
        // (The light lies across the attacker.)
        let across = -0x4000 - o.facing;
        match o.motion {
            0xc0 if o.at == o.length => o.motion_on(h, 0xc1),
            0xc1 if o.at == 0x58 => {
                o.gathered = self.own_part(h, GATHERED, [0.0; 3], [0, across, 0], HANDS_SCALE);
                o.motion_on(h, 0xc2);
            }
            0xc2 if o.at == o.length => o.motion_on(h, 0xc3),
            0xc3 if o.at == 0x2c => o.motion_on(h, 0xc4),
            0xc4 if o.at == o.length => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.end_motion(o.slot, 0);
                }
            }
            _ => {}
        }
        let since = o.frame - 0xf;
        if (0..0x58).contains(&since) && since % 7 == 0 && o.shards.len() < SHARDS {
            let at = SHARD_PLACES + 0x10 * o.shards.len() as u32;
            let place = std::array::from_fn(|k| self.space.f32(at + 4 * k as u32));
            o.shards.push((place, self.own_part(h, SHARD, place, [0, across, 0], SHARD_SCALE)));
        }
        let turned = turn_y(-o.facing);
        let before_hands = |h: &Host, body: u32, far: f32| {
            let [x, y, z] = between(h, body, HANDS[0], HANDS[1]);
            let out = apply4(&turned, [far, 0.0, 0.0, 1.0]);
            [x + out[0], y + 5.0, z + out[2]]
        };
        if o.gathered.on {
            let at = before_hands(h, o.body, 20.0);
            o.gathered.part.place[..3].copy_from_slice(&at);
            if o.gathered.part.time as u32 == RELEASE * 0x1000 {
                o.release = self.own_part(h, RELEASED, [0.0; 3], [-0xe38, across, 0], HANDS_SCALE);
                o.released = Some(0);
            }
        }
        if o.release.on {
            let at = before_hands(h, o.body, 15.0);
            o.release.part.place[..3].copy_from_slice(&at);
        }
        if let Some(released) = o.released.as_mut().filter(|_| o.bursts.len() < BURSTS) {
            let n = *released - 0x50;
            *released += 1;
            if n == 0 {
                self.own_sound(h, 1);
            }
            if (0..0x20).contains(&n) && n & 1 == 0 {
                let x = (h.draw() - 0.5) * 50.0;
                let z = (h.draw() - 0.5) * 100.0;
                let out = apply4(&turned, [x, 0.0, z, 1.0]);
                let at = [out[0] + o.middle[0], out[1] + o.middle[1] - 1.0, out[2] + o.middle[2]];
                let turn = (h.draw() * 65536.0) as i32;
                let size = h.draw() * 0.1 + 0.25;
                let burst = self.own_part(h, BURST, at, [0, turn, 0], size);
                o.bursts.push(burst);
            }
            if n == 0x1e
                && let Some(api) = h.api.as_deref_mut()
            {
                api.set_damage_all(o.id as u8, -5, 0);
            }
        }
        o.at += 1;
    }

    /// 100020c0.
    fn obliteration_draw(&mut self, o: &mut Obliteration, h: &mut Host) {
        self.world = h.view;
        // 100010d0: a second down, a second up again from 0x10e on.
        let down = match o.frame {
            1..0x3d => o.frame as f32 / 60.0,
            0x3d..=0x10e => 1.0,
            0x10f..=0x149 => 1.0 - (o.frame - 0x10e) as f32 / 60.0,
            _ => 0.0,
        };
        if let Some(api) = h.api.as_deref_mut() {
            api.set_colour_mul([1.0 - down * DARKER; 4]);
        }
        let released = o.released.unwrap_or(-1);
        // 100011b0: the flash as the bursts begin, more than white.
        let flash = released - 0x50;
        if (1..0x1f).contains(&flash)
            && let Some(m) = h.et.as_deref_mut()
        {
            let a = if flash < 2 { 0x80 } else { (0x1f - flash) * 0x80 / 0x1e };
            let more = f32::from_bits(0x3fff_0000);
            m.screen_fade([more, more, more, a as f32 * 0.007_812_5], super::programs::blend_state(0x44));
        }
        for p in [&mut o.gathered, &mut o.release].into_iter().chain(&mut o.bursts) {
            let frame = place_frame(&p.part.place);
            self.own_step(h, p, frame);
        }
        let over = o.bursts.iter().all(|p| !p.on);
        let head = element_matrix(h, o.body, HEAD);
        for (at, p) in &mut o.shards {
            let placed = apply4(&head, [at[0], at[1], at[2], 1.0]);
            p.part.place[..3].copy_from_slice(&placed[..3]);
            let frame = place_frame(&p.part.place);
            self.own_step(h, p, frame);
        }
        if !o.bursts.is_empty() && over {
            if let Some(api) = h.api.as_deref_mut() {
                api.end_motion(o.slot, 0);
                api.display_clear(4);
            }
            let parts = [&mut o.gathered, &mut o.release].into_iter().chain(&mut o.bursts);
            for p in parts.chain(o.shards.iter_mut().map(|s| &mut s.1)) {
                self.event_part_free(h, &mut p.part);
            }
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_done(o.id);
            }
        }
        // 10001240: the radial blur from the release on.
        if (1..0x78).contains(&released) {
            let k = if released < 0x65 { 1.0 } else { 1.0 - (released - 100) as f32 / 20.0 };
            let a = (k * 96.0) as i32;
            if 0 < a
                && let Some(m) = h.et.as_deref_mut()
            {
                m.blur_effect(0);
                m.blur_params(
                    [1.0, 1.0, 1.0, a as f32 * 0.007_812_5],
                    [f32::from_bits(0x3f81_0000), f32::from_bits(0x3f81_3b14)],
                    [0.5, 0.5, 0.0, 0.0],
                );
            }
        }
        if h.ticking {
            o.frame += 1;
        }
    }

    /// 10001b20.
    fn earthquake_draw(&mut self, q: &mut Earthquake, h: &mut Host) {
        self.world = h.view;
        if q.frame == 0 && h.ticking {
            self.own_sound(h, 0);
            self.own_sound(h, 1);
        }
        if (DUST_FROM..DUST_FROM + 0x43).contains(&q.frame) {
            self.dust_draw(&mut q.dust, [0x80, 0x80, 0x60, 0x70], h);
        }
        let broken = q.frame - BREAKS_AT;
        for (n, (frame, p)) in q.parts.iter_mut().enumerate() {
            if q.frame >= if n == 0 { CRACKS_AT } else { BREAKS_AT } {
                let frame = *frame;
                self.own_step(h, p, frame);
            }
        }
        if h.ticking {
            if 0 <= broken {
                q.shaken(h, broken);
            }
            if q.frame == QUAKE_ENDS
                && let Some(api) = h.api.as_deref_mut()
            {
                api.end_motion(q.slot, 0);
                api.effect_done(q.id);
            }
            q.frame += 1;
        }
    }
}

/// A place by a turn's axes from another.
fn ahead(turn: &Mat, at: [f32; 3], by: [f32; 3]) -> [f32; 3] {
    let out = apply4(turn, [by[0], by[1], by[2], 1.0]);
    std::array::from_fn(|k| at[k] + out[k])
}

impl Obliteration {
    /// 10001090: the attacker's next motion.
    fn motion_on(&mut self, h: &mut Host, motion: u32) {
        (self.at, self.motion) = (0, motion);
        if let Some(api) = h.api.as_deref_mut() {
            self.length = api.effect_motion(self.slot, motion);
        }
    }
}

/// The engine's sine of an angle in turns of 0x10000.
fn sine(angle: i32) -> f32 {
    crate::traced_tables::sine()[(angle >> 4 & 0xfff) as usize]
}

impl Earthquake {
    /// 10001a00: the attacker's motions, and the dust its hand raises (10001810).
    fn run(&mut self, h: &mut Host) {
        let motion = match self.frame {
            0x24 => Some(0xc9),
            0x8f => Some(0xca),
            0xa1 => Some(0xcb),
            _ => None,
        };
        if let (Some(motion), Some(api)) = (motion, h.api.as_deref_mut()) {
            api.effect_motion(self.slot, motion);
        }
        if (DUST_FROM..DUST_FROM + 0x23).contains(&self.frame) {
            let m = element_matrix(h, self.body, HAND);
            self.raise_dust(h, [m[12], m[13], m[14]]);
        }
    }

    /// Four puffs 40 behind the hand, 30 to 50 out to either side by turns.
    fn raise_dust(&mut self, h: &mut Host, at: [f32; 3]) {
        let ahead = apply4(&turn_y(-self.facing), [1.0, 0.0, 0.0, 1.0]);
        let behind = [ahead[0] * -40.0, ahead[2] * -40.0];
        for n in (0..4).rev() {
            let Some(slot) = self.dust.iter_mut().find(|d| d.is_none()) else { return };
            let side = (h.draw() * 8192.0) as i32;
            let side = if n & 1 != 0 { -side } else { side };
            let out = apply4(&turn_y(-(self.facing + side)), [1.0, 0.0, 0.0, 1.0]);
            let far = h.draw() * 20.0 + 30.0;
            let place =
                [at[0] + behind[0] + out[0] * far, at[1] - 5.0, at[2] + behind[1] + out[2] * far, 1.0];
            let size = ((f64::from(h.draw() * 3.0) + 1.0) * 0.3) as f32;
            *slot = Some(Dust::new(place, size));
        }
    }

    /// The targets thrown up and the picture shaken, by the frames since the ground broke: up over 20 frames (held still in
    /// the last ten), then down with their hits; the shake over 50.
    fn shaken(&mut self, h: &mut Host, n: i32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        for t in &self.targets {
            match n {
                0 => _ = api.effect_motion(t.slot, 0x40),
                10..0x14 => api.set_body_motion_speed(t.body, 0),
                _ => {}
            }
        }
        if 0x14 <= n {
            for t in &self.targets {
                if n == 0x14 {
                    api.set_body_motion_speed(t.body, 0x100);
                }
            }
            for t in &self.targets {
                if api.motion_check(t.slot) != 0 {
                    api.end_motion(t.slot, 0);
                }
            }
        }
        if n < 0x32 {
            let k = 1.0 - n as f32 / 50.0;
            api.screen_offset(0, (sine(n * 0x2000) * k * k * 16.0).to_bits());
        } else if n == 0x32 {
            api.screen_offset(0, 0);
        }
        for t in &self.targets {
            if n < 0x14 {
                let mut m = t.stand;
                m[13] -= (sine(n * 0x2000) + 1.0) * (1.0 - n as f32 / 40.0) * 10.0;
                api.set_org(t.body, Some(m));
            } else if n == 0x14 {
                api.set_org(t.body, None);
                api.set_damage_all(self.id as u8, -5, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, parts) in [(705, 4), (185, 3)] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..parts {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic} {n}");
            }
        }
    }
}
