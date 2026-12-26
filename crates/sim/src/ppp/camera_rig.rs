//! The effect toolkit's camera rig (10003ae0 / 10003d80 in magic_0304): three cameras, one of them on, each with an eye,
//! a target, a roll and a distance that the timeline's opcodes 23–31 set or send along the points of the file, seen
//! from the world or from a body's place. 0303 and 0253 drive the same rig from their own functions.

use super::driver::{Effect, Host};
use super::overdrives::path_point_by;
use crate::chr::elements::{IDENTITY, Mat, apply4, rot_x, rot_y, rot_z};
use std::f32::consts::{PI, TAU};

/// What a way's three floats a point are: a place, or the pitch, the yaw and the distance about the other end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Points {
    Places,
    Orbit,
}

/// A run along the `n` points at `from`, a point every 1 / `step` frames, for `left` frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    from: u32,
    n: i32,
    along: f32,
    step: f32,
    left: i32,
    /// Five numbers a quartic takes the way at (none: evenly, a point every so many frames).
    pace: Option<u32>,
    /// The quartic never takes it past the last point.
    stops: bool,
}

impl Run {
    fn new(from: u32, n: i32, frames: i32) -> Run {
        Run {
            from,
            n,
            along: 0.0,
            step: 1.0 / frames as f32,
            left: n.wrapping_mul(frames),
            pace: None,
            stops: false,
        }
    }

    /// The same over all its frames at once, how far along by the quartic of the five numbers at `pace`.
    fn paced(from: u32, n: i32, frames: i32, pace: u32) -> Run {
        let left = n.wrapping_mul(frames);
        Run { from, n, along: 0.0, step: 1.0 / left as f32, left, pace: Some(pace), stops: false }
    }

    /// A frame on: whether it goes on past this one.
    fn advance(&mut self) -> bool {
        self.left -= 1;
        if self.left == 0 {
            return false;
        }
        self.along += self.step;
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Camera {
    /// The frame its eye and target are given in (none: the world).
    local: Option<Mat>,
    roll: f32,
    eye: [f32; 4],
    target: [f32; 4],
    eye_way: Option<(Points, Run)>,
    target_way: Option<(Points, Run)>,
    roll_way: Option<Run>,
    distance_way: Option<Run>,
    distance: f32,
    on: bool,
    /// Its trembling: how far a draw moves the target and the eye at most, and how many draws each takes.
    trembles: Option<[(f32, i32); 2]>,
    /// A shot's: the roll straight to another, what the distance grows by each frame, and how far a draw moves each axis of
    /// the eye and the target.
    roll_to: Option<RollTo>,
    distance_by: Option<f32>,
    shakes: Option<f32>,
}

/// A roll from one to another, the short way round, and the one it ends at.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RollTo {
    from: f32,
    to: f32,
    last: f32,
    left: i32,
    frames: i32,
}

/// A shot of an effect whose camera has a list of them (0515's 0x28-byte records): the points of its two ways, the numbers its
/// pace is by (0: evenly), its distances and its rolls, and the frame of the list it ends at.
const SHOT_TARGET: u32 = 8;
const SHOT_PACE: u32 = 0x10;
const SHOT_DISTANCES: u32 = 0x14;
const SHOT_ROLLS: u32 = 0x1c;
const SHOT_ENDS: u32 = 0x24;
pub(super) const SHOT: u32 = 0x28;

#[derive(Debug, Clone, PartialEq)]
pub struct CameraRig {
    camera: u32,
    current: usize,
    cameras: [Camera; 3],
}

impl CameraRig {
    /// 10003ae0: the effect camera taken, its own moves stopped, the battle's special camera held.
    pub(super) fn start(api: &mut dyn super::sdk::EffectApi, actor: bool) -> CameraRig {
        CameraRig::start_for(api, 0, actor)
    }

