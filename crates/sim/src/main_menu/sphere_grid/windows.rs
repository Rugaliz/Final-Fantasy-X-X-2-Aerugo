//! The grid's twelve windows (+0 of the window block, 0x340 bytes each): a rectangle and its base, the rows and
//! columns, a list of up to 0x40 entries with a cursor, and what each frame does to the window (slide in or out,
//! grow to a rectangle or back). The window that has the pad is the block's +0x2700, its choice goes to +0x2704.

use super::pad::{GridPad, bit};

/// A rectangle in the menu's units (x, y, w, h).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
}

impl Rect {
    pub const fn new(x: i16, y: i16, w: i16, h: i16) -> Rect {
        Rect { x, y, w, h }
    }
}

/// An entry (+0x40, 12 bytes): its text, whether it may not be chosen (+4), its value (+8: an id).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub text: Vec<u8>,
    pub disabled: bool,
    pub value: u32,
}

/// What a frame does to a window (+0x34).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// a59800: slides down out of sight over three frames, then is hidden.
    SlideOut,
    /// a5a270: shown, slides up into place over three frames.
    SlideIn,
    /// a5a080: grows from its base to the target rectangle over four frames.
    Grow,
    /// a5a170: shrinks from the target back to its base over four frames.
    Shrink,
}

/// How a window draws its entries (+0x38).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryDraw {
    /// a4f930: the text (grey when it may not be chosen).
    Text,
    /// a4f9e0: the text in colour 7.
    Title,
    /// a4fa30: a stat's name and the character's value.
    Stat,
    /// a4f250 / a4f9a0: a command's icon and name (only when it may be chosen).
    Command,
    /// a4f630: a sphere and how many are held.
    Sphere,
    /// a4fb70: the text, in from the left.
    Line,
}

/// The help the window that has the pad shows for the entry under its cursor (+0x3c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryHelp {
    /// a570a0: mmain_txt's help of the entry's value.
    MenuText,
    /// a57040: the sphere's help (sphere.bin, by the item's +0x5d).
    Sphere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// +0: the base rectangle, +8 the one drawn.
    pub base: Rect,
    pub rect: Rect,
    /// +0x10 / +0x12 the base's width in 16-unit cells and rows; +0x14 / +0x16 the ones now.
    pub base_cells: (i16, i16),
    pub cells: i16,
    pub rows: i16,
    /// +0x18 the cursor, +0x1a the first row shown, +0x1c the one before the last scroll.
    pub cursor: i16,
    pub top: i16,
    pub prev_top: i16,
    /// +0x20: the entries' x within the window.
    pub text_x: i16,
    /// +0x22: columns.
    pub columns: u8,
    /// +0x23: shown.
    pub shown: bool,
    /// +0x24: 2 cancel answers, 4 cancel goes to the second entry, 8 confirm makes no sound.
    pub flags: u8,
    /// +0x25.
    pub picking: bool,
    /// +0x26: the scroll under way (1 up a row, 2 down, 3 back a page, 4 on); +0x27 its frame.
    pub scroll: u8,
    pub scroll_frame: u8,
    /// +0x28: more entries than fit.
    pub more: bool,
    /// +0x29: the slide's frame; +0x2a the target rectangle; +0x32 the grow / shrink frame.
    pub slide: u8,
    pub target: Rect,
    pub frame: u8,
    pub step: Option<Step>,
    pub draw: EntryDraw,
    pub help: Option<EntryHelp>,
    pub entries: Vec<Entry>,
}

impl Window {
    /// A window as the setup leaves it: `rect` (base and drawn), its cells and rows, the entries' x.
    pub fn new(rect: Rect, cells: i16, rows: i16, text_x: i16, columns: u8, draw: EntryDraw) -> Window {
        Window {
            base: rect,
            rect,
            base_cells: (cells, rows),
            cells,
            rows,
            cursor: 0,
            top: 0,
            prev_top: 0,
            text_x,
            columns,
            shown: false,
            flags: 0,
            picking: false,
            scroll: 0,
            scroll_frame: 0,
            more: false,
            slide: 0,
            target: Rect::default(),
            frame: 0,
            step: None,
            draw,
            help: None,
            entries: Vec::new(),
        }
    }

