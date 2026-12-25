//! An aeon dismissed (the commands 0x3056 and 0x3057; the third entrance of its row: Shiva 0166, Ifrit 0308, Yojimbo
//! 0435, the Magus Sisters 0564): its motion, the light it goes in and, a while after, the body gone. Yojimbo's
//! dog trots off by itself; each sister has a light of her own, and one already knocked out only fades. Decompiles:
//! work/decomp/magic0166, magic0308, magic0435, magic0564.

use super::battle_magic::{Job, Toolkit};
use super::blitz_ace::{table_angle, table_curve};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{MotionSeq, OverdriveState, turned};
use super::relocate;
use super::sdk::{EffectSound, Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_y};

/// The dog's slot (the file names it), its frames on the way, the ones left when it starts to fade and the fade's.
const DOG: u8 = 0x1e;
const DOG_FRAMES: i32 = 0x28;
const DOG_FADES: i32 = 10;
/// How far along its way a frame takes it (100052c0); the way's places after the first, from where it stands
/// (10006028).
const DOG_STEP: u32 = 0x1000_52c0;
const DOG_WAY: u32 = 0x1000_6028;
/// The frames a sister knocked out fades over.
const SISTER_FADES: i32 = 0x1e;

/// One of those that leave: its slot, the frames until it is hidden (0 none), its motions.
#[derive(Debug, Clone, PartialEq, Default)]
struct Leaving {
    slot: u8,
    hide: i32,
    motions: MotionSeq,
}

/// Yojimbo's dog on its way: the frames left, how far it is, the way's places and the facing's angle at each.
#[derive(Debug, Clone, PartialEq, Default)]
struct Dog {
    handle: u32,
    frames: i32,
    along: f32,
    x: [f32; 4],
    y: f32,
    z: [f32; 4],
    angles: [f32; 4],
    motions: MotionSeq,
    gone: bool,
}

/// The course's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Return {
    leaving: Vec<Leaving>,
    dog: Option<Dog>,
}

