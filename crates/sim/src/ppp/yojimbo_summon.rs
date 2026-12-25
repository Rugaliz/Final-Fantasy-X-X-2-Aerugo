//! Yojimbo's summoning (0430): blossoms from the summoner's staff, the picture turned into itself until it is dark, the sky
//! of petals, the gate; the dog beside the summoner, Yojimbo stepping out behind it, the blossoms about him. Two timelines
//! run together as in Ifrit's ([`super::ifrit_summon`]). The attacker is the aeon, the first target its summoner, the
//! second the dog (the battle's slot 0x1e), the third a body of the effect's. The entrance of Belgemine's Yojimbo (0588)
//! is the picture's turning, the sky and Yojimbo alone. Decompiles: work/decomp/magic0430 and magic0588.

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host};
use super::hellfire::{add_blur, add_fade, fade, show_summoner};
use super::overdrives::{Final, MotionSeq, OverdriveState, move_held, turned};
use super::sdk::TaskEnd;
use super::shiva_summon::{Held, beside, lifted};
use super::timeline::{Script, SpritePool};
use super::{RenderCall, RippleDraw, relocate};
use crate::chr::elements::{IDENTITY, rot_y};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct YojimboFile {
    /// Its sounds and pad shakes, and the streams cued at its start.
    pub sounds: u32,
    pub streams: &'static [u32],
    scene: u32,
    camera: u32,
    /// The motion sequences of the summoner, the aeon, the dog and the blossoms.
    sequences: [u32; 4],
    /// With a summoner, the first target, and the dog; else the aeon comes alone.
    summoner: bool,
}

const SUMMONED: YojimboFile = YojimboFile {
    sounds: 0x1000_c410,
    streams: &[3, 4],
    scene: 0x1000_b1c0,
    camera: 0x1000_b358,
    sequences: [0x100f_f61c, 0x100f_f5f4, 0x100f_f5b0, 0x100f_f5d0],
    summoner: true,
};
const FOE: YojimboFile = YojimboFile {
    sounds: 0x1000_b290,
    streams: &[2],
    scene: 0x1000_a0c0,
    camera: 0x1000_a1b8,
    sequences: [0, 0x100f_84b0, 0, 0x100f_8490],
    summoner: false,
};
/// The short summoning: the aeon in his blossoms, out of white (work/decomp/magic0600); his dog stands where it does.
const SHORT: YojimboFile = YojimboFile {
    sounds: 0x1000_b1c0,
    streams: &[1],
    scene: 0x1000_a1f8,
    camera: 0x1000_a2a8,
    sequences: [0, 0x100f_81a8, 0, 0x100f_8188],
    summoner: true,
};

pub(super) fn yojimbo_file(magic: u32) -> Option<&'static YojimboFile> {
    match magic {
        430 => Some(&SUMMONED),
        588 => Some(&FOE),
        600 => Some(&SHORT),
        _ => None,
    }
}

/// The blossoms' model; the dog's slot among the battle's.
const BLOSSOMS: u16 = 0x3016;
const DOG_SLOT: u8 = 0x1e;

const SUMMONER: usize = 0;
const AEON: usize = 1;
const DOG: usize = 2;
const PETALS: usize = 3;

/// The staff's point the blossoms come from.
const STAFF_POINT: u32 = 0xe;
/// How high the sky of petals lies until the ground comes.
const SKY_HEIGHT: f32 = 3000.0;

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YojimboStep {
    /// The blossoms' model read (100021e0), their body made (10002210).
    Load,
    Body,
    /// The focus, the summoner's scene dimmed (10002280); the staff's parts (100024a0, 10002750).
    Begin,
    Staff,
    Burst,
    /// The picture turned into itself (100028c0).
    Ripple,
    /// The dark sky (10002900), its petals (10002bd0), the ground again (10002d80), more petals from here on (100032b0).
    Sky,
    SkyPetals,
    Ground,
    MorePetals,
    NoMorePetals,
    /// The summoner's PS2 copy lit by the petals (100030d0, 10003190).
    Lit,
    LitOff,
    /// The summoner and the dog in their places (10003350); the blossoms about the aeon (10003630).
    Dog,
    About,
    AboutFoe,
    /// The blossoms' PS2 texture places (10003880).
    Textures,
    /// The aeon fading in (10003d70), aside (100038e0), before the place (100039c0); the blossoms higher (10003860).
    FadeIn,
    Aside,
    Before,
    Higher,
    /// 0600's start (10007160): the focus, the scene dimmed at once, out of white.
    ShortBegin,
}

