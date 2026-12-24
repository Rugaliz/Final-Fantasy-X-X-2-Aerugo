//! Foes' own spells on the toolkit's frame: magic_0338 (a burst on the first target whose drops leave marks on the ground)
//! and magic_0377 (smoke pouring from the attacker, then a cloud settling on every target). Decompiles:
//! work/decomp/magic0338, magic0377.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned};
use super::sdk::{Frame, TaskEnd};
use super::timeline::{Sprite, SpritePool};
use crate::chr::elements::{IDENTITY, apply4, rot_y};
use std::f32::consts::{PI, TAU};

/// 0338: its parts' sizes (the burst, the drops, a mark on the ground), its sounds.
const BURST_SCALE: u32 = 0x1000_42ac;
const DROPS_SCALE: u32 = 0x1000_42a8;
const MARK_SCALE: u32 = 0x1000_42a4;
const BURST_SOUNDS: u32 = 0x1000_5068;
/// The program of the drops part whose objects are the drops, and the most marks there can be at a time.
const DROP: u8 = 2;
const MARKS: usize = 0x20;
/// What tells a mark's part (its driver's value).
const MARK: u32 = 0x6d61_726b;

/// 0377: its parts' size, the attacker's motions, the attacker's and the targets' sounds, the sprites there can be.
const SMOKE_SCALE: u32 = 0x1000_525c;
const SMOKE_MOTIONS: u32 = 0x1000_60dc;
const SMOKE_SOUNDS: u32 = 0x1000_60fc;
const CLOUD_SOUNDS: u32 = 0x1000_6578;
const SPRITES: usize = 0x200;
/// The frames before a target's cloud, those it comes for, and how high over the target.
const CLOUD_AFTER: i32 = 0x67;
const CLOUD_FOR: i32 = 0x1e;
const CLOUD_UP: f32 = 50.0;

impl Effect {
    /// 0338's 10001370: the burst and, 20 frames on, the drops at the first target's middle, turned against its facing.
    pub(super) fn spatter_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let target = t.frame.targets.handle(0);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(target);
        let half = api.body_scale(target)[1] * api.chr_model_height(target) * 0.5;
        let offset = [at[0], api.chr_point(target, 6)[1] - half + 6.0, at[2], 1.0];
        let turn = turned(api.chr_facing(target));
        let ground = api.chr_ground(target);
        let sounds = self.file_sounds(&mut t.frame, BURST_SOUNDS);
        let burst = self.file_part(&mut t.frame, h, 1, BURST_SCALE, 0, Some((0x28, Callback::AllHits)));
        let drops = self.file_part(&mut t.frame, h, 0, DROPS_SCALE, 0x14, None);
        for k in [burst, drops] {
            t.frame.parts[k].offset = offset;
            t.frame.parts[k].turn[1] = turn;
        }
        t.frame.parts[burst].sounds = Some(sounds);
        t.frame.parts[drops].object_call = Some(([DROP; 2], Callback::GroundMark(ground.to_bits())));
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0338's 100016e0: a drop that has reached the ground goes, and leaves a mark (part record 2) there, turned at random.
    pub(super) fn ground_mark(&mut self, f: &mut Frame<Job, Callback>, h: &mut Host, i: usize, ground: f32) {
        let drop = f.object;
        let p = &f.parts[i];
        let mut m = IDENTITY;
        (m[0], m[5], m[10]) = (p.part.place[8], p.part.place[9], p.part.place[10]);
        let mut m = rot_y(&m, p.turn[1]);
        m[12..15].copy_from_slice(&p.offset[..3]);
        let of = |k: u32| self.space.f32(drop + 0x100 + 4 * k) - self.space.f32(drop + 0xd0 + 4 * k);
        let at = apply4(&m, [of(0), of(1), of(2), 1.0]);
        if at[1] < ground {
            return;
        }
        if f.order.iter().filter(|&&k| f.parts[k].value == MARK).count() < MARKS {
            let n = self.file_part(f, h, 2, MARK_SCALE, 1, None);
            let p = &mut f.parts[n];
            p.value = MARK;
            p.turn[1] = h.vu.sym(TAU);
            p.offset = [at[0], ground - 0.5, at[2], 1.0];
        }
        self.space.set_u32(drop + 0xc, 0xffff_0000);
    }

