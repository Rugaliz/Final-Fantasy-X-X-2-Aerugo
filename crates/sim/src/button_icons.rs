//! The remaster's button pictures in texts. A text drawer that meets a button code (0x0b, code) names it
//! (8b1350: [c5955c]) and draws the PS2 icon; the 2D element draw then swaps that picture (6e7050, through the
//! icon manager [ce6dc0] made by 6e6330): the code's binding slot (6e6730's pairs), the key or pad button bound
//! to the slot (the settings' bindings, [22fb504] + 0x60), and that button's cell on `keyboard_icon` (6e6670)
//! or, while a pad is in use, `pad_icon` (6e6460) — 12 × 8 cells, u = column / 12, v = row / 8. The quad keeps
//! its first corner and becomes 9 × 12 menu units (6e6db0 with the manager's scale 1, 1), moved for some codes
//! (6e6a50). "A pad in use" is the input manager's +0xa8 (Virtuos::InputManager::updateInput 632a30): set by a
//! pad button, cleared by a bound key pressed while the pad gives nothing.
//!
//! The keyboard side also gives the game's pad word: each slot's key sets the slot's bit (6315c0's map).

use crate::traced_tables::KEY_BINDINGS;

/// A text's button codes and the binding slot each stands for (6e6730).
pub const CODE_SLOTS: [(u8, u32); 22] = [
    (0x41, 0),
    (0x44, 1),
    (0x48, 2),
    (0x42, 3),
    (0x31, 4),
    (0x32, 5),
    (0x30, 6),
    (0x33, 7),
    (0x34, 8),
    (0x36, 9),
    (0x35, 10),
    (0x37, 11),
    (0x39, 0xd),
    (0x38, 0xc),
    (0x43, 9),
    (0x46, 10),
    (0x4c, 6),
    (0x49, 5),
    (0x40, 0x4000_0000),
    (0x20, 0x26),
    (0x21, 0x24),
    (0x22, 0x25),
];

/// The game's pad word bit each of the keyboard's slots gives (6315c0: slots 0–13, and the second keys 49–62
/// in the same order): up, down, left, right, circle, cross, triangle, square, L1, L2, R1, R2, start, select.
pub const SLOT_BITS: [u16; 14] =
    [0x1000, 0x4000, 0x8000, 0x2000, 0x20, 0x40, 0x10, 0x80, 0x4, 0x1, 0x8, 0x2, 0x800, 0x100];

/// The keyboard's second keys' slots (49–62).
pub const SECOND_KEYS: usize = 49;

/// The sheet a button's picture is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    Keyboard,
    Pad,
}

/// What the pictures follow: the device last used, and the pad's confirm button (the port's pad gives circle
/// with its bottom face button, cross with its right one, or the other way round with `swap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonIcons {
    pub pad: bool,
    pub swap: bool,
}

/// One cell's width and height on the sheets (6e6f20: 1 / 12 and 0.125).
const CELL: [f32; 2] = [0.083_333_336, 0.125];

impl ButtonIcons {
    /// The pad's button number in binding slot `slot` (14–27: the remaster's defaults, circle and cross as the
    /// port's pad gives them; the pad's numbers less 11 are its cells: X, A, B, Y, LB, RB, LT, RT, back, start).
    fn pad_binding(&self, slot: usize) -> i32 {
        match slot {
            18 => if self.swap { 13 } else { 12 },
            19 => if self.swap { 12 } else { 13 },
            _ => KEY_BINDINGS.get(slot).copied().unwrap_or(0),
        }
    }

    /// 6e7050's picture for a text's button `code`: the sheet and the cell's corner (u, v). None for the
    /// direction codes 0x40–0x4e (the PS2 draws four arrows for them; the swap shows the first as the slot's
    /// key and hides the next three through the manager's counters and blinking states: not ported).
    pub fn picture(&self, code: u8) -> Option<(Sheet, [f32; 2])> {
        if (0x40..0x4f).contains(&code) {
            return None;
        }
        // (A code it does not list takes slot 0.)
        let slot = CODE_SLOTS.iter().find(|(c, _)| *c == code).map_or(0, |&(_, s)| s);
        let (column, row) = if self.pad { self.pad_cell(slot) } else { keyboard_cell(KEY_BINDINGS[slot as usize]) };
        Some((
            if self.pad { Sheet::Pad } else { Sheet::Keyboard },
            [column as f32 / 12.0, row as f32 * 0.125],
        ))
    }

    /// 6e6460: a slot's cell on the pad's sheet (its pad slot 14 on; the three remaster buttons' slots moved).
    fn pad_cell(&self, slot: u32) -> (i32, i32) {
        let at = match slot as i32 + 0xe {
            0x32 => 0x18,
            0x33 => 0x19,
            0x34 => 0x16,
            n => n,
        };
        let number = self.pad_binding(at as usize);
        ((number - 0xb) % 0xc, (number - 0xb) / 0xc)
    }

    /// The swapped picture's place and texture rectangle for a text's button `code` whose PS2 icon's first corner
    /// is `at` (menu units): (x, y, width, height) and (u0, v0, u1, v1).
    pub fn quad(&self, code: u8, at: [f32; 2]) -> Option<(Sheet, [f32; 4], [f32; 4])> {
        let (sheet, [u, v]) = self.picture(code)?;
        let [mut x, mut y] = at;
        // 6e6a50: some codes' pictures moved.
        match code {
            0x41 | 0x42 | 0x44 | 0x48 => x -= 3.0,
            0x38 => {
                x += 2.5;
                y -= 2.0;
            }
            0x39 => y -= 0.5,
            _ => {}
        }
        Some((sheet, [x, y, 9.0, 12.0], [u, v, u + CELL[0], v + CELL[1]]))
    }
}

/// 6e6670: a key number's cell on the keyboard's sheet (28 + row · 12 + column; the numpad's point, the shifts,
/// controls and alts, and none share cells of the last row).
pub fn keyboard_cell(key: i32) -> (i32, i32) {
    match key {
        0x74 => (3, 7),
        0x76 | 0x79 => (4, 7),
        0x77 | 0x7a => (6, 7),
        0x75 | 0x78 => (5, 7),
        i32::MIN => (10, 7),
        _ => ((key - 0x1c) % 0xc, (key - 0x1c) / 0xc),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults as the original shows them: triangle V, circle C, cross X; on the pad Y, A, B.
    #[test]
    fn default_pictures() {
        let keys = ButtonIcons { pad: false, swap: false };
        let cell = |p: Option<(Sheet, [f32; 2])>| p.map(|(_, [u, v])| ((u * 12.0).round() as i32, (v * 8.0) as i32));
        // V is number 49: row 1, column 9; C 30: row 0, column 2; X 51: row 1, column 11.
        assert_eq!(cell(keys.picture(0x30)), Some((9, 1)));
        assert_eq!(cell(keys.picture(0x31)), Some((2, 0)));
        assert_eq!(cell(keys.picture(0x32)), Some((11, 1)));
        let pad = ButtonIcons { pad: true, swap: false };
        assert_eq!(cell(pad.picture(0x30)), Some((3, 0)));
        assert_eq!(cell(pad.picture(0x31)), Some((1, 0)));
        assert_eq!(cell(pad.picture(0x32)), Some((2, 0)));
        // (The direction codes draw four PS2 arrows; their swap is not ported.)
        assert_eq!(pad.picture(0x41), None);
    }
}