impl YojimboStep {
    /// 0430's.
    pub(super) fn of(addr: u32) -> Option<YojimboStep> {
        use YojimboStep::*;
        Some(match addr {
            0x1000_21e0 => Load,
            0x1000_2210 => Body,
            0x1000_2280 => Begin,
            0x1000_24a0 => Staff,
            0x1000_2750 => Burst,
            0x1000_28c0 => Ripple,
            0x1000_2900 => Sky,
            0x1000_2bd0 => SkyPetals,
            0x1000_2d80 => Ground,
            0x1000_32b0 => MorePetals,
            0x1000_3320 => NoMorePetals,
            0x1000_30d0 => Lit,
            0x1000_3190 => LitOff,
            0x1000_3350 => Dog,
            0x1000_3630 => About,
            0x1000_3880 => Textures,
            0x1000_3d70 => FadeIn,
            0x1000_38e0 => Aside,
            0x1000_39c0 => Before,
            0x1000_3860 => Higher,
            _ => return None,
        })
    }

    /// 0600's.
    pub(super) fn of_short(addr: u32) -> Option<YojimboStep> {
        use YojimboStep::*;
        Some(match addr {
            0x1000_70f0 => Body,
            0x1000_7160 => ShortBegin,
            0x1000_73e0 => AboutFoe,
            0x1000_7630 => Textures,
            0x1000_7340 => MorePetals,
            0x1000_73b0 => NoMorePetals,
            0x1000_7690 => Aside,
            0x1000_7770 => Before,
            _ => return None,
        })
    }

    /// 0588's.
    pub(super) fn of_foe(addr: u32) -> Option<YojimboStep> {
        use YojimboStep::*;
        Some(match addr {
            0x1000_1de0 => Load,
            0x1000_1e10 => Body,
            0x1000_1e80 => Begin,
            0x1000_2090 => Ripple,
            0x1000_20d0 => Sky,
            0x1000_2230 => SkyPetals,
            0x1000_2320 => Ground,
            0x1000_2510 => MorePetals,
            0x1000_2580 => NoMorePetals,
            0x1000_25b0 => AboutFoe,
            0x1000_2800 => Textures,
            0x1000_2860 => Aside,
            0x1000_2940 => Before,
            _ => return None,
        })
    }
}

/// The picture's turning into itself, dark at the end of its first half (kept by the frame's end callback 10002580).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ripple {
    left: i32,
    back: bool,
}

impl Ripple {
    const FRAMES: i32 = 0x32;

    /// A frame on: how light the picture is (of 0x80), how far it is turned, and whether it is over.
    fn step(&mut self) -> (i32, f32, bool) {
        if self.left > 0 {
            self.left -= 1;
        }
        let k = self.left as f32 / 50.0;
        if self.back {
            let light = (Self::FRAMES - self.left) * 0x80 / Self::FRAMES;
            return (light, (1.0 - k) * 0.0 + k * FRAC_PI_2, self.left == 0);
        }
        let light = (self.left << 7) / Self::FRAMES;
        if self.left == 0 {
            *self = Ripple { left: Self::FRAMES, back: true };
        }
        (light, (1.0 - k) * FRAC_PI_2 + k * 0.0, false)
    }
}

