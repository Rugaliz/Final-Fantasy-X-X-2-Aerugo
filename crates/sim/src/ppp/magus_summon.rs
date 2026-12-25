//! The Magus Sisters' summoning (0511): a whirl of light about the summoner, the sky with three seeds coming down through it,
//! the seeds about the summoner and in the ground, circles where they fell, a great flower growing on each, the light from
//! the summoner's staff, then each sister out of hers and the three together, moving to their places. Two timelines run
//! together as in Ifrit's ([`super::ifrit_summon`]). The attacker is Cindy, the first target the summoner, the second and
//! third her sisters (the two slots after hers), the next three the flowers, the effect's own bodies. The entrance of
//! Belgemine's sisters (0589: the two slots before Cindy's) is the same from the sky on, without a summoner. Decompiles:
//! work/decomp/magic0511 and magic0589.

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host};
use super::hellfire::{add_fade, fade};
use super::overdrives::{MotionSeq, OverdriveState, Trail, move_held, turned, wrap};
use super::sdk::TaskEnd;
use super::shiva_summon::{Held, beside, lifted};
use super::sins_pull::{About, Zoom};
use super::timeline::{Script, SpritePool};
use super::{RenderCall, relocate};
use crate::chr::elements::{IDENTITY, rot_y};
use std::f32::consts::{FRAC_PI_4, PI};

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct MagusFile {
    /// Its sounds and pad shakes.
    pub sounds: u32,
    scene: u32,
    camera: u32,
    /// The motion sequences of the summoner and the three sisters (the flowers share the sisters').
    sequences: [u32; 4],
    /// With a summoner, the first target; else the sisters come alone.
    summoner: bool,
}

const SUMMONED: MagusFile = MagusFile {
    sounds: 0x1000_e960,
    scene: 0x1000_d210,
    camera: 0x1000_d500,
    sequences: [0x1014_fa3c, 0x1014_fa18, 0x1014_f9f4, 0x1014_fa5c],
    summoner: true,
};
const FOE: MagusFile = MagusFile {
    sounds: 0x1000_d6b0,
    scene: 0x1000_c198,
    camera: 0x1000_c3b8,
    sequences: [0, 0x1014_e1b4, 0x1014_e194, 0x1014_e1d8],
    summoner: false,
};
/// The short summoning: the sisters out of flowers already grown (work/decomp/magic0602).
const SHORT: MagusFile = MagusFile {
    sounds: 0x1000_c4a0,
    scene: 0x1000_b2b0,
    camera: 0x1000_b470,
    sequences: [0x100d_bf50, 0x100d_bf2c, 0x100d_bf08, 0x100d_bf70],
    summoner: true,
};

pub(super) fn magus_file(magic: u32) -> Option<&'static MagusFile> {
    match magic {
        511 => Some(&SUMMONED),
        589 => Some(&FOE),
        602 => Some(&SHORT),
        _ => None,
    }
}

/// The flowers' models.
const FLOWERS: [u16; 3] = [0x301a, 0x301b, 0x301c];

/// The bodies, in the order of what the effect keeps of them: the summoner first, then the sisters, the flowers.
const SISTERS: usize = 1;
const FIRST_FLOWER: usize = 4;
const BODIES: usize = 7;

/// Where the flowers stand about the summoner, and how much larger than their models.
const PLACES: [[f32; 3]; 3] = [[-16.5, 0.0, -0.8], [0.0, 0.0, 15.5], [16.5, 0.0, -0.8]];
const FULL: [f32; 3] = [2.2, 2.0, 2.0];

