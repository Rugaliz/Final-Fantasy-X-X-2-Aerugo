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

/// The settings object's bindings ([22fb504] + 0x60: a key number a slot), as the app's settings have them (the
/// Esc menu's keyboard page changes them); the defaults until the app sets them.
static BINDINGS: std::sync::RwLock<Option<Vec<i32>>> = std::sync::RwLock::new(None);

/// The bindings in use from now on.
pub fn set_bindings(b: &[i32]) {
    let mut w = BINDINGS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    if w.as_deref() != Some(b) {
        *w = Some(b.to_vec());
    }
}

/// A slot's binding (6311b0).
pub fn binding(slot: usize) -> i32 {
    let r = BINDINGS.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    match r.as_deref() {
        Some(b) => b.get(slot).copied().unwrap_or(0),
        None => KEY_BINDINGS.get(slot).copied().unwrap_or(0),
    }
}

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

/// Whose pictures a text's buttons show (Aerugo's own setting; the remaster's follow the device last used).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Pictures {
    #[default]
    LastUsed,
    Keyboard,
    Xbox,
    PlayStation,
}

static PICTURES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_pictures(p: Pictures) {
    PICTURES.store(p as u8, std::sync::atomic::Ordering::Relaxed);
}

pub fn pictures() -> Pictures {
    match PICTURES.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Pictures::Keyboard,
        2 => Pictures::Xbox,
        3 => Pictures::PlayStation,
        _ => Pictures::LastUsed,
    }
}

/// The sheet a button's picture is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    Keyboard,
    Pad,
}

/// What the pictures follow: the device last used (the buttons and keys are the bindings': [`binding`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonIcons {
    pub pad: bool,
}

impl ButtonIcons {
    /// By the setting; `pad`: a pad was used last.
    pub fn shown(pad: bool) -> ButtonIcons {
        let pad = match pictures() {
            Pictures::LastUsed => pad,
            Pictures::Keyboard => false,
            Pictures::Xbox | Pictures::PlayStation => true,
        };
        ButtonIcons { pad }
    }
}

/// The pad bits' binding slots (6e6730's second table at +0xb0: 6e7300 looks up the bits 8b1350 names there).
const BIT_SLOTS: [(u32, u32); 16] = [
    (0x1b6, 0x24),
    (0x1b7, 0x25),
    (1, 9),
    (2, 0xb),
    (4, 8),
    (8, 0xa),
    (0x10, 6),
    (0x40, 5),
    (0x20, 4),
    (0x80, 7),
    (0x100, 0xd),
    (0x800, 0xc),
    (0x1000, 0),
    (0x2000, 3),
    (0x4000, 1),
    (0x8000, 2),
];

/// One cell's width and height on the sheets (6e6f20: 1 / 12 and 0.125).
const CELL: [f32; 2] = [0.083_333_336, 0.125];

/// A picture the remaster draws for a text's button: its sheet, place (x, y, width, height in menu units) and
/// texture rectangle (u0, v0, u1, v1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub sheet: Sheet,
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}

thread_local! {
    /// The manager's +0x154: the direction a pair's picture showed last (−1 at the start, 6e6330).
    static LAST_DIRECTION: std::cell::Cell<i32> = const { std::cell::Cell::new(-1) };
}

/// The manager's states across elements (its +0x150 and +0x158, and the counter [01841d24]), idle between
/// buttons: each button's elements run from rest and leave them at rest (only +0x154 lasts).
#[derive(Debug, Clone, Copy)]
struct Machine {
    counter: u32,
    pair: u32,
    held: i32,
    /// [c5955c]: the code the text drawer named (−1 none).
    pending: i32,
}

/// What 6e7050 makes of an element.
enum Element {
    Hidden,
    Plain,
    Swapped { sheet: Sheet, cell: [f32; 2], code: i32, pair: u32, counter: u32 },
}

impl ButtonIcons {
    /// The pad's button number in binding slot `slot` (14–27: the remaster's defaults, circle and cross as the
    /// port's pad gives them; the pad's numbers less 11 are its cells: X, A, B, Y, LB, RB, LT, RT, back, start).
    fn pad_binding(&self, slot: usize) -> i32 {
        binding(slot)
    }

