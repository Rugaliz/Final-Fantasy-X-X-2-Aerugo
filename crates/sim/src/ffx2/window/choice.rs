//! What a window asks: the marks before its answers, how the cursor goes from one to another, and what is picked.

use super::text;

/// The codes: a mark (its argument's number, counted from here), and the one that is no mark.
const MARK: u8 = 0x10;
const FIRST_MARK: u8 = 0x30;
const NO_MARK: u8 = 0xff;
/// The marks a window has room for, and the marks a line of them has.
pub const MARKS: usize = 32;
const LINE: usize = 32;

/// Where an answer starts in its page's text, and the answers above, below, to the left and to the right of it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mark {
    pub at: [f32; 2],
    pub up: i8,
    pub down: i8,
    pub left: i8,
    pub right: i8,
}

/// How far the asking is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    NotYet,
    Asking,
    Answered,
}

/// The player's buttons a choice takes: confirm, cancel, and the directions (which repeat while they are held).
const CONFIRM: u32 = 0x20;
const CANCEL: u32 = 0x40;
const UP: u32 = 0x1000;
const RIGHT: u32 = 0x2000;
const DOWN: u32 = 0x4000;
const LEFT: u32 = 0x8000;

/// The clicks.
const CLICK: i32 = 1;
const CLICK_CANCEL: i32 = 4;

/// A window's choice.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Choice {
    /// The window was opened to ask.
    pub asks: bool,
    pub stage: Stage,
    /// The answer the hand is at, and the one cancel puts it to.
    pub at: i8,
    pub cancel: i8,
    /// The answer picked.
    pub picked: Option<u8>,
    /// A page shown had marks.
    marked: bool,
    pub marks: [Mark; MARKS],
}

impl Choice {
    pub fn new(first: u8, cancel: u8) -> Choice {
        Choice { asks: true, at: first as i8, cancel: cancel as i8, ..Choice::default() }
    }

    /// The marks a page's measure found, in its order; `from_first` puts the hand at the first of them.
    pub fn place(&mut self, found: &[(u8, [f32; 2])], from_first: bool) {
        let mut first = true;
        for &(argument, at) in found.iter().filter(|(a, _)| *a != NO_MARK) {
            let i = argument.wrapping_sub(FIRST_MARK);
            if std::mem::take(&mut first) && from_first {
                self.at = i as i8;
            }
            self.marked = true;
            match self.marks.get_mut(usize::from(i)) {
                Some(m) => m.at = at,
                None => log::error!("GAP: a message window's mark {argument:#x} is past the room for marks"),
            }
        }
    }

    /// Who is next to whom on the page that starts at `i`: a line of marks is a row; across, a row's ends meet; up and
    /// down, the first and the last row do, and a row shorter than the widest goes on with its last mark.
    pub fn link(&mut self, page: &[u8], mut i: usize) {
        let mut rows: Vec<Vec<i32>> = vec![Vec::new()];
        loop {
            let byte = text::at(page, i);
            if byte <= text::LINE_END && rows.last().is_some_and(|r| !r.is_empty()) {
                rows.push(Vec::new());
            }
            if byte < text::LINE_END {
                break;
            }
            let argument = text::at(page, i + 1);
            if byte == MARK && argument != NO_MARK {
                let row = rows.last_mut().expect("a row is open");
                if row.len() < LINE {
                    row.push(i32::from(argument) - i32::from(FIRST_MARK));
                }
            }
            i = text::next(page, i);
        }
        rows.pop();
        let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
        let cell = |r: usize, c: usize| rows[r].get(c).or(rows[r].last()).copied().unwrap_or(0) as i8;
        let last = rows.len().wrapping_sub(1);
        debug_assert!(widest <= LINE);
        for (r, row) in rows.iter().enumerate() {
            for (c, &i) in row.iter().enumerate() {
                let Some(m) = usize::try_from(i).ok().and_then(|i| self.marks.get_mut(i)) else { continue };
                m.up = cell(if r == 0 { last } else { r - 1 }, c);
                m.down = cell(if r == last { 0 } else { r + 1 }, c);
                m.left = cell(r, if c == 0 { row.len() - 1 } else { c - 1 });
                m.right = cell(r, if c + 1 == row.len() { 0 } else { c + 1 });
            }
        }
    }

    /// Whether the page's buttons are the choice's.
    pub fn takes_buttons(&self) -> bool {
        self.asks && self.marked
    }

    /// The page is all shown: the player can answer.
    pub fn page_shown(&mut self) {
        if self.takes_buttons() {
            self.stage = Stage::Asking;
        }
    }

    fn mark(&self, i: i8) -> Mark {
        usize::try_from(i).ok().and_then(|i| self.marks.get(i)).copied().unwrap_or_default()
    }

    /// The mark the hand is at.
    pub fn current(&self) -> Mark {
        self.mark(self.at)
    }

