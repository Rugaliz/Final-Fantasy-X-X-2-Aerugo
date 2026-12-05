//! The windows the menu's screens share: the command bar and the two-choice window under it (8e4790: update
//! 8e3880, draws 8e3cf0 / 8e4140), the list of two columns (8c9140: update 8c6dd0, draw 8c7750), the window of
//! characters an item is used on (8c9240: update 8c7430, draw 8c80b0) and the line under a chosen command
//! (900f80 / 8ff260).

use super::{FULL, pad, sound};
use crate::battle::menu::MenuPad;

/// What a window asks of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAsk {
    Play(u32),
    /// TkMenuRefreshSubCmdHelp with the entry's help.
    Help,
    /// TkMenuSetNextPlayer (−1) / TkMenuSetPrevPlayer (1): the bar's L1 / R1.
    Turn(i8),
}

/// The command bar's slots in the underline table (+0x90 + 0xf).
pub const BAR_LINE: usize = 0xf;

/// The line that grows under a chosen command (DAT 18762e0, sixteen of them): on while shown, its place, its
/// length, its frames so far and their number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Underline {
    pub on: bool,
    pub kept: bool,
    pub x: i32,
    pub y: i32,
    pub length: i32,
    pub frame: i32,
    pub frames: i32,
}

impl Underline {
    /// 900f80 + 900f60(1): placed (a new place starts it over unless it was kept on).
    pub fn place(&mut self, x: i32, y: i32, length: i32) {
        if x != self.x || y != self.y {
            self.on = true;
            self.x = x;
            self.y = y;
            if !self.kept {
                self.frame = 0;
                self.length = length;
                self.frames = length / 0xe + 2;
            }
        }
        self.kept = true;
    }

    /// 8ff260's step: a frame more, up to its number.
    pub fn step(&mut self) {
        if self.on && self.frame < self.frames {
            self.frame += 1;
        }
    }

    /// 8ff140: off.
    pub fn clear(&mut self) {
        *self = Underline::default();
    }

    /// 8f38c0: how far it has grown (0–1).
    pub fn grown(&self) -> f32 {
        let k = self.frame as f32 / self.frames.max(1) as f32;
        k * k
    }
}

/// A command bar or the two-choice window below it (8e4790).
#[derive(Debug, Clone, PartialEq)]
pub struct CommandBar {
    pub state: u8,
    /// +0x45: 0 choosing, 1 chosen, −1 cancelled.
    pub result: i8,
    pub cursor: i16,
    /// The entry chosen (+0x2c).
    pub chosen: i16,
    pub count: u16,
    /// +0x46: how far it is spread out (0–0x1000) and its step a frame (+0x38).
    pub spread: i32,
    pub spread_step: i32,
    /// +0x4a–+0x50: its place (the menu's units).
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    /// +0x94: the two-choice window draws no plate.
    pub plain: bool,
    /// +0x44: 0 the characters change with L1 / R1, 1 the aeons.
    pub turns: u8,
    pub closing: bool,
}

impl CommandBar {
    /// 8e4790 with 8e4930's place (the bar) or 8e46b0's (the two-choice window).
    pub fn new(count: u16, w: i16, turns: u8) -> CommandBar {
        CommandBar {
            state: 0,
            result: 0,
            cursor: 0,
            chosen: 0,
            count,
            spread: FULL,
            spread_step: 0,
            x: 0,
            y: 0,
            w,
            h: 0,
            plain: false,
            turns,
            closing: false,
        }
    }

    /// 8e3b80: it starts chosen on an entry.
    pub fn choose_at(&mut self, n: i16) {
        self.result = 1;
        self.chosen = n;
        self.cursor = n;
        self.state = 6;
    }

    /// 8e49d0 / 8e49f0: back to choosing.
    pub fn again(&mut self) {
        self.result = 0;
        self.state = 1;
    }

