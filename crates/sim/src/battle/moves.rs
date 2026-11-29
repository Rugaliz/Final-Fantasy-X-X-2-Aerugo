//! The battle's moves (the movement part of MsMoveChr): a run to a point (702c, kind | 0x80: speeding up to its
//! top speed, heading and pitch turning towards the point), a timed move (7ab540: so many frames speeding up,
//! cruising and slowing, MsGetTargetDist), the facing turns (795eb0, MsSetChrDirTarget, MsCameraMoveCalc) and
//! the frame step (MsMotionProcess). Then the motion upkeep after the scripts (7aa160).
//!
//! Record fields: +0x415 the move's kind (bit 7 a run), +0x416 its other record, +0x452 its frame, +0x454 /
//! +0x456 / +0x458 its speeding / cruising / slowing frames, +0x45a its frames, +0x45c its start speed, +0x460
//! the run's speed (+0x464 its top, +0x468 its gain), +0x46c the facing's turn per frame, +0x470 / +0x474 /
//! +0x478 the heading, its turn and the turn's gain, +0x47c / +0x480 / +0x484 the same for the pitch, +0x488
//! how far short it stops, +0x490 / +0x494 the facing and its turn, +0x4a0 / +0x4a4 the timed move's covered and
//! whole distance, +0x42b.. the facing turn.

use super::Battle;
use super::places::{self, Vec4};
use super::records::{self as r, Fields};

/// The move's kind (+0x415).
const KIND: usize = 0x415;
const FRAME: usize = 0x452;
const FRAMES: usize = 0x45a;

/// 702c(kind, first speed, top speed, gain, pitch share, pitch gain, heading share, heading gain, facing share):
/// the record runs to the point of `kind` (7a9ac0) from its body's place: the frames it takes at the first speed
/// gaining (√(v₀² + 2·gain·d) − v₀) / gain (or d / v₀), the heading and pitch towards the point, a share of
/// the way turned at once and the rest gained per frame, the facing turned by its share per frame.
#[allow(clippy::too_many_arguments)]
pub fn run_to(
    b: &mut Battle,
    slot: usize,
    kind: u8,
    first: f32,
    top: f32,
    gain: f32,
    pitch_share: f32,
    pitch_gain: f32,
    heading_share: f32,
    heading_gain: f32,
    facing_share: f32,
) {
    let rec = b.records.get_mut(slot);
    rec.set_f32(0x460, first);
    rec.set_f32(0x464, top);
    rec.set_u8(KIND, kind | 0x80);
    rec.set_f32(0x468, gain);
    rec.set_u8(0x417, 0);
    rec.set_f32(0x488, 0.0);
    rec.set_f32(0x498, 0.0);
    let here = places::body_place(b, slot);
    places::move_point_setup(b, slot, kind);
    let (point, short) = places::move_point(b, slot, kind);
    let d = if b.records.get(slot).u8_at(r::GRAVITY_MODE) == 0 {
        places::distance(here, point)
    } else {
        places::ground_distance(here, point)
    };
    let d = d - short;
    let frames_f = if gain == 0.0 {
        f64::from(d) / f64::from(first)
    } else {
        let v = (f64::from(first) * f64::from(first) + 2.0 * f64::from(gain) * f64::from(d)).sqrt() as f32;
        (f64::from(v) - f64::from(first)) / f64::from(gain)
    };
    let frames = frames_f as i32;
    log::trace!(
        "battle: slot {slot:#x} runs from {here:?} to {point:?} ({d} away, {short} short): {frames} frames"
    );
    let rec = b.records.get_mut(slot);
    rec.set_u16(FRAME, 0);
    rec.set_u16(FRAMES, frames as u16);
    let (heading, pitch, _) = places::polar(point, Some(here));
    let facing = places::near(0.0, places::facing(b, slot).unwrap_or(0.0));
    let heading = places::near(facing, heading);
    let turn = heading - facing;
    let rec = b.records.get_mut(slot);
    rec.set_f32(0x494, turn);
    rec.set_f32(0x490, facing);
    let fr = frames as f32;
    let per_frame = if rec.u8_at(r::DIRECTION_FIXED) != 0 {
        0.0
    } else {
        ((f64::from(facing_share) * f64::from(turn.abs())) / f64::from(fr)) as f32
    };
    rec.set_f32(0x46c, per_frame);
    let t = ((f64::from(heading) - f64::from(facing)) * f64::from(heading_share)) as f32;
    rec.set_f32(0x470, heading - t);
    let turn_rate =
        (f64::from(t.abs()) / f64::from(fr) - f64::from(heading_gain) * f64::from(fr) * 0.5) as f32;
    rec.set_f32(0x474, turn_rate);
    rec.set_f32(0x478, heading_gain);
    let pitch = places::near(0.0, pitch);
    let u = pitch * pitch_share;
    rec.set_f32(0x47c, pitch - u);
    let pitch_rate = ((f64::from(u.abs()) * 2.0 - f64::from(pitch_gain) * f64::from(fr) * f64::from(fr))
        / f64::from((frames * 2) as f32)) as f32;
    rec.set_f32(0x480, pitch_rate);
    rec.set_f32(0x484, pitch_gain);
}

/// 7ab540: a timed move of `kind` to its point over `frames` frames: `speed_up` and `slow_down` 128ths of them
/// speeding up and slowing down (+0x454 / +0x458, the rest cruising +0x456), starting at `start` (the run's
/// speed with kind bit 6), stopping `short` short, with `rise` the vertical arc's gain (+0x4a8, +0x419).
#[allow(clippy::too_many_arguments)]
pub fn set_move(
    b: &mut Battle,
    slot: usize,
    kind: u8,
    other: u8,
    start: f32,
    frames: i32,
    speed_up: i32,
    slow_down: i32,
    short: f32,
    extra: f32,
    lower: f32,
    rise: f32,
) {
    let rec = b.records.get_mut(slot);
    rec.set_u16(FRAME, 0);
    rec.set_u8(KIND, kind & 0x3f);
    let slow = ((frames * slow_down + ((frames * slow_down) >> 31 & 0x7f)) >> 7) as i16;
    let speed = ((((frames * speed_up) >> 31 & 0x7f) + frames * speed_up) >> 7) as i16;
    rec.set_u8(0x417, 0);
    rec.set_u16(0x454, speed as u16);
    rec.set_u16(0x458, slow as u16);
    rec.set_u16(0x456, (frames as i16 - slow - speed) as u16);
    let start = if kind & 0x40 != 0 { rec.f32_at(0x460) } else { start };
    rec.set_f32(0x45c, start);
    rec.set_u8(0x416, other);
    rec.set_f32(0x488, short);
    rec.set_u16(FRAMES, frames as u16);
    rec.set_f32(0x48c, extra);
    rec.set_f32(0x498, lower);
    let here = places::body_place(b, slot);
    let rec = b.records.get_mut(slot);
    for (k, v) in here.iter().take(3).enumerate() {
        rec.set_f32(0x390 + 4 * k, *v);
    }
    rec.set_u8(0x419, if rise == 0.0 { 0 } else { 0xff });
    rec.set_f32(0x4a8, if rise == 0.0 { 0.0 } else { rise });
    let kind = b.records.get(slot).u8_at(KIND);
    places::move_point_setup(b, slot, kind);
    let (point, _) = places::move_point(b, slot, kind);
    let v = places::sub(point, here);
    let whole = if b.records.get(slot).u8_at(r::GRAVITY_MODE) == 0 {
        places::length(v)
    } else {
        places::ground_length(v)
    };
    log::trace!(
        "battle: slot {slot:#x} timed move kind {kind:#x} from {here:?} to {point:?} ({whole}) in {frames} frames \
         (up {speed_up}, down {slow_down}, start {start}, short {short})"
    );
    let rec = b.records.get_mut(slot);
    rec.set_f32(0x4a4, whole);
    rec.set_f32(0x4a0, 0.0);
}

