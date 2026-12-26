//! How FFX-2's bodies turn, stand and look, where the character engine differs from FFX's: a standing body steps round
//! to its heading with a motion of its own (6e4550), and its neck (6e2dd0) follows what it looks at more slowly, up and
//! down as well, and slower still while it goes over to something new.

use crate::chr::elements::{self as el, NeckInput};
use crate::chr::{AUTO_FACE, BODY_PI, Chr, FACING, FLAGS, HEADING, RUN_AT, SPEED, wrap};

/// The option point others look at (and the neck looks from): the head.
pub const HEAD_POINT: usize = 9;

/// The keys, in a model's list of motions on the ground, of turning far about and of turning aside; each has one for the
/// other way right after it.
const TURN_ABOUT: usize = 3;
const TURN_ASIDE: usize = 7;

/// The most a body turns a frame: running, walking, and standing without a turning motion (the controlled one always
/// does): 30, 15 and 6 degrees.
const RUNNING: f32 = f32::from_bits(0x3f06_0a90);
const WALKING: f32 = f32::from_bits(0x3e86_0a90);
const STANDING: f32 = f32::from_bits(0x3dd6_774d);

/// The flag of the body the player controls.
const CONTROLLED: u32 = 0x200;

/// The neck's places in the record, FFX's: on, its mode, the mode before, the weight's aim, the weight, its yaw in
/// degrees, what the way is divided by a step, the limits, the matrix at rest and the matrix, how fresh the look at
/// something new is, the target and the side the last limit was on.
const LOOKS: u32 = 0x40c;
const LOOK_MODE: u32 = 0x40d;
const LOOK_MODE_BEFORE: u32 = 0x40e;
const AIM: u32 = 0x414;
const WEIGHT: u32 = 0x418;
const YAW: u32 = 0x41c;
const EASE: u32 = 0x420;
const LIMIT_NEAR: u32 = 0x424;
const LIMIT_FAR: u32 = 0x428;
const AT_REST: u32 = 0x42c;
const TURNED: u32 = 0x46c;
const NEW_LOOK: u32 = 0x4bc;
const TARGET: u32 = 0x4c0;
const LIMIT_SIDE: u32 = 0x4d0;

/// The turning motion a standing body is in.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Turning {
    #[default]
    None,
    Aside,
    About,
}

/// What FFX-2's record of a body has beyond FFX's.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Body {
    /// How far the body turns a frame while it stands.
    turn_rate: f32,
    turning: Turning,
    /// It has turned far about: what is left of the way keeps that motion.
    went_about: bool,
    /// The neck's pitch.
    pitch: f32,
    /// The first word of what the neck looked at when it was last set.
    looked_at: u32,
}

/// What a body looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// The camera.
    Camera,
    /// Another body, by the record's numbering (0 none).
    Body(u32),
    Point([f32; 4]),
    /// A yaw and a pitch.
    Angles(f32, f32),
}

fn d(x: f32) -> f64 {
    f64::from(x)
}

fn degrees(a: f32) -> f32 {
    (d(a) * 180.0 / d(BODY_PI)) as f32
}

/// The body takes its worker's facing, unless it faces that way already (half a turn is two angles: it keeps its own).
pub fn take_facing(ch: &mut Chr, facing: f32) {
    if wrap(ch.f32(FACING)) != facing {
        ch.set_facing(facing);
    }
}

/// The turn a body makes by itself towards its heading.
pub fn turn_to_heading(ch: &mut Chr) {
    let (flags, speed) = (ch.u32(FLAGS), ch.f32(SPEED));
    if flags & 1 << AUTO_FACE == 0 {
        return;
    }
    let most = if ch.f32(RUN_AT) < speed {
        RUNNING
    } else if speed != 0.0 {
        WALKING
    } else if flags & CONTROLLED != 0 {
        STANDING
    } else {
        ch.second().turn_rate
    };
    let facing = crate::chr::toward(wrap(ch.f32(FACING)), wrap(ch.f32(HEADING)), most);
    ch.set_f32(FACING, facing);
}

/// The motion a body standing still turns with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurningMotion {
    /// Its key in the model's list of motions on the ground.
    pub key: usize,
    /// The body faces nearly the other way: this motion and the next blend over two frames.
    pub far_about: bool,
}

/// The motion a body standing still turns with; none once it faces its heading to within 20 degrees.
pub fn turning_motion(ch: &mut Chr) -> Option<TurningMotion> {
    let (facing, heading) = (ch.f32(FACING), ch.f32(HEADING));
    let other_way = usize::from(wrap((d(facing) - d(heading)) as f32) < 0.0);
    let mut angle = (d(degrees(facing)) - d(degrees(heading))).abs() as f32;
    if 180.0 < angle {
        angle = (360.0 - d(angle)) as f32;
    }
    if angle < 0.0 {
        angle = -angle;
    }
    let own = ch.second_mut();
    // A motion that begins sets the rate: the whole way in 30 frames, or in 15.
    let mut begin = |turning: Turning, frames: f64| {
        if own.turning != turning {
            own.turn_rate = wrap((d(angle) / frames * d(BODY_PI) / 180.0) as f32);
            own.turning = turning;
        }
    };
    if 170.0 < angle {
        begin(Turning::About, 30.0);
        own.went_about = true;
        Some(TurningMotion { key: TURN_ABOUT + other_way, far_about: true })
    } else if 20.0 < angle {
        let key = if own.went_about {
            TURN_ABOUT
        } else {
            begin(Turning::Aside, 15.0);
            TURN_ASIDE
        };
        Some(TurningMotion { key: key + other_way, far_about: false })
    } else {
        *own = Body { turn_rate: STANDING, turning: Turning::None, went_about: false, ..*own };
        None
    }
}

