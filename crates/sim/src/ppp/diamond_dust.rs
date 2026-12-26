//! Diamond Dust (0165), Shiva's: ice grows out of the ground under her target, she gathers the cold in her hand and
//! throws a storm at it that slows it down until it stands frozen; she snaps her fingers and the ice bursts into a hundred
//! shards. The short form (0606) begins with the ice there and has the snap and the shards. Two timelines run together
//! as in the summonings ([`super::shiva_summon`]). Decompiles: work/decomp/magic0165 and magic0606.
//!
//! While she gathers the cold the file also draws a PS2 copy of her body in a light of its own (100025b0: 0x8dc with the
//! flag 0x40, the remaster's PS2 lighting). Nothing in the file ever makes that copy: it has no parts, and nothing is seen
//! of it in the remaster.

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host};
use super::hellfire::{add_blur, add_fade, fade, show_summoner, targets_middle};
use super::overdrives::{MotionSeq, OverdriveState, Trail, turned, wrap};
use super::sdk::{EffectApi, Targets, TaskEnd};
use super::shiva_summon::{Held, lifted};
use super::sins_pull::{About, Zoom};
use super::timeline::{Script, SpritePool};
use super::{RenderCall, ScrollModelDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z, vu0_inverse};
use std::f32::consts::{FRAC_PI_4, PI};

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct DiamondFile {
    /// Its sounds and pad shakes, and the streams cued at its start.
    pub sounds: u32,
    pub streams: &'static [u32],
    particles: u32,
    scene: u32,
    camera: u32,
    /// The camera's points the whole form works out, in memory of their own.
    pub points: Option<(u32, u32)>,
    /// The last way's ends: where the camera goes, what it looks at.
    last: [u32; 2],
    /// How far behind the target the last way ends in the battlefield [`NARROW`]; whether it ends a fifth nearer there.
    narrow: (f32, bool),
    /// The frames the scene takes to go dim.
    dims: i32,
    /// The shards' records in its memory: what the renderer knows each one by.
    shards: u32,
}

const WHOLE: DiamondFile = DiamondFile {
    sounds: 0x1000_f420,
    streams: &[3, 4],
    particles: 0x1005_5880,
    scene: 0x1000_d158,
    camera: 0x1000_d280,
    points: Some((0x1013_6b30, 0x54)),
    last: [0x1000_dd64, 0x1000_d260],
    narrow: (130.0, true),
    dims: 0x1e,
    shards: 0x1036_5ef0,
};
const SHORT: DiamondFile = DiamondFile {
    sounds: 0x1000_c090,
    streams: &[1],
    particles: 0x1003_0dc0,
    scene: 0x1000_b1d0,
    camera: 0x1000_b250,
    points: None,
    last: [0x1000_ba6c, 0x1000_b23c],
    narrow: (121.0, false),
    dims: 0x14,
    shards: 0x1034_8430,
};

pub(super) fn diamond_file(magic: u32) -> Option<&'static DiamondFile> {
    match magic {
        165 => Some(&WHOLE),
        606 => Some(&SHORT),
        _ => None,
    }
}

/// The whole form's points for the camera: above the ice (two), beside it, on the ground.
const ABOVE: u32 = 0x1013_6b30;
const ON_GROUND: u32 = 0x1013_6b68;
const BESIDE: u32 = 0x1013_6b78;

/// The battlefields where the ice grows another way; the ones whose target is struck at a point of its own (in the first
/// the one of this model, if it is there); the one whose ground is not asked for; the narrow one.
const OTHER_ICE: [u32; 6] = [0x1e7_0000, 0x235_0000, 0x236_0000, 0x238_0000, 0x24a_0000, 0x18b_0046];
const BY_POINT: [u32; 2] = [0x24a_0000, 0x238_0000];
const BY_POINT_MODEL: u32 = 0x1084;
const POINT: u32 = 0x10;
const OWN_GROUND: u32 = 0x18b_0046;
const NARROW: u32 = 0x159_0000;

/// Her hand.
const HAND: u32 = 0x8a;

/// The part records, each one's part kept under the same number.
const ICE: usize = 0;
const COLD: usize = 1;
const IN_HAND: usize = 2;
const STORM: usize = 3;
const FROST: usize = 4;
const STORM_TOO: usize = 5;
const SNAP: usize = 6;
const OTHER: usize = 7;

/// The hand's trail: its sprites, how far apart, how wide, the frames it stays, how many go in a frame then; the frames it
/// sheds sprites; its render entries after the pool's.
const TRAIL: i32 = 0xa0;
const TRAIL_WIDTH: f32 = 0.03;
const TRAIL_STAYS: i32 = 500;
const TRAIL_GOES: i32 = 2;
const SHEDS: i32 = 0x220;
const POOL: usize = 0x200;