/// MsGetTargetDist: where a timed move is at frame `frame` on its way to `point` (`short` short of it): the
/// distance covered speeding up, cruising and slowing (with the start speed +0x45c), along the way from the
/// body's place; +0x4a0 / +0x4a4 keep the covered and whole distance. None when there is no way left.
fn timed_place(b: &mut Battle, slot: usize, frame: i32, short: f32, point: Vec4) -> Option<Vec4> {
    let (p, gone, left) = timed_place_at(b, slot, frame, short, point)?;
    let rec = b.records.get_mut(slot);
    rec.set_f32(0x4a0, gone);
    rec.set_f32(0x4a4, left);
    Some(p)
}

/// [`timed_place`]'s place with the covered and whole distance it would keep (+0x4a0 / +0x4a4).
pub(super) fn timed_place_at(
    b: &Battle,
    slot: usize,
    frame: i32,
    short: f32,
    point: Vec4,
) -> Option<(Vec4, f32, f32)> {
    let here = places::body_place(b, slot);
    let mut v = places::sub(point, here);
    let rec = b.records.get(slot);
    let len = if rec.u8_at(r::GRAVITY_MODE) == 0 {
        places::length(v)
    } else {
        v[1] = 0.0;
        places::ground_length(v)
    };
    let (covered, whole) = (rec.f32_at(0x4a0), rec.f32_at(0x4a4));
    let rest = whole - covered;
    let left = if rest == 0.0 { 0.0 } else { ((f64::from(len) * f64::from(whole)) / f64::from(rest)) as f32 };
    let dir = places::scale(places::normal(v), left);
    let from = places::sub(point, dir);
    if left == 0.0 {
        return None;
    }
    let (cruise, slow, speed) =
        (rec.u16_at(0x456) as i32, rec.u16_at(0x458) as i32, rec.u16_at(0x454) as i32);
    let start = f64::from(rec.f32_at(0x45c));
    let way = f64::from(left) - f64::from(short);
    let denom = ((speed + slow + cruise * 2) * speed) as f32;
    let accel = if denom == 0.0 {
        0.0
    } else {
        (((way * 2.0) - f64::from((slow + (speed + cruise) * 2) as f32) * start) / f64::from(denom)) as f32
    };
    let mut gone: f32;
    let extra: f32;
    if frame < speed {
        let f = frame as f32;
        gone = (f64::from(f) * f64::from(accel) * f64::from(f) * 0.5) as f32;
        extra = (start * f64::from(f)) as f32;
    } else {
        let (top_way, top, brake);
        if speed == 0 {
            let mut br = 0.0f32;
            let t;
            if slow == 0 {
                t = if cruise as f32 != 0.0 { (way / f64::from(cruise as f32)) as f32 } else { 0.0 };
            } else {
                let n = (-((cruise * 2 + slow) * slow)) as f32;
                br = if n == 0.0 { 0.0 } else { ((way * 2.0) / f64::from(n)) as f32 };
                t = -br * slow as f32;
            }
            top_way = 0.0f32;
            top = t;
            brake = br;
        } else {
            let fs = speed as f32;
            top_way = (f64::from(accel) * f64::from(fs) * f64::from(fs) * 0.5 + start * f64::from(fs)) as f32;
            top = (f64::from(accel) * f64::from(fs) + start) as f32;
            brake = if slow as f32 == 0.0 { -0.0 } else { -(top / slow as f32) };
        }
        let cruise_way = (cruise as f32) * top;
        if frame < speed + cruise {
            let covered_now =
                (f64::from(top) * f64::from((frame - speed) as f32) + f64::from(top_way)) as f32;
            return finish_place(b, slot, frame, covered_now, way, left, dir, from);
        }
        let f = (frame - (speed + cruise)) as f32;
        gone = (f64::from(cruise_way) + f64::from(top_way) + f64::from(f) * f64::from(top)) as f32;
        extra = (f64::from(f) * f64::from(brake) * f64::from(f) * 0.5) as f32;
    }
    gone += extra;
    finish_place(b, slot, frame, gone, way, left, dir, from)
}

#[allow(clippy::too_many_arguments)]
fn finish_place(
    b: &Battle,
    slot: usize,
    frame: i32,
    gone: f32,
    way: f64,
    left: f32,
    dir: Vec4,
    from: Vec4,
) -> Option<(Vec4, f32, f32)> {
    let mut gone = gone;
    if i32::from(b.records.get(slot).u16_at(FRAMES)) <= frame {
        gone = way as f32;
    }
    let step = [
        ((f64::from(gone) * f64::from(dir[0])) / f64::from(left)) as f32,
        ((f64::from(dir[1]) * f64::from(gone)) / f64::from(left)) as f32,
        ((f64::from(gone) * f64::from(dir[2])) / f64::from(left)) as f32,
        dir[3],
    ];
    Some((places::add(from, step), gone, left))
}