    /// 6e6460: a slot's cell on the pad's sheet (its pad slot 14 on; the three remaster buttons' slots moved;
    /// the whole d-pad's slot its own cell).
    fn pad_cell(&self, slot: u32) -> (i32, i32) {
        let at = match (slot as i32).wrapping_add(0xe) {
            0x4000_000e => return (4, 1),
            0x32 => 0x18,
            0x33 => 0x19,
            0x34 => 0x16,
            n => n,
        };
        let number = self.pad_binding(at as usize);
        ((number - 0xb) % 0xc, (number - 0xb) / 0xc)
    }

    /// 6e7050 on one element (the remaster runs it for every 2D element; a button's are the only ones it
    /// changes): the counter and the pair state stepped, the code named or held taken, its slot's picture.
    fn element(&self, m: &mut Machine) -> Element {
        let code = m.pending;
        if (0x40..0x4f).contains(&code) {
            if (0..4).any(|i| code & 0xf == 1 << i) {
                m.counter = 4;
            }
            if code == 0x40 {
                m.counter = 4;
                m.held = code;
            } else if (code & 0xf) % 3 == 0 && m.pair != 3 {
                m.pair = 4;
                m.held = code;
            }
        }
        let mut hidden = m.counter.wrapping_sub(1) < 3 && m.held != 0x40;
        if (m.pair as i32) < 3 && 0 < (m.pair as i32) {
            hidden = true;
        }
        m.counter = if m.counter < 5 { m.counter.wrapping_sub(1) & 0xffff } else { 0 };
        m.pair = if (m.pair as i32) < 0 || 4 < (m.pair as i32) { 0 } else { m.pair.wrapping_sub(1) & 0xffff };
        if m.pair == 2 || m.held == 0x40 {
            m.pending = m.held;
        }
        if m.pending == -1 {
            return if hidden { Element::Hidden } else { Element::Plain };
        }
        // (A code it does not list takes slot 0.)
        let mut slot = CODE_SLOTS.iter().find(|(c, _)| i32::from(*c) == m.pending).map_or(0, |&(_, s)| s);
        if 1 < m.pair && m.pair < 4 {
            // A pair's next direction: up, down, right, left, the first of its bits not shown last.
            let last = LAST_DIRECTION.get();
            let shown = |bit: u32| 1u32.wrapping_shl(last as u32 & 0x1f) == bit;
            let pick =
                [(1, 0), (2, 1), (8, 3), (4, 2)].into_iter().find(|&(bit, _)| slot & bit != 0 && !shown(bit));
            if let Some((_, d)) = pick {
                slot = d;
                LAST_DIRECTION.set(d as i32);
            }
        }
        if m.held == 0x40 && m.counter == 0 {
            slot = 0;
            m.held = -1;
        }
        let (column, row) = if self.pad {
            self.pad_cell(slot)
        } else {
            // (The slot · 4 is a 32-bit offset: the whole d-pad's slot reads slot 0.)
            keyboard_cell(binding((slot & 0x3fff_ffff) as usize))
        };
        let code = m.pending;
        m.pending = -1;
        if hidden {
            return Element::Hidden;
        }
        Element::Swapped {
            sheet: if self.pad { Sheet::Pad } else { Sheet::Keyboard },
            cell: [column as f32 / 12.0, row as f32 * 0.125],
            code,
            pair: m.pair,
            counter: m.counter,
        }
    }

    /// The first icon element after 8b1350(−1, bits) (6e7300 on TOMkpPadButtonData's element): the picture of
    /// the bits' binding slot (the pad's cell or the keyboard key's), 9 × 12 at the icon scale from the element's
    /// first corner, both corners nudged by the slot (6e7470: up 5 lower, down 5.5 higher, left 4 right and right
    /// 4 left and both 1.5 higher, the face buttons 4.5 lower, L1 / R1 / R2 1.5 lower; L2, start and select by
    /// DAT ce6df4… which nothing sets). None for bits the table does not list (the element is drawn as it is).
    pub fn pad_bits_icon(&self, bits: u32, at: [f32; 2], scale: [f32; 2]) -> Option<Picture> {
        let slot = BIT_SLOTS.iter().find(|(b, _)| *b == bits)?.1;
        let (column, row) =
            if self.pad { self.pad_cell(slot) } else { keyboard_cell(binding(slot as usize)) };
        let (u, v) = (column as f32 / 12.0, row as f32 * 0.125);
        let (dx, dy) = match slot {
            0 => (0.0, 5.0),
            1 => (0.0, -5.5),
            2 => (4.0, -1.5),
            3 => (-4.0, -1.5),
            4..=7 => (0.0, 4.5),
            8 | 0xa | 0xb => (0.0, 1.5),
            _ => (0.0, 0.0),
        };
        Some(Picture {
            sheet: if self.pad { Sheet::Pad } else { Sheet::Keyboard },
            rect: [at[0] + dx, at[1] + dy, 9.0 * scale[0], 12.0 * scale[1]],
            uv: [u, v, u + CELL[0], v + CELL[1]],
        })
    }

