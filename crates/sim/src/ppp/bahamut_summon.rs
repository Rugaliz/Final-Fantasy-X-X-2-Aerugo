//! Bahamut's summoning (0168): the summoner's beam to the sky, Bahamut turning in the dark over the circle, his fall and dive
//! through it, his rise out of the light and his descent, the stone wheel let go under him. Two timelines run together as in
//! Ifrit's ([`super::ifrit_summon`]). The attacker is the aeon, the first target its summoner. The entrance of Belgemine's
//! Bahamut (0587) is the same from the dark on, without a summoner; the short summoning (0599) from the wheel on.
//! Decompiles: work/decomp/magic0168, magic0587 and magic0599.

use super::battle_magic::{Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host};
use super::hellfire::{add_blur, add_fade, fade};
use super::overdrives::{MotionSeq, OverdriveState, Shake, Trail, move_held, turned, turned_by, wrap};
use super::sdk::TaskEnd;
use super::shiva_summon::{Held, beside, lifted};
use super::sins_pull::{About, Zoom};
use super::timeline::{Script, ScriptState};
use crate::chr::elements::{IDENTITY, mul, rot_y};
use std::f32::consts::{FRAC_PI_2, PI};

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct BahamutFile {
    /// Its streams, pad shakes and later textures (its particles and sounds lie in another OEF2 file).
    pub sounds: u32,
    scene: u32,
    camera: u32,
    /// The motion sequences of the summoner and the aeon.
    sequences: [u32; 2],
    /// The elements of the aeon the trails follow.
    elements: u32,
    /// The streams cued at its start.
    pub streams: u32,
    /// Heights of its last pictures that some battlefields change: three 5 lower, one 2 lower, one −0.8.
    views: Option<([u32; 3], u32, u32)>,
    /// With a summoner, the first target; else the aeon comes alone.
    summoner: bool,
}

const SUMMONED: BahamutFile = BahamutFile {
    sounds: 0x1000_d650,
    scene: 0x1000_c160,
    camera: 0x1000_c3d8,
    sequences: [0x101d_3be8, 0x101d_3bc4],
    elements: 0x1000_c8a4,
    streams: 2,
    views: Some(([0x1000_c878, 0x1000_c86c, 0x1000_c860], 0x1000_c3d0, 0x1000_c83c)),
    summoner: true,
};
const FOE: BahamutFile = BahamutFile {
    sounds: 0x1000_c730,
    scene: 0x1000_b140,
    camera: 0x1000_b380,
    sequences: [0, 0x101d_2b60],
    elements: 0x1000_b7d8,
    streams: 2,
    views: None,
    summoner: false,
};
const SHORT: BahamutFile = BahamutFile {
    sounds: 0x1000_b2f0,
    scene: 0x1000_a210,
    camera: 0x1000_a318,
    sequences: [0x100e_9710, 0x100e_96ec],
    elements: 0x1000_a4e8,
    streams: 1,
    views: Some(([0x1000_a4c8, 0x1000_a4bc, 0x1000_a4b0], 0x1000_a43c, 0x1000_a490)),
    summoner: true,
};

pub(super) fn bahamut_file(magic: u32) -> Option<&'static BahamutFile> {
    match magic {
        168 => Some(&SUMMONED),
        587 => Some(&FOE),
        599 => Some(&SHORT),
        _ => None,
    }
}

const SUMMONER: usize = 0;
const AEON: usize = 1;

/// A trail's places, its sprites, and how far apart the render entries of two trails are.
const RING: usize = 0x80;
const TRAIL: i32 = 0x96;
const ENTRIES: u32 = 0x1_0000;
/// How strong a trail is at most.
const SHOWN: u8 = 0x18;
/// The map's group hidden while the aeon comes (its sky's).
const SKY: u32 = 4;

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BahamutStep {
    /// The shadows and the characters' own effects off (10002370); the white-outs (100023a0).
    Begin,
    WhiteOuts,
    /// 0599's trails, from the start (10006e70).
    ShortTrails,
    /// The background's colour on its way to the registers' (10002550).
    Background,
    /// The aeon in the dark over the circle (100026f0), turning towards it (10002c70, each frame).
    Dark,
    Turning,
    /// The circle's light (10002f40); the aeon out of the ground (10002fb0), up (100033a0) and slowing (100033c0).
    Light,
    Out,
    Up,
    Slowing,
    /// The trails let go (10003400); the two lights shrinking away (10003410, until done).
    TrailsOff,
    Shrink,
    /// The aeon over the sky, unseen (10003500), seen (10003670), coming down (100036c0, each frame).
    Sky,
    Seen,
    Fall,
    /// The wheel and the aeon over it (10003930), both down slowly (10003e90, each frame).
    Wheel,
    Descent,
    /// The background back (10004230), the colours too (10004330); the landing (100043d0).
    BackgroundBack,
    ColoursBack,
    Landing,
}