/// The shards: there are so many, they lie this far before the target's place; the texture of each layer.
const SHARDS: usize = 100;
const FROM: f32 = 70.0;
const LAYERS: [u32; 2] = [7, 6];
/// The frames from the burst to the hits.
const HITS: i32 = 0xc;

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiamondStep {
    /// The scene goes dim (100029b0; 0606's 100077b0).
    Dim,
    /// Her hand's trail (10002cc0); the ice under the target (10002db0), cold about her (10002e40), in her hand (10002f10).
    Trail,
    Grows,
    Gathers,
    InHand,
    /// Her body in a light of its own (10002ff0) and no more (10003050): nothing is seen of it.
    Lit,
    Unlit,
    /// The storm (10003080), the frost on the target (10003310), its colour going cold (100033a0; 0606's 10007810 at once).
    Storm,
    Frost,
    Chill,
    ChillAtOnce,
    /// The targets slower each frame (100035a0), still (0606's 10007a10), as they were (10003670).
    Slows,
    Still,
    Moves,
    /// The ice not shown (100036f0), shown (10003720); everything but the frozen gone (10003750).
    IceAway,
    IceBack,
    StormOver,
    /// She snaps her fingers (100038d0), the ice bursts (100044e0), the shards are gone (10004640).
    Snaps,
    Bursts,
    ShardsGone,
    /// The targets' colour and the light back (10003410).
    Warm,
    /// The camera's points worked out: on the ground (10004750), above (100047d0), beside (10004890), the last way
    /// (10004930).
    ViewGround,
    ViewAbove,
    ViewBeside,
    ViewLast,
    /// The storm large at the target (10004ac0), at her again (10004b50).
    StormAtTarget,
    StormAtHer,
}

impl DiamondStep {
    /// 0165's.
    pub(super) fn of(addr: u32) -> Option<DiamondStep> {
        use DiamondStep::*;
        Some(match addr {
            0x1000_29b0 => Dim,
            0x1000_2cc0 => Trail,
            0x1000_2db0 => Grows,
            0x1000_2e40 => Gathers,
            0x1000_2f10 => InHand,
            0x1000_2ff0 => Lit,
            0x1000_3050 => Unlit,
            0x1000_3080 => Storm,
            0x1000_3310 => Frost,
            0x1000_33a0 => Chill,
            0x1000_3410 => Warm,
            0x1000_35a0 => Slows,
            0x1000_3670 => Moves,
            0x1000_36f0 => IceAway,
            0x1000_3720 => IceBack,
            0x1000_3750 => StormOver,
            0x1000_38d0 => Snaps,
            0x1000_44e0 => Bursts,
            0x1000_4640 => ShardsGone,
            0x1000_4750 => ViewGround,
            0x1000_47d0 => ViewAbove,
            0x1000_4890 => ViewBeside,
            0x1000_4930 => ViewLast,
            0x1000_4ac0 => StormAtTarget,
            0x1000_4b50 => StormAtHer,
            _ => return None,
        })
    }

    /// 0606's.
    pub(super) fn of_short(addr: u32) -> Option<DiamondStep> {
        use DiamondStep::*;
        Some(match addr {
            0x1000_77b0 => Dim,
            0x1000_7810 => ChillAtOnce,
            0x1000_7a10 => Still,
            0x1000_7a90 => Moves,
            0x1000_7880 => Warm,
            0x1000_7b10 => Snaps,
            0x1000_8720 => Bursts,
            0x1000_8880 => ShardsGone,
            0x1000_8990 => ViewLast,
            _ => return None,
        })
    }
}

/// A shard of the ice on its way: from its place in the ice (from the target's), after a while, slower and slower; it
/// shrinks to half and fades. What shows in it runs over it and turns with a turn of its own.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shard {
    at: [f32; 3],
    turn: [f32; 3],
    velocity: [f32; 3],
    slows: [f32; 3],
    spin: [f32; 3],
    spin_slows: [f32; 3],
    mirror: [f32; 3],
    mirror_spin: [f32; 3],
    size: [f32; 3],
    scroll: [f32; 2],
    scroll_by: [f32; 2],
    /// Its frames: before it goes, before it fades, fading (all, left), in all (all, left).
    waits: i32,
    whole: i32,
    fades: [i32; 2],
    life: [i32; 2],
    /// How strong its two layers are, which of the three models it is, how much of one layer's red.
    strength: [i32; 2],
    kind: u32,
    red: i32,
}

/// What a shard is drawn with in a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    scale: f32,
    alpha: i32,
    strength: [i32; 2],
}

impl Shard {
    /// A frame of its way (the first half of 10003990's loop).
    fn fly(&mut self) -> Shown {
        if self.waits > 0 {
            self.waits -= 1;
            return Shown { scale: 1.0, alpha: 0x80, strength: self.strength };
        }
        for c in 0..3 {
            self.spin[c] += self.spin_slows[c];
            self.turn[c] = wrap(self.spin[c] + self.turn[c]);
            self.velocity[c] += self.slows[c];
            self.at[c] += self.velocity[c];
        }
        let (mut alpha, mut strength) = (0x80, self.strength);
        if self.whole < 1 {
            if self.fades[1] > 0 {
                self.fades[1] -= 1;
            }
            let [all, left] = self.fades;
            alpha = (left << 7) / all;
            strength = strength.map(|v| v * left / all);
        } else {
            self.whole -= 1;
        }
        if self.life[1] > 0 {
            self.life[1] -= 1;
        }
        Shown { scale: self.shrunk(), alpha, strength }
    }