    /// A text's button `code` at the pen `at` (menu units) drawn at `scale`: the PS2 icons the text drawer
    /// places (8f8ee0 / 8e7a90 / 8e6070: the face buttons at the pen, shoulders 2 higher then 7 · scale HD
    /// lower, the direction codes' four arrows around a 54 · scale cell), each through the swap (6e7050), the
    /// pictures shown: 9 × 12 at the icon's first corner (6e6db0), moved for some codes (6e6a50). None for a
    /// code that draws nothing.
    pub fn text_button(&self, code: u8, at: [f32; 2], scale: f32) -> Vec<Picture> {
        let [x, y] = at;
        let cell = ((54.0 * scale + 0.5) as i32) as f32;
        let (w, h) = (crate::ui2d::hd_to_ps2_x(cell), crate::ui2d::hd_to_ps2_y(cell));
        let icons: Vec<[f32; 2]> = match code {
            0x20..=0x22 | 0x30..=0x33 => vec![[x, y]],
            0x34..=0x37 => vec![[x, y - 2.0 + crate::ui2d::hd_to_ps2_y(scale * 7.0)]],
            0x38 => vec![[x, y + crate::ui2d::hd_to_ps2_y(scale * 7.0)]],
            0x39 => vec![[x, y + crate::ui2d::hd_to_ps2_y(scale * 1.5)]],
            0x40..=0x4f => vec![
                [x + w * 0.305, y],
                [x + w * 0.55, y + h * 0.305],
                [x + w * 0.305, y + h * 0.5],
                [x, y + h * 0.305],
            ],
            _ => Vec::new(),
        };
        let mut m = Machine { counter: 0, pair: 0, held: -1, pending: i32::from(code) };
        let mut out = Vec::new();
        for [x0, y0] in icons {
            let Element::Swapped { sheet, cell: [u, v], code, pair, counter } = self.element(&mut m) else {
                continue;
            };
            let (dx, dy) = moved(code, pair, counter);
            out.push(Picture {
                sheet,
                rect: [x0 + dx, y0 + dy, 9.0, 12.0],
                uv: [u, v, u + CELL[0], v + CELL[1]],
            });
        }
        out
    }
}

/// 6e6a50: how far a picture moves for its code (the pairs by their state, the whole d-pad by the counter).
fn moved(code: i32, pair: u32, counter: u32) -> (f32, f32) {
    match code {
        0x41 | 0x42 | 0x44 | 0x48 => (-3.0, 0.0),
        0x40 => match counter {
            3 => (5.0, 0.0),
            2 => (19.0, -3.9),
            1 => (13.0, -6.5),
            0 => (0.0, -4.0),
            _ => (0.0, 0.0),
        },
        0x38 => (2.5, -2.0),
        0x39 => (0.0, -0.5),
        0x43 => {
            if pair == 2 {
                (7.0, -4.0)
            } else {
                (0.0, 0.0)
            }
        }
        0x46 | 0x4c | 0x49 => match pair {
            3 => (-2.0, 0.0),
            2 => (5.0, -4.0),
            _ => (0.0, 0.0),
        },
        _ => (0.0, 0.0),
    }
}