/// The staff's point the light comes from.
const STAFF_POINT: u32 = 0xe;
/// How high the sky lies until its picture comes.
const SKY_HEIGHT: f32 = 5000.0;
/// The staff's light's sprites.
const LIGHT: i32 = 0x140;
/// The frames each sister walks.
const WALK: [i32; 3] = [0x43, 0x1c, 0x23];

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagusStep {
    /// The flowers' models read (100021d0), the flowers made, too small to see (10002240).
    Load,
    Flowers,
    /// The scene brighter (10002af0); 0589's (100028b0), out of white.
    Begin,
    BeginFoe,
    /// The whirl about the summoner (10002b40), widening (10002be0, each frame).
    Whirl,
    Widening,
    /// White and back (10002c50, 10002da0).
    White,
    WhiteShort,
    /// The sky, still too high to see (10002ef0), there (10002f70).
    Sky,
    SkyShown,
    /// The seeds over the summoner (10003000), into the ground (10003150), the circles there (10003260).
    Seeds,
    Landing,
    Circles,
    /// The flowers growing (100036d0, each frame; 0589's 10003290 lights the scene with them), the small ones about them
    /// (10003c80).
    Grow,
    GrowFoe,
    Petals,
    /// The staff's glow (10003e30), its light (100042f0).
    Glow,
    Light,
    /// Each sister out of her flower: Sandy (100043e0), Cindy (10004660), Mindy (10004810).
    Second,
    First,
    Third,
    /// The three together (100049c0), the ways to their places (10004d80), on them (10005200, each frame).
    Together,
    Places,
    Walk,
    /// 0602's flowers, grown (100078b0); the focus, the scene dimmed at once (10008460).
    FlowersGrown,
    ShortBegin,
}

impl MagusStep {
    /// 0511's.
    pub(super) fn of(addr: u32) -> Option<MagusStep> {
        use MagusStep::*;
        Some(match addr {
            0x1000_21d0 => Load,
            0x1000_2240 => Flowers,
            0x1000_2af0 => Begin,
            0x1000_2b40 => Whirl,
            0x1000_2be0 => Widening,
            0x1000_2c50 => White,
            0x1000_2da0 => WhiteShort,
            0x1000_2ef0 => Sky,
            0x1000_2f70 => SkyShown,
            0x1000_3000 => Seeds,
            0x1000_3150 => Landing,
            0x1000_3260 => Circles,
            0x1000_36d0 => Grow,
            0x1000_3c80 => Petals,
            0x1000_3e30 => Glow,
            0x1000_42f0 => Light,
            0x1000_43e0 => Second,
            0x1000_4660 => First,
            0x1000_4810 => Third,
            0x1000_49c0 => Together,
            0x1000_4d80 => Places,
            0x1000_5200 => Walk,
            _ => return None,
        })
    }

    /// 0602's.
    pub(super) fn of_short(addr: u32) -> Option<MagusStep> {
        use MagusStep::*;
        Some(match addr {
            0x1000_78b0 => FlowersGrown,
            0x1000_8460 => ShortBegin,
            0x1000_84c0 => Second,
            0x1000_8740 => First,
            0x1000_88f0 => Third,
            0x1000_8aa0 => Together,
            0x1000_8e60 => Places,
            0x1000_92e0 => Walk,
            _ => return None,
        })
    }

