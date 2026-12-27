//! Machines' guns on the toolkit's frame ([`super::battle_magic`]). 0269 Gatling Gun: fire at the muzzles, empty cases
//! thrown out to bounce on the ground, a hit of a random target every few frames. 0380 Desperado: five shots as the gun swings
//! round, each with a bullet that flies to where the gun points and bursts there; a target is hit as the gun passes it. 0270
//! Mana Beam: the beam gathers and goes from target to target, sparks where it strikes, steam from under the machine.
//!
//! Decompiles: work/decomp/magic0269, magic0270, magic0380.

use super::battle_magic::{Callback, Job, Toolkit, element_frame, element_point};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::monster_moves::{half_turned, toward};
use super::overdrives::{Fade, MotionSeq, OverdriveState, Shake, turned, turned_by};
use super::sdk::{Frame, Task, TaskEnd};
use super::sins_pull::BlurRamp;
use super::timeline::{Script, SpritePool};
use super::{ModelDraw, RenderCall, relocate};
use crate::chr::elements::{IDENTITY, apply4, mul, rot_x, rot_y, rot_z};

/// The guns' own jobs and part callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineJob {
    /// 0269: the wait before it fires, its hits, the cases thrown out, the cases' fall; its end.
    GatlingWaits,
    GatlingHits,
    GatlingThrows,
    GatlingCases,
    GatlingEnd,
    /// 0380: a shot and its bullet (their number), the targets the gun passes, sounds that stay where they are; its end.
    Shot(usize),
    Bullet(usize),
    Passes,
    StillSounds(usize),
    DesperadoEnd,
    /// 0270: a cloud of steam, the sparks at a target (their number); its end.
    Steam(usize),
    Sparks(usize),
    BeamEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineCall {
    /// 0380's fire at the muzzle, turned as the gun is; the screen shaken where a bullet strikes.
    Muzzle,
    Strikes,
    /// 0270's parts turn with the machine.
    Turns,
}

/// What Mana Beam's timeline does: steam for as many frames as its first register; a target (the first) struck, sparks there for
/// as many frames as the second; the machine turned to a target (the first) in so many frames (the second), slowed (the third).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamStep {
    Steams,
    Strikes,
    Turns,
}

impl BeamStep {
    pub fn of(f: u32) -> Option<BeamStep> {
        match f {
            0x1000_1b80 => Some(BeamStep::Steams),
            0x1000_1bd0 => Some(BeamStep::Strikes),
            0x1000_1c70 => Some(BeamStep::Turns),
            _ => None,
        }
    }
}

/// 0270's timelines: for one target, for two far apart as the machine sees them and near each other, for three; what is near, in
/// degrees; its sprites and what it makes of them.
const BEAM_SCRIPTS: [u32; 4] = [0x1000_8024, 0x1000_8718, 0x1000_8798, 0x1000_8820];
const NEAR_EACH_OTHER: i32 = 0x1a;
const BEAM_SPRITES: usize = 0x200;
const STEAM: usize = 6;

/// 0269's frames before it fires, its hits, the frames it throws cases, how many there can be, the frames one lies there.
const FIRES_AT: i32 = 0x55;
const HITS: i32 = 8;
const THROWS: i32 = 0x68;
const CASES: usize = 0x80;
const LIES: i32 = 0x14;
/// A case's size, its fall, what the air and a bounce leave of its speed, how fast it spins after a bounce.
const CASE_SIZE: f32 = 0.4;
const CASE_FALL: f32 = 0.2;
const CASE_DRAG: f32 = 0.85;
const CASE_BOUNCE: f32 = 0.6;
const CASE_SPIN: f32 = f32::from_bits(0x3ef1_463b);

/// 0380's gun: the attacker's element, how far before it the muzzle is, a bullet's way a frame.
const GUN: u32 = 6;
const MUZZLE: f32 = 500.0;
const BULLET: f32 = 6.0;
const SHOTS: u32 = 5;
const SHOT_DELAYS: u32 = 0x1000_7024;
/// The frames before the gun passes its targets, and from its passing one to the hit; how near its aim is one passed.
const PASSES_AT: i32 = 0x45;
const PASS_HITS: i32 = 0xc;
const PASSED: f64 = f64::from_bits(0x3fe4_1b2f_8000_0000);
/// The body the gun's second list of motions is for: the formation's first.
const FIRST_FOE: u8 = 0x14;

