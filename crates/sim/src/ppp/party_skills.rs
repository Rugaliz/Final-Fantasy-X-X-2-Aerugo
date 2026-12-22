//! The party's skills on the toolkit's frame: Threaten (magic_0052, 0064) and Provoke (magic_0053, 0065), the second
//! file of each without the attacker's voice and with other waits. Decompiles: work/decomp/magic0052, magic0053,
//! magic0064, magic0065.

use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned, turned_by};
use super::relocate;
use super::sdk::{Task, TaskEnd};
use super::timeline::SpritePool;

/// Provoke's sprites.
const STEAM: usize = 0x80;

/// The constants of a character's vertex colour (the shader's VertexColorOrigin, VertexColorModify,
/// VertexColorHeightNow and VertexColorHeightGradient): from `origin` below the height `now` (up is positive) to
/// `modify` a `gradient` above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexColours {
    pub origin: [f32; 4],
    pub modify: [f32; 4],
    pub now: f32,
    pub gradient: f32,
}

/// Threaten's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Threaten {
    /// Its command sets the target's Threaten status (the first target's new status words, bit 11).
    works: bool,
    /// The frames until it strikes, and the frames since.
    wait: i32,
    count: i32,
    /// The target's place, put back after the shake.
    place: [f32; 4],
}

/// The files that speak: Threaten's 0052 and Provoke's 0053 stand the voice the command's script named by before
/// they start, and start it themselves.
pub(super) fn speaks(magic: u32) -> bool {
    matches!(magic, 52 | 53)
}

/// Provoke's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Provoke {
    /// Its command sets the target's Provoke status (the first target's new status words, bit 10).
    works: bool,
    /// The frames until it strikes, and the frames gone.
    wait: i32,
    count: i32,
    flash: Flash,
}

/// A body's flash (53's 10002b60): after `wait` frames its colour goes to `to` in `in_frames`, after `hold` more to
/// `back` in `out_frames`, and it is over once those are gone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flash {
    to: [f32; 3],
    back: [f32; 3],
    in_frames: i32,
    wait: i32,
    out_frames: i32,
    hold: i32,
    left: i32,
    over: bool,
}

impl Flash {
    /// A frame: the colour the body takes now and its frames.
    fn step(&mut self) -> Option<([f32; 3], i32)> {
        if self.wait >= 0 {
            self.wait -= 1;
            return (self.wait < 0).then_some((self.to, self.in_frames));
        }
        if self.hold >= 0 {
            self.hold -= 1;
            if self.hold < 0 {
                self.left = self.out_frames;
                return Some((self.back, self.out_frames));
            }
            return None;
        }
        if self.left < 1 {
            self.over = true;
        } else {
            self.left -= 1;
        }
        None
    }
}

/// The files' own addresses: the wait by attacker, the motions, the sounds' events when it works and (Provoke) when
/// it does not.
struct SkillFile {
    waits: u32,
    motions: u32,
    sounds: u32,
    miss_sounds: u32,
}

fn skill_file(magic: u32) -> SkillFile {
    let (waits, motions, sounds, miss_sounds) = match magic {
        52 => (0x1000_5098, 0x1000_5024, 0x1000_5034, 0),
        53 => (0x1000_50bc, 0x1000_5024, 0x1000_5034, 0x1000_5098),
        64 => (0x1000_5110, 0x1000_50dc, 0x1000_50ec, 0),
        _ => (0x1000_5134, 0x1000_50dc, 0x1000_50ec, 0x1000_5110),
    };
    SkillFile { waits, motions, sounds, miss_sounds }
}