/// 795eb0: the record turns its facing (unless fixed, +0x41b): `mode` (+0x42b) names what it faces, over `frames`
/// frames speeding up and `slow` slowing (+0x42e..+0x430), +0x431 its other record; the turn starts from its
/// facing (+0x490) and, with `delay` 0, the turn to make is kept (+0x494).
pub fn turn(b: &mut Battle, slot: usize, mode: u8, delay: u8, other: u8, frames: i32, slow: i32) {
    if slot >= r::FULL_SLOTS || b.records.get(slot).u8_at(r::DIRECTION_FIXED) != 0 {
        return;
    }
    let slow = if slow + frames * 2 < 1 { 1 } else { slow };
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x42b, mode);
    rec.set_u8(0x42c, delay);
    rec.set_u8(0x42d, 0);
    rec.set_u8(0x42e, (frames * 2 + slow) as u8);
    rec.set_u8(0x431, other);
    rec.set_u8(0x42f, frames as u8);
    rec.set_u8(0x430, slow as u8);
    let facing = places::near(0.0, places::facing(b, slot).unwrap_or(0.0));
    b.records.get_mut(slot).set_f32(0x490, facing);
    if delay == 0 {
        let (to, _, _) = dir_target(b, slot, [0.0; 4]);
        let to = places::near(facing, to);
        b.records.get_mut(slot).set_f32(0x494, to - facing);
        log::trace!(
            "battle: slot {slot:#x} turns (mode {mode}) from {facing} toward {to} over {frames}+{slow}"
        );
    }
}

/// MsSetChrDirTarget for the facing turn's mode (+0x42b): 1 / 2 (with +0x431 0xff) its battle facing, 3 its
/// battle place, 4 the record +0x416's place, 5 / 10 the last attacker's (10 turned round), 8 the record +0x431's,
/// 9 / 2 its targets' (9 turned round; its battle facing when they are only itself), 0xc the model's facing
/// (+0x4f4), 8 the caller's `point`. Returns the angle, whether it has a point (−1) and whether +0x42c is 0.
/// Modes 6, 7, 0xb and 0xd are not ported.
fn dir_target(b: &mut Battle, slot: usize, point: Vec4) -> (f32, bool, bool) {
    let here = places::body_place(b, slot);
    let rec = b.records.get(slot);
    let mut round = 0.0f32;
    let mut angle = 0.0f32;
    let mut pointed = true;
    let of_point = |p: Vec4| places::polar(p, Some(here)).0;
    match rec.u8_at(0x42b) {
        1 => angle = places::battle_facing(rec),
        mode @ (2 | 9) => {
            if mode == 9 {
                round = std::f32::consts::PI;
            }
            let other = rec.u8_at(0x431);
            if other == 0xff {
                b.globals.move_ahead.set(4);
                if places::targets_apart(b, slot) {
                    let (p, _, _) = places::target_info(b, slot, 0xc);
                    angle = of_point(p);
                } else {
                    angle = places::battle_facing(rec);
                }
            } else if usize::from(other) != slot {
                angle = of_point(places::body_place(b, usize::from(other)));
            } else {
                angle = places::battle_facing(rec);
            }
        }
        3 => angle = of_point(places::battle_place(b, slot)),
        4 => angle = of_point(places::body_place(b, usize::from(rec.u8_at(0x416)))),
        mode @ (5 | 10) => {
            if mode == 10 {
                round = std::f32::consts::PI;
            }
            angle = of_point(places::body_place(b, usize::from(rec.u8_at(r::LAST_ATTACKER))));
        }
        8 => angle = of_point(point),
        0xc => angle = rec.f32_at(0x4f4),
        // 6: the called aeon's (DAT c9e8) battle facing.
        6 => angle = places::battle_facing(b.records.get(usize::from(b.globals.called_aeon))),
        // 7: toward where the acting record's (DAT c9e0) targets will be 4 frames on.
        7 => {
            b.globals.move_ahead.set(4);
            let actor = usize::from(b.globals.actor);
            pointed = places::targets_apart(b, actor);
            let (p, _, _) = places::target_info(b, actor, 0xc);
            angle = of_point(p);
        }
        // 0xb: toward the last attacker's place as it was when the turn began (+0x3e0, kept once: +0x42d).
        0xb => {
            if rec.u8_at(0x42d) == 0 {
                let p = places::chr_place(b, usize::from(rec.u8_at(r::LAST_ATTACKER)));
                let rec = b.records.get_mut(slot);
                rec.set_u8(0x42d, 1);
                for (k, v) in p.into_iter().enumerate() {
                    rec.set_f32(0x3e0 + k * 4, v);
                }
            }
            let rec = b.records.get(slot);
            angle = of_point([rec.f32_at(0x3e0), rec.f32_at(0x3e4), rec.f32_at(0x3e8), rec.f32_at(0x3ec)]);
        }
        // 0xd: away from its escaping place.
        0xd => {
            round = std::f32::consts::PI;
            angle = of_point(places::escape_place(b, slot));
        }
        0 => pointed = false,
        _ => pointed = false,
    }
    let rec = b.records.get(slot);
    let direct = rec.u8_at(0x42c) == 0;
    if !direct {
        angle = round_theta(rec, angle);
    }
    ((f64::from(round) + f64::from(angle)) as f32, pointed, direct)
}

/// MsGetChrRoundTheta: the angle nearest the facing (+0x490), the other way round when the turn kept (+0x494)
/// is over 2π/3 and the new one past −2π/3 (and the reverse).
pub(crate) fn round_theta(rec: &[u8], angle: f32) -> f32 {
    let from = rec.f32_at(0x490);
    let a = places::near(from, angle);
    let d = a - from;
    let kept = rec.f32_at(0x494);
    const THIRD: f32 = 2.094_395_2;
    if d < 0.0 {
        if THIRD < kept && d < -THIRD {
            return (f64::from(d) + f64::from(from) + 6.283_185_5) as f32;
        }
    } else if kept < -THIRD && THIRD < d {
        return ((f64::from(d) + f64::from(from)) - 6.283_185_5) as f32;
    }
    a
}

/// MsCameraMoveCalc in mode 2 for the facing turn: frame `at` of `total` from `from` towards `to` (nearest
/// `from` with `near`): `a` frames speeding up from rest, `b` cruising, `c` slowing (+0x42f, +0x430, +0x42f).
#[allow(clippy::too_many_arguments)]
fn turn_step(near: bool, to: f32, from: f32, a: i32, b: i32, c: i32, total: i32, at: i32) -> f32 {
    if total == 0 {
        return to;
    }
    let to = if near { places::near(from, to) } else { to };
    let start = 0.0f32;
    let k = ((a - c / 2) * c + (a / 2 + b) * a) as f32;
    let accel = if k == 0.0 {
        0.0
    } else {
        ((f64::from(to) - f64::from(from) - f64::from(total as f32) * f64::from(start)) / f64::from(k)) as f32
    };
    let gained = accel * a as f32;
    let top_way =
        (f64::from(from) + (f64::from(gained) * 0.5 + f64::from(start)) * f64::from(a as f32)) as f32;
    let top = start + gained;
    if at < a {
        let f = at as f32;
        return (f64::from(f) * (f64::from(accel) * f64::from(f) * 0.5 + f64::from(start)) + f64::from(from))
            as f32;
    }
    if b + a < at {
        if at < b + a + c {
            let f = ((at - b) - a) as f32;
            let part = (f64::from(f) * (f64::from(top) - f64::from(f) * f64::from(accel) * 0.5)) as f32;
            return (f64::from(part) + f64::from(b as f32) * f64::from(top) + f64::from(top_way)) as f32;
        }
        return to;
    }
    (f64::from((at - a) as f32) * f64::from(top) + f64::from(top_way)) as f32
}