    /// 8e3880. `enabled` is the window's check of an entry (+0x1c); `choosable` how many characters may be
    /// chosen (L1 / R1 change the character the screen is on).
    pub fn update(
        &mut self,
        input: &MenuPad,
        enabled: &dyn Fn(i16) -> bool,
        choosable: usize,
        out: &mut Vec<WindowAsk>,
    ) {
        let (held, rep, trg) = (input.held, input.repeat, input.pressed);
        self.spread = (self.spread + self.spread_step).clamp(0, FULL);
        loop {
            match self.state {
                0 | 1 => {
                    out.push(WindowAsk::Help);
                    self.state = 2;
                    return;
                }
                2 => {
                    self.state = 3;
                    return;
                }
                3 | 4 => {
                    self.state = 5;
                    return;
                }
                5 => {
                    if self.spread != FULL {
                        return;
                    }
                    if trg & pad::CONFIRM != 0 {
                        if enabled(self.cursor) {
                            out.push(WindowAsk::Play(sound::MOVE));
                            self.state = 6;
                        } else {
                            out.push(WindowAsk::Play(sound::REFUSED));
                        }
                        return;
                    }
                    if trg & pad::CANCEL != 0 {
                        out.push(WindowAsk::Play(sound::BACK));
                        self.state = 8;
                        return;
                    }
                    if self.count > 1 {
                        if rep & pad::LEFT != 0 {
                            out.push(WindowAsk::Play(sound::MOVE));
                            self.cursor -= 1;
                            if self.cursor < 0 {
                                self.cursor = self.count as i16 - 1;
                            }
                            out.push(WindowAsk::Help);
                            return;
                        }
                        if rep & pad::RIGHT != 0 {
                            out.push(WindowAsk::Play(sound::MOVE));
                            self.cursor += 1;
                            if self.cursor >= self.count as i16 {
                                self.cursor = 0;
                            }
                            out.push(WindowAsk::Help);
                            return;
                        }
                    }
                    // L1 / R1 change the character (+0x44 0; the aeons for 1 are not on the route).
                    if self.turns == 0 && choosable >= 2 {
                        if rep & pad::L1 != 0 && held == pad::L1 {
                            out.push(WindowAsk::Play(sound::BACK));
                            out.push(WindowAsk::Turn(-1));
                        } else if rep & pad::R1 != 0 && held == pad::R1 {
                            out.push(WindowAsk::Play(sound::BACK));
                            out.push(WindowAsk::Turn(1));
                        }
                    }
                    return;
                }
                6 => {
                    self.result = 1;
                    self.chosen = self.cursor;
                    self.state = 7;
                    return;
                }
                8 => {
                    self.result = -1;
                    self.state = 9;
                    continue;
                }
                10 => {
                    self.state = 0xb;
                    return;
                }
                0xe => {
                    self.state = 0xf;
                    return;
                }
                0xf => {
                    self.state = 0x10;
                    return;
                }
                9 | 7 | 0xb..=0xd => return,
                _ => {
                    self.state = 4;
                    return;
                }
            }
        }
    }
}

/// The two-column list (8c9140): items (kind 0), key items (1), equipment (2).
#[derive(Debug, Clone, PartialEq)]
pub struct ListWindow {
    pub kind: u8,
    pub state: u8,
    /// +0x45: the picks made (−1 cancelled).
    pub result: i8,
    /// +0x42: the picks wanted (2 to swap two).
    pub picks: u8,
    pub cursor: i16,
    pub rows: u16,
    pub top: i16,
    pub next_top: i16,
    pub visible: u16,
    /// +0x46: the scroll's way (±0x1000 to 0).
    pub scroll: i32,
    /// +0x58: each pick's column; +0x2c each pick's row; the tops kept for going back.
    pub columns: [i32; 4],
    pub picked: [i16; 4],
    kept_tops: [i32; 4],
    pub count: i32,
    /// +0x1c: entries are checked before they are chosen.
    pub checked: bool,
    pub closing: bool,
}

impl ListWindow {
    /// 8c9140: `count` its entries.
    pub fn new(kind: u8, count: i32) -> ListWindow {
        ListWindow {
            kind,
            state: 0,
            result: 0,
            picks: 1,
            cursor: 0,
            rows: ((count + 1) / 2) as u16,
            top: 0,
            next_top: 0,
            visible: if kind == 2 { 9 } else { 10 },
            scroll: 0,
            columns: [0; 4],
            picked: [0; 4],
            kept_tops: [0; 4],
            count,
            checked: false,
            closing: false,
        }
    }

    /// The pick the list is on (8c7650: the last when all are made).
    pub fn pick(&self) -> usize {
        let k = self.result.max(0) as usize;
        k.min(usize::from(self.picks.max(1)) - 1)
    }

