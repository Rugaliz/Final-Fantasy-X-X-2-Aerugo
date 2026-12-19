//! The thrown items on the toolkit's frame, two programs of five files each, the same code in every one: 0241 (Grenade
//! and Frag Grenade on one target), 0650 (Sleeping and Dream Powder), 0652 and 0653 (Silence Grenade, Smoke Bomb), 0656
//! (Petrify Grenade); 0242, 0651, 0654, 0655 and 0657 the same items on several. The attacker's motion; the item (part
//! record 0) from its hand along an arc to the targets in twenty frames; the burst (record 1) there with every target's
//! hits. The second program's item leaves a trail. Decompiles: work/decomp/magic0241, magic0242.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::{arc, motions};
use super::overdrives::{OverdriveState, turned};
use super::sdk::TaskEnd;
use super::timeline::SpritePool;

/// Where one of the two programs keeps its tables and constants.
struct Data {
    motions: u32,
    /// By the attacker's slot: the frames to the throw, and the element of the body it leaves from.
    waits: u32,
    hands: u32,
    item_scale: u32,
    item_sounds: u32,
    burst_scale: u32,
    burst_sounds: u32,
    /// The way gone a frame.
    step: u32,
}

const ONE: Data = Data {
    motions: 0x1000_5024,
    waits: 0x1000_5034,
    hands: 0x1000_54fc,
    item_scale: 0x1000_424c,
    item_sounds: 0x1000_54e0,
    burst_scale: 0x1000_4250,
    burst_sounds: 0x1000_5090,
    step: 0x1000_4248,
};

const SEVERAL: Data = Data {
    motions: 0x1000_60dc,
    waits: 0x1000_6104,
    hands: 0x1000_6574,
    item_scale: 0x1000_524c,
    item_sounds: 0x1000_6558,
    burst_scale: 0x1000_5254,
    burst_sounds: 0x1000_60ec,
    step: 0x1000_5248,
};

/// A body 0241's burst stands at by itself (0x618's id), whoever else is a target.
const LONE_BODY: u32 = 0x1066;

/// The trail's sprites and how many a frame adds.
const TRAIL: usize = 0x80;
const TRAIL_A_FRAME: usize = 4;

/// The item under way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Throw {
    /// The frames to the throw; the element it leaves from.
    wait: i32,
    hand: u32,
    part: usize,
    from: [f32; 4],
    to: [f32; 4],
    along: f32,
    step: f32,
}

