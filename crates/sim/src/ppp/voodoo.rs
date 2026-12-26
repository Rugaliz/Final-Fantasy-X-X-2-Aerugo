//! magic_0275 on the toolkit's frame: Voodoo. A doll of the first target, an aeon, a dark copy of its body standing still,
//! grows out of a circle before the attacker; its staff strikes, the aeon takes the hits, and the doll is squashed to
//! nothing. Decompile: work/decomp/magic0275.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::monster_moves::half_turned;
use super::overdrives::{OverdriveState, turned};
use super::sdk::{Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_y};

/// The dolls' sizes by the target's slot (10006778).
const SIZES: u32 = 0x1000_6778;
/// The sizes of its parts: the circles', the blow's, the target's.
const CIRCLE: u32 = 0x1000_5308;
const BLOW: u32 = 0x1000_530c;
const STRUCK: u32 = 0x1000_5310;
/// The slots of Valefor, whose doll stands in another motion, and of Anima, whose doll is without its lower body.
const VALEFOR: u8 = 8;
const ANIMA: u8 = 13;
/// The way the doll looks.
const FACING: f32 = f32::from_bits(0x3fc8_f5c3);
/// The frames the doll waits, grows, stands and is squashed for.
const WAITS: i32 = 0x32;
const GROWS: i32 = 0x3c;
const STANDS: i32 = 0x5a;
const SQUASHED: i32 = 0x28;

/// What the doll does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    Waits,
    Grows,
    Stands,
    Squashed,
    Gone,
}

/// The doll: its body, its place and its circle's turn, its full size, what it does and for how long.
#[derive(Debug, Clone, PartialEq)]
pub struct Doll {
    body: u32,
    place: [f32; 4],
    turn: f32,
    size: f32,
    does: Does,
    left: i32,
}

impl Doll {
    /// Its size now, wide and high.
    fn now(&self) -> [f32; 2] {
        let left = self.left as f32;
        match self.does {
            Does::Grows if self.left > 0 => {
                let k = left / GROWS as f32;
                [((1.0 - k) + k * 0.0) * self.size; 2]
            }
            Does::Squashed => {
                let k = left / SQUASHED as f32;
                [((1.0 - k) * 2.0 + k) * self.size, ((1.0 - k) * 0.0 + k) * self.size]
            }
            _ => [self.size; 2],
        }
    }
}

