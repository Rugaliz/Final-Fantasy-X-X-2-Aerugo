//! Name entry (menu mode 0x4008_00nn: module 0xe, c5a0b0; its window 8c4250 with update 8c3580 and draw
//! 8c3d00): a page of characters (rows of three name_txt texts, fifteen places a row), the name in its cells, a
//! column beside (pages, Confirm, Delete, Default) and the face of who is named. Confirm (or Start) asks
//! "Proceed?"; yes keeps the name in the save (8c4e60). Trace: re/spec/name-entry.md.

use super::equip::{YesNo, YesNoView};
use super::status::Face;
use super::{pad, sound};
use crate::battle::menu::MenuPad;

/// name_txt's texts (MsMenuGetText(10, …)).
mod text {
    pub const PROCEED: u32 = 0x2008;
    pub const YES: u32 = 0x2009;
    pub const NO: u32 = 0x200a;
    /// "Please enter name." (the help), and an aeon's in the name entry's own menu.
    pub const ENTER_NAME: u32 = 0x200b;
    pub const ENTER_AEON_NAME: u32 = 0x204e;
}
/// The places of a name (0186a280: 32 of four bytes).
const PLACES: usize = 32;
/// A row's places: three texts of five.
const ROW: i32 = 15;
/// The language types (thunk 6410e0): Japanese, US English; Korean, Chinese and the eleventh read other tables.
const JAPANESE: u32 = 0;
const US: u32 = 1;
const ASIAN: [u32; 3] = [9, 10, 0xb];

/// What the name entry asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum NameAsk {
    Play(u32),
    /// The help line: a name_txt text.
    Help(u32),
    /// The menu's fade step (8ab260).
    Fade(i32),
    End,
}

/// A character of a text and the bytes it takes (8c5280's rule: 4 with a second of 6–0x2f takes three; 6–0x2f
/// two; others one).
fn next_char(bytes: &[u8]) -> Option<([u8; 4], usize)> {
    let b = *bytes.first().filter(|&&b| b != 0)?;
    let at = |k: usize| bytes.get(k).copied().unwrap_or(0);
    Some(if b == 4 {
        let c = at(1);
        if (6..0x30).contains(&c) { ([4, c, at(2), 0], 3) } else { ([4, c, 0, 0], 2) }
    } else if (6..0x30).contains(&b) {
        ([b, at(1), 0, 0], 2)
    } else {
        ([b, 0, 0, 0], 1)
    })
}

/// The name entry window.
#[derive(Debug, Clone, PartialEq)]
pub struct NameEntry {
    /// +0x28.
    state: u8,
    /// [0186a258] who is named (characters 0–7, aeons 8–0x11; −1 the save's own).
    pub n: i32,
    /// The language type.
    pub language: u32,
    /// [0186a25c] the page (Japanese only), [0186a260] the column's entry last chosen, [0186a264] the grid left
    /// by Select, [0186a268] the place in the grid (row · 15 + column), [0186a270] in the column, [0186a26c] the
    /// place in it.
    pub page: i32,
    pub chosen: i32,
    by_select: bool,
    pub place: i32,
    pub in_column: bool,
    pub column_place: i32,
    /// [0186a280] the name.
    pub name: [[u8; 4]; PLACES],
    /// +0x60: the face window (kind 0), and its slide from one sister to the next (23cc3c8 / 23cc3c4 / 23cc3c0).
    pub face: bool,
    slide: Face,
    /// The window stands in another menu (the Rename Card's): its help is the plain one and it goes without a fade.
    in_menu: bool,
    /// [0186aa00] the ground over the screen and its step ([0186a9fc] 0x155, TMn2SetStatusBGDiff).
    pub cover: i32,
    /// The message (023cc120).
    pub message: Option<YesNo>,
    /// +0x30: done (the module ends).
    pub done: bool,
}

/// The tables of a language: the grid's texts, the column's (text, action), the name's (text, most places).
struct Layout {
    grid: &'static [u16],
    column: &'static [(u16, u16)],
    name: (u16, u16),
}