/// 10001480: where each of 33 × 33 points of the picture shows it, `turn` from 0 (as it is) to π/2.
fn rippled(turn: f32) -> Vec<[f32; 2]> {
    let sin = |v: f32| f64::from(v).sin() as f32;
    let strong = sin(turn);
    let mut points = Vec::with_capacity(33 * 33);
    let mut y = 0.0f32;
    for row in 0..33 {
        let down = sin(row as f32 * 0.03125 * PI);
        let turns = (1.0 - down) * 0.0 + down * 25.132_742;
        let part = (1.0 - down) * FRAC_PI_2 + down * FRAC_PI_4;
        let lean = sin(part) * part * strong;
        let mut x = 0.0f32;
        for _ in 0..33 {
            let across = sin(x * PI);
            let part = (1.0 - across) * 0.0 + across * FRAC_PI_4;
            let pull = sin(sin(part) * part * strong);
            let u = sin(sin(pull * turns * strong) * pull) * 0.4 * across + x;
            let u = if 0.0 > u { 0.0 } else { u.min(1.0) };
            let (e, f) = (sin(x), sin(lean));
            let g = ((1.0 - e) * -12.566_371 + e * 12.566_371) * f * strong;
            let v = sin(sin(g) * f) * 0.3 * down + y;
            let v = if 0.01 > v { 0.01 } else { v.min(0.8125) };
            points.push([u, v / 0.8125]);
            x += 0.03125;
        }
        y += 0.025_390_625;
    }
    points
}

#[derive(Debug, Clone, PartialEq)]
pub struct YojimboSummon {
    file: &'static YojimboFile,
    camera_script: Script,
    pub rig: CameraRig,
    motions: [MotionSeq; 4],
    held: [Held; 4],
    ground: [f32; 4],
    yaw: f32,
    /// Each part record's part.
    parts: [usize; 9],
    ripple: Option<Ripple>,
    /// The frames to the next petals of the ground.
    petals: Option<i32>,
    /// The frames the aeon has been fading in.
    shown: i32,
    ended: bool,
}

