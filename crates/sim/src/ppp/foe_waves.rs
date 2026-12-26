//! Foes' attacks on the toolkit's frame that reach their targets one by one or all at once: magic_0172 and 0174 (breaths from
//! the attacker's mouth that sweep the field with its head), magic_0299 (a wave that is at each target later the farther it
//! stands) and magic_0475 (one great part over the field); and the event effect 0197 (ssbt0200: Sinspawn Genais comes out).
//! Decompiles: work/decomp/magic0172, magic0174, magic0299, magic0475, magic0197.

use super::battle_magic::{Callback, Job, Light, Toolkit, element_frame};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::{Frame, Task};
use super::sins_pull::BlurRamp;
use crate::chr::elements::{IDENTITY, apply4, mul, rot_x, rot_y};
use std::f32::consts::{PI, TAU};

/// 0172's and 0174's breaths.
struct Sweep {
    /// The breath's part record, its size and how much deeper it is than wide; how far out of the head it begins.
    record: u32,
    size: u32,
    deep: f32,
    out: f32,
    /// What it stirs on the ground (its record, size and depth).
    stir: Option<(u32, u32, f32)>,
    /// A target's part once it is reached (its record and size), and whether the target goes dark.
    reached: (u32, u32),
    dark: bool,
    /// How near the breath's middle a target is reached: this much of its distance from the attacker, squared.
    near: u32,
    sounds: u32,
    motions: u32,
}

impl Sweep {
    fn of(magic: u32) -> &'static Sweep {
        const WITH_DUST: Sweep = Sweep {
            record: 0,
            size: 0x1000_5284,
            deep: f32::from_bits(0x3ff3_3333),
            out: 3.0,
            stir: Some((2, 0x1000_5288, f32::from_bits(0x3f99_999a))),
            reached: (1, 0x1000_528c),
            dark: true,
            near: 0x1000_5280,
            sounds: 0x1000_6078,
            motions: 0x1000_6024,
        };
        const PLAIN: Sweep = Sweep {
            record: 1,
            size: 0x1000_4288,
            deep: f32::from_bits(0x3ff3_3333),
            out: -3.0,
            stir: None,
            reached: (0, 0x1000_4284),
            dark: false,
            near: 0x1000_4280,
            sounds: 0x1000_5078,
            motions: 0x1000_5024,
        };
        if magic == 172 { &PLAIN } else { &WITH_DUST }
    }
}

/// The element of the attacker's head, and the frames the parts follow it.
const HEAD: u32 = 0x15;
const FOLLOWED: i32 = 0x50;
/// The frames a target stays dark.
const DARK_FOR: i32 = 0x28;

/// 0299: its parts' sizes, the wave's frames per unit of distance; the attacker's part's sounds, a target's, those that
/// follow the attacker; its motions.
const WAVE_SCALE: u32 = 0x1000_5274;
const WAVE_HIT_SCALE: u32 = 0x1000_5270;
const WAVE_PACE: u32 = 0x1000_5278;
const WAVE_SOUNDS: u32 = 0x1000_6568;
const WAVE_HIT_SOUNDS: u32 = 0x1000_6550;
const WAVE_OWN_SOUNDS: u32 = 0x1000_6088;
const WAVE_MOTIONS: u32 = 0x1000_6024;

/// 0475: its part's size, the sounds, the motions; the event whose battle has its camera step back, and how far.
const VAST_SCALE: u32 = 0x1000_52b8;
const VAST_SOUNDS: u32 = 0x1000_6068;
const VAST_MOTIONS: u32 = 0x1000_6600;
const VAST_EVENT: u16 = 0xc9;
const STEP_BACK: [f32; 3] = [-8.0, 0.0, 45.0];

/// A target of 0174's: where it stands on the ground, how far from the attacker, the frames it stays dark once reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reached {
    at: [f32; 3],
    from: [f32; 3],
    distance: f32,
    left: Option<i32>,
}

/// 0197: its part's size, and the frame of it the body shows on.
const ARRIVAL_SCALE: u32 = 0x1000_41e0;
const SHOWS_ON: i32 = 0x96;

fn flat(d: [f32; 3]) -> f32 {
    f64::from(d[2] * d[2] + d[0] * d[0]).sqrt() as f32
}