/// An empty case: its angles and their speed, its place and speed, what it falls by, what it strays by as it bounces, the
/// frames it still lies there; whether it has landed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Case {
    angles: [f32; 3],
    spins: [f32; 3],
    place: [f32; 4],
    speed: [f32; 3],
    fallen: f32,
    fall: f32,
    strays: f32,
    left: i32,
    landed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Bullet {
    wait: i32,
    part: usize,
    to: [f32; 4],
    step: [f32; 4],
    flies: bool,
}

/// What the gun does to a target: the frames before it passes, from its passing to the hit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pass {
    wait: i32,
    hits_in: i32,
    passed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Machine {
    /// 0269: the targets of its hits, the hits made and the frames to the next, the cases.
    order: Vec<usize>,
    hit: usize,
    wait: i32,
    throws: i32,
    cases: Vec<Case>,
    /// 0380's.
    bullets: Vec<Bullet>,
    passes: Vec<Pass>,
    /// 0270's: the frames each cloud of steam goes on; each strike's target and the frames its sparks do.
    steam: Vec<i32>,
    sparks: Vec<(usize, i32)>,
}

pub(super) fn wrapped(v: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if v > PI {
        v - TAU
    } else if v < -PI {
        v + TAU
    } else {
        v
    }
}

impl Case {
    /// 10002050: one frame of its fall; `stray` a random number within ± what it is given.
    fn falls(&mut self, mut stray: impl FnMut(f32) -> f32) {
        for (a, s) in self.angles.iter_mut().zip(self.spins) {
            *a = wrapped(*a + s);
        }
        self.fallen += self.fall;
        let down = self.fallen + self.speed[1];
        self.place[0] += self.speed[0];
        self.place[1] += down;
        self.place[2] += self.speed[2];
        self.speed[0] *= CASE_DRAG;
        self.speed[2] *= CASE_DRAG;
        // (The ground is at 0 to it.)
        if self.place[1] < 0.0 {
            return;
        }
        if self.speed[1] != 0.0 && down != 0.0 {
            let over = (1.0 - f64::from(self.place[1]).abs() / f64::from(down).abs()) as f32;
            self.place[0] -= self.speed[0] * over;
            self.place[2] -= self.speed[2] * over;
        }
        self.place[1] = 0.0;
        if 0.01 < f64::from(self.strays).abs() {
            self.speed[0] += stray(self.strays);
            self.speed[2] += stray(self.strays);
            self.strays *= 0.5;
        }
        self.spins = [stray(CASE_SPIN), stray(CASE_SPIN), stray(CASE_SPIN)];
        self.speed[1] = -(CASE_BOUNCE * down);
        if self.speed[1].abs() < self.fall {
            self.speed = [self.speed[0] * 0.5, 0.0, self.speed[2] * 0.5];
            self.fall = 0.0;
        }
        self.fallen = 0.0;
        self.landed = true;
    }
}

