//! Spare Change on the toolkit's frame (magic_0018, and magic_0019 with slower coins that drop off their target): the
//! gil paid flies from the attacker's hand at the target as coins, a kind for each of 1000 down to 1 gil, and
//! bounces over the ground until it fades. Decompiles: work/decomp/magic0018, magic0019.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{OverdriveState, turned, turned_by, wrap};
use super::sdk::{Task, TaskEnd};
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
use std::f32::consts::PI;

/// The most coins thrown.
const COINS: usize = 0x18;
/// A coin's frames of fading.
const FADING: i32 = 0x14;
/// The coins' part record by kind, then the flash's where one lands and the glitter's on their way.
const LANDING: u32 = 7;
const GLITTER: u32 = 8;

/// A coin: its part, where it goes, its step a frame and speed (also how near counts as there), whether it moves yet,
/// its turns a frame and its kind; and once it has landed how it bounces.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Coin {
    part: usize,
    target: [f32; 3],
    step: [f32; 3],
    speed: f32,
    moving: bool,
    spin: [f32; 3],
    kind: u32,
    bounce: Bounce,
}

/// A landed coin: its turns and its way a frame, how fast it falls and by how much more each frame, its slowing, the
/// height it lands at, what a bounce keeps and scatters, the frames of fading left (0: not landed, or gone), whether
/// it has touched the ground (0018) and the frames before it fades (0019).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Bounce {
    spin: [f32; 3],
    way: [f32; 3],
    fall: f32,
    gravity: f32,
    drag: f32,
    ground: f32,
    keeps: f32,
    scatter: f32,
    fading: i32,
    touched: bool,
    hold: i32,
}

/// The files' own addresses: by attacker the element that throws and the frames before it does; the amounts and part
/// records of the coins' kinds and the sizes of their landings; the motions; the sounds of the throw and the landing.
struct CoinFile {
    hands: u32,
    waits: u32,
    amounts: u32,
    records: u32,
    landings: u32,
    motions: u32,
    throw_sounds: u32,
    landing_sounds: u32,
}

/// The sizes of the glitter and of a coin (both files').
const GLITTER_SCALE: u32 = 0x1000_61c8;
const COIN_SCALE: u32 = 0x1000_61cc;

fn file(magic: u32) -> CoinFile {
    if magic == 18 {
        CoinFile {
            hands: 0x1000_7084,
            waits: 0x1000_7114,
            amounts: 0x1000_70f8,
            records: 0x1000_7068,
            landings: 0x1000_7024,
            motions: 0x1000_7058,
            throw_sounds: 0x1000_70a0,
            landing_sounds: 0x1000_7040,
        }
    } else {
        CoinFile {
            hands: 0x1000_713c,
            waits: 0x1000_718c,
            amounts: 0x1000_7170,
            records: 0x1000_7120,
            landings: 0x1000_70dc,
            motions: 0x1000_7110,
            throw_sounds: 0x1000_7158,
            landing_sounds: 0x1000_70f8,
        }
    }
}

fn turn(part: &mut [f32; 3], spin: [f32; 3]) {
    for (a, s) in part.iter_mut().zip(spin) {
        *a = wrap(*a + s);
    }
}

impl Bounce {
    /// A frame of 0018's: the way with the fall, slowed; at the ground it stays on it (its last step cut there),
    /// scatters, turns anew and goes up again by what the bounce keeps, or rolls on once that is less than the fall
    /// of a frame.
    fn step(&mut self, at: &mut [f32; 4], mut random: impl FnMut(f32) -> f32) {
        self.fall += self.gravity;
        let down = self.fall + self.way[1];
        at[0] += self.way[0];
        at[1] += down;
        at[2] += self.way[2];
        self.way[0] *= self.drag;
        self.way[2] *= self.drag;
        if at[1] < self.ground {
            return;
        }
        if self.way[1] != 0.0 && down != 0.0 {
            let past = (1.0 - f64::from(at[1] - self.ground).abs() / f64::from(down).abs()) as f32;
            at[0] -= past * self.way[0];
            at[2] -= self.way[2] * past;
        }
        at[1] = self.ground;
        if f64::from(self.scatter).abs() > 0.01 {
            self.way[0] += random(self.scatter);
            self.way[2] += random(self.scatter);
            self.scatter *= 0.5;
        }
        self.spin = std::array::from_fn(|_| random(f32::from_bits(0x3ef1_463b)));
        self.way[1] = -(self.keeps * down);
        if self.way[1].abs() < self.gravity {
            self.way = [self.way[0] * 0.5, 0.0, self.way[2] * 0.5];
            self.gravity = 0.0;
        }
        self.fall = 0.0;
        self.touched = true;
    }