impl Effect {
    /// Threaten's start: whether its command works on the first target, and the attacker's wait, for the camera's
    /// script (words 0 and 1).
    pub(super) fn threaten_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (works, wait) = self.skill_start(t, h, 11);
        od.threaten = Some(Box::new(Threaten { works, wait, ..Threaten::default() }));
    }

    /// The start both skills have: whether the command sets the status of `bit` on the first target, and the attacker's
    /// wait, handed to the camera's script.
    fn skill_start(&mut self, t: &Toolkit, h: &mut Host, bit: u32) -> (bool, i32) {
        let targets = &t.frame.targets;
        let attacker = targets.attacker;
        let wait = self.space.u32(skill_file(self.magic).waits + 4 * u32::from(attacker)) as i32;
        let Some(api) = h.api.as_deref_mut() else { return (false, wait) };
        let first = targets.slots.first();
        let works = first.is_some_and(|&s| api.damage_status(attacker, s).words_on[0] >> bit & 1 != 0);
        api.set_camera_buf(0, i32::from(works));
        api.set_camera_buf(1, wait);
        log::trace!("effect {}: the status lands: {works}; its strike after {wait} frames", self.magic);
        (works, wait)
    }

    /// The set-up: a command that does not work waits 15 frames more. One that does keeps the target's place, takes
    /// it off its ET masks and has the sound start with the strike, at the target.
    pub(super) fn threaten_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let file = skill_file(self.magic);
        let Some(s) = od.threaten.as_deref_mut() else { return };
        if s.works {
            let target = t.frame.targets.handle(0);
            if let Some(api) = h.api.as_deref_mut() {
                let p = api.chr_position(target);
                s.place = [p[0], p[1], p[2], 1.0];
                api.chr_bit13(target, true);
                api.keep_part_masks(target, true);
            }
            self.space.set_u32(file.sounds + 4, s.wait as u32);
            let sounds = self.file_sounds(&mut t.frame, file.sounds);
            t.frame.tasks.add(0, Job::TargetSounds(sounds));
        } else {
            s.wait += 0xf;
        }
        od.motions = motions(t, file.motions);
        if speaks(self.magic) {
            t.frame.tasks.add(1, Job::VoiceStart);
        }
        t.frame.tasks.add(0, Job::Threaten);
    }

    /// The task beside it: the voice standing by starts as soon as the voice layer is free.
    pub(super) fn voice_start_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        if h.api.as_deref_mut().is_some_and(|a| a.voice_start()) {
            return TaskEnd::Keep;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.voice_started = true;
        }
        TaskEnd::Free
    }

    /// A sound sequence at the first target.
    pub(super) fn target_sounds(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(t.frame.targets.handle(0)));
        let mut seq = std::mem::take(&mut t.frame.sounds[n]);
        seq.place = [at[0], at[1], at[2], 1.0];
        self.step_sounds(&mut seq, h);
        let done = seq.flags & 0x4000 != 0;
        t.frame.sounds[n] = seq;
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// Threaten's frame. Working: at the strike the target's motion stands still; from the sixteenth frame on it
    /// shakes, on the 0x46th its status is set and it moves again, and its colour turns from the head down to the
    /// feet and back to its own. Not working: the miss alone. It ends with the attacker's motions; the file that
    /// speaks (0052) also waits for its voice to be started and over.
    pub(super) fn threaten_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let targets = &t.frame.targets;
        let (attacker, target) = (targets.attacker, targets.handle(0));
        let slot = targets.slots.first().copied().unwrap_or(0xff);
        if let (Some(s), Some(api)) = (od.threaten.as_deref_mut(), h.api.as_deref_mut()) {
            if !s.works {
                if s.wait < 1 {
                    s.count = 0x65;
                } else {
                    s.wait -= 1;
                    if s.wait == 0 {
                        api.set_damage_all(attacker, -5, 0);
                    }
                }
            } else {
                if s.wait < 1 {
                    s.count += 1;
                    if s.count > 0xf {
                        shake(api, s, slot, target);
                    }
                    if s.count == 0x46 {
                        api.set_damage_all(attacker, -5, 0);
                        api.effect_speed(slot, -1);
                    }
                } else {
                    s.wait -= 1;
                    if s.wait == 0 {
                        api.effect_speed(slot, 0);
                    }
                }
                tint(api, s.count, target);
            }
            if moved && s.count > 100 {
                s.count = 100;
                if !speaks(self.magic) || od.voice_started && !api.voice_running() {
                    if s.works {
                        api.set_texture_base(target, false, -1, -1);
                        api.set_texture_base(target, true, -1, -1);
                        api.chr_bit13(target, false);
                        api.keep_part_masks(target, false);
                    }
                    task.count = 3;
                    task.job = Job::Ending;
                }
            }
        }
        t.overdrive = Some(od);
    }
}