impl Effect {
    /// 10003de0 with 100018d0 and 10001e60; 0588's 10002c70 with 10001820 and 10001b70.
    pub(super) fn yojimbo_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = yojimbo_file(self.magic) else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &mut t.frame.targets;
        let aeon = f.attacker_handle;
        if file.summoner {
            f.slots.resize(2, 0xff);
            f.slots[1] = DOG_SLOT;
            f.handles[usize::from(DOG_SLOT)] = api.chr_handle(DOG_SLOT);
        }
        let first = if file.summoner { f.handle(0) } else { aeon };
        let p = api.chr_position(first);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(first));
        let mut held = [first, aeon, 0, 0].map(Held::new);
        for body in &mut held[if file.summoner { SUMMONER } else { AEON }..=AEON] {
            body.at = ground;
            body.turn = [0.0, yaw, 0.0];
            body.build(api, body.turn);
            api.set_org(body.handle, Some(body.matrix));
        }
        api.set_visible(f.attacker, 1, 1);
        if !f.actor && f.attacker < 0x20 {
            api.set_visible(f.attacker, 2, 0);
        } else {
            api.hide_effect(aeon, true);
        }
        let mut rig = CameraRig::start(api, f.actor);
        let mut seen = rot_y(&IDENTITY, yaw);
        seen[12..16].copy_from_slice(&ground);
        rig.set_local(seen);
        api.display_set(4);
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: file.scene, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(0x400));
        od.yojimbo = Some(Box::new(YojimboSummon {
            file,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig,
            motions: std::array::from_fn(|_| still.clone()),
            held,
            ground,
            yaw,
            parts: [usize::MAX; 9],
            ripple: None,
            petals: None,
            shown: 0,
            ended: false,
        }));
        t.frame.tasks.add(1, Job::YojimboScene);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::YojimboParts);
    }

    /// 10001730 (kind 1): both timelines; while the scene's goes on the bodies at their held places, the motions and
    /// the camera; after it everything is let go.
    pub(super) fn yojimbo_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.yojimbo.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.yojimbo.take() {
            if ended {
                s.ended = true;
                end = TaskEnd::Free;
                self.yojimbo_let_go(&mut s, t, &mut od, h);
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
                for body in s.held.iter().filter(|b| b.handle != 0) {
                    move_held(api, body.handle, body.matrix);
                }
            }
            od.yojimbo = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    /// 10001890 (kind 2): the parts; with none left and the scene over, the effect is done.
    pub(super) fn yojimbo_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let mut pool = od.sprites.take();
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| {
            let petals = match c {
                Callback::StaffPetals => true,
                Callback::StaffPlace => false,
                _ => return e.toolkit_callback(f, h, i, c),
            };
            let at = h.api.as_deref().map(|a| a.chr_point(a.weapon_handle(slot, 0), STAFF_POINT));
            let part = &mut f.parts[i];
            part.offset = at.unwrap_or(part.offset);
            // 10002450 once; 100022e0 for its first 0x78 frames.
            if !petals || part.frames > 0x78 {
                part.each_frame = None;
            }
            if petals && let Some(pool) = pool.as_mut() {
                e.staff_petal(pool, f.parts[i].offset, h);
            }
        });
        t.frame = frame;
        od.sprites = pool;
        let ended = od.yojimbo.as_ref().is_none_or(|s| s.ended);
        t.overdrive = Some(od);
        if none
            && ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 100022e0's sprite: a petal let fall from the staff.
    fn staff_petal(&mut self, pool: &mut SpritePool, at: [f32; 4], h: &mut Host) {
        let Some(i) = pool.take() else { return };
        let mut p = pool.sprites[i];
        p.shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        p.frame = -1;
        p.animating = true;
        p.frame_time = 0x200;
        p.position = at;
        p.velocity[0] = self.reel_random(h, f32::from_bits(0x3cf5_c28f));
        p.velocity[1] = self.reel_random(h, f32::from_bits(0x3d23_d70a)) + 0.1;
        p.velocity[2] = self.reel_random(h, f32::from_bits(0x3cf5_c28f));
        p.angle = 0.0;
        p.acceleration = [p.velocity[0] * -0.01, f32::from_bits(0x3b44_9ba6), p.velocity[2] * -0.01];
        p.damping = 1.0;
        p.scale = 0.1;
        p.life = 0x18;
        p.fade_frames = 0;
        (p.colour_to[0], p.colour_to[1], p.colour_to[3]) = (0x60, 0x60, 0x50);
        pool.sprites[i] = p;
    }

    /// 100031c0 (kind 1): the ground's petals again every hundred frames.
    pub(super) fn yojimbo_petals(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut s) = t.overdrive.as_mut().and_then(|od| od.yojimbo.take()) else { return TaskEnd::Free };
        let mut end = TaskEnd::Free;
        if let Some(left) = s.petals.as_mut() {
            end = TaskEnd::Keep;
            *left -= 1;
            if *left < 1 {
                *left = 100;
                let (at, yaw) = (s.ground, s.yaw);
                self.yojimbo_part(t, h, 1, 0.01, 0, at, yaw);
                self.yojimbo_part(t, h, 0, 0.02, 0, at, yaw);
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.yojimbo = Some(s);
        }
        end
    }

    /// 10003cf0 (kind 1): the aeon in from its eighth frame to its twentieth.
    pub(super) fn yojimbo_fade_in(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.yojimbo.as_mut()) else { return TaskEnd::Free };
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        let aeon = s.held[AEON].handle;
        let to = if s.shown > 7 { (s.shown - 7) as f32 / 13.0 } else { 0.0 };
        s.shown += 1;
        let on = s.shown < 0x14;
        api.chr_transparency(aeon, if on { to } else { 1.0 }, 0);
        if on { TaskEnd::Keep } else { TaskEnd::Free }
    }

    /// 10002580, the frame's end callback of 100028c0: the picture turned.
    pub(super) fn yojimbo_ripple(&mut self, od: &mut OverdriveState) {
        let Some(s) = od.yojimbo.as_mut() else { return };
        let Some(ripple) = s.ripple.as_mut() else { return };
        let (light, turn, over) = ripple.step();
        if over {
            s.ripple = None;
            od.finals.retain(|&f| f != Final::Ripple);
        }
        self.render.push(RenderCall::Ripple(Box::new(RippleDraw {
            object: RippleDraw::YOJIMBO,
            points: rippled(turn),
            light: light as f32 * 0.007_812_5,
        })));
    }

    /// 10001ef0 / 10001c00: the blossoms gone, the others where they stand on their own again, shown, their motions
    /// ended; the focus as it was; the parts, the sprites and the picture's entry gone.
    fn yojimbo_let_go(
        &mut self,
        s: &mut YojimboSummon,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) {
        let f = &t.frame.targets;
        let first = f.slots.first().copied().unwrap_or(0xff);
        let aeon = f.attacker;
        let slotted = |slot: u8| !f.actor && slot < 0x20;
        if let Some(api) = h.api.as_deref_mut() {
            let blossoms = std::mem::take(&mut s.held[PETALS].handle);
            if blossoms != 0 {
                api.free_effect_body(blossoms);
            }
            let all = [(SUMMONER, first), (AEON, aeon), (DOG, DOG_SLOT)];
            for &(k, slot) in if s.file.summoner { &all[..] } else { &all[AEON..=AEON] } {
                let handle = s.held[k].handle;
                if handle == 0 {
                    continue;
                }
                if slotted(slot) {
                    let p = api.chr_position(handle);
                    api.set_place(slot, [p[0], p[1], p[2], 1.0]);
                }
                api.set_org(handle, None);
                if k != DOG && !s.motions[k].done {
                    api.end_motion(slot, 0);
                }
                s.motions[k].done = true;
            }
            if s.file.summoner {
                if slotted(first) {
                    api.set_visible(first, 2, 1);
                } else {
                    api.hide_effect(s.held[SUMMONER].handle, false);
                }
            } else {
                show_summoner(api, aeon, 1);
            }
            let monster = (0x14..0x1c).contains(&aeon);
            for other in api.battle_list(if monster { 9 } else { 0xb }) {
                api.set_visible(other, 2, 1);
            }
            if slotted(aeon) {
                api.set_visible(aeon, 2, 1);
            } else {
                api.hide_effect(s.held[AEON].handle, false);
            }
            if !s.file.summoner {
                api.set_visible(aeon + 1, 1, 1);
            }
            api.set_focus(0, 0);
            api.set_focus(1, 0);
        }
        while let Some(&i) = t.frame.order.first() {
            self.free_sdk_part(&mut t.frame, h, i);
        }
        if let Some(pool) = od.sprites.as_ref() {
            self.release_sprite_pool(pool);
        }
        self.render.push(RenderCall::Destroy { object: RippleDraw::YOJIMBO, ref_index: 0 });
    }

    /// Part record `record` (10007950) from `delay` frames on, turned as the bodies are.
    #[allow(clippy::too_many_arguments)]
    fn yojimbo_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        record: u32,
        scale: f32,
        delay: i32,
        at: [f32; 4],
        yaw: f32,
    ) -> usize {
        let mut p = self.start_sdk_part(h, record, scale, 0, None);
        p.delay = delay;
        p.offset = at;
        p.turn[1] = yaw;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        i
    }

    /// One of the functions its timelines call.
    pub(super) fn yojimbo_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: YojimboStep,
    ) {
        let Some(mut s) = od.yojimbo.take() else { return };
        let (ground, yaw) = (s.ground, s.yaw);
        match step {
            // (The body's model is read as it is made.)
            YojimboStep::Load => log::trace!("effect {}: model {BLOSSOMS:#x} asked for", self.magic),
            YojimboStep::Body => {
                let f = &mut t.frame.targets;
                if let Some(api) = h.api.as_deref_mut() {
                    let handle = api.effect_body(BLOSSOMS);
                    let n = if s.file.summoner { 2 } else { 1 };
                    f.slots.resize(n + 1, 0xff);
                    f.slots[n] = 0x20;
                    f.own.push((0x20, handle));
                    s.held[PETALS].handle = handle;
                    api.hide_effect(handle, true);
                }
            }
            YojimboStep::Begin => {
                Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
                if s.file.summoner {
                    self.add_light(t, 1.0, 0.5, 0x1e, 0);
                }
            }
            YojimboStep::ShortBegin => {
                Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
                self.add_light(t, 1.0, 0.3, 1, 0);
                let mut white = fade([0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 0, 0x14, 0);
                white.blend = 0x44;
                add_fade(t, od, white);
            }
            YojimboStep::Staff => {
                self.yojimbo_part(t, h, 4, f32::from_bits(0x3c44_9ba6), 0, lifted(ground, 0.7), yaw);
                for (record, each) in [(3, Callback::StaffPetals), (2, Callback::StaffPlace)] {
                    let i = self.yojimbo_part(t, h, record, 0.045, 0x3a, [0.0, 0.0, 0.0, 1.0], yaw);
                    t.frame.parts[i].each_frame = Some(each);
                }
            }
            YojimboStep::Burst => {
                let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                let at = h.api.as_deref().map(|a| a.chr_point(a.weapon_handle(slot, 0), STAFF_POINT));
                self.yojimbo_part(t, h, 6, 0.0075, 0, at.unwrap_or(ground), yaw);
            }
            YojimboStep::Ripple => {
                s.ripple = Some(Ripple { left: Ripple::FRAMES, back: false });
                od.finals.push(Final::Ripple);
            }
            YojimboStep::Sky => {
                let i = self.yojimbo_part(t, h, 8, 0.01, 0, lifted(ground, 30.0), yaw);
                t.frame.parts[i].turn[0] = -FRAC_PI_2;
                s.parts[8] = i;
                let mut dark = fade([0; 4], [0, 0, 0, 0x40], 0x82, 0x14, 0);
                dark.blend = 0x44;
                add_fade(t, od, dark);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_back_colour([0, 0, 0, 0x80]);
                }
            }
            YojimboStep::SkyPetals => {
                let high = lifted(ground, SKY_HEIGHT);
                s.parts[1] = self.yojimbo_part(t, h, 1, 0.01, 0, high, yaw);
                s.parts[0] = self.yojimbo_part(t, h, 0, 0.02, 0, high, yaw);
                if s.file.summoner {
                    // (10002a60, its objects' own function: the lights of the copy nothing draws, [`YojimboStep::Lit`].)
                    s.parts[7] =
                        self.yojimbo_part(t, h, 7, 0.005, 0x50, lifted(ground, -10.0 + SKY_HEIGHT), yaw);
                }
            }
            YojimboStep::Ground => {
                self.add_light(t, 0.0, 0.3, if s.file.summoner { 0x4b } else { 1 }, 0);
                if let Some(light) = t.lights.last_mut() {
                    light.from[3] = 0.0;
                    light.to[3] = 1.0;
                }
                self.free_sdk_part(&mut t.frame, h, s.parts[8]);
                for k in [0, 1] {
                    t.frame.parts[s.parts[k]].offset[1] = ground[1];
                }
                if s.file.summoner {
                    t.frame.parts[s.parts[7]].offset[1] += SKY_HEIGHT;
                }
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_back_colour(t.kept.back);
                }
            }
            YojimboStep::MorePetals => {
                s.petals = Some(1);
                t.frame.tasks.add(1, Job::YojimboPetals);
            }
            YojimboStep::NoMorePetals => s.petals = None,
            // 10002ea0 draws the PS2 copy of a model (0x8dc) at 1027f7b0, which no function of the file ever takes: it has
            // no parts, and nothing is drawn.
            YojimboStep::Lit | YojimboStep::LitOff | YojimboStep::Textures => {}
            YojimboStep::Dog => {
                if let Some(api) = h.api.as_deref_mut() {
                    let up = if api.battle_label() == 0x18b_0046 { f32::from_bits(0x3fd3_3333) } else { 0.0 };
                    s.held[SUMMONER].at = beside(s.held[SUMMONER].at, yaw, [-20.0, up, -50.0]);
                    let (turn, at) = (s.held[SUMMONER].turn, s.held[SUMMONER].at);
                    let dog = &mut s.held[DOG];
                    dog.handle = t.frame.targets.handle(1);
                    (dog.turn, dog.at) = (turn, at);
                    dog.build(api, turn);
                    api.set_org(dog.handle, Some(dog.matrix));
                }
            }
            YojimboStep::About | YojimboStep::AboutFoe => {
                if let Some(api) = h.api.as_deref_mut() {
                    let (turn, at) = (s.held[AEON].turn, s.held[AEON].at);
                    let petals = &mut s.held[PETALS];
                    (petals.turn, petals.at) = (turn, at);
                    petals.build(api, turn);
                    if step == YojimboStep::AboutFoe {
                        petals.at[1] -= 5.0;
                    }
                    api.set_org(petals.handle, Some(petals.matrix));
                    api.hide_effect(petals.handle, false);
                }
            }
            YojimboStep::FadeIn => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.chr_transparency(s.held[AEON].handle, 0.0, 0);
                }
                t.frame.tasks.add(1, Job::YojimboFadeIn);
            }
            YojimboStep::Aside => s.held[AEON].at = beside(s.held[AEON].at, yaw, [-20.0, 0.0, -10.0]),
            YojimboStep::Before => {
                s.held[AEON].at = beside(ground, yaw, [-20.0, 0.0, -20.0]);
                let mut dark = fade([0; 4], [0, 0, 0, 0x80], 0x96, 0xb, 0);
                dark.blend = 0x44;
                add_fade(t, od, dark);
                let up = s.held[AEON].at[1] - 10.0;
                let petals = &mut s.held[PETALS];
                petals.matrix[..12].iter_mut().for_each(|v| *v *= 0.7);
                petals.at[1] = up;
                add_blur(&mut t.frame, od, [0, 0x32, 100, 0x9e]);
            }
            YojimboStep::Higher => s.held[PETALS].at[1] -= 5.0,
        }
        od.yojimbo = Some(s);
    }
}