    /// 0589's.
    pub(super) fn of_foe(addr: u32) -> Option<MagusStep> {
        use MagusStep::*;
        Some(match addr {
            0x1000_1f90 => Load,
            0x1000_2000 => Flowers,
            0x1000_28b0 => BeginFoe,
            0x1000_2980 => WhiteShort,
            0x1000_2ad0 => Sky,
            0x1000_2b50 => SkyShown,
            0x1000_2be0 => Seeds,
            0x1000_2d30 => Landing,
            0x1000_2e30 => Circles,
            0x1000_3290 => GrowFoe,
            0x1000_3870 => Petals,
            0x1000_39d0 => Second,
            0x1000_3c50 => First,
            0x1000_3e00 => Third,
            0x1000_3fb0 => Together,
            0x1000_4370 => Places,
            0x1000_47d0 => Walk,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MagusSummon {
    file: &'static MagusFile,
    camera_script: Script,
    pub rig: CameraRig,
    motions: [MotionSeq; 4],
    held: [Held; BODIES],
    ground: [f32; 4],
    yaw: f32,
    /// How much higher or lower things stand on one battlefield: what lies on the ground, the sisters' last places.
    sunk: [f32; 2],
    /// Each part record's part.
    parts: [usize; 14],
    /// The frames the whirl still widens.
    widening: i32,
    /// The staff's light: its trail, the frames before it goes out, the frames it still sheds sparks.
    light: Option<Trail>,
    light_left: i32,
    sparks: i32,
    /// The scene's light 0589 starts again every frame.
    lit: Option<usize>,
    /// The sisters' ways: from, to, the frames left.
    ways: [([f32; 4], [f32; 4], i32); 3],
    ended: bool,
}

impl Effect {
    /// 100053f0 with 10001610 and 10002040; 0589's 100049c0 with 100015e0 and 10001e00.
    pub(super) fn magus_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = magus_file(self.magic) else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &mut t.frame.targets;
        f.slots.resize(3, 0xff);
        for k in 1..3u8 {
            let slot = if file.summoner { f.attacker + k } else { f.attacker - k };
            f.slots[usize::from(k)] = slot;
            f.handles[usize::from(slot)] = api.chr_handle(slot);
        }
        let sisters = [f.attacker, f.slots[1], f.slots[2]];
        let handles = [f.attacker_handle, f.handle(1), f.handle(2)];
        let first = if file.summoner { f.handle(0) } else { f.attacker_handle };
        let p = api.chr_position(first);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(first));
        let mut held = [first, handles[0], handles[1], handles[2], 0, 0, 0].map(Held::new);
        for body in &mut held[usize::from(!file.summoner)..FIRST_FLOWER] {
            body.at = ground;
            body.turn = [0.0, yaw, 0.0];
            body.build(api, body.turn);
            api.set_org(body.handle, Some(body.matrix));
        }
        for slot in sisters {
            api.set_visible(slot, 1, 1);
        }
        for (slot, handle) in sisters.into_iter().zip(handles) {
            if !f.actor && slot < 0x20 {
                api.set_visible(slot, 2, 0);
            } else {
                api.hide_effect(handle, true);
            }
        }
        let mut rig = CameraRig::start(api, f.actor);
        let mut seen = rot_y(&IDENTITY, yaw);
        seen[12..16].copy_from_slice(&ground);
        rig.set_local(seen);
        api.display_set(4);
        let sunk = if file.summoner && api.battle_label() == 0x18b_0046 { [-0.9, 0.9] } else { [0.0; 2] };
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: file.scene, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(0x400));
        od.magus = Some(Box::new(MagusSummon {
            file,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig,
            motions: std::array::from_fn(|_| still.clone()),
            held,
            ground,
            yaw,
            sunk,
            parts: [usize::MAX; 14],
            widening: 0,
            light: None,
            light_left: 0,
            sparks: 0,
            lit: None,
            ways: [([0.0; 4], [0.0; 4], 0); 3],
            ended: false,
        }));
        t.frame.tasks.add(1, Job::MagusScene);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::MagusParts);
    }

