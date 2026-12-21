//! Spiral Cut under water (magic_0447): the attacker swims to the target along a curve, strikes, and swims back.
//! Decompile: work/decomp/magic0447. The set-up, the end and the tasks are Spiral Cut's own (overdrives.rs).

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, OverdriveState, curve, turned, turned_by};
use super::sdk::SoundSeq;

const SCALE: u32 = 0x1000_6314;
const STRIKE_SOUNDS: u32 = 0x1000_71b8;
const LIMIT_SOUNDS: u32 = 0x1000_78bc;
const SWIM_FRAMES: i32 = 0x1e;
/// The curve's three weights on the way.
const WEIGHTS: [f32; 3] = [0.9, 0.2, 0.05];

impl Effect {
    /// 10004cb0: the way from the attacker's place to the first target's, short of it by its reach + 3 along the
    /// facing, over 30 frames; the weapon's after-image on; the light from 1.0 to 0.5 over 20.
    pub(super) fn swim_out(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let first = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(api) = h.api.as_deref_mut() else { return };
        let at = api.chr_position(t.frame.targets.handle(0));
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let back = turned_by(facing, [0.0, 0.0, api.reach(first) + 3.0, 1.0]);
        od.dest = [at[0] + back[0], at[1] + back[1], at[2] + back[2], 1.0];
        od.swim = [od.place, od.dest];
        od.count = SWIM_FRAMES;
        t.kept.fog_limit = api.fog_limit();
        if let Some(m) = h.et.as_deref_mut() {
            od.after_image = m.weapon_afterimage(t.frame.targets.attacker_handle);
        }
        self.add_light(t, 1.0, 0.5, 0x14, 0);
    }

    /// 10004f60, every frame: the attacker along the way.
    pub(super) fn swim_step(t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if od.count > 0 {
            od.count -= 1;
        }
        let k = od.count as f32 / SWIM_FRAMES as f32;
        let [from, to] = od.swim;
        let at = |c: usize| curve(k, from[c], to[c], WEIGHTS);
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(t.frame.targets.attacker, [at(0), at(1), at(2), 1.0]);
        }
    }

    /// 10005290: part 3 (part 1 with the limit) at the first target's point 0x10, turned to the facing, every hit
    /// landing on its frame 2; its sounds; a white fade over 20; the light from 0.5 to 1.0 over 30 after 35.
    pub(super) fn swim_strike(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (record, events) = if od.limit { (1, LIMIT_SOUNDS) } else { (3, STRIKE_SOUNDS) };
        let scale = self.file_f32(SCALE);
        let mut p = self.start_sdk_part(h, record, scale, 2, Some(Callback::AllHits));
        let Some(api) = h.api.as_deref_mut() else { return };
        p.offset = api.chr_point(t.frame.targets.handle(0), 0x10);
        p.offset[3] = 1.0;
        p.turn[1] = od.facing;
        t.frame.sounds.push(SoundSeq { file: self.layout.oef2, events, ..SoundSeq::default() });
        p.sounds = Some(t.frame.sounds.len() - 1);
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0x80, 0x80, 0x80, 0],
            delay: 0,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        self.add_light(t, 0.5, 1.0, 0x1e, 0x23);
    }

    /// 10005430: the way back, over 30 frames.
    pub(super) fn swim_back(od: &mut OverdriveState) {
        od.swim = [od.dest, od.place];
        od.count = SWIM_FRAMES;
    }
}

#[cfg(test)]
mod tests {
    use crate::ppp::overdrives::{Overdrive, layout};

    /// Every function the file's timeline names has its handler (the game's files: skipped without them).
    #[test]
    fn the_timeline_is_whole() {
        let Some((o, _, _)) = layout(447) else { panic!("no layout") };
        assert_eq!(o.kind, Overdrive::SpiralCutWater);
        for f in [0x1000_4cb0, 0x1000_4f60, 0x1000_5290, 0x1000_5430, 0x1000_54b0] {
            assert!(o.kind.handler(f).is_some(), "{f:#x}");
        }
    }

    /// Energy Rain under water (449): its six timeline functions (the rise, the swim up, the air, the flash, the
    /// beams, the finale).
    #[test]
    fn energy_rain_under_water_has_its_timeline() {
        let Some((o, _, l)) = layout(449) else { panic!("no layout") };
        assert_eq!(o.kind, Overdrive::EnergyRain);
        assert_eq!((o.script, l.oef2), (0x1000_a928, 0x1000_be00));
        for f in [0x1000_5660, 0x1000_5850, 0x1000_5cf0, 0x1000_6060, 0x1000_6670, 0x1000_7150] {
            assert!(o.kind.handler(f).is_some(), "{f:#x}");
        }
    }

    /// Slice & Dice under water (448): 391's handlers on its own four timeline functions.
    #[test]
    fn slice_and_dice_under_water_has_its_timeline() {
        let Some((o, _, l)) = layout(448) else { panic!("no layout") };
        assert_eq!(o.kind, Overdrive::SliceDice);
        assert_eq!((o.script, l.oef2), (0x1000_9174, 0x1000_9ff0));
        for f in [0x1000_4e80, 0x1000_6440, 0x1000_7100, 0x1000_74b0] {
            assert!(o.kind.handler(f).is_some(), "{f:#x}");
        }
    }
}