impl NameEntry {
    /// 8c4250(0, n) (8c3390): the name entry of `n`, its name the save's.
    pub fn open(n: i32, language: u32, save: &[u8]) -> NameEntry {
        let (n, kind) = if (0..=0x11).contains(&n) { (n, 0) } else { (-1, 1) };
        let mut w = NameEntry {
            state: 0,
            n,
            language,
            page: 0,
            chosen: 0,
            by_select: false,
            place: 0,
            in_column: kind == 0,
            // ((−(language ≠ 0) & −2) + 3: Japanese 3, the others 1.)
            column_place: if kind == 0 { if language != JAPANESE { 1 } else { 3 } } else { 0 },
            name: [[0; 4]; PLACES],
            face: kind == 0,
            slide: Face { under: n.max(0) as usize, coming: n.max(0) as usize, ..Face::default() },
            in_menu: false,
            cover: 0,
            message: None,
            done: false,
        };
        // 8c5280: the name as the save has it (TOGetSaveChrName / 8ac850).
        if n >= 0 {
            let name = super::character_name(save, n as u8);
            w.set_name(&name);
        }
        w
    }

    /// 8c4250 from the Items screen: the Rename Card's.
    pub fn open_in_menu(n: i32, language: u32, save: &[u8]) -> NameEntry {
        NameEntry { in_menu: true, ..NameEntry::open(n, language, save) }
    }

    /// TkMenuOpenNameEntryWindow (8c33f0): the same window for `n`, whose face slides in over the last one's.
    fn open_next(&mut self, n: i32, save: &[u8]) {
        if n > 0x11 || n == self.n {
            return;
        }
        let last = self.n;
        let (cover, in_menu, by_select) = (self.cover, self.in_menu, self.by_select);
        *self = NameEntry { cover, in_menu, by_select, ..NameEntry::open(n, self.language, save) };
        self.slide.under = last as usize;
        self.slide.shift = if n <= last { 0x1000 } else { -0x1000 };
    }

    /// 8c5280.
    fn set_name(&mut self, bytes: &[u8]) {
        self.name = [[0; 4]; PLACES];
        let mut at = 0;
        for slot in &mut self.name {
            let Some((c, len)) = next_char(&bytes[at.min(bytes.len())..]) else { break };
            *slot = c;
            at += len;
        }
    }