/// MsMotionProcess: one frame of the record's move: a run (bit 7) turns its heading and pitch towards the point
/// (within their turns, gaining), speeds up to its top, steps, turns the facing, and when it overruns its frames
/// twice over becomes a timed move to the point; a timed move steps to its frame's place (7ab540) and ends at its
/// frames; a spline move (7) follows its spline, a straight one (0x10) steps by its vector; the vertical arc
/// (+0x419); then the facing turn (+0x42e).
/// The move's frame counted (+0x452); at its frames (+0x45a) the move ends (+0x415, +0x418).
fn count_frame(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    let frame = rec.u16_at(FRAME).wrapping_add(1);
    rec.set_u16(FRAME, frame);
    if rec.u16_at(FRAMES) <= frame {
        rec.set_u8(KIND, 0);
        rec.set_u8(0x418, 0);
    }
}

/// TkMtCalcSpline (88afd0)(points, count, t, position): a point (`position`) or the unit tangent (w 1) of the
/// quadratic spline through `count` points at `t` (clamped to 0..1): fewer than 2 give no point and the tangent
/// (1, 0, 0, 1); 2 the original's own blend ((1 − t)·p0 + t + p1) and the unit p1 − p0; more the segment
/// ⌊t·(count − 2)⌋ (88abd0). None: nothing written.
pub fn calc_spline(points: &[[f32; 4]], count: i32, t: f32, position: bool) -> Option<places::Vec4> {
    let d = f64::from;
    // (A NaN stays NaN, as the original's compares leave it.)
    let t = t.clamp(0.0, 1.0);
    let p = |k: usize| points.get(k).copied().unwrap_or([0.0; 4]);
    if (0..2).contains(&count) {
        return (!position).then_some([1.0, 0.0, 0.0, 1.0]);
    }
    if count == 2 {
        let (a, b) = (p(0), p(1));
        if position {
            if t == 0.0 || t == 1.0 {
                return None;
            }
            let r = (1.0 - d(t)) as f32;
            return Some([0, 1, 2, 3].map(|i| ((d(r) * d(a[i]) + d(t)) + d(b[i])) as f32));
        }
        let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2], 0.0];
        let mut n = unit(v);
        n[3] = 1.0;
        return Some(n);
    }
    let n = count - 2;
    let seg = (1.0 / d(n as f32)) as f32;
    let mut k = (d(t) / d(seg)).trunc() as i32;
    let mut u = ((d(t) - d(k as f32) * d(seg)) * d(n as f32)) as f32;
    while u < 0.0 {
        u += 1.0;
        k -= 1;
    }
    while 1.0 < u {
        u -= 1.0;
        k += 1;
    }
    if k < 0 {
        k = 0;
        u = 0.0;
    }
    if n <= k {
        k = count - 3;
        u = 1.0;
    }
    let k = k as usize;
    let (p0, p1, p2) = (p(k), p(k + 1), p(k + 2));
    let w = if position {
        let r = (1.0 - d(u)) as f32;
        [(d(r) * d(r) * 0.5) as f32, (d(u) * d(r) + 0.5) as f32, (d(u) * d(u) * 0.5) as f32]
    } else {
        [u - 1.0, (1.0 - d(u) * 2.0) as f32, u]
    };
    let mix = [0, 1, 2, 3].map(|i| {
        let acc = (d(p0[i]) * d(w[0])) as f32;
        let acc = (d(acc) + d(p1[i]) * d(w[1])) as f32;
        (d(acc) + d(p2[i]) * d(w[2])) as f32
    });
    if position {
        return Some(mix);
    }
    let mut n = unit(mix);
    n[3] = 1.0;
    Some(n)
}

/// `v`'s x, y, z over its length (w kept; all zero for a zero vector).
fn unit(v: places::Vec4) -> places::Vec4 {
    let d = f64::from;
    let sq = (d(v[0]) * d(v[0]) + d(v[1]) * d(v[1]) + d(v[2]) * d(v[2])) as f32;
    if sq == 0.0 {
        return [0.0, 0.0, 0.0, v[3]];
    }
    let k = (1.0 / d(sq).sqrt()) as f32;
    [v[0] * k, v[1] * k, v[2] * k, v[3]]
}

/// MsMotionProcess's spline move (kind 7): the frame counted; the ball's spline (spline 2) laid again each
/// frame (7b78c0); the body to the spline's point at frame / frames (TkMtCalcSpline) and, with a turn rate
/// (+0x46c), its facing (+0x490) turned that share toward the spline's heading (the short way, unless the
/// turn's side, +0x42a, says otherwise past a quarter turn).
fn spline_step(b: &mut Battle, slot: usize) {
    count_frame(b, slot);
    let spline = usize::from(b.records.get(slot).u16_at(0x454));
    if spline == 2 {
        super::script_calls::ball_spline(b, slot);
    }
    let Some(points) = b.globals.splines.get(spline).copied() else { return };
    let count = points[0][0].to_bits() as i32;
    let rec = b.records.get(slot);
    let t =
        (f64::from(i32::from(rec.u16_at(FRAME)) as f32) / f64::from(f32::from(rec.u16_at(FRAMES)))) as f32;
    let pts = &points[1..];
    if let Some(p) = calc_spline(pts, count, t, true) {
        places::set_body_place(b, slot, p);
    }
    let Some(tangent) = calc_spline(pts, count, t, false) else { return };
    let rec = b.records.get(slot);
    let rate = rec.f32_at(0x46c);
    if rate == 0.0 || places::length(tangent) == 0.0 {
        return;
    }
    let (heading, _, _) = places::polar(tangent, None);
    let facing = rec.f32_at(0x490);
    let h = super::natives::near_angle(facing, heading);
    let mut turn = h - facing;
    let side = rec.u8_at(0x42a) as i8;
    if (side < 0 && 1.570_796_4 < turn) || (side > 0 && turn < -1.570_796_4) {
        turn = -turn;
    }
    let f = turn * rate + facing;
    b.records.get_mut(slot).set_f32(0x490, f);
    places::set_facing(b, slot, f);
}