impl Effect {
    /// A part record of the file at a body's place, half a unit over it (over its ground with `ground`), turned 3π/2
    /// less its facing.
    fn return_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        (record, scale, delay): (u32, u32, i32),
        handle: u32,
        ground: bool,
    ) -> usize {
        let i = self.file_part(&mut t.frame, h, record, scale, delay, None);
        let Some(api) = h.api.as_deref() else { return i };
        let at = api.chr_position(handle);
        let height = if ground { api.chr_ground(handle) } else { at[1] };
        let p = &mut t.frame.parts[i];
        p.offset = [at[0], height - 0.5, at[2], 1.0];
        p.turn[1] = turned(api.chr_facing(handle));
        i
    }

    /// The file's first sound, in the middle at full volume (0xb3c kind 6, 0x370).
    fn return_sound(&self, h: &mut Host) {
        let record = relocate::oef2_get(&self.space, self.layout.oef2, 6, 0);
        let sound = EffectSound::of(&self.space, record);
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_on(sound, 0x40, 0x100);
        }
    }

    /// The set-ups (10001340 in each file).
    pub(super) fn return_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (slot, handle) = (t.frame.targets.attacker, t.frame.targets.attacker_handle);
        let mut r = Return::default();
        match self.magic {
            564 => self.sisters_leave(t, &mut r, h),
            435 => {
                self.return_part(t, h, (0, 0x1000_52cc, 10), handle, false);
                self.dog_set_up(t, &mut r, h);
                self.return_sound(h);
                r.leaving.push(Leaving { slot, hide: 0x32, motions: motions(t, 0x1000_6658) });
            }
            magic => {
                let (scale, hide) = if magic == 166 { (0x1000_4254, 0x1e) } else { (0x1000_4264, 0x2d) };
                let i = self.return_part(t, h, (0, scale, 5), handle, false);
                let sounds = self.file_sounds(&mut t.frame, 0x1000_5078);
                t.frame.parts[i].sounds = Some(sounds);
                r.leaving.push(Leaving { slot, hide, motions: motions(t, 0x1000_5024) });
            }
        }
        od.returning = Some(Box::new(r));
        t.frame.tasks.add(0, Job::Return);
    }

    /// 0564's: the aeon's slot and the two beside it (after it, or before it for a foe's); each one standing with
    /// its motion, its lights and the frames to its end (100054b8), each one knocked out only fading.
    fn sisters_leave(&mut self, t: &mut Toolkit, r: &mut Return, h: &mut Host) {
        const SCALE: u32 = 0x1000_4240;
        let slot = t.frame.targets.attacker;
        let foe = (0x14..0x1c).contains(&slot);
        let beside = |n: u8| if foe { slot.wrapping_sub(n) } else { slot + n };
        let parts: [&[(u32, u32, i32)]; 3] =
            [&[(1, SCALE, 0xb), (2, SCALE, 0x27)], &[(0, SCALE, 8)], &[(3, SCALE, 8)]];
        for (k, (slot, parts)) in [slot, beside(1), beside(2)].into_iter().zip(parts).enumerate() {
            let Some(api) = h.api.as_deref_mut() else { return };
            let handle = if k == 0 { t.frame.targets.attacker_handle } else { api.chr_handle(slot) };
            let mut one = Leaving {
                slot,
                hide: self.space.u32(0x1000_54b8 + 4 * k as u32) as i32,
                motions: MotionSeq { target: k as i32 - 1, slot, handle, ..motions(t, 0x1000_5030) },
            };
            if api.record_u8(slot, crate::battle::records::DEATH_STATE) != 0 {
                api.shade(slot, 0, SISTER_FADES);
                one.hide = 0;
                one.motions.done = true;
            } else {
                for &part in parts {
                    self.return_part(t, h, part, handle, true);
                }
            }
            r.leaving.push(one);
        }
        self.return_sound(h);
    }

    /// 10001660: the dog's way from where it stands, through three places turned as it faces, its angle at each the
    /// one of the stretch that leads there; its motions (100060a8) are of its body's own set.
    fn dog_set_up(&mut self, t: &mut Toolkit, r: &mut Return, h: &mut Host) {
        let Some(api) = h.api.as_deref() else { return };
        let handle = api.weapon_handle(t.frame.targets.attacker, 0);
        let from = api.chr_position(handle);
        let facing = turned(api.chr_facing(handle));
        let turn = rot_y(&IDENTITY, facing);
        let mut dog = Dog {
            handle,
            frames: DOG_FRAMES,
            y: from[1],
            motions: MotionSeq { target: 0, slot: DOG, handle, mode: 2, ..motions(t, 0x1000_60a8) },
            ..Dog::default()
        };
        (dog.x[0], dog.z[0], dog.angles[0]) = (from[0], from[2], facing);
        for k in 1..4 {
            let v = std::array::from_fn(|c| self.space.f32(DOG_WAY + 0x10 * (k as u32 - 1) + 4 * c as u32));
            let v = apply4(&turn, v);
            (dog.x[k], dog.z[k]) = (v[0] + from[0], v[2] + from[2]);
            let (dx, dz) = (dog.x[k] - dog.x[k - 1], dog.z[k] - dog.z[k - 1]);
            dog.angles[k] = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
        }
        r.dog = Some(dog);
        t.frame.tasks.add(1, Job::DogLeaves);
    }

    /// 10001a60 (0435's task): the dog a step further along its way, from ten frames before its end fading.
    pub(super) fn dog_leaves(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let step = self.space.f32(DOG_STEP);
        let dog = t.overdrive.as_mut().and_then(|od| od.returning.as_mut()).and_then(|r| r.dog.as_mut());
        let (Some(dog), Some(api)) = (dog, h.api.as_deref_mut()) else { return TaskEnd::Free };
        dog.frames -= 1;
        if dog.frames == 0 {
            dog.gone = true;
            return TaskEnd::Free;
        }
        if dog.frames == DOG_FADES {
            api.shade(DOG, 0, DOG_FADES);
        }
        dog.along += step;
        let at = [table_curve(&dog.x, dog.along), dog.y, table_curve(&dog.z, dog.along), 1.0];
        api.set_chr_facing(dog.handle, turned(table_angle(&dog.angles, dog.along)));
        api.set_place(DOG, at);
        TaskEnd::Keep
    }

    /// The files' task (0166's 100014f0, 0435's 10001570, 0564's 10001990): those whose frames are over hidden, the
    /// motions, the parts; the end once all of it is done. With a dog the end is the parts' and the dog's, and
    /// the aeon's motion is ended there.
    pub(super) fn return_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut r) = t.overdrive.as_mut().and_then(|od| od.returning.take()) else { return };
        for one in r.leaving.iter_mut().filter(|one| one.hide > 0) {
            one.hide -= 1;
            if one.hide == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                // 0x4a0 MsSetMonVisible(slot, 0).
                api.set_visible(one.slot, 2, 0);
            }
        }
        let mut still = true;
        for one in &mut r.leaving {
            still &= self.step_motion_list(t, &mut one.motions, h);
        }
        if let Some(dog) = &mut r.dog {
            self.step_motion_list(t, &mut dog.motions, h);
        }
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let over = match &r.dog {
            Some(dog) => dog.gone,
            None => still && r.leaving.iter().all(|one| one.hide < 1),
        };
        if none && over {
            if r.dog.is_some()
                && let Some(api) = h.api.as_deref_mut()
            {
                api.end_motion(t.frame.targets.attacker, 2);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.returning = Some(r);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, records, scale) in
            [(166, 1, 0x1000_4254), (308, 1, 0x1000_4264), (435, 1, 0x1000_52cc), (564, 4, 0x1000_4240)]
        {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            for k in 0..records {
                assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
            }
            assert!((0.05..2.0).contains(&e.space.f32(scale)), "{magic}: scale {}", e.space.f32(scale));
            if magic == 435 {
                assert_eq!(e.space.f32(super::DOG_STEP), 0.1);
                assert_eq!(e.space.f32(super::DOG_WAY), 10.0);
            }
        }
    }
}