    /// How large it still is, of its size.
    fn shrunk(&self) -> f32 {
        let k = self.life[1] as f32 / self.life[0] as f32;
        (1.0 - k) * 0.5 + k
    }

    /// What shows in it, a frame on (the loop's second half).
    fn shimmer(&mut self) {
        for c in 0..3 {
            self.mirror[c] = wrap(self.mirror_spin[c] + self.mirror[c]);
        }
        for (v, by) in self.scroll.iter_mut().zip(self.scroll_by) {
            *v += by;
            if *v > 2.0 {
                *v -= 1.0;
            } else if *v < 1.0 {
                *v += 1.0;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiamondDust {
    file: &'static DiamondFile,
    camera_script: Script,
    pub rig: CameraRig,
    held: Held,
    yaw: f32,
    /// Where she stands turned to the target: what the camera's points are given from.
    seen_from: Mat,
    /// The target's place, on its ground; which record the ice under it is.
    target: [f32; 4],
    ice: usize,
    parts: [usize; 8],
    /// The targets' own motion speeds.
    speeds: Vec<u16>,
    trail: Option<Trail>,
    trail_stays: i32,
    sheds: i32,
    shards: Vec<Shard>,
    burst: bool,
    hits: i32,
    ended: bool,
}

/// Turned about Z, X, then Y.
fn turned_zxy(m: &Mat, a: [f32; 3]) -> Mat {
    rot_y(&rot_x(&rot_z(m, a[2]), a[0]), a[1])
}

/// 10006880's way with a target's motions: this fast (below 0: as fast as it is).
fn set_speed(api: &mut dyn EffectApi, f: &Targets, target: usize, speed: i32) {
    let slot = f.slots[target];
    if !f.actor && slot < 0x20 {
        api.effect_speed(slot, speed);
    } else {
        api.set_body_motion_speed(f.handle(target as i32), if speed < 0 { 0x100 } else { speed as u16 });
    }
}

impl Effect {
    /// 10004c90 with 100017a0 and 10001a40; 0606's 10008a90 with 10006a20 and 10006c40.
    pub(super) fn diamond_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = diamond_file(self.magic) else { return };
        let f = t.frame.targets.clone();
        let aeon = f.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let label = api.battle_label();
        let p = api.chr_position(aeon);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(aeon));
        let mut held = Held::new(aeon);
        (held.at, held.turn) = (ground, [0.0, yaw, 0.0]);
        held.build(api, held.turn);
        api.set_org(aeon, Some(held.matrix));
        api.set_chr_effect_level(aeon, 0);
        show_summoner(api, f.attacker, 0);
        let speeds = f.slots.iter().map(|&s| api.motion_speed(s)).collect();
        let mut rig = CameraRig::start(api, f.actor);
        let mut seen_from = rot_y(&IDENTITY, yaw);
        seen_from[12..16].copy_from_slice(&ground);
        rig.set_local(seen_from);
        api.display_set(4);
        let Some((target, which)) = diamond_target(t, h, label) else { return };
        let mut target = target;
        if let Some(api) = h.api.as_deref() {
            target[1] = if label == OWN_GROUND { ground[1] } else { api.chr_ground(f.handle(which)) };
        }
        let shards = self.diamond_shards(file, h, yaw);
        od.motions = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: file.scene, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(POOL));
        od.diamond = Some(Box::new(DiamondDust {
            file,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig,
            held,
            yaw,
            seen_from,
            target,
            ice: if OTHER_ICE.contains(&label) { OTHER } else { ICE },
            parts: [usize::MAX; 8],
            speeds,
            trail: None,
            trail_stays: 0,
            sheds: 0,
            shards,
            burst: false,
            hits: 0,
            ended: false,
        }));
        t.frame.tasks.add(1, Job::DiamondScene);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::DiamondParts);
    }

