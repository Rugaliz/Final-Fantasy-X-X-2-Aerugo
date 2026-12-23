//! Ifrit's summoning (0304): the summoner on the circle, the ground raising both with a block of rock Ifrit is
//! frozen in, the rock blown apart, Ifrit's jump and landing. Two timelines run together, the scene's and the camera's
//! ([`super::camera_rig`]); both bodies are held by matrices of the effect's; the parts come from three particle
//! groups. The attacker is the aeon, the first target its summoner. Decompile: work/decomp/magic0304.

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, GroupLayout, Host};
use super::overdrives::{
    MotionSeq, OverdriveState, Shake, held_body_matrix, move_held, path_point_by, turned,
};
use super::sdk::{Frame, SoundSeq, TaskEnd};
use super::sins_pull::{About, BlurRamp, Zoom};
use super::timeline::{Script, SpritePool};
use crate::chr::elements::{IDENTITY, Mat, apply4, rot_x, rot_y};
use std::f32::consts::PI;

/// The file's sounds, pad shakes and later textures (its particles lie in another OEF2 file).
pub(super) const SOUNDS: u32 = 0x1000_cda0;
const PARTICLES: u32 = 0x1009_c7e0;
/// The groups past the first.
pub(super) const GROUPS: [GroupLayout; 2] = [
    GroupLayout { oef2: PARTICLES, entry: 1, table: 0x1000_c2c0, work: 0x101d_d160, work_size: 0x1_0000 },
    GroupLayout { oef2: PARTICLES, entry: 2, table: 0x1000_b100, work: 0x101e_d160, work_size: 0x2_0000 },
];

const SCENE_SCRIPT: u32 = 0x1000_bdc8;
const CAMERA_SCRIPT: u32 = 0x1000_bfe8;
/// The motion sequence of the scene's that is the summoner's (the other is the aeon's).
const SUMMONER_MOTIONS: u32 = 0x1018_cf70;
/// The battles whose circle lies 0.2 higher (labels, −1 their end); the third part's sounds; how the rock rises.
const LOW_GROUNDS: u32 = 0x1000_bd84;
const CIRCLE_SOUNDS: u32 = 0x1000_b090;
const RISE: u32 = 0x1000_c7bc;

/// How far under the summoner's ground the aeon and the rock start.
const AEON_DEPTH: f32 = 47.0;
const ROCK_DEPTH: f32 = 65.0;
/// The definitions of the rock's shards, in the block about Ifrit and in the ground's.
const BLOCK_SHARDS: [u8; 2] = [22, 47];
const GROUND_SHARDS: [u8; 2] = [4, 30];

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummonStep {
    /// The scene's focus (10001ca0).
    Focus,
    /// The summoner's weapon's flag on and off (100037b0, 100037e0).
    WeaponOn,
    WeaponOff,
    /// The circle's three parts, the scene dimmed (10001d40); two of them lower on one ground (10002150).
    Circle,
    CircleLower,
    /// The rock's parts (10002270) and their rise with both bodies (100021c0, each frame).
    Rock,
    Rise,
    /// The summoner up (10002df0, each frame).
    SummonerUp,
    /// The fire before the burst (10002f30); the rock apart (10002fd0).
    Fire,
    Shatter,
    /// The summoner beside the place, 80 up (10002e20); both up (10002ef0, each frame).
    SummonerAside,
    BothUp,
    /// Both 120 up (100034c0), and down (10003500, each frame).
    BothAbove,
    BothDown,
    /// The landing (10003540); the summoner on the ground (10003790).
    Landing,
    SummonerDown,
}

impl SummonStep {
    pub(super) fn of(addr: u32) -> Option<SummonStep> {
        use SummonStep::*;
        Some(match addr {
            0x1000_1ca0 => Focus,
            0x1000_37b0 => WeaponOn,
            0x1000_37e0 => WeaponOff,
            0x1000_1d40 => Circle,
            0x1000_2150 => CircleLower,
            0x1000_2270 => Rock,
            0x1000_21c0 => Rise,
            0x1000_2df0 => SummonerUp,
            0x1000_2f30 => Fire,
            0x1000_2fd0 => Shatter,
            0x1000_2e20 => SummonerAside,
            0x1000_2ef0 => BothUp,
            0x1000_34c0 => BothAbove,
            0x1000_3500 => BothDown,
            0x1000_3540 => Landing,
            0x1000_3790 => SummonerDown,
            _ => return None,
        })
    }
}