/// The body looks at something from now on; something new it goes over to slowly.
pub fn look_at(ch: &mut Chr, look: Look) {
    match look {
        Look::Camera => ch.set_u8(LOOK_MODE, 1),
        Look::Body(body) => {
            ch.set_u8(LOOK_MODE, 2);
            ch.set_u32(TARGET, body);
        }
        Look::Point(p) => {
            ch.set_u8(LOOK_MODE, 3);
            for (k, v) in p.into_iter().enumerate() {
                ch.set_f32(TARGET + 4 * k as u32, v);
            }
        }
        Look::Angles(yaw, pitch) => {
            ch.set_u8(LOOK_MODE, 4);
            ch.set_f32(TARGET, yaw);
            ch.set_f32(TARGET + 4, pitch);
        }
    }
    let (target, mode) = (ch.u32(TARGET), ch.u8(LOOK_MODE));
    if (ch.second().looked_at != target || ch.u8(LOOK_MODE_BEFORE) != mode) && ch.f32(AIM) == 1.0 {
        ch.set_f32(NEW_LOOK, 1.0);
    }
    ch.second_mut().looked_at = target;
    ch.set_u8(LOOK_MODE_BEFORE, mode);
    looks(ch, true);
}

/// Whether the body was ever given something to look at (without it the original takes what its stack holds).
pub fn looks_at_something(ch: &Chr) -> bool {
    ch.u8(LOOK_MODE) != 0
}

/// The look on or off (off, the head goes back to its motion).
pub fn looks(ch: &mut Chr, on: bool) {
    ch.set_u8(LOOKS, u8::from(on));
    ch.set_f32(AIM, if on { 1.0 } else { 0.0 });
}

/// A new body's neck: FFX's, but its yaw starts at the number of a right angle's radians.
pub fn neck_init(ch: &mut Chr) {
    ch.set_f32(YAW, wrap(f32::from_bits(0x3fc9_0fd8)));
}

/// The neck's step: the matrix its element takes and how much of it (none: the motion's own).
pub fn neck(ch: &mut Chr, inp: &NeckInput) -> Option<(el::Mat, f32)> {
    let settle = |ch: &mut Chr, at: u32, v: f32| {
        ch.set_f32(at, if 0.99 < d(v) { 1.0 } else { v });
        if d(ch.f32(at)) <= 0.01 {
            ch.set_f32(at, 0.0);
        }
    };
    let ease = d(ch.f32(EASE));
    let fresh = ch.f32(NEW_LOOK);
    settle(ch, NEW_LOOK, (d(fresh) - d(fresh) / ease) as f32);
    let weight = ch.f32(WEIGHT);
    settle(ch, WEIGHT, ((d(ch.f32(AIM)) - d(weight)) / ease + d(weight)) as f32);
    if ch.f32(WEIGHT) == 0.0 {
        return None;
    }
    let facing = ch.f32(FACING);
    let right_angle = wrap(f32::from_bits(0x3fc9_0fd8));
    let atan2 = |y: f32, x: f32| d(y).atan2(d(x)) as f32;
    // How far the shoulders are turned from the body's facing: the limits turn with them.
    let shoulders = match (inp.turn_point_a, inp.turn_point_b) {
        (Some(a), Some(b)) => {
            let (dx, dz) = ((d(a[0]) - d(b[0])) as f32, (d(a[2]) - d(b[2])) as f32);
            degrees(wrap((d(atan2(dz, dx)) + d(right_angle) - d(facing)) as f32))
        }
        _ => 0.0,
    };
    let by_angles = ch.u8(LOOK_MODE) == 4;
    let (yaw, pitch) = if by_angles {
        ((d(ch.f32(TARGET)) + d(right_angle)) as f32, ch.f32(TARGET + 4))
    } else {
        let (from, to) = (inp.head_point, inp.target?);
        let way = el::normalize([
            (d(from[0]) - d(to[0])) as f32,
            (d(from[1]) - d(to[1])) as f32,
            (d(from[2]) - d(to[2])) as f32,
            from[3],
        ]);
        let flat = (d(way[0]) * d(way[0]) + d(way[2]) * d(way[2])).sqrt() as f32;
        ((d(atan2(way[2], way[0])) - d(right_angle) - d(facing)) as f32, atan2(way[1], flat))
    };
    let mut yaw = degrees(wrap(yaw));
    let side = if ch.u32(LIMIT_SIDE) == 0 { 15.0 } else { -15.0 };
    let behind = side - 90.0 + d(shoulders);
    let (near, far) = (d(ch.f32(LIMIT_NEAR)) + d(shoulders), d(ch.f32(LIMIT_FAR)) + d(shoulders));
    if behind < d(yaw) && d(yaw) < near {
        ch.set_u32(LIMIT_SIDE, 1);
        yaw = near as f32;
    } else if d(yaw) <= behind || far < d(yaw) {
        ch.set_u32(LIMIT_SIDE, 0);
        yaw = far as f32;
    }
    if yaw < -90.0 {
        yaw = (d(yaw) + 360.0) as f32;
    }
    // Going over to something new, the way is divided as the look's weight is; else a half (a sixth, when it is far).
    let fresh = ch.f32(NEW_LOOK) != 0.0;
    let left = d(yaw) - d(ch.f32(YAW));
    let step = if fresh {
        left / ease
    } else if left.abs() <= 90.0 {
        left * 0.5
    } else {
        left / 6.0
    };
    ch.set_f32(YAW, (step + d(ch.f32(YAW))) as f32);
    let was = ch.second().pitch;
    let step = (d(pitch) - d(was)) / if fresh { ease } else { 6.0 };
    let pitch = (step + d(was)) as f32;
    ch.second_mut().pitch = pitch;
    let yaw = wrap((d(ch.f32(YAW)) * d(BODY_PI) / 180.0) as f32);
    let turned = if inp.side == 2 {
        let m = el::rot_z(&el::IDENTITY, wrap(pitch));
        el::rot_x(&m, wrap((d(yaw) - d(right_angle)) as f32))
    } else {
        let sign = if inp.side == 1 { -1.0 } else { 1.0 };
        let (x, y, z) = (d(yaw).sin() as f32, d(pitch).sin() as f32, d(yaw).cos() as f32);
        el::look_matrix([x, y * sign, z * sign])
    };
    let m = el::mul(&el::mat_at(ch, AT_REST), &turned);
    el::set_mat(ch, TURNED, &m);
    Some((m, ch.f32(WEIGHT)))
}