    /// A frame of 0019's: the way with a steady drop, all of it slowed, and the turns with it.
    fn drop(&mut self, at: &mut [f32; 4]) {
        at[0] += self.way[0];
        at[1] = at[1] + self.gravity + self.way[1];
        at[2] += self.way[2];
        for v in &mut self.way {
            *v *= self.drag;
        }
        for s in &mut self.spin {
            if f64::from(*s).abs() > f64::from(0.1f32) {
                *s *= 0.9;
            }
        }
    }
}

impl Effect {
    /// The set-up: the attacker's motions begin at once, the coins after its wait.
    pub(super) fn spare_change_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let file = file(self.magic);
        od.motions = motions(t, file.motions);
        self.step_motions(t, od, h);
        od.coins.clear();
        t.frame.tasks.add(0, Job::CoinBounces);
        if let Some(n) = t.frame.tasks.add(2, Job::ThrowCoins) {
            let attacker = u32::from(t.frame.targets.attacker);
            t.frame.tasks.list[n].count = self.space.u32(file.waits + 4 * attacker) as i32;
        }
    }

    /// The throw, once the wait is over: up to three glitters along the way for 1000 gil and more, and the coins.
    pub(super) fn throw_coins(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        task.count -= 1;
        if task.count > 0 {
            return;
        }
        task.job = Job::SpareChangeEnd;
        let Some(mut od) = t.overdrive.take() else { return };
        self.make_coins(t, &mut od, h);
        t.overdrive = Some(od);
    }

    fn make_coins(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let file = file(self.magic);
        let speed = if self.magic == 18 { 5.0 } else { 3.0 };
        let targets = &t.frame.targets;
        let (attacker, target) = (u32::from(targets.attacker), targets.handle(0));
        let slot = targets.slots.first().copied().unwrap_or(0xff);
        let element = self.space.u32(file.hands + 4 * attacker);
        let Some(api) = h.api.as_deref() else { return };
        let mut amount = api.paid_gil();
        amount = if amount < 0 { 1 } else { amount.min(9999) };
        let Some(hand) = api.element_place(targets.attacker_handle, element) else {
            log::error!("GAP: effect {}: element {element} of the attacker is not placed", self.magic);
            return;
        };
        let to = api.chr_point(target, 0x10);
        let (behind, ground) = (api.reach(slot) * -0.5, api.chr_ground(target));
        log::trace!("effect {}: {amount} gil thrown", self.magic);
        let (dx, dy, dz) = (to[0] - hand[0], to[1] - hand[1], to[2] - hand[2]);
        let pitch = f64::from(dy).atan2(f64::from(dz * dz + dx * dx).sqrt()) as f32;
        let yaw = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
        let glitters = match amount {
            6000.. => 3,
            3000.. => 2,
            1000.. => 1,
            _ => 0,
        };
        if glitters > 0 {
            let distance = f64::from(dx * dx + dy * dy + dz * dz).sqrt() as f32;
            let every = (distance / speed) as i32 / (glitters + 1);
            let mut at = hand;
            for n in 1..=glitters {
                let i = self.file_part(&mut t.frame, h, GLITTER, GLITTER_SCALE, every * n, None);
                let roll = self.reel_random(h, PI);
                let p = &mut t.frame.parts[i];
                for (v, d) in at.iter_mut().zip([dx, dy, dz]) {
                    *v += d / (glitters as f32 + 1.0);
                }
                p.offset = [at[0], at[1], at[2], 1.0];
                p.turn = [pitch, yaw, roll];
                p.part.colour[3] = 0x800;
            }
        }
        let mut kind = 0;
        while amount > 0 && kind < 7 {
            let worth = self.space.u32(file.amounts + 4 * kind) as i32;
            if amount < worth {
                kind += 1;
                continue;
            }
            if od.coins.len() >= COINS {
                break;
            }
            self.make_coin(t, od, h, &file, kind, speed, (hand, to, yaw, behind, ground));
            amount -= worth;
        }
    }

    /// A coin from the hand to about the target's point 0x10, not under its ground; the first has the sounds.
    #[allow(clippy::too_many_arguments)]
    fn make_coin(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        file: &CoinFile,
        kind: u32,
        speed: f32,
        (hand, to, yaw, behind, ground): ([f32; 3], [f32; 4], f32, f32, f32),
    ) {
        let record = self.space.u32(file.records + 4 * kind);
        let i = self.file_part(&mut t.frame, h, record, COIN_SCALE, 0, None);
        let x = self.reel_random(h, 5.0);
        let y = self.reel_random(h, 5.0);
        let about = turned_by(yaw, [x, y, self.reel_random(h, 3.0) + behind, 1.0]);
        let mut target: [f32; 3] = std::array::from_fn(|k| to[k] + about[k]);
        if ground < target[1] {
            target[1] = ground;
        }
        let mut speed = speed;
        if od.coins.is_empty() {
            let sounds = self.file_sounds(&mut t.frame, file.throw_sounds);
            t.frame.parts[i].sounds = Some(sounds);
        } else {
            speed += self.reel_random(h, 1.0);
        }
        let (dx, dy, dz) = (target[0] - hand[0], target[1] - hand[1], target[2] - hand[2]);
        let pitch = f64::from(dy).atan2(f64::from(dz * dz + dx * dx).sqrt()) as f32;
        let yaw = turned(f64::from(dz).atan2(f64::from(dx)) as f32);
        let step = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, -speed, 0.0]);
        let p = &mut t.frame.parts[i];
        p.offset = [hand[0], hand[1], hand[2], 1.0];
        p.turn = [pitch, yaw, 0.0];
        let spin = std::array::from_fn(|_| self.reel_random(h, f32::from_bits(0x3ea0_d97c)));
        od.coins.push(Coin {
            part: i,
            target,
            step: [step[0], step[1], step[2]],
            speed,
            spin,
            kind,
            ..Coin::default()
        });
        t.frame.tasks.add(0, Job::Coin(od.coins.len() - 1));
    }

    /// A coin on its way: a step a frame from its second on, turning; within a step of where it goes it lands there.
    pub(super) fn coin_step(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let c = &mut od.coins[n];
        let p = &mut t.frame.parts[c.part];
        let next: [f32; 3] =
            std::array::from_fn(|k| if c.moving { p.offset[k] + c.step[k] } else { p.offset[k] });
        let left: [f32; 3] = std::array::from_fn(|k| next[k] - c.target[k]);
        let far = f64::from(left[1] * left[1] + left[0] * left[0] + left[2] * left[2]).sqrt() as f32;
        if far <= c.speed {
            p.offset = [c.target[0], c.target[1], c.target[2], 1.0];
            let coin = *c;
            let bounce = self.coin_lands(t, h, &coin, n == 0);
            if let Some(od) = t.overdrive.as_mut() {
                od.coins[n].bounce = bounce;
            }
            return TaskEnd::Free;
        }
        if c.moving {
            p.offset = [next[0], next[1], next[2], p.offset[3]];
        }
        c.moving = true;
        turn(&mut p.turn, c.spin);
        TaskEnd::Keep
    }

    /// Where a coin lands: its flash, turned back the way it came, the first with the hits and the sounds; and how it
    /// goes on from there: on the ground anywhere (0018), or on along its way a little (0019).
    fn coin_lands(&mut self, t: &mut Toolkit, h: &mut Host, coin: &Coin, first: bool) -> Bounce {
        let file = file(self.magic);
        let hits = first.then_some((0, Callback::AllHits));
        let i = self.file_part(&mut t.frame, h, LANDING, file.landings + 4 * coin.kind, 0, hits);
        let back = wrap(t.frame.parts[coin.part].turn[1] + PI);
        let sounds = first.then(|| self.file_sounds(&mut t.frame, file.landing_sounds));
        let p = &mut t.frame.parts[i];
        p.offset = [coin.target[0], coin.target[1], coin.target[2], 1.0];
        p.turn[1] = back;
        p.sounds = sounds;
        let bounces = self.magic == 18;
        let most = if bounces { 0.8 } else { 0.4 };
        let spin = std::array::from_fn(|_| self.reel_random(h, most));
        let any = self.reel_random(h, PI);
        let out = if bounces { self.reel_unit(h, 1.5) + 0.5 } else { self.reel_unit(h, 0.5) };
        let out = apply4(&rot_y(&IDENTITY, any), [0.0, 0.0, out, 1.0]);
        if bounces {
            let up = -self.reel_unit(h, 1.8);
            let ground = h.api.as_deref().map_or(0.0, |a| a.chr_ground(t.frame.targets.handle(0)));
            Bounce {
                spin,
                way: [out[0], up, out[2]],
                gravity: 0.15,
                drag: 0.95,
                ground: ground - 1.0,
                keeps: 0.6,
                scatter: self.reel_unit(h, 1.0),
                fading: FADING,
                ..Bounce::default()
            }
        } else {
            // (The height is drawn twice; the second counts.)
            self.reel_unit(h, 0.5);
            let up = -self.reel_unit(h, 0.5);
            Bounce {
                spin,
                way: [coin.step[0] * 0.1 + out[0], up, coin.step[2] * 0.1 + out[2]],
                gravity: 0.2,
                drag: 0.92,
                fading: FADING,
                hold: 0x1e,
                ..Bounce::default()
            }
        }
    }

    /// The landed coins' frame: each goes on, and fades once it has touched the ground (0018) or its hold is over
    /// (0019).
    pub(super) fn coin_bounces(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        for c in &mut od.coins {
            let b = &mut c.bounce;
            if b.fading == 0 {
                continue;
            }
            let fades = if self.magic == 18 { b.touched } else { b.hold == 0 };
            let mut alpha = 0x1000;
            if fades {
                b.fading -= 1;
                if b.fading == 0 {
                    self.free_sdk_part(&mut t.frame, h, c.part);
                    continue;
                }
                alpha = (b.fading * 0x1000 / FADING) as u16;
            } else if self.magic != 18 {
                b.hold -= 1;
            }
            let p = &mut t.frame.parts[c.part];
            p.part.colour[3] = alpha;
            turn(&mut p.turn, b.spin);
            if self.magic == 18 {
                b.step(&mut p.offset, |x| self.reel_random(h, x));
            } else {
                b.drop(&mut p.offset);
            }
        }
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// The end: the attacker's motions over and every part gone.
    pub(super) fn spare_change_end(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none && moved {
            task.count = 3;
            task.job = Job::Ending;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coin_comes_to_rest_on_the_ground() {
        let mut b =
            Bounce { way: [1.0, -1.0, 0.0], gravity: 0.15, drag: 0.95, keeps: 0.6, ..Bounce::default() };
        let mut at = [0.0, -5.0, 0.0, 1.0];
        let mut touches = 0;
        for _ in 0..200 {
            b.step(&mut at, |_| 0.0);
            assert!(at[1] <= 0.0, "never under the ground");
            touches += i32::from(at[1] == 0.0);
        }
        assert!(touches > 100 && b.gravity == 0.0 && b.way[1] == 0.0);
        assert!(at[0] > 5.0);
    }
}
