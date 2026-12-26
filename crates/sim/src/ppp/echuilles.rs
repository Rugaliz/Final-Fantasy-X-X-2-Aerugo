//! Echuilles's Blender (0266) and its end after the battle (0267, slik1100). Decompiles: work/decomp/magic0266,
//! magic0267.

use super::battle_magic::{Callback, Job, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, OverdriveState, motion, sized_body_matrix, turned};
use super::relocate;
use super::sdk::TaskEnd;
use super::sins_pull::BlurRamp;
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y, rot_z};
use std::f32::consts::PI;

// ---- Blender ----

const BLENDER_MOTIONS: u32 = 0x1000_7024;
const BLENDER_SOUNDS: u32 = 0x1000_7088;
/// The part's scale, the frames before it starts, its frame the hits land at.
const WHIRL_SCALE: u32 = 0x1000_6264;
const WHIRL_WAIT: i32 = 0x76;
const WHIRL_HITS: i32 = 0x25;
/// The frames before the targets go round, the frames they do, the last of them in which they speed away.
const ROUND_WAIT: i32 = 0x9b;
const ROUND: i32 = 0x46;
const AWAY: i32 = 0x1e;
/// The frames bubbles stream from the body's element, and that element.
const STREAM: i32 = 100;
const STREAM_FROM: u32 = 0x3e;
/// Each stage of the shell over the body: in, full, out.
const SHELL: i32 = 0x20;

/// A target held by the whirl: its own turn (X, Y, Z), the middle it goes round, its way there from the middle (before
/// the turns), the orbit's turns, the turn a frame and the frames that still grows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Whirled {
    turn: [f32; 3],
    middle: [f32; 4],
    arm: [f32; 4],
    orbit: [f32; 3],
    speed: f32,
    growing: i32,
}

/// What Blender keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Blender {
    whirled: Vec<Whirled>,
    wait: i32,
    left: i32,
    stream: i32,
    /// The shell's stage (3: gone), the stage's frames left, its texture's scroll.
    stage: u8,
    shell: i32,
    scroll: f32,
    sounds: usize,
}

// ---- The end ----

const END_MOTIONS: u32 = 0x1000_7024;
const END_SOUNDS: u32 = 0x1000_7080;
const END_SCALES: [u32; 2] = [0x1000_6378, 0x1000_637c];
/// How far under the body's place the two parts are.
const END_DEPTH: f32 = 35.0;

/// What the end keeps beside the toolkit's frame: the body, held where it is, then sinking and shrinking to nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Sinking {
    wait: i32,
    scale: f32,
    step: f32,
    yaw: f32,
    place: [f32; 4],
    sounds: usize,
}

fn wrapped(a: f32) -> f32 {
    if a > PI {
        a - 6.283_185_5
    } else if a < -PI {
        a + 6.283_185_5
    } else {
        a
    }
}

