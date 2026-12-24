//! Event effects on the toolkit's frame, each on the body of an event's actor: 0325 and 0369, 0383 (maca0200), 0381
//! (stbv0100: two actors fade away in it) and 0476 (ssbt0200: Sinspawn Genais turns to another colour and is gone).
//! 0316 (mtgz0800: a body shakes with light, bursts and is gone). Decompiles: work/decomp/magic0316, magic0325, magic0369,
//! magic0381, magic0383, magic0476.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{Fade, MotionSeq, OverdriveState, turned};
use super::sdk::{Frame, Task, TaskEnd};
use super::timeline::{Script, SpritePool};
use crate::chr::elements::{IDENTITY, apply4, mul, rot_y};
use std::f32::consts::{PI, TAU};

/// 0325: its parts' sizes, and by part of the six in the middle: when it starts, where it is about the body (the third
/// 5 more), its turn; the body's motions and the sounds that follow it.
const BURSTS_SCALES: [u32; 3] = [0x1000_5314, 0x1000_5318, 0x1000_531c];
const BURSTS: u32 = 6;
const BURST_DELAYS: u32 = 0x1000_60e8;
const BURST_PLACES: [u32; 3] = [0x1000_603c, 0x1000_6768, 0x1000_6054];
const BURST_TURNS: u32 = 0x1000_6024;
const BURSTS_MOTIONS: u32 = 0x1000_606c;
const BURSTS_SOUNDS: u32 = 0x1000_608c;
/// 0325: the frames before its parts start, and from there until the body goes.
const BURSTS_AFTER: i32 = 0x40;
const BODY_GOES: i32 = 0xb4;

/// 0369's and 0383's one part's size.
const GROUND_SCALE: u32 = 0x1000_51f8;
const PLACED_SCALE: u32 = 0x1000_5264;

/// 0381: its parts' sizes, the two bodies' motions, the other body's actor.
const PAIR_SCALES: [u32; 2] = [0x1000_5300, 0x1000_52fc];
const PAIR_MOTIONS: [u32; 2] = [0x1000_6690, 0x1000_6068];
const PAIR_OTHER: i32 = 0x15;

/// 0476: by part its record, size, when it starts and how far under the body's place and before it; the body's motions;
/// the frames its colours change over.
const TURNING_PARTS: [(u32, u32, i32, f32, f32); 4] = [
    (2, 0x1000_5370, 0, 0.0, -14.0),
    (0, 0x1000_5370, 0x1e, 0.0, 0.0),
    (3, 0x1000_5380, 0x96, 40.0, 0.0),
    (1, 0x1000_5378, 300, 0.0, 0.0),
];
const TURNING_MOTIONS: u32 = 0x1000_67e8;
const TURNING_FOR: i32 = 0x78;

/// 0316: its parts' sizes and sounds, the body's motions; the frames its motes come for, the sprites there can be, those of
/// a frame of its burst.
const VANISH_SCALES: [u32; 2] = [0x1000_730c, 0x1000_7310];
const VANISH_SOUNDS: [u32; 2] = [0x1000_80a8, 0x1000_8044];
const VANISH_MOTIONS: u32 = 0x1000_8024;
const MOTES_FOR: i32 = 0xa0;
const VANISH_SPRITES: usize = 0x200;
const BURST_A_FRAME: usize = 0x1c;
/// The frames the light goes down and up over.
const VANISH_LIGHT: [i32; 2] = [0x40, 0x34];

