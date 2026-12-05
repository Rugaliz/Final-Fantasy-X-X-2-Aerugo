//! The grid's own pad (a57520, at +0x1166c): the buttons held (8be440, the pad word as it is) with the left stick
//! far up or down as up / down, the presses, a repeat every frame after six held and a second every third frame of
//! those; and the cursor's push (a56bd0): the left stick past its middle, else the d-pad a frame late alone.

/// The buttons the grid reads.
pub mod bit {
    pub const L2: u16 = 1;
    pub const R2: u16 = 2;
    pub const L1: u16 = 4;
    pub const R1: u16 = 8;
    pub const TRIANGLE: u16 = 0x10;
    pub const CONFIRM: u16 = 0x20;
    pub const CANCEL: u16 = 0x40;
    pub const SQUARE: u16 = 0x80;
    pub const SELECT: u16 = 0x100;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GridPad {
    /// +0x1166c held, +0x1166e pressed, +0x11670 last frame's, +0x11672 repeat, +0x11674 the slow repeat.
    pub held: u16,
    pub pressed: u16,
    prev: u16,
    pub repeat: u16,
    pub slow: u16,
    /// Frames each button has been held (to 6), and the slow repeat's count.
    held_frames: [u8; 16],
    slow_frames: [u8; 16],
}

/// A stick byte off its middle (0x80): beyond ±0x40.
fn far(b: u8) -> i8 {
    (b.wrapping_sub(0x80)) as i8
}

impl GridPad {
    /// a57520(0): a frame of `held` (the pad word) with the left stick's y byte (`stick_y`, 0x80 at rest, y
    /// down).
    pub fn read(&mut self, held: u16, stick_y: u8) {
        let mut held = held;
        let y = far(stick_y);
        if y < -0x40 {
            held |= bit::UP;
        } else if y >= 0x41 {
            held |= bit::DOWN;
        }
        self.held = held;
        self.pressed = !self.prev & held;
        self.prev = held;
        self.repeat = 0;
        self.slow = 0;
        for i in 0..16 {
            let b = 1u16 << i;
            if self.pressed & b != 0 {
                self.repeat |= b;
                self.slow |= b;
            } else if held & b == 0 {
                self.held_frames[i] = 0;
                self.slow_frames[i] = 0;
            } else {
                self.held_frames[i] += 1;
                if self.held_frames[i] > 5 {
                    self.held_frames[i] = 6;
                    self.repeat |= b;
                    if self.slow_frames[i] == 0 {
                        self.slow |= b;
                    }
                    self.slow_frames[i] += 1;
                    if self.slow_frames[i] > 2 {
                        self.slow_frames[i] = 0;
                    }
                }
            }
        }
    }
}

/// a56bd0: the cursor's push this frame. With the left stick off its middle (`stick`: x, y bytes): its push past
/// ±0x40 (by `speed`, which grows by 0.1 a frame to 2 when pushed far, else falls to 1), and true. Else the d-pad
/// (−1 / 1 each way); one way alone counts from its second frame (`hold` counts), and false.
pub fn push(pad: &GridPad, stick: [u8; 2], speed: &mut f32, hold: &mut u8) -> ([f32; 2], bool) {
    let (x, y) = (far(stick[0]), far(stick[1]));
    let off = |b: u8| !(0x41..=0xbf).contains(&b);
    if off(stick[0]) || off(stick[1]) {
        let r = i32::from(x) * i32::from(x) + i32::from(y) * i32::from(y);
        if r < 0x3841 {
            *speed = (*speed - 0.1).max(1.0);
        } else {
            *speed = (*speed + 0.1).min(2.0);
        }
        // Past ±0x40: the byte ±0x40 as a signed byte.
        let past = |b: u8, v: i8| -> f32 {
            if v >= 0x41 {
                f32::from(b.wrapping_add(0x40) as i8)
            } else if v < -0x40 {
                f32::from(b.wrapping_sub(0x40) as i8)
            } else {
                0.0
            }
        };
        let px = past(stick[0], x);
        let py = past(stick[1], y);
        return ([*speed * px * 0.125, py * 0.125 * *speed], true);
    }
    let mut v = [0.0f32; 2];
    let across = if pad.held & bit::LEFT != 0 {
        v[0] = -1.0;
        true
    } else if pad.held & bit::RIGHT != 0 {
        v[0] = 1.0;
        true
    } else {
        false
    };
    let up_down = if pad.held & bit::UP != 0 {
        v[1] = -1.0;
        true
    } else if pad.held & bit::DOWN != 0 {
        v[1] = 1.0;
        true
    } else {
        false
    };
    if !across && !up_down {
        *hold = 0;
    } else if across != up_down {
        *hold += 1;
        if *hold < 2 {
            return ([0.0; 2], false);
        }
        *hold = 2;
    }
    (v, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_come_after_six_frames() {
        let mut p = GridPad::default();
        let mut reps = Vec::new();
        for _ in 0..12 {
            p.read(bit::DOWN, 0x80);
            reps.push((p.repeat & bit::DOWN != 0, p.slow & bit::DOWN != 0));
        }
        // The press, five frames of nothing, then a repeat every frame; the slow one every third.
        assert_eq!(reps[0], (true, true));
        assert!(reps[1..6].iter().all(|r| *r == (false, false)));
        assert_eq!(
            reps[6..12],
            [(true, true), (true, false), (true, false), (true, true), (true, false), (true, false)]
        );
    }

    #[test]
    fn the_stick_pushes_past_its_middle() {
        let (p, mut speed, mut hold) = (GridPad::default(), 1.0, 0);
        let (v, stick) = push(&p, [0xff, 0x80], &mut speed, &mut hold);
        assert!(stick);
        assert!((speed - 1.1).abs() < 1e-6);
        assert!((v[0] - 1.1 * 63.0 * 0.125).abs() < 1e-4);
        assert_eq!(v[1], 0.0);
        // The d-pad alone counts from its second frame.
        let mut p = GridPad::default();
        p.read(bit::RIGHT, 0x80);
        assert_eq!(push(&p, [0x80, 0x80], &mut speed, &mut hold).0, [0.0, 0.0]);
        assert_eq!(push(&p, [0x80, 0x80], &mut speed, &mut hold).0, [1.0, 0.0]);
    }
}
