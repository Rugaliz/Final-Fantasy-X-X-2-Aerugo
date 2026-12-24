//! The Ochu's Earthquake (effect 0298) on the toolkit's frame: the ground at its feet breaks up (the plates show the map
//! itself, drawn into a texture from above) and every target is thrown back. Decompile: work/decomp/magic0298.

use super::RenderCall;
use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{MotionSeq, OverdriveState, Shake, turned};
use super::sdk::{EffectApi, Task, TaskEnd};
use super::vfx::WorldToTexture;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};

/// The frames before the targets are thrown (+0x40), and those they are thrown for (+0x44).
const THROWN_AFTER: i32 = 0x4c;
const THROWN_FOR: i32 = 0x14;
/// The page of the texture the map is drawn into, and the corners it is seen between.
const MAP_PAGE: u32 = 0x3800;
const MAP_FROM: [f32; 4] = [f32::from_bits(0xc0fc_cccd), 0.0, f32::from_bits(0xc0fc_cccd), 1.0];
const MAP_TO: [f32; 4] = [f32::from_bits(0x40f9_999a), 0.0, f32::from_bits(0x40f9_999a), 1.0];
/// The battle lists whose bodies and weapons take draw situation 1 while the effect runs.
const SITUATION_LISTS: [u32; 2] = [9, 0xb];

/// A thrown target (100c2510, 0x54 bytes each).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thrown {
    motions: MotionSeq,
    /// What it moves by a frame, and what that grows by.
    speed: [f32; 3],
    pull: [f32; 3],
    delay: i32,
    left: i32,
    /// Its gravity mode before.
    gravity: i32,
    done: bool,
}

/// The effect's own state: its targets and the motion blur's ramp to none (100c247c).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Quake {
    thrown: Vec<Thrown>,
    blur_delay: i32,
    blur_left: i32,
}

/// The blur at its start, and the frames it goes down in.
const BLUR: i32 = 0x50;
const BLUR_FRAMES: i32 = 0x50;

/// 10001fe0: the bodies of the lists, and their weapons, in this draw situation.
fn draw_situations(api: &mut dyn EffectApi, situation: u8) {
    for list in SITUATION_LISTS {
        for slot in api.battle_list(list) {
            api.set_draw_situation(api.chr_handle(slot), situation);
            for k in 0..2 {
                let weapon = api.weapon_handle(slot, k);
                if weapon != 0 {
                    api.set_draw_situation(weapon, situation);
                }
            }
        }
    }
}