    /// The entry under the cursor for the pick it is on.
    pub fn entry(&self) -> i32 {
        self.columns[self.pick()] + i32::from(self.cursor) * 2
    }

    /// 8c93a0: picking again from the start.
    pub fn again(&mut self) {
        self.result = 0;
        self.state = 0;
    }

    /// 8c6dd0. `enabled` checks an entry before it is chosen (when the list checks).
    pub fn update(&mut self, input: &MenuPad, enabled: &dyn Fn(i32) -> bool, out: &mut Vec<WindowAsk>) {
        let (held, mut rep, mut trg) = (input.held, input.repeat, input.pressed);
        if self.result < 0 || self.state > 0x14 {
            return;
        }
        let play = |out: &mut Vec<WindowAsk>, n| out.push(WindowAsk::Play(n));
        loop {
            let k = self.result.max(0) as usize;
            match self.state {
                0 | 1 => {
                    if self.state == 1 {
                        self.result = 0;
                    }
                    out.push(WindowAsk::Help);
                    self.state = 2;
                    return;
                }
                2 => {
                    if self.count != 0 && trg & pad::CONFIRM != 0 {
                        if !self.checked || enabled(self.columns[k] + i32::from(self.cursor) * 2) {
                            play(out, sound::MOVE);
                            self.state = 0x11;
                        } else {
                            play(out, sound::REFUSED);
                        }
                        return;
                    }
                    if trg & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = 0x13;
                        return;
                    }
                    if self.count == 0 {
                        return;
                    }
                    if trg & (pad::LEFT | pad::RIGHT) != 0 {
                        // Left and right go to the other column (the last row's right one only when it is there).
                        if trg & pad::LEFT != 0 {
                            if self.columns[k] == 0 {
                                return;
                            }
                        } else if self.columns[k] == 0 {
                            if self.count - 1 <= i32::from(self.cursor) * 2 {
                                if self.cursor == 0 {
                                    return;
                                }
                                play(out, sound::MOVE);
                                self.cursor -= 1;
                                self.columns[k] = i32::from(self.columns[k] == 0);
                                out.push(WindowAsk::Help);
                                return;
                            }
                        } else {
                            return;
                        }
                        play(out, sound::MOVE);
                        self.columns[k] = i32::from(self.columns[k] == 0);
                        out.push(WindowAsk::Help);
                        return;
                    }
                    let rows = i32::from(self.rows);
                    let cursor = i32::from(self.cursor);
                    if rep & pad::UP != 0 && self.cursor >= 1 {
                        play(out, sound::MOVE);
                        self.cursor -= 1;
                        out.push(WindowAsk::Help);
                        if self.top <= self.cursor {
                            return;
                        }
                        self.state = 9;
                    } else if rep & pad::DOWN != 0 && cursor < rows - 1 {
                        play(out, sound::MOVE);
                        self.cursor += 1;
                        if self.count <= self.columns[k] + i32::from(self.cursor) * 2 {
                            self.columns[k] = 0;
                        }
                        out.push(WindowAsk::Help);
                        if i32::from(self.cursor) < i32::from(self.visible) + i32::from(self.top) {
                            return;
                        }
                        self.state = 0xd;
                    } else if rep & pad::L2 != 0 && held == pad::L2 && self.cursor >= 1 {
                        let top = (i32::from(self.top) - i32::from(self.visible)).max(0);
                        if top == i32::from(self.top) {
                            return;
                        }
                        self.next_top = top as i16;
                        self.state = 10;
                    } else if rep & pad::R2 != 0 && held == pad::R2 && cursor < rows - 1 {
                        let last = rows - i32::from(self.visible);
                        let mut top = i32::from(self.top) + i32::from(self.visible);
                        if last <= top {
                            top = last.max(0);
                        }
                        if top == i32::from(self.top) {
                            return;
                        }
                        self.next_top = top as i16;
                        self.state = 0xe;
                    } else {
                        return;
                    }
                }
                9 => {
                    play(out, sound::MOVE);
                    self.top -= 1;
                    self.next_top = self.top;
                    self.scroll = 0x1000;
                    self.state = 0xb;
                    (rep, trg) = (rep, 0);
                }
                10 => {
                    play(out, sound::MOVE);
                    self.scroll = 0x1000;
                    self.state = 0xc;
                    trg = 0;
                }
                0xb | 0xc => {
                    self.scroll -= if self.state == 0xb { 0x333 } else { 0x111 };
                    if self.scroll > 0 && (self.state == 0xc || trg & pad::UP == 0) {
                        return;
                    }
                    self.land(false);
                    out.push(WindowAsk::Help);
                    self.state = 2;
                    trg = 0;
                }
                0xd => {
                    play(out, sound::MOVE);
                    self.top += 1;
                    self.next_top = self.top;
                    self.scroll = -0x1000;
                    self.state = 0xf;
                    trg = 0;
                }
                0xe => {
                    play(out, sound::MOVE);
                    self.scroll = -0x1000;
                    self.state = 0x10;
                    trg = 0;
                }
                0xf | 0x10 => {
                    self.scroll += if self.state == 0xf { 0x333 } else { 0x111 };
                    if self.scroll < 0 && (self.state == 0x10 || trg & pad::DOWN == 0) {
                        return;
                    }
                    self.land(true);
                    out.push(WindowAsk::Help);
                    self.state = 2;
                    trg = 0;
                }
                0x11 => {
                    self.picked[k] = self.cursor;
                    self.result += 1;
                    let k = self.result as usize;
                    if k < usize::from(self.picks) {
                        self.columns[k] = self.columns[k - 1];
                        self.kept_tops[k] = i32::from(self.top);
                        self.state = 2;
                        return;
                    }
                    self.state = 0x12;
                }
                0x13 => {
                    self.result -= 1;
                    if self.result >= 0 {
                        let k = self.result as usize;
                        self.cursor = self.picked[k];
                        self.top = self.kept_tops[k + 1] as i16;
                        self.next_top = self.top;
                        self.state = 2;
                        return;
                    }
                    self.state = 0x14;
                }
                3 => {
                    self.state = 4;
                    return;
                }
                _ => return,
            }
            if self.state > 0x14 {
                return;
            }
        }
    }

    /// The scroll ends: the top where it went, the cursor with it (the column back to the left past the end).
    fn land(&mut self, check_end: bool) {
        self.scroll = 0;
        let old = self.top;
        self.top = self.next_top;
        self.cursor += self.next_top - old;
        let k = self.result.max(0) as usize;
        if check_end && self.count <= self.columns[k] + i32::from(self.cursor) * 2 {
            self.columns[k] = 0;
        }
    }
}