    /// The same for an owner of the effect cameras.
    pub(super) fn start_for(api: &mut dyn super::sdk::EffectApi, owner: u32, actor: bool) -> CameraRig {
        let camera = api.camera_get(owner, 0, 7);
        api.camera_move_stop(camera, 0);
        api.camera_move_stop(camera, 1);
        if !actor {
            api.special_camera_pause(1);
        }
        let one = Camera {
            local: None,
            roll: 0.0,
            eye: [0.0, 0.0, 0.0, 1.0],
            target: [0.0, 0.0, 0.0, 1.0],
            eye_way: None,
            target_way: None,
            roll_way: None,
            distance_way: None,
            distance: 1024.0,
            on: false,
            trembles: None,
            roll_to: None,
            distance_by: None,
            shakes: None,
        };
        CameraRig { camera, current: 0, cameras: [one.clone(), one.clone(), one] }
    }

    /// The first camera's point (what opcode 25 and the ways of 28 / 29 with 0 move), in the world.
    pub(super) fn point(&self) -> [f32; 4] {
        let c = &self.cameras[0];
        c.local.as_ref().map_or(c.eye, |m| apply4(m, c.eye))
    }

    /// The first camera on.
    pub(super) fn turn_on(&mut self) {
        self.cameras[0].on = true;
    }

    /// The first camera's eye and target moved on each axis by a draw of at most this, each frame (10001b40 in 0515); none: no
    /// more.
    pub(super) fn shake(&mut self, reach: Option<f32>) {
        self.cameras[0].shakes = reach;
    }

    /// The first camera seen from a body's place.
    pub(super) fn set_local(&mut self, m: Mat) {
        self.cameras[0].local = Some(m);
    }
}

/// `b` on the side of `a` it is nearer.
fn beside(a: f32, b: f32) -> f32 {
    if a > b {
        if a - b > PI { b + TAU } else { b }
    } else if b - a > PI {
        b - TAU
    } else {
        b
    }
}

/// 10007860: [`path_point_by`] over angles, each taken the short way round from its neighbour.
fn path_angle_by(at: impl Fn(i32) -> f32, n: i32, t: f32) -> f32 {
    let at = |k: i32| at(k) + PI;
    let i = t as i32;
    let mut p0 = at(i);
    let mut p1 = if i == n - 1 { p0 } else { beside(p0, at(i + 1)) };
    let f = t - i as f32;
    if 0.5 > f {
        if i != 0 {
            let before = beside(p0, at(i - 1));
            p0 += ((before + p1) * 0.5 - p0) / (1.51 / (0.5 - f));
        }
    } else {
        let after = beside(p1, at(if i < n - 2 { i + 2 } else { n - 1 }));
        p1 += ((after + p0) * 0.5 - p1) / (1.51 / (f - 0.499_999));
    }
    let mut v = if f == 0.0 { p0 } else { (p1 - p0) / (1.0 / f) + p0 };
    let turns = (v / TAU) as i32;
    if turns > 0 {
        v -= turns as f32 * TAU;
    }
    if 0.0 > v { v + PI } else { v - PI }
}

impl Effect {
    /// One frame of an eye's or a target's way (10004370, 10004510) about `about`; the way ends on its last point.
    fn rig_way(&self, way: &mut Option<(Points, Run)>, out: &mut [f32; 4], about: [f32; 4]) {
        let Some((points, run)) = way else { return };
        let (from, n) = (run.from, run.n);
        let at = |k: i32, c: u32| self.space.f32(from.wrapping_add((k * 12) as u32 + 4 * c));
        let going = run.advance();
        let along = self.rig_along(run);
        let points = *points;
        let place = |c: u32| if going { path_point_by(|k| at(k, c), n, along) } else { at(n - 1, c) };
        let angle = |c: u32| if going { path_angle_by(|k| at(k, c), n, along) } else { at(n - 1, c) };
        match points {
            Points::Places => {
                for c in 0..3 {
                    out[c as usize] = place(c);
                }
            }
            Points::Orbit => {
                let m = rot_y(&rot_x(&rot_z(&IDENTITY, 0.0), angle(0)), angle(1));
                let v = apply4(&m, [0.0, 0.0, place(2), 1.0]);
                *out = [about[0] + v[0], about[1] + v[1], about[2] + v[2], about[3]];
            }
        }
        if !going {
            *way = None;
        }
    }

