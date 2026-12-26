//! Battle effects on the toolkit's frame whose attacker's body lunges at its first target: the piranhas' Gnaw (0199; m069
//! and m070: bsil03, cdsp00, cdsp07_01), through it while three bites splash there, and the Bomb's Self Destruct (0311;
//! m193: mihn00, mihn04), to blow up there; and Kimahri's Jump (0508; m112 in bsil04_00 and his own), there and back.
//! A foe's leap there and back (0200). Kimahri's Self-Destruct (0419). Bulldoze (0354): the attacker's run back to its place,
//! dust under it. Decompiles: work/decomp/magic0199, magic0311, magic0354, magic0419, magic0508.

use super::battle_magic::{Callback, Job, Toolkit};
use super::drain::random_one;
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{Fade, Overdrive, OverdriveState, Shake, turned};
use super::sdk::{Frame, Task, TaskEnd};
use super::timeline::SpritePool;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};

/// The lunges' frames (+0xa4) and their steps (+0x9c): Gnaw's 28, Self Destruct's 30.
const GNAW: (i32, f32) = (0x1c, f32::from_bits(0x3d12_4925));
const BOMB: (i32, f32) = (0x1e, f32::from_bits(0x3d08_8889));
/// How far along the way the curve's three middle points lie: Gnaw's and Self Destruct's, Jump's there and back.
const MIDDLE: [f32; 3] = [0.5, f32::from_bits(0x3f99_999a), f32::from_bits(0x3f7d_70a4)];
/// Kimahri's Self-Destruct's.
const RONSO: [f32; 3] = [0.25, 0.7, 1.0];
const JUMP: [f32; 3] = [0.2, 1.0, 1.0];
const JUMP_BACK: [f32; 3] = [0.1, f32::from_bits(0x3f99_999a), 1.0];
/// The characters Jump bursts on as on one in the air (10006650, up to its -1).
pub(super) const IN_THE_AIR: [u32; 7] = [0x1088, 0x1089, 0x108c, 0x1083, 0x108a, 0x1081, 0x1071];

/// A body's way along the curve (10002160's record): where it starts, its whole way, how far along it is (+0x98), the
/// frames left (+0xa4, −1 there) and whether it is done (+0xb0 bit 15).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lunge {
    from: [f32; 3],
    to: [f32; 3],
    middle: [f32; 3],
    /// The frames before it starts (+0xa8).
    wait: i32,
    along: f32,
    step: f32,
    left: i32,
    done: bool,
    /// The attacker's motions run with the lunge, which then ends with them too (the Bomb's: +0 its list).
    moves: bool,
    /// The frames before the attacker is hidden (10064404; 0 never).
    hide_in: i32,
    /// Dust comes from under the body each frame (+0x90: 0354's 100047a0).
    dust: bool,
}

/// 100023d0's curve: the points 0, `middle` of the way and all of it, weighed u⁴, 4u³t, 4u²t², 4ut³ and t⁴ (the file's
/// own weights: the middle one is 4, not 6).
pub(super) fn along_curve(way: f32, middle: [f32; 3], t: f32) -> f32 {
    let u = 1.0 - t;
    let (tt, uu) = (t * t, u * u);
    u * t * uu * 4.0 * (way * middle[0])
        + uu * uu * 0.0
        + tt * uu * 4.0 * (way * middle[1])
        + tt * u * t * 4.0 * (way * middle[2])
        + tt * tt * way
}

impl Lunge {
    fn new(from: [f32; 4], to: [f32; 3], (left, step): (i32, f32)) -> Lunge {
        Lunge { from: [from[0], from[1], from[2]], to, middle: MIDDLE, left, step, ..Lunge::default() }
    }

    /// A run from `from` to `to` in `frames`, after `wait`, by the curve's middle points.
    pub(super) fn run(from: [f32; 4], to: [f32; 3], middle: [f32; 3], wait: i32, frames: i32) -> Lunge {
        Lunge { middle, wait, ..Lunge::new(from, to, (frames, 1.0 / frames as f32)) }
    }