impl Effect {
    pub(super) fn machine_job(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        task: &mut Task<Job>,
        job: MachineJob,
    ) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut m) = od.machine.take() else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        let end = match job {
            MachineJob::GatlingWaits => self.gatling_waits(t, &mut od, &mut m, h, task),
            MachineJob::GatlingHits => self.gatling_hits(t, &mut m, h),
            MachineJob::GatlingThrows => self.gatling_throws(t, &mut m, h),
            MachineJob::GatlingCases => self.gatling_cases(&mut m, h),
            MachineJob::GatlingEnd => self.gatling_end(t, &mut od, h, task),
            MachineJob::Shot(n) => self.desperado_shot(t, &mut m, h, n),
            MachineJob::Bullet(n) => bullet_flies(&mut t.frame, &mut m.bullets[n]),
            MachineJob::Passes => self.desperado_passes(t, &mut m, h),
            MachineJob::StillSounds(n) => {
                let mut sounds = std::mem::take(&mut t.frame.sounds[n]);
                self.step_sounds(&mut sounds, h);
                let over = sounds.flags & 0x4000 != 0;
                t.frame.sounds[n] = sounds;
                if over { TaskEnd::Free } else { TaskEnd::Keep }
            }
            MachineJob::DesperadoEnd => self.desperado_end(t, &mut od, h, task),
            MachineJob::Steam(n) => self.beam_steam(t, &mut od, &mut m.steam[n], h),
            MachineJob::Sparks(n) => self.beam_sparks(t, &mut od, &mut m.sparks[n], h),
            MachineJob::BeamEnd => {
                // (Its timeline adds to these.)
                od.machine = Some(m);
                let end = self.beam_end(t, &mut od, h, task);
                t.overdrive = Some(od);
                return end;
            }
        };
        od.machine = Some(m);
        t.overdrive = Some(od);
        end
    }

    /// 0269's (100013e0).
    pub(super) fn gatling_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        self.add_light(t, 1.0, 0.75, 0x10, 0);
        self.add_light(t, 0.75, 1.0, 0x10, 0xbd);
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        let sounds = self.file_sounds(&mut t.frame, 0x1000_7090);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.motions = motions(t, 0x1000_7024);
        od.machine = Some(Box::new(Machine {
            wait: FIRES_AT,
            cases: vec![Case::default(); CASES],
            ..Machine::default()
        }));
        t.frame.tasks.add(2, Job::Machine(MachineJob::GatlingWaits));
    }

    /// 10001750: its motions until it fires; then the fire at its two muzzles, above and under, and all the rest begins.
    fn gatling_waits(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        m: &mut Machine,
        h: &mut Host,
        task: &mut Task<Job>,
    ) -> TaskEnd {
        self.step_motions(t, od, h);
        m.wait -= 1;
        if 0 < m.wait {
            return TaskEnd::Keep;
        }
        let body = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let (at, ground) = (api.chr_position(body), api.chr_ground(body));
        let turn = turned(api.chr_facing(body));
        for (record, size, y, origin) in [
            (3, 0x1000_61d8, at[1] - 21.6, [0.0, -19.2]),
            (3, 0x1000_61d4, at[1] - 19.2, [-8.4, -10.8]),
            (3, 0x1000_61d4, at[1] - 19.2, [8.4, -10.8]),
            (0, 0x1000_61e0, ground - 1.0, [0.0, -19.2]),
        ] {
            let i = self.file_part(&mut t.frame, h, record, size, 0, None);
            let p = &mut t.frame.parts[i];
            p.turn[1] = turn;
            p.offset = [at[0], y, at[2], 1.0];
            (p.origin[0], p.origin[2]) = (origin[0], origin[1]);
        }
        m.order = self.hits_shuffled(t, h);
        m.hit = 0;
        m.wait = h.crt.rand() % 7;
        t.frame.tasks.add(0, Job::Machine(MachineJob::GatlingHits));
        m.throws = THROWS;
        t.frame.tasks.add(0, Job::Machine(MachineJob::GatlingThrows));
        t.frame.tasks.add(0, Job::Machine(MachineJob::GatlingCases));
        task.job = Job::Machine(MachineJob::GatlingEnd);
        TaskEnd::Keep
    }

    /// 10002450: the next hit after its frames: at the target's middle, with its damage, and under it two frames on.
    fn gatling_hits(&mut self, t: &mut Toolkit, m: &mut Machine, h: &mut Host) -> TaskEnd {
        if 0 < m.wait {
            m.wait -= 1;
            return TaskEnd::Keep;
        }
        if m.hit as i32 == HITS {
            return TaskEnd::Free;
        }
        // (Past the hits there are the file reads zeros: the first target.)
        let n = m.order.get(m.hit).copied().unwrap_or(0);
        let (body, slot) =
            (t.frame.targets.handle(n as i32), t.frame.targets.slots.get(n).copied().unwrap_or(0xff));
        if let Some(api) = h.api.as_deref() {
            let at = api.chr_position(body);
            let (middle, ground) = (api.chr_point(body, 6)[1], api.chr_ground(body));
            let turn = turned(api.chr_facing(body));
            let i = self.file_part(&mut t.frame, h, 1, 0x1000_61e0, 0, Some((0, Callback::TargetHits)));
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], middle, at[2], 1.0];
            p.turn[1] = turn;
            p.value = u32::from(slot);
            let i = self.file_part(&mut t.frame, h, 2, 0x1000_61dc, 2, None);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], ground - 1.0, at[2], 1.0];
            p.turn[1] = turn;
        }
        m.hit += 1;
        m.wait = h.crt.rand() % 7 + 7;
        TaskEnd::Keep
    }

    /// 10001cf0: a case a frame out of the gun, to its side and up.
    fn gatling_throws(&mut self, t: &mut Toolkit, m: &mut Machine, h: &mut Host) -> TaskEnd {
        m.throws -= 1;
        if m.throws < 1 {
            return TaskEnd::Free;
        }
        let Some(n) = m.cases.iter().position(|c| c.left == 0) else { return TaskEnd::Keep };
        let body = t.frame.targets.attacker_handle;
        let (at, facing) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(body), turned(a.chr_facing(body))));
        let spins = [self.reel_random(h, 0.1), self.reel_random(h, 0.1), self.reel_random(h, 0.1)];
        let out = turned_by(facing, [2.4, 0.0, -9.6, 1.0]);
        let way = wrapped(self.reel_random(h, 0.15) + facing);
        let pace = self.reel_random(h, 0.15) + 3.6;
        let speed = apply4(&rot_y(&IDENTITY, way), [pace, 0.0, 0.0, 1.0]);
        let up = -self.reel_unit(h, 1.0);
        m.cases[n] = Case {
            angles: [0.0, facing, 0.0],
            spins,
            place: [at[0] + out[0], at[1] + out[1] - 22.0, at[2] + out[2], 1.0],
            speed: [speed[0], up, speed[2]],
            fallen: 0.0,
            fall: CASE_FALL,
            strays: self.reel_unit(h, 2.0),
            left: LIES,
            landed: false,
        };
        TaskEnd::Keep
    }

    /// 10002050 with 10001b40: the cases fall and are drawn, one that has landed fading away.
    fn gatling_cases(&mut self, m: &mut Machine, h: &mut Host) -> TaskEnd {
        let model = relocate::oef2_get(&self.space, self.layout.oef2, 4, 0);
        for (n, case) in m.cases.iter_mut().enumerate().filter(|(_, c)| c.left != 0) {
            let mut there = 0x80;
            if case.landed {
                case.left -= 1;
                there = (case.left << 7) / LIES;
            }
            case.falls(|v| self.reel_random(h, v));
            let mut sized = IDENTITY;
            (sized[0], sized[5], sized[10]) = (CASE_SIZE, CASE_SIZE, CASE_SIZE);
            let mut frame = rot_z(&rot_y(&rot_x(&sized, case.angles[0]), case.angles[1]), case.angles[2]);
            frame[12..].copy_from_slice(&case.place);
            let matrix = mul(&h.view, &frame);
            self.render.push(RenderCall::Model(Box::new(ModelDraw {
                object: model,
                ref_index: n as u32,
                record: 0,
                model,
                flags: 0x80,
                blend: 0x44,
                texture_word: 0,
                offsets: (0, 0),
                colour: [0x80, 0x80, 0x80, there as u8],
                matrix,
                work: 0,
                work_matrix: Some(matrix),
                vertices: 0,
                second: 0,
                part_word: 0x9_0000,
                create: super::programs::blend_state(0x44) | 1,
                semi: false,
                finish: true,
                fade: None,
                lights: None,
            })));
        }
        TaskEnd::Keep
    }

    /// 10001ac0: its motions and the parts over, every target's motion ends; the cases go (100025c0).
    fn gatling_end(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        task: &mut Task<Job>,
    ) -> TaskEnd {
        let moved = self.step_motions(t, od, h);
        let none = self.toolkit_parts(t, h);
        if !none || !moved {
            return TaskEnd::Keep;
        }
        if let Some(api) = h.api.as_deref_mut() {
            t.frame.targets.slots.iter().for_each(|&slot| api.end_motion(slot, 0));
        }
        let model = relocate::oef2_get(&self.space, self.layout.oef2, 4, 0);
        for n in 0..CASES as u32 {
            self.render.push(RenderCall::Destroy { object: model, ref_index: n });
        }
        if let Some(m) = od.machine.as_mut() {
            m.cases.clear();
        }
        task.count = 3;
        task.job = Job::Ending;
        TaskEnd::Keep
    }

    /// 0380's (10001ca0).
    pub(super) fn desperado_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_6294, 0, None);
        t.frame.parts[i].each_frame = Some(Callback::ElementAhead { element: GUN, ahead: MUZZLE as i32 });
        let mut m = Machine::default();
        for n in 0..SHOTS {
            let wait = self.space.u32(SHOT_DELAYS + 4 * n) as i32;
            let fire = Some((0, Callback::Machine(MachineCall::Muzzle)));
            self.file_part(&mut t.frame, h, 2, 0x1000_6298, wait, fire);
            m.bullets.push(Bullet { wait, ..Bullet::default() });
            t.frame.tasks.add(0, Job::Machine(MachineJob::Shot(n as usize)));
        }
        let pass = Pass { wait: PASSES_AT, hits_in: PASS_HITS, passed: false };
        m.passes = vec![pass; t.frame.targets.slots.len()];
        od.machine = Some(Box::new(m));
        // (The file gives them no place: the middle of the world.)
        let sounds = self.file_sounds(&mut t.frame, 0x1000_7078);
        t.frame.tasks.add(0, Job::Machine(MachineJob::StillSounds(sounds)));
        od.motions = motions(t, 0x1000_75fc);
        od.other_motions = MotionSeq {
            handle: h.api.as_deref().map_or(0, |a| a.chr_handle(FIRST_FOE)),
            mode: 2,
            ..motions(t, 0x1000_70a8)
        };
        // A blur and a shake that wait for the first bullet to strike.
        od.blurs.push(BlurRamp { from: 0, to: 0, delay: 0, left: 1, frames: 1, flags: 1 });
        t.frame.tasks.add(1, Job::Blur(od.blurs.len() - 1));
        od.shakes.push(Shake {
            x: [1.0, 1.0, 0.0],
            y: [4.0, 4.0, 0.0],
            t: 0.0,
            step: 1.0,
            delay: 0,
            frames: 0,
            flags: 7,
        });
        t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
        t.frame.tasks.add(0, Job::Machine(MachineJob::Passes));
        t.frame.tasks.add(2, Job::Machine(MachineJob::DesperadoEnd));
    }

    /// 100013a0: a shot on its frame: the bullet at the muzzle, on its way to a point about as far off as the first target that
    /// lies low over the ground, and the burst there for when it comes.
    fn desperado_shot(&mut self, t: &mut Toolkit, m: &mut Machine, h: &mut Host, n: usize) -> TaskEnd {
        let bullet = &mut m.bullets[n];
        if 0 < bullet.wait {
            bullet.wait -= 1;
            return TaskEnd::Keep;
        }
        let (body, target) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let i = self.file_part(&mut t.frame, h, 1, 0x1000_629c, 0, None);
        let from = self.gun_point(h, body, MUZZLE);
        let there = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(target));
        let (dx, dz) = (from[0] - there[0], from[2] - there[2]);
        let far = f64::from(dx * dx + 0.0 + dz * dz).sqrt() as f32 * 1000.0 + 1000.0;
        let far = far + self.reel_random(h, 500.0);
        let mut to = self.gun_point(h, body, far);
        let ground = h.api.as_deref().map_or(0.0, |a| a.chr_ground(body));
        to[1] = self.reel_random(h, 2.0) + (ground - 15.0);
        // 100030b0: its angles, and its step along them.
        let d: [f32; 3] = std::array::from_fn(|k| to[k] - from[k]);
        let across = f64::from(d[2] * d[2] + d[0] * d[0]).sqrt();
        let pitch = f64::from(d[1]).atan2(across) as f32;
        let turn = toward(d[0], d[2]);
        let step = apply4(&rot_y(&rot_x(&IDENTITY, pitch), turn), [0.0, 0.0, -BULLET, 0.0]);
        let p = &mut t.frame.parts[i];
        p.offset = from;
        (p.turn[0], p.turn[1]) = (pitch, turn);
        *bullet = Bullet { wait: 0, part: i, to, step, flies: false };
        t.frame.tasks.add(0, Job::Machine(MachineJob::Bullet(n)));

        let d: [f32; 3] = std::array::from_fn(|k| from[k] - to[k]);
        let frames = f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32 / BULLET;
        let size = (self.reel_unit(h, 0.25) + 0.75) * 0.1;
        let strikes = Some(Callback::Machine(MachineCall::Strikes));
        let mut p = self.start_sdk_part(h, 3, size, 0, strikes);
        p.delay = frames as i32;
        p.offset = to;
        (p.turn[0], p.turn[1]) = (half_turned(pitch), half_turned(turn));
        t.frame.parts.push(p);
        t.frame.list_part(t.frame.parts.len() - 1);
        TaskEnd::Free
    }

    /// The point so far before the gun.
    fn gun_point(&self, h: &Host, body: u32, ahead: f32) -> [f32; 4] {
        let at = h.api.as_deref().and_then(|a| element_point(a, body, GUN, [ahead, 0.0, 0.0, 1.0]));
        at.unwrap_or_else(|| {
            log::error!("GAP: effect {}: the gun has no place yet", self.magic);
            [0.0, 0.0, 0.0, 1.0]
        })
    }

    /// 10001770: a target the gun has come round to is hit twelve frames on.
    fn desperado_passes(&mut self, t: &mut Toolkit, m: &mut Machine, h: &mut Host) -> TaskEnd {
        for (k, pass) in m.passes.iter_mut().enumerate() {
            if 0 < pass.wait {
                pass.wait -= 1;
            } else if !pass.passed {
                pass.passed = self.gun_aims_at(t, h, k);
            } else if 0 < pass.hits_in {
                pass.hits_in -= 1;
                if pass.hits_in == 0
                    && let Some(api) = h.api.as_deref_mut()
                {
                    let slot = t.frame.targets.slots[k];
                    api.set_damage_all(t.frame.targets.attacker, i32::from(slot), 0);
                }
            }
        }
        TaskEnd::Keep
    }

    /// 10001800: whether the gun points at a target, near enough, seen from its muzzle.
    fn gun_aims_at(&self, t: &Toolkit, h: &Host, k: usize) -> bool {
        let body = t.frame.targets.attacker_handle;
        let (Some(gun), Some(api)) = (self.gun_frame(h, body), h.api.as_deref()) else { return false };
        let ahead = apply4(&gun, [0.0, 0.0, -1000.0, 1.0]);
        let muzzle = self.gun_point(h, body, MUZZLE);
        let there = api.chr_position(t.frame.targets.handle(k as i32));
        let aim = toward(ahead[0] - muzzle[0], ahead[2] - muzzle[2]);
        let way = toward(there[0] - muzzle[0], there[2] - muzzle[2]);
        f64::from(aim - way).abs() < PASSED
    }

    /// 10001b60: the gun's matrix without the model's size, a quarter turned.
    fn gun_frame(&self, h: &Host, body: u32) -> Option<crate::chr::elements::Mat> {
        let m = h.api.as_deref().and_then(|a| element_frame(a, body, GUN));
        if m.is_none() {
            log::error!("GAP: effect {}: the gun has no matrix yet", self.magic);
        }
        Some(mul(&m?, &rot_y(&IDENTITY, -std::f32::consts::FRAC_PI_2)))
    }

    /// The parts' callbacks: 10001a90, 10001b10.
    pub(super) fn machine_call(
        &mut self,
        od: &mut OverdriveState,
        f: &mut Frame<Job, Callback>,
        h: &Host,
        i: usize,
        call: MachineCall,
    ) {
        match call {
            MachineCall::Muzzle => {
                let body = f.targets.attacker_handle;
                if let Some(m) = self.gun_frame(h, body) {
                    f.parts[i].matrix = m;
                    f.parts[i].mode = 2;
                }
                f.parts[i].offset = self.gun_point(h, body, MUZZLE);
            }
            MachineCall::Turns => {
                let facing = h.api.as_deref().map_or(0.0, |a| a.chr_facing(f.targets.attacker_handle));
                f.parts[i].turn[1] = turned(facing);
            }
            MachineCall::Strikes => {
                if let Some(b) = od.blurs.first_mut() {
                    (b.from, b.to, b.left, b.frames) = (0x50, 0, 0x10, 0x10);
                }
                if let Some(s) = od.shakes.first_mut() {
                    (s.t, s.step, s.frames) = (0.0, 0.1, 10);
                }
            }
        }
    }

    /// 10001340: both lists of motions and the parts over, the blur and the shake may go too.
    fn desperado_end(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        task: &mut Task<Job>,
    ) -> TaskEnd {
        let moved = self.step_motions(t, od, h);
        let mut other = od.other_motions;
        let other_moved = self.step_motion_list(t, &mut other, h);
        od.other_motions = other;
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::Machine(call) => e.machine_call(od, f, h, i, call),
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if none && moved && other_moved {
            od.blurs.iter_mut().for_each(|b| b.flags &= !1);
            od.shakes.iter_mut().for_each(|s| s.flags &= !4);
            task.count = 3;
            task.job = Job::Ending;
        }
        TaskEnd::Keep
    }
}