/// A shard's flight.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shard {
    velocity: [f32; 3],
    pull: [f32; 3],
    spin: [i16; 3],
    flying: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IfritSummon {
    camera_script: Script,
    rig: CameraRig,
    /// The summoner's and the aeon's motions.
    motions: [MotionSeq; 2],
    /// The summoner's place at the start, the parts' (5 before it), the turn both are given.
    ground: [f32; 4],
    circle: [f32; 4],
    yaw: f32,
    /// Where the bodies are held, and the matrices that hold them.
    summoner: [f32; 4],
    aeon: [f32; 4],
    held: [Mat; 2],
    /// The first part's rise a frame; how far along its rise the rock is.
    lift: f32,
    along: f32,
    parts: [usize; 5],
    /// Each particle group's parts.
    orders: [Vec<usize>; 3],
    shards: [Vec<Shard>; 2],
    ended: bool,
}

/// The parts the scene's functions come back to.
const FIRST: usize = 0;
const SECOND: usize = 1;
const THIRD: usize = 2;
const BLOCK: usize = 3;
const GROUND: usize = 4;

impl IfritSummon {
    /// The place row of the summoner's matrix at this height.
    fn summoner_height(&mut self, y: f32) {
        self.summoner[1] = y;
        self.held[0][13] = y;
    }
}