pub fn motion_process(b: &mut Battle, slot: usize) {
    if b.bodies.get(slot).is_none() {
        return;
    }
    let kind = b.records.get(slot).u8_at(KIND);
    let mut point = [0.0f32; 4];
    if kind & 0x7f != 0 {
        match kind & 0x7f {
            7 => spline_step(b, slot),
            0x10 => {
                // A straight step: the place plus the move's vector (heading +0x470, pitch +0x47c, length +0x460).
                let rec = b.records.get(slot);
                let step = places::from_polar(None, rec.f32_at(0x470), rec.f32_at(0x47c), rec.f32_at(0x460));
                let p = places::add(places::chr_place(b, slot), step);
                places::set_body_place(b, slot, p);
                count_frame(b, slot);
            }
            _ => {
                places::move_point_setup(b, slot, kind);
                let (p, short) = places::move_point(b, slot, kind);
                point = p;
                if kind & 0x80 == 0 {
                    let frame = b.records.get(slot).u16_at(FRAME).wrapping_add(1);
                    b.records.get_mut(slot).set_u16(FRAME, frame);
                    if let Some(p) = timed_place(b, slot, i32::from(frame), short, point) {
                        places::set_body_place(b, slot, p);
                    }
                    if b.records.get(slot).u16_at(FRAMES) <= frame {
                        log::trace!(
                            "battle: slot {slot:#x}'s timed move ends at {:?}",
                            places::body_place(b, slot)
                        );
                        let rec = b.records.get_mut(slot);
                        rec.set_u8(KIND, 0);
                        rec.set_u8(0x418, 0);
                    }
                } else {
                    run_step(b, slot, kind, point);
                }
                if b.records.get(slot).u8_at(0x419) != 0 {
                    // The vertical arc: from the start's height (+0x394) to the point's over the frames under the
                    // pull +0x4a8: v0 = ((point − start) − g·N²/2) / N, then y = F·v0 + start + F²·g/2.
                    let d = f64::from;
                    let rec = b.records.get(slot);
                    let n = f32::from(rec.u16_at(FRAMES));
                    let f = i32::from(rec.u16_at(FRAME)) as f32;
                    let (start_y, g) = (rec.f32_at(0x394), rec.f32_at(0x4a8));
                    let rise = (d(point[1] - start_y) - d(g) * d(n) * d(n) * 0.5) as f32;
                    let v0 = (d(rise) / d(n)) as f32;
                    let mut p = places::chr_place(b, slot);
                    p[1] = ((d(f) * d(v0) + d(start_y)) + d(f) * d(f) * d(g) * 0.5) as f32;
                    places::set_body_place(b, slot, p);
                }
            }
        }
    }
    let rec = b.records.get(slot);
    if rec.u8_at(0x42e) != 0 {
        let (frames, slow) = (i32::from(rec.u8_at(0x42f)), i32::from(rec.u8_at(0x430)));
        let left = i32::from(rec.u8_at(0x42e));
        let total = frames * 2 + slow;
        b.records.get_mut(slot).set_u8(0x42e, (left - 1) as u8);
        let (to, pointed, direct) = dir_target(b, slot, point);
        b.records.get_mut(slot).set_f32(0x4f4, to);
        if pointed {
            let from = b.records.get(slot).f32_at(0x490);
            let f = turn_step(direct, to, from, frames, slow, frames, total, total - left);
            log::trace!("battle: slot {slot:#x}'s turn frame: facing {f} (toward {to})");
            places::set_facing(b, slot, f);
        }
    }
}

/// The run's frame (MsMotionProcess with +0x415 bit 7).
fn run_step(b: &mut Battle, slot: usize, kind: u8, point: Vec4) {
    let here = places::body_place(b, slot);
    let (heading_to, pitch_to, _) = places::polar(point, Some(here));
    let rec = b.records.get_mut(slot);
    let speed = rec.f32_at(0x468) + rec.f32_at(0x460);
    rec.set_f32(0x460, speed);
    if rec.f32_at(0x464) < speed {
        let top = rec.f32_at(0x464);
        rec.set_f32(0x460, top);
    }
    let heading_turn = rec.f32_at(0x478) + rec.f32_at(0x474);
    rec.set_f32(0x474, heading_turn);
    let heading = rec.f32_at(0x470);
    let to = places::near(heading, heading_to);
    let mut d = to - heading;
    d = d.min(heading_turn).max(-heading_turn);
    let mut new = d + heading;
    rec.set_f32(0x470, new);
    let (frame, frames) = (rec.u16_at(FRAME), rec.u16_at(FRAMES));
    if frames < frame {
        let extra = ((f64::from(to - new) * f64::from((frame - frames) as i32 as f32))
            / f64::from((u32::from(frames) * 4 + 1) as f32)) as f32;
        new += extra;
        rec.set_f32(0x470, new);
    }
    if rec.u8_at(r::GRAVITY_MODE) == 0 {
        let gain = rec.f32_at(0x484) + rec.f32_at(0x480);
        rec.set_f32(0x480, gain);
        let pitch = rec.f32_at(0x47c);
        let to = places::near(pitch, pitch_to);
        let d = (to - pitch).min(gain).max(-gain);
        rec.set_f32(0x47c, d + pitch);
    }
    let rec = b.records.get(slot);
    let step = places::from_polar(None, rec.f32_at(0x470), rec.f32_at(0x47c), rec.f32_at(0x460));
    let mut p = places::add(here, step);
    let facing_turn = rec.f32_at(0x46c);
    if facing_turn != 0.0 {
        let facing = rec.f32_at(0x490);
        let to = places::near(facing, rec.f32_at(0x470));
        let d = (to - facing).min(facing_turn).max(-facing_turn);
        let f = d + facing;
        b.records.get_mut(slot).set_f32(0x490, f);
        places::set_facing(b, slot, f);
    }
    let rec = b.records.get_mut(slot);
    let frame = rec.u16_at(FRAME).wrapping_add(1);
    rec.set_u16(FRAME, frame);
    p[3] = 1.0;
    places::set_body_place(b, slot, p);
    let rec = b.records.get(slot);
    if u32::from(rec.u16_at(FRAMES)) * 2 < u32::from(frame) {
        let d = if rec.u8_at(r::GRAVITY_MODE) == 0 {
            places::distance(p, point)
        } else {
            places::ground_distance(p, point)
        };
        let n = (d as i32) | 1;
        turn(b, slot, 8, 0, 0, (n + (n >> 31 & 3)) >> 2, 1);
        let rec = b.records.get(slot);
        let (other, speed, short, extra, lower, rise) = (
            rec.u8_at(0x416),
            rec.f32_at(0x460),
            rec.f32_at(0x488),
            rec.f32_at(0x48c),
            rec.f32_at(0x498),
            rec.f32_at(0x4a8),
        );
        set_move(b, slot, kind & 0x7f, other, speed, n, 0, 0x20, short, extra, lower, rise);
    }
}