    /// 10001bd0: the shards where the first corners of the ice's triangles are (a flat model's), the nearest first to go.
    fn diamond_shards(&mut self, file: &DiamondFile, h: &mut Host, yaw: f32) -> Vec<Shard> {
        let model = relocate::oef2_get(&self.space, file.particles, 4, 0);
        let vertices = model.wrapping_add(self.space.u32(model + 8));
        let mut places = Vec::new();
        let mut left = i32::from(self.space.u16(model + 0x10) as i16);
        let mut packet = model.wrapping_add(self.space.u32(model + 4));
        while left > 0 {
            let count = self.space.u16(packet + 2) as i16;
            if self.space.u8(packet + 1) != 1 || count <= 0 {
                log::error!("GAP: effect {}: its ice has a packet that is no plain triangles", self.magic);
                break;
            }
            for k in 0..count as u32 {
                let v = vertices + 6 * u32::from(self.space.u16(packet + 0x10 + k * 0x1c + 0xc));
                places.push([0, 4].map(|o| f32::from(self.space.u16(v + o) as i16)));
            }
            left -= i32::from(count);
            packet += 0x10 + count as u32 * 0x1c;
        }
        if places.len() != SHARDS {
            log::error!("GAP: effect {}: {} shards in its ice, not {SHARDS}", self.magic, places.len());
            places.truncate(SHARDS);
        }
        let near = places.iter().fold(50_000.0f32, |v, p| v.min(p[1]));
        let far = places.iter().fold(-50_000.0f32, |v, p| v.max(p[1])) - near;
        let from = apply4(&rot_y(&IDENTITY, yaw), [0.0, 0.0, FROM, 0.0]);
        let back = wrap(yaw + PI);
        let mut small = IDENTITY;
        (small[0], small[5], small[10]) = (0.01, 0.01, 0.01);
        let laid = rot_y(&small, back);
        places
            .into_iter()
            .map(|[x, z]| {
                let waits = h.crt.rand() % 3 - ((z - near) / far * -10.0) as i32;
                let at = apply4(&laid, [x, 0.0, z, 1.0]);
                let away = turned(f64::from(at[2] - from[2]).atan2(f64::from(at[0] - from[0])) as f32);
                let out = -(self.reel_random(h, 1.25) + 1.25);
                let way = apply4(&rot_y(&IDENTITY, away), [0.0, 0.0, out, 1.0]);
                let turn = [0.0, self.reel_random(h, f32::from_bits(0x3ea0_d97c)) + back, 0.0];
                let mirror = std::array::from_fn(|_| self.reel_random(h, PI));
                let spin = f32::from_bits(0x3d00_adfd);
                let mirror_spin = [self.reel_random(h, spin), self.reel_random(h, spin), 0.0];
                let scroll = std::array::from_fn(|_| self.reel_unit(h, 1.0) + 1.0);
                let scroll_by = std::array::from_fn(|_| self.reel_random(h, 0.01));
                let strength = [h.crt.rand() % 0x11 + 0x40, h.crt.rand() % 0x11 + 0x20];
                let kind = (h.crt.rand() % 3) as u32;
                let (spread, unit) = [(0.5, 0.02), (0.5, 0.01), (0.1, 0.01)][kind as usize];
                let size = std::array::from_fn(|_| (self.reel_random(h, spread) + 1.0) * unit * 1.5);
                let fast = self.reel_random(h, 0.25) * 1.5 + 0.75;
                let mut turns: [f32; 2] = std::array::from_fn(|_| self.reel_unit(h, 0.1) * 1.5 + 0.01);
                for v in &mut turns {
                    if h.crt.rand() % 2 == 0 {
                        *v *= -1.0;
                    }
                }
                let along = way[0] * fast;
                let up = -(self.reel_unit(h, 4.5) + 0.5);
                let across = way[2] * fast;
                let red = h.crt.rand() % 0x11;
                let whole = h.crt.rand() % 0x15 + 0x2d;
                let fades = h.crt.rand() % 0xb + 0x14;
                Shard {
                    at: [at[0], at[1], at[2]],
                    turn,
                    velocity: [along, up, across],
                    slows: [along * -0.006 * 1.5, up * -0.012 * 1.5, across * -0.006 * 1.5],
                    spin: [turns[0], turns[1], 0.0],
                    spin_slows: [turns[0] * -0.005 * 1.5, turns[1] * -0.005 * 1.5, 0.0],
                    mirror,
                    mirror_spin,
                    size,
                    scroll,
                    scroll_by,
                    waits,
                    whole,
                    fades: [fades; 2],
                    life: [whole + fades; 2],
                    strength,
                    kind,
                    red,
                }
            })
            .collect()
    }

