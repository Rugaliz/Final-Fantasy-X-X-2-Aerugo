//! Event effect 0673 (znkd0900, after the battle on the highway: Sin's pull): an overdrive-toolkit file with two
//! timelines run each frame, a lift the first one ramps (the work's +0x5e80) and the parts its callbacks raise by
//! it, screen fades and shakes, motion blur ramps, the remaster's radial blur as a zoom, a part held in front of
//! the camera, and debris sprites from the actor's body. Notes: work/decomp/magic0673/port-notes.md.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, OverdriveState, Shake};
use super::sdk::TaskEnd;
use super::timeline::{Script, SpritePool};
use crate::chr::elements::{apply4, mul};

/// The file's part table (10001520): per part 0x1c bytes: its place (4 floats), scale, turn about Y, record.
const PART_TABLE: u32 = 0x1000_8d30;
/// 10001cd0's places (0x10 bytes each) and the constant its random scale is added to.
const DEBRIS_PLACES: u32 = 0x1000_8028;
const DEBRIS_SCALE: u32 = 0x1000_731c;
/// 10001dd0's shake table (0x20 bytes each: x's three points, y's, the delay, the frames).
const SHAKE_TABLE: u32 = 0x1000_9238;
/// The first timeline (records 1031ab50: it only moves the lift).
const SIDE_SCRIPT: u32 = 0x1000_8760;

/// The file's own state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pull {
    pub side: Script,
    /// Work +0x5e80: the lift (the side timeline sets it; part callbacks copy it to their origin's y).
    pub lift: f32,
    /// The parts by their place in the file's part block (+0x64bc + n·0x130; 10001cd0's pairs from slot 0x2e).
    pub slots: Vec<Option<usize>>,
    /// The main timeline has ended (work +0x5e84).
    pub ended: bool,
}

/// A motion blur ramp (10003900): from one level to another over `frames` after `delay`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BlurRamp {
    pub from: i32,
    pub to: i32,
    pub delay: i32,
    pub left: i32,
    pub frames: i32,
    pub flags: u16,
}

/// The zoom (10001eb0 → 100043a0, its task 10004410): the remaster's radial blur at the screen's centre, its scale
/// easing along a quadratic curve over `frames`, then its alpha halved `fades` times.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Zoom {
    pub colour: [u8; 4],
    pub curve: [f32; 3],
    pub frames: i32,
    pub left: i32,
    pub fades: i32,
    pub delay: i32,
    pub size: [i32; 2],
    /// What it is about, each frame (none: the middle `size` gives).
    pub about: Option<About>,
}

/// What a zoom is about: an element of a body, or the point the file's own camera has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum About {
    Element(u32, u32),
    Camera,
}

/// The file's driver functions (by the timelines' call opcodes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullStep {
    /// 10002030 / 10002040 (frame callback) / 10002060 / 10002070: the lift 0, up 0.2, 60, 78.
    LiftZero,
    LiftRise,
    LiftMid,
    LiftHigh,
    /// 100013b0 (frame callback): a debris sprite.
    Debris,
    /// 100015a0: part register 0; 100015b0: part register 1 let go.
    Part,
    Free,
    /// 10001700: part 0 held in front of the camera and two white flashes; 10001850: a grey fade.
    Flash,
    Dim,
    /// 10001dd0: shake register 3.
    Shake,
    /// 10001950 / 10001b00 / 10001b60: parts that fade out on their own (and the lifted ones).
    Ring,
    Pair,
    Rise,
    /// 10001cd0: two debris parts at place register 2.
    Rubble,
    /// 10001eb0: the zoom; 10001f10 / 10001fa0: the blur ramps.
    Zoom,
    BlurOut,
    BlurIn,
}

impl PullStep {
    pub fn of(addr: u32) -> Option<PullStep> {
        use PullStep::*;
        Some(match addr {
            0x1000_2030 => LiftZero,
            0x1000_2040 => LiftRise,
            0x1000_2060 => LiftMid,
            0x1000_2070 => LiftHigh,
            0x1000_13b0 => Debris,
            0x1000_15a0 => Part,
            0x1000_15b0 => Free,
            0x1000_1700 => Flash,
            0x1000_1850 => Dim,
            0x1000_1dd0 => Shake,
            0x1000_1950 => Ring,
            0x1000_1b00 => Pair,
            0x1000_1b60 => Rise,
            0x1000_1cd0 => Rubble,
            0x1000_1eb0 => Zoom,
            0x1000_1f10 => BlurOut,
            0x1000_1fa0 => BlurIn,
            _ => return None,
        })
    }
}