    /// The tables (8c4ff0 / 8c4f80 / the grid's texts by language).
    fn layout(&self) -> Layout {
        use crate::traced_tables as t;
        let asian = ASIAN.contains(&self.language);
        let grid: &'static [u16] = match self.language {
            US => &t::NAME_GRID_US,
            JAPANESE => t::NAME_GRID_JP.get(self.page.clamp(0, 2) as usize).copied().unwrap_or(&[]),
            l if ASIAN.contains(&l) => &t::NAME_GRID_ASIAN,
            _ => &t::NAME_GRID,
        };
        let column: &'static [(u16, u16)] = match (self.language == JAPANESE, self.n >= 0) {
            (false, true) => &t::NAME_COLUMN,
            (false, false) => &t::NAME_COLUMN_SAVE,
            (true, true) => &t::NAME_COLUMN_JP,
            (true, false) => &t::NAME_COLUMN_JP_SAVE,
        };
        let name = if self.n >= 0 {
            let table = if self.language == JAPANESE { &t::NAME_DEFAULTS_JP } else { &t::NAME_DEFAULTS };
            table.get(self.n as usize).copied().unwrap_or((0, 0))
        } else if self.language == JAPANESE {
            t::SAVE_NAME_JP
        } else {
            t::SAVE_NAME
        };
        if asian {
            log::error!("GAP: name entry: the Korean / Chinese tables (8c4550's 7902a0 list) are not ported");
        }
        Layout { grid, column, name }
    }

    /// 8c5180: the grid's rows (its texts / 3).
    fn rows(&self) -> i32 {
        self.layout().grid.len() as i32 / 3
    }

    fn length(&self) -> usize {
        self.name.iter().position(|c| c[0] == 0).unwrap_or(PLACES)
    }

    /// 8c5390: the name is the default one.
    fn is_default(&self, text: &dyn Fn(u32) -> Vec<u8>) -> bool {
        if self.n < 0 {
            return false;
        }
        let d = text(u32::from(self.layout().name.0));
        let mut w = NameEntry { name: [[0; 4]; PLACES], ..self.clone() };
        w.set_name(&d);
        !d.is_empty() && w.name == self.name
    }

    /// 8c4c90: the character at the hand into the name (its last place again once full).
    fn put(&mut self, text: &dyn Fn(u32) -> Vec<u8>) {
        let layout = self.layout();
        let (k, mut skip) = ((self.place / 5) as usize, self.place % 5);
        let t = layout.grid.get(k).map(|&id| text(u32::from(id))).unwrap_or_default();
        let mut at = 0;
        while skip > 0 {
            let Some((_, len)) = next_char(&t[at.min(t.len())..]) else { break };
            at += len;
            skip -= 1;
        }
        let i = self.length().min(usize::from(layout.name.1).saturating_sub(1));
        if skip > 0 {
            self.name[i] = [0; 4];
        } else {
            self.name[i] = next_char(&t[at.min(t.len())..]).map_or([0; 4], |c| c.0);
        }
        if let Some(next) = self.name.get_mut(i + 1) {
            next[0] = 0;
        }
    }

    /// 8c44d0: the last character out (on the Asian languages a default name all at once).
    fn take_back(&mut self, text: &dyn Fn(u32) -> Vec<u8>) {
        if ASIAN.contains(&self.language) && self.is_default(text) {
            self.name = [[0; 4]; PLACES];
            return;
        }
        let n = self.length();
        if n > 0 {
            self.name[n - 1][0] = 0;
        }
    }

    /// 8c5320: the default name.
    fn default_name(&mut self, text: &dyn Fn(u32) -> Vec<u8>) {
        if self.n < 0 {
            return;
        }
        let t = text(u32::from(self.layout().name.0));
        self.set_name(&t);
    }

    /// 8c4e60: the name into the save (its place 0x14 bytes, +0x12 the language type, +0x13 whether it is the
    /// default); the save's own name (n < 0) is the save's +0xec.
    fn keep(&self, save: &mut [u8], text: &dyn Fn(u32) -> Vec<u8>) {
        let at = if self.n < 0 {
            0xec
        } else {
            let at = crate::field::NAMES + self.n as usize * crate::field::NAME_SLOT;
            let default = u8::from(self.is_default(text));
            if let Some(b) = save.get_mut(at + 0x12..at + 0x14) {
                b.copy_from_slice(&[self.language as u8, default]);
            }
            at
        };
        let mut out = Vec::new();
        for c in self.name.iter().take_while(|c| c[0] != 0) {
            let len = if c[0] == 4 {
                if (6..0x30).contains(&c[1]) { 3 } else { 2 }
            } else if (6..0x30).contains(&c[0]) {
                2
            } else {
                1
            };
            out.extend_from_slice(&c[..len]);
        }
        out.push(0);
        if let Some(b) = save.get_mut(at..at + out.len()) {
            b.copy_from_slice(&out);
        }
    }

    fn grid_place(&mut self, column: i32, row: i32) {
        self.place = row * ROW + column;
    }

    /// 8c3580. `held` / `rep` / `trg` the menu's pad, `reads_done` TOMenuGetFirstReadEndFlag, `fade` the menu's
    /// fade (8ab230).
    pub fn update(
        &mut self,
        input: &MenuPad,
        reads_done: bool,
        fade: i32,
        save: &mut [u8],
        text: &dyn Fn(u32) -> Vec<u8>,
        sisters_left: &mut u8,
        out: &mut Vec<NameAsk>,
    ) {
        let (rep, trg) = (input.repeat, input.pressed);
        // TkMn2CalcStatusBGRatio.
        self.cover = (self.cover + 0x155).clamp(0, 0x1000);
        let rows = self.rows();
        let wrap = |w: &mut Self| {
            if rows * ROW <= w.place {
                w.place -= ((w.place - rows * ROW) / ROW) * ROW + ROW;
            }
        };
        wrap(self);
        let columns = self.layout().column.len() as i32;
        match self.state {
            0 | 1 => {
                let aeon = !self.in_menu && self.n >= 8;
                out.push(NameAsk::Help(if aeon { text::ENTER_AEON_NAME } else { text::ENTER_NAME }));
                self.state = 1;
                if reads_done {
                    self.state = 2;
                }
            }
            2..=4 => {
                if self.state == 2 {
                    out.push(NameAsk::Fade(-16));
                }
                self.state = 4;
                self.input(rep, trg, rows, columns, text, out);
            }
            5 => {
                self.keep(save, text);
                self.state = 6;
            }
            6 => self.state = 9,
            7 => {
                let mut w = YesNo::new(text::PROCEED);
                w.sounds = true;
                self.message = Some(w);
                self.state = 8;
            }
            8 => {
                let Some(w) = self.message.as_ref() else { return };
                if w.result == 0 {
                    return;
                }
                let (result, chosen) = (w.result, w.chosen);
                self.message = None;
                self.state = if result > 0 && chosen == 0 { 5 } else { 3 };
            }
            9 | 10 => {
                if self.state == 9 {
                    // (8aa460 & 8: the Items screen runs.)
                    if !self.in_menu {
                        out.push(NameAsk::Fade(0x10));
                    }
                    self.state = 10;
                }
                if self.in_menu || fade > 0x7f {
                    // The Magus Sisters are named one after another when they join (860a90, set to 3 by 00ca).
                    if (0xf..=0x11).contains(&self.n) && *sisters_left != 0 {
                        *sisters_left -= 1;
                        if *sisters_left != 0 {
                            self.open_next(self.n + 1, save);
                            return;
                        }
                    }
                    self.done = true;
                    self.state = 0xb;
                    out.push(NameAsk::End);
                }
            }
            _ => {}
        }
        wrap(self);
    }

    /// 8c3580's state 4.
    fn input(
        &mut self,
        rep: u16,
        trg: u16,
        rows: i32,
        columns: i32,
        text: &dyn Fn(u32) -> Vec<u8>,
        out: &mut Vec<NameAsk>,
    ) {
        let play = |out: &mut Vec<NameAsk>, n: u32| out.push(NameAsk::Play(n));
        let has_name = self.name[0][0] != 0;
        if self.language == JAPANESE {
            if trg & (pad::L1 | pad::L2) != 0 {
                play(out, sound::BACK);
                self.page = if self.page - 1 < 0 { 2 } else { self.page - 1 };
                self.chosen = self.page;
                self.column_place = self.page;
                return;
            }
            if trg & (pad::R1 | pad::R2) != 0 {
                play(out, sound::BACK);
                self.page = if self.page + 1 > 2 { 0 } else { self.page + 1 };
                self.chosen = self.page;
                self.column_place = self.page;
                return;
            }
        }
        if trg & pad::START != 0 {
            if self.n < 0 {
                play(out, sound::MOVE);
                self.state = 5;
            } else if has_name {
                play(out, sound::MOVE);
                self.state = 7;
            } else {
                play(out, sound::REFUSED);
            }
            return;
        }
        if trg & pad::SELECT != 0 {
            play(out, sound::MOVE);
            self.by_select = true;
            self.in_column = !self.in_column;
            return;
        }
        let (row, column) = (self.place / ROW, self.place % ROW);
        if !self.in_column {
            if trg & pad::CONFIRM != 0 {
                if ASIAN.contains(&self.language) && self.is_default(text) {
                    play(out, sound::REFUSED);
                } else {
                    play(out, sound::MOVE);
                    self.put(text);
                }
            } else if trg & pad::CANCEL != 0 {
                if has_name {
                    play(out, sound::BACK);
                    self.take_back(text);
                } else {
                    play(out, sound::REFUSED);
                }
            } else if rep & pad::UP != 0 {
                let r = if row - 1 < 0 { rows - 1 } else { row - 1 };
                play(out, sound::MOVE);
                self.grid_place(column, r);
            } else if rep & pad::DOWN != 0 {
                play(out, sound::MOVE);
                self.grid_place(column, if row + 1 >= rows { 0 } else { row + 1 });
            } else if rep & pad::LEFT != 0 {
                let c = if column == 0 {
                    self.in_column = true;
                    self.by_select = false;
                    0
                } else {
                    column - 1
                };
                play(out, sound::MOVE);
                self.grid_place(c, row);
            } else if rep & pad::RIGHT != 0 {
                let c = if column < 0xe {
                    column + 1
                } else {
                    self.by_select = false;
                    self.in_column = true;
                    column
                };
                play(out, sound::MOVE);
                self.grid_place(c, row);
            }
            return;
        }
        if trg & pad::CONFIRM != 0 {
            let action = self.layout().column.get(self.column_place.max(0) as usize).map_or(0, |e| e.1);
            match action {
                0..=2 => {
                    self.grid_place(0, row);
                    self.in_column = false;
                    play(out, sound::MOVE);
                    self.page = i32::from(action);
                    self.chosen = i32::from(action);
                }
                3 => {
                    self.chosen = 3;
                    if self.n < 0 {
                        play(out, sound::MOVE);
                        self.state = 5;
                    } else if has_name {
                        play(out, sound::MOVE);
                        self.state = 7;
                        return;
                    } else {
                        play(out, sound::REFUSED);
                    }
                }
                4 => {
                    self.chosen = 4;
                    if has_name {
                        play(out, sound::BACK);
                        self.take_back(text);
                    } else {
                        play(out, sound::REFUSED);
                    }
                }
                5 => {
                    self.chosen = 5;
                    play(out, sound::MOVE);
                    self.default_name(text);
                }
                _ => {}
            }
        }
        if rep & pad::UP != 0 {
            self.column_place = if self.column_place - 1 < 0 { columns - 1 } else { self.column_place - 1 };
            play(out, sound::MOVE);
        } else if rep & pad::DOWN != 0 {
            self.column_place = if self.column_place + 1 >= columns { 0 } else { self.column_place + 1 };
            play(out, sound::MOVE);
        } else if rep & (pad::RIGHT | pad::LEFT) != 0 {
            self.chosen = self.page;
            self.column_place = self.page;
            if !self.by_select {
                let c = if rep & pad::RIGHT != 0 { 0 } else { 0xe };
                self.grid_place(c, row);
            }
            self.in_column = false;
            play(out, sound::MOVE);
        }
    }

    /// The window of update group 1 (the message).
    pub fn windows_after(&mut self, input: &MenuPad, out: &mut Vec<NameAsk>) {
        // 8bf7e0, as the face window draws.
        self.slide.settle(self.slide.coming);
        let mut asks = Vec::new();
        if let Some(w) = self.message.as_mut() {
            w.update(input, &mut asks);
        }
        for a in asks {
            if let super::widgets::WindowAsk::Play(n) = a {
                out.push(NameAsk::Play(n));
            }
        }
    }

    /// What the name entry shows.
    pub fn view(
        &self,
        text: &dyn Fn(u32) -> Vec<u8>,
        save: &[u8],
        cell_step: i32,
        face_step: i32,
        clock: f32,
    ) -> NameEntryView {
        let layout = self.layout();
        let length = usize::from(layout.name.1);
        NameEntryView {
            name: self.name[..length.min(PLACES)]
                .iter()
                .map(|c| {
                    let len = c.iter().position(|&b| b == 0).unwrap_or(4);
                    c[..len].to_vec()
                })
                .collect(),
            name_cells: length,
            grid: layout.grid.iter().map(|&id| text(u32::from(id))).collect(),
            rows: self.rows(),
            place: self.place,
            in_column: self.in_column,
            column: layout
                .column
                .iter()
                .map(|&(id, action)| (text(u32::from(id)), i32::from(action)))
                .collect(),
            column_place: self.column_place,
            chosen: self.chosen,
            face: self.face.then(|| {
                let cell = |n: usize| super::status::face_cell_of(save, n as u8);
                (self.slide.shift, [cell(self.slide.under), cell(self.slide.coming)])
            }),
            face_step,
            cover: self.cover,
            message: self.message.as_ref().map(|m| YesNoView {
                text: text(m.text),
                yes: text(text::YES),
                no: text(text::NO),
                cursor: m.cursor,
                choices: true,
                lower: 0.0,
            }),
            cell_step,
            clock,
        }
    }
}