impl Effect {
    /// 10001390: part record 0 after 0x42 frames on the ground under the attacker (1 below), facing as it does, with the
    /// sounds 10006088. Every target (its gravity off) is thrown after 0x4c frames for 20: away from the attacker by a
    /// 20th of 24, up by a 10th of its own height with 20 more, with a 5th of that twentieth's pull down. The screen shakes
    /// from frame 0x4c over 32, the motion blur goes from 0x50 to none over 0x50 from the 0x47th. The map is drawn into
    /// the plates' texture, and the characters are drawn at the effect's draw situation.
    pub(super) fn quake_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_5274, 0x42, None);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6088);
        let attacker = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(attacker);
        let ground = api.chr_ground(attacker);
        let yaw = turned(api.chr_facing(attacker));
        let part = &mut t.frame.parts[i];
        part.offset = [at[0], ground + 1.0, at[2], 1.0];
        part.turn = [0.0, yaw, 0.0];
        part.sounds = Some(sounds);
        let mut quake = Quake { blur_delay: 0x47, blur_left: BLUR_FRAMES, ..Quake::default() };
        for (k, &slot) in t.frame.targets.slots.iter().enumerate() {
            let gravity = api.set_gravity(slot, 0);
            let handle = t.frame.targets.handle(k as i32);
            let (there, floor) = (api.chr_position(handle), api.chr_ground(handle));
            let way = f64::from(there[2] - at[2]).atan2(f64::from(there[0] - at[0])) as f32;
            let back = apply4(&rot_y(&IDENTITY, turned(way)), [0.0, -20.0, -24.0, 1.0]);
            // (The file's own: the height takes the target's place in the world, not only its way up.)
            let up = (floor + back[1]) / 20.0;
            let list = 0x1000_6568;
            quake.thrown.push(Thrown {
                motions: MotionSeq { target: k as i32, slot, handle, ..motions(t, list) },
                speed: [back[0] / 20.0, up * 2.0, back[2] / 20.0],
                pull: [0.0, up * -4.0 / 20.0, 0.0],
                delay: THROWN_AFTER,
                left: THROWN_FOR,
                gravity,
                done: false,
            });
            t.frame.tasks.add(0, Job::QuakeThrow(k));
        }
        od.quake = Some(Box::new(quake));
        od.shakes.push(Shake {
            x: [4.0, 2.0, 0.0],
            y: [4.0, 2.0, 0.0],
            t: 0.0,
            step: 1.0 / 32.0,
            delay: 0x4c,
            frames: 0x20,
            flags: 3,
        });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        t.frame.tasks.add(1, Job::QuakeBlur);
        // 10001b90: the map drawn into the texture from over a point 1.5 to the side of the attacker and 1.5 before it.
        let side = apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), [1.5, 0.0, -1.5, 1.0]);
        let middle = [at[0] + side[0], ground + side[1], at[2] + side[2]];
        let mut place = rot_y(&IDENTITY, yaw);
        place[12..15].copy_from_slice(&middle.map(|v| v * self.space.f32(0x1000_5268)));
        api.world_to_texture(WorldToTexture {
            page: MAP_PAGE,
            matrix: rigid_inverse(&place),
            from: MAP_FROM,
            to: MAP_TO,
            asked: 0,
        });
        draw_situations(api, 1);
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(2, Job::QuakeEnd);
    }

    /// 10001e60 (kind 0): after its delay target `n` takes its motions (10006568), each frame until they are done; then its
    /// hits land. It moves by its speed, which its pull changes; from its last frame the speed along the ground goes down
    /// by a tenth a frame until the motions are done too, when its gravity is put back.
    pub(super) fn quake_throw(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut quake) = od.quake.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let one = &mut quake.thrown[n];
        let mut end = TaskEnd::Keep;
        if one.delay > 0 {
            one.delay -= 1;
        } else {
            let slot = one.motions.slot;
            if !one.motions.done {
                std::mem::swap(&mut od.motions, &mut one.motions);
                let done = self.step_motions(t, &mut od, h);
                std::mem::swap(&mut od.motions, &mut one.motions);
                if done && let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(attacker, i32::from(slot), 2);
                }
            }
            one.speed = std::array::from_fn(|k| one.pull[k] + one.speed[k]);
            if let Some(api) = h.api.as_deref_mut() {
                let at = api.chr_position(one.motions.handle);
                let to: [f32; 3] = std::array::from_fn(|k| at[k] + one.speed[k]);
                api.set_place(slot, [to[0], to[1], to[2], 1.0]);
            }
            if one.left > 0 {
                one.left -= 1;
            }
            if one.left < 1 {
                (one.speed[1], one.pull[1]) = (0.0, 0.0);
                let slower = self.space.f32(0x1000_526c);
                one.speed[0] *= slower;
                one.speed[2] *= slower;
                if one.motions.done {
                    one.done = true;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.set_gravity(slot, one.gravity);
                    }
                    end = TaskEnd::Free;
                }
            }
        }
        od.quake = Some(quake);
        t.overdrive = Some(od);
        end
    }

    /// 100027d0 (kind 1): after its delay the motion blur, from 0x50 down to none.
    pub(super) fn quake_blur(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(q) = t.overdrive.as_mut().and_then(|od| od.quake.as_mut()) else { return TaskEnd::Free };
        if q.blur_delay > 0 {
            q.blur_delay -= 1;
            return TaskEnd::Keep;
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.blur(BLUR * q.blur_left / BLUR_FRAMES);
        }
        if q.blur_left == 0 {
            return TaskEnd::Free;
        }
        q.blur_left -= 1;
        TaskEnd::Keep
    }

    /// 10001da0 (kind 2): the attacker's motions (10006024) and the parts; then the characters of draw situation 1 (0x44c:
    /// Ch_DrawMainEffect). With both done and every target down, the bodies' situations go back and three frames are left.
    pub(super) fn quake_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let down = od.quake.as_ref().is_none_or(|q| q.thrown.iter().all(|one| one.done));
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        self.draw_situation(h, 1);
        if none && moved && down {
            if let Some(api) = h.api.as_deref_mut() {
                draw_situations(api, 0);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 830cd0 (Ch_SysDrawSetSituation → 6564a0): the characters leave the scene this frame, and those of this draw
    /// situation are drawn at this point of the effects' draws.
    pub(super) fn draw_situation(&mut self, h: &mut Host, situation: u8) {
        if situation == 0 {
            return;
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.characters_apart(true);
        }
        self.render.push(RenderCall::Situation(situation));
    }
}

/// 0x51c (705db0): the inverse of a turn and a place: its rows as columns, the place seen from it.
pub(super) fn rigid_inverse(m: &[f32; 16]) -> [f32; 16] {
    let x = -(m[13] * m[1] + m[12] * m[0] + m[14] * m[2]);
    let y = -(m[6] * m[14] + m[4] * m[12] + m[5] * m[13]);
    let z = -(m[9] * m[13] + m[8] * m[12] + m[10] * m[14]);
    [m[0], m[4], m[8], 0.0, m[1], m[5], m[9], 0.0, m[2], m[6], m[10], 0.0, x, y, z, 1.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inverse_takes_the_place_back() {
        let mut m = rot_y(&IDENTITY, 0.7);
        m[12..15].copy_from_slice(&[3.0, -2.0, 5.0]);
        let back = apply4(&rigid_inverse(&m), [3.0, -2.0, 5.0, 1.0]);
        assert!(back[..3].iter().all(|v| v.abs() < 1e-5), "{back:?}");
    }
}