impl Effect {
    /// Provoke's start: as Threaten's, for its own status.
    pub(super) fn provoke_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (works, wait) = self.skill_start(t, h, 10);
        od.provoke = Some(Box::new(Provoke { works, wait, ..Provoke::default() }));
    }

    /// Provoke's set-up: the sounds at the target from its strike on, others when it does not work; working, the
    /// target's red flash and its angry steam. Only Tidus starts the voice standing by here.
    pub(super) fn provoke_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, _h: &mut Host) {
        od.ended = false;
        let file = skill_file(self.magic);
        let Some(s) = od.provoke.as_deref_mut() else { return };
        if s.works {
            s.flash = Flash {
                to: [1.5, 0.5, 0.5],
                back: [1.0; 3],
                in_frames: 0x20,
                wait: s.wait,
                out_frames: 0x10,
                hold: 0x28,
                ..Flash::default()
            };
            t.frame.tasks.add(0, Job::Flash(0));
        }
        let events = if s.works { file.sounds } else { file.miss_sounds };
        self.space.set_u32(events + 4, s.wait as u32);
        let sounds = self.file_sounds(&mut t.frame, events);
        t.frame.tasks.add(0, Job::TargetSounds(sounds));
        od.motions = motions(t, file.motions);
        t.frame.tasks.add(1, Job::SpriteParams);
        if speaks(self.magic) && t.frame.targets.attacker == 0 {
            t.frame.tasks.add(1, Job::VoiceStart);
        }
        od.sprites = Some(SpritePool::with_size(STEAM));
        t.frame.tasks.add(0, Job::Sprites);
        if s.works {
            t.frame.tasks.add(0, Job::Provoked);
        }
        t.frame.tasks.add(2, Job::ProvokeEnd);
    }

    /// A flash of the first target.
    pub(super) fn flash_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let target = t.frame.targets.handle(n as i32);
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.provoke.as_deref_mut()) else {
            return TaskEnd::Free;
        };
        if let (Some((rgb, frames)), Some(api)) = (s.flash.step(), h.api.as_deref_mut()) {
            api.shade_rgb(target, rgb, frames);
        }
        if s.flash.over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// The provoked target until its flash is over: from the strike on it moves at twice its speed; 10, 26 and 34
    /// frames after it four puffs of steam leave its point 1.
    pub(super) fn provoked_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let target = t.frame.targets.handle(0);
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(s) = od.provoke.as_deref_mut().filter(|s| !s.flash.over) else { return TaskEnd::Free };
        s.count += 1;
        let since = s.count - s.wait;
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        if since == 0 {
            api.effect_speed(slot, 0x200);
        }
        if !matches!(since, 10 | 0x1a | 0x22) {
            return TaskEnd::Keep;
        }
        let from = api.chr_point(target, 1);
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Keep };
        for _ in 0..4 {
            let Some(i) = pool.take() else { break };
            let mut random = |x: f32| self.reel_random(h, x);
            let position = [from[0] + random(1.0), from[1], from[2] + random(1.0), 1.0];
            let side = random(0.25);
            let velocity_x = random(0.25) + side;
            let velocity_y = random(0.3) - 0.35;
            let side = random(0.25);
            let velocity = [velocity_x, velocity_y, random(0.25) + side];
            let angle = random(std::f32::consts::PI);
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = position;
            s.velocity = velocity;
            s.angle = angle;
            // (−1/28.)
            s.acceleration = velocity.map(|v| v * f32::from_bits(0xbd12_4925));
            s.damping = 1.0;
            s.grow_frames = 8;
            s.grown = 0;
            s.scale = f32::from_bits(0x3c75_c290);
            s.grow_to = 10.0;
            s.life = -1;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = Some(pool);
        }
        TaskEnd::Keep
    }

    /// Provoke's end: the attacker's motions over, the flash and the steam gone, and in the file that speaks Tidus's
    /// voice started and over; then the target's own speed again.
    pub(super) fn provoke_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let steam = od.sprites.as_ref().is_some_and(|p| p.live != 0);
        let shown = od.provoke.as_deref().is_none_or(|s| !s.works || s.flash.over && !steam);
        let speaking = speaks(self.magic)
            && t.frame.targets.attacker == 0
            && (!od.voice_started || h.api.as_deref().is_some_and(|a| a.voice_running()));
        if moved && shown && !speaking {
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_speed(t.frame.targets.slots.first().copied().unwrap_or(0xff), -1);
            }
            if let Some(pool) = od.sprites.as_ref() {
                self.release_sprite_pool(pool);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
        t.overdrive = Some(od);
    }
}

/// The target's shake over 50 frames: up to 0.4 to its sides in turn, more in the middle; then its own place.
fn shake(api: &mut dyn super::sdk::EffectApi, s: &Threaten, slot: u8, target: u32) {
    let n = s.count - 0xf;
    if n > 0x32 {
        api.set_place(slot, s.place);
        return;
    }
    let p = api.chr_position(target);
    let f = n as f32 / 50.0;
    let mut side = (1.0 - f) * f * 2.0 * 0.8;
    if s.count & 1 != 0 {
        side *= -1.0;
    }
    let v = turned_by(turned(api.chr_facing(target)), [side, 0.0, 0.0, 1.0]);
    api.set_place(slot, [p[0] + v[0], p[1] + v[1], p[2] + v[2], 1.0]);
}

/// The target's colour on frame `count`: a dark blue whose lower edge goes from 4 over its head to 4 under its feet
/// in 50 frames, then fades to its own colours in 50 more.
fn tint(api: &mut dyn super::sdk::EffectApi, count: i32, target: u32) {
    let (down, strength) =
        if count < 0x33 { (count as f32 / 50.0, 1.0) } else { (1.0, 1.0 - (count - 0x32) as f32 / 50.0) };
    let size = api.body_scale(target)[1] * api.chr_model_height(target);
    let head = api.chr_point(target, 6)[1] - size * 0.5;
    let own = 1.0 - strength;
    let red_green = strength * 0.3125 + own;
    api.set_vertex_colours(
        target,
        VertexColours {
            origin: [1.0; 4],
            modify: [red_green, red_green, strength * 0.859375 + own, 1.0],
            now: -((size + 4.0) * down + (1.0 - down) * -4.0 + head),
            gradient: size * 0.1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flash_goes_in_and_out() {
        let mut f = Flash {
            to: [1.5, 0.5, 0.5],
            back: [1.0; 3],
            in_frames: 0x20,
            wait: 2,
            out_frames: 3,
            hold: 1,
            ..Flash::default()
        };
        let steps: Vec<_> = (0..9).map(|_| (f.step(), f.over)).collect();
        assert_eq!(steps[2], (Some(([1.5, 0.5, 0.5], 0x20)), false));
        assert_eq!(steps[4], (Some(([1.0; 3], 3)), false));
        assert!(!steps[7].1 && steps[8].1);
    }
}