    /// A frame: the body's place now.
    fn advance(&mut self) -> [f32; 3] {
        if self.left > 0 {
            self.left -= 1;
        }
        let place = if self.left < 1 {
            self.to
        } else {
            self.along += self.step;
            std::array::from_fn(|k| {
                self.from[k] + along_curve(self.to[k] - self.from[k], self.middle, self.along)
            })
        };
        if self.left == 0 {
            self.left = -1;
        }
        place
    }
}

/// 0354's run: its middle points, how far it goes in a frame, the frames before its end the body turns.
const CHARGE: [f32; 3] = [0.2, 1.1, 1.0];
const CHARGE_PACE: f32 = 5.0;
const CHARGE_TURNS: i32 = 0x14;

/// 0200's leap: the middle points of its way there and back.
const LEAP: [f32; 3] = [0.5, 0.7, f32::from_bits(0x3f7d_70a4)];
const LEAP_BACK: [f32; 3] = [0.5, 0.75, f32::from_bits(0x3f7d_70a4)];

impl Effect {
    /// 0200's 10001340: the attacker leaps in 0x1e frames to 30 beyond its first target, at the height of the target's
    /// option point 6; four parts of record 0 about that point, turned at random, after the frames of a table (10006408),
    /// each with the target's hits (the first three held); the sounds follow the attacker.
    pub(super) fn leap_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let there = [there[0], api.chr_point(target, 6)[1], there[2], 1.0];
        let from = api.home_place_now(attacker);
        for n in 0..4 {
            let hits = if n == 3 { Callback::TargetHits } else { Callback::TargetHitsHeld };
            let delay = self.space.u32(0x1000_6408 + n * 4) as i32;
            let i = self.file_part(&mut t.frame, h, 0, 0x1000_51f4, delay, Some((0, hits)));
            let p = &mut t.frame.parts[i];
            p.offset = there;
            p.turn = std::array::from_fn(|_| h.vu.sym(std::f32::consts::TAU));
            for (c, reach) in [4.0, 3.0, 4.0].into_iter().enumerate() {
                p.origin[c] += h.vu.sym(reach);
            }
            p.value = u32::from(slot);
        }
        let way = f64::from(there[2] - here[2]).atan2(f64::from(there[0] - here[0])) as f32;
        let past = apply4(&rot_y(&IDENTITY, turned(way)), [0.0, 0.0, 30.0, 1.0]);
        let to = std::array::from_fn(|c| there[c] + past[c]);
        od.lunges = vec![Lunge::run(from, to, LEAP, 0, 0x1e)];
        t.frame.tasks.add(1, Job::Lunge(0));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6090);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(2, Job::LeapEnd);
    }

    /// 0200's 10001840: there, the attacker leaps back to its battle place in 0x18 frames, 0x28 later; with that, its
    /// motions and the parts done, three frames more.
    pub(super) fn leap_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let attacker = t.frame.targets.attacker;
        let back = od.lunges.get(1).is_some_and(|l| l.done);
        if od.lunges.len() == 1
            && od.lunges[0].done
            && let Some(api) = h.api.as_deref()
        {
            let home = api.home_place(attacker);
            let to = [home[0], home[1], home[2]];
            od.lunges.push(Lunge::run(api.home_place_now(attacker), to, LEAP_BACK, 0x28, 0x18));
            t.frame.tasks.add(1, Job::Lunge(1));
        }
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        if self.toolkit_parts(t, h) && moved && back {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 10001340: two bites (part record 0, after 0x1c frames and up to 7 more) about the first target at its option point
    /// 6's height and a third on it, with every target's hits; all turned 3π/2 less its facing. The attacker's body goes
    /// to 4 beyond the target, seen from it; the sounds (10006080) follow it, its motions are 10006024.
    pub(super) fn gnaw_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let (facing, height) = (api.chr_facing(target), api.chr_point(target, 6)[1]);
        let from = api.home_place_now(attacker);
        for n in 0..3 {
            let hits = (n == 2).then_some((0, Callback::AllHits));
            let i = self.file_part(&mut t.frame, h, 0, 0x1000_5254, 0x1c, hits);
            let mut at = [there[0], height, there[2], 1.0];
            let mut later = 0;
            if n < 2 {
                let mut dummy = super::Part::default();
                let about = self.run_part(h, false, &mut dummy, |r, _| {
                    let x = r.vu_sym(2.0) as f32;
                    let y = r.vu_sym(4.0) as f32;
                    [x, y, r.vu_sym(2.0) as f32]
                });
                at = [at[0] + about[0], at[1] + about[1], at[2] + about[2], 1.0];
                later = h.crt.rand() & 7;
            }
            let p = &mut t.frame.parts[i];
            p.offset = at;
            p.turn[1] = turned(facing);
            p.delay += later;
        }
        let (dx, dy, dz) = (there[0] - here[0], there[1] - here[1], there[2] - here[2]);
        let flat = f64::from(dz * dz + dx * dx).sqrt();
        let pitch = f64::from(dy).atan2(flat) as f32;
        let yaw = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
        let past = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, 4.0, 1.0]);
        od.lunges = vec![Lunge::new(from, std::array::from_fn(|k| there[k] + past[k]), GNAW)];
        t.frame.tasks.add(1, Job::Lunge(0));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6080);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_6024);
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// 100023d0 (a task of the run's phase, kind 1): the attacker's body along its way `n`.
    pub(super) fn lunge_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let mut lunge = std::mem::take(&mut od.lunges[n]);
        if lunge.wait > 0 {
            if lunge.moves {
                self.step_motions(t, &mut od, h);
            }
            lunge.wait -= 1;
            od.lunges[n] = lunge;
            t.overdrive = Some(od);
            return TaskEnd::Keep;
        }
        let place = lunge.advance();
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(attacker, [place[0], place[1], place[2], 1.0]);
        }
        if lunge.dust {
            self.charge_dust(&mut od, h, t.frame.targets.attacker_handle);
        }
        let moved = !lunge.moves || self.step_motions(t, &mut od, h);
        lunge.done = lunge.left < 1 && moved;
        let done = lunge.done;
        od.lunges[n] = lunge;
        t.overdrive = Some(od);
        if done { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0354's (100042b0): the attacker's body runs to its battle place at the height it is at, 5 of the way a frame, dust under
    /// it. Part record 2 is 15 over the first target after 10 frames, turned against the run, with its sounds (100076b0) and
    /// every hit on its frame 1; record 1 where the run ends, 16 frames before that. Its motion is 100076c8, and 0x14 frames
    /// before the end it turns to its target, with the motions 100070f4.
    pub(super) fn bulldoze_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let home = api.home_place(attacker);
        let to = [home[0], here[1], home[2]];
        let from = api.home_place_now(attacker);
        let d: [f32; 3] = std::array::from_fn(|c| to[c] - here[c]);
        let far = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
        let frames = (far / CHARGE_PACE) as i32;
        let turn = turned(f64::from(d[2]).atan2(f64::from(d[0])) as f32);
        od.lunges = vec![Lunge { dust: true, ..Lunge::run(from, to, CHARGE, 0, frames) }];
        t.frame.tasks.add(1, Job::Lunge(0));
        od.jump_counts[0] = (frames - CHARGE_TURNS).max(1);
        let i = self.file_part(&mut t.frame, h, 2, 0x1000_62c4, 10, Some((1, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_76b0);
        let p = &mut t.frame.parts[i];
        p.offset = [there[0], there[1] - 15.0, there[2], 1.0];
        p.turn[1] = super::monster_moves::half_turned(turn);
        p.sounds = Some(sounds);
        let i = self.file_part(&mut t.frame, h, 1, 0x1000_62c8, od.jump_counts[0] + 4, None);
        t.frame.parts[i].offset = [to[0], to[1] - 0.5, to[2], home[3]];
        t.frame.parts[i].turn[1] = turn;
        let sounds = self.file_sounds(&mut t.frame, 0x1000_70dc);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_76c8);
        t.frame.tasks.add(1, Job::SpriteParams);
        od.sprites = Some(SpritePool::with_size(0x200));
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::BulldozeEnd);
    }

    /// 0354's 100047a0: a puff that rises and hangs, and a clod thrown up, from about the attacker's place.
    fn charge_dust(&mut self, od: &mut OverdriveState, h: &mut Host, handle: u32) {
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        let shapes = self.space.u32(self.group + 0x18);
        let Some(pool) = od.sprites.as_mut() else { return };
        for clod in [false, true] {
            let Some(i) = pool.take() else { return };
            let s = &mut pool.sprites[i];
            s.shape = self.space.u32(shapes + if clod { 4 } else { 0 });
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [at[0] + h.vu.sym(2.0), at[1] - 2.0, at[2] + h.vu.sym(2.0), 1.0];
            s.damping = 1.0;
            if clod {
                s.velocity = [h.vu.sym(0.5), h.vu.sym(0.5) - 2.0, h.vu.sym(0.5)];
                s.angle = h.vu.sym(std::f32::consts::PI);
                let [x, y, z] = s.velocity;
                s.acceleration = [x * -0.01, -((h.vu.sym(0.02) + 0.1) * y), z * -0.01];
                s.scale = (h.vu.sym(0.5) + 1.0) * 0.03;
                (s.life, s.fade_frames) = (0x18, 0);
            } else {
                s.velocity = [h.vu.sym(0.2), h.vu.sym(0.1) - 0.3, h.vu.sym(0.2)];
                s.angle = h.vu.sym(std::f32::consts::PI);
                s.acceleration = s.velocity.map(|v| v * 0.02);
                s.scale = (h.vu.sym(0.5) + 1.0) * 0.5;
                (s.life, s.fade_frames) = (0x20, 0x20);
                s.colour_from[..3].copy_from_slice(&[0xfa; 3]);
                s.colour_to = [0xfa, 0xfa, 0xfa, 0];
            }
        }
    }

    /// 0354's 10004710: on its frame the attacker turns to its first target, with the motions that end the run; with those
    /// and the parts done three frames are left, and the dust's entries given back.
    pub(super) fn bulldoze_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        if od.jump_counts[0] > 0 {
            od.jump_counts[0] -= 1;
            if od.jump_counts[0] == 0 {
                od.motions = motions(t, 0x1000_70f4);
                let target = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                if let Some(api) = h.api.as_deref_mut() {
                    api.turn(t.frame.targets.attacker, 2, 0, target, 10, 0x14);
                }
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        let turned = od.jump_counts[0] == 0;
        t.overdrive = Some(od);
        if self.toolkit_parts(t, h) && turned && moved {
            task.count = 3;
            task.job = Job::Ending;
            if let Some(pool) = t.overdrive.as_ref().and_then(|od| od.sprites.as_ref()) {
                self.release_sprite_pool(pool);
            }
        }
    }

    /// 0311's (100013e0): the attacker's body goes to 10 beyond its first target, at its own height, with its motions
    /// (100064d8); part record 0 there after 0x1e frames, 20 over the attacker's ground, with its sounds (10006528) and
    /// every target's hits on its frame 2. After 0x20 frames the attacker is hidden and the screen flashes from half white
    /// over 10; the light goes down to a half over 30 frames and up again over 16 from the 54th.
    pub(super) fn self_destruct_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let (facing, ground) = (api.chr_facing(handle), api.chr_ground(handle));
        let from = api.home_place_now(attacker);
        let way = f64::from(there[2] - here[2]).atan2(f64::from(there[0] - here[0])) as f32;
        let past = apply4(&rot_y(&IDENTITY, turned(way)), [0.0, 0.0, 10.0, 1.0]);
        let to = [there[0] + past[0], here[1] + past[1], there[2] + past[2]];
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_5278, 0x1e, Some((2, Callback::AllHits)));
        let sounds = self.file_sounds(&mut t.frame, 0x1000_6528);
        let p = &mut t.frame.parts[i];
        p.offset = [to[0], ground - 20.0, to[2], 1.0];
        p.turn[1] = turned(facing);
        p.sounds = Some(sounds);
        od.lunges = vec![Lunge { moves: true, hide_in: 0x20, ..Lunge::new(from, to, BOMB) }];
        od.motions = motions(t, 0x1000_64d8);
        t.frame.tasks.add(1, Job::Lunge(0));
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: 0x20,
            left: 10,
            frames: 10,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        self.add_light(t, 0.5, 1.0, 0x10, 0x36);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        t.frame.tasks.add(0, Job::BombEnd);
    }

    /// 0419's (100013e0): the attacker, reddening, runs from its 9th frame to its first target's reach short of it, at its
    /// own height, a frame for every 3 of the way, with its motions (100074d8), and sheds sparks until it blows up: part
    /// record 0 there, 20 over the attacker's ground, 3 frames after the way's, with its sounds (10007528), the pad's
    /// shake and on its frame 2 every target's hits. 2 later the attacker is hidden and the screen flashes from half white
    /// over 20; the light goes down to a half and, as the attacker is there, up again over 16.
    pub(super) fn ronso_self_destruct_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let attacker = t.frame.targets.attacker;
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(api) = h.api.as_deref() else { return };
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let (facing, ground) = (api.chr_facing(handle), api.chr_ground(handle));
        let from = api.home_place_now(attacker);
        let way = f64::from(there[2] - here[2]).atan2(f64::from(there[0] - here[0])) as f32;
        let short = apply4(&rot_y(&IDENTITY, turned(way)), [0.0, 0.0, api.reach(slot), 1.0]);
        let to = [there[0] + short[0], here[1] + short[1], there[2] + short[2]];
        let d: [f32; 3] = std::array::from_fn(|c| here[c] - to[c]);
        let frames = (f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32 / 3.0) as i32;
        let hits = Some((2, Callback::AllHits));
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_6288, frames + 3, hits);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_7528);
        let p = &mut t.frame.parts[i];
        p.offset = [to[0], ground - 20.0, to[2], 1.0];
        p.turn[1] = turned(facing);
        p.each_frame = Some(Callback::PadShake(1));
        p.sounds = Some(sounds);
        let run = Lunge::run(from, to, RONSO, 9, frames);
        od.lunges = vec![Lunge { moves: true, hide_in: frames + 5, ..run }];
        t.frame.tasks.add(1, Job::Lunge(0));
        od.motions = motions(t, 0x1000_74d8);
        if let Some(api) = h.api.as_deref_mut() {
            api.shade_rgb(handle, [2.0, 0.3, 0.3], frames);
        }
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: frames + 5,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        let down = if frames < 7 { 9 } else { 0x10 };
        self.add_light(t, 1.0, 0.5, down, 0);
        self.add_light(t, 0.5, 1.0, 0x10, frames - 1 + down);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.sprites = Some(SpritePool::with_size(0x100));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(0, Job::BodySparks);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::RonsoEnd);
    }

    /// 10001b60: two sparks off the attacker's elements a frame, until it is hidden.
    pub(super) fn body_sparks(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        if od.lunges.first().is_none_or(|l| l.hide_in < 1) {
            return TaskEnd::Free;
        }
        let Some(pool) = od.sprites.as_mut() else { return TaskEnd::Free };
        let shape = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        for _ in 0..2 {
            let Some(i) = pool.take() else { return TaskEnd::Keep };
            let element = (h.crt.rand() % 0x9b + 2) as u32;
            let place = h.api.as_deref().and_then(|a| a.element_place(handle, element));
            let x = (random_one(h) - 1.5) * 0.5;
            let y = (random_one(h) - 1.0) * 0.4;
            let z = (random_one(h) - 1.5) * 0.5;
            let angle = self.reel_random(h, std::f32::consts::PI);
            let size = self.reel_unit(h, f32::from_bits(0x3f66_6666));
            let s = &mut pool.sprites[i];
            let Some(p) = place else {
                log::error!("GAP: effect {}: the attacker has no element {element:#x}", self.magic);
                s.live = false;
                continue;
            };
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [p[0], p[1], p[2], 1.0];
            s.velocity = [x, y, z];
            s.angle = angle;
            s.acceleration = [0.0, f32::from_bits(0xbca3_d70a), 0.0];
            s.damping = 1.0;
            s.scale = (size + 0.1) * 0.1;
            s.life = 0x20;
            s.fade_frames = 0x20;
            s.colour_from = [0xd0, 0x70, 0x20, 0x80];
            s.colour_to = [0xd0, 0x70, 0x20, 0];
        }
        TaskEnd::Keep
    }

    /// 10001a70 (0419's end): on its frame the attacker is hidden, its colour its own again and its motion ended; the
    /// parts; over with them, the way and the light. The sparks' entries are given back every frame.
    pub(super) fn ronso_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let Some(od) = t.overdrive.as_mut() else { return true };
        let Some(lunge) = od.lunges.first_mut() else { return true };
        if lunge.hide_in > 0 {
            lunge.hide_in -= 1;
            if lunge.hide_in == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                let tg = &t.frame.targets;
                if !tg.actor && tg.attacker < 0x20 {
                    api.set_visible(tg.attacker, 2, 0);
                } else {
                    api.hide_effect(tg.attacker_handle, true);
                }
                api.shade_rgb(tg.attacker_handle, [1.0; 3], 1);
                if od.motions.mode == 0 {
                    api.end_motion(tg.attacker, 1);
                }
                od.motions.done = true;
            }
        }
        let none = self.toolkit_parts(t, h);
        let lit = t.lights.last().is_none_or(|l| l.left < 1);
        let Some(od) = t.overdrive.as_ref() else { return true };
        if let Some(pool) = od.sprites.as_ref() {
            self.release_sprite_pool(pool);
        }
        none && lit && od.lunges.iter().all(|l| l.done)
    }

    /// 100018a0 (0311's end): the attacker hidden on its frame; the parts; with them done and the lunge over, three frames
    /// more.
    pub(super) fn bomb_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(lunge) = t.overdrive.as_mut().and_then(|od| od.lunges.first_mut()) else { return };
        let there = lunge.done;
        if lunge.hide_in > 0 {
            lunge.hide_in -= 1;
            if lunge.hide_in == 0
                && let Some(api) = h.api.as_deref_mut()
            {
                let tg = &t.frame.targets;
                if !tg.actor && tg.attacker < 0x20 {
                    // 0x4a0 MsSetMonVisible(attacker, 0).
                    api.set_visible(tg.attacker, 2, 0);
                } else {
                    api.hide_effect(tg.attacker_handle, true);
                }
            }
        }
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none && there {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 0x4c8(7, `entry`, the file's OEF2 kind 9 entry 0): the pad shakes.
    fn pad_shake(&mut self, h: &mut Host, entry: u32) {
        let table = super::relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        let bytes = super::sdk::vibration_bytes(&self.space, table, entry);
        if let Some(api) = h.api.as_deref_mut() {
            api.vibration(7, entry, bytes);
        }
    }

    /// 0508's (10001340): after 0x38 frames the attacker's body leaps in 27 to before its first target (the target's reach
    /// and 32 short of it, on its ground), and 0x78 frames on back to its own place. Part record 3 is at its feet after
    /// 0x35. On a target in the air (its height mode, or one of [`IN_THE_AIR`]) record 0 bursts after 0x50 at its option
    /// point 0x10's height and record 2 under it after 0x53; else record 1 does on the ground after 0x53; the burst has the
    /// sounds 10006088 and every target's hits. The screen shakes from 0x53 over 20 frames and flashes grey with the burst;
    /// an after-image follows the body for 0x53; the pad shakes, but for a monster's.
    pub(super) fn jump_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let (handle, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let (attacker, slot) =
            (t.frame.targets.attacker, t.frame.targets.slots.first().copied().unwrap_or(0xff));
        let Some(api) = h.api.as_deref() else { return };
        let turn = [0.0, turned(api.chr_facing(handle)), 0.0];
        let (here, there) = (api.chr_position(handle), api.chr_position(target));
        let back = apply4(&rot_y(&IDENTITY, turn[1]), [0.0, 0.0, api.reach(slot) + 32.0, 1.0]);
        let to = [there[0] + back[0], api.chr_ground(target) + back[1], there[2] + back[2]];
        let from = api.home_place_now(attacker);
        let in_the_air = IN_THE_AIR.contains(&api.chr_id(slot)) || api.height_mode(slot) != 0;
        let height = api.chr_point(target, 0x10)[1];
        let f = &mut t.frame;
        let i = self.file_part(f, h, 3, 0x1000_52bc, 0x35, None);
        f.parts[i].offset = [here[0], here[1] - 0.5, here[2], 1.0];
        f.parts[i].turn = turn;
        f.parts[i].origin[2] = -4.0;
        let leap = Lunge { wait: 0x38, ..Lunge::new(from, to, (0x1b, 1.0 / 27.0)) };
        od.lunges = vec![Lunge { middle: JUMP, ..leap }];
        f.tasks.add(1, Job::Lunge(0));
        let hits = Some((0, Callback::AllHits));
        let (burst, flash) = if in_the_air {
            let i = self.file_part(f, h, 0, 0x1000_52c0, 0x50, hits);
            f.parts[i].offset = [to[0], height, to[2], 1.0];
            f.parts[i].origin[2] = -35.0;
            f.parts[i].each_frame = Some(Callback::TargetHeight);
            let under = self.file_part(f, h, 2, 0x1000_52c0, 0x53, None);
            f.parts[under].offset = [to[0], to[1] - 0.5, to[2], 1.0];
            f.parts[under].turn = turn;
            f.parts[under].origin[2] = -32.0;
            (i, 0x50)
        } else {
            let i = self.file_part(f, h, 1, 0x1000_52c0, 0x53, hits);
            f.parts[i].offset = [to[0], to[1] - 0.5, to[2], 1.0];
            f.parts[i].origin[2] = -35.0;
            (i, 0x53)
        };
        f.parts[burst].turn = turn;
        let sounds = self.file_sounds(f, 0x1000_6088);
        f.parts[burst].sounds = Some(sounds);
        od.shakes.push(Shake {
            x: [1.0, 0.5, 0.0],
            y: [3.0, 1.0, 0.0],
            t: 0.0,
            step: f32::from_bits(0x3d4c_cccd),
            delay: 0x53,
            frames: 0x14,
            flags: 3,
        });
        f.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0; 4],
            delay: flash,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        f.tasks.add(0, Job::Fade(od.fades.len() - 1));
        let sounds = self.file_sounds(f, 0x1000_6024);
        f.tasks.add(0, Job::FollowSounds(sounds));
        if let Some(m) = h.et.as_deref_mut() {
            od.after_image = m.weapon_afterimage(handle);
        }
        od.jump_counts = [0x78, 0x53];
        // 0x494: not for a monster (slots 0x14..0x1b).
        if !(0x14..0x1c).contains(&attacker) {
            self.pad_shake(h, 0);
        }
        od.motions = motions(t, 0x1000_60a4);
        t.frame.tasks.add(2, Job::JumpEnd);
    }

    /// 0508's 10001b40, once: the burst at the height of its target's option point 0x10 now.
    pub(super) fn jump_height(&mut self, f: &mut Frame<Job, Callback>, h: &mut Host, i: usize) {
        let target = f.targets.handle(0);
        let height = h.api.as_deref().map_or(0.0, |a| a.chr_point(target, 0x10)[1]);
        f.parts[i].offset[1] = height;
        f.parts[i].each_frame = None;
    }

    /// 10001a20 (0508's end, kind 2): on its frame the body starts back to its battle place (19 frames), on another the
    /// after-image goes; the motions and the parts. With all done and the body back, the command's motion ends and three
    /// frames are left.
    pub(super) fn jump_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let attacker = t.frame.targets.attacker;
        if od.jump_counts[0] > 0 {
            od.jump_counts[0] -= 1;
            if od.jump_counts[0] == 0
                && let Some(api) = h.api.as_deref()
            {
                let home = api.home_place(attacker);
                let to = [home[0], home[1], home[2]];
                let back = Lunge::new(api.home_place_now(attacker), to, (0x13, 1.0 / 19.0));
                od.lunges.push(Lunge { middle: JUMP_BACK, ..back });
                t.frame.tasks.add(1, Job::Lunge(1));
            }
        }
        if od.jump_counts[1] > 0 {
            od.jump_counts[1] -= 1;
            if od.jump_counts[1] == 0 {
                if let Some(m) = h.et.as_deref_mut() {
                    m.after_image_off(od.after_image);
                }
                od.after_image = u32::MAX;
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        let back = od.lunges.get(1).is_some_and(|l| l.done) && od.jump_counts[1] == 0;
        let in_battle = od.motions.mode == 0;
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::TargetHeight => e.jump_height(f, h, i),
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if none && moved && back {
            if in_battle && let Some(api) = h.api.as_deref_mut() {
                api.end_motion(attacker, 0);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 10001960: the attacker's motions and the parts every frame; with both done and the lunge over, three frames more.
    pub(super) fn plain_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        // The pad's shakes whose frame has come: entries of the file's table (OEF2 kind 9).
        for (left, entry) in &mut od.pad_shakes {
            if *left > 0 {
                *left -= 1;
                if *left == 0 {
                    self.pad_shake(h, *entry);
                }
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        let there = od.lunges.iter().all(|l| l.done) && self.meteor_there(&od);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let mut pool = t.overdrive.as_mut().and_then(|od| od.sprites.take());
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::GroundMark(ground) => e.ground_mark(f, h, i, f32::from_bits(ground)),
            Callback::Smoke => {
                if let Some(pool) = pool.as_mut() {
                    e.smoke_puffs(pool, f, h, i);
                }
            }
            _ => e.toolkit_callback(f, h, i, c),
        });
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = pool;
        }
        t.frame = frame;
        // What else some files wait for: 0377's smoke gone, 0180's bolt there, 0474's light up again.
        let waits = t.overdrive.as_ref().is_some_and(|od| match od.layout.kind {
            Overdrive::Smoke => od.sprites.as_ref().is_some_and(|p| p.live != 0),
            Overdrive::Bolt => od.bolt.as_ref().is_some_and(|s| !s.landed),
            Overdrive::SonicTail => od.haze.is_some_and(|z| !z.over),
            Overdrive::Loom => t.lights.last().is_some_and(|l| l.left > 0),
            _ => false,
        });
        if moved && none && there && !waits {
            if let Some(od) = t.overdrive.as_ref().filter(|od| {
                od.meteor.is_some() || matches!(od.layout.kind, Overdrive::Smoke | Overdrive::Bolt)
            }) && let Some(pool) = od.sprites.as_ref()
            {
                self.release_sprite_pool(pool);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_lunges_to_the_end_in_its_frames() {
        for (way, count) in [(GNAW, 28), (BOMB, 30)] {
            let mut l = Lunge::new([0.0; 4], [100.0, 0.0, -50.0], way);
            let mut frames = 0;
            let mut last = [0.0; 3];
            while l.left > 0 {
                last = l.advance();
                frames += 1;
            }
            assert_eq!((frames, last), (count, [100.0, 0.0, -50.0]));
        }
        for middle in [MIDDLE, RONSO, JUMP, JUMP_BACK] {
            assert_eq!(along_curve(100.0, middle, 0.0), 0.0);
            assert_eq!(along_curve(100.0, middle, 1.0), 100.0);
        }
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [199, 298, 311, 354, 419, 508] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10)), 0, "{magic}: part record 0");
        }
    }
}
