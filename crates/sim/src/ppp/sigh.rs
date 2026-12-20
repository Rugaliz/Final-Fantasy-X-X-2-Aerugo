//! 0245 (Sigh, Toxic Cloud): a cloud from the attacker over its targets, each one's hits by how far off it is.
//! Decompile: work/decomp/magic0245.

use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, motion, turned};

const MOTIONS: u32 = 0x1000_5024;
const SOUNDS: u32 = 0x1000_5088;
const SCALE: u32 = 0x1000_4230;

/// Frames until a target's hits: 0x22 and a fifth of how far off it is on the ground.
fn hit_wait(dx: f32, dz: f32) -> i32 {
    let away = f64::from(dz * dz + dx * dx).sqrt() as f32;
    0x22 - (away * -0.2) as i32
}

impl Effect {
    /// 10001340.
    pub(super) fn sigh_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let attacker = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(attacker);
        let yaw = turned(api.chr_facing(attacker));
        od.hit_waits = (0..t.frame.targets.slots.len())
            .map(|k| {
                let p = api.chr_position(t.frame.targets.handle(k as i32));
                (t.frame.targets.slots[k], hit_wait(p[0] - at[0], p[2] - at[2]))
            })
            .collect();
        let scale = self.file_f32(SCALE);
        let mut p = self.start_sdk_part(h, 0, scale, 0, None);
        p.offset = [at[0], at[1] - 0.2, at[2], 1.0];
        p.turn[1] = yaw;
        // (+0x64: its height's scale, after the file's for all.)
        p.part.place[9] = 0.8;
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        od.motions = motion(t, MOTIONS, 0);
        let sounds = self.file_sounds(&mut t.frame, SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        t.frame.tasks.add(0, Job::SighEnd);
    }

    /// 100016e0: the hits whose frame has come; the motions and the parts.
    pub(super) fn sigh_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let attacker = t.frame.targets.attacker;
        let Some(mut od) = t.overdrive.take() else { return true };
        for (slot, left) in &mut od.hit_waits {
            if *left > 0 {
                *left -= 1;
                if *left == 0
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.set_damage_all(attacker, i32::from(*slot), 0);
                }
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        self.toolkit_parts(t, h) && moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_far_are_hit_later() {
        assert_eq!(hit_wait(0.0, 0.0), 0x22);
        assert_eq!(hit_wait(30.0, 40.0), 0x22 + 10);
    }

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0245.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(245, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_eq!(e.space.f32(SCALE), 1.0);
        assert_eq!([0, 8, 16].map(|o| e.space.u32(MOTIONS + o)), [0xba, 0xbb, 0xbc]);
        assert_eq!([0, 12].map(|o| e.space.u32(SOUNDS + o)), [1, 5]);
    }
}
