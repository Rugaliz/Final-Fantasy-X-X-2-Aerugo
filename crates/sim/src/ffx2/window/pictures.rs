//! The menus' small pictures: sequences of quads cut from one sheet (`menuanm_std.bin`), a step of them shown for so
//! long; the hand that points at an answer, and the buttons in a text, which the remaster shows as the keys or the
//! pad's buttons they are bound to.

use crate::button_icons::{ButtonIcons, binding, keyboard_cell};

/// The sheet the hand is on, and its size in texels.
pub const SHEET: &str = "ffx-2_data/gamedata/ps3data/menu/d3d11/freetex.dds.phyre";
const SHEET_SIZE: [f32; 2] = [256.0, 192.0];
/// The pointing hand's sequence.
const HAND: usize = 0x2e;
/// The directions' sequences: arrows that show the ones of a code's low bits.
const ARROWS: usize = 0x1e;
/// How long a step of the clock is in the sequences' time.
const TIME: u32 = 512;
/// The sequences are drawn a little higher than wide.
const HIGHER: f32 = 1.0833;
/// The hand's scale, and a button's in a text.
const HAND_SCALE: [f32; 2] = [f32::from_bits(0x3f13_3de9), f32::from_bits(0x3f53_1675)];
const BUTTON_SCALE: [f32; 2] = [0.485, 0.68];

/// The sequences of a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sequences {
    data: Vec<u8>,
    /// Where the second header is: the places in the file are counted from it.
    base: usize,
}

/// A quad on the screen's 512 × 416 units: its box, its box in the picture (0 to 1), its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub at: [f32; 4],
    pub uv: [f32; 4],
    pub rgba: [u8; 4],
}

impl Sequences {
    pub fn parse(data: Vec<u8>) -> Option<Sequences> {
        let base = u32::from_le_bytes(data.get(0x3c..0x40)?.try_into().ok()?) as usize;
        data.get(base..base + 0x60)?;
        Some(Sequences { data, base })
    }

    fn short(&self, at: usize) -> i32 {
        self.data.get(at..at + 2).map_or(0, |b| i32::from(i16::from_le_bytes([b[0], b[1]])))
    }

    fn word(&self, at: usize) -> usize {
        self.data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    /// The quads a sequence shows at a time, put at a place.
    fn quads(&self, sequence: usize, clock: u32, place: [f32; 2], scale: [f32; 2]) -> Vec<Quad> {
        let table = self.base + self.word(self.base + 0x10);
        let start = match self.word(table + sequence * 4) {
            0 => return Vec::new(),
            o => self.base + o,
        };
        let steps = self.short(start + 6).max(0) as usize;
        let step = |i: usize| start + 0x10 + i * 8;
        let whole: i32 = (0..steps).map(|i| self.short(step(i) + 2)).sum();
        let mut time = clock.wrapping_mul(TIME) as i32;
        if whole != 0 {
            time %= whole;
        }
        let mut shown = 0;
        for i in 0..steps {
            shown = i;
            if time < self.short(step(i) + 2) {
                break;
            }
            time -= self.short(step(i) + 2);
        }
        let frame = start + self.short(step(shown)) as usize;
        (0..self.short(frame + 2).max(0) as usize)
            .map(|q| {
                let q = frame + 0x10 + q * 0x20;
                let corner = |k: usize, i: usize, higher: f32| {
                    let v = f64::from(self.short(q + 0x10 + 2 * i)) * f64::from(higher) * 0.0625;
                    (v * f64::from(scale[k]) + f64::from(place[k])) as f32
                };
                // (A texel is a sixteenth; the pictures' pages are 256 wide and high.)
                let texel = |i: usize| self.short(q + 0x18 + 2 * i) / 16;
                let [u, v, w, h] = [0, 1, 2, 3].map(texel);
                let rgba = [8, 9, 10, 11].map(|k| self.data.get(q + k).copied().unwrap_or(0));
                Quad {
                    at: [corner(0, 0, 1.0), corner(1, 1, HIGHER), corner(0, 2, 1.0), corner(1, 3, HIGHER)],
                    uv: [
                        u as f32 / SHEET_SIZE[0],
                        v as f32 / SHEET_SIZE[1],
                        (u + w) as f32 / SHEET_SIZE[0],
                        (v + h) as f32 / SHEET_SIZE[1],
                    ],
                    rgba,
                }
            })
            .collect()
    }

    /// The hand, pointing at a place.
    pub fn hand(&self, clock: u32, [x, y]: [i32; 2]) -> Vec<Quad> {
        self.quads(HAND, clock, [x as f32, y as f32], HAND_SCALE)
    }

    /// A button's own quads in a text at `place`, before the remaster puts its picture of a key or a button there: one,
    /// or a direction's four arrows.
    pub fn button(&self, code: u8, place: [f32; 2]) -> Vec<Quad> {
        let bits = usize::from(code & 0xf);
        let sequence = if code >= 0x40 { ARROWS + bits } else { bits };
        self.quads(sequence, 0, place, BUTTON_SCALE)
    }
}

/// The sheet of the keys' pictures, or of the pad's buttons'.
pub fn sheet(icons: ButtonIcons) -> &'static str {
    if icons.pad {
        "ffx-2_data/gamedata/ps3data/menu/d3d11/pad_icon.dds.phyre"
    } else {
        "ffx-2_data/gamedata/ps3data/menu/d3d11/keyboard_icon.dds.phyre"
    }
}