    /// 0377's 100036d0: the attacker's part (23 frames on, 8 over its place, smoking) and motions; for each target a part
    /// with its hits 163 to 172 frames on, and a cloud over it.
    pub(super) fn smoke_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let targets = t.frame.targets.clone();
        let own = self.file_part(&mut t.frame, h, 0, SMOKE_SCALE, 0x17, None);
        let sounds = self.file_sounds(&mut t.frame, SMOKE_SOUNDS);
        if let Some(api) = h.api.as_deref() {
            let at = api.chr_position(targets.attacker_handle);
            let p = &mut t.frame.parts[own];
            p.offset = [at[0], at[1] - 8.0, at[2], 1.0];
            p.turn[1] = turned(api.chr_facing(targets.attacker_handle));
            p.each_frame = Some(Callback::Smoke);
            p.sounds = Some(sounds);
        }
        od.clouds.clear();
        for (k, &slot) in targets.slots.iter().enumerate() {
            let delay = h.crt.rand() % 10 + 0xa3;
            let hits = Some((10, Callback::TargetHits));
            let n = self.file_part(&mut t.frame, h, 1, SMOKE_SCALE, delay, hits);
            let sounds = self.file_sounds(&mut t.frame, CLOUD_SOUNDS);
            let handle = targets.handle(k as i32);
            let Some(api) = h.api.as_deref() else { return };
            let at = api.chr_position(handle);
            let p = &mut t.frame.parts[n];
            p.offset = [at[0], api.chr_point(handle, 6)[1], at[2], 1.0];
            p.turn[1] = turned(api.chr_facing(handle));
            p.value = u32::from(slot);
            p.sounds = Some(sounds);
            od.clouds.push(Cloud {
                over: [p.offset[0], p.offset[1] - CLOUD_UP, p.offset[2], 1.0],
                wait: CLOUD_AFTER,
                left: CLOUD_FOR,
            });
            t.frame.tasks.add(0, Job::Cloud(k));
        }
        od.motions = motions(t, SMOKE_MOTIONS);
        od.sprites = Some(SpritePool::with_size(SPRITES));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::PlainEnd);
    }

    /// 0377's 10003d20, every frame of the attacker's part until its 26th: four puffs from it, growing tenfold.
    pub(super) fn smoke_puffs(
        &self,
        pool: &mut SpritePool,
        f: &mut Frame<Job, Callback>,
        h: &mut Host,
        i: usize,
    ) {
        let p = &mut f.parts[i];
        if p.frames > 0x19 {
            p.each_frame = None;
        }
        for _ in 0..4 {
            let Some(n) = pool.take() else { return };
            let s = &mut pool.sprites[n];
            self.puff(s);
            s.position = p.offset;
            s.position[0] += h.vu.sym(4.0);
            s.position[1] += h.vu.sym(2.0) + 4.0;
            s.position[2] += h.vu.sym(4.0);
            s.velocity = [h.vu.sym(0.6), h.vu.unit(0.2), h.vu.sym(0.6)];
            s.angle = h.vu.sym(PI);
            s.acceleration = [0.0, -0.03, 0.0];
            s.scale = 0.07;
            s.grow_to = 10.0;
            s.grow_frames = 0x20;
            tint(s, h);
        }
    }

    /// 0377's 10003f00: a target's cloud, a puff a frame about the point over it, sinking.
    pub(super) fn cloud_step(&mut self, t: &mut Toolkit, h: &mut Host, k: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(c) = od.clouds.get_mut(k) else { return TaskEnd::Free };
        if c.wait > 0 {
            c.wait -= 1;
            return TaskEnd::Keep;
        }
        c.left -= 1;
        if c.left < 1 {
            return TaskEnd::Free;
        }
        let over = c.over;
        let Some(pool) = od.sprites.as_mut() else { return TaskEnd::Free };
        let Some(n) = pool.take() else { return TaskEnd::Keep };
        let s = &mut pool.sprites[n];
        self.puff(s);
        s.position = over;
        s.position[0] += h.vu.sym(20.0);
        s.position[1] += h.vu.sym(5.0);
        s.position[2] += h.vu.sym(20.0);
        s.velocity = [h.vu.sym(0.1), h.vu.unit(0.5) + 0.5, h.vu.sym(0.1)];
        s.angle = h.vu.sym(PI);
        s.acceleration = [0.0, -0.0005, 0.0];
        s.scale = (h.vu.sym(0.2) + 1.0) * 0.7;
        tint(s, h);
        TaskEnd::Keep
    }

    /// What every puff has: the file's first shape from its start, 80 frames to live and to fade over.
    fn puff(&self, s: &mut Sprite) {
        s.shape = self.space.u32(self.space.u32(self.group + 0x18));
        s.animating = true;
        s.frame = -1;
        s.frame_time = 0x200;
        s.damping = 1.0;
        s.life = 0x50;
        s.fade_frames = 0x50;
    }
}

/// A puff's colour: grey with little blue, a little more or less of it, fading out.
fn tint(s: &mut Sprite, h: &mut Host) {
    let blue = (h.crt.rand() & 0xf) as u8 + 0x38;
    s.colour_from = [0xb0, 0xb0, blue, 0x60];
    s.colour_to = [0xb0, 0xb0, blue, 0];
}

/// A target's cloud: where it comes from, the frames before it and those it still comes for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cloud {
    over: [f32; 4],
    wait: i32,
    left: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        for (magic, records) in [(338, 3), (377, 2), (571, 1), (572, 1)] {
            let file = vfs.read(&format!("FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..records {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            if magic == 338 {
                assert_eq!(
                    [BURST_SCALE, DROPS_SCALE, MARK_SCALE].map(|a| e.space.f32(a)),
                    [0.07, 0.03, 0.01]
                );
            }
            if magic == 377 {
                assert_eq!(e.space.f32(SMOKE_SCALE), 0.15);
                assert_eq!(
                    [0, 8, 16, 24].map(|o| e.space.u32(SMOKE_MOTIONS + o)),
                    [0xb2, 0xb3, 0xb4, u32::MAX]
                );
            }
        }
    }
}