impl Effect {
    /// 0172's and 0174's 10001340: 0x10 frames on the breath and what it stirs on the ground, both with the attacker's head; its motions; the targets where they stand.
    pub(super) fn sweep_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let sweep = Sweep::of(self.magic);
        let breath = self.file_part(&mut t.frame, h, sweep.record, sweep.size, 0x10, None);
        let sounds = self.file_sounds(&mut t.frame, sweep.sounds);
        let stir = sweep
            .stir
            .map(|(record, size, deep)| (self.file_part(&mut t.frame, h, record, size, 0x10, None), deep));
        let Some(api) = h.api.as_deref() else { return };
        let here = api.chr_position(handle);
        let ground = api.chr_ground(handle);
        let p = &mut t.frame.parts[breath];
        p.offset = [here[0], api.chr_point(handle, 6)[1], here[2], 1.0];
        p.part.place[10] *= sweep.deep;
        p.each_frame = Some(Callback::Breath);
        p.sounds = Some(sounds);
        if let Some((stir, deep)) = stir {
            let p = &mut t.frame.parts[stir];
            p.offset = [here[0], ground, here[2], 1.0];
            p.part.place[10] *= deep;
            p.each_frame = Some(Callback::BreathStir);
        }
        let from = [here[0], ground, here[2]];
        od.reached = (0..t.frame.targets.slots.len())
            .map(|k| {
                let target = t.frame.targets.handle(k as i32);
                let at = api.chr_position(target);
                let at = [at[0], api.chr_ground(target), at[2]];
                let distance = flat(std::array::from_fn(|c| from[c] - at[c]));
                Reached { at, from, distance, left: None }
            })
            .collect();
        od.motions = motions(t, sweep.motions);
        t.frame.tasks.add(0, Job::SweepEnd);
    }

    /// 0174's 10001ad0 (0172's 10001920), for 0x51 frames: the breath 3 out of the attacker's head, tilted a little.
    pub(super) fn breath_place(&self, f: &mut Frame<Job, Callback>, h: &Host, i: usize) {
        let handle = f.targets.attacker_handle;
        let p = &mut f.parts[i];
        if p.frames > FOLLOWED {
            p.each_frame = None;
            return;
        }
        let Some(head) = h.api.as_deref().and_then(|a| element_frame(a, handle, HEAD)) else {
            log::error!("GAP: effect {}: the attacker's head has no matrix yet", self.magic);
            return;
        };
        let mut out = rot_x(&IDENTITY, f32::from_bits(0x3dc4_980a));
        out[14] = Sweep::of(self.magic).out;
        p.matrix = mul(&head, &out);
        p.offset.copy_from_slice(&p.matrix[12..16]);
        p.mode = 2;
    }

    /// 0174's 10001c50, for 0x51 frames: what the breath stirs, on the ground under the attacker's head, the way it looks.
    pub(super) fn stir_place(&self, f: &mut Frame<Job, Callback>, h: &Host, i: usize) {
        let handle = f.targets.attacker_handle;
        let p = &mut f.parts[i];
        if p.frames > FOLLOWED {
            p.each_frame = None;
            return;
        }
        let Some(api) = h.api.as_deref() else { return };
        let (Some(mut head), Some(at)) = (element_frame(api, handle, HEAD), api.element_place(handle, HEAD))
        else {
            log::error!("GAP: effect {}: the attacker's head has no place yet", self.magic);
            return;
        };
        head[12..15].fill(0.0);
        let way = apply4(&head, [-1000.0, 0.0, 0.0, 1.0]);
        let yaw = PI - f64::from(way[2]).atan2(f64::from(way[0])) as f32;
        let yaw = if yaw > PI {
            yaw - TAU
        } else if yaw < -PI {
            yaw + TAU
        } else {
            yaw
        };
        p.matrix = rot_y(&IDENTITY, yaw);
        p.offset = [at[0], api.chr_ground(handle) - 0.5, at[2], 1.0];
        p.mode = 2;
    }

    /// 0174's 10001800 (0172's 10001740): once the breath is there, every target its middle comes near takes its hits, with a part (record 1)
    /// on it, and stays dark for 0x28 frames (not 0172's).
    fn sweep_targets(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        // (The breath is the first part made.)
        if t.frame.parts.first().is_none_or(|p| p.frames < 1) {
            return;
        }
        let sweep = Sweep::of(self.magic);
        let mut breath = t.frame.parts[0].matrix;
        breath[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
        for (k, r) in od.reached.iter_mut().enumerate() {
            let target = t.frame.targets.handle(k as i32);
            if let Some(left) = &mut r.left {
                if *left > 0 {
                    *left -= 1;
                    if *left == 0
                        && let Some(api) = h.api.as_deref_mut()
                    {
                        api.shade_rgb(target, [1.0; 3], 8);
                    }
                }
                continue;
            }
            let way = apply4(&breath, [0.0, 0.0, -r.distance, 1.0]);
            let off = flat(std::array::from_fn(|c| way[c] + r.from[c] - r.at[c]));
            if off >= r.distance * r.distance * self.file_f32(sweep.near) {
                continue;
            }
            let (record, size) = sweep.reached;
            let i = self.file_part(&mut t.frame, h, record, size, 0, Some((0, Callback::TargetHits)));
            let Some(api) = h.api.as_deref_mut() else { return };
            let at = api.chr_position(target);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
            p.value = u32::from(t.frame.targets.slots[k]);
            r.left = Some(if sweep.dark { DARK_FOR } else { 0 });
            if sweep.dark {
                api.shade_rgb(target, [0.5; 3], 8);
            }
        }
    }

    /// 0174's 10001760: the parts, the targets, the motions; with the parts and motions done the targets' colours are
    /// their own again, and three frames are left.
    pub(super) fn sweep_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let none = self.toolkit_parts(t, h);
        let Some(mut od) = t.overdrive.take() else { return };
        self.sweep_targets(t, &mut od, h);
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        if !(none && moved) {
            return;
        }
        let dark = Sweep::of(self.magic).dark;
        for k in (0..t.frame.targets.slots.len()).filter(|_| dark) {
            let target = t.frame.targets.handle(k as i32);
            if let Some(api) = h.api.as_deref_mut() {
                api.shade_rgb(target, [1.0; 3], 1);
            }
        }
        task.count = 3;
        task.job = Job::Ending;
    }

    /// 0299's 100013e0: part record 1 on the ground under the attacker, 8 up, 0x1b frames on, with its motions; record 0 on
    /// every target with its hits, 0.8 frames later per unit from the attacker, turned to it. The light goes down to a
    /// dull yellow over 30 frames and up from the 110th; the motion blur comes and goes with it.
    pub(super) fn wave_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let targets = t.frame.targets.clone();
        let own = self.file_part(&mut t.frame, h, 1, WAVE_SCALE, 0x1b, None);
        let sounds = self.file_sounds(&mut t.frame, WAVE_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let here = api.chr_position(targets.attacker_handle);
        let p = &mut t.frame.parts[own];
        p.offset = [here[0], api.chr_ground(targets.attacker_handle) - 8.0, here[2], 1.0];
        p.turn[1] = turned(api.chr_facing(targets.attacker_handle));
        p.sounds = Some(sounds);
        for (k, &slot) in targets.slots.iter().enumerate() {
            let handle = targets.handle(k as i32);
            let Some(api) = h.api.as_deref() else { return };
            let at = api.chr_position(handle);
            let height = api.chr_point(handle, 6)[1];
            let (dx, dz) = (here[0] - at[0], here[2] - at[2]);
            let away = f64::from(0.0 + dx * dx + dz * dz).sqrt() as f32;
            let delay = (away * self.file_f32(WAVE_PACE)) as i32;
            let hits = Some((0, Callback::TargetHits));
            let i = self.file_part(&mut t.frame, h, 0, WAVE_HIT_SCALE, delay, hits);
            let sounds = self.file_sounds(&mut t.frame, WAVE_HIT_SOUNDS);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], height, at[2], 1.0];
            p.turn[1] = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
            p.value = u32::from(slot);
            p.sounds = Some(sounds);
        }
        let dull = [f32::from_bits(0x3f26_6666), f32::from_bits(0x3f26_6666), 0.5, 1.0];
        for (from, to, delay, frames) in [([1.0; 4], dull, 0, 0x1e), (dull, [1.0; 4], 0x6e, 0x10)] {
            t.lights.push(Light {
                from,
                to,
                offsets_from: [0; 4],
                offsets_to: [0; 4],
                offsets: false,
                delay,
                left: frames,
                frames,
            });
            t.frame.tasks.add(1, Job::Light(t.lights.len() - 1));
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        for (from, to, delay, frames) in [(0, 0x50, 0, 0x1e), (0x50, 0, 0x6e, 0x10)] {
            od.blurs.push(BlurRamp { from, to, delay, left: frames, frames, flags: 0 });
            t.frame.tasks.add(1, Job::Blur(od.blurs.len() - 1));
        }
        let sounds = self.file_sounds(&mut t.frame, WAVE_OWN_SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, WAVE_MOTIONS);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0197's 10001370: the event actor's body is hidden, part record 0 half a unit over its place, turned against its
    /// facing; on the part's 150th frame the body shows.
    pub(super) fn arrival_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let handle = t.frame.targets.attacker_handle;
        let i = self.file_part(&mut t.frame, h, 0, ARRIVAL_SCALE, 0, Some((SHOWS_ON, Callback::ShowBody)));
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(handle);
        let p = &mut t.frame.parts[i];
        p.offset = [at[0], at[1] - 0.5, at[2], 1.0];
        p.turn[1] = turned(api.chr_facing(handle));
        api.hide_effect(handle, true);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0475's 100013e0: part record 0 at the field's middle, 70 before it, turned against the attacker's facing, with every
    /// target's hits on its frame 0x82; the light down to a half over 30 frames and, from the 220th, up again; in one
    /// event's battle the camera steps back for it.
    pub(super) fn vast_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let i = self.file_part(&mut t.frame, h, 0, VAST_SCALE, 0x3c, Some((0x82, Callback::AllHits)));
        let Some(api) = h.api.as_deref() else { return };
        let p = &mut t.frame.parts[i];
        p.origin[2] = -70.0;
        p.turn[1] = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let sounds = self.file_sounds(&mut t.frame, VAST_SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        self.add_light(t, 0.5, 1.0, 0x1e, 0xdc);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.motions = motions(t, VAST_MOTIONS);
        t.frame.tasks.add(0, Job::VastEnd);
        if let Some(api) = h.api.as_deref_mut()
            && api.battle_event() == Some(VAST_EVENT)
        {
            let eye = api.camera_shown(1);
            let eye = std::array::from_fn(|c| eye[c] + STEP_BACK[c]);
            od.stepped_eye = Some(eye);
            camera_step(api, eye);
        }
    }

    /// 0475's 10001600: with the parts and motions done and the light up again the camera steps back in, and three frames
    /// are left.
    pub(super) fn vast_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let eye = od.stepped_eye;
        t.overdrive = Some(od);
        let none = self.toolkit_parts(t, h);
        if !(none && moved && t.lights.last().is_none_or(|l| l.left < 1)) {
            return;
        }
        task.count = 3;
        task.job = Job::Ending;
        if let (Some(eye), Some(api)) = (eye, h.api.as_deref_mut()) {
            camera_step(api, std::array::from_fn(|c| eye[c] - STEP_BACK[c]));
        }
    }
}