#[cfg(test)]
mod tests {
    //! The numbers are the original's own, its code run offline (re/tools/emu/x2_bodies_check.py).
    use super::*;
    use crate::chr::Block;

    fn body(facing: f32) -> Chr {
        let mut ch = Chr::allocate(1, Block::default());
        ch.make_second();
        ch.set_f32(FACING, facing);
        ch
    }

    #[test]
    fn a_standing_body_steps_round_to_its_heading() {
        let turn = |from: f32, to: f32, steps: usize| {
            let mut ch = body(from);
            ch.set_f32(HEADING, to);
            let step = |_| {
                turn_to_heading(&mut ch);
                (ch.f32(FACING), turning_motion(&mut ch))
            };
            (0..steps).map(step).collect::<Vec<_>>()
        };
        let aside = turn(0.5, 2.0, 18);
        let motion = |key, far_about| Some(TurningMotion { key, far_about });
        for (k, facing, takes) in [(0, 0.5, motion(8, false)), (3, 0.8, motion(8, false)), (15, 2.0, None)] {
            assert!((aside[k].0 - facing).abs() < 1e-5 && aside[k].1 == takes, "{k}: {:?}", aside[k]);
        }
        let about = turn(0.0, 3.1, 36);
        for (k, facing, takes) in
            [(0, 0.0, motion(4, true)), (5, 0.516_667, motion(4, false)), (30, 3.1, None)]
        {
            assert!((about[k].0 - facing).abs() < 1e-5 && about[k].1 == takes, "{k}: {:?}", about[k]);
        }
    }

    #[test]
    fn the_head_goes_over_to_what_the_body_looks_at() {
        let mut ch = body(0.4);
        el::set_mat(&mut ch, AT_REST, &el::IDENTITY);
        ch.set_f32(LIMIT_NEAR, 20.0);
        ch.set_f32(LIMIT_FAR, 160.0);
        neck_init(&mut ch);
        let inp = NeckInput {
            turn_point_a: None,
            turn_point_b: None,
            head_point: [0.0, -12.0, 0.0, 1.0],
            target: Some([30.0, -9.0, -20.0, 1.0]),
            side: 0,
        };
        look_at(&mut ch, Look::Body(2));
        let mut steps = |n: usize| (0..n).filter_map(|_| neck(&mut ch, &inp)).last().expect("it looks");
        let near = |(m, weight): (el::Mat, f32), of: f32, row: [f32; 3]| {
            assert!((weight - of).abs() < 1e-5, "{weight}");
            assert!((0..3).all(|k| (m[k] - row[k]).abs() < 1e-5), "{m:?}");
        };
        near(steps(1), 0.166_667, [0.300_364, -0.013_834, 0.953_724]);
        near(steps(19), 0.973_916, [0.548_572, -0.080_498, 0.832_219]);
        looks(&mut ch, false);
        for _ in 0..30 {
            neck(&mut ch, &inp);
        }
        assert_eq!(neck(&mut ch, &inp), None, "the head is its motion's again");
    }
}