    /// An entry added (to 0x40).
    pub fn add(&mut self, text: Vec<u8>, value: u32) {
        let n = self.entries.len() as i16;
        if n >= 0x40 {
            log::error!("GAP: a sphere grid window holds 0x40 entries; one more is left out");
            return;
        }
        self.more = i32::from(self.columns) * i32::from(self.rows) < i32::from(n + 1);
        self.entries.push(Entry { text, disabled: false, value });
    }

    /// a59680: back to the base rectangle and rows.
    pub fn reset(&mut self) {
        self.rect = self.base;
        self.cells = self.base_cells.0;
        self.rows = self.base_cells.1;
    }

    /// a59860 (with the block's +0x2700 / +0x2704 set by the caller): shown and picking.
    pub fn pick(&mut self) {
        self.shown = true;
        self.flags = 3;
        self.picking = true;
    }

    /// a48c20: slide out (when shown or moving).
    pub fn slide_out(&mut self) {
        if self.shown || self.step.is_some() {
            self.slide = 0;
            self.step = Some(Step::SlideOut);
        }
    }

    /// a48f20: slide in (when hidden or moving).
    pub fn slide_in(&mut self) {
        if !self.shown || self.step.is_some() {
            self.slide = 0;
            self.step = Some(Step::SlideIn);
        }
    }

    /// a596d0: shrink from the rectangle now back to the base.
    pub fn shrink(&mut self) {
        self.target = self.rect;
        self.frame = 0;
        self.step = Some(Step::Shrink);
    }

    /// Grow to `to` (the callers set a5a080 with the target).
    pub fn grow(&mut self, to: Rect) {
        self.target = to;
        self.frame = 0;
        self.step = Some(Step::Grow);
    }

    /// A frame of the window's step.
    pub fn frame_step(&mut self) {
        let Some(step) = self.step else { return };
        let (b, t) = (self.base, self.target);
        match step {
            Step::SlideOut => {
                self.slide += 1;
                if self.slide < 3 {
                    let h = i32::from(b.h);
                    self.rect.y = (i32::from(self.slide) * h / 3 + h / 6 + i32::from(b.y)) as i16;
                } else {
                    self.shown = false;
                    self.step = None;
                }
            }
            Step::SlideIn => {
                self.slide += 1;
                self.shown = true;
                if self.slide < 3 {
                    let h = i32::from(b.h);
                    self.rect.y = ((3 - i32::from(self.slide)) * h / 3 + h / 6 + i32::from(b.y)) as i16;
                } else {
                    self.step = None;
                    self.rect.y = b.y;
                }
            }
            Step::Grow | Step::Shrink => {
                self.frame += 1;
                if self.frame < 4 {
                    let k = if step == Step::Grow {
                        i32::from(self.frame) * 0x4000
                    } else {
                        (3 - i32::from(self.frame)) * 0x4000
                    };
                    let lerp = |from: i16, to: i16| {
                        ((((i32::from(to) - i32::from(from)) * k) >> 16) as i16).wrapping_add(from)
                    };
                    self.rect = Rect::new(lerp(b.x, t.x), lerp(b.y, t.y), lerp(b.w, t.w), lerp(b.h, t.h));
                } else if step == Step::Grow {
                    self.rect = t;
                    self.step = None;
                } else {
                    self.reset();
                    self.step = None;
                    return;
                }
                self.cells = ((i32::from(self.rect.w) + 15) / 16) as i16;
                self.rows = ((i32::from(self.rect.h) + 15) / 20) as i16;
            }
        }
    }