    /// How far along a run is: evenly, or by its quartic (100048d0 and 10004b70 in 0430).
    fn rig_along(&self, run: &Run) -> f32 {
        let Some(k) = run.pace else { return run.along };
        let k: [f32; 5] = std::array::from_fn(|i| self.space.f32(k + 4 * i as u32));
        let t = run.along;
        let r = 1.0 - t;
        let (rr, tt) = (r * r, t * t);
        let v = r * t * rr * 4.0 * k[1]
            + rr * rr * k[0]
            + tt * rr * 4.0 * k[2]
            + tt * r * t * 4.0 * k[3]
            + tt * tt * k[4];
        if run.stops && run.n as f32 <= v { run.n as f32 - 1e-6 } else { v }
    }

    /// 0515's 10003f70: the first camera on the shot at `at`, `clock` frames after its list began.
    pub(super) fn rig_shot(&self, rig: &mut CameraRig, at: u32, clock: i32) {
        let left = self.space.u32(at + SHOT_ENDS) as i32 - clock;
        let pace = Some(self.space.u32(at + SHOT_PACE)).filter(|p| *p != 0);
        let way = |at: u32| {
            let (from, n) = (self.space.u32(at), self.space.u32(at + 4) as i32);
            let step = if pace.is_some() { 1.0 / left as f32 } else { 1.0 / (left as f32 / n as f32) };
            Some((Points::Places, Run { from, n, along: 0.0, step, left, pace, stops: true }))
        };
        let c = &mut rig.cameras[0];
        c.eye_way = way(at);
        c.target_way = way(at + SHOT_TARGET);
        let distances = at + SHOT_DISTANCES;
        (c.distance_way, c.distance_by) = if pace.is_some() {
            let step = 1.0 / left as f32;
            (Some(Run { from: distances, n: 2, along: 0.0, step, left: left * 2, pace, stops: true }), None)
        } else {
            let [from, to] = [0, 4].map(|o| self.space.f32(distances + o));
            c.distance = from;
            (None, Some((to - from) / left as f32))
        };
        let [from, last] = [0, 4].map(|o| self.space.f32(at + SHOT_ROLLS + o));
        let to = if 0.0 <= from {
            if last < 0.0 && PI < from - last { last + PI + PI } else { last }
        } else if 0.0 < last && PI < last - from {
            -PI - (PI - last)
        } else {
            last
        };
        c.roll_to = Some(RollTo { from, to, last, left, frames: left });
    }

    /// 10003d80: every camera's frame, and the one that is on put on the screen.
    pub(super) fn rig_step(&mut self, rig: &mut CameraRig, h: &mut Host) {
        for c in &mut rig.cameras {
            let eye = c.eye;
            self.rig_way(&mut c.target_way, &mut c.target, eye);
            let target = c.target;
            self.rig_way(&mut c.eye_way, &mut c.eye, target);
            if let Some(run) = &mut c.roll_way {
                let going = run.advance();
                let at = |k: i32| self.space.f32(run.from.wrapping_add(4 * k as u32));
                c.roll = if going { path_angle_by(at, run.n, run.along) } else { at(run.n - 1) };
                if !going {
                    c.roll_way = None;
                }
            }
            if let Some(r) = &mut c.roll_to {
                r.left -= 1;
                if r.left == 0 {
                    c.roll = r.last;
                    c.roll_to = None;
                } else {
                    let k = r.left as f32 / r.frames as f32;
                    let v = (1.0 - k) * r.to + r.from * k;
                    c.roll = if PI < v {
                        v - TAU
                    } else if v < -PI {
                        v + TAU
                    } else {
                        v
                    };
                }
            }
            if let Some(run) = &mut c.distance_way {
                let going = run.advance();
                let along = self.rig_along(run);
                let at = |k: i32| self.space.f32(run.from.wrapping_add(4 * k as u32));
                c.distance = if going { path_point_by(at, run.n, along) } else { at(run.n - 1) };
                if !going {
                    c.distance_way = None;
                }
            }
            // (The first frame of a shot has its first distance.)
            let grown = c.distance_by.map(|by| c.distance + by);
            // 100048b0 in 0304: the target and the eye each moved along all three axes by the same sum of draws.
            if let Some(trembles) = c.trembles {
                for ((reach, draws), at) in trembles.into_iter().zip([&mut c.target, &mut c.eye]) {
                    let by: f32 = (0..draws).map(|_| self.reel_random(h, reach)).fold(0.0, |a, b| b + a);
                    at[..3].iter_mut().for_each(|v| *v += by);
                }
            }
            if let Some(reach) = c.shakes {
                for at in [&mut c.eye, &mut c.target] {
                    at[..3].iter_mut().for_each(|v| *v += self.reel_random(h, reach));
                }
            }
            let distance = c.distance;
            c.distance = grown.unwrap_or(distance);
            if !c.on {
                continue;
            }
            let seen = |v: [f32; 4]| c.local.as_ref().map_or(v, |m| apply4(m, v));
            if let Some(api) = h.api.as_deref_mut() {
                api.camera_set_vec(rig.camera, 1, seen(c.eye));
                api.camera_set_vec(rig.camera, 0, seen(c.target));
                api.camera_set_roll(rig.camera, c.roll);
                api.camera_set_distance(rig.camera, distance);
            }
        }
    }