impl Effect {
    /// 0316's 10001bf0: part record 1 on the ground under the body 0xb9 frames on, on whose frame 0x78 the body goes bright;
    /// record 0 at the body, turned the other way, 0x131 on, on whose frame 0x3c it fades away; the light down to a half
    /// and up from the 455th; its timeline, motions, sprites and motes.
    pub(super) fn vanish_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let bright = Some((0x78, Callback::BodyBright));
        let under = self.file_part(&mut t.frame, h, 1, VANISH_SCALES[0], 0xb9, bright);
        let away = Some((0x3c, Callback::BodyAway));
        let over = self.file_part(&mut t.frame, h, 0, VANISH_SCALES[1], 0x131, away);
        let sounds = VANISH_SOUNDS.map(|s| self.file_sounds(&mut t.frame, s));
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let turn = turned(api.chr_facing(handle));
        let other = if turn + PI > PI { turn + PI - TAU } else { turn + PI };
        let ground = api.chr_ground(handle) - 0.5;
        for (i, y, turn, sounds) in [(under, ground, turn, sounds[0]), (over, at[1] - 5.0, other, sounds[1])]
        {
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], y, at[2], 1.0];
            p.turn[1] = turn;
            p.sounds = Some(sounds);
        }
        api.display_set(4);
        self.add_light(t, 1.0, 0.5, VANISH_LIGHT[0], 0);
        self.add_light(t, 0.5, 1.0, VANISH_LIGHT[1], 0x1c7);
        od.script = Script { pc: od.layout.script, ..Script::default() };
        od.motions = motions(t, VANISH_MOTIONS);
        od.sprites = Some(SpritePool::with_size(VANISH_SPRITES));
        od.counts = [MOTES_FOR, 0];
        t.frame.tasks.add(1, Job::VanishScript);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(0, Job::VanishMotes);
        t.frame.tasks.add(2, Job::VanishEnd);
    }

    /// 0316's 100013e0 (kind 1): the sprites' parameters, the timeline, the motions.
    pub(super) fn vanish_script(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(mut od) = t.overdrive.take() else { return };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let moved = self.step_motions(t, &mut od, h);
        od.counts[1] = i32::from(ended && moved);
        t.overdrive = Some(od);
    }

    /// 0316's 100014b0: every other frame a mote about the body, up to 50 over the ground.
    pub(super) fn vanish_motes(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        od.counts[0] -= 1;
        let end = if od.counts[0] < 1 { TaskEnd::Free } else { TaskEnd::Keep };
        if od.counts[0] & 1 != 0 {
            return end;
        }
        let (Some(pool), Some(api)) = (od.sprites.as_mut(), h.api.as_deref()) else { return end };
        let (at, ground) = (api.chr_position(handle), api.chr_ground(handle));
        let shape = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let Some(n) = pool.take() else { return end };
        let s = &mut pool.sprites[n];
        s.shape = shape;
        s.animating = true;
        s.frame = -1;
        s.frame_time = 0x200;
        let x = at[0] + h.vu.sym(35.0);
        let y = (ground - h.vu.unit(50.0)) - 8.0;
        s.position = [x, y, at[2] + h.vu.sym(35.0), 1.0];
        s.angle = h.vu.sym(PI);
        s.scale = (h.vu.unit(1.0) + 1.0) * 0.17;
        s.life = -1;
        s.fade_frames = 0;
        end
    }

    /// 0316's 10001760, from its timeline: a flash of half white over 16 frames.
    pub(super) fn vanish_flash(&mut self, t: &mut Toolkit, od: &mut OverdriveState) {
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0; 4],
            delay: 0,
            left: 0x10,
            frames: 0x10,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
    }

    /// 0316's 10001800, every frame of its timeline's last sixteen: 28 sprites on a ring before the body (a fifth longer that
    /// way), 15 to 45 out, flying on slowly and rising.
    pub(super) fn vanish_burst(&mut self, t: &Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let (Some(pool), Some(api)) = (od.sprites.as_mut(), h.api.as_deref()) else { return };
        let turn = turned(api.chr_facing(handle));
        let (at, ground) = (api.chr_position(handle), api.chr_ground(handle));
        let before = apply4(&rot_y(&IDENTITY, turn), [8.0, 0.0, 20.0, 0.0]);
        let base = [at[0] + before[0], ground + before[1], at[2] + before[2]];
        let mut long = IDENTITY;
        long[10] = f32::from_bits(0x3f99_999a);
        let long = rot_y(&long, turn);
        let shape = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 1);
        for _ in 0..BURST_A_FRAME {
            let Some(n) = pool.take() else { return };
            let out = h.vu.unit(30.0) + 15.0;
            let ring = mul(&long, &rot_y(&IDENTITY, h.vu.sym(PI)));
            let v = apply4(&ring, [0.0, 0.0, out, 0.0]);
            let speed = h.vu.unit(f32::from_bits(0x3ca3_d70a));
            let s = &mut pool.sprites[n];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [base[0] + v[0], base[1] - 8.0, base[2] + v[2], 1.0];
            s.acceleration = [0.0, -h.vu.unit(f32::from_bits(0x3ca3_d70a)), 0.0];
            s.velocity = [v[0] * speed, 0.0, v[2] * speed];
            s.angle = h.vu.sym(PI);
            s.scale = (h.vu.unit(0.5) + 1.0) * 0.5;
            s.life = 0x20;
            s.fade_frames = 0x20;
            s.colour_from[3] = 0x60;
            s.colour_to[3] = 0;
        }
    }

    /// 0316's part callbacks: the body to twice its colour over 16 frames (10001670); it fades away over 30 (100016b0) and
    /// on the part's 90th frame is hidden (10001720).
    pub(super) fn vanish_callback(&self, f: &mut Frame<Job, Callback>, h: &mut Host, i: usize, c: Callback) {
        let handle = f.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        match c {
            Callback::BodyBright => api.shade_rgb(handle, [2.0; 3], 0x10),
            Callback::BodyAway => {
                api.chr_transparency(handle, 0.0, 0x1e);
                f.parts[i].callback_frame = 0x5a;
                f.parts[i].at_frame = Some(Callback::BodyHidden);
            }
            _ => api.hide_effect(handle, true),
        }
    }

    /// 0316's 10001430 (kind 2): the parts; with them, the timeline and the motions done the sprites' entries are given back,
    /// and three frames are left.
    pub(super) fn vanish_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        if !self.toolkit_parts(t, h) {
            return;
        }
        let Some(od) = t.overdrive.as_ref().filter(|od| od.counts[1] == 1) else { return };
        if let Some(pool) = od.sprites.as_ref() {
            self.release_sprite_pool(pool);
        }
        task.count = 3;
        task.job = Job::Ending;
    }

    /// 0325's 100013e0: the light down to a half over 64 frames, a little red added, and from the 300th back; the parts
    /// after the first 64.
    pub(super) fn bursts_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (plain, red) = ([0x80; 4], [0x90, 0x80, 0x80, 0x80]);
        for (from, to, delay, offsets) in [(1.0, 0.5, 0, [plain, red]), (0.5, 1.0, 300, [red, plain])] {
            self.add_light(t, from, to, 0x40, delay);
            if let Some(l) = t.lights.last_mut() {
                (l.offsets_from, l.offsets_to, l.offsets) = (offsets[0], offsets[1], true);
            }
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.counts = [BURSTS_AFTER, 0];
        t.frame.tasks.add(2, Job::BurstsStep);
    }

    /// 0325's 10001510 (kind 2), once its frames have gone: a part at the body, six about it one after another, and one
    /// with a flash as the body goes; its motions and sounds. Then 10001910: on its frame the body is hidden and what is
    /// bound to it goes; with the parts and motions done, three frames more.
    pub(super) fn bursts_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let handle = t.frame.targets.attacker_handle;
        let Some(mut od) = t.overdrive.take() else { return };
        if od.counts[0] > 0 {
            od.counts[0] -= 1;
            if od.counts[0] == 0 {
                self.bursts_start(t, &mut od, h);
            }
            t.overdrive = Some(od);
            return;
        }
        if od.counts[1] > 0 {
            od.counts[1] -= 1;
            if od.counts[1] == 0 {
                if let Some(api) = h.api.as_deref_mut() {
                    api.hide_effect(handle, true);
                }
                if let Some(m) = h.et.as_deref_mut() {
                    m.reset_bind_effect(handle);
                }
            }
        }
        t.overdrive = Some(od);
        let none = self.toolkit_parts(t, h);
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        if none && moved {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    fn bursts_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let turn = turned(api.chr_facing(handle));
        let at = api.chr_position(handle);
        let offset = [at[0], api.chr_point(handle, 6)[1], at[2], 1.0];
        let mut parts = vec![(0, BURSTS_SCALES[0], 0, [0.0, 0.0, 5.0], turn)];
        for n in 0..BURSTS {
            let [x, y, z] = BURST_PLACES.map(|a| self.space.f32(a + n * 4));
            let delay = self.space.u32(BURST_DELAYS + n * 4) as i32;
            parts.push((1, BURSTS_SCALES[1], delay, [x, y, z + 5.0], self.space.f32(BURST_TURNS + n * 4)));
        }
        parts.push((2, BURSTS_SCALES[2], BODY_GOES, [0.0, 0.0, 5.0], turn));
        for (record, scale, delay, origin, turn) in parts {
            let i = self.file_part(&mut t.frame, h, record, scale, delay, None);
            let p = &mut t.frame.parts[i];
            p.offset = offset;
            p.origin[..3].copy_from_slice(&origin);
            p.turn[1] = turn;
        }
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: BODY_GOES,
            left: 0x60,
            frames: 0x60,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        od.counts[1] = BODY_GOES;
        let sounds = self.file_sounds(&mut t.frame, BURSTS_SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, BURSTS_MOTIONS);
    }

    /// 0369's 10001370, all its timeline calls: part record 0 on the ground under the body, turned against its facing.
    pub(super) fn ground_part_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let handle = t.frame.targets.attacker_handle;
        let i = self.file_part(&mut t.frame, h, 0, GROUND_SCALE, 0, None);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(handle);
        let p = &mut t.frame.parts[i];
        p.offset = [at[0], api.chr_ground(handle) - 0.5, at[2], 1.0];
        p.turn[1] = turned(api.chr_facing(handle));
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0383's 10001370, the same: part record 0 where the scene's middle is.
    pub(super) fn placed_part_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        self.file_part(&mut t.frame, h, 0, PLACED_SCALE, 0, None);
        t.frame.tasks.add(2, Job::PlainEnd);
    }

    /// 0381's 100014f0: part record 0 at the first body and, 0x78 frames on, record 1 ten over its ground, on whose frame
    /// 0x6e both bodies fade away; the light down to three quarters over 90 frames and up from the 280th; both bodies'
    /// motions.
    pub(super) fn pair_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let late =
            self.file_part(&mut t.frame, h, 1, PAIR_SCALES[0], 0x78, Some((0x6e, Callback::PairFades)));
        let first = self.file_part(&mut t.frame, h, 0, PAIR_SCALES[1], 0, None);
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let turn = turned(api.chr_facing(handle));
        for (i, y) in [(late, api.chr_ground(handle) - 10.0), (first, at[1] - 1.0)] {
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], y, at[2], 1.0];
            p.turn[1] = turn;
        }
        let other = api.actor_handle(PAIR_OTHER);
        api.display_set(4);
        t.frame.targets.slots = vec![PAIR_OTHER as u8];
        t.frame.targets.handles[PAIR_OTHER as usize] = other;
        self.add_light(t, 1.0, 0.5, 0x5a, 0);
        self.add_light(t, 0.5, 1.0, 0x20, 0x118);
        // (One component of each is the file's own: red stays at three quarters.)
        let n = t.lights.len();
        t.lights[n - 2].to[0] = 0.75;
        t.lights[n - 1].from[0] = 0.75;
        od.motions = motions(t, PAIR_MOTIONS[0]);
        od.other_motions = MotionSeq {
            list: PAIR_MOTIONS[1],
            target: 0,
            slot: PAIR_OTHER as u8,
            handle: other,
            ..motions(t, PAIR_MOTIONS[1])
        };
        t.frame.tasks.add(0, Job::PairEnd);
    }

    /// 0381's 10001430: both bodies fade away over 45 frames, and what is bound to the first goes.
    pub(super) fn pair_fades(&self, f: &Frame<Job, Callback>, h: &mut Host) {
        let handles = [f.targets.attacker_handle, f.targets.handle(0)];
        if let Some(api) = h.api.as_deref_mut() {
            for handle in handles {
                api.chr_transparency(handle, 0.0, 0x2d);
            }
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.reset_bind_effect(handles[0]);
        }
    }

    /// 0381's 100013e0: with both bodies' motions and the parts done three frames are left.
    pub(super) fn pair_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let mut other = od.other_motions;
        let other_moved = self.step_motion_list(t, &mut other, h);
        od.other_motions = other;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::PairFades => e.pair_fades(f, h),
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if none && moved && other_moved {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 0476's 100013e0: four parts at the body one after another; its colours turn over 0x78 frames; the light down to a
    /// half over 60 frames and up from the 450th; what is bound to it goes; its motions.
    pub(super) fn turning_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let turn = turned(api.chr_facing(handle));
        for (record, scale, delay, under, before) in TURNING_PARTS {
            let i = self.file_part(&mut t.frame, h, record, scale, delay, None);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], at[1] + under, at[2], 1.0];
            p.origin[2] = before;
            p.turn[1] = turn;
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.clut_copy(handle, true);
            api.hsv_make(handle);
        }
        od.counts = [TURNING_FOR, 0];
        self.add_light(t, 1.0, 0.5, 0x3c, 0);
        self.add_light(t, 0.5, 1.0, 0x1e, 0x1c2);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.reset_bind_effect(handle);
        }
        od.motions = motions(t, TURNING_MOTIONS);
        t.frame.tasks.add(0, Job::Turning);
        t.frame.tasks.add(0, Job::TurningEnd);
    }

    /// 0476's 100017f0: the body's colours a step on: the hue to three turns, its saturation and value down.
    pub(super) fn turning_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let (left, down) = (od.counts[0] - 1, od.counts[0] - 0x79);
        od.counts[0] = left;
        if let Some(api) = h.api.as_deref_mut() {
            let n = TURNING_FOR;
            api.hsv_set(handle, (n - left) * 0x300 / n, down * 0x60 / n, down * 0x34 / n, 0);
        }
        if left < 1 { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0476's 100017a0: with the motions and parts done the body's colours are the model's again, and three frames are left.
    pub(super) fn turning_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        if self.toolkit_parts(t, h) && moved {
            if let Some(api) = h.api.as_deref_mut() {
                api.clut_copy(t.frame.targets.attacker_handle, false);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        for (magic, records, scales) in [
            (316, 2, vec![(VANISH_SCALES[0], 0.3), (VANISH_SCALES[1], 0.5)]),
            (325, 3, vec![(BURSTS_SCALES[0], 0.18), (BURSTS_SCALES[1], 0.2), (BURSTS_SCALES[2], 0.32)]),
            (369, 1, vec![(GROUND_SCALE, 0.9)]),
            (381, 2, vec![(PAIR_SCALES[0], 0.35), (PAIR_SCALES[1], 0.15)]),
            (383, 1, vec![(PLACED_SCALE, 1.0)]),
            (476, 4, vec![(TURNING_PARTS[0].1, 0.4), (TURNING_PARTS[2].1, 1.5), (TURNING_PARTS[3].1, 0.6)]),
        ] {
            let file = vfs.read(&format!("FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..records {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            for (at, scale) in scales {
                assert_eq!(e.space.f32(at), scale, "{magic}: {at:#x}");
            }
            if magic == 325 {
                let delays: Vec<u32> = (0..BURSTS).map(|n| e.space.u32(BURST_DELAYS + n * 4)).collect();
                assert_eq!(delays, [0x1c, 0x31, 0x41, 0x5c, 0x70, 0x8a]);
            }
        }
    }
}