/// The characters (or aeons) an item is used on (8c9240).
#[derive(Debug, Clone, PartialEq)]
pub struct TargetWindow {
    pub state: u8,
    pub result: i8,
    pub cursor: i16,
    /// +0x58: 0 the characters, 1 the aeons; +0x5c what it restores (0 HP, 1 MP, 2 both, 3 none); +0x60 the side
    /// it comes from (1 the left).
    pub aeons: bool,
    pub restores: u8,
    pub side: u8,
    /// +0x52 / +0x54.
    pub way: i32,
    pub step: i32,
}

impl TargetWindow {
    pub fn new(aeons: bool, restores: u8, side: u8, cursor: u8) -> TargetWindow {
        TargetWindow {
            state: 0,
            result: 0,
            cursor: i16::from(cursor),
            aeons,
            restores,
            side,
            way: 0,
            step: 0x155,
        }
    }

    /// 8c93c0: choosing again.
    pub fn again(&mut self) {
        self.result = 0;
        self.state = 0;
    }

    /// 8c7430. `single` an item for one (186a391), `usable` the targets it may be used on (186a3a4), `count`
    /// how many there are; the cursor is kept in `remembered` (186a3ac) when it ends.
    pub fn update(
        &mut self,
        input: &MenuPad,
        (single, usable, count): (bool, u32, i32),
        remembered: &mut u8,
        out: &mut Vec<WindowAsk>,
    ) {
        let (rep, trg) = (input.repeat, input.pressed);
        self.way = (self.way + self.step).clamp(0, FULL);
        match self.state {
            0 => {
                self.result = 0;
                self.state = 1;
            }
            1 => {
                if self.way == FULL {
                    self.state = 4;
                }
            }
            2 => {
                self.result = -1;
                self.state = 3;
            }
            4 => self.state = 5,
            5 => {
                if trg & pad::CONFIRM != 0 {
                    let ok = if single { usable & 1 << (self.cursor & 0x1f) != 0 } else { usable != 0 };
                    if ok {
                        self.state = 6;
                    } else {
                        out.push(WindowAsk::Play(sound::REFUSED));
                    }
                    return;
                }
                if trg & pad::CANCEL != 0 {
                    out.push(WindowAsk::Play(sound::BACK));
                    self.state = 8;
                    return;
                }
                if count > 1 && single {
                    if rep & pad::DOWN != 0 {
                        out.push(WindowAsk::Play(sound::MOVE));
                        self.cursor += 1;
                        if i32::from(self.cursor) >= count {
                            self.cursor = 0;
                        }
                    } else if rep & pad::UP != 0 {
                        out.push(WindowAsk::Play(sound::MOVE));
                        self.cursor -= 1;
                        if self.cursor < 0 {
                            self.cursor = count as i16 - 1;
                        }
                    }
                }
            }
            6 => {
                self.result = 1;
                *remembered = self.cursor as u8;
                self.state = 7;
            }
            8 => {
                self.result = -1;
                *remembered = self.cursor as u8;
                self.state = 9;
            }
            10 => self.state = 0xb,
            0xb => self.state = 0xc,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(bits: u16) -> MenuPad {
        let mut p = MenuPad::default();
        p.read(bits, bits, 1.0 / 30.0);
        p
    }

    #[test]
    fn two_picks_then_back_one() {
        let mut w = ListWindow::new(0, 6);
        w.picks = 2;
        let mut out = Vec::new();
        let any = |_: i32| true;
        w.update(&press(0), &any, &mut out);
        w.update(&press(pad::CONFIRM), &any, &mut out);
        w.update(&press(0), &any, &mut out);
        assert_eq!(w.result, 1);
        w.update(&press(pad::DOWN), &any, &mut out);
        w.update(&press(pad::RIGHT), &any, &mut out);
        assert_eq!((w.cursor, w.columns[1]), (1, 1));
        w.update(&press(pad::CANCEL), &any, &mut out);
        w.update(&press(0), &any, &mut out);
        assert_eq!((w.result, w.cursor), (0, 0));
    }

    #[test]
    fn the_last_rows_right_column_only_when_there() {
        let mut w = ListWindow::new(0, 3);
        let mut out = Vec::new();
        let any = |_: i32| true;
        w.update(&press(0), &any, &mut out);
        w.update(&press(pad::DOWN), &any, &mut out);
        // Row 1 holds entry 2 only: right goes up to row 0's right.
        w.update(&press(pad::RIGHT), &any, &mut out);
        assert_eq!((w.cursor, w.columns[0]), (0, 1));
    }

    #[test]
    fn the_underline_grows_by_its_frames() {
        let mut l = Underline::default();
        l.place(10, 20, 28);
        assert_eq!(l.frames, 4);
        for _ in 0..4 {
            l.step();
        }
        assert_eq!(l.grown(), 1.0);
    }
}

/// The one-column list of picks the save screen's file list uses too (TkMenuCtrlSelFileWindow: the Items
/// screen's equipment, 8c9330).
#[derive(Debug, Clone, PartialEq)]
pub struct FileList {
    pub state: u8,
    pub result: i8,
    pub picks: u8,
    pub cursor: i16,
    pub rows: u16,
    pub top: i16,
    pub next_top: i16,
    pub visible: u16,
    pub scroll: i32,
    pub picked: [i16; 4],
    /// +0x37: every confirm sounds (else the last pick leaves its sound to the screen).
    pub always_sound: bool,
    pub closing: bool,
    /// +0x1c: which rows may be picked (none: every one); a refused pick sounds and stays.
    pub enabled: Option<Vec<bool>>,
}

impl FileList {
    pub fn new(rows: u16, visible: u16, picks: u8) -> FileList {
        FileList {
            state: 0,
            result: 0,
            picks,
            cursor: 0,
            rows,
            top: 0,
            next_top: 0,
            visible,
            scroll: 0,
            picked: [0; 4],
            always_sound: false,
            closing: false,
            enabled: None,
        }
    }

    /// TkMenuCtrlSelFileWindow.
    pub fn update(&mut self, input: &MenuPad, out: &mut Vec<WindowAsk>) {
        let (held, rep, mut trg) = (input.held, input.repeat, input.pressed);
        let play = |out: &mut Vec<WindowAsk>, n| out.push(WindowAsk::Play(n));
        loop {
            match self.state {
                0 => {
                    self.state = 2;
                    return;
                }
                1 => {
                    self.result = 0;
                    self.state = 2;
                    return;
                }
                2 => {
                    if trg & pad::CONFIRM != 0 {
                        if let Some(e) = &self.enabled
                            && !e.get(self.cursor.max(0) as usize).copied().unwrap_or(false)
                        {
                            play(out, sound::REFUSED);
                            return;
                        }
                        if i32::from(self.result) != i32::from(self.picks) - 1 || self.always_sound {
                            play(out, sound::MOVE);
                        }
                        self.state = 0xf;
                        return;
                    }
                    if trg & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = 0x11;
                        return;
                    }
                    let (rows, vis, top) =
                        (i32::from(self.rows), i32::from(self.visible), i32::from(self.top));
                    if rep & pad::UP != 0 && self.cursor >= 1 {
                        play(out, sound::MOVE);
                        self.cursor -= 1;
                        if self.top <= self.cursor {
                            return;
                        }
                        self.state = 7;
                    } else if rep & pad::DOWN != 0 && i32::from(self.cursor) < rows - 1 {
                        play(out, sound::MOVE);
                        self.cursor += 1;
                        if i32::from(self.cursor) < vis + top {
                            return;
                        }
                        self.state = 0xb;
                    } else if rep & pad::L2 != 0
                        && held == pad::L2
                        && self.cursor >= 1
                        && (top - vis).max(0) != top
                    {
                        self.next_top = (top - vis).max(0) as i16;
                        self.state = 8;
                    } else if rep & pad::R2 != 0 && held == pad::R2 && i32::from(self.cursor) < rows - 1 {
                        let last = rows - vis;
                        let mut t = top + vis;
                        if last <= t {
                            t = last.max(0);
                        }
                        if t == top {
                            return;
                        }
                        self.next_top = t as i16;
                        self.state = 0xc;
                    } else {
                        return;
                    }
                }
                7 => {
                    play(out, sound::MOVE);
                    self.top -= 1;
                    self.next_top = self.top;
                    self.scroll = 0x1000;
                    self.state = 9;
                    trg = 0;
                }
                8 => {
                    play(out, sound::MOVE);
                    self.scroll = 0x1000;
                    self.state = 10;
                    trg = 0;
                }
                9 | 10 => {
                    self.scroll -= if self.state == 9 { 0x199 } else { 0x111 };
                    if self.scroll > 0 && (self.state == 10 || trg & pad::UP == 0) {
                        return;
                    }
                    self.land();
                    trg = 0;
                }
                0xb => {
                    play(out, sound::MOVE);
                    self.top += 1;
                    self.next_top = self.top;
                    self.scroll = -0x1000;
                    self.state = 0xd;
                    trg = 0;
                }
                0xc => {
                    play(out, sound::MOVE);
                    self.scroll = -0x1000;
                    self.state = 0xe;
                    trg = 0;
                }
                0xd | 0xe => {
                    self.scroll += if self.state == 0xd { 0x199 } else { 0x111 };
                    if self.scroll < 0 && (self.state == 0xe || trg & pad::DOWN == 0) {
                        return;
                    }
                    self.land();
                    trg = 0;
                }
                0xf => {
                    if let Some(p) = self.picked.get_mut(self.result.max(0) as usize) {
                        *p = self.cursor;
                    }
                    self.result += 1;
                    if (self.result as u8) < self.picks {
                        self.state = 2;
                        return;
                    }
                    self.state = 0x10;
                }
                0x11 => {
                    self.result -= 1;
                    if self.result >= 0 {
                        self.state = 2;
                        return;
                    }
                    self.state = 0x12;
                }
                _ => return,
            }
        }
    }

    fn land(&mut self) {
        self.scroll = 0;
        self.cursor += self.next_top - self.top;
        self.top = self.next_top;
        self.state = 2;
    }
}