/// MsMoveChr: every record taking part (or a part) moves (MsMotionProcess), a carried one hung on its carrier's
/// option point +0x441 first (chr_attach); a head-target count (+0x439) running out turns the neck: none
/// targeted (+0x438) its look off, else toward the target's body (Ch_NeckSetTarget) unless the record's motion
/// is 0x20–0x24 or 0x48–0x4c (7ab700).
pub fn move_all(b: &mut Battle) {
    for slot in 0..r::FULL_SLOTS {
        let rec = b.records.get(slot);
        if rec.u8_at(r::IN_BATTLE) != 0 || rec.u8_at(r::IS_PART) != 0 {
            let carrier = rec.u8_at(0x43f);
            if b.bodies.get(slot).is_some() && carrier != 0xff {
                let key = u32::from(rec.u8_at(0x441));
                chr_attach(b, slot, usize::from(carrier), key);
            }
            motion_process(b, slot);
        }
        let rec = b.records.get_mut(slot);
        let neck = rec.u8_at(0x439);
        if neck != 0 {
            rec.set_u8(0x439, neck - 1);
            if neck == 1 {
                let target = rec.u8_at(0x438);
                let motion = rec.u8_at(r::MOTION_NUMBER);
                let free = !(0x20..=0x24).contains(&motion) && !(0x48..=0x4c).contains(&motion);
                if target == 0xff {
                    if let Some(body) = b.bodies.get_mut(slot) {
                        crate::chr::elements::look_start(&mut body.chr, false);
                    }
                } else if b.bodies.get(usize::from(target)).is_some()
                    && free
                    && let Some(body) = b.bodies.get_mut(slot)
                {
                    // 835050: neck mode 2 at the target's handle (slot + 1), the look on.
                    body.chr.set_u8(0x40d, 2);
                    body.chr.set_u32(0x4c0, u32::from(target) + 1);
                    crate::chr::elements::look_start(&mut body.chr, true);
                }
            }
        }
    }
}

/// chr_attach (832630)(chr, parent, key): the body hangs on its parent (+0x19c the parent's handle, slot + 1;
/// +0x1b8 the parent's +0x190) at the element of the parent's option point `key` (Ch_OptposGetElement: +0x1a0
/// the element, +0x1a4 the offset; element 0 and (0, 0, 0, 1) for none).
fn chr_attach(b: &mut Battle, slot: usize, parent: usize, key: u32) {
    let Some(p) = b.bodies.get(parent) else {
        if let Some(body) = b.bodies.get_mut(slot) {
            body.chr.set_u32(crate::chr::PARENT, 0);
            body.chr.set_u32(0x1b8, 0xffff_ffff);
        }
        return;
    };
    let v190 = p.chr.u32(0x190);
    let (elem, off) = p
        .data
        .optpos
        .as_ref()
        .and_then(|o| o.element(key))
        .map_or((0, [0.0, 0.0, 0.0, 1.0]), |(e, off, _)| (e, off));
    let Some(body) = b.bodies.get_mut(slot) else { return };
    let c = &mut body.chr;
    c.set_u32(crate::chr::PARENT, parent as u32 + 1);
    c.set_u32(0x1b8, v190);
    c.set_i32(0x1a0, elem);
    for (k, v) in off.into_iter().enumerate() {
        c.set_f32(0x1a4 + 4 * k as u32, v);
    }
}

/// MsCheckBtlPos: whether the record stands clear at its battle place: none acting (+0xdf0), not among the
/// command's targets (DAT c8d4), no battle event; no other body (+0x2d) nearer on the ground than their widths.
fn clear_at_place(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    if rec.u8_at(r::COMMAND_RUNNING) != 0 {
        return true;
    }
    if b.globals.effect_targets >> (slot & 0x1f) & 1 != 0
        || (b.globals.event_running != 0 && b.commands.cue.is_empty())
    {
        return true;
    }
    let own = places::width(b, slot);
    let place = places::battle_place(b, slot);
    for other in 0..0x1c {
        if other == slot || b.bodies.get(other).is_none() || b.records.get(other).u8_at(0x2d) == 0 {
            continue;
        }
        let w = places::width(b, other);
        let d = places::ground_distance(place, places::body_place(b, other));
        if d < w + own {
            return false;
        }
    }
    true
}

/// MsMotionPosCheck: whether the body is away from its battle place (by at least +0x4f0; on the ground in
/// gravity mode).
pub fn away_from_place(b: &Battle, slot: usize, mode: u8) -> bool {
    let here = places::body_place(b, slot);
    let place = places::battle_place(b, slot);
    let d = if mode == 0 { places::distance(here, place) } else { places::ground_distance(here, place) };
    d >= b.records.get(slot).f32_at(0x4f0)
}

/// 7aa100: +0x508 whether the record, if it can stand (MsCheckDeathMotion), is away from its battle place.
pub fn place_check(b: &mut Battle, slot: usize) {
    let away = can_stand(b, slot) && away_from_place(b, slot, b.records.get(slot).u8_at(r::GRAVITY_MODE));
    b.records.get_mut(slot).set_u8(0x508, u8::from(away));
}

/// MsMotionPosCheckAll: 7aa100 for every record.
pub fn place_checks(b: &mut Battle) {
    for slot in 0..r::FULL_SLOTS {
        place_check(b, slot);
    }
}

/// 7a9320: the frames the record's move has left: none without one; a run, the distance left (as an integer);
/// else its frames less its frame.
pub fn frames_left(b: &Battle, slot: usize) -> i32 {
    let rec = b.records.get(slot);
    let kind = rec.u8_at(KIND);
    if kind & 0x7f == 0 {
        return 0;
    }
    if kind & 0x7f != 7 && kind & 0x80 != 0 {
        let (point, _) = places::move_point(b, slot, kind);
        return places::distance(places::body_place(b, slot), point) as i32;
    }
    i32::from(rec.u16_at(FRAMES)) - i32::from(rec.u16_at(FRAME))
}

