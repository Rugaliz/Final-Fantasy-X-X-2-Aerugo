//! EgoCam, the toolkit's camera of its own: where it looks and from where, each eased or carried by a node, a turn about its own
//! axes that dies away, the picture's shift and the lens.
//!
//! (The addresses are 0070's.)

use super::ego::{Ctx, node, sub4, turn};
use super::ego_files::FRAME_TIME;

/// What it looks at and from where, each with where it goes; how much of the way is left each frame; the lens' distance.
pub const FOCUS: u32 = 0x1c;
pub const FOCUS_TO: u32 = 0x2c;
pub const EYE: u32 = 0x3c;
pub const EYE_TO: u32 = 0x4c;
pub const FOCUS_EASE: u32 = 0x5c;
pub const EYE_EASE: u32 = 0x60;
pub const DISTANCE: u32 = 0x64;
const SHOWN: u32 = 0x68;
/// Its turn about each axis: how much is left (of one), how that goes, the whole turns (three shorts); the roll and what it is added
/// to.
pub const LEFT: u32 = 0x6c;
pub const ROLL: u32 = 0x78;
const LEFT_EASE: u32 = 0x7c;
pub const ROLL_FROM: u32 = 0x88;
pub const TURNS: u32 = 0x8c;
/// 0: the distance goes too.
pub const DISTANCE_MODE: u32 = 0x98;
/// From the eye to the focus as the turn began.
const WAY: u32 = 0x9c;
/// The picture's shift, where it goes, the way, how much of it is left and how that goes; the same of the distance.
pub const SHIFT: u32 = 0xac;
pub const SHIFT_TO: u32 = 0xbc;
pub const DISTANCE_TO: u32 = 0xc8;
const SHIFT_WAY: u32 = 0xcc;
pub const DISTANCE_WAY: u32 = 0xd8;
const SHIFT_LEFT: u32 = 0xdc;
pub const DISTANCE_LEFT: u32 = 0xe8;
const SHIFT_EASE: u32 = 0xec;
pub const DISTANCE_EASE: u32 = 0xf8;
/// The focus' glide: where to, the way, the time left and all of it.
const GLIDE_TO: u32 = 0xfc;
const GLIDE_WAY: u32 = 0x10c;
const GLIDE_LEFT: u32 = 0x11c;
const GLIDE_TIME: u32 = 0x120;
/// The nodes the focus and the eye follow (none: 0).
pub const FOCUS_NODE: u32 = 0x124;
pub const EYE_NODE: u32 = 0x128;
/// Bit 0 and 3: the eye turns about the focus.
pub const FLAGS: u32 = 0x12c;
const HANDLE: u32 = 0x130;
const TURN_MODE: u32 = 0x134;
/// 0 eased (the focus: 1 its glide).
pub const EYE_MODE: u32 = 0x135;
pub const FOCUS_MODE: u32 = 0x136;
const SHIFT_MODE: u32 = 0x137;

/// Its construction (10003ed0): the battle's own effect camera, still, `distance` its lens; the battle's special camera waits.
pub fn init(c: &mut Ctx, n: u32, parent: u32, distance: f32) {
    begins(c, n, parent, distance, true);
}

/// The same with the special camera as it is (100036d0 in 0577).
pub fn init_beside(c: &mut Ctx, n: u32, parent: u32, distance: f32) {
    begins(c, n, parent, distance, false);
}

fn begins(c: &mut Ctx, n: u32, parent: u32, distance: f32, alone: bool) {
    c.node_init(n, super::ego::Class::Cam, parent);
    for at in (FOCUS..SHOWN + 4)
        .step_by(4)
        .chain((SHIFT..DISTANCE_TO + 4).step_by(4))
        .chain((SHIFT_LEFT..DISTANCE_LEFT + 4).step_by(4))
        .chain([ROLL, ROLL_FROM, FOCUS_NODE, EYE_NODE, FLAGS])
    {
        c.set_u32(n + at, 0);
    }
    c.set_u16(n + DISTANCE_MODE, 0);
    c.set_u8(n + SHIFT_MODE, 0);
    let mut shown = 0.0;
    let handle = c.h.api.as_deref_mut().map_or(0, |api| {
        let handle = api.camera_get(1, 0, 7);
        shown = api.camera_distance();
        if alone {
            api.special_camera_pause(1);
        }
        api.camera_move_stop(handle, 0);
        api.camera_move_stop(handle, 1);
        handle
    });
    c.set_u32(n + HANDLE, handle);
    c.set_f32(n + SHOWN, shown);
    c.set_f32(n + DISTANCE, distance);
    c.set_f32(n + DISTANCE_TO, distance);
}