    /// The player's buttons for a step; the click they make.
    pub fn buttons(&mut self, pressed: u32, repeat: u32) -> Option<i32> {
        let before = self.at;
        if pressed & CANCEL != 0 {
            if before == self.cancel {
                return None;
            }
            if self.cancel != -1 {
                self.at = self.cancel;
            }
            return Some(CLICK_CANCEL);
        }
        if pressed & CONFIRM != 0 {
            self.picked = self.picked.or(Some(before as u8));
            self.stage = Stage::Answered;
            return Some(CLICK);
        }
        for (button, to) in [
            (UP, (|m: Mark| m.up) as fn(Mark) -> i8),
            (DOWN, |m| m.down),
            (LEFT, |m| m.left),
            (RIGHT, |m| m.right),
        ] {
            if repeat & button != 0 {
                self.at = to(self.current());
            }
        }
        (self.at != before).then_some(CLICK)
    }
}

/// Where the hand points, from the mark's place on the screen: a little over it, and in the scenes that ask on a
/// picture at the picture's places. `w` is the window, `asked` where its script put it, `message` the last text set.
pub fn hand_at(
    event: Option<u16>,
    w: usize,
    choice: i8,
    asked: [i32; 2],
    message: i32,
    [x, y]: [i32; 2],
) -> [i32; 2] {
    let choice = i32::from(choice);
    let pick = |table: &[i32], i: i32, or: i32| {
        usize::try_from(i).ok().and_then(|i| table.get(i)).copied().unwrap_or(or)
    };
    let mut at = [x, y];
    match event {
        Some(0xbd) => {
            if w != 0 {
                at = [
                    pick(&[0x114, 0x145, 0x176], choice % 4, 0x1a4),
                    pick(&[0x71, 0xba, 0x105], choice / 4, 0x146),
                ];
            }
            return at;
        }
        Some(0x18f) => {
            return [
                pick(&[0x44, 0xe1], [0x49, 0xe4].iter().position(|&v| v == x).map_or(-1, |i| i as i32), x),
                y - 2,
            ];
        }
        Some(0x192) => {}
        Some(0x28d) => {
            if w != 2 {
                at[1] -= 3;
            } else if asked == [0x36, 0x38] {
                at = [
                    pick(&[0x7a, 0xf2, 0x16d], choice % 3, x),
                    pick(&[0x55, 0xb4, 0x112], choice / 3, y) - 3,
                ];
            }
        }
        _ => return [x, y - 3],
    }
    match w {
        3 => {}
        4 => {
            if message == 0xe {
                return at;
            }
            if at[1] > 0x15d {
                at[0] = pick(&[0x2d, 0x62, 0x99, 0xd2, 0x10e, 0x145, 0x181, 0x1b8], choice, at[0]);
                return at;
            }
        }
        _ => return [at[0], at[1] - 3],
    }
    [
        pick(&[0xa0, 0xc3, 0xeb, 0x113, 0x13b, 0x15e], choice % 6, at[0]),
        pick(&[0xa7, 0xcc, 0xf1, 0x113], choice / 6, at[1]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two marks on a line over one: across a row its ends meet, up and down the short row goes on with its last mark.
    #[test]
    fn the_hand_goes_from_mark_to_mark() {
        let page = [0x10, 0x30, 0x50, 0x10, 0x31, 0x50, 3, 0x50, 3, 0x10, 0x32, 0x51, 0];
        let mut c = Choice::new(0, 2);
        c.place(&[(0x30, [0.0; 2]), (0x31, [9.0, 0.0]), (0x32, [0.0, 17.0])], false);
        c.link(&page, 0);
        let around = |i: usize| [c.marks[i].up, c.marks[i].down, c.marks[i].left, c.marks[i].right];
        assert_eq!([around(0), around(1), around(2)], [[2, 2, 1, 1], [2, 2, 0, 0], [0, 0, 2, 2]]);
        assert_eq!((c.buttons(0, RIGHT), c.at), (Some(CLICK), 1));
        assert_eq!((c.buttons(0, DOWN), c.at), (Some(CLICK), 2));
        assert_eq!((c.buttons(0, LEFT), c.at), (None, 2), "alone on its line");
        assert_eq!((c.buttons(CANCEL, 0), c.at), (None, 2), "already there");
        assert_eq!((c.buttons(0, UP), c.at), (Some(CLICK), 0));
        assert_eq!((c.buttons(CANCEL, 0), c.at), (Some(CLICK_CANCEL), 2));
        assert_eq!((c.buttons(CONFIRM, UP), c.picked, c.stage), (Some(CLICK), Some(2), Stage::Answered));
    }

    #[test]
    fn a_choice_waits_for_a_page_with_marks() {
        let mut c = Choice::new(0, 0);
        c.page_shown();
        assert_eq!(c.stage, Stage::NotYet);
        c.place(&[(NO_MARK, [0.0; 2])], false);
        assert!(!c.takes_buttons());
        c.place(&[(0x30, [0.0; 2])], false);
        c.page_shown();
        assert_eq!(c.stage, Stage::Asking);
    }
}