/// MsCheckDeathMotion: a record not carried, shown, not hiding and not in +0x426 can stand, unless fallen (or
/// gone without +0xdcb / +0x3f9) with no turn or command still queued.
fn can_stand(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    if rec.u8_at(0x43f) != 0xff {
        return false;
    }
    let gone = rec.u8_at(r::DEATH_STATE) == 2
        || rec.u8_at(r::FALLING) != 0
        || (rec.u8_at(r::ACTIVE) == 0 && rec.u8_at(0xdcb) == 0 && rec.u8_at(0x3f9) == 0);
    if gone {
        let queued = rec.u8_at(r::IN_CUE) != 0 || rec.u8_at(r::IN_COMMAND_CUE) != 0;
        if !queued {
            return false;
        }
        let pending = b.turns.input_cue.iter().any(|e| usize::from(e.slot) == slot)
            || b.commands.cue.iter().any(|c| usize::from(c[0]) == slot);
        if !pending {
            return false;
        }
    }
    rec.u8_at(r::DISPLAY_READY) != 0 && rec.u8_at(0x43e) == 0 && rec.u8_at(0x426) == 0
}

/// 7aa160, after the scripts each frame: every record's motion speed; a record with no motion script running
/// starts the one queued (+0x3f2), or, idle and not moving with +0x508 set and clear at its place, goes back to
/// motion 0 (bumping +0x427, the body collision every fourth time while +0x428 < 2); +0x428 counts idle frames
/// up to 2.
pub fn motion_upkeep(
    scripts: &mut super::scripts::BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
) {
    for slot in 0..r::FULL_SLOTS {
        if b.bodies.get(slot).is_some() {
            super::bodies::motion_speed(b, slot);
        }
        let rec = b.records.get(slot);
        let queued = rec.u8_at(0x3f2);
        if rec.u8_at(r::MOTION_RUNNING) != 0 {
            continue;
        }
        if queued != 0xff {
            b.records.get_mut(slot).set_u8(0x3f2, 0xff);
            super::bodies::request_motion(scripts, b, globals, slot as u8, i32::from(queued), false, 0, 1);
            continue;
        }
        if rec.u8_at(0x412) != 0 || rec.u8_at(KIND) != 0 {
            continue;
        }
        let idle = rec.u8_at(0x428);
        if rec.u8_at(0x508) == 0 {
            if idle < 2 {
                b.records.get_mut(slot).set_u8(0x428, idle + 1);
            }
        } else if clear_at_place(b, slot) {
            let rec = b.records.get_mut(slot);
            if idle < 2 {
                let n = rec.u8_at(0x427).wrapping_add(1);
                rec.set_u8(0x427, n);
                if n > 3 {
                    rec.set_u8(0x427, 0);
                    super::bodies::set_body_hit(b, slot, 2, 0);
                }
            } else {
                rec.set_u8(0x427, 0);
            }
            let rec = b.records.get_mut(slot);
            rec.set_u8(0x428, 0);
            super::bodies::request_motion(scripts, b, globals, slot as u8, 0, false, 0, 1);
        }
    }
}

/// A request made where the scripts are not at hand, kept in order: a motion (7ab360) or a battle event entry
/// (797bc0(0, slot, entry)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deferred {
    Motion(MotionRequest),
    Event {
        slot: u8,
        entry: usize,
    },
    /// 7a07b0: the record's motion entry.
    Entry {
        slot: u8,
        entry: usize,
    },
    /// MsAtelRequestMagicCamera(0, slot, 0, entry, 0xffff).
    MagicCamera {
        slot: u8,
        entry: u32,
    },
}

/// A motion request made where the scripts are not at hand (7ab360(slot, motion, wait, command wait, mode)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionRequest {
    pub slot: u8,
    pub motion: i32,
    pub wait: bool,
    pub command_wait: u8,
    pub mode: u8,
}

/// MsResetChrPos(slot): a body away from its battle place (MsMotionPosCheck in its gravity mode +0x34, with
/// +0x50d held at 1) goes to its option point 6 (796150), unless it is carried (+0x43f), held (+0x426) or has
/// +0x4ac bit 15. Whether it moved.
pub fn reset_chr_place(b: &mut Battle, slot: usize) -> bool {
    if slot >= r::FULL_SLOTS || b.bodies.get(slot).is_none() {
        return false;
    }
    let rec = b.records.get(slot);
    if rec.u8_at(0x43f) != 0xff || rec.u8_at(0x426) != 0 || rec.u32_at(0x4ac) & 0x8000 != 0 {
        return false;
    }
    let kept = rec.u8_at(0x50d);
    let mode = rec.u8_at(r::GRAVITY_MODE);
    b.records.get_mut(slot).set_u8(0x50d, 1);
    let away = away_from_place(b, slot, mode);
    b.records.get_mut(slot).set_u8(0x50d, kept);
    if !away {
        return false;
    }
    let p = places::option_point(b, slot, 6);
    places::set_body_place(b, slot, p);
    true
}