/// What the name entry shows.
#[derive(Debug, Clone, PartialEq)]
pub struct NameEntryView {
    /// The name's cells (each character's bytes, empty when none) and how many there are.
    pub name: Vec<Vec<u8>>,
    pub name_cells: usize,
    /// The grid's texts (three a row) and rows.
    pub grid: Vec<Vec<u8>>,
    pub rows: i32,
    pub place: i32,
    pub in_column: bool,
    /// The column's texts with their actions, the hand's place, the action last chosen.
    pub column: Vec<(Vec<u8>, i32)>,
    pub column_place: i32,
    pub chosen: i32,
    /// The face's slide and the cells (an aeon's or a character's) under and coming; num_face1, how far it comes from.
    pub face: Option<(i32, [(bool, u8); 2])>,
    pub face_step: i32,
    pub cover: i32,
    pub message: Option<YesNoView>,
    /// The menu script's num_name1 (a cell's step for the centring), the menu's clock (the next cell blinks).
    pub cell_step: i32,
    pub clock: f32,
}

mod paint {
    use super::super::draw::Draw;
    use super::NameEntryView;
    use crate::menu_text::colour;
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    /// The grid's columns of five (x of each).
    const GROUPS: [f32; 3] = [684.0, 1041.0, 1398.0];

    impl Draw<'_, '_> {
        /// The name entry's windows by their layer (+0x3e): the face's (3) and the column's (3), the name entry's
        /// own (4), the message (5).
        pub(in super::super) fn name_entry(&mut self, v: &NameEntryView) {
            // 8c3ec0: the ground (8d4170 kind 4) and the face.
            self.cover_from(v.cover, 37.0);
            if let Some((shift, [under, coming])) = v.face {
                // 8d35a0.
                let at = [hx(315.0), hy(263.0), hx(200.0), hy(200.0)];
                self.face_picture(under, at, PLAIN);
                if shift != 0 {
                    let x = (at[0] + (v.face_step * shift / 4096) as f32).trunc();
                    let alpha = ((0x1000 - shift.abs()) >> 5) as u32;
                    self.face_picture(coming, [x, at[1], at[2], at[3]], alpha << 24 | 0x0080_8080);
                }
            }
            self.c.finish();
            self.name_column(v);
            self.name_window(v);
            if let Some(m) = &v.message {
                self.yes_no(m);
            }
            self.c.finish();
        }