/// The focus there at once, and to stay.
pub fn looks_at(c: &mut Ctx, n: u32, at: [f32; 4]) {
    c.set_vec(n + FOCUS, at);
    c.set_vec(n + FOCUS_TO, at);
}

/// The focus glides there in `time` seconds.
pub fn focus_glides(c: &mut Ctx, n: u32, to: [f32; 4], time: f32) {
    c.set_u8(n + FOCUS_MODE, 1);
    c.set_f32(n + GLIDE_LEFT, time);
    c.set_f32(n + GLIDE_TIME, time);
    c.set_vec(n + GLIDE_TO, to);
    let way = sub4(to, c.vec(n + FOCUS));
    c.set_vec(n + GLIDE_WAY, way);
}

/// The eye goes there, `ease` of the way left each frame.
pub fn eye_goes(c: &mut Ctx, n: u32, to: [f32; 4], ease: f32) {
    c.set_vec(n + EYE_TO, to);
    c.set_u8(n + EYE_MODE, 0);
    c.set_f32(n + EYE_EASE, ease);
}

/// 10003bc0: a turn by `turns`, dying away by the share `ease` each frame, or (`by_steps`) by that much of one.
pub fn turns(c: &mut Ctx, n: u32, turns: [i32; 3], ease: [f32; 3], by_steps: bool) {
    let roll = c.u32(n + ROLL);
    c.set_u32(n + ROLL_FROM, roll);
    for (k, (t, e)) in turns.into_iter().zip(ease).enumerate() {
        let k = k as u32;
        let sign = if t < 0 { -1.0 } else { 1.0 };
        let whole = t as i16;
        c.set_u16(n + TURNS + 2 * k, (if t < 0 { whole.wrapping_neg() } else { whole }) as u16);
        c.set_f32(n + LEFT + 4 * k, sign);
        c.set_f32(n + LEFT_EASE + 4 * k, if by_steps { e * sign } else { e });
    }
    let flags = c.u32(n + FLAGS) | 9;
    c.set_u32(n + FLAGS, flags);
    c.set_u8(n + TURN_MODE, u8::from(by_steps));
    let way = sub4(c.vec(n + FOCUS), c.vec(n + EYE));
    for (k, v) in way.into_iter().take(3).enumerate() {
        c.set_f32(n + WAY + 4 * k as u32, v);
    }
}

/// 10003e00: the picture's shift goes to `to`, `ease` of the way left each frame.
pub fn shifts(c: &mut Ctx, n: u32, to: [f32; 2], ease: [f32; 2]) {
    for k in 0..2 {
        let at = 4 * k as u32;
        c.set_f32(n + SHIFT_LEFT + at, 1.0);
        c.set_f32(n + SHIFT_EASE + at, ease[k]);
        c.set_f32(n + SHIFT_TO + at, to[k]);
        let way = c.f32(n + SHIFT + at) - to[k];
        c.set_f32(n + SHIFT_WAY + at, way);
    }
    c.set_u8(n + SHIFT_MODE, 0);
}

/// The picture's shift, at once.
pub fn shift_is(c: &mut Ctx, n: u32, to: [f32; 3]) {
    for (k, v) in to.into_iter().enumerate() {
        c.set_f32(n + SHIFT_TO + 4 * k as u32, v);
        c.set_f32(n + SHIFT + 4 * k as u32, v);
    }
}

/// The lens' distance goes to `to`, `ease` of the way left each frame.
pub fn distance_goes(c: &mut Ctx, n: u32, to: f32, ease: f32) {
    let way = c.f32(n + DISTANCE) - to;
    c.set_f32(n + DISTANCE_WAY, way);
    c.set_f32(n + DISTANCE_LEFT, 1.0);
    c.set_f32(n + DISTANCE_EASE, ease);
    c.set_f32(n + DISTANCE_TO, to);
    c.set_u16(n + DISTANCE_MODE, 0);
}

/// Three floats of the way from `to` to `now`, `left` of it left.
fn eased(c: &mut Ctx, now: u32, to: u32, left: f32) {
    for k in (0..12).step_by(4) {
        let (v, to) = (c.f32(now + k), c.f32(to + k));
        c.set_f32(now + k, (v - to) * left + to);
    }
    let w = c.u32(to + 0xc);
    c.set_u32(now + 0xc, w);
}