impl OverdriveState {
    /// Yojimbo's timelines' motion opcodes: one of the four sequences.
    pub(super) fn yojimbo_motions(&mut self, sequence: u32, m: MotionSeq) {
        let Some(s) = self.yojimbo.as_mut() else { return };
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
        super::super::overdrives::short_file_loads(600, SHORT.scene, SHORT.camera, &[0, 1], |f| {
            YojimboStep::of_short(f).is_some()
        });
    }

    #[test]
    fn the_picture_turns_and_comes_back() {
        // Not turned, every point shows itself (but the first row, kept a little below the edge).
        let still = rippled(0.0);
        assert_eq!(still.len(), 33 * 33);
        assert_eq!(still[33 * 4 + 7], [7.0 / 32.0, 4.0 / 32.0]);
        assert!(rippled(1.0).iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        assert!(rippled(1.0) != still);
        let mut r = Ripple { left: Ripple::FRAMES, back: false };
        let mut lights = Vec::new();
        while let (light, _, false) = r.step() {
            lights.push(light);
        }
        assert_eq!((lights.len(), lights[0], lights[49], lights[98]), (99, 125, 0, 125));
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, of) in [(430, YojimboStep::of as fn(u32) -> _), (588, YojimboStep::of_foe)] {
            let file = yojimbo_file(magic).unwrap();
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!([0, 1, 8].iter().all(|k| e.space.u32(list + 4 * k) != 0), "{magic}");
            // Every function of both timelines is known.
            for (script, words) in [(file.scene, 0xec), (file.camera, 0x144)] {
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