    /// 100013e0 (kind 1): both timelines; while the scene's goes on the bodies at their held places, the motions and
    /// the camera; after it the flowers, the staff's light and the sprites go.
    pub(super) fn magus_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.magus.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.magus.take() {
            if ended {
                s.ended = true;
                end = TaskEnd::Free;
                self.magus_let_go(&mut s, &od, h);
            } else {
                for body in &mut s.held {
                    body.matrix[12..16].copy_from_slice(&body.at);
                }
                for m in &mut s.motions {
                    self.step_motion_list(t, m, h);
                }
                self.rig_step(&mut s.rig, h);
            }
            // (The engine reads the matrices where they are.)
            if let Some(api) = h.api.as_deref_mut() {
                for body in s.held.iter().skip(usize::from(!s.file.summoner)).filter(|b| b.handle != 0) {
                    move_held(api, body.handle, body.matrix);
                }
            }
            od.magus = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    /// 100015d0 (kind 2): the parts; with none left and the scene over, the effect is done.
    pub(super) fn magus_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            // 10002b20: the whirl over all that was drawn before it.
            Callback::DepthClear => {
                if let Some(depth) = h.api.as_deref_mut().and_then(|api| api.depth_clear(0, false)) {
                    e.render.push(RenderCall::DepthClear(depth));
                }
            }
            // 10003df0.
            Callback::AtStaff => {
                let at = h.api.as_deref().map(|a| a.chr_point(a.weapon_handle(slot, 0), STAFF_POINT));
                f.parts[i].offset = at.unwrap_or(f.parts[i].offset);
            }
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        let ended = t.overdrive.as_ref().and_then(|od| od.magus.as_ref()).is_none_or(|s| s.ended);
        if none
            && ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 100020d0 / 10001e90. (The bodies' hold goes with the command's end.)
    fn magus_let_go(&mut self, s: &mut MagusSummon, od: &OverdriveState, h: &mut Host) {
        if let Some(api) = h.api.as_deref_mut() {
            for flower in &mut s.held[FIRST_FLOWER..] {
                let handle = std::mem::take(&mut flower.handle);
                if handle != 0 {
                    api.free_effect_body(handle);
                }
            }
            api.display_set(1);
        }
        s.light = None;
        if self.magic == 511 {
            let shape = self.group_shape(10);
            for index in 0..LIGHT as u32 {
                self.render.push(RenderCall::SpriteRelease { index, shape });
            }
        }
        if let Some(pool) = od.sprites.as_ref() {
            self.release_sprite_pool(pool);
        }
    }

    /// 10003e70 (kind 0): the staff's light after its point, going out after 0x28 frames; its sparks.
    pub(super) fn magus_light(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(mut s) = od.magus.take() else { return TaskEnd::Free };
        let mut pool = od.sprites.take();
        let end = self.magus_light_frame(&mut s, pool.as_mut(), slot, h);
        od.sprites = pool;
        od.magus = Some(s);
        end
    }

    fn magus_light_frame(
        &mut self,
        s: &mut MagusSummon,
        pool: Option<&mut SpritePool>,
        slot: u8,
        h: &mut Host,
    ) -> TaskEnd {
        let Some(trail) = s.light.as_mut() else { return TaskEnd::Free };
        s.light_left = (s.light_left - 1).max(0);
        if s.light_left < 1 {
            if trail.count < 9 {
                s.light = None;
                return TaskEnd::Free;
            }
            trail.count -= 8;
        }
        let Some(at) = h.api.as_deref().map(|a| a.chr_point(a.weapon_handle(slot, 0), STAFF_POINT)) else {
            return TaskEnd::Keep;
        };
        self.draw_trail_back(trail, f32::from_bits(0x3d23_d70a), 0, 0x0080_0000, at, h);
        if s.sparks < 1 {
            return TaskEnd::Keep;
        }
        s.sparks -= 1;
        let Some(pool) = pool else { return TaskEnd::Keep };
        let glow = (self.group_shape(2), 0x11);
        let petal = (relocate::oef2_get(&self.space, self.layout.oef2, 9, 0), 0x1c);
        let kinds = if s.sparks > 8 { &[glow, glow, petal, petal][..] } else { &[glow, glow][..] };
        for &(shape, life) in kinds {
            if !self.staff_spark(pool, shape, life, at, h) {
                break;
            }
        }
        TaskEnd::Keep
    }

    /// One of 10003e70's sprites: up from about the staff's point. Whether there was room.
    fn staff_spark(
        &mut self,
        pool: &mut SpritePool,
        shape: u32,
        life: i32,
        at: [f32; 4],
        h: &mut Host,
    ) -> bool {
        let Some(i) = pool.take() else { return false };
        let mut p = pool.sprites[i];
        (p.shape, p.animating, p.frame, p.frame_time) = (shape, true, -1, 0x200);
        p.position = at;
        for v in &mut p.position[..3] {
            *v += self.reel_random(h, 1.0);
        }
        p.velocity[0] = self.reel_random(h, 0.1);
        p.velocity[1] = self.reel_random(h, 0.05) + 0.2;
        p.velocity[2] = self.reel_random(h, 0.1);
        p.angle = 0.0;
        p.acceleration = [p.velocity[0] * -0.01, p.velocity[1] * 0.01, p.velocity[2] * -0.01];
        p.damping = 1.0;
        p.scale = (self.reel_random(h, 0.2) + 1.0) * 0.015;
        (p.life, p.fade_frames) = (life, 0);
        pool.sprites[i] = p;
        true
    }

    /// Part record `record` (10009e00) from `delay` frames on, turned as the bodies are.
    #[allow(clippy::too_many_arguments)]
    fn magus_part(
        &mut self,
        t: &mut Toolkit,
        s: &mut MagusSummon,
        h: &mut Host,
        record: usize,
        scale: f32,
        delay: i32,
        at: [f32; 4],
    ) -> usize {
        let mut p = self.start_sdk_part(h, record as u32, scale, 0, None);
        p.delay = delay;
        p.offset = at;
        p.turn[1] = s.yaw;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        s.parts[record] = i;
        i
    }

    /// The parts of `records` freed where they still run (10009b20).
    fn magus_free(&mut self, t: &mut Toolkit, s: &MagusSummon, h: &mut Host, records: &[usize]) {
        for &k in records {
            if t.frame.order.contains(&s.parts[k]) {
                self.free_sdk_part(&mut t.frame, h, s.parts[k]);
            }
        }
    }

    /// 10002c50 / 10002da0: the picture to white and back over `back` frames.
    fn magus_white(t: &mut Toolkit, od: &mut OverdriveState, back: i32) {
        let white = [0xff, 0xff, 0xff, 0x80];
        add_fade(t, od, fade([0; 4], white, 0, 0x14, 1));
        add_fade(t, od, fade(white, [0; 4], 0x15, back, 0));
    }

    /// One of the functions its timelines call.
    pub(super) fn magus_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: MagusStep,
    ) {
        let Some(mut s) = od.magus.take() else { return };
        let (ground, yaw, sunk) = (s.ground, s.yaw, s.sunk);
        // On the ground, a little above it.
        let low = |at: [f32; 4], sunk: f32| [at[0], at[1] - 0.5 + sunk, at[2], at[3]];
        match step {
            // (The bodies' models are read as they are made.)
            MagusStep::Load => log::trace!("effect {}: models {FLOWERS:x?} asked for", self.magic),
            MagusStep::Flowers => self.magus_flowers(t, &mut s, h, [0.0; 3]),
            MagusStep::FlowersGrown => {
                for (sister, from) in s.held[SISTERS..FIRST_FLOWER].iter_mut().zip(PLACES) {
                    sister.at = beside(ground, yaw, from);
                }
                self.magus_flowers(t, &mut s, h, FULL);
            }
            MagusStep::ShortBegin => {
                Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
                self.add_light(t, 1.0, 0.34, 1, 0);
            }
            MagusStep::Begin => self.add_light(t, 1.0, 1.2, 0x1e, 0),
            MagusStep::BeginFoe => {
                self.add_light(t, 1.0, 1.2, 1, 0);
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0; 4], 0, 0x4b, 0));
            }
            MagusStep::Whirl => {
                let at = lifted(ground, 10.0);
                let i = self.magus_part(t, &mut s, h, 12, f32::from_bits(0x3bb4_3958), 0, at);
                t.frame.parts[i].each_frame = Some(Callback::DepthClear);
                s.widening = 0x28;
            }
            MagusStep::Widening => {
                s.widening = (s.widening - 1).max(0);
                let k = s.widening as f32 / 40.0;
                let size = (1.0 - k) * 0.0165 + k * 0.0055;
                t.frame.parts[s.parts[12]].part.place[8..12].fill(size);
            }
            MagusStep::White => Self::magus_white(t, od, 0x3c),
            MagusStep::WhiteShort => Self::magus_white(t, od, 0x1e),
            MagusStep::Sky => {
                self.magus_part(t, &mut s, h, 11, 0.01, 0, lifted(ground, SKY_HEIGHT));
            }
            MagusStep::SkyShown => {
                if let Some(whirl) = t.frame.parts.get_mut(s.parts[12]) {
                    whirl.each_frame = None;
                }
                t.frame.parts[s.parts[11]].offset = ground;
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_back_colour([0x40, 0x50, 0x80, 0x80]);
                }
            }
            MagusStep::Seeds => {
                self.magus_free(t, &s, h, &[11]);
                self.magus_part(t, &mut s, h, 10, 0.01, 0, lifted(ground, 100.0));
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_back_colour(t.kept.back);
                }
                self.add_light(t, 0.0, 0.34, 0x1e, 0);
            }
            MagusStep::Landing => {
                self.magus_free(t, &s, h, &[10]);
                let i = self.magus_part(t, &mut s, h, 9, 0.008, 0, low(ground, sunk[0]));
                t.frame.parts[i].turn[1] = wrap(yaw + PI);
                t.frame.parts[i].origin[2] = -5.0;
            }
            MagusStep::Circles => {
                let places = [(8, PLACES[0], -FRAC_PI_4), (7, PLACES[1], 0.0), (6, PLACES[2], FRAC_PI_4)];
                for (k, (record, from, turn)) in places.into_iter().enumerate() {
                    let at = beside(ground, yaw, from);
                    s.held[SISTERS + k].at = at;
                    let i = self.magus_part(t, &mut s, h, record, 0.013, 0, low(at, sunk[0]));
                    t.frame.parts[i].turn[1] = wrap(yaw + turn);
                }
            }
            MagusStep::Grow | MagusStep::GrowFoe => {
                let left = &mut od.script.registers[0];
                *left = (*left as i32 - 1).max(0) as u32;
                let k = *left as f32 / 20.0;
                if step == MagusStep::GrowFoe {
                    // The one light started anew every frame, a task more on it each time.
                    match s.lit {
                        Some(n) => {
                            t.lights[n].left = t.lights[n].frames;
                            t.frame.tasks.add(1, Job::Light(n));
                        }
                        None => {
                            self.add_light(t, 0.0, 0.34, 0x1e, 0);
                            s.lit = Some(t.lights.len() - 1);
                        }
                    }
                }
                if let Some(api) = h.api.as_deref() {
                    for (flower, full) in s.held[FIRST_FLOWER..].iter_mut().zip(FULL) {
                        flower.build(api, flower.turn);
                        // (0x7c Ch_SetOrgMatrixScale: only the cloth reads it, and the flowers have none.)
                        let size = k * 0.0 + (1.0 - k) * full;
                        flower.matrix[..12].iter_mut().for_each(|v| *v *= size);
                    }
                }
            }
            MagusStep::Petals => {
                for k in 0..3 {
                    let at = low(s.held[SISTERS + k].at, sunk[0]);
                    self.magus_part(t, &mut s, h, 4, 0.007, 0, at);
                }
            }
            MagusStep::Glow => {
                let i = self.magus_part(t, &mut s, h, 5, 0.007, 0, [0.0, 0.0, 0.0, 1.0]);
                t.frame.parts[i].each_frame = Some(Callback::AtStaff);
            }
            MagusStep::Light => {
                let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let at = h.api.as_deref().map(|a| a.chr_point(a.weapon_handle(slot, 0), STAFF_POINT));
                s.light = Some(Trail {
                    colour_from: [0x40; 4],
                    width_to: 2.0,
                    spacing: 0.15,
                    ..Trail::new(self.group_shape(10), at.unwrap_or(ground), LIGHT)
                });
                (s.light_left, s.sparks) = (0x28, 0x4b);
                t.frame.tasks.add(0, Job::MagusLight);
            }
            MagusStep::Second => {
                self.magus_free(t, &s, h, &[5, 8, 7, 6]);
                self.magus_sister(t, od, &mut s, h, (1, 0.01, 1, 12.0));
            }
            MagusStep::First => self.magus_sister(t, od, &mut s, h, (2, 0.012, 0, 10.0)),
            MagusStep::Third => self.magus_sister(t, od, &mut s, h, (3, 0.008, 2, 6.0)),
            MagusStep::Together => {
                self.magus_part(t, &mut s, h, 0, 0.01, 0, lifted(ground, 0.5));
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0; 4], 0, 0x2d, 0));
                for (k, from) in
                    [[-8.5, 0.0, -0.8], [0.0, 0.0, 13.0], [8.5, 0.0, -0.8]].into_iter().enumerate()
                {
                    s.held[SISTERS + k].at = beside(ground, yaw, from);
                }
            }
            MagusStep::Places => {
                let down = sunk[1];
                let to = [[-16.5, down, -20.0], [0.0, down, -25.0], [16.5, down, -20.0]];
                for (k, to) in to.into_iter().enumerate() {
                    s.ways[k] = (s.held[SISTERS + k].at, beside(ground, yaw, to), WALK[k]);
                }
                for (k, delay) in [(0, 0x13), (1, 0x1b)] {
                    let at = low(s.ways[k].1, down);
                    self.magus_part(t, &mut s, h, 13, 0.015, delay, at);
                }
            }
            MagusStep::Walk => {
                for (k, (from, to, left)) in s.ways.iter_mut().enumerate() {
                    *left = (*left - 1).max(0);
                    let r = *left as f32 / WALK[k] as f32;
                    let at = |c: usize| to[c] * (1.0 - r) + from[c] * r;
                    s.held[SISTERS + k].at = [at(0), to[1], at(2), 1.0];
                }
            }
        }
        od.magus = Some(s);
    }

    /// 10002240, 0602's 100078b0: the flowers at the sisters' places, a little above, of these sizes.
    fn magus_flowers(&mut self, t: &mut Toolkit, s: &mut MagusSummon, h: &mut Host, sizes: [f32; 3]) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &mut t.frame.targets;
        for (k, model) in FLOWERS.into_iter().enumerate() {
            let handle = api.effect_body(model);
            let own = 0x20 + k as u8;
            f.slots.push(own);
            f.own.push((own, handle));
            let (turn, at) = (s.held[SISTERS + k].turn, s.held[SISTERS + k].at);
            let flower = &mut s.held[FIRST_FLOWER + k];
            (flower.handle, flower.turn, flower.at) = (handle, turn, lifted(at, 1.0));
            flower.build(api, turn);
            flower.matrix[..12].iter_mut().for_each(|v| *v *= sizes[k]);
            api.set_org(handle, Some(flower.matrix));
        }
    }

    /// 100043e0, 10004660, 10004810: a sister's burst (its record, its scale, whose place, how high), out of grey, the
    /// picture drawn to the camera's point, the scene brighter from the tenth frame on.
    fn magus_sister(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut MagusSummon,
        h: &mut Host,
        (record, scale, whose, up): (usize, f32, usize, f32),
    ) {
        let at = lifted(s.held[SISTERS + whose].at, up);
        self.magus_part(t, s, h, record, scale, 6, at);
        add_fade(t, od, fade([0x80; 4], [0; 4], 10, 10, 0));
        od.zooms.push(Zoom {
            colour: [0x80, 0x80, 0x80, 0x40],
            curve: [0.02, 0.01, 0.0],
            frames: 0x32,
            left: 0x32,
            fades: 8,
            delay: 0,
            size: [0; 2],
            about: Some(About::Camera),
        });
        t.frame.tasks.add(0, Job::NextZoom(od.zooms.len() - 1));
        if whose != 1 {
            self.add_light(t, 1.0, 0.34, 1, 0);
        }
        self.add_light(t, 0.34, 1.0, 0x14, 10);
    }
}