/// A picture of a key or a pad's button is this large (in the screen's units), and a cell of their sheets.
pub const PICTURE: [f32; 2] = [9.0, 12.0];
const CELL: [f32; 2] = [0.083_333_336, 0.125];

/// The buttons a text's code stands for, and the binding slot of each.
const SLOTS: [(u8, u8); 14] = [
    (0x41, 0),
    (0x44, 1),
    (0x48, 2),
    (0x42, 3),
    (0x35, 4),
    (0x36, 5),
    (0x34, 6),
    (0x37, 7),
    (0x32, 8),
    (0x30, 9),
    (0x33, 10),
    (0x31, 11),
    (0x38, 13),
    (0x3b, 12),
];
/// The whole of the directions.
const DIRECTIONS: u8 = 0x40;
/// Whether a text's icon is a button whose picture is known. (Codes of two directions, which no text has, and
/// 0x20..=0x2e, the last mission's and the creatures' functions, are not ported.)
pub fn is_button(code: u8) -> bool {
    code == DIRECTIONS || SLOTS.iter().any(|(c, _)| *c == code)
}

/// The binding slot of the `nth` quad of a button and how far its picture stands off the quad's corner; none for the
/// quads that show nothing (a single direction has one picture for its four arrows).
pub fn button_picture(code: u8, nth: usize) -> Option<(u8, [f32; 2])> {
    if code == DIRECTIONS {
        // Right, left, down, up.
        let off = [[5.0, -7.0], [21.0, -1.0], [16.0, -4.0], [-5.0, -4.0]];
        let off = *off.get(nth)?;
        return Some((3 - nth as u8, off));
    }
    let slot = SLOTS.iter().find(|(c, _)| *c == code)?.1;
    let off = match code {
        0x41 => [1.0, -4.0],
        0x42 | 0x48 => [-2.0, -7.0],
        0x44 => [-2.0, -1.0],
        _ => [0.0, -1.0],
    };
    (nth == 0).then_some((slot, off))
}

/// A slot's cell on the sheet of keys or of the pad's buttons, as a box of it.
pub fn cell(icons: ButtonIcons, slot: u8) -> [f32; 4] {
    let slot = usize::from(slot);
    let (column, row) = if icons.pad {
        let n = binding(slot + 14);
        ((n - 11) % 12, (n - 11) / 12)
    } else {
        keyboard_cell(binding(slot))
    };
    let (u, v) = ((f64::from(column) / 12.0) as f32, row as f32 * CELL[1]);
    [u, v, u + CELL[0], v + CELL[1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_have_their_keys() {
        let at = |code, pad| {
            let (slot, _) = button_picture(code, 0).unwrap();
            let [u, v, ..] = cell(ButtonIcons { pad }, slot);
            ((u * 12.0).round() as i32, (v * 8.0) as i32)
        };
        // Triangle, circle, cross: V, C, X (key numbers 49, 30, 51, their cells from 28 on, twelve a row).
        assert_eq!([0x34, 0x35, 0x36].map(|c| at(c, false)), [(9, 1), (2, 0), (11, 1)]);
        assert_eq!((0..5).filter(|&n| button_picture(0x41, n).is_some()).count(), 1);
        assert_eq!((0..5).filter(|&n| button_picture(0x40, n).is_some()).count(), 4);
        assert!(is_button(0x40) && !is_button(0x43) && !is_button(0x20));
    }
}
