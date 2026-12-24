//! Foes' own spells on the toolkit's frame: magic_0338 (a burst on the first target whose drops leave marks on the ground)
//! magic_0377 (smoke pouring from the attacker, then a cloud settling on every target), magic_0177 (a part from the
//! attacker and two on every target), magic_0180 (a bolt with a trail, shedding puffs, that bursts on the first target) and
//! magic_0474 (a huge part from the attacker while the light goes down, one on the first target). Decompiles:
//! work/decomp/magic0338, magic0377, magic0177, magic0180, magic0474.

use super::battle_magic::{Callback, Job, Toolkit};
use super::drain::random_one;
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{Fade, OverdriveState, Trail, turned};
use super::sdk::{Frame, TaskEnd};
use super::timeline::{Sprite, SpritePool, shape_frame_step};
use super::{RenderCall, SpriteDraw};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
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

/// 0177: the attacker's part's size, those of a target's two, the attacker's motions and sounds.
const REACH_SCALES: [u32; 3] = [0x1000_426c, 0x1000_4270, 0x1000_4274];
const REACH_MOTIONS: u32 = 0x1000_50dc;
const REACH_SOUNDS: u32 = 0x1000_50fc;

/// 0180: its parts' size, the attacker's motions, the sounds of its part and of the burst; the bolt's speed, the frames
/// before it leaves, its size, the puffs there can be and those of a frame.
const BOLT_SCALE: u32 = 0x1000_6214;
const BOLT_MOTIONS: u32 = 0x1000_70f4;
const BOLT_SOUNDS: u32 = 0x1000_7114;
const BURST_AT_SOUNDS: u32 = 0x1000_70dc;
const BOLT_SPEED: f32 = 8.0;
const BOLT_WAIT: i32 = 0x1c;
const BOLT_SIZE: f32 = f32::from_bits(0x3d4c_cccd);
const PUFFS: usize = 0x80;
const PUFFS_A_FRAME: usize = 4;

/// 0474: the attacker's part's size, the target's (another on an aeon), the attacker's motions by its stance (four
/// lists), the two parts' sounds.
const LOOM_SCALE: u32 = 0x1000_52a0;
const LOOM_TARGET_SCALE: u32 = 0x1000_5294;
const LOOM_AEON_SCALE: u32 = 0x1000_5298;
const LOOM_MOTIONS: u32 = 0x1000_6020;
const LOOM_SOUNDS: u32 = 0x1000_65c0;
const LOOM_TARGET_SOUNDS: u32 = 0x1000_6088;
/// The battle record's byte for the stance (0x85c).
const STANCE: usize = 0x420;