impl OverdriveState {
    /// The sisters' timelines' motion opcodes: one of the four sequences.
    pub(super) fn magus_motions(&mut self, sequence: u32, m: MotionSeq) {
        let Some(s) = self.magus.as_mut() else { return };
        match s.file.sequences.iter().position(|&a| a == sequence) {
            Some(k) => s.motions[k] = m,
            None => log::error!("GAP: no body has the motion sequence {sequence:#x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_file_loads() {
        super::super::overdrives::short_file_loads(602, SHORT.scene, SHORT.camera, &[0, 1, 2, 3, 13], |f| {
            MagusStep::of_short(f).is_some()
        });
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, of) in [(511, MagusStep::of as fn(u32) -> _), (589, MagusStep::of_foe)] {
            let file = magus_file(magic).unwrap();
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!(
                (0..14).all(|k| e.space.u32(list + 4 * k) != 0 || (magic == 589 && [5, 12].contains(&k)))
            );
            // Every function of both timelines is known.
            for (script, words) in [(file.scene, 0x2a8), (file.camera, 0x3ac)] {
                for at in (script..script + words).step_by(4) {
                    let f = e.space.u32(at + 4);
                    if matches!(e.space.u32(at), 7..=9) && (0x1000_1001..0x1000_8000).contains(&f) {
                        assert!(of(f).is_some(), "{magic}: {f:#x}");
                    }
                }
            }
        }
    }
}
