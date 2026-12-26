//! Where a speaker's balloon goes: from the head of the body that speaks, seen on the screen, a way and as far as the
//! script says.

use super::SCREEN;
use crate::chr::elements::mul;
use crate::field::FieldState;

/// The body's option point a balloon goes by.
const HEAD: usize = 1;
/// Where the frame's corner is on the PS2's screen.
const CORNER: [i32; 2] = [0x700, 0x730];
/// The frame the script's numbers are for.
const FRAME: [f32; 2] = [512.0, 416.0];

/// A place in the scene on the 512 × 416 frame, as the PS2's screen had it (sixteenths, cut to whole units).
fn on_frame(g: &FieldState, place: [f32; 4]) -> Option<[i32; 2]> {
    let seen = mul(&g.cam_screen?, &g.cam_view?);
    let d = f64::from;
    let along = |r: usize| {
        let three =
            (d(place[2]) * d(seen[8 + r]) + d(place[1]) * d(seen[4 + r]) + d(place[0]) * d(seen[r])) as f32;
        (d(place[3]) * d(seen[12 + r]) + d(three)) as f32
    };
    let nearness = 1.0 / along(3);
    Some([0, 1].map(|k| (((along(k) * nearness) * 16.0) as i32 >> 4) - CORNER[k]))
}

/// A step from a place: 0 to 7 are up left, left, down left, down, down right, right, up right and up.
fn step([x, y]: [i32; 2], way: i32, far: i32) -> [i32; 2] {
    let slant = (f64::from(far.wrapping_mul(far) / 2)).sqrt() as i32;
    match way {
        0 => [x - slant, y - slant],
        1 => [x - far, y],
        2 => [x - slant, y + slant],
        3 => [x, y + slant],
        4 => [x + slant, y + slant],
        5 => [x + far, y],
        6 => [x + slant, y - slant],
        7 => [x, y - slant],
        _ => [x, y],
    }
}

/// The remaster shows the scene as high as the frame and wider: a place across it, on the frame drawn as wide as the
/// screen.
fn across(x: i32) -> i32 {
    let high = SCREEN[1] / FRAME[1];
    let side = ((f64::from(SCREEN[0]) - f64::from(high) * f64::from(FRAME[0])) * 0.5) as f32;
    let pixels = (f64::from(x as f32) * f64::from(high) + f64::from(side)) as i32;
    (f64::from(pixels as f32) / f64::from(SCREEN[0] / FRAME[0])) as i32
}

/// Where window `w` goes as its speaker's balloon: its script's two numbers are the way and how far.
pub(super) fn place(g: &FieldState, w: usize) -> [i32; 2] {
    let win = &g.windows[w];
    let speaker = usize::try_from(win.speaker).ok();
    let head = speaker.filter(|&s| g.chrs.get(s).is_some_and(Option::is_some));
    let seen = head.and_then(|s| on_frame(g, crate::field::blitz_shot::option_point(g, s, HEAD)));
    let Some(seen) = seen else {
        log::error!("GAP: message window {w} is the balloon of worker {}, which has no body", win.speaker);
        return [win.x, win.y];
    };
    let [x, y] = step(seen, win.x, win.y);
    // (A map that is a picture has a scene of layers alone.)
    let has_model = g.map_model.as_ref().is_some_and(|m| !m.contains("/2d/"));
    if crate::field::pre_bg::cropped(g.rules(), g.map_id, has_model) {
        log::error!("GAP: a balloon over a scene cut above and below does not follow the cut");
        return [x, y];
    }
    [across(x), y]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balloons_step_off_their_speaker() {
        assert_eq!(step([200, 100], 0, 20), [186, 86], "up left");
        assert_eq!(step([200, 100], 5, 20), [220, 100], "right");
        assert_eq!(step([200, 100], 7, 20), [200, 86], "up is as far as a slant's");
        // The middle stays; a place at the frame's edge is well inside the wide screen.
        assert_eq!((across(256), across(0), across(512)), (256, 78, 433));
    }
}