    /// 100016b0 (kind 1): both timelines; while the scene's goes on her body at its held place, her motions and the camera;
    /// after it she and the targets as they were (10001ad0).
    pub(super) fn diamond_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.diamond.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if ended {
            end = TaskEnd::Free;
            if let Some(s) = od.diamond.as_mut() {
                s.ended = true;
            }
            let f = &t.frame.targets;
            if let Some(api) = h.api.as_deref_mut() {
                api.set_chr_effect_level(f.attacker_handle, 1);
                for i in 0..f.slots.len() {
                    api.shade_rgb(f.handle(i as i32), [1.0; 3], 1);
                    set_speed(api, f, i, -1);
                }
            }
        } else {
            self.step_motions(t, &mut od, h);
            if let Some(s) = od.diamond.as_mut() {
                self.rig_step(&mut s.rig, h);
            }
        }
        t.overdrive = Some(od);
        end
    }

    /// 10001760 (kind 2): the parts; with none left and the scene over, the effect is done.
    pub(super) fn diamond_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none
            && let Some(od) = t.overdrive.as_ref()
            && od.diamond.as_ref().is_none_or(|s| s.ended)
        {
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_done(t.id);
            }
            if let Some(pool) = od.sprites.as_ref() {
                self.release_sprite_pool(pool);
            }
        }
        TaskEnd::Keep
    }

    /// Part record `record` (10009a70), turned as she is.
    #[allow(clippy::too_many_arguments)]
    fn diamond_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        s: &mut DiamondDust,
        record: usize,
        scale: f32,
        at: [f32; 4],
        before: f32,
    ) {
        let mut p = self.start_sdk_part(h, record as u32, scale, 0, None);
        p.offset = at;
        p.turn[1] = s.yaw;
        p.origin[2] = before;
        t.frame.parts.push(p);
        s.parts[record] = t.frame.parts.len() - 1;
        t.frame.list_part(s.parts[record]);
    }

    /// Her hand's place.
    fn diamond_hand(&self, t: &Toolkit, h: &Host) -> Option<[f32; 4]> {
        let at = h.api.as_deref().and_then(|a| a.element_place(t.frame.targets.attacker_handle, HAND));
        if at.is_none() {
            log::error!("GAP: effect {}: her hand is not placed yet", self.magic);
        }
        at.map(|p| [p[0], p[1], p[2], 1.0])
    }

    /// One of the functions its timelines call.
    pub(super) fn diamond_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: DiamondStep,
    ) {
        let Some(mut s) = od.diamond.take() else { return };
        let (at_her, at_target) = (s.held.at, s.target);
        match step {
            DiamondStep::Dim => {
                self.add_light(t, 1.0, 0.5, s.file.dims, 0);
                Effect::shiva_focus(h, [0x1_0000, 0x2_0000]);
            }
            DiamondStep::Trail => {
                if let Some(at) = self.diamond_hand(t, h) {
                    s.trail = Some(Trail {
                        places: vec![at; 0x20],
                        known: 0x20,
                        colour_from: [0x40; 4],
                        colour_to: [0; 4],
                        width_from: 1.0,
                        width_to: 0.0,
                        spacing: 0.15,
                        ..Trail::new(self.group_shape(2), at, TRAIL)
                    });
                    (s.trail_stays, s.sheds) = (TRAIL_STAYS, SHEDS);
                    t.frame.tasks.add(0, Job::DiamondTrail);
                }
            }
            DiamondStep::Grows => {
                let ice = s.ice;
                self.diamond_part(t, h, &mut s, ice, 0.18, lifted(at_target, 1.0), 90.0);
            }
            DiamondStep::Gathers => {
                self.diamond_part(t, h, &mut s, COLD, 0.13, lifted(at_her, 0.5), -5.0);
            }
            DiamondStep::InHand => {
                self.diamond_part(t, h, &mut s, IN_HAND, 0.11, [0.0, 0.0, 0.0, 1.0], 0.0);
                t.frame.parts[s.parts[IN_HAND]].each_frame =
                    Some(Callback::ElementFollow { handle: t.frame.targets.attacker_handle, element: HAND });
                Self::diamond_ice(t, &s, &[s.ice], false);
                add_blur(&mut t.frame, od, [0x50, 0x14, 0, 0x3c]);
            }
            DiamondStep::Lit | DiamondStep::Unlit => {
                log::trace!("effect {}: {step:?}: a copy of her body without parts", self.magic);
            }
            DiamondStep::Storm => {
                self.free_sdk_part(&mut t.frame, h, s.parts[IN_HAND]);
                self.diamond_part(t, h, &mut s, STORM, 0.13, lifted(at_her, 15.0), -5.0);
                self.diamond_part(t, h, &mut s, STORM_TOO, 0.08, lifted(at_her, 15.0), -5.0);
                Self::diamond_ice(t, &s, &[s.ice], true);
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 0, 0x18, 0));
                add_zoom(t, od, [0.0, 0.05, 0.0], 0x32);
            }
            DiamondStep::Frost => {
                self.diamond_part(t, h, &mut s, FROST, 0.12, lifted(at_target, 1.0), 95.0);
            }
            DiamondStep::Chill => shade(t, h, [0.7, 0.7, 1.4], 0x3c),
            DiamondStep::ChillAtOnce => shade(t, h, [0.7, 0.7, 1.4], 1),
            DiamondStep::Slows => {
                let left = &mut od.script.registers[1];
                if 0 < *left as i32 {
                    *left -= 1;
                }
                let left = *left as i32;
                if let Some(api) = h.api.as_deref_mut() {
                    for (i, &own) in s.speeds.iter().enumerate() {
                        set_speed(api, &t.frame.targets, i, i32::from(own) * left / 0x3c);
                    }
                }
            }
            DiamondStep::Still | DiamondStep::Moves => {
                if let Some(api) = h.api.as_deref_mut() {
                    for i in 0..t.frame.targets.slots.len() {
                        set_speed(api, &t.frame.targets, i, if step == DiamondStep::Still { 0 } else { -1 });
                    }
                }
            }
            DiamondStep::IceAway => Self::diamond_ice(t, &s, &[s.ice, FROST], false),
            DiamondStep::IceBack => Self::diamond_ice(t, &s, &[s.ice, FROST], true),
            DiamondStep::StormOver => {
                for k in [s.ice, STORM, FROST] {
                    self.free_sdk_part(&mut t.frame, h, s.parts[k]);
                }
                add_zoom(t, od, [0.04, 0.02, 0.0], 0x14);
            }
            DiamondStep::Snaps => {
                if let Some(at) = self.diamond_hand(t, h) {
                    self.diamond_part(t, h, &mut s, SNAP, 0.015, lifted(at, 0.5), 0.0);
                    let turn = &mut t.frame.parts[s.parts[SNAP]].turn;
                    (turn[0], turn[1]) = (FRAC_PI_4, wrap(s.yaw + FRAC_PI_4));
                }
            }
            DiamondStep::Bursts => {
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 0, 0x18, 0));
                add_blur(&mut t.frame, od, [0x50, 0x14, 0, 0x5a]);
                s.hits = HITS;
                s.burst = true;
                t.frame.tasks.add(0, Job::DiamondShards);
            }
            DiamondStep::ShardsGone => {
                s.burst = false;
                for n in 0..s.shards.len() as u32 {
                    let object = shard_object(s.file, n);
                    for layer in 0..3 {
                        self.render.push(RenderCall::Destroy { object, ref_index: n + 1000 * layer });
                    }
                }
            }
            DiamondStep::Warm => {
                shade(t, h, [1.0; 3], 0x3c);
                self.add_light(t, 0.5, 1.0, 0x1e, 0x32);
            }
            DiamondStep::ViewGround
            | DiamondStep::ViewAbove
            | DiamondStep::ViewBeside
            | DiamondStep::ViewLast => self.diamond_view(&s, h, step),
            DiamondStep::StormAtTarget => {
                Self::diamond_storm(t, &s, 0.26, lifted(at_target, 15.0), 140.0);
            }
            DiamondStep::StormAtHer => {
                Self::diamond_storm(t, &s, 0.13, lifted(at_her, 15.0), -5.0);
                add_zoom(t, od, [0.03; 3], 0x75);
            }
        }
        od.diamond = Some(s);
    }

    /// These parts go on and are seen, or are held.
    fn diamond_ice(t: &mut Toolkit, s: &DiamondDust, parts: &[usize], shown: bool) {
        for &k in parts {
            if let Some(p) = t.frame.parts.get_mut(s.parts[k]) {
                p.flags = p.flags & !1 | u16::from(!shown);
            }
        }
    }

    /// The storm's part this large at this place.
    fn diamond_storm(t: &mut Toolkit, s: &DiamondDust, scale: f32, at: [f32; 4], before: f32) {
        if let Some(p) = t.frame.parts.get_mut(s.parts[STORM]) {
            p.part.place[8..12].fill(scale);
            p.offset = at;
            p.origin[2] = before;
        }
    }

    /// 10004750, 100047d0, 10004890, 10004930: a camera way's points from where the target is, seen from her.
    fn diamond_view(&mut self, s: &DiamondDust, h: &Host, step: DiamondStep) {
        let [x, y, z, _] = apply4(&vu0_inverse(&s.seen_from), s.target);
        let mut put = |at: u32, p: [f32; 3]| {
            for (c, v) in p.into_iter().enumerate() {
                self.space.set_f32(at + 4 * c as u32, v);
            }
        };
        match step {
            DiamondStep::ViewGround => put(ON_GROUND, [x, -4.0, z]),
            DiamondStep::ViewAbove => {
                put(ABOVE, [x - 0.3558, y - 20.0, z + 47.7334]);
                put(ABOVE + 0xc, [x - 0.3558, y - 20.0, z + 3.7334]);
            }
            DiamondStep::ViewBeside => put(BESIDE, [x + 0.6442, y - 20.0, z + 9.7999]),
            _ => {
                let narrow = h.api.as_deref().is_some_and(|a| a.battle_label() == NARROW);
                let mut to = [x + 15.0, y - 14.0, z + if narrow { s.file.narrow.0 } else { 151.0 }];
                let look = [x, y - 28.0, z];
                if narrow && s.file.narrow.1 {
                    to = std::array::from_fn(|c| (look[c] - to[c]) / 5.0 + to[c]);
                }
                put(s.file.last[0], to);
                put(s.file.last[1], look);
            }
        }
    }

    /// 10002a00 (kind 0): the trail of her hand, and a sprite a frame from there.
    pub(super) fn diamond_trail(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let hand = self.diamond_hand(t, h);
        let shape = self.group_shape(1);
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(s) = od.diamond.as_mut() else { return TaskEnd::Free };
        let Some(trail) = s.trail.as_mut() else { return TaskEnd::Free };
        if s.trail_stays > 0 {
            s.trail_stays -= 1;
        }
        if s.trail_stays < 1 {
            if trail.count < TRAIL_GOES {
                let shape = trail.shape;
                s.trail = None;
                for n in 0..TRAIL as u32 {
                    self.render.push(RenderCall::SpriteRelease { index: POOL as u32 + n, shape });
                }
                if let Some(pool) = od.sprites.as_ref() {
                    self.release_sprite_pool(pool);
                }
                return TaskEnd::Free;
            }
            trail.count -= TRAIL_GOES;
        }
        let Some(at) = hand else { return TaskEnd::Keep };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        self.draw_trail_back(trail, TRAIL_WIDTH, POOL as u32, flags, at, h);
        if s.sheds > 0 {
            s.sheds -= 1;
            let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
            if let Some(i) = pool.take() {
                let mut p = pool.sprites[i];
                p.shape = shape;
                (p.animating, p.frame, p.frame_time) = (true, -1, 0x200);
                p.position = at;
                for v in &mut p.position[..3] {
                    *v += self.reel_random(h, 1.0);
                }
                p.velocity = std::array::from_fn(|_| self.reel_random(h, 0.1));
                p.angle = self.reel_random(h, PI);
                p.acceleration = p.velocity.map(|v| v * 0.01);
                p.damping = 1.0;
                p.scale = (self.reel_random(h, 0.2) + 1.0) * 0.01;
                p.life = 0x13;
                p.fade_frames = 0;
                pool.sprites[i] = p;
            }
            if let Some(od) = t.overdrive.as_mut() {
                od.sprites = Some(pool);
            }
        }
        TaskEnd::Keep
    }

    /// 10003990 (kind 0): the hits after a while; each shard's way, its three layers, and what they shed.
    pub(super) fn diamond_shards_fly(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(mut s) = od.diamond.take() else { return TaskEnd::Free };
        if !s.burst {
            od.diamond = Some(s);
            return TaskEnd::Free;
        }
        if s.hits > 0 {
            s.hits -= 1;
            if s.hits == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                api.set_damage_all(attacker, -5, 0);
            }
        }
        let layers = LAYERS.map(|n| {
            let words = relocate::oef2_get(&self.space, s.file.particles, 2, n);
            super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4))
        });
        let models: [u32; 6] = std::array::from_fn(|n| {
            if n == 0 { 0 } else { relocate::oef2_get(&self.space, s.file.particles, 4, n as u32) }
        });
        let from = s.target;
        for (n, shard) in s.shards.iter_mut().enumerate() {
            let shown = shard.fly();
            let mut size = IDENTITY;
            for c in 0..3 {
                size[c * 5] = shard.size[c] * shown.scale;
            }
            let mut world = turned_zxy(&size, shard.turn);
            for c in 0..3 {
                world[12 + c] = shard.at[c] + from[c];
            }
            shard.shimmer();
            if shown.alpha <= 0 {
                continue;
            }
            let (model, scrolled) = [(1, 1), (2, 3), (4, 5)][shard.kind as usize];
            self.render.push(RenderCall::ScrollModel(Box::new(ScrollModelDraw {
                object: shard_object(s.file, n as u32),
                ref_index: n as u32,
                model: models[model],
                scrolled: models[scrolled],
                matrix: mul(&h.view, &world),
                turn: turned_zxy(&IDENTITY, shard.mirror),
                textures: layers,
                scroll: shard.scroll,
                alpha: shown.alpha as f32,
                strength: shown.strength.map(|v| v as f32),
                red: (shard.red + 0x40) as f32,
            })));
        }
        if let Some(mut pool) = od.sprites.take() {
            self.diamond_glitter(&mut pool, h, &s);
            if let Some(od) = t.overdrive.as_mut() {
                od.sprites = Some(pool);
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.diamond = Some(s);
        }
        TaskEnd::Keep
    }

    /// Two sparks and two puffs of cold a frame, each from a shard picked by chance if it flies and is not nearly gone.
    fn diamond_glitter(&mut self, pool: &mut SpritePool, h: &mut Host, s: &DiamondDust) {
        let shapes = [self.group_shape(1), self.group_shape(0)];
        for k in 0..4 {
            let puff = k >= 2;
            let pick = (h.crt.rand() % SHARDS as i32) as usize;
            let Some(shard) = s.shards.get(pick) else { continue };
            if shard.waits >= 1 || shard.life[1] <= if puff { 0x32 } else { 10 } {
                continue;
            }
            let Some(i) = pool.take() else { continue };
            let mut p = pool.sprites[i];
            p.shape = shapes[usize::from(puff)];
            (p.animating, p.frame, p.frame_time) = (true, -1, 0x200);
            p.position = std::array::from_fn(|c| {
                if c == 3 { 1.0 } else { self.reel_random(h, 5.0) + (shard.at[c] + s.target[c]) }
            });
            if puff {
                let x = self.reel_random(h, 0.01);
                let y = -self.reel_unit(h, 0.01);
                p.velocity = [x, y, self.reel_random(h, 0.01)];
            } else {
                p.velocity = std::array::from_fn(|_| self.reel_random(h, 0.5));
            }
            p.angle = self.reel_random(h, PI);
            p.acceleration = if puff { [0.0; 3] } else { p.velocity.map(|v| v * -0.01) };
            p.damping = 1.0;
            let size = self.reel_random(h, 0.5) + 1.0;
            if puff {
                p.scale = size * 0.6;
                p.life = 0x20;
                p.flags |= 1;
                p.lift = -100.0;
                p.colour_to[3] = 0x40;
            } else {
                p.scale = size * 0.05 * shard.shrunk();
                p.life = 0x13;
            }
            p.fade_frames = 0;
            pool.sprites[i] = p;
        }
    }
}