    /// a583e0: a frame of the list while it has the pad (and is not scrolling). The choice: Some((entry,
    /// confirmed)).
    pub fn pick_frame(&mut self, pad: &GridPad, sound: &mut dyn FnMut(u32)) -> Option<(usize, bool)> {
        if self.scroll != 0 {
            return None;
        }
        let rep = pad.slow;
        let count = self.entries.len() as i16;
        if self.rows < count {
            if rep & bit::L2 != 0 {
                if self.top > 0 {
                    sound(1);
                    self.prev_top = self.top;
                    self.top = (self.top - self.rows).max(0);
                    self.cursor += self.top - self.prev_top;
                    self.scroll = 3;
                    self.scroll_frame = 0;
                    return None;
                }
            } else if rep & bit::R2 != 0 && self.top < count - self.rows {
                sound(1);
                self.prev_top = self.top;
                self.top += self.rows;
                if count - self.rows <= self.top {
                    self.top = count - self.rows;
                }
                self.cursor += self.top - self.prev_top;
                self.scroll = 4;
                self.scroll_frame = 0;
                return None;
            }
        }
        if rep & bit::UP != 0 {
            if self.cursor > 0 {
                sound(1);
            }
            self.cursor = (self.cursor - 1).max(0);
            if self.cursor < self.top {
                self.top = self.cursor;
                self.scroll = 1;
                self.scroll_frame = 0;
            }
        } else if rep & bit::DOWN != 0 {
            if self.cursor < count - 1 {
                sound(1);
            }
            self.cursor += 1;
            if count <= self.cursor {
                self.cursor = count - 1;
            }
            if self.top + self.rows <= self.cursor {
                self.top = self.cursor - self.rows + 1;
                self.scroll = 2;
                self.scroll_frame = 0;
            }
        }
        let at = self.cursor.max(0) as usize;
        if pad.pressed & bit::CONFIRM != 0 {
            if !self.entries.get(at).is_some_and(|e| e.disabled) {
                if self.flags & 8 == 0 {
                    sound(1);
                }
                self.shown = false;
                return Some((at, true));
            }
        } else if pad.pressed & bit::CANCEL != 0 {
            if self.flags & 6 != 0 {
                if self.flags & 4 == 0 {
                    sound(4);
                    self.shown = false;
                    return Some((at, false));
                }
                sound(1);
                self.cursor = 1;
                return None;
            }
        } else {
            return None;
        }
        sound(3);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: u32) -> Window {
        let mut w = Window::new(Rect::new(0x48, 0xd8, 0x170, 0xa0), 0x17, 8, 0, 1, EntryDraw::Command);
        for i in 0..n {
            w.add(Vec::new(), i);
        }
        w
    }

    #[test]
    fn down_scrolls_past_the_last_row() {
        let mut w = list(10);
        let mut pad = GridPad::default();
        let mut sounds = Vec::new();
        for _ in 0..8 {
            pad.read(bit::DOWN, 0x80);
            w.pick_frame(&pad, &mut |s| sounds.push(s));
            pad.read(0, 0x80);
        }
        assert_eq!((w.cursor, w.top, w.scroll), (8, 1, 2));
        assert!(w.more);
    }

    #[test]
    fn cancel_answers_when_allowed() {
        let mut w = list(2);
        w.pick();
        let mut pad = GridPad::default();
        pad.read(bit::CANCEL, 0x80);
        assert_eq!(w.pick_frame(&pad, &mut |_| {}), Some((0, false)));
        assert!(!w.shown);
    }

    #[test]
    fn a_slide_takes_three_frames() {
        let mut w = list(1);
        w.slide_in();
        w.frame_step();
        assert!(w.shown);
        assert_eq!(w.rect.y, (2 * 0xa0 / 3 + 0xa0 / 6 + 0xd8) as i16);
        w.frame_step();
        w.frame_step();
        assert_eq!((w.rect.y, w.step), (0xd8, None));
    }
}