impl BahamutStep {
    /// 0168's.
    pub(super) fn of(addr: u32) -> Option<BahamutStep> {
        use BahamutStep::*;
        Some(match addr {
            0x1000_2370 => Begin,
            0x1000_23a0 => WhiteOuts,
            0x1000_2550 => Background,
            0x1000_26f0 => Dark,
            0x1000_2c70 => Turning,
            0x1000_2f40 => Light,
            0x1000_2fb0 => Out,
            0x1000_33a0 => Up,
            0x1000_33c0 => Slowing,
            0x1000_3400 => TrailsOff,
            0x1000_3410 => Shrink,
            0x1000_3500 => Sky,
            0x1000_3670 => Seen,
            0x1000_36c0 => Fall,
            0x1000_3930 => Wheel,
            0x1000_3e90 => Descent,
            0x1000_4230 => BackgroundBack,
            0x1000_4330 => ColoursBack,
            0x1000_43d0 => Landing,
            _ => return None,
        })
    }

    /// 0599's.
    pub(super) fn of_short(addr: u32) -> Option<BahamutStep> {
        use BahamutStep::*;
        Some(match addr {
            0x1000_6e40 => Begin,
            0x1000_6e70 => ShortTrails,
            0x1000_7050 => Background,
            0x1000_71c0 => Wheel,
            0x1000_7720 => Descent,
            0x1000_7ac0 => BackgroundBack,
            0x1000_7bc0 => ColoursBack,
            0x1000_7c60 => Landing,
            0x1000_7110 => TrailsOff,
            _ => return None,
        })
    }

    /// 0587's.
    pub(super) fn of_foe(addr: u32) -> Option<BahamutStep> {
        use BahamutStep::*;
        Some(match addr {
            0x1000_22b0 => WhiteOuts,
            0x1000_2380 => Background,
            0x1000_2520 => Dark,
            0x1000_29b0 => Turning,
            0x1000_2b50 => Light,
            0x1000_2bc0 => Out,
            0x1000_2ec0 => Up,
            0x1000_2ee0 => Slowing,
            0x1000_2f20 => TrailsOff,
            0x1000_2f40 => Shrink,
            0x1000_3030 => Sky,
            0x1000_31a0 => Seen,
            0x1000_31f0 => Fall,
            0x1000_32f0 => Wheel,
            0x1000_3770 => Descent,
            0x1000_3a20 => BackgroundBack,
            0x1000_3af0 => ColoursBack,
            0x1000_3b20 => Landing,
            _ => return None,
        })
    }
}

/// The background's colour on its way.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Background {
    now: [i32; 3],
    from: [i32; 3],
    to: [i32; 3],
    frames: i32,
    left: i32,
}

impl Background {
    fn go(&mut self, to: [i32; 3], frames: i32) {
        *self = Background { now: self.now, from: self.now, to, frames, left: frames };
    }