/// What the renderer knows shard `n` by: its record's place in the file's memory.
fn shard_object(file: &DiamondFile, n: u32) -> u32 {
    file.shards + n * 200
}

/// Every target's colour on its way to `rgb`.
fn shade(t: &Toolkit, h: &mut Host, rgb: [f32; 3], frames: i32) {
    let f = &t.frame.targets;
    if let Some(api) = h.api.as_deref_mut() {
        for i in 0..f.slots.len() {
            api.shade_rgb(f.handle(i as i32), rgb, frames);
        }
    }
}

fn add_zoom(t: &mut Toolkit, od: &mut OverdriveState, curve: [f32; 3], frames: i32) {
    od.zooms.push(Zoom {
        colour: [0x80, 0x80, 0x80, 0x30],
        curve,
        frames,
        left: frames,
        fades: 8,
        delay: 0,
        size: [0; 2],
        about: Some(About::Camera),
    });
    t.frame.tasks.add(0, Job::NextZoom(od.zooms.len() - 1));
}

/// 10006750: the place it all goes to, and whose it is: a target's own point in some battlefields, else the middle of all.
fn diamond_target(t: &Toolkit, h: &Host, label: u32) -> Option<([f32; 4], i32)> {
    let f = &t.frame.targets;
    let api = h.api.as_deref()?;
    let Some(k) = BY_POINT.iter().position(|&l| l == label) else {
        return Some((targets_middle(t, h)?, 0));
    };
    let which = f.slots.iter().position(|&s| k == 0 && api.chr_id(s) == BY_POINT_MODEL).unwrap_or(0) as i32;
    let p = api.chr_point(f.handle(which), POINT);
    Some(([p[0], p[1], p[2], 1.0], which))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
        let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&bytes).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        Some(e)
    }

    #[test]
    fn the_files_have_their_parts_models_and_functions() {
        for (magic, of, parts) in [
            (165, DiamondStep::of as fn(u32) -> _, (0..8).collect::<Vec<u32>>()),
            (606, DiamondStep::of_short, vec![6]),
        ] {
            let Some(e) = load(magic) else { return };
            let file = diamond_file(magic).unwrap();
            let list = e.space.u32(e.group + 0x10);
            assert!(parts.iter().all(|k| e.space.u32(list + 4 * k) != 0), "{magic}");
            for (script, words) in [(file.scene, 0x5c), (file.camera, 0xf0)] {
                for at in (script..script + words).step_by(4) {
                    let f = e.space.u32(at + 4);
                    if matches!(e.space.u32(at), 7 | 9) && (0x1000_1001..0x1000_a000).contains(&f) {
                        assert!(of(f).is_some(), "{magic}: {f:#x}");
                    }
                }
            }
            // The ice: a hundred plain triangles; the shards' models: one packet each, and no corner past the ones the
            // vertex job works out (as many as there are triangles).
            for n in 0..6 {
                let model = relocate::oef2_get(&e.space, file.particles, 4, n);
                let triangles = e.space.u16(model + 0x10);
                let packet = model + e.space.u32(model + 4);
                assert_eq!(e.space.u16(packet + 2), triangles, "{magic}: {n}");
                assert_eq!(e.space.u8(packet + 1), if n == 0 { 1 } else { 3 }, "{magic}: {n}");
                if n == 0 {
                    assert_eq!(usize::from(triangles), SHARDS);
                    continue;
                }
                for corner in 0..u32::from(triangles) * 3 {
                    let v = e.space.u16(packet + 0x1c + corner / 3 * 0x28 + 2 * (corner % 3));
                    assert!(v < triangles, "{magic}: {n}: {v}");
                }
            }
            for n in LAYERS {
                assert_ne!(relocate::oef2_get(&e.space, file.particles, 2, n), 0, "{magic}: {n}");
            }
        }
    }

    #[test]
    fn a_shard_waits_flies_and_fades() {
        let mut s = Shard {
            velocity: [1.0, -2.0, 0.0],
            waits: 2,
            whole: 3,
            fades: [4, 4],
            life: [7, 7],
            strength: [0x40, 0x20],
            ..Shard::default()
        };
        let shown: Vec<Shown> = (0..9).map(|_| s.fly()).collect();
        assert_eq!((shown[1].scale, shown[1].alpha, s.at), (1.0, 0x80, [7.0, -14.0, 0.0]));
        assert_eq!([4, 5, 6, 8].map(|k| shown[k].alpha), [0x80, 0x60, 0x40, 0]);
        assert_eq!(shown[6].strength, [0x20, 0x10]);
        assert_eq!(shown[8].scale, 0.5);
    }
}