        /// 8c4030 with 8c4a90: the column's plates and texts, the chosen one underlined, the hand in it.
        fn name_column(&mut self, v: &NameEntryView) {
            let (x, mut y) = (hx(165.0), hy(496.0));
            let step = hy(420.0) / v.column.len().max(1) as f32;
            for (t, action) in &v.column {
                self.plate(2, [x, y, hx(500.0), hy(60.0)]);
                self.c.finish();
                let w = self.f.width(t, 0.78);
                self.f.text(self.c, t, [(hx(500.0) - w) * 0.5 + x, hy(9.0) + y], colour::WHITE, 0.78);
                if *action == v.chosen {
                    self.shape(
                        200,
                        [hx(100.0) + x, hy(50.0) + y, hx(300.0), hy(8.0)],
                        [0.0, 0.422_851_56, 0.291_015_62, 0.430_664_06],
                        PLAIN,
                        PLAIN,
                    );
                }
                self.c.finish();
                y += step;
            }
            if v.in_column {
                let y = (hy(508.0) + step * v.column_place as f32).trunc();
                self.cmd_hand(hx(265.0).trunc(), y, false);
            }
            self.c.finish();
        }

        /// 8c3d00: its ground and border, the line, the name (8c4770), the grid (8c4550), the hand (8c4b60).
        fn name_window(&mut self, v: &NameEntryView) {
            let at = [hx(610.0), hy(232.0), hx(1100.0), hy(700.0)];
            self.c.gradient_box(at[0], at[1], at[2], at[3], 0x5a57_4a47, 0x5a2b_1d1d);
            self.c.window_border(at[0], at[1], at[2], at[3]);
            self.c.gradient_box(hx(610.0), hy(932.0), hx(1100.0), hy(6.0), 0x4000_0000, 0x4000_0000);
            self.shape(
                -1,
                [hx(617.0), hy(377.0), hx(1086.0), hy(2.0)],
                [1631.0, 567.0, 1829.0, 570.0],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            // 8c4770.
            let (x0, y0) = (hx(790.0).trunc(), hy(280.0).trunc());
            self.plate(2, [hx(790.0), hy(280.0), hx(740.0), hy(60.0)]);
            self.c.finish();
            let off = ((8 - v.name_cells as i32) * v.cell_step / 2) as f32;
            let left = hx(167.0) + x0 + off;
            let mut x = left;
            for c in v.name.iter().take_while(|c| !c.is_empty()) {
                let w = self.f.width(c, 0.78);
                self.f.text(self.c, c, [(hx(42.0) - w) * 0.5 + x, hy(12.0) + y0], colour::WHITE, 0.78);
                x += hx(52.0);
            }
            self.c.finish();
            let y = hy(48.0) + y0;
            let mut x = left;
            for i in 0..v.name_cells {
                let here = v.name.get(i).is_some_and(|c| !c.is_empty());
                let before = i == 0 || v.name.get(i - 1).is_some_and(|c| !c.is_empty());
                let next = (!here && before) || (i + 1 == v.name_cells && here);
                let colour = if !next {
                    Some(0x8000_c6ff)
                } else if v.clock.fract() > 0.5 {
                    Some(0x80e1_f8ff)
                } else {
                    None
                };
                if let Some(c) = colour {
                    self.shaded_box([x, y, hx(42.0), hy(2.0)], c, c);
                }
                x += hx(52.0);
            }
            self.c.finish();
            // 8c4550: three texts a row, a character every 53.
            let shown = v.rows.max(6) as f32;
            for (k, t) in v.grid.iter().enumerate() {
                let mut x = hx(GROUPS[k % 3]);
                let y = hy(420.0) + (k / 3) as f32 * (hy(471.0) / shown);
                let mut at = 0;
                while let Some((c, len)) = super::next_char(&t[at.min(t.len())..]) {
                    let n = c.iter().position(|&b| b == 0).unwrap_or(4);
                    self.f.text(self.c, &c[..n], [x, y], colour::WHITE, 1.0);
                    x += hx(53.0);
                    at += len;
                }
            }
            self.c.finish();
            // 8c4b60.
            if !v.in_column {
                let (row, column) = (v.place / super::ROW, v.place % super::ROW);
                if let Some(&gx) = GROUPS.get((column / 5) as usize) {
                    let x = hx(53.0) * (column % 5) as f32 + hx(gx);
                    let y = row as f32 * (hy(471.0) / shown) + hy(423.0);
                    self.cmd_hand(x, y, false);
                }
            }
            self.c.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// name_txt as the US grid has it: Tidus's default name and the first rows (bytes 0x50 'A' … as the game's).
    fn text(id: u32) -> Vec<u8> {
        match id {
            0x200d => vec![0x63, 0x78, 0x73, 0x84, 0x82],
            0x2018 => vec![0x50, 0x51, 0x52, 0x53, 0x54],
            0x2019 => vec![0x55, 0x56, 0x57, 0x58, 0x59],
            0x201d => vec![0x69, 0x3a, 0x3a, 0x3a, 0x3a],
            _ => vec![0x3a; 5],
        }
    }

    fn entry() -> NameEntry {
        let mut w = NameEntry::open(0, US, &[0u8; 0x7000]);
        w.default_name(&text);
        w
    }

    #[test]
    fn characters_take_their_bytes() {
        assert_eq!(next_char(&[0x50, 0x51]), Some(([0x50, 0, 0, 0], 1)));
        assert_eq!(next_char(&[0x10, 0x20, 0x50]), Some(([0x10, 0x20, 0, 0], 2)));
        assert_eq!(next_char(&[4, 0x10, 0x22]), Some(([4, 0x10, 0x22, 0], 3)));
        assert_eq!(next_char(&[4, 0x40, 0x22]), Some(([4, 0x40, 0, 0], 2)));
        assert_eq!(next_char(&[0]), None);
    }

    /// The place's character goes after the name, the last place again once the name is as long as it may be.
    #[test]
    fn a_character_goes_in_and_out() {
        let mut w = entry();
        assert_eq!(w.length(), 5);
        w.place = 7; // row 0, column 7: the second text's third (0x57).
        w.put(&text);
        assert_eq!(w.name[5][0], 0x57);
        for _ in 0..4 {
            w.put(&text);
        }
        assert_eq!(w.length(), 8);
        assert_eq!(w.name[7][0], 0x57);
        w.take_back(&text);
        assert_eq!(w.length(), 7);
        assert!(!w.is_default(&text));
    }

    /// 8c4e60: the name into the save with its language type and whether it is the default.
    #[test]
    fn the_name_is_kept() {
        let mut save = vec![0u8; 0x7000];
        let mut w = entry();
        w.keep(&mut save, &text);
        let at = crate::field::NAMES;
        assert_eq!(&save[at..at + 6], &[0x63, 0x78, 0x73, 0x84, 0x82, 0]);
        assert_eq!(&save[at + 0x12..at + 0x14], &[US as u8, 1]);
        w.place = 0;
        w.put(&text);
        w.keep(&mut save, &text);
        assert_eq!(save[at + 5], 0x50);
        assert_eq!(save[at + 0x13], 0);
    }
}