/// How far the pen goes past a text's button (8fa800 → 9062b0, in menu units; none for a code it does not
/// know): 9; the whole d-pad 33.5, the direction pairs 20; 0x3a / 0x3b 13.6; 0x21 / 0x22 the 54 · scale cell.
pub fn advance(code: u8, scale: f32) -> Option<f32> {
    Some(match code {
        0x20 | 0x30..=0x39 => 9.0,
        0x21 | 0x22 => crate::ui2d::hd_to_ps2_x(((54.0 * scale + 0.5) as i32) as f32),
        0x3a | 0x3b => 13.6,
        0x40 => 33.5,
        0x41..=0x4f if (code & 0xf).is_multiple_of(3) => 20.0,
        0x41..=0x4f => 9.0,
        _ => return None,
    })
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

    /// The defaults as the original has them: triangle V, circle C, cross X; on the pad Y, B, A (the remaster's
    /// table; Aerugo's own settings bind A to circle and B to cross).
    #[test]
    fn default_pictures() {
        let cell =
            |p: Vec<Picture>| p.first().map(|p| ((p.uv[0] * 12.0).round() as i32, (p.uv[1] * 8.0) as i32));
        let keys = ButtonIcons { pad: false };
        // V is number 49: row 1, column 9; C 30: row 0, column 2; X 51: row 1, column 11.
        assert_eq!(cell(keys.text_button(0x30, [0.0; 2], 0.63)), Some((9, 1)));
        assert_eq!(cell(keys.text_button(0x31, [0.0; 2], 0.63)), Some((2, 0)));
        assert_eq!(cell(keys.text_button(0x32, [0.0; 2], 0.63)), Some((11, 1)));
        let pad = ButtonIcons { pad: true };
        assert_eq!(cell(pad.text_button(0x30, [0.0; 2], 0.63)), Some((3, 0)));
        assert_eq!(cell(pad.text_button(0x31, [0.0; 2], 0.63)), Some((2, 0)));
        assert_eq!(cell(pad.text_button(0x32, [0.0; 2], 0.63)), Some((1, 0)));
    }

    /// The direction codes: one arrow shows its key (the next three hidden), a pair shows two keys, the whole
    /// d-pad four pictures (the up key on the keyboard, the d-pad's cell on the pad, the last one up).
    /// Bushido's buttons: the bits' slot's picture at the icon scale, nudged by the slot; unlisted bits none.
    #[test]
    fn pad_bits_icons() {
        let pad = ButtonIcons { pad: true };
        let p = pad.pad_bits_icon(0x10, [100.0, 50.0], [1.5, 1.5]).unwrap();
        assert_eq!(p.rect, [100.0, 54.5, 13.5, 18.0]);
        let p = pad.pad_bits_icon(0x8000, [10.0, 10.0], [1.0, 1.0]).unwrap();
        assert_eq!(p.rect, [14.0, 8.5, 9.0, 12.0]);
        assert!(pad.pad_bits_icon(0x30, [0.0; 2], [1.0; 2]).is_none());
        let keys = ButtonIcons { pad: false };
        assert_eq!(keys.pad_bits_icon(0x20, [0.0; 2], [1.0; 2]).unwrap().sheet, Sheet::Keyboard);
    }

    #[test]
    fn direction_codes() {
        let keys = ButtonIcons { pad: false };
        let up = keys.text_button(0x41, [100.0, 50.0], 0.63);
        assert_eq!(up.len(), 1);
        // The up arrow, number 93: row 5, column 5; moved 3 left from the first arrow (54 · 0.63 → 34 HD).
        assert_eq!(((up[0].uv[0] * 12.0).round() as i32, (up[0].uv[1] * 8.0) as i32), (5, 5));
        assert!((up[0].rect[0] - (100.0 + 34.0 * 512.0 / 1920.0 * 0.305 - 3.0)).abs() < 1e-4);
        let pair = keys.text_button(0x43, [100.0, 50.0], 0.63);
        assert_eq!(pair.len(), 2);
        let pad = ButtonIcons { pad: true };
        let all = pad.text_button(0x40, [100.0, 50.0], 0.63);
        assert_eq!(all.len(), 4);
        assert_eq!(((all[0].uv[0] * 12.0).round() as i32, (all[0].uv[1] * 8.0) as i32), (4, 1));
        assert_eq!(advance(0x40, 0.63), Some(33.5));
        assert_eq!(advance(0x43, 0.63), Some(20.0));
    }
}