    /// 10001e60: a frame on; the colour now.
    fn step(&mut self) -> [i32; 4] {
        if self.left > 0 {
            self.left -= 1;
        }
        for k in 0..3 {
            self.now[k] =
                ((self.frames - self.left) * self.to[k] + self.from[k] * self.left) / self.frames.max(1);
        }
        [self.now[0], self.now[1], self.now[2], 0x80]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BahamutSummon {
    file: &'static BahamutFile,
    camera_script: Script,
    pub rig: CameraRig,
    motions: [MotionSeq; 2],
    held: [Held; 2],
    ground: [f32; 4],
    yaw: f32,
    /// Each part record's part.
    parts: [usize; 8],
    background: Background,
    /// The trails, there while they are drawn; strong or fading.
    trails: Option<Vec<Trail>>,
    trails_shown: bool,
    /// The aeon's way a frame and where it has come to, the turn added on (in the dark).
    step: [f32; 3],
    place: [f32; 3],
    spin: f32,
    /// The dark's part's way a frame.
    part_step: [f32; 3],
    /// How fast the aeon moves or turns, and how much slower every frame.
    speed: f32,
    slowing: f32,
    /// The frames to the light under the wheel's next place.
    light: i32,
    ended: bool,
}

impl Effect {
    /// 10004840 with 10001620 and 10001c30; 0587's 10003db0 with 100015d0 and 10001890.
    pub(super) fn bahamut_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = bahamut_file(self.magic) else { return };
        let f = t.frame.targets.clone();
        let aeon = f.attacker_handle;
        let first = if file.summoner { f.handle(0) } else { aeon };
        if !file.summoner {
            self.bahamut_quiet(h, true);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(first);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(first));
        let mut held = [first, aeon].map(Held::new);
        for body in held.iter_mut().skip(usize::from(!file.summoner)) {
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
        if let Some((lower, less, last)) = file.views {
            // Some battlefields' last pictures are moved.
            let label = api.battle_label();
            let mut by = |at: u32, d: f32| {
                let v = self.space.f32(at) - d;
                self.space.set_f32(at, v);
            };
            match label {
                0x209_0000 | 0x209_0046 => lower.into_iter().for_each(|at| by(at, 5.0)),
                0x205_0000 => by(less, 2.0),
                _ => {}
            }
            if label >> 16 == 0xdc {
                self.space.set_f32(last, -0.8);
            }
        }
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: file.scene, ..Script::default() };
        od.bahamut = Some(Box::new(BahamutSummon {
            file,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig,
            motions: [still.clone(), still],
            held,
            ground,
            yaw,
            parts: [usize::MAX; 8],
            background: Background { now: [0; 3], from: [0; 3], to: [0; 3], frames: 1, left: 1 },
            trails: None,
            trails_shown: false,
            step: [0.0; 3],
            place: [0.0; 3],
            spin: 0.0,
            part_step: [0.0; 3],
            speed: 0.0,
            slowing: 0.0,
            light: 0,
            ended: false,
        }));
        t.frame.tasks.add(1, Job::BahamutScene);
        t.frame.tasks.add(2, Job::BahamutParts);
    }

    /// 100014e0 (kind 1): both timelines; while the scene's goes on the bodies at their held places, the motions, the
    /// background and the camera; after it everything is let go.
    pub(super) fn bahamut_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.bahamut.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.bahamut.take() {
            if ended {
                s.ended = true;
                end = TaskEnd::Free;
                self.bahamut_let_go(&mut s, t, h);
            } else {
                for body in &mut s.held {
                    body.matrix[12..16].copy_from_slice(&body.at);
                }
                for m in &mut s.motions {
                    self.step_motion_list(t, m, h);
                }
                let colour = s.background.step();
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_back_colour(colour);
                }
                self.rig_step(&mut s.rig, h);
            }
            // (The engine reads the matrices where they are.)
            if let Some(api) = h.api.as_deref_mut() {
                for body in s.held.iter().skip(usize::from(!s.file.summoner)) {
                    move_held(api, body.handle, body.matrix);
                }
            }
            od.bahamut = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    /// 100015e0 (kind 2): the parts; with none left and the scene over, the effect is done.
    pub(super) fn bahamut_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let ended = t.overdrive.as_ref().and_then(|od| od.bahamut.as_ref()).is_none_or(|s| s.ended);
        if none
            && ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 0x8e0 and 0x8d8 (10002370; 0587's in its set-up): the bodies' shadows and the characters' own effects off, or on
    /// again. (0x8fc and 0x8f8, the ET machine's flag [11a006e] bit 1: nothing ported reads it.)
    fn bahamut_quiet(&self, h: &mut Host, quiet: bool) {
        if let Some(m) = h.et.as_deref_mut() {
            m.shadow_switch_set(!quiet);
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.pause_effects(!quiet);
        }
    }

    /// The aeon's strength (0x874 / 0x98) to `to` over `frames`.
    fn bahamut_shown(t: &Toolkit, h: &mut Host, to: f32, frames: i32) {
        let f = &t.frame.targets;
        let Some(api) = h.api.as_deref_mut() else { return };
        if !f.actor && f.attacker < 0x20 {
            api.shade(f.attacker, to.to_bits() as i32, frames);
        } else {
            api.chr_transparency(f.attacker_handle, to, frames);
        }
    }

    /// 10001cc0 / 10001920.
    fn bahamut_let_go(&mut self, s: &mut BahamutSummon, t: &Toolkit, h: &mut Host) {
        let f = &t.frame.targets;
        let aeon = f.attacker_handle;
        if let Some(api) = h.api.as_deref_mut() {
            api.chr_bit13(aeon, false);
            if f.attacker < 0x20 {
                api.shadow_part(f.attacker, 0xff);
            }
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.status_release(aeon);
        }
        Self::bahamut_shown(t, h, 1.0, 1);
        self.bahamut_quiet(h, false);
        if let Some(m) = h.et.as_deref_mut() {
            m.bind_effects_on(aeon);
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(1);
        }
        for (n, trail) in s.trails.take().into_iter().flatten().enumerate() {
            for i in 0..TRAIL as u32 {
                let index = n as u32 * ENTRIES + i;
                self.render.push(super::RenderCall::SpriteRelease { index, shape: trail.shape });
            }
        }
    }

    /// Part record `record` (10008840) from `delay` frames on, turned as the bodies are.
    #[allow(clippy::too_many_arguments)]
    fn bahamut_part(
        &mut self,
        t: &mut Toolkit,
        s: &mut BahamutSummon,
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

    /// The four trails anew, their sprites `spacing` apart.
    fn bahamut_trails(&self, s: &mut BahamutSummon, spacing: f32) {
        let shape = self.space.u32(self.space.u32(self.group + 0x18) + 0x20);
        let trail = Trail {
            shape,
            animating: true,
            frame: -1,
            frame_time: 0x200,
            places: vec![[0.0; 4]; RING],
            known: 0,
            colour_from: [0x80, 0x80, 0x80, SHOWN],
            colour_to: [0; 4],
            width_from: 1.0,
            width_to: 1.0,
            spacing,
            head: 0,
            count: TRAIL,
        };
        s.trails = Some(vec![trail; 4]);
    }

    /// 10002610 (kind 0): a trail from each of the aeon's four elements, fading once let go.
    pub(super) fn bahamut_trails_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut s) = t.overdrive.as_mut().and_then(|od| od.bahamut.take()) else { return TaskEnd::Free };
        let mut end = TaskEnd::Free;
        if let Some(mut trails) = s.trails.take() {
            end = TaskEnd::Keep;
            for (n, trail) in trails.iter_mut().enumerate() {
                let element = self.space.u32(s.file.elements + 4 * n as u32);
                let at = h.api.as_deref().and_then(|a| a.element_place(s.held[AEON].handle, element));
                let Some(p) = at else {
                    log::error!(
                        "GAP: effect {}: element {element} of the aeon is not placed yet",
                        self.magic
                    );
                    continue;
                };
                if !s.trails_shown {
                    trail.colour_from[3] = trail.colour_from[3].saturating_sub(1);
                }
                self.draw_trail_back(trail, 0.3, n as u32 * ENTRIES, 0x0080_0000, [p[0], p[1], p[2], 1.0], h);
            }
            s.trails = Some(trails);
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.bahamut = Some(s);
        }
        end
    }

    /// One of the functions its timelines call.
    pub(super) fn bahamut_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: BahamutStep,
    ) {
        let Some(mut s) = od.bahamut.take() else { return };
        let (ground, yaw) = (s.ground, s.yaw);
        let rebuild = |s: &mut BahamutSummon, h: &Host| {
            if let Some(api) = h.api.as_deref() {
                let body = &mut s.held[AEON];
                body.build(api, body.turn);
            }
        };
        match step {
            BahamutStep::Begin => self.bahamut_quiet(h, true),
            BahamutStep::WhiteOuts => {
                Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
                let (clear, white) = ([0xff, 0xff, 0xff, 0], [0xff, 0xff, 0xff, 0x80]);
                if s.file.summoner {
                    add_fade(t, od, fade(clear, white, 0x5a, 0x14, 0));
                    add_fade(t, od, fade(white, clear, 0x6e, 0x28, 0));
                    od.zoom = Some(Zoom {
                        colour: [0x80, 0x80, 0x80, 0x50],
                        curve: [0.01, 0.04, 0.02],
                        frames: 0x6e,
                        left: 0x6e,
                        fades: 8,
                        delay: 0,
                        size: [0; 2],
                        about: Some(About::Element(s.held[SUMMONER].handle, 0x80)),
                    });
                    t.frame.tasks.add(0, Job::PullZoom);
                } else {
                    add_fade(t, od, fade(white, clear, 0, 0x28, 0));
                }
            }
            BahamutStep::ShortTrails => {
                // (The file fills in a fade out of white here as well, and never starts it.)
                Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
                self.bahamut_trails(&mut s, 4.0);
                s.trails_shown = true;
                t.frame.tasks.add(0, Job::BahamutTrails);
            }
            BahamutStep::Background => {
                let [r, g, b, frames] = std::array::from_fn(|k| od.script.registers[k] as i32);
                s.background.go([r, g, b], frames);
            }
            BahamutStep::Dark => {
                let away = turned_by(yaw, [0.0, 0.0, 3700.0, 1.0]);
                self.bahamut_part(t, &mut s, h, 5, 4.2, 0, beside(ground, yaw, [0.0, 0.0, 3700.0]));
                s.part_step = [away[0] / 110.0, 0.0, away[2] / 110.0];
                let turn = s.held[AEON].turn;
                s.held[AEON].turn = [wrap(turn[0] - FRAC_PI_2), turn[1], wrap(turn[2] + PI)];
                rebuild(&mut s, h);
                let way = turned_by(yaw, [50.0, 0.0, -1200.0, 1.0]);
                let at = beside(ground, yaw, [50.0, 0.0, -1200.0]);
                s.held[AEON].at = at;
                let side = turned_by(yaw, [10.0, 0.0, 0.0, 1.0]);
                s.place = [at[0] + side[0], at[1], at[2] + side[2]];
                s.step = [way[0] / 100.0, 0.0, way[2] / 100.0];
                s.spin = way[1];
                if let Some(api) = h.api.as_deref_mut() {
                    api.shade_rgb(s.held[AEON].handle, [0.5; 3], 1);
                }
                let first = s.trails.is_none();
                self.bahamut_trails(&mut s, 4.0);
                s.trails_shown = true;
                if first {
                    t.frame.tasks.add(0, Job::BahamutTrails);
                }
            }
            BahamutStep::Turning => {
                s.place[0] -= s.step[0];
                s.place[2] -= s.step[2];
                s.held[AEON].at[0] = self.reel_random(h, 0.1) + s.place[0];
                s.held[AEON].at[2] = s.place[2] + self.reel_random(h, 0.1);
                rebuild(&mut s, h);
                s.spin = wrap(s.spin + f32::from_bits(0x3d80_adfd));
                let spun = mul(&s.held[AEON].matrix, &rot_y(&IDENTITY, s.spin));
                s.held[AEON].matrix = spun;
                let part = &mut t.frame.parts[s.parts[5]];
                let grey = part.part.colour[2].wrapping_sub(0x11);
                part.part.colour[..3].fill(grey);
                part.offset[0] -= s.part_step[0];
                part.offset[2] -= s.part_step[2];
            }
            BahamutStep::Light => {
                self.bahamut_part(t, &mut s, h, 4, 0.8, 0, ground);
            }
            BahamutStep::Out => {
                self.free_sdk_part(&mut t.frame, h, s.parts[5]);
                self.bahamut_part(t, &mut s, h, 3, 0.8, 0, ground);
                (s.speed, s.slowing) = (15.0, 0.75);
                s.held[AEON].turn = [0.0, yaw, 0.0];
                s.held[AEON].at = lifted(ground, -100.0);
                rebuild(&mut s, h);
                self.bahamut_trails(&mut s, 4.0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.shade_rgb(s.held[AEON].handle, [1.0; 3], 1);
                }
                add_blur(&mut t.frame, od, [0, 0x50, 0, 0x2d]);
            }
            BahamutStep::Up => s.held[AEON].at[1] -= 15.0,
            BahamutStep::Slowing => {
                s.speed -= s.slowing;
                s.held[AEON].at[1] -= s.speed;
            }
            BahamutStep::TrailsOff => s.trails_shown = false,
            BahamutStep::Shrink => {
                let left = od.script.registers[0].wrapping_sub(1);
                if left != 0 {
                    od.script.registers[0] = left;
                    let grey = (left as i32).wrapping_mul(0x1000) / 10;
                    for k in [3, 4] {
                        t.frame.parts[s.parts[k]].part.colour[..3].fill(grey as u16);
                    }
                } else {
                    for k in [3, 4] {
                        self.free_sdk_part(&mut t.frame, h, s.parts[k]);
                    }
                    od.script.state = ScriptState::Running;
                }
            }
            BahamutStep::Sky => {
                let at = lifted(ground, 200.0);
                self.bahamut_part(t, &mut s, h, 1, 0.25, 0, at);
                s.held[AEON].at = lifted(at, 260.0);
                Self::bahamut_shown(t, h, 0.0, 1);
                s.held[AEON].turn[1] = wrap(yaw + f32::from_bits(0x3f20_d97c));
                (s.speed, s.slowing) = (f32::from_bits(0x3e20_d97c), f32::from_bits(0x3b4d_e32e));
                s.trails_shown = true;
            }
            BahamutStep::Seen => {
                let f = &t.frame.targets;
                if let Some(api) = h.api.as_deref_mut() {
                    if !f.actor && f.attacker < 0x20 {
                        api.shade(f.attacker, 1.0f32.to_bits() as i32, 10);
                    }
                    api.chr_transparency(f.attacker_handle, 1.0, 10);
                }
            }
            BahamutStep::Fall => {
                s.speed -= s.slowing;
                s.held[AEON].turn[1] = wrap(s.held[AEON].turn[1] + s.speed);
                rebuild(&mut s, h);
                s.held[AEON].at[1] += 15.0;
                for trail in s.trails.iter_mut().flatten().filter(|t| t.colour_from[3] < SHOWN) {
                    trail.colour_from[3] += 1;
                }
            }
            BahamutStep::Wheel => {
                self.bahamut_trails(&mut s, 2.0);
                s.trails_shown = true;
                self.free_sdk_part(&mut t.frame, h, s.parts[1]);
                let i = self.bahamut_part(t, &mut s, h, 6, 0.3, 0, lifted(ground, 850.0));
                t.frame.parts[i].part.place[9] *= 1.5;
                self.bahamut_part(t, &mut s, h, 7, 0.075, 0, lifted(ground, 1070.0));
                s.held[AEON].at[1] = ground[1] - 1100.0;
                s.held[AEON].turn[1] = wrap(yaw + f32::from_bits(0x4034_f4ab));
                rebuild(&mut s, h);
                // (The PS2's lights on it, 10003890: a packet nothing in the remaster draws; only their draws of the
                // random stream are left.)
                s.light = 1;
            }
            BahamutStep::Descent => {
                let down = f32::from_bits(0x4105_5555);
                s.held[AEON].turn[1] = wrap(s.held[AEON].turn[1] + f32::from_bits(0x3d00_adfd));
                rebuild(&mut s, h);
                for k in [6, 7] {
                    t.frame.parts[s.parts[k]].offset[1] += down;
                }
                s.held[AEON].at[1] += down;
                s.light -= 1;
                if s.light == 0 {
                    self.reel_random(h, PI);
                    self.reel_unit(h, 10.0);
                    s.light = 0x28;
                }
                let focus = [h.crt.rand(), h.crt.rand()].map(|v| v & 0x7fff);
                Self::shiva_focus(h, focus);
            }
            BahamutStep::BackgroundBack => {
                let back = t.kept.back;
                s.background.go([back[0], back[1], back[2]], 0x14);
                self.add_light(t, 0.0, 1.0, 0x14, 0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_map_groups(api.map_groups() & !SKY);
                }
            }
            BahamutStep::ColoursBack => {
                if s.file.summoner
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.set_colour_mul([1.0; 4]);
                    api.set_fog_limit(api.fog_limit());
                }
            }
            BahamutStep::Landing => self.bahamut_landing(t, od, &mut s, h),
        }
        od.bahamut = Some(s);
    }

    /// 100043d0: the wheel gone, the summoner behind the place, the aeon on the ground; the dust and the circle to
    /// come, the blur and the shake with them, the map whole again.
    fn bahamut_landing(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        s: &mut BahamutSummon,
        h: &mut Host,
    ) {
        Self::shiva_focus(h, [0x1_0000, 0x2_0000]);
        for k in [6, 7] {
            self.free_sdk_part(&mut t.frame, h, s.parts[k]);
        }
        let (ground, yaw) = (s.ground, s.yaw);
        s.held[AEON].turn[1] = yaw;
        s.held[AEON].at[1] = ground[1];
        if let Some(api) = h.api.as_deref() {
            if s.file.summoner {
                let up = if api.battle_label() == 0x18b_0046 { 1.8 } else { 0.0 };
                s.held[SUMMONER].at = beside(s.held[SUMMONER].at, yaw, [0.0, up, -50.0]);
            }
            let body = &mut s.held[AEON];
            body.build(api, body.turn);
        }
        self.bahamut_part(t, s, h, 2, 0.15, 0x15, lifted(ground, 120.0));
        self.bahamut_part(t, s, h, 0, 0.225, 0x3a, lifted(ground, 1.0));
        add_blur(&mut t.frame, od, [0, 0x28, 0x28, 0x96]);
        od.shakes.push(Shake {
            x: [1.0, 1.0, 0.0],
            y: [4.0, 2.0, 0.0],
            t: 0.0,
            step: f32::from_bits(0x3d08_8889),
            delay: 0x3a,
            frames: 0x1e,
            flags: 3,
        });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        if let Some(api) = h.api.as_deref_mut() {
            api.set_map_groups(api.map_groups() | SKY);
        }
    }
}