impl Effect {
    /// 100036a0.
    pub(super) fn voodoo_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let attacker = t.frame.targets.attacker_handle;
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let circle = self.file_part(&mut t.frame, h, 2, CIRCLE, WAITS, None);
        let size = self.space.f32(SIZES + 4 * u32::from(slot));
        let Some(api) = h.api.as_deref_mut() else { return };
        let turn = turned(api.chr_facing(attacker));
        let at = api.chr_position(attacker);
        let ground = api.chr_ground(attacker);
        let p = &mut t.frame.parts[circle];
        p.offset = [at[0], ground - 1.0, at[2], 1.0];
        p.origin[2] = -6.0;
        p.turn[1] = turn;
        let before = apply4(&rot_y(&IDENTITY, turn), [0.0, 0.0, -6.0, 1.0]);
        let place = [at[0] + before[0], ground + before[1], at[2] + before[2], 1.0];
        // 10003f90: the copy, held at the start of its motion, drawn as no clipped body.
        let body = api.effect_body(api.chr_id(slot) as u16);
        api.set_texture_base(body, false, -1, 0x3c00);
        api.set_texture_base(body, true, -1, 12000);
        if slot == ANIMA {
            // (The original draws this doll among the effects, its lower body hidden for that draw alone: its render
            // instance shares its parts' marks with Anima's own.)
            api.set_part_hidden(body, 1, 1);
            api.set_part_hidden(t.frame.targets.handle(0), 1, 0);
        }
        api.chr_motion_repeat(body, 0);
        api.own_body_motion(body, if slot == VALEFOR { 0x12 } else { 0x10 });
        api.set_body_motion_speed(body, 0);
        api.set_chr_clip(body, false);
        api.chr_bit13(body, true);
        api.hsv_make(body);
        api.set_body_scale(body, 7, [0.0; 3]);
        od.doll = Some(Doll { body, place, turn: half_turned(turn), size, does: Does::Waits, left: WAITS });
        t.frame.tasks.add(0, Job::Doll);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6114);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_60f4);
        t.frame.tasks.add(2, Job::DollEnd);
    }

    /// 10003a40.
    pub(super) fn doll_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut doll) = t.overdrive.as_mut().and_then(|od| od.doll.take()) else { return TaskEnd::Free };
        doll.left -= 1;
        let mut waits = false;
        match doll.does {
            Does::Waits => {
                waits = true;
                if doll.left == 0 {
                    (doll.does, doll.left) = (Does::Grows, GROWS);
                }
            }
            Does::Grows if doll.left == 0 => {
                let [x, y, z, w] = doll.place;
                let blow = self.file_part(&mut t.frame, h, 3, BLOW, 0x55, None);
                t.frame.parts[blow].offset = [x, y - 4.5, z, w];
                t.frame.parts[blow].turn[1] = doll.turn;
                let hits = Some((0, Callback::AllHits));
                let struck = self.file_part(&mut t.frame, h, 0, STRUCK, 0x5f, hits);
                let sounds = self.file_sounds(&mut t.frame, 0x1000_60dc);
                if let Some(api) = h.api.as_deref() {
                    let target = t.frame.targets.handle(0);
                    let at = api.chr_position(target);
                    let p = &mut t.frame.parts[struck];
                    p.offset = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
                    p.turn[1] = turned(api.chr_facing(target));
                    p.sounds = Some(sounds);
                }
                (doll.does, doll.left) = (Does::Stands, STANDS);
            }
            Does::Stands if doll.left == 0 => {
                let [x, y, z, w] = doll.place;
                let circle = self.file_part(&mut t.frame, h, 1, CIRCLE, 0, None);
                t.frame.parts[circle].offset = [x, y - 1.0, z, w];
                t.frame.parts[circle].turn[1] = doll.turn;
                (doll.does, doll.left) = (Does::Squashed, SQUASHED);
            }
            Does::Squashed if doll.left == 0 => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.free_effect_body(doll.body);
                }
                doll.does = Does::Gone;
            }
            _ => {}
        }
        let gone = doll.does == Does::Gone;
        if !waits
            && !gone
            && let Some(api) = h.api.as_deref_mut()
        {
            let [wide, high] = doll.now();
            let [x, y, z, _] = doll.place;
            api.place_chr(doll.body, [x, y, z]);
            api.set_body_scale(doll.body, 7, [wide, high, wide]);
            api.set_chr_facing(doll.body, FACING);
            api.hsv_set(doll.body, 0, -0x80, -0x20, 0);
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.doll = Some(doll);
        }
        if gone { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 10003a00: the motions and the parts; with both done and the doll gone three frames are left.
    pub(super) fn doll_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let gone = od.doll.as_ref().is_none_or(|d| d.does == Does::Gone);
        t.overdrive = Some(od);
        if self.toolkit_parts(t, h) && moved && gone {
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_doll_grows_and_is_squashed() {
        let doll = |does, left| Doll { body: 0, place: [0.0; 4], turn: 0.0, size: 0.5, does, left }.now();
        assert_eq!(doll(Does::Grows, 30), [0.25, 0.25]);
        assert_eq!(doll(Does::Stands, STANDS), [0.5, 0.5]);
        assert_eq!(doll(Does::Squashed, 20), [0.75, 0.25]);
    }

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0275.dll")).unwrap();
        let e = Effect::load(275, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for n in 0..4 {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "record {n}");
        }
        assert_eq!([CIRCLE, BLOW, STRUCK].map(|a| e.space.f32(a)), [0.05, 0.1, 0.18]);
        assert_eq!([8, 13, 17].map(|slot| e.space.f32(SIZES + 4 * slot)), [0.15, 0.04, 0.4]);
    }
}
