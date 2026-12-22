//! Bribe on the toolkit's frame (magic_0055, and magic_0067: the same without the enemies that back away): the
//! attacker runs up to its target and throws it the gil; a target the gil pays off turns round, runs away along a
//! curve and fades. Decompiles: work/decomp/magic0055, magic0067.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::lunge::Lunge;
use super::overdrives::{MotionSeq, OverdriveState, turned, turned_by};
use super::sdk::{Task, TaskEnd};
use std::f32::consts::{PI, TAU};

/// The frames of the way out, and how many before its end the target starts to fade over as many.
const WAY_OUT: i32 = 0x3c;
const FADE: i32 = 10;
/// How far along the way the run's three middle points lie.
const RUN: [f32; 3] = [0.2, f32::from_bits(0x3f8c_cccd), 1.0];
/// 1.51 and 0.499999, the weights of the way out's rounding.
const ROUND: f32 = f32::from_bits(0x3fc1_47ae);
const ROUND_FROM: f32 = f32::from_bits(0x3eff_ffde);

/// Bribe's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bribe {
    /// The gil pays the first target off (its new status words' second, bit 8: it leaves the battle).
    paid_off: bool,
    /// The frames until the throw, and from the throw to the gil's landing.
    run: i32,
    landing: i32,
    /// The target's way out: its places and facings, how far along it is, the frames left; it backs away with its
    /// own facing kept; its motions.
    points: [[f32; 4]; 6],
    along: f32,
    left: i32,
    backs_away: bool,
    motions: MotionSeq,
    /// The hits have landed.
    over: bool,
}

/// The files' own addresses: by attacker the frames before its run, before the gil and until it lands, and the
/// element that throws it; the motions of the run (the target's too) and of the throw, the sounds of the gil and of
/// the way out, the ways out (backing away: 0 without) and the gil's size.
struct BribeFile {
    waits: u32,
    gil_waits: u32,
    landings: u32,
    hands: u32,
    run_motions: u32,
    throw_motions: u32,
    gil_sounds: u32,
    way_sounds: u32,
    way: u32,
    way_back: u32,
    backing: u32,
    scale: u32,
}

fn file(magic: u32) -> BribeFile {
    if magic == 55 {
        BribeFile {
            waits: 0x1000_7534,
            gil_waits: 0x1000_7518,
            landings: 0x1000_703c,
            hands: 0x1000_7564,
            run_motions: 0x1000_7554,
            throw_motions: 0x1000_70e8,
            gil_sounds: 0x1000_7024,
            way_sounds: 0x1000_7584,
            way: 0x1000_74b8,
            way_back: 0x1000_7058,
            backing: 0x1000_7508,
            scale: 0x1000_621c,
        }
    } else {
        BribeFile {
            waits: 0x1000_654c,
            gil_waits: 0x1000_6530,
            landings: 0x1000_60f4,
            hands: 0x1000_657c,
            run_motions: 0x1000_656c,
            throw_motions: 0x1000_6110,
            gil_sounds: 0x1000_60dc,
            way_sounds: 0x1000_659c,
            way: 0x1000_64e0,
            way_back: 0,
            backing: 0,
            scale: 0x1000_521c,
        }
    }
}

/// `b` moved by whole turns to within half a turn of `a`.
fn nearest(a: f32, b: f32) -> f32 {
    if b < a {
        if a - b > PI { b + TAU } else { b }
    } else if b - a > PI {
        b - TAU
    } else {
        b
    }
}

/// The way out `t` points along: straight between two points, each rounded toward its neighbours' middle near it.
fn way_place(p: &[[f32; 4]; 6], k: usize, t: f32) -> f32 {
    rounded(t, |i| p[i][k], |_, b| b)
}

/// Its facing there, the same over the turns' nearest ways.
fn way_facing(p: &[[f32; 4]; 6], t: f32) -> f32 {
    let mut a = rounded(t, |i| p[i][3] + PI, nearest);
    let turns = (a / TAU) as i32;
    if turns > 0 {
        a -= turns as f32 * TAU;
    }
    if a < 0.0 { a + PI } else { a - PI }
}