impl Effect {
    /// 0270's (10001f40).
    pub(super) fn beam_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(api) = h.api.as_deref_mut() else { return };
        // 0x65c: the targets nearest the line between the sides first, their hits with them.
        let sorted = api.target_sort_list(t.frame.targets.attacker, 0);
        let targets = &mut t.frame.targets;
        targets.hits = sorted.iter().map(|&s| api.damage_info(targets.attacker, s)).collect();
        targets.slots = sorted;
        let body = targets.attacker_handle;
        let (at, ground) = (api.chr_position(body), api.chr_ground(body));
        for (record, size, delay, y, ahead) in [
            (0, 0x1000_7304, 0x10, at[1] - 28.0, -32.0),
            (1, 0x1000_7308, 0x7a, at[1] - 23.0, -30.0),
            (2, 0x1000_7318, 0x10, ground - 0.1, -30.0),
        ] {
            let i = self.file_part(&mut t.frame, h, record, size, delay, None);
            let sounds = (record == 0).then(|| self.file_sounds(&mut t.frame, 0x1000_8074));
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], y, at[2], 1.0];
            p.origin[2] = ahead;
            p.each_frame = Some(Callback::Machine(MachineCall::Turns));
            p.sounds = sounds;
        }
        od.fades.push(Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0; 4],
            delay: 0x79,
            left: 0x10,
            frames: 0x10,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        self.add_light(t, 1.0, 0.5, 0x20, 0x20);
        self.add_light(t, 0.5, 1.0, 0x10, 0xdc);
        let (attacker, first) = (t.frame.targets.attacker, t.frame.targets.slots.first().copied());
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
            api.turn(attacker, 2, 0, first.unwrap_or(0xff), 2, 0xc);
        }
        od.motions = motions(t, 0x1000_8054);
        od.script = Script { pc: self.beam_script(t, h), ..Script::default() };
        od.machine = Some(Box::default());
        t.frame.tasks.add(1, Job::SpriteParams);
        od.sprites = Some(SpritePool::with_size(BEAM_SPRITES));
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::Machine(MachineJob::BeamEnd));
    }

    /// 10001cc0: the timeline for its targets.
    fn beam_script(&self, t: &Toolkit, h: &Host) -> u32 {
        let targets = &t.frame.targets;
        match targets.slots.len() {
            1 => BEAM_SCRIPTS[0],
            2 => {
                let Some(api) = h.api.as_deref() else { return BEAM_SCRIPTS[1] };
                let at = api.chr_position(targets.attacker_handle);
                let way = |k: i32| {
                    let there = api.chr_position(targets.handle(k));
                    toward(there[0] - at[0], there[2] - at[2]) * 180.0 / std::f32::consts::PI
                };
                let apart = ((way(1) - way(0)) as i32).abs();
                let apart = if 0xb4 < apart { 0x168 - apart } else { apart };
                BEAM_SCRIPTS[if apart < NEAR_EACH_OTHER { 2 } else { 1 }]
            }
            3 => BEAM_SCRIPTS[3],
            n => {
                log::error!("GAP: effect {}: no timeline of its own for {n} targets", self.magic);
                BEAM_SCRIPTS[0]
            }
        }
    }

    /// The timeline's calls: 10001b80, 10001bd0, 10001c70.
    pub(super) fn beam_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: BeamStep,
    ) {
        let [a, b, c, ..] = od.script.registers.map(|v| v as i32);
        let targets = &t.frame.targets;
        let slot = targets.slots.get(a as usize).copied().unwrap_or(0xff);
        let Some(m) = od.machine.as_mut() else { return };
        match step {
            BeamStep::Steams => {
                m.steam.push(a);
                t.frame.tasks.add(0, Job::Machine(MachineJob::Steam(m.steam.len() - 1)));
            }
            BeamStep::Strikes => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(targets.attacker, i32::from(slot), 0);
                }
                m.sparks.push((a as usize, b));
                t.frame.tasks.add(0, Job::Machine(MachineJob::Sparks(m.sparks.len() - 1)));
            }
            BeamStep::Turns => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.turn(targets.attacker, 2, 0, slot, b, c);
                }
            }
        }
    }

    /// 100018a0: a frame of steam: six clouds round the machine's feet.
    fn beam_steam(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        left: &mut i32,
        h: &mut Host,
    ) -> TaskEnd {
        *left -= 1;
        if *left < 1 {
            return TaskEnd::Free;
        }
        let body = t.frame.targets.attacker_handle;
        let (at, ground) =
            h.api.as_deref().map_or(([0.0; 3], 0.0), |a| (a.chr_position(body), a.chr_ground(body)));
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 0);
        for _ in 0..STEAM {
            let Some((pool, i)) = od.sprites.as_mut().and_then(|p| p.take().map(|i| (p, i))) else { break };
            let round = self.reel_random(h, std::f32::consts::TAU);
            let far = self.reel_random(h, 10.0) + 20.0;
            let out = turned_by(round, [0.0, 0.0, far, 1.0]);
            let s = &mut pool.sprites[i];
            s.shape = shape;
            s.animating = true;
            s.frame = -1;
            s.frame_time = 0x200;
            s.position = [at[0] + out[0], ground - 1.0 + out[1], at[2] + out[2], 1.0];
            s.velocity = [0.0; 3];
            s.acceleration = [0.0; 3];
            s.angle = self.reel_random(h, std::f32::consts::TAU);
            s.life = -1;
            s.fade_frames = 0;
            s.colour_to[3] = 0x10;
            s.scale = (self.reel_unit(h, 0.5) + 1.0) * 0.3;
        }
        TaskEnd::Keep
    }

    /// 10001460: a spark a frame about the target's middle, blown on the way the beam goes.
    fn beam_sparks(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        (target, left): &mut (usize, i32),
        h: &mut Host,
    ) -> TaskEnd {
        *left -= 1;
        if *left < 1 {
            return TaskEnd::Free;
        }
        let body = t.frame.targets.handle(*target as i32);
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let at = api.chr_position(body);
        let middle = api.chr_point(body, 6)[1];
        let facing = turned(api.chr_facing(t.frame.targets.attacker_handle));
        let before = turned_by(facing, [0.0, 0.0, 2.0, 1.0]);
        let blown = turned_by(facing, [0.0, 0.0, -0.2, 1.0]);
        let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, 1);
        let Some((pool, i)) = od.sprites.as_mut().and_then(|p| p.take().map(|i| (p, i))) else {
            return TaskEnd::Keep;
        };
        let place = [
            at[0] + before[0] + self.reel_random(h, 3.0),
            middle + before[1] + self.reel_random(h, 6.0),
            at[2] + before[2] + self.reel_random(h, 3.0),
            1.0,
        ];
        let velocity = [
            (self.reel_unit(h, 0.5) + 1.0) * blown[0],
            self.reel_random(h, 0.1),
            (self.reel_unit(h, 0.5) + 1.0) * blown[2],
        ];
        let s = &mut pool.sprites[i];
        s.shape = shape;
        s.animating = true;
        s.frame = -1;
        s.frame_time = 0x200;
        s.position = place;
        s.velocity = velocity;
        s.acceleration = [0.0; 3];
        s.angle = self.reel_random(h, std::f32::consts::TAU);
        s.life = -1;
        s.fade_frames = 0;
        s.scale = (self.reel_unit(h, 1.0) + 1.0) * 0.12;
        TaskEnd::Keep
    }

    /// 10001410: its motions, its timeline and the parts over, the sprites go (10004140).
    fn beam_end(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        task: &mut Task<Job>,
    ) -> TaskEnd {
        let moved = self.step_motions(t, od, h);
        let told = self.step_overdrive_script(t, od, h);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            Callback::Machine(call) => e.machine_call(od, f, h, i, call),
            _ => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if none && moved && told {
            if let Some(pool) = od.sprites.as_ref() {
                self.release_sprite_pool(pool);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
        TaskEnd::Keep
    }
}

/// 100032e0: a bullet's frame: where it goes, or there, and its part gone.
fn bullet_flies(f: &mut Frame<Job, Callback>, b: &mut Bullet) -> TaskEnd {
    let p = &mut f.parts[b.part];
    let next: [f32; 4] = std::array::from_fn(|k| p.offset[k] + if b.flies { b.step[k] } else { 0.0 });
    let d: [f32; 3] = std::array::from_fn(|k| next[k] - b.to[k]);
    if f64::from(d[1] * d[1] + d[0] * d[0] + d[2] * d[2]).sqrt() as f32 <= BULLET {
        p.offset = [b.to[0], b.to[1], b.to[2], 1.0];
        p.flags |= 0x4000;
        return TaskEnd::Free;
    }
    if b.flies {
        p.offset = next;
    }
    b.flies = true;
    TaskEnd::Keep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_bounces_and_comes_to_rest() {
        let mut case = Case {
            place: [0.0, -22.0, 0.0, 1.0],
            speed: [3.6, -1.0, 0.0],
            fall: CASE_FALL,
            left: LIES,
            ..Case::default()
        };
        let mut bounces = 0;
        for _ in 0..200 {
            case.falls(|_| 0.0);
            assert!(case.place[1] <= 0.0);
            bounces += u32::from(case.place[1] == 0.0 && case.speed[1] != 0.0);
        }
        assert!(case.landed && (2..20).contains(&bounces), "{bounces}");
        assert_eq!((case.place[1], case.speed[1], case.fall), (0.0, 0.0, 0.0));
        // As far as its speed takes it through the air.
        assert!((10.0..3.6 / (1.0 - CASE_DRAG) + 0.1).contains(&case.place[0]), "{:?}", case.place);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, sizes) in [
            (269, vec![(0x1000_61d4, 0.07), (0x1000_61d8, 0.12), (0x1000_61dc, 0.15), (0x1000_61e0, 0.2)]),
            (270, vec![(0x1000_7304, 0.192), (0x1000_7308, 0.216), (0x1000_7318, 1.08)]),
            (380, vec![(0x1000_6294, 0.05), (0x1000_6298, 0.08), (0x1000_629c, 0.1), (0x1000_62c4, BULLET)]),
        ] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..if magic == 270 { 3 } else { 4 } {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            for (at, size) in sizes {
                assert_eq!(e.space.f32(at), size, "{magic}: {at:#x}");
            }
            if magic == 380 {
                let near = u64::from(e.space.u32(0x1000_62b4)) << 32 | u64::from(e.space.u32(0x1000_62b0));
                assert_eq!(near, PASSED.to_bits());
                let delays: Vec<u32> = (0..SHOTS).map(|n| e.space.u32(SHOT_DELAYS + 4 * n)).collect();
                assert_eq!(delays, [69, 76, 83, 90, 97]);
            }
        }
    }
}