    /// The timeline's camera opcodes (23–31, 40, 41, 46 and 47): the next opcode's place; none where the camera is not one of the three.
    pub(super) fn rig_opcode(&self, rig: &mut CameraRig, op: u16, pc: u32) -> Option<u32> {
        let arg = self.space.u16(pc + 2);
        let n = if arg == 0xffff && op != 23 { rig.current } else { usize::from(arg) };
        if n >= rig.cameras.len() {
            log::error!("GAP: effect {} timeline opcode {op}: camera {n} of three", self.magic);
            return None;
        }
        let word = |k: u32| self.space.u32(pc + 4 * k);
        let point = |at: u32| [0, 4, 8].map(|o| self.space.f32(at + o));
        if op == 23 {
            rig.cameras[rig.current].on = false;
            rig.current = n;
            rig.cameras[n].on = true;
            return Some(pc + 4);
        }
        let c = &mut rig.cameras[n];
        Some(match op {
            24 => {
                c.distance = self.space.f32(word(1));
                pc + 8
            }
            25 => {
                c.eye[..3].copy_from_slice(&point(word(1)));
                pc + 8
            }
            26 => {
                c.target[..3].copy_from_slice(&point(word(1)));
                pc + 8
            }
            27 => {
                c.roll = self.space.f32(word(1));
                pc + 8
            }
            28 | 29 => {
                let points = if op == 28 { Points::Places } else { Points::Orbit };
                let way = Some((points, Run::new(word(2), word(3) as i32, word(4) as i32)));
                if word(1) == 0 {
                    c.eye_way = way
                } else {
                    c.target_way = way
                }
                pc + 0x14
            }
            30 | 31 => {
                let run = Some(Run::new(word(1), word(2) as i32, word(3) as i32));
                if op == 30 {
                    c.roll_way = run
                } else {
                    c.distance_way = run
                }
                pc + 0x10
            }
            46 | 47 => {
                let points = if op == 46 { Points::Places } else { Points::Orbit };
                let way = Some((points, Run::paced(word(2), word(4) as i32, word(5) as i32, word(3))));
                if word(1) == 0 {
                    c.eye_way = way
                } else {
                    c.target_way = way
                }
                pc + 0x18
            }
            40 => {
                let reach = |k: u32| word(k) as i32 as f32 * 0.000_244_140_62;
                let draws = |k: u32| i32::from(self.space.u16(pc + k));
                c.trembles = Some([(reach(1), draws(0xc)), (reach(2), draws(0xe))]);
                pc + 0x10
            }
            41 => {
                c.trembles = None;
                pc + 4
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_go_the_short_way_round() {
        // From 3 to −3 is over π, not back through 0.
        let points = [3.0f32, -3.0];
        let at = |k: i32| points[k as usize];
        let middle = path_angle_by(at, 2, 0.5);
        assert!(middle.abs() > 3.0, "{middle}");
        assert!((path_angle_by(at, 2, 0.0) - 3.0).abs() < 1e-6);
        // (The curve rounds its own points off, the first apart.)
        assert!(path_angle_by(at, 2, 1.0) < -3.0);
    }

    #[test]
    fn a_run_takes_a_point_every_step() {
        let mut r = Run::new(0, 3, 30);
        let mut frames = 1;
        while r.advance() {
            frames += 1;
        }
        assert_eq!(frames, 90);
        assert!((r.along - 89.0 / 30.0).abs() < 1e-4);
    }
}