impl OverdriveState {
    /// Bahamut's timelines' motion opcodes: the summoner's sequence or the aeon's.
    pub(super) fn bahamut_motions(&mut self, sequence: u32, m: MotionSeq) {
        let Some(s) = self.bahamut.as_mut() else { return };
        match s.file.sequences.iter().position(|&a| a == sequence) {
            Some(k) => s.motions[k] = m,
            None => log::error!("GAP: no body has the motion sequence {sequence:#x}"),
        }
    }

    /// The camera rig the summonings' second timelines drive.
    pub(super) fn summon_rig(&mut self) -> Option<&mut CameraRig> {
        let shiva = self.shiva.as_mut().map(|s| &mut s.rig);
        let bahamut = self.bahamut.as_mut().map(|s| &mut s.rig);
        let yojimbo = self.yojimbo.as_mut().map(|s| &mut s.rig);
        let zanmato = self.zanmato.as_mut().and_then(|s| s.rig.as_mut());
        let diamond = self.diamond.as_mut().map(|s| &mut s.rig);
        shiva.or(bahamut).or(yojimbo).or(diamond).or(zanmato).or(self.magus.as_mut().map(|s| &mut s.rig))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_goes_over() {
        let mut b = Background { now: [0; 3], from: [0; 3], to: [0; 3], frames: 1, left: 1 };
        assert_eq!(b.step(), [0, 0, 0, 0x80]);
        b.go([10, 0x20, 0x80], 10);
        assert_eq!(b.step(), [1, 3, 12, 0x80]);
        (0..9).for_each(|_| _ = b.step());
        assert_eq!(b.step(), [10, 0x20, 0x80, 0x80]);
    }

    #[test]
    fn the_short_file_loads() {
        super::super::overdrives::short_file_loads(599, SHORT.scene, SHORT.camera, &[0, 2, 6, 7], |f| {
            BahamutStep::of_short(f).is_some()
        });
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, of) in [(168, BahamutStep::of as fn(u32) -> _), (587, BahamutStep::of_foe)] {
            let file = bahamut_file(magic).unwrap();
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!((0..8).all(|k| e.space.u32(list + 4 * k) != 0), "{magic}");
            assert_eq!([0, 4, 8, 12].map(|k| e.space.u32(file.elements + k)), [0xad, 0x99, 0xf6, 0xd9]);
            // Every function of both timelines is known.
            for (script, words) in [(file.scene, 0x240), (file.camera, 0x360)] {
                for at in (script..script + words).step_by(4) {
                    let f = e.space.u32(at + 4);
                    if matches!(e.space.u32(at), 7..=9) && (0x1000_1001..0x1000_9000).contains(&f) {
                        assert!(of(f).is_some(), "{magic}: {f:#x}");
                    }
                }
            }
        }
    }
}
