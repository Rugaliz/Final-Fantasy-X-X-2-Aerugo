//! The numbers hits show: damage and healing, misses and their like, each digit a little thing of its own that
//! comes in after the one before it, hops and goes.

use super::Battle;

/// Digits there can be at once.
const DIGITS: usize = 0x80;
/// A digit's life, in frames.
const LIFE: i8 = 0x1e;

/// What a number is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Hp,
    Mp,
    Wait,
    Miss,
    Guard,
    Overkill,
}

/// What a digit shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Digit(u8),
    Miss,
    /// Guarded.
    Guard,
    Mp,
    Overkill,
}

/// How it moves and what colour it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Damage: it hops.
    Hop,
    /// Healing: it drifts up, green.
    Drift,
    /// It rises.
    Rise,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Digit {
    pub slot: u8,
    sign: Sign,
    style: Style,
    /// Its place from the number's right end.
    index: i8,
    delay: i8,
    frame: i8,
    x: i16,
    y: i16,
    size: [i16; 2],
    /// Kept inside the screen; and what the battle's waits count it as.
    inside: bool,
    counted: u8,
}

/// A digit as it is drawn this frame: its place from its record's number point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pub slot: u8,
    pub sign: Sign,
    pub style: Style,
    pub offset: [i16; 2],
    pub size: [i16; 2],
    pub inside: bool,
    pub alpha: u8,
    pub rgb: [u8; 3],
}

/// A hop's rise and alpha, by frame.
const HOP: [(i16, u8); 32] = [
    (0, 32),
    (3, 60),
    (6, 84),
    (8, 104),
    (10, 120),
    (11, 128),
    (12, 128),
    (11, 128),
    (10, 128),
    (8, 128),
    (6, 128),
    (3, 128),
    (0, 128),
    (2, 128),
    (3, 128),
    (2, 128),
    (0, 128),
    (1, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
    (0, 128),
];

/// The numbers on the screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
    digits: Vec<Digit>,
}

/// Show a number on a record: `value` (negative heals), the other number shown with it, which numbers are shown
/// (bit 0 HP, bit 1 MP) and its mode (bit 7 kept inside the screen).
pub fn register(b: &mut Battle, slot: usize, of: Of, value: i32, other: i32, shown: u32, mode: u8) {
    let mut style = if value < 0 || (value == 0 && other < 0) { Style::Drift } else { Style::Hop };
    let mut digits = Some(value.unsigned_abs());
    let (mut sign, mut size, mut y) = (None, [0i16, 0], 0i16);
    match of {
        Of::Hp | Of::Wait => {}
        Of::Mp => {
            sign = Some(Sign::Mp);
            size = [0x17, 0x11];
            if shown & 1 != 0 {
                y = 0x11;
            }
        }
        Of::Miss => {
            sign = Some(Sign::Miss);
            size = [0x2b, 0xf];
            digits = None;
        }
        Of::Guard => {
            sign = Some(Sign::Guard);
            size = [0x38, 0x17];
            digits = None;
            if shown != 0 {
                y = -0x19;
            }
        }
        Of::Overkill => {
            style = Style::Rise;
            sign = Some(Sign::Overkill);
            size = [0x53, 0xf];
            digits = None;
        }
    }
    let digits: Vec<u8> = match digits {
        Some(mut v) => {
            let mut list = Vec::new();
            while list.len() < 9 {
                list.push((v % 10) as u8);
                v /= 10;
                if v == 0 {
                    break;
                }
            }
            list
        }
        None => Vec::new(),
    };
    let count = digits.len() as i16;
    let mut x = (size[0] + count * 9) / 2;
    let mut add = |sign: Sign, index: i16, x: i16, size: [i16; 2]| {
        if b.numbers.digits.len() < DIGITS {
            b.numbers.digits.push(Digit {
                slot: slot as u8,
                sign,
                style,
                index: index as i8,
                delay: index as i8 + 1,
                frame: 0,
                x,
                y,
                size,
                inside: mode & 0x80 != 0,
                counted: mode & 0x7f,
            });
        }
    };
    for (i, &d) in digits.iter().enumerate() {
        x -= 9;
        add(Sign::Digit(d), i as i16, x, [9, 0x11]);
    }
    if let Some(s) = sign {
        add(s, count, x - size[0], size);
    }
}

impl Numbers {
    /// A frame.
    pub fn step(&mut self) {
        self.digits.retain_mut(|d| {
            if d.delay > 0 {
                d.delay -= 1;
            }
            d.frame += 1;
            d.frame <= LIFE
        });
    }

    /// Whether a number is up.
    pub fn any(&self) -> bool {
        !self.digits.is_empty()
    }

    /// A number of a hit (what the running command's end waits for).
    pub fn of_hits(&self) -> bool {
        self.digits.iter().any(|d| d.counted == 1)
    }

    /// A number the next command waits for.
    pub fn awaited(&self) -> bool {
        self.digits.iter().any(|d| matches!(d.counted, 1 | 2))
    }

    /// The digits to draw.
    pub fn shown(&self) -> Vec<Shown> {
        self.digits
            .iter()
            .filter(|d| d.delay == 0)
            .map(|d| {
                let frame = i16::from(d.frame) - 1;
                let at = (frame - i16::from(d.index)).clamp(0, HOP.len() as i16 - 1) as usize;
                let (rise, mut alpha) = HOP[at];
                if i16::from(LIFE) - 5 < frame {
                    alpha = ((i16::from(LIFE) - frame) * 32) as u8;
                }
                let (dy, rgb) = match d.style {
                    Style::Hop => (rise, [0x80; 3]),
                    Style::Drift => (frame / 2, [0x4a, 0xa0, 0x58]),
                    Style::Rise => (frame, [0x80; 3]),
                };
                Shown {
                    slot: d.slot,
                    sign: d.sign,
                    style: d.style,
                    offset: [d.x, d.y - dy],
                    size: d.size,
                    inside: d.inside,
                    alpha,
                    rgb,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_come_one_after_another_and_go() {
        let mut n = Numbers::default();
        for (i, v) in [3u8, 2, 1].into_iter().enumerate() {
            n.digits.push(Digit {
                slot: 0,
                sign: Sign::Digit(v),
                style: Style::Hop,
                index: i as i8,
                delay: i as i8 + 1,
                frame: 0,
                x: 0,
                y: 0,
                size: [9, 0x11],
                inside: true,
                counted: 1,
            });
        }
        n.step();
        assert_eq!(n.shown().len(), 1);
        n.step();
        assert_eq!(n.shown().len(), 2);
        assert!(n.awaited());
        for _ in 0..40 {
            n.step();
        }
        assert!(!n.any());
    }
}