/// Its run (100040e0), its children run.
pub fn run(c: &mut Ctx, n: u32, frame: u8) {
    for (at, to) in [(FOCUS_NODE, FOCUS_TO), (EYE_NODE, EYE_TO)] {
        let from = c.u32(n + at);
        if from != 0 {
            c.run_node(from, frame);
            let v = c.vec(from + node::VALUE);
            c.set_vec(n + to, v);
        }
    }
    match c.u8(n + FOCUS_MODE) {
        0 => {
            let left = c.f32(n + FOCUS_EASE);
            eased(c, n + FOCUS, n + FOCUS_TO, left);
        }
        1 => {
            let left = (c.f32(n + GLIDE_LEFT) - FRAME_TIME).max(0.0);
            c.set_f32(n + GLIDE_LEFT, left);
            let share = left / c.f32(n + GLIDE_TIME);
            let (to, way) = (c.vec(n + GLIDE_TO), c.vec(n + GLIDE_WAY));
            let now: [f32; 4] = std::array::from_fn(|k| if k < 3 { to[k] - way[k] * share } else { 1.0 });
            c.set_vec(n + FOCUS, now);
        }
        _ => {}
    }
    if c.u8(n + EYE_MODE) == 0 {
        let left = c.f32(n + EYE_EASE);
        eased(c, n + EYE, n + EYE_TO, left);
    }
    if c.u8(n + SHIFT_MODE) == 0 {
        for k in (0..12).step_by(4) {
            let left = c.f32(n + SHIFT_EASE + k) * c.f32(n + SHIFT_LEFT + k);
            c.set_f32(n + SHIFT_LEFT + k, left);
            let v = c.f32(n + SHIFT_WAY + k) * left + c.f32(n + SHIFT_TO + k);
            c.set_f32(n + SHIFT + k, v);
        }
    }
    if c.u16(n + DISTANCE_MODE) == 0 {
        let left = c.f32(n + DISTANCE_EASE) * c.f32(n + DISTANCE_LEFT);
        c.set_f32(n + DISTANCE_LEFT, left);
        let v = c.f32(n + DISTANCE_WAY) * left + c.f32(n + DISTANCE_TO);
        c.set_f32(n + DISTANCE, v);
    }
    let by_steps = c.u8(n + TURN_MODE);
    let mut angles = [0i32; 3];
    for (k, angle) in angles.iter_mut().enumerate() {
        let k = k as u32;
        let (mut left, ease) = (c.f32(n + LEFT + 4 * k), c.f32(n + LEFT_EASE + 4 * k));
        match by_steps {
            0 => left *= ease,
            1 => {
                left -= ease;
                if (ease <= 0.0 && 0.0 < left) || (0.0 < ease && left <= 0.0) {
                    left = 0.0;
                }
            }
            _ => {}
        }
        c.set_f32(n + LEFT + 4 * k, left);
        let whole = i32::from(c.u16(n + TURNS + 2 * k) as i16);
        *angle = if 0.0 <= left { whole } else { -whole } - (whole as f32 * left) as i32;
    }
    let roll = angles[2] as f32 * std::f32::consts::PI * f32::from_bits(0x3800_0000) + c.f32(n + ROLL_FROM);
    c.set_f32(n + ROLL, roll);
    if c.u32(n + FLAGS) & 9 == 9
        && let Some(m) = turn(2, [angles[0] as u32, angles[1] as u32, 0])
    {
        let (focus, way) = (c.vec(n + FOCUS), c.vec(n + WAY));
        for k in 0..3 {
            let v = ((focus[k] - way[0] * m[k]) - way[1] * m[4 + k]) - way[2] * m[8 + k];
            c.set_f32(n + EYE_TO + 4 * k as u32, v);
        }
        let w = c.u32(n + WAY + 0xc);
        c.set_u32(n + EYE_TO + 0xc, w);
    }
    let handle = c.u32(n + HANDLE);
    let (eye, focus) = (c.vec(n + EYE), c.vec(n + FOCUS));
    let (x, y, distance) = (c.f32(n + SHIFT), c.f32(n + SHIFT + 4), c.f32(n + DISTANCE));
    let shifts = c.eg.layout.magic != 577;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.camera_set_vec(handle, 1, eye);
        api.camera_set_vec(handle, 0, focus);
        api.camera_set_roll(handle, roll);
        // (0577's leaves the shift alone.)
        if shifts {
            api.camera_screen_offset(handle, x, y);
        }
        api.camera_set_distance(handle, distance);
    }
}