impl Effect {
    /// 0177's 10002f00: part record 0 at the attacker (0x14 frames on, 3 lower, 15 before it) with its motions; 0x23 on, for
    /// each target record 1 at its option point 6's height, turned against its facing, each landing every hit, and record
    /// 2 on its ground, turned to the attacker, 4 out.
    pub(super) fn reach_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let targets = t.frame.targets.clone();
        let own = self.file_part(&mut t.frame, h, 0, REACH_SCALES[0], 0x14, None);
        let sounds = self.file_sounds(&mut t.frame, REACH_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let here = api.chr_position(targets.attacker_handle);
        let p = &mut t.frame.parts[own];
        p.offset = [here[0], here[1] + 3.0, here[2], 1.0];
        p.turn[1] = turned(api.chr_facing(targets.attacker_handle));
        p.origin[2] = -15.0;
        p.sounds = Some(sounds);
        for k in 0..targets.slots.len() {
            let handle = targets.handle(k as i32);
            let hit = self.file_part(&mut t.frame, h, 1, REACH_SCALES[1], 0x23, Some((0, Callback::AllHits)));
            let under = self.file_part(&mut t.frame, h, 2, REACH_SCALES[2], 0x23, None);
            let Some(api) = h.api.as_deref() else { return };
            let at = api.chr_position(handle);
            let p = &mut t.frame.parts[hit];
            p.offset = [at[0], api.chr_point(handle, 6)[1], at[2], 1.0];
            p.turn[1] = turned(api.chr_facing(handle));
            let p = &mut t.frame.parts[under];
            p.offset = [at[0], api.chr_ground(handle), at[2], 1.0];
            p.turn[1] = turned(f64::from(here[2] - at[2]).atan2(f64::from(here[0] - at[0])) as f32);
            p.origin[2] = -4.0;
        }
        od.motions = motions(t, REACH_MOTIONS);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 0180's 100042f0: part record 0 (0x18 frames on) 8 over the attacker's place and 10.5 out toward the first target,
    /// with its motions; from there, 0x1c frames on, the bolt to the target's option point 6.
    pub(super) fn bolt_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (attacker, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let own = self.file_part(&mut t.frame, h, 0, BOLT_SCALE, 0x18, None);
        let sounds = self.file_sounds(&mut t.frame, BOLT_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(attacker), api.chr_position(target));
        let to = [there[0], api.chr_point(target, 6)[1], there[2], 1.0];
        let way = turned(f64::from(to[2] - here[2]).atan2(f64::from(to[0] - here[0])) as f32);
        let out = apply4(&rot_y(&IDENTITY, way), [-0.5, 0.0, -10.5, 1.0]);
        let from = [here[0] + out[0], here[1] - 8.0 + out[1], here[2] + out[2], 1.0];
        let turn = turned(api.chr_facing(attacker));
        let p = &mut t.frame.parts[own];
        p.offset = from;
        p.turn[1] = turn;
        p.sounds = Some(sounds);
        let shape = self.space.u32(self.space.u32(self.group + 0x18));
        let d: [f32; 3] = std::array::from_fn(|c| to[c] - from[c]);
        let level = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
        let pitch = f64::from(d[1]).atan2(level) as f32;
        let yaw = turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32);
        od.bolt = Some(Box::new(Bolt {
            shape,
            animating: true,
            frame: -1,
            frame_time: 0x200,
            at: from,
            to,
            step: apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, -BOLT_SPEED, 0.0]),
            wait: BOLT_WAIT,
            turn,
            landed: false,
            trail: Trail {
                colour_from: [0x80, 0x80, 0x80, 0x60],
                width_to: f32::from_bits(0x3dcc_cccd),
                spacing: f32::from_bits(0x3f4c_cccd),
                ..Trail::new(shape, from, 0x40)
            },
        }));
        t.frame.tasks.add(0, Job::Bolt);
        od.motions = motions(t, BOLT_MOTIONS);
        od.sprites = Some(SpritePool::with_size(PUFFS));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::PlainEnd);
    }

    /// 0180's 100027e0, then 10002a20: the bolt 8 a frame toward its target, drawn over its trail and shedding puffs;
    /// there, the burst, and its trail runs out, half as long each frame.
    pub(super) fn bolt_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(mut s) = od.bolt.take() else { return TaskEnd::Free };
        let flags = od.sprites.as_ref().map_or(0, |p| p.param_flags);
        let end = self.bolt_frame(t, h, &mut s, flags);
        if let Some(od) = t.overdrive.as_mut() {
            od.bolt = Some(s);
        }
        end
    }

    fn bolt_frame(&mut self, t: &mut Toolkit, h: &mut Host, s: &mut Bolt, flags: u32) -> TaskEnd {
        if s.landed {
            if s.trail.count < 1 {
                return TaskEnd::Free;
            }
            s.trail.count = (s.trail.count as f32 * 0.5) as i32;
            self.draw_trail_back(&mut s.trail, BOLT_SIZE, 0, flags, s.to, h);
            return TaskEnd::Keep;
        }
        if s.wait > 0 {
            s.wait -= 1;
            return TaskEnd::Keep;
        }
        let next = if s.wait == 0 { s.at } else { std::array::from_fn(|c| s.at[c] + s.step[c]) };
        let d: [f32; 3] = std::array::from_fn(|c| next[c] - s.to[c]);
        let away = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        if away <= BOLT_SPEED {
            s.at = s.to;
            s.landed = true;
            self.bolt_burst(t, h, s);
        } else {
            s.wait = -1;
            s.at = next;
            if let Some(mut pool) = t.overdrive.as_mut().and_then(|od| od.sprites.take()) {
                self.bolt_puffs(&mut pool, h, s.at);
                if let Some(od) = t.overdrive.as_mut() {
                    od.sprites = Some(pool);
                }
            }
            self.draw_bolt(s, h, flags);
        }
        self.draw_trail_back(&mut s.trail, BOLT_SIZE, 0, flags, s.at, h);
        TaskEnd::Keep
    }

    /// 0180's 10004a80: part record 1 where the bolt lands, turned the other way round, with every hit.
    fn bolt_burst(&mut self, t: &mut Toolkit, h: &mut Host, s: &Bolt) {
        let i = self.file_part(&mut t.frame, h, 1, BOLT_SCALE, 0, Some((0, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, BURST_AT_SOUNDS);
        let turn = s.turn + PI;
        let p = &mut t.frame.parts[i];
        p.offset = s.to;
        p.turn[1] = if turn > PI { turn - TAU } else { turn };
        p.sounds = Some(sounds);
    }

    /// 0180's 10004870: four puffs about the bolt, drifting apart.
    fn bolt_puffs(&self, pool: &mut SpritePool, h: &mut Host, at: [f32; 4]) {
        let shape = self.space.u32(self.space.u32(self.group + 0x18) + 4);
        for _ in 0..PUFFS_A_FRAME {
            let Some(n) = pool.take() else { return };
            let s = &mut pool.sprites[n];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = at;
            for c in 0..3 {
                s.position[c] += h.vu.sym(1.0);
            }
            s.velocity = std::array::from_fn(|_| (random_one(h) - 1.5) * 0.5);
            s.angle = 0.0;
            s.scale = (h.vu.unit(0.5) + 1.0) * 0.05;
            s.life = 0x10;
            s.fade_frames = 0x10;
            s.colour_to[3] = 0;
        }
    }

    /// 0180's 10001080: the bolt's sprite through the camera.
    fn draw_bolt(&mut self, s: &mut Bolt, h: &Host, param_flags: u32) {
        let record =
            shape_frame_step(&self.space, s.shape, &mut s.animating, &mut s.frame, &mut s.frame_time);
        let mut matrix = IDENTITY;
        (matrix[0], matrix[5], matrix[10]) = (BOLT_SIZE, BOLT_SIZE, BOLT_SIZE);
        matrix[12..16].copy_from_slice(&apply4(&h.view, s.at));
        let sprites = s.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
        let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
        self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
            // (Its trail's 0x40 entries come before it.)
            index: 0x40,
            shape: s.shape,
            frame: s.frame as u16,
            param_flags,
            colour: [0x80; 4],
            matrix,
            work_matrix: None,
            create: super::programs::blend_state(blend),
        })));
    }

    /// 0474's 100013e0: part record 0 at the attacker (20 up, 150 before it) with the motions of its stance; record 1 on the
    /// first target 0x3c frames on with every hit, larger on an aeon, when the screen flashes too; the light down to a half
    /// over 30 frames and, from the 80th, up again.
    pub(super) fn loom_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (attacker, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let aeon = (8..18).contains(&slot);
        let own = self.file_part(&mut t.frame, h, 0, LOOM_SCALE, 0, None);
        let sounds = self.file_sounds(&mut t.frame, LOOM_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(attacker);
        let p = &mut t.frame.parts[own];
        p.offset = [at[0], at[1] - 20.0, at[2], 1.0];
        p.turn[1] = turned(api.chr_facing(attacker));
        p.origin[2] = -150.0;
        p.sounds = Some(sounds);
        if aeon {
            od.fades.push(Fade {
                from: [0xff, 0xff, 0xff, 0x80],
                to: [0xff, 0xff, 0xff, 0],
                delay: 0x3c,
                left: 0x28,
                frames: 0x28,
                hold: 0,
                blend: 0x48,
            });
            t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        }
        let scale = if aeon { LOOM_AEON_SCALE } else { LOOM_TARGET_SCALE };
        let hit = self.file_part(&mut t.frame, h, 1, scale, 0x3c, Some((0, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, LOOM_TARGET_SOUNDS);
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(target);
        let p = &mut t.frame.parts[hit];
        p.offset = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
        p.turn[1] = turned(api.chr_facing(target));
        p.sounds = Some(sounds);
        let stance = api.record_u8(t.frame.targets.attacker, STANCE) as i8;
        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        self.add_light(t, 0.5, 1.0, 0x1e, 0x50);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        let list = self.space.u32(LOOM_MOTIONS.wrapping_add_signed(i32::from(stance) * 4));
        od.motions = motions(t, list);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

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

/// 0180's bolt: the shape it plays, where it is and goes, its step; the frames before it leaves (-1 once it moves), its
/// part's turn, whether it is there, its trail.
#[derive(Debug, Clone, PartialEq)]
pub struct Bolt {
    shape: u32,
    animating: bool,
    frame: i16,
    frame_time: i16,
    at: [f32; 4],
    to: [f32; 4],
    step: [f32; 4],
    wait: i32,
    turn: f32,
    pub(super) landed: bool,
    trail: Trail,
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
        for (magic, records) in
            [(338, 3), (377, 2), (571, 1), (572, 1), (177, 3), (180, 2), (200, 1), (474, 2)]
        {
            let file = vfs.read(&format!("FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..records {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            if magic == 177 {
                assert_eq!(REACH_SCALES.map(|a| e.space.f32(a)), [0.04, 0.15, 0.36]);
                assert_eq!(
                    [0, 8, 16, 24].map(|o| e.space.u32(REACH_MOTIONS + o)),
                    [0xba, 0xbb, 0xbc, u32::MAX]
                );
            }
            if magic == 180 {
                assert_eq!(e.space.f32(BOLT_SCALE), 0.03);
                assert_eq!(
                    [0, 8, 16, 24].map(|o| e.space.u32(BOLT_MOTIONS + o)),
                    [0xb2, 0xb3, 0xb4, u32::MAX]
                );
                let shapes = e.space.u32(e.group + 0x18);
                assert!([0, 4].iter().all(|o| e.space.u32(shapes + o) != 0));
            }
            if magic == 474 {
                let scales = [LOOM_SCALE, LOOM_TARGET_SCALE, LOOM_AEON_SCALE].map(|a| e.space.f32(a));
                assert_eq!(scales, [0.8, 0.12, 0.179_999_99]);
                let lists = [0, 4, 8, 12].map(|o| e.space.u32(LOOM_MOTIONS + o));
                assert_eq!(lists, [0x1000_65d8, 0x1000_60b0, 0x1000_6034, 0x1000_60a0]);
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