impl Effect {
    /// 10001340 (0241) and 10003680 (0242): the item beside the attacker until it is thrown, the burst 0x14 frames after
    /// the throw, the motions, the flight, the end.
    fn throw_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        data: &Data,
        several: bool,
    ) {
        od.ended = false;
        let (attacker, slot) = (t.frame.targets.attacker_handle, u32::from(t.frame.targets.attacker));
        let wait = self.space.u32(data.waits + slot * 4) as i32;
        let hand = self.space.u32(data.hands + slot * 4);
        let Some(api) = h.api.as_deref() else { return };
        let (at, turn) = (api.chr_position(attacker), turned(api.chr_facing(attacker)));
        // 10001a70 / 100011d0: the targets' middle.
        let targets = &t.frame.targets;
        let n = targets.slots.len();
        let mut amid = [0.0f32; 3];
        for k in 0..n {
            let p = api.chr_position(targets.handle(k as i32));
            amid = std::array::from_fn(|c| amid[c] + p[c]);
        }
        let mut amid = amid.map(|v| v / n as f32);
        if !several {
            // The last target of that body; the burst 2 over the first target's ground.
            for k in (0..n).filter(|&k| api.chr_id(targets.slots[k]) == LONE_BODY) {
                amid = api.chr_position(targets.handle(k as i32));
            }
            amid[1] = api.chr_ground(targets.handle(0)) - 2.0;
        }
        let to = [amid[0], amid[1], amid[2], 1.0];
        let f = &mut t.frame;
        let part = self.file_part(f, h, 0, data.item_scale, wait - 1, None);
        f.parts[part].offset = [at[0], at[1], at[2], 1.0];
        f.parts[part].turn[1] = turn;
        f.parts[part].sounds = Some(self.file_sounds(f, data.item_sounds));
        let i = self.file_part(f, h, 1, data.burst_scale, wait + 0x13, Some((0, Callback::AllHits)));
        f.parts[i].offset = to;
        f.parts[i].turn[1] = turn;
        f.parts[i].sounds = Some(self.file_sounds(f, data.burst_sounds));
        od.motions = motions(t, data.motions);
        let step = self.space.f32(data.step);
        od.throw = Some(Box::new(Throw {
            wait,
            hand,
            part,
            to,
            step,
            from: [at[0], at[1], at[2], 1.0],
            along: 0.0,
        }));
        if several {
            od.sprites = Some(SpritePool::with_size(TRAIL));
            t.frame.tasks.add(1, Job::SpriteParams);
            t.frame.tasks.add(0, Job::ItemFlight);
            t.frame.tasks.add(0, Job::Sprites);
            t.frame.tasks.add(2, Job::PlainEnd);
        } else {
            t.frame.tasks.add(0, Job::ItemFlight);
            t.frame.tasks.add(0, Job::PlainEnd);
        }
    }

    pub(super) fn throw_one_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.throw_set_up(t, od, h, &ONE, false);
    }

    pub(super) fn throw_several_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.throw_set_up(t, od, h, &SEVERAL, true);
    }

    /// 100018b0 (0241) and 10003aa0 (0242): after the wait the item goes a twentieth of its way a frame from the hand as
    /// it then is; there, it is gone. 0242's leaves four sprites of its trail each frame under way.
    pub(super) fn item_flight(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let end = match od.throw.take() {
            Some(mut w) => {
                let end = self.item_flight_step(t, &mut od, h, &mut w);
                od.throw = Some(w);
                end
            }
            None => TaskEnd::Free,
        };
        t.overdrive = Some(od);
        end
    }

    fn item_flight_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        w: &mut Throw,
    ) -> TaskEnd {
        if w.wait > 0 {
            w.wait -= 1;
            if w.wait > 0 {
                return TaskEnd::Keep;
            }
            let attacker = t.frame.targets.attacker_handle;
            match h.api.as_deref().and_then(|a| a.element_place(attacker, w.hand)) {
                Some(p) => w.from = [p[0], p[1], p[2], 1.0],
                None => log::error!("GAP: effect {}: the thrower's hand has no place yet", self.magic),
            }
        }
        let at = arc(w.from, w.to, w.along);
        t.frame.parts[w.part].offset = at;
        w.along += w.step;
        if w.along >= 1.0 {
            self.free_sdk_part(&mut t.frame, h, w.part);
            return TaskEnd::Free;
        }
        if let Some(pool) = od.sprites.as_mut() {
            self.item_trail(pool, h, at);
        }
        TaskEnd::Keep
    }

    /// Four sprites about `at` (up to 1 off it), drifting up to 0.25 each way, a hundredth the size, fading over 0x18
    /// frames; none when the pool is full.
    fn item_trail(&mut self, pool: &mut SpritePool, h: &mut Host, at: [f32; 4]) {
        // The environment's +0x24 (7169d0): the group's second list.
        let shape = self.space.u32(self.space.u32(self.group + 0x18));
        let mut dummy = super::Part::default();
        for _ in 0..TRAIL_A_FRAME {
            let Some(i) = pool.take() else { return };
            let off: [f32; 3] =
                self.run_part(h, false, &mut dummy, |r, _| std::array::from_fn(|_| r.vu_sym(1.0) as f32));
            // 0x4cc: a float in [1, 2) from the master generator.
            let drift: [f32; 3] = std::array::from_fn(|_| {
                let r = h.api.as_deref_mut().map_or(0, |x| x.effect_random());
                (f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000) - 1.5) * 0.5
            });
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [at[0] + off[0], at[1] + off[1], at[2] + off[2], at[3]];
            s.velocity = drift;
            s.angle = 0.0;
            s.scale = 0.01;
            s.life = 0x18;
            s.fade_frames = 0x18;
            s.colour_to[3] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file of the two programs has both part records, and its tables hold what the set-up reads.
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (files, data) in [([241, 650, 652, 653, 656], ONE), ([242, 651, 654, 655, 657], SEVERAL)] {
            for magic in files {
                let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
                let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
                let e = Effect::load(magic, &dll).unwrap();
                assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
                let list = e.space.u32(e.group + 0x10);
                for k in 0..2 {
                    assert_ne!(e.space.u32(list + 4 * k), 0, "{magic}: part record {k}");
                }
                assert_eq!(e.space.f32(data.item_scale), 0.12, "{magic}");
                assert_eq!(e.space.f32(data.burst_scale), 0.9, "{magic}");
                assert_eq!(e.space.f32(data.step), 0.05, "{magic}");
                if data.motions == SEVERAL.motions {
                    assert_ne!(e.space.u32(e.space.u32(e.group + 0x18)), 0, "{magic}: the trail's shape");
                }
                // Tidus's and Rikku's hands.
                assert_eq!(e.space.u32(data.hands), 0x2b, "{magic}");
                assert_eq!(e.space.u32(data.hands + 6 * 4), 0x2f, "{magic}");
                assert!((1..60).contains(&e.space.u32(data.waits + 6 * 4)), "{magic}");
            }
        }
    }
}