fn rounded(t: f32, point: impl Fn(usize) -> f32, near: impl Fn(f32, f32) -> f32) -> f32 {
    let i = (t as i32).clamp(0, 5) as usize;
    let mut a = point(i);
    let mut b = if i == 5 { a } else { near(a, point(i + 1)) };
    let f = t - i as f32;
    if f < 0.5 {
        if i != 0 {
            let before = near(a, point(i - 1));
            a += ((before + b) * 0.5 - a) / (ROUND / (0.5 - f));
        }
    } else {
        let after = near(b, point(if i < 4 { i + 2 } else { 5 }));
        b += ((after + a) * 0.5 - b) / (ROUND / (f - ROUND_FROM));
    }
    if f == 0.0 { a } else { (b - a) / (1.0 / f) + a }
}

impl Effect {
    /// The start: whether the command pays the target off.
    pub(super) fn bribe_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let targets = &t.frame.targets;
        let first = targets.slots.first().copied();
        let paid_off = h
            .api
            .as_deref()
            .zip(first)
            .is_some_and(|(api, s)| api.damage_status(targets.attacker, s).words_on[1] & 0x100 != 0);
        log::trace!("effect {}: the target is paid off: {paid_off}", self.magic);
        od.bribe = Some(Box::new(Bribe { paid_off, ..Bribe::default() }));
    }

    /// The set-up: after its wait the attacker runs to 12 and the target's reach short of the target, a frame for
    /// every two of the distance; 7 frames before it arrives the throw begins.
    pub(super) fn bribe_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let file = file(self.magic);
        let targets = &t.frame.targets;
        let (attacker, target) = (targets.attacker, targets.handle(0));
        let slot = targets.slots.first().copied().unwrap_or(0xff);
        let Some(api) = h.api.as_deref() else { return };
        let Some(s) = od.bribe.as_deref_mut() else { return };
        let here = api.chr_position(targets.attacker_handle);
        let mut to = api.chr_position(target);
        // 0055 stays at the attacker's own height.
        if self.magic == 55 {
            to[1] = here[1];
        }
        let yaw = turned(f64::from(to[2] - here[2]).atan2(f64::from(to[0] - here[0])) as f32);
        let short = turned_by(yaw, [0.0, 0.0, api.reach(slot) + 12.0, 1.0]);
        let to = std::array::from_fn(|k| to[k] + short[k]);
        let way: [f32; 3] = std::array::from_fn(|k| here[k] - to[k]);
        let distance = f64::from(way[1] * way[1] + way[0] * way[0] + way[2] * way[2]).sqrt() as f32;
        let frames = (distance * 0.5) as i32;
        let wait = self.space.u32(file.waits + 4 * u32::from(attacker)) as i32;
        od.lunges = vec![Lunge::run(api.home_place_now(attacker), to, RUN, wait, frames)];
        t.frame.tasks.add(1, Job::Lunge(0));
        s.run = (wait - 7 + frames).max(1);
        od.motions = motions(t, file.run_motions);
        t.frame.tasks.add(0, Job::Bribe);
    }

    /// Its frame: the run, the throw with the gil at the attacker's hand, and once the gil lands the hits, or the
    /// target's way out first. It ends with the gil gone, the hits landed and the attacker's motions over.
    pub(super) fn bribe_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let Some(mut od) = t.overdrive.take() else { return };
        let Some(mut s) = od.bribe.take() else {
            t.overdrive = Some(od);
            return;
        };
        let attacker = t.frame.targets.attacker;
        if s.run < 1 {
            if s.landing > 0 {
                s.landing -= 1;
                if s.landing == 0 {
                    if s.paid_off {
                        self.way_out(t, &mut s, h);
                    } else {
                        if let Some(api) = h.api.as_deref_mut() {
                            api.set_damage_all(attacker, -5, 0);
                        }
                        s.over = true;
                    }
                }
            }
        } else {
            s.run -= 1;
            if s.run == 0 {
                self.throw_gil(t, &mut od, &mut s, h);
            }
        }
        let moved = self.step_motions(t, &mut od, h);
        if s.left > 0 || s.motions.list != 0 {
            std::mem::swap(&mut od.motions, &mut s.motions);
            self.step_motions(t, &mut od, h);
            std::mem::swap(&mut od.motions, &mut s.motions);
        }
        let over = s.over;
        od.bribe = Some(s);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        if none && over && moved {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// The throw: the gil starts at the attacker's hand as its first frame comes, turned the attacker's way.
    fn throw_gil(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut Bribe, h: &mut Host) {
        let file = file(self.magic);
        let (attacker, handle) = (t.frame.targets.attacker, t.frame.targets.attacker_handle);
        let by_attacker = |e: &Effect, table: u32| e.space.u32(table + 4 * u32::from(attacker));
        let wait = by_attacker(self, file.gil_waits) as i32;
        let hand = by_attacker(self, file.hands);
        od.motions = motions(t, file.throw_motions);
        s.landing = by_attacker(self, file.landings) as i32 + wait;
        let facing = h.api.as_deref().map_or(0.0, |a| a.chr_facing(handle));
        let i = self.file_part(&mut t.frame, h, 0, file.scale, wait, None);
        let sounds = self.file_sounds(&mut t.frame, file.gil_sounds);
        let p = &mut t.frame.parts[i];
        p.turn[1] = turned(facing);
        p.each_frame = Some(Callback::ElementPlace { handle, element: hand });
        p.sounds = Some(sounds);
    }

    /// The target's way out begins: five points from its place away from the attacker, or straight back for the
    /// enemies that back away.
    fn way_out(&mut self, t: &mut Toolkit, s: &mut Bribe, h: &mut Host) {
        let file = file(self.magic);
        let targets = &t.frame.targets;
        let (slot, target) = (targets.slots.first().copied().unwrap_or(0xff), targets.handle(0));
        let Some(api) = h.api.as_deref() else { return };
        let id = api.chr_id(slot);
        s.backs_away = file.backing != 0
            && (0..)
                .map(|n| self.space.u32(file.backing + 4 * n))
                .take_while(|&v| v != u32::MAX)
                .any(|v| v == id);
        let (from, here) = (api.chr_position(targets.attacker_handle), api.chr_position(target));
        let facing = turned(api.chr_facing(target));
        let away = if s.backs_away {
            facing
        } else {
            turned(f64::from(from[2] - here[2]).atan2(f64::from(from[0] - here[0])) as f32)
        };
        let list = if s.backs_away { file.way_back } else { file.way };
        s.points[0] = [here[0], here[1], here[2], facing];
        for n in 1..6 {
            let v = std::array::from_fn(|k| self.space.f32(list + 0x10 * (n as u32 - 1) + 4 * k as u32));
            let v = turned_by(away, v);
            let (last, now) = (s.points[n - 1], [v[0] + here[0], v[1] + here[1], v[2] + here[2]]);
            let way = f64::from(now[2] - last[2]).atan2(f64::from(now[0] - last[0])) as f32;
            s.points[n] = [now[0], now[1], now[2], turned(way)];
        }
        s.left = WAY_OUT;
        s.along = 0.0;
        s.motions = MotionSeq { target: 0, slot, handle: target, ..motions(t, file.run_motions) };
        let sounds = self.file_sounds(&mut t.frame, file.way_sounds);
        t.frame.tasks.add(0, Job::TargetSounds(sounds));
        t.frame.tasks.add(1, Job::WayOut);
    }

    /// A frame of the way out, a tenth of a point each; at its end the hits land.
    pub(super) fn way_out_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let attacker = t.frame.targets.attacker;
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.bribe.as_deref_mut()) else {
            return TaskEnd::Free;
        };
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        s.left -= 1;
        if s.left == 0 {
            api.set_damage_all(attacker, -5, 0);
            s.over = true;
            return TaskEnd::Free;
        }
        if s.left == FADE {
            api.shade(slot, 0, FADE);
        }
        s.along += 0.1;
        let (x, z) = (way_place(&s.points, 0, s.along), way_place(&s.points, 2, s.along));
        if !s.backs_away {
            api.face(slot, turned(way_facing(&s.points, s.along)));
        }
        api.set_place(slot, [x, s.points[0][1], z, 1.0]);
        TaskEnd::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_out_passes_between_its_points() {
        let mut p = [[0.0; 4]; 6];
        for (n, q) in p.iter_mut().enumerate() {
            *q = [n as f32 * 10.0, 0.0, 0.0, 1.0];
        }
        // Along a straight way the rounding changes nothing between its points, and the facing holds.
        for t in [0.0, 0.3, 1.25, 2.7, 3.6] {
            assert!((way_place(&p, 0, t) - t * 10.0).abs() < 0.01, "{t}: {}", way_place(&p, 0, t));
            assert!((way_facing(&p, t) - 1.0).abs() < 1e-5);
        }
        // Over the half turn it takes the short way.
        p[0][3] = 3.0;
        p[1][3] = -3.0;
        p[2][3] = -3.0;
        assert!(way_facing(&p, 0.5).abs() > 3.0);
    }
}