/// The battle's camera moves its eye to `eye` in 20 frames, the last 5 slowing down.
fn camera_step(api: &mut dyn super::sdk::EffectApi, eye: [f32; 3]) {
    let camera = api.camera_active(0);
    api.camera_move_time(camera, 1, 0, [0xf, 0, 5, 0]);
    let camera = api.camera_active(0);
    api.camera_set_vec(camera, 1, [eye[0], eye[1], eye[2], 0.0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        for (magic, records, scales, list) in [
            (174, 3, vec![(0x1000_5284, 0.04), (0x1000_5288, 0.09), (0x1000_528c, 0.1)], 0x1000_6024),
            (172, 2, vec![(0x1000_4288, 0.14), (0x1000_4284, 0.1), (0x1000_4280, 0.0018)], 0x1000_5024),
            (299, 2, vec![(WAVE_SCALE, 0.75), (WAVE_HIT_SCALE, 0.2), (WAVE_PACE, 0.8)], WAVE_MOTIONS),
            (475, 1, vec![(VAST_SCALE, 0.35)], VAST_MOTIONS),
            (197, 1, vec![(ARRIVAL_SCALE, 0.04)], 0),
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
            assert!(list == 0 || (0xb0..0xd0).contains(&e.space.u32(list)), "{magic}: the first motion");
        }
    }
}