impl Effect {
    /// 10001490.
    pub(super) fn blender_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let attacker = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(attacker);
        let ahead = turned(api.chr_facing(attacker));
        let scale = self.file_f32(WHIRL_SCALE);
        let mut p = self.start_sdk_part(h, 0, scale, WHIRL_HITS, Some(Callback::AllHits));
        p.delay = WHIRL_WAIT;
        p.turn = [f32::from_bits(0x3f06_0a92), ahead, 0.0];
        p.offset = [at[0], at[1] - 30.0, at[2], 1.0];
        p.origin[2] += 45.0;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        let Some(api) = h.api.as_deref_mut() else { return };
        let mut whirled = Vec::new();
        for k in 0..t.frame.targets.slots.len() {
            let handle = t.frame.targets.handle(k as i32);
            // (0x348 / 0x34c: each held where it is by a matrix of the effect's.)
            api.hold_body(t.frame.targets.slots[k], true);
            let p = api.chr_position(handle);
            // The middle: as far along the attacker's way as the target, right on its line; the arm how far off that.
            let mut level = apply4(&rot_y(&IDENTITY, -ahead), [p[0], p[1], p[2], 1.0]);
            let aside = std::mem::take(&mut level[0]);
            let back = wrapped(ahead + PI);
            whirled.push(Whirled {
                turn: [0.0, back, 0.0],
                middle: apply4(&rot_y(&IDENTITY, ahead), level),
                arm: [aside, 0.0, 0.0, 1.0],
                orbit: [f32::from_bits(0xbf06_0a92), back, PI],
                speed: 0.0,
                growing: 8,
            });
        }
        // (The PS2 models' texture records moved, the model copied, the records put back: nothing of it stays.)
        api.set_calc_norm(attacker, true);
        let sounds = self.file_sounds(&mut t.frame, BLENDER_SOUNDS);
        od.motions = motion(t, BLENDER_MOTIONS, 0);
        od.sprites = Some(SpritePool::with_size(0x100));
        od.blender = Some(Box::new(Blender {
            whirled,
            wait: ROUND_WAIT,
            left: ROUND,
            stream: STREAM,
            stage: 0,
            shell: SHELL,
            scroll: 0.0,
            sounds,
        }));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::BlenderStream);
        t.frame.tasks.add(0, Job::Sprites);
        Self::add_blur(
            t,
            od,
            BlurRamp { from: 0x50, to: 0, delay: 0x76, left: 0x50, frames: 0x50, flags: 0 },
        );
        t.frame.tasks.add(2, Job::BlenderEnd);
    }

    /// 100021a0: two sprites a frame, drifting from before the body's element: one turned, one upright.
    pub(super) fn blender_stream(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(b) = od.blender.as_mut() else { return TaskEnd::Free };
        if b.stream <= 0 {
            return TaskEnd::Keep;
        }
        b.stream -= 1;
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
        for k in 0..2 {
            let Some(i) = pool.take() else { break };
            let from = h
                .api
                .as_deref()
                .and_then(|a| element_point(a, attacker, STREAM_FROM, [-200.0, 0.0, 0.0, 1.0]));
            let Some(from) = from else {
                log::error!("GAP: effect 266: the body its sprites stream from has no matrices yet");
                pool.sprites[i].live = false;
                break;
            };
            let shape = if k == 0 {
                self.space.u32(self.space.u32(self.group + 0x18) + 4)
            } else {
                relocate::oef2_get(&self.space, self.layout.oef2, 9, 0)
            };
            let off: [f32; 3] = std::array::from_fn(|_| self.reel_random(h, 5.0));
            // 0x4cc: a float in [1, 2) from the master generator.
            let drift: [f32; 3] = std::array::from_fn(|_| {
                let r = h.api.as_deref_mut().map_or(0, |x| x.effect_random());
                (f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000) - 1.5) * 0.4
            });
            let angle = if k == 0 { self.reel_random(h, PI) } else { 0.0 };
            let (spread, least) = if k == 0 { (0x21, 0x20) } else { (0x19, 0x18) };
            let life = ((h.crt.rand() % spread) & !1) + least;
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [from[0] + off[0], from[1] + off[1], from[2] + off[2], 1.0];
            s.velocity = drift;
            s.acceleration = [0.0; 3];
            s.angle = angle;
            s.scale = f32::from_bits(0x3e2e_147b);
            s.life = life;
            // (In over the first half of its life, out over the second.)
            s.fade_frames = life / 2;
            s.faded = -(life / 2);
            s.colour_to[3] = 0;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = Some(pool);
        }
        TaskEnd::Keep
    }

    /// 10002500: the shell over the body.
    fn blender_shell(&mut self, b: &mut Blender, attacker: u32, h: &Host) {
        if b.stage > 2 {
            return;
        }
        b.shell -= 1;
        let alpha = match b.stage {
            0 => (SHELL - b.shell) * 0x80 / SHELL,
            1 => 0x80,
            _ => b.shell * 0x80 / SHELL,
        };
        if b.shell == 0 {
            b.stage += 1;
            b.shell = SHELL;
        }
        b.scroll += 0.02;
        if 1.0 < b.scroll {
            b.scroll -= 1.0;
        }
        let record = relocate::oef2_get(&self.space, self.layout.oef2, 2, 3);
        let Some(body) = h.api.as_deref().and_then(|a| a.body_key(attacker)) else { return };
        // (0xe24 as 0672's shell hands it: see hue_shell.)
        self.render.push(super::RenderCall::Specular(Box::new(super::SpecularDraw {
            last: false,
            body,
            mode: 3,
            texture: super::vfx::Texture::from_words(self.space.u32(record), self.space.u32(record + 4)),
            parameters: super::SpecularParameters::still(
                IDENTITY,
                [0.5, 0.5, 1.0, alpha as f32 * 0.007_812_5],
                [0.0, b.scroll, 0.0, 0.0],
            ),
        })));
    }

    /// 10001f10: the targets going round, their way out growing; true once the time is up.
    fn blender_round(b: &mut Blender, t: &Toolkit, h: &mut Host) -> bool {
        if b.wait > 0 {
            b.wait -= 1;
            return false;
        }
        if b.left > 0 {
            b.left -= 1;
        }
        if b.left == 0 {
            return true;
        }
        let Some(api) = h.api.as_deref_mut() else { return false };
        for (k, w) in b.whirled.iter_mut().enumerate() {
            if w.growing > 0 {
                w.growing -= 1;
                w.speed += 0.012_566_372;
            }
            w.turn[2] = wrapped(w.speed + w.turn[2]);
            w.orbit[2] = wrapped(w.speed + w.orbit[2]);
            w.arm[2] += if b.left <= AWAY { b.left as f32 / 30.0 * 1.5 } else { 1.5 };
            let round = rot_y(&rot_x(&rot_z(&IDENTITY, w.orbit[2]), w.orbit[0]), w.orbit[1]);
            let out = apply4(&round, w.arm);
            let handle = t.frame.targets.handle(k as i32);
            let mut m = sized_body_matrix(api, handle, w.turn, 1.0);
            for c in 0..3 {
                m[12 + c] = w.middle[c] + out[c];
            }
            m[15] = 1.0;
            api.set_org(handle, Some(m));
        }
        false
    }

    /// 10001e00: the shell, the sounds, the targets, the motions and the parts; all done, everything let go and the
    /// effect over at once.
    pub(super) fn blender_end(&mut self, t: &mut Toolkit, h: &mut Host) {
        let attacker = t.frame.targets.attacker_handle;
        let Some(mut od) = t.overdrive.take() else { return };
        let Some(mut b) = od.blender.take() else {
            t.overdrive = Some(od);
            return;
        };
        self.blender_shell(&mut b, attacker, h);
        self.follow_sounds(t, h, b.sounds);
        // (Its sounds have all started; it does not wait for their ends.)
        let sounded = t.frame.sounds[b.sounds].flags & 0x8000 != 0;
        let round = Self::blender_round(&mut b, t, h);
        let moved = self.step_motions(t, &mut od, h);
        od.blender = Some(b);
        t.overdrive = Some(od);
        let none = self.toolkit_parts(t, h);
        if !(none && round && moved && sounded) {
            return;
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.set_calc_norm(attacker, false);
            for &slot in &t.frame.targets.slots {
                api.hold_body(slot, false);
            }
            api.effect_done(t.id);
        }
    }

    /// 10002500.
    pub(super) fn echuilles_end_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let yaw = turned(api.chr_facing(handle));
        match api.chr_root(handle) {
            Some(m) => api.set_org(handle, Some(m)),
            None => log::error!("GAP: effect 267: the body it holds has no root matrix yet"),
        }
        for (record, delay) in [(0, 0), (1, 0xf0)] {
            let scale = self.file_f32(END_SCALES[record as usize]);
            let mut p = self.start_sdk_part(h, record, scale, 0, None);
            p.delay = delay;
            p.offset = [at[0], at[1] + END_DEPTH, at[2], 1.0];
            p.turn[1] = yaw;
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: 0xf0,
            left: 0x40,
            frames: 0x40,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        // The bubble (its callback of the frame's end, 10002ce0). Each frame its first pass (100015b0) finds no render
        // entry, makes one and returns; its second skips the vertices' work, so it fills the mesh from scratch memory
        // the first never wrote (Sg_PacketGetPtr: what another program left there); then the entry is destroyed.
        log::error!(
            "GAP: effect 267: the bubble's mesh is made of unwritten scratch memory; nothing is drawn for it"
        );
        let sounds = self.file_sounds(&mut t.frame, END_SOUNDS);
        od.motions = motion(t, END_MOTIONS, 1);
        od.sinking = Some(Box::new(Sinking {
            wait: 0x70,
            scale: 1.0,
            step: f32::from_bits(0xbc36_0b61),
            yaw,
            place: [at[0], at[1], at[2], 1.0],
            sounds,
        }));
        t.frame.tasks.add(1, Job::Sinking);
        t.frame.tasks.add(2, Job::SinkingEnd);
    }

    /// 100029c0: the body smaller and lower each frame; at nothing let go and hidden.
    pub(super) fn sinking_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.sinking.as_mut()) else { return TaskEnd::Free };
        if s.wait > 0 {
            s.wait -= 1;
            if s.wait == 0
                && let Some(m) = h.et.as_deref_mut()
            {
                m.reset_bind_effect(handle);
            }
            return TaskEnd::Keep;
        }
        if s.scale == 0.0 {
            return TaskEnd::Keep;
        }
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        s.scale += s.step;
        s.place[1] += 0.4;
        if s.scale <= 0.0 {
            s.scale = 0.0;
            api.set_org(handle, None);
            api.hide_effect(handle, true);
            return TaskEnd::Keep;
        }
        let mut m = sized_body_matrix(api, handle, [0.0, s.yaw, 0.0], s.scale);
        m[12..16].copy_from_slice(&s.place);
        api.set_org(handle, Some(m));
        TaskEnd::Keep
    }

    /// 10002910: the sounds (not waited for), the motions and the parts.
    pub(super) fn sinking_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        if let Some(n) = t.overdrive.as_ref().and_then(|od| od.sinking.as_ref()).map(|s| s.sounds) {
            self.follow_sounds(t, h, n);
        }
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        self.toolkit_parts(t, h) && moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        Some(Effect::load(magic, &dll).unwrap())
    }

    /// Blender's file holds its part, its two sprites' shapes, the shell's texture, its motions and sounds.
    #[test]
    fn blenders_file_loads() {
        let Some(e) = load(266) else { return };
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_ne!(e.space.u32(e.space.u32(e.group + 0x10)), 0);
        for shape in
            [e.space.u32(e.space.u32(e.group + 0x18) + 4), relocate::oef2_get(&e.space, e.layout.oef2, 9, 0)]
        {
            assert!((1..64).contains(&e.space.u16(shape + 6)), "{shape:#x}");
        }
        assert_ne!(relocate::oef2_get(&e.space, e.layout.oef2, 2, 3), 0);
        assert_eq!(e.space.f32(WHIRL_SCALE), 0.2);
        assert_eq!([0, 8, 16].map(|o| e.space.u32(BLENDER_MOTIONS + o)), [0xb2, 0xb3, 0xb4]);
        assert_eq!([0, 12].map(|o| e.space.u32(BLENDER_SOUNDS + o)), [2, 5]);
    }

    #[test]
    fn the_ends_file_loads() {
        let Some(e) = load(267) else { return };
        let records = e.space.u32(e.group + 0x10);
        assert!((0..2).all(|k| e.space.u32(records + 4 * k) != 0));
        assert_eq!(END_SCALES.map(|a| e.space.f32(a)), [0.55, 0.7]);
        assert_eq!(e.space.u32(END_MOTIONS), 0x1072_101a);
        assert_eq!([0, 12, 24, 36].map(|o| e.space.u32(END_SOUNDS + o)), [2, 3, 2, 5]);
    }
}