impl Effect {
    /// 10003810 with 100015d0 and 10001c10.
    pub(super) fn ifrit_summon_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let f = t.frame.targets.clone();
        let (aeon, summoner) = (f.attacker_handle, f.handle(0));
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(summoner);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(summoner));
        let below = [p[0], p[1] + AEON_DEPTH, p[2], 1.0];
        let mut held = [summoner, aeon].map(|b| held_body_matrix(api, b, [0.0, yaw, 0.0]));
        held[0][12..16].copy_from_slice(&ground);
        held[1][12..16].copy_from_slice(&below);
        api.set_org(summoner, Some(held[0]));
        api.set_org(aeon, Some(held[1]));
        api.set_visible(f.attacker, 1, 1);
        if !f.actor && f.attacker < 0x20 {
            api.set_visible(f.attacker, 2, 0);
        } else {
            api.hide_effect(aeon, true);
        }
        let before = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), [0.0, 0.0, -5.0, 1.0]);
        let circle = [ground[0] + before[0], ground[1] + before[1], ground[2] + before[2], 1.0];
        let mut rig = CameraRig::start(api, f.actor);
        let mut seen = rot_y(&IDENTITY, yaw);
        seen[12..16].copy_from_slice(&ground);
        rig.set_local(seen);
        api.display_set(4);
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: SCENE_SCRIPT, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(0x400));
        od.summon = Some(Box::new(IfritSummon {
            camera_script: Script { pc: CAMERA_SCRIPT, ..Script::default() },
            rig,
            motions: [still.clone(), still],
            ground,
            circle,
            yaw,
            summoner: ground,
            aeon: below,
            held,
            lift: 0.0,
            along: 0.0,
            parts: [usize::MAX; 5],
            orders: Default::default(),
            shards: [vec![Shard::default(); 0x30], vec![Shard::default(); 0x30]],
            ended: false,
        }));
        t.frame.tasks.add(1, Job::SummonScene);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::SummonParts);
    }

    /// 10001490 (kind 1): both timelines; while the scene's goes on the aeon at its held place, the motions and the
    /// camera; after it the sprites are given back.
    pub(super) fn summon_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.summon.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.summon.take() {
            if ended {
                s.ended = true;
                if let Some(pool) = od.sprites.as_ref() {
                    self.release_sprite_pool(pool);
                }
                end = TaskEnd::Free;
            } else {
                s.held[1][12..16].copy_from_slice(&s.aeon);
                for m in &mut s.motions {
                    self.step_motion_list(t, m, h);
                }
                self.rig_step(&mut s.rig, h);
            }
            // (The engine reads the matrices where they are.)
            if let Some(api) = h.api.as_deref_mut() {
                move_held(api, t.frame.targets.handle(0), s.held[0]);
                move_held(api, t.frame.targets.attacker_handle, s.held[1]);
            }
            od.summon = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    /// 10001560 (kind 2): each group's parts; with none left and the scene over, the effect is done.
    pub(super) fn summon_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut s) = t.overdrive.as_mut().and_then(|od| od.summon.take()) else { return TaskEnd::Free };
        let mut none = true;
        for n in 0..s.orders.len() {
            let mut frame = std::mem::take(&mut t.frame);
            frame.order = std::mem::take(&mut s.orders[n]);
            none &= self.with_group(n, |e| {
                e.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.summon_callback(&mut s, f, h, i, c))
            });
            s.orders[n] = std::mem::take(&mut frame.order);
            t.frame = frame;
        }
        if none
            && s.ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.summon = Some(s);
        }
        TaskEnd::Keep
    }

    /// One of the parts' callbacks.
    fn summon_callback(
        &mut self,
        s: &mut IfritSummon,
        f: &mut Frame<Job, Callback>,
        h: &mut Host,
        i: usize,
        c: Callback,
    ) {
        match c {
            // 10001cd0: from its frame 0x54 on the part sinks, faster every frame.
            Callback::CircleSink => {
                if f.parts[i].frames >= 0x54 {
                    s.lift += self.file_f32(0x1000_a384);
                    f.parts[i].offset[1] += s.lift;
                }
            }
            Callback::Shard(block) => {
                let object = f.object;
                let n = self.space.u8(self.space.u32(object + 8) + 0xe);
                self.shard_step(&mut s.shards[block][usize::from(n)], object, h);
            }
            _ => self.toolkit_callback(f, h, i, c),
        }
    }

    /// 100023b0: a shard sent off along its way from the middle of its model, falling and turning.
    fn shard_step(&mut self, s: &mut Shard, object: u32, h: &mut Host) {
        if !s.flying {
            let [x, y, z] = [0xb0, 0xb4, 0xb8].map(|o| self.space.f32(object + o));
            let pitch = f64::from(y).atan2(f64::from(z * z + x * x).sqrt()) as f32 * 0.5;
            let yaw = turned(f64::from(z).atan2(f64::from(x)) as f32);
            let m = rot_y(&rot_x(&IDENTITY, pitch), yaw);
            let speed = self.reel_random(h, 10.0) - 50.0;
            let v = apply4(&m, [0.0, 0.0, speed, 1.0]);
            s.velocity = [v[0], v[1], v[2]];
            // (The file slows z by x's speed too.)
            s.pull = [v[0] * -0.01, 4.0, v[0] * -0.01];
            s.spin = std::array::from_fn(|_| (h.crt.rand() % 0x801 - 0x400) as i16);
            s.flying = true;
        }
        for c in 0..3u32 {
            let k = c as usize;
            s.velocity[k] += s.pull[k];
            let at = object + 0xa0 + 4 * c;
            self.space.set_f32(at, self.space.f32(at) + s.velocity[k]);
            let at = object + 0xd0 + 4 * c;
            let angle = u32::from(s.spin[k] as u16).wrapping_add(self.space.u32(at)) & 0xffff;
            self.space.set_u32(at, angle);
        }
    }

    /// A part of group `n` (10007cd0), turned as the bodies are.
    #[allow(clippy::too_many_arguments)]
    fn summon_part(
        &mut self,
        t: &mut Toolkit,
        s: &mut IfritSummon,
        h: &mut Host,
        n: usize,
        record: u32,
        scale_at: u32,
        delay: i32,
        at: [f32; 4],
    ) -> usize {
        let scale = self.file_f32(scale_at);
        let mut p = self.with_group(n, |e| e.start_sdk_part(h, record, scale, 0, None));
        p.delay = delay;
        p.offset = at;
        p.turn[1] = s.yaw;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        s.orders[n].push(i);
        i
    }

    fn summon_shake(
        t: &mut Toolkit,
        od: &mut OverdriveState,
        x: [f32; 3],
        y: [f32; 3],
        step: u32,
        on: [i32; 2],
    ) {
        let [delay, frames] = on;
        od.shakes.push(Shake { x, y, t: 0.0, step: f32::from_bits(step), delay, frames, flags: 3 });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
    }

    /// One of the functions its timelines call.
    pub(super) fn summon_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: SummonStep,
    ) {
        let Some(mut s) = od.summon.take() else { return };
        let ground = s.ground[1];
        let blur = |from, to, delay, frames| BlurRamp { from, to, delay, left: frames, frames, flags: 0 };
        match step {
            SummonStep::Focus => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_focus(0, 0x1_0000);
                    api.set_focus(1, 0x2_0000);
                }
            }
            SummonStep::WeaponOn | SummonStep::WeaponOff => {
                let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                if let Some(api) = h.api.as_deref_mut() {
                    api.weapon_flag(slot, step == SummonStep::WeaponOn);
                }
            }
            SummonStep::Circle => {
                s.lift = 0.0;
                let label = h.api.as_deref().map_or(0, |a| a.battle_label());
                let listed = (0..)
                    .map(|k| self.space.u32(LOW_GROUNDS + 4 * k))
                    .take_while(|&l| l != u32::MAX)
                    .any(|l| l == label);
                let at = s.circle;
                let mut y = if listed { at[1] - 0.2 } else { at[1] };
                if label >> 16 == 0x1ae {
                    y -= 0.25;
                }
                let i =
                    self.summon_part(t, &mut s, h, 0, 0, 0x1000_a380, 0, [at[0], at[1] - 12.0, at[2], at[3]]);
                t.frame.parts[i].origin[0] = -0.5;
                t.frame.parts[i].each_frame = Some(Callback::CircleSink);
                s.parts[FIRST] = i;
                let place = [at[0], y - 0.15, at[2], at[3]];
                s.parts[SECOND] = self.summon_part(t, &mut s, h, 0, 2, 0x1000_a360, 0x98, place);
                let place = [at[0], y - 0.55, at[2], at[3]];
                let i = self.summon_part(t, &mut s, h, 0, 1, 0x1000_a380, 0x66, place);
                t.frame.sounds.push(SoundSeq { file: SOUNDS, events: CIRCLE_SOUNDS, ..SoundSeq::default() });
                t.frame.parts[i].sounds = Some(t.frame.sounds.len() - 1);
                t.frame.parts[i].origin[0] = -0.7;
                s.parts[THIRD] = i;
                self.add_light(t, 1.0, 0.5, 0x1e, 0);
                Self::add_blur(t, od, blur(0x50, 0, 0x89, 0x1c));
                Self::add_blur(t, od, blur(0x50, 0x28, 0xcc, 0x4c));
                Self::summon_shake(t, od, [1.0, 1.0, 0.0], [4.0, 4.0, 0.0], 0x3c57_9436, [0xcc, 0x4c]);
            }
            SummonStep::CircleLower => {
                if h.api.as_deref().is_some_and(|a| a.battle_label() == 0x18b_0046) {
                    t.frame.parts[s.parts[SECOND]].offset[1] -= 0.53;
                    t.frame.parts[s.parts[THIRD]].offset[1] -= 0.25;
                }
            }
            SummonStep::Rock => {
                let mut at = s.circle;
                at[1] += ROCK_DEPTH;
                s.parts[BLOCK] = self.summon_part(t, &mut s, h, 1, 0, 0x1000_a388, 0, at);
                s.parts[GROUND] = self.summon_part(t, &mut s, h, 2, 0, 0x1000_a388, 0, at);
                let y = s.summoner[1] + 1.5;
                s.summoner_height(y);
                s.along = 0.0;
            }
            SummonStep::Rise => {
                let up = path_point_by(|k| self.space.f32(RISE.wrapping_add(4 * k as u32)), 5, s.along);
                s.along += 0.1;
                for k in [BLOCK, GROUND] {
                    t.frame.parts[s.parts[k]].offset[1] = ground + ROCK_DEPTH + up;
                }
                s.summoner_height(ground + up);
                s.aeon[1] = ground + AEON_DEPTH + up;
            }
            SummonStep::SummonerUp => {
                let y = s.summoner[1] - 1.0;
                s.summoner_height(y);
            }
            SummonStep::Fire => {
                let at = [s.aeon[0], s.aeon[1] + 20.0, s.aeon[2], s.aeon[3]];
                self.summon_part(t, &mut s, h, 2, 1, 0x1000_a38c, 0, at);
            }
            SummonStep::Shatter => {
                s.shards = [vec![Shard::default(); 0x30], vec![Shard::default(); 0x30]];
                t.frame.parts[s.parts[BLOCK]].object_call = Some((BLOCK_SHARDS, Callback::Shard(0)));
                t.frame.parts[s.parts[GROUND]].object_call = Some((GROUND_SHARDS, Callback::Shard(1)));
                if let Some(mut pool) = od.sprites.take() {
                    self.burst_embers(&mut pool, s.aeon, h);
                    self.rising_embers(&mut pool, s.aeon, h);
                    od.sprites = Some(pool);
                }
                Self::add_blur(t, od, blur(0x64, 0x28, 0, 0x50));
                Self::summon_shake(t, od, [4.0, 2.0, 0.0], [4.0, 2.0, 0.0], 0x3ccc_cccd, [0, 0x28]);
            }
            SummonStep::SummonerAside => {
                let aside = apply4(&rot_y(&IDENTITY, s.yaw), [-10.0, 0.0, 0.0, 1.0]);
                s.held[0][12] = s.summoner[0] + aside[0];
                s.summoner_height(ground - 80.0);
            }
            SummonStep::BothUp => {
                s.aeon[1] -= 1.0;
                let y = s.summoner[1] - 0.5;
                s.summoner_height(y);
            }
            SummonStep::BothAbove => {
                s.aeon[1] = ground - 120.0;
                s.held[0][12] = s.summoner[0];
                s.summoner_height(ground - 120.0);
            }
            SummonStep::BothDown => {
                s.aeon[1] += 1.5;
                let y = s.summoner[1] + 1.5;
                s.summoner_height(y);
            }
            SummonStep::Landing => {
                let at = [s.ground[0], ground - 2.0, s.ground[2], s.ground[3]];
                self.summon_part(t, &mut s, h, 2, 2, 0x1000_a3a4, 0x15, at);
                s.aeon[1] = ground;
                s.summoner_height(ground - 9.0);
                Self::add_blur(t, od, blur(0x28, 0, 0x32, 1));
                Self::summon_shake(t, od, [1.0, 1.0, 0.0], [4.0, 4.0, 0.0], 0x3d23_d70a, [0x16, 0x19]);
                od.zoom = Some(Zoom {
                    colour: [0x80, 0x80, 0x80, 0x40],
                    curve: [0.0, 0.05, 0.0],
                    frames: 0x30,
                    left: 0x30,
                    fades: 8,
                    delay: 0x76,
                    size: [0x100, 0xd0],
                    about: Some(About::Element(t.frame.targets.attacker_handle, 0x5c)),
                });
                t.frame.tasks.add(0, Job::PullZoom);
                self.add_light(t, 0.5, 1.0, 0x10, 0xb4);
            }
            SummonStep::SummonerDown => s.summoner_height(ground),
        }
        od.summon = Some(s);
    }

    /// 10002740: sixty embers thrown out from over the aeon, and sixty from its feet.
    fn burst_embers(&mut self, pool: &mut SpritePool, aeon: [f32; 4], h: &mut Host) {
        let shape = self.with_group(2, |e| e.space.u32(e.space.u32(e.group + 0x18) + 0xc));
        for up in [42.0, 0.0] {
            for _ in 0..0x3c {
                let Some(i) = pool.take() else { break };
                let m = rot_y(&IDENTITY, self.reel_random(h, PI));
                let near = self.reel_unit(h, 50.0);
                let away = self.reel_unit(h, 50.0) + near + 10.0;
                let way = apply4(&m, [0.0, 0.0, away, 1.0]);
                let mut s = pool.sprites[i];
                s.shape = shape;
                s.animating = true;
                s.frame = -1;
                s.frame_time = 0x200;
                s.position = [aeon[0], aeon[1] - up, aeon[2], aeon[3]];
                for c in 0..3 {
                    s.position[c] += self.reel_random(h, 10.0);
                }
                s.velocity[0] = way[0] * 0.07 + self.reel_random(h, 1.0);
                s.velocity[1] = self.reel_random(h, 0.3);
                s.velocity[2] = way[2] * 0.07 + self.reel_random(h, 1.0);
                s.angle = self.reel_random(h, PI);
                s.acceleration = [0.0, 0.05, 0.0];
                s.damping = 1.0;
                s.scale = (self.reel_random(h, 0.4) + 1.0) * 0.02;
                s.life = 0x46;
                s.fade_frames = 0;
                s.delay = h.crt.rand() % 5;
                s.spin = self.reel_random(h, f32::from_bits(0x3f20_d97c));
                pool.sprites[i] = s;
            }
        }
    }

    /// 10002ae0: eight embers a frame for 25 frames rising about the aeon, shrinking to nothing.
    fn rising_embers(&mut self, pool: &mut SpritePool, aeon: [f32; 4], h: &mut Host) {
        let shape = self.with_group(1, |e| e.space.u32(e.space.u32(e.group + 0x18) + 8));
        for delay in 0..0x19 {
            for _ in 0..8 {
                let Some(i) = pool.take() else { break };
                let mut s = pool.sprites[i];
                s.shape = shape;
                s.animating = true;
                s.frame = -1;
                s.frame_time = 0x200;
                s.position = aeon;
                s.position[1] += self.reel_random(h, 20.0) - 30.0;
                let m = rot_y(&IDENTITY, self.reel_random(h, PI));
                let way = apply4(&m, [0.0, 0.0, self.reel_random(h, 25.0), 1.0]);
                s.position[0] += way[0];
                s.position[2] += way[2];
                s.velocity[0] = way[0] * 0.015 + self.reel_random(h, 0.02);
                s.velocity[1] = -self.reel_unit(h, 2.0);
                s.velocity[2] = way[2] * 0.015 + self.reel_random(h, 0.02);
                s.angle = self.reel_random(h, PI);
                s.acceleration = [0.0, self.reel_random(h, 0.01) + 0.035, 0.0];
                s.damping = 1.0;
                s.scale = (self.reel_random(h, 0.2) + 1.0) * 0.03;
                s.grow_to = 0.0;
                s.grow_frames = 0x8c;
                s.grown = 0;
                s.life = 0x8c;
                s.fade_frames = 0;
                s.delay = delay;
                pool.sprites[i] = s;
            }
        }
    }

    /// The timelines' motion opcode: the summoner's sequence or the aeon's.
    pub(super) fn summon_motions(od: &mut OverdriveState, sequence: u32, m: MotionSeq) {
        if let Some(s) = od.summon.as_mut() {
            s.motions[usize::from(sequence != SUMMONER_MOTIONS)] = m;
        }
    }

    /// The timelines' camera opcodes.
    pub(super) fn summon_camera(&self, od: &mut OverdriveState, op: u16, pc: u32) -> Option<u32> {
        od.summon.as_mut().and_then(|s| self.rig_opcode(&mut s.rig, op, pc))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0304.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let mut e = Effect::load(304, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for (n, records) in [(0, 3), (1, 1), (2, 3)] {
            e.with_group(n, |e| {
                let list = e.space.u32(e.group + 0x10);
                assert!((0..records).all(|k| e.space.u32(list + 4 * k) != 0), "group {n}");
            });
        }
        assert_eq!(e.space.f32(RISE + 16), -65.0);
        assert_eq!(
            [0x1000_a360, 0x1000_a380, 0x1000_a384, 0x1000_a388, 0x1000_a38c, 0x1000_a3a4]
                .map(|a| e.space.f32(a)),
            [0.003, 0.035, 0.038, 0.04, 0.055, 0.3]
        );
        // Every function of both timelines is known, and the roll with no data of its own is 0.
        for (script, calls) in [(SCENE_SCRIPT, 0x204), (CAMERA_SCRIPT, 0x25c)] {
            let mut at = script;
            while at < script + calls {
                let word = e.space.u32(at);
                if matches!(word, 7 | 9)
                    && e.space.u32(at + 4) > 0x1000_1000
                    && e.space.u32(at + 4) < 0x1000_a000
                {
                    let f = e.space.u32(at + 4);
                    assert!(SummonStep::of(f).is_some(), "{f:#x}");
                }
                at += 4;
            }
        }
        assert_eq!(e.space.f32(0x1018_cfb4), 0.0);
    }
}