/// 78ca20(slot, kind, mode): the damage motion of the record `slot` stands for (+0x422): its effect hold and
/// head target let go (MsEffectResetMotionDisable, 7b1f10), +0x50e from +0x50f, +0x44e 0; none while it falls
/// (+0x436). A record falling (+0xdce) goes back to its place (+0x41a set, +0x41c cleared, MsResetChrPos) and
/// plays 0x38 (its last attacker itself first asks slot 0x1d's 0 when it is slot 5); else by `kind`: 1 0xc (none
/// with +0x4ac bit 14; +0x433, +0xdef its last attacker, MsDamageSetMotion: +0x425 and its place at +0x3c0), 2 / 7
/// 0x10 (no place reset with +0x43e), 3 0xe, 4 0xf, 5 / 8 9, 6 0x30, 0xb 0 not waited for (others too while
/// +0x41a), 0xc 0x1b (no place reset), 0xd / 0xe 9 and 0xf / 0x10 0x30 with +0x44e 1 / −1; 9 and 0x30 are 0x43
/// with +0x6da. The motion is asked for after MsResetChrPos; +0x41a is cleared. Returns the requests in order.
pub fn damage_motion(b: &mut Battle, slot: usize, kind: i32, mode: u8) -> Vec<MotionRequest> {
    let mut out = Vec::new();
    if slot >= r::FULL_SLOTS {
        return out;
    }
    let c = b.records.get(slot).u8_at(0x422) as i8;
    let Some(s) = usize::try_from(c).ok().filter(|&s| s < r::FULL_SLOTS) else {
        log::error!(
            "battle: 78ca20 for slot {slot:#x} stands for record {c}: the original reads past the records"
        );
        return out;
    };
    super::effects::reset_motion_disable(b.records.get_mut(s));
    super::effects::head_target_reset(b, s);
    let rec = b.records.get_mut(s);
    let v = rec.u8_at(0x50f);
    rec.set_u8(0x50e, v);
    rec.set_u8(0x50f, 0);
    rec.set_u8(0x44e, 0);
    if rec.u8_at(0x436) != 0 {
        return out;
    }
    let request = |slot: usize, motion: i32, wait: bool| MotionRequest {
        slot: slot as u8,
        motion,
        wait,
        command_wait: 0,
        mode,
    };
    if rec.u8_at(r::FALLING) != 0 {
        rec.set_u8(0x41a, 1);
        rec.set_u8(0x41c, 0);
        reset_chr_place(b, s);
        if b.records.get(s).u8_at(r::LAST_ATTACKER) as i8 as i32 == i32::from(c) {
            if s == 5 {
                out.push(request(0x1d, 0, true));
            }
            super::natives::gap_once(
                b,
                "the weapon models (793330: a weapon shown or hidden) are not ported",
            );
        }
        out.push(request(s, 0x38, true));
        b.records.get_mut(s).set_u8(0x508, 0);
        return out;
    }
    let mut wait = true;
    let mut reset = true;
    let rec = b.records.get_mut(s);
    let mark = |rec: &mut [u8], v: Option<u8>| {
        rec.set_u8(0x433, 1);
        if let Some(v) = v {
            rec.set_u8(0x44e, v);
        }
    };
    let mut motion = match kind {
        1 => {
            if rec.u32_at(0x4ac) & 0x4000 == 0 {
                mark(rec, None);
                let v = rec.u8_at(r::LAST_ATTACKER);
                rec.set_u8(0xdef, v);
                // MsDamageSetMotion.
                rec.set_u8(0x425, 1);
                let p = places::chr_place(b, s);
                let rec = b.records.get_mut(s);
                for (k, v) in p.into_iter().enumerate() {
                    rec.set_f32(0x3c0 + 4 * k, v);
                }
                0xc
            } else {
                -1
            }
        }
        2 | 7 => {
            reset = rec.u8_at(0x43e) == 0;
            mark(rec, None);
            0x10
        }
        3 => {
            mark(rec, None);
            0xe
        }
        4 => {
            mark(rec, None);
            0xf
        }
        5 | 8 => {
            mark(rec, None);
            9
        }
        6 => {
            mark(rec, None);
            0x30
        }
        0xc => {
            reset = false;
            mark(rec, None);
            0x1b
        }
        0xd => {
            mark(rec, Some(1));
            9
        }
        0xe => {
            mark(rec, Some(0xff));
            9
        }
        0xf => {
            mark(rec, Some(1));
            0x30
        }
        0x10 => {
            mark(rec, Some(0xff));
            0x30
        }
        k if k == 0xb || rec.u8_at(0x41a) != 0 => {
            wait = false;
            0
        }
        _ => -1,
    };
    if b.records.get(s).u8_at(0x6da) != 0 && (motion == 9 || motion == 0x30) {
        motion = 0x43;
    }
    if motion >= 0 {
        if reset {
            reset_chr_place(b, s);
        }
        out.push(request(s, motion, wait));
    }
    b.records.get_mut(s).set_u8(0x41a, 0);
    out
}

/// The damage motions' requests waiting (78ca20 from the hits), asked for now.
pub fn run_motion_requests(
    scripts: &mut super::scripts::BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
) {
    if b.globals.tidus_learn_pending {
        b.globals.tidus_learn_pending = false;
        super::overdrive::tidus_learn(b, &mut globals[0], 0);
    }
    while !b.motion_requests.is_empty() {
        for d in std::mem::take(&mut b.motion_requests) {
            match d {
                Deferred::Motion(q) => {
                    super::bodies::request_motion(
                        scripts,
                        b,
                        globals,
                        q.slot,
                        q.motion,
                        q.wait,
                        q.command_wait,
                        q.mode,
                    );
                }
                Deferred::Event { slot, entry } => {
                    if super::scripts::request(scripts, b, 0, Some(usize::from(slot)), entry).is_none() {
                        log::trace!("battle: no script has event {entry:#x} for slot {slot:#x}");
                    }
                }
                Deferred::Entry { slot, entry } => {
                    super::effects::motion_entry(scripts, b, globals, slot, entry)
                }
                Deferred::MagicCamera { slot, entry } => {
                    super::camera::request_magic_camera(scripts, b, globals, 0, slot, 0, entry, 0xffff);
                }
            }
        }
    }
}

/// 78ca20 from the hits and the turn's statuses: its requests wait for the frame's next turn of the machine.
pub fn queue_damage_motion(b: &mut Battle, slot: usize, kind: i32, mode: u8) {
    let q = damage_motion(b, slot, kind, mode);
    b.motion_requests.extend(q.into_iter().map(Deferred::Motion));
}

/// MsCheckSetMotion(record, kind): whether a damage motion may start: none away from its place (+0x508) or with
/// +0x608; kind 1 while no motion waits (+0x432) or its motion (+0x3f0) is 0x28 / 0x29, kind 2 only with neither,
/// others while none waits.
pub fn check_set_motion(rec: &[u8], kind: i32) -> bool {
    if rec.u8_at(0x508) != 0 || rec.u8_at(0x608) != 0 {
        return false;
    }
    let waits = rec.u8_at(0x432) != 0;
    let own = matches!(rec.u8_at(0x3f0), 0x28 | 0x29);
    match kind {
        1 => !waits || own,
        2 => !waits && !own,
        _ => !waits,
    }
}

/// MsSetDamageMotion(slot, target, kind): each other slot `target` names (btl_select_chrs) that has not fallen
/// plays damage motion `kind` (78ca20 mode 1) for each of its hit buffers holding `slot`'s current command.
pub fn set_damage_motion(b: &mut Battle, slot: usize, target: i32, kind: i32) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    let index = super::commands::chr_command(b, slot as u8)[2];
    let m = super::natives::select(b, slot as u8, target, true, true);
    for t in (0..r::FULL_SLOTS).filter(|&t| m >> t & 1 != 0 && t != slot) {
        if b.records.get(t).u8_at(r::DEATH_STATE) != 0 {
            continue;
        }
        for k in 0..2 {
            let at = super::hits::BUFFERS + 2 + k * super::hits::BUFFER_SIZE;
            let rec = b.records.get(t);
            if usize::from(rec.u8_at(at)) == slot && rec.u8_at(at + 1) == index {
                queue_damage_motion(b, t, kind, 1);
            }
        }
    }
}