/// 705db0: the inverse of a rigid matrix (its turn transposed, its place turned back and negated).
pub(super) fn rigid_inverse(m: &[f32; 16]) -> [f32; 16] {
    let mut o = [0.0f32; 16];
    o[12] = -(m[13] * m[1] + m[12] * m[0] + m[14] * m[2]);
    o[13] = -(m[6] * m[14] + m[4] * m[12] + m[5] * m[13]);
    o[14] = -(m[9] * m[13] + m[8] * m[12] + m[10] * m[14]);
    o[0] = m[0];
    o[1] = m[4];
    o[2] = m[8];
    o[4] = m[1];
    o[5] = m[5];
    o[6] = m[9];
    o[8] = m[2];
    o[9] = m[6];
    o[10] = m[10];
    o[15] = 1.0;
    o
}

impl Effect {
    /// 0673's set-up (10002080 after the toolkit's start): the actor's body (0x674(0x14)); the part pool; the two
    /// timelines (the side one first each frame); the sprite pool and its task (10003be0, kind 0); the timeline
    /// task (10001300, kind 1) and the parts task (10001370, kind 2).
    pub(super) fn sins_pull_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState) {
        od.ended = false;
        od.motions.done = true;
        od.script = Script { pc: od.layout.script, ..Script::default() };
        od.pull = Some(Box::new(Pull {
            side: Script { pc: SIDE_SCRIPT, ..Script::default() },
            slots: vec![None; 0x30 + 2 * 0x10],
            ..Pull::default()
        }));
        od.sprites = Some(SpritePool::new());
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(1, Job::PullScript);
        t.frame.tasks.add(2, Job::PullParts);
    }

    /// 10001300 (kind 1): the side timeline's frame, then the main one's; when the main one has ended the parts
    /// go (100053c0), the sprites' shapes are given back (100042b0) and the task goes.
    pub(super) fn sins_pull_script(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        if let Some(mut pull) = od.pull.take() {
            std::mem::swap(&mut od.script, &mut pull.side);
            od.pull = Some(pull);
            self.step_overdrive_script(t, &mut od, h);
            if let Some(pull) = od.pull.as_mut() {
                std::mem::swap(&mut od.script, &mut pull.side);
            }
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let mut out = TaskEnd::Keep;
        if ended {
            if let Some(pull) = od.pull.as_mut() {
                pull.ended = true;
            }
            let mut frame = std::mem::take(&mut t.frame);
            for i in 0..frame.parts.len() {
                self.free_sdk_part(&mut frame, h, i);
            }
            t.frame = frame;
            log::trace!("effect {}: the sprites' shapes are given back (100042b0)", self.magic);
            out = TaskEnd::Free;
        }
        t.overdrive = Some(od);
        out
    }

    /// 10001370 (kind 2): the parts' frame (their callbacks read the lift); with none left and the timeline over,
    /// every frame btl_on_event_done (0x358).
    pub(super) fn sins_pull_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let lift = t.overdrive.as_ref().and_then(|od| od.pull.as_ref()).map_or(0.0, |p| p.lift);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, lift));
        t.frame = frame;
        let ended = t.overdrive.as_ref().and_then(|od| od.pull.as_ref()).is_some_and(|p| p.ended);
        if none
            && ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 10003900 (kind 1): after its delay the blur at the ramp's point (0x87c), its frames counting down; at the
    /// end the ramp goes unless kept (flag 1).
    pub(super) fn blur_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(b) = t.overdrive.as_mut().and_then(|od| od.blurs.get_mut(n)) else { return TaskEnd::Free };
        if b.delay > 0 {
            b.delay -= 1;
            return TaskEnd::Keep;
        }
        let v = ((b.frames - b.left) * b.to + b.from * b.left) / b.frames;
        if let Some(api) = h.api.as_deref_mut() {
            api.blur(v);
        }
        if b.left == 0 {
            if b.flags & 1 == 0 {
                b.flags |= 0x8000;
                return TaskEnd::Free;
            }
            return TaskEnd::Keep;
        }
        b.left -= 1;
        TaskEnd::Keep
    }

    /// 10004410 (kind 0): after its delay the remaster's radial blur on (0xcd4(0)) at its colour / 128, scaled
    /// 1 / (1 − 2s) both ways for the curve's point s, at the screen's centre (10004860's default: the size over
    /// 512 × 416, w 0); its PS2 packet goes nowhere in the remaster. After its frames its alpha halves each frame,
    /// 8 times, then the task goes.
    pub(super) fn sins_pull_zoom(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let camera = od.hellfire.as_ref().map(|s| s.rig.point());
        let camera = camera.or(od.summon_rig().map(|rig| rig.point()));
        let Some(z) = od.zoom.as_mut() else { return TaskEnd::Free };
        if z.delay > 0 {
            z.delay -= 1;
            return TaskEnd::Keep;
        }
        // 10007530 (0304) / 1000c5c0 (0307) / 10004860: the middle, a point taken as it is on the screen or the size's own.
        let mut about = None;
        if let Some(what) = z.about {
            let p = match what {
                About::Element(handle, element) => h
                    .api
                    .as_deref()
                    .and_then(|a| a.element_place(handle, element))
                    .map(|p| [p[0], p[1], p[2], 1.0]),
                About::Camera => camera,
            };
            let Some(p) = p else {
                log::error!("GAP: effect {}: nothing for its radial blur to be about ({what:?})", self.magic);
                return TaskEnd::Free;
            };
            let on_screen = apply4(&mul(&h.screen, &h.view), p);
            z.size = [((on_screen[0] as i32) >> 4) - 0x700, ((on_screen[1] as i32) >> 4) - 0x730];
            about = Some(p);
        }
        let k = (z.frames - z.left) as f32 / z.frames as f32;
        let r = 1.0 - k;
        let s = r * k * 2.0 * z.curve[1] + r * r * z.curve[0] + k * k * z.curve[2];
        let (w, ht) = (z.size[0] as f32, z.size[1] as f32);
        let x0 = w * 0.003_906_25 * s;
        let x1 = 1.0 - (512.0 - w) * 0.003_906_25 * s;
        let y0 = ht * 0.004_807_692_5 * s * 0.8125;
        let y1 = (1.0 - (416.0 - ht) * 0.004_807_692_5 * s) * 0.8125;
        let colour = z.colour.map(|c| f32::from(c) * 0.007_812_5);
        let centre = about.unwrap_or([w * 0.001_953_125, ht / 416.0, 0.0, 0.0]);
        if let Some(m) = h.et.as_deref_mut() {
            m.blur_effect(0);
            m.blur_params(colour, [1.0 / (x1 - x0), 0.8125 / (y1 - y0)], centre);
        }
        if z.left > 0 {
            z.left -= 1;
            return TaskEnd::Keep;
        }
        z.colour[3] >>= 1;
        if z.fades < 1 {
            return TaskEnd::Free;
        }
        z.fades -= 1;
        TaskEnd::Keep
    }

    /// [`Effect::sins_pull_zoom`] for one of several zooms.
    pub(super) fn next_zoom(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let before = od.zoom.replace(od.zooms[n]);
        let end = self.sins_pull_zoom(t, h);
        if let Some(od) = t.overdrive.as_mut()
            && let Some(z) = std::mem::replace(&mut od.zoom, before)
        {
            od.zooms[n] = z;
        }
        end
    }

    /// Part `n` of the file's part table started (10001520): its record, scale, place and turn about Y; in its
    /// slot (a part started again in a slot still live takes its place).
    fn pull_part(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, n: u32) -> Option<usize> {
        let row = PART_TABLE + n * 0x1c;
        let f = |e: &Effect, k: u32| e.space.f32(row + k);
        let mut p = self.start_sdk_part(h, self.space.u32(row + 0x18), f(self, 0x10), 0, None::<Callback>);
        p.offset = [f(self, 0), f(self, 4), f(self, 8), f(self, 0xc)];
        p.turn[1] = f(self, 0x14);
        Some(self.pull_slot(t, od, n as usize, p))
    }

    fn pull_slot(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        slot: usize,
        p: super::sdk::SdkPart<Callback>,
    ) -> usize {
        let pull = od.pull.as_mut().expect("0673's state");
        if pull.slots.len() <= slot {
            pull.slots.resize(slot + 1, None);
        }
        if let Some(i) =
            pull.slots[slot].filter(|&i| t.frame.parts.get(i).is_some_and(|q| q.flags & 0x8000 != 0))
        {
            t.frame.parts[i] = p;
            return i;
        }
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        pull.slots[slot] = Some(i);
        i
    }

    fn pull_fade(
        t: &mut Toolkit,
        od: &mut OverdriveState,
        from: [u8; 4],
        to: [u8; 4],
        delay: i32,
        frames: i32,
    ) {
        od.fades.push(Fade { from, to, delay, left: frames, frames, hold: 0, blend: 0x48 });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
    }

    fn pull_blur(t: &mut Toolkit, od: &mut OverdriveState, from: i32, to: i32, frames: i32) {
        Self::add_blur(t, od, BlurRamp { from, to, delay: 0, left: frames, frames, flags: 0 });
    }

    /// A ramp of the motion blur and its task.
    pub(super) fn add_blur(t: &mut Toolkit, od: &mut OverdriveState, ramp: BlurRamp) {
        od.blurs.push(ramp);
        t.frame.tasks.add(1, Job::Blur(od.blurs.len() - 1));
    }

    /// One of 0673's driver functions.
    pub(super) fn sins_pull_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        s: PullStep,
    ) {
        let regs = od.script.registers;
        let fading = |p: &mut super::sdk::SdkPart<Callback>, value: u32| {
            p.each_frame = Some(Callback::CountdownFade);
            p.value = value;
        };
        match s {
            PullStep::LiftZero | PullStep::LiftRise | PullStep::LiftMid | PullStep::LiftHigh => {
                let Some(pull) = od.pull.as_mut() else { return };
                pull.lift = match s {
                    PullStep::LiftZero => 0.0,
                    PullStep::LiftRise => pull.lift + 0.2,
                    PullStep::LiftMid => 60.0,
                    _ => 78.0,
                };
            }
            PullStep::Debris => self.pull_debris(t, od, h),
            PullStep::Part => {
                self.pull_part(t, od, h, regs[0]);
            }
            PullStep::Free => {
                let slot = regs[1] as usize;
                let i = od.pull.as_ref().and_then(|p| p.slots.get(slot).copied().flatten());
                if let Some(i) = i {
                    let mut frame = std::mem::take(&mut t.frame);
                    self.free_sdk_part(&mut frame, h, i);
                    t.frame = frame;
                }
            }
            PullStep::Flash => {
                if let Some(i) = od.pull.as_ref().and_then(|p| p.slots.first().copied().flatten())
                    && let Some(p) = t.frame.parts.get_mut(i)
                {
                    p.each_frame = Some(Callback::CameraFront);
                    p.mode = 2;
                }
                Self::pull_fade(t, od, [0xff, 0xff, 0xff, 0], [0xff, 0xff, 0xff, 0x80], 4, 6);
                Self::pull_fade(t, od, [0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 10, 15);
            }
            PullStep::Dim => Self::pull_fade(t, od, [0x80; 4], [0x80, 0x80, 0x80, 0], 0, 0x2d),
            PullStep::Shake => {
                let row = SHAKE_TABLE + regs[3] * 0x20;
                let f = |k: u32| self.space.f32(row + k);
                let frames = self.space.u32(row + 0x18) as i32;
                od.shakes.push(Shake {
                    x: [f(0), f(4), f(8)],
                    y: [f(0xc), f(0x10), f(0x14)],
                    t: 0.0,
                    step: 1.0 / frames as f32,
                    delay: self.space.u32(row + 0x1c) as i32,
                    frames,
                    flags: 3,
                });
                t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
            }
            PullStep::Ring | PullStep::Pair | PullStep::Rise => {
                let (fading_parts, value, lifted): (&[u32], u32, &[u32]) = match s {
                    PullStep::Ring => (&[3, 4, 5, 6, 7, 8, 9], 0x90, &[]),
                    PullStep::Pair => (&[0xb, 0xc], 0x90, &[]),
                    _ => (&[0xf, 0x10], 0xc2, &[0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c]),
                };
                for &n in fading_parts {
                    let Some(i) = self.pull_part(t, od, h, n) else { continue };
                    fading(&mut t.frame.parts[i], value);
                    if s == PullStep::Ring && n >= 7 {
                        // A random scale ((0x650 unit 0.5) + 1) · 0.6.
                        let mut dummy = super::Part::default();
                        let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_unit(0.5)) as f32;
                        let k = (r + 1.0) * 0.6;
                        let p = &mut t.frame.parts[i];
                        for v in &mut p.part.place[8..12] {
                            *v = k;
                        }
                    }
                }
                for &n in lifted {
                    if let Some(i) = self.pull_part(t, od, h, n) {
                        t.frame.parts[i].each_frame = Some(Callback::Lift);
                    }
                }
            }
            PullStep::Rubble => self.pull_rubble(t, od, h, regs[2]),
            PullStep::Zoom => {
                od.zoom = Some(Zoom {
                    colour: [0x80, 0x80, 0x80, 0x30],
                    curve: [0.0, f32::from_bits(0x3d75_c28f), f32::from_bits(0x3d75_c28f)],
                    frames: 0x82,
                    left: 0x82,
                    fades: 8,
                    delay: 0,
                    size: [0x100, 0xd0],
                    about: None,
                });
                t.frame.tasks.add(0, Job::PullZoom);
            }
            PullStep::BlurOut => Self::pull_blur(t, od, 0x50, 0, 0x3c),
            PullStep::BlurIn => Self::pull_blur(t, od, 0, 0x3c, 0x2d),
        }
    }

    /// 10001cd0: two parts in slot pair `n` (records 5 and 7, the second's callback frame 0x1e), both at place
    /// `n` of the table and scaled by a random 0.1 over the file's constant; the second lifts and fades out over its
    /// last 16 of 0x24 frames (10001c70).
    fn pull_rubble(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, n: u32) {
        let at = DEBRIS_PLACES + n * 0x10;
        let place =
            [self.space.f32(at), self.space.f32(at + 4), self.space.f32(at + 8), self.space.f32(at + 0xc)];
        let base = self.space.f32(DEBRIS_SCALE);
        for (k, (record, frame)) in [(5u32, 0), (7u32, 0x1e)].into_iter().enumerate() {
            let mut dummy = super::Part::default();
            let r = self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(0.1)) as f32;
            let mut p = self.start_sdk_part(h, record, r + base, frame, None::<Callback>);
            p.offset = place;
            if k == 1 {
                p.each_frame = Some(Callback::LiftFade);
                p.value = 0x24;
            }
            self.pull_slot(t, od, 0x30 + 2 * n as usize + k, p);
        }
    }

    /// 100013b0 (frame callback): a sprite at element 10 of the actor's body, x and z spread by 2, drifting
    /// (velocity random 0.1 / 0.2 / 0.1, its turn random π) and falling by 0.005 a frame²; shape OEF2 kind 9 slot 0,
    /// scale (random 0.5 + 1) · 0.5.
    fn pull_debris(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(mut pool) = od.sprites.take() else { return };
        if let Some(i) = pool.take() {
            let shape = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0);
            let handle = t.frame.targets.attacker_handle;
            let at = h.api.as_deref().and_then(|a| a.element_place(handle, 10));
            let mut dummy = super::Part::default();
            let m = self.run_part(h, false, &mut dummy, |r, _| {
                let dx = r.vu_sym(2.0) as f32;
                let dz = r.vu_sym(2.0) as f32;
                let v = [r.vu_sym(0.1) as f32, r.vu_sym(0.2) as f32, r.vu_sym(0.1) as f32];
                let angle = r.vu_sym(std::f32::consts::PI) as f32;
                let scale = ((r.vu_sym(0.5) as f32) + 1.0) * 0.5;
                (dx, dz, v, angle, scale)
            });
            let s = &mut pool.sprites[i];
            match at {
                Some(p) => {
                    let (dx, dz, v, angle, scale) = m;
                    s.shape = shape;
                    s.frame = -1;
                    s.frame_time = 0x200;
                    s.animating = true;
                    s.position = [p[0] + dx, p[1], p[2] + dz, 1.0];
                    s.velocity = v;
                    s.angle = angle;
                    s.acceleration = [0.0, -0.005, 0.0];
                    s.damping = 1.0;
                    s.life = -1;
                    s.fade_frames = 0;
                    s.scale = scale;
                }
                None => {
                    log::error!(
                        "GAP: effect {}: the actor has no body for its debris (0x3b4 element 10)",
                        self.magic
                    );
                    s.live = false;
                }
            }
        }
        od.sprites = Some(pool);
    }

    /// 10001610 (part 0, every frame): placed 5 in front of the camera (its matrix the camera's inverse, mode 2),
    /// scaled (1024 / the screen distance) · `unit` (0673: 0.01; Blitz Ace: 0.001).
    pub(super) fn camera_front(f: &mut super::sdk::Frame<Job, Callback>, h: &mut Host, i: usize, unit: f32) {
        let m = rigid_inverse(&h.view);
        let d = h.api.as_deref().map_or(0.0, |a| a.camera_distance());
        let p = &mut f.parts[i];
        p.matrix = m;
        p.offset = [m[8] * 5.0 + m[12], m[9] * 5.0 + m[13], m[10] * 5.0 + m[14], 1.0];
        let k = (1024.0 / d) * unit;
        for v in &mut p.part.place[8..12] {
            *v = k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inverse_undoes_a_rigid_matrix() {
        // A turn about Y by 90° and a place (1, 2, 3).
        let m = [0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0];
        let inv = rigid_inverse(&m);
        // The place through the inverse goes back to the origin.
        let p = [1.0f32, 2.0, 3.0];
        let back: Vec<f32> =
            (0..3).map(|c| p[0] * inv[c] + p[1] * inv[4 + c] + p[2] * inv[8 + c] + inv[12 + c]).collect();
        assert!(back.iter().all(|v| v.abs() < 1e-6), "{back:?}");
    }
}
