//! The Overdrive screen (menu module 0x15, c5a768: update 8d0460, draw 8d09b0, open 8d0a20, sleep 8d0c70).
//!
//! The character's plate and overdrive gauge with its mode, a bar of View and Set Mode (status_txt 2 / 3; L1 / R1
//! change the character there) and below it one of two lists (8d0d50 / 8d0dd0: two columns, seven rows, the
//! cursor on an entry): View the character's overdrives (the status table's entries of the character; Yuna her
//! aeons), Set Mode the modes learned (record +0x88) in the game's order. A mode chosen becomes the character's
//! (record +0x38). Each character keeps its place in both lists.

use super::widgets::{CommandBar, WindowAsk};
use super::{FULL, PartyList, pad, record_at, sound, u8_at, u32_at};
use crate::battle::menu::MenuPad;

/// The modes in the order Set Mode lists them (DAT c8765c, traced).
const MODE_ORDER: [u8; 20] = [2, 0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];

/// The mode sound.
const MODE_SET: u32 = 0x64;

/// A character record's bytes: its mode, the modes learned.
mod record {
    pub const MODE: usize = 0x38;
    pub const MODES: usize = 0x88;
}

/// The status table's second byte of a character's overdrive name.
const OVERDRIVE_NAME: u8 = 0x48;

/// An entry: kind 1 an overdrive (command), 2 an aeon, 3 a mode; none an empty place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u16,
    pub kind: u8,
}

/// The list (8d0eb0): two columns, the cursor on an entry (the Item Shop's sell list uses it too).
#[derive(Debug, Clone, PartialEq)]
pub struct OdList {
    pub state: u8,
    pub result: i8,
    pub cursor: i16,
    pub count: u16,
    pub top: i16,
    pub next_top: i16,
    pub visible: u16,
    pub scroll: i32,
    /// +0x37: confirm sounds.
    pub sounds: bool,
    /// +0x5c: 1 the View list, 0 Set Mode.
    pub view: bool,
    /// +0x1c: whether each entry may be picked (a refused confirm sounds 3); none: every entry.
    pub pickable: Option<Vec<bool>>,
}

impl OdList {
    pub(super) fn new(view: bool, count: u16) -> OdList {
        OdList {
            state: 0,
            result: -1,
            cursor: 0,
            count,
            top: 0,
            next_top: 0,
            visible: 7,
            scroll: 0,
            sounds: view,
            view,
            pickable: None,
        }
    }

    /// 8d1b70 / 8d1b50: picking again.
    pub(super) fn again(&mut self) {
        self.state = 0;
        self.result = 0;
    }

    /// 8d0e90 → 8d0eb0 (only while picking).
    pub(super) fn update(&mut self, input: &MenuPad, out: &mut Vec<WindowAsk>) {
        if self.result != 0 {
            return;
        }
        let (held, rep) = (input.held, input.repeat);
        let mut trg = input.pressed;
        let play = |out: &mut Vec<WindowAsk>, n| out.push(WindowAsk::Play(n));
        loop {
            let count = i32::from(self.count);
            let row = i32::from(self.cursor) >> 1;
            let rows = (count + 1) >> 1;
            match self.state {
                0 | 1 => {
                    out.push(WindowAsk::Help);
                    self.state = 2;
                    return;
                }
                2 => {
                    if trg & rep == 0 {
                        return;
                    }
                    self.state = 3;
                }
                3 => {
                    if trg & pad::CONFIRM != 0 {
                        if let Some(p) = &self.pickable
                            && !p.get(self.cursor as usize).copied().unwrap_or(false)
                        {
                            play(out, sound::REFUSED);
                            return;
                        }
                        if self.sounds {
                            play(out, sound::MOVE);
                        }
                        self.result += 1;
                        self.state = 0xd;
                        return;
                    }
                    if trg & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.result -= 1;
                        self.state = 0xf;
                        return;
                    }
                    if trg & pad::LEFT != 0 {
                        if self.cursor & 1 == 0 {
                            return;
                        }
                        play(out, sound::MOVE);
                        self.cursor &= !1;
                        out.push(WindowAsk::Help);
                        return;
                    }
                    if trg & pad::RIGHT != 0 {
                        if self.cursor & 1 != 0 {
                            return;
                        }
                        if i32::from(self.cursor) < count - 1 {
                            self.cursor |= 1;
                        } else {
                            if row == 0 {
                                return;
                            }
                            self.cursor -= 1;
                        }
                        play(out, sound::MOVE);
                        out.push(WindowAsk::Help);
                        return;
                    }
                    let (top, vis) = (i32::from(self.top), i32::from(self.visible));
                    if rep & pad::L2 != 0 && held == pad::L2 && row >= 1 {
                        let t = (top - vis).max(0);
                        if t == top {
                            return;
                        }
                        self.next_top = t as i16;
                        play(out, sound::MOVE);
                        self.state = 6;
                    } else if rep & pad::R2 != 0 && held == pad::R2 && row < rows - 1 {
                        let last = rows - vis;
                        let mut t = top + vis;
                        if last <= t {
                            t = last.max(0);
                        }
                        if t == top {
                            return;
                        }
                        self.next_top = t as i16;
                        play(out, sound::MOVE);
                        self.state = 10;
                    } else if rep & pad::UP != 0 && row >= 1 {
                        play(out, sound::MOVE);
                        self.cursor -= 2;
                        out.push(WindowAsk::Help);
                        if top < row {
                            return;
                        }
                        self.state = 4;
                    } else if rep & pad::DOWN != 0 && row < rows - 1 {
                        play(out, sound::MOVE);
                        self.cursor += if i32::from(self.cursor) >= count - 2 { 1 } else { 2 };
                        out.push(WindowAsk::Help);
                        if row + 1 < vis + top {
                            return;
                        }
                        self.state = 8;
                    } else {
                        return;
                    }
                }
                4 | 8 => {
                    self.top += if self.state == 4 { -1 } else { 1 };
                    self.next_top = self.top;
                    self.scroll = if self.state == 4 { 0x1000 } else { -0x1000 };
                    trg = 0;
                    self.state += 1;
                }
                6 | 10 => {
                    self.scroll = if self.state == 6 { 0x1000 } else { -0x1000 };
                    self.state += 1;
                }
                5 | 7 => {
                    self.scroll -= if self.state == 5 { 0x333 } else { 0x111 };
                    if self.scroll > 0 && (self.state == 7 || trg & pad::UP == 0) {
                        return;
                    }
                    self.land(false);
                    out.push(WindowAsk::Help);
                    trg = 0;
                    self.state = 3;
                }
                9 | 11 => {
                    self.scroll += if self.state == 9 { 0x333 } else { 0x111 };
                    if self.scroll < 0 && (self.state == 11 || trg & pad::DOWN == 0) {
                        return;
                    }
                    self.land(true);
                    out.push(WindowAsk::Help);
                    trg = 0;
                    self.state = 3;
                }
                _ => return,
            }
        }
    }

    fn land(&mut self, clamp: bool) {
        self.scroll = 0;
        self.cursor += (self.next_top - self.top) * 2;
        self.top = self.next_top;
        if clamp && self.cursor >= self.count as i16 {
            self.cursor = self.count as i16 - 1;
        }
    }
}

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum OverdriveAsk {
    Play(u32),
    Help(Option<super::HelpRef>),
    End,
}

/// The tables the screen reads.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub menu: &'a super::tables::MenuTables,
    pub battle: &'a crate::battle::BattleTables,
}

impl std::fmt::Debug for Tables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("overdrive::Tables")
    }
}

/// The Overdrive module.
#[derive(Debug, Clone, PartialEq)]
pub struct Overdrive {
    state: u8,
    pub bar: Option<CommandBar>,
    pub view: Option<OdList>,
    pub modes: Option<OdList>,
    bar_line: super::widgets::Underline,
    /// The entries of the list shown (DAT 1597770).
    pub entries: Vec<Option<Entry>>,
    /// Each character's place (top, cursor) in View (186a720 / 186a760) and Set Mode (186a7a0 / 186a7e0).
    view_places: [(i16, i16); 16],
    mode_places: [(i16, i16); 16],
}

/// 8c1bf0: the modes learned.
fn learned_modes(save: &[u8], chr: u8) -> u32 {
    u32_at(save, record_at(chr) + record::MODES)
}

/// 8a9090 (TkMenuSummonEnableMask): Yuna's aeons in the party (her status list); the Magus Sisters (100) as
/// 0xf..0x11.
fn summon_mask(t: Tables, save: &[u8]) -> u32 {
    let mut mask = 0;
    for id in t.menu.list(1, 0) {
        if id == 100 {
            if super::in_party(save, 0xf) {
                mask |= 0x38000;
            }
        } else if super::in_party(save, id as u8) {
            mask |= 1 << (id & 0x1f);
        }
    }
    mask
}

/// 8c2390(0): Yuna's aeons first; then the character's overdrives (status list chr), an empty place for one seen
/// but not learned (none for Tidus, Yuna, Wakka and Auron).
fn view_entries(t: Tables, save: &[u8], chr: u8) -> Vec<Option<Entry>> {
    let mut out = Vec::new();
    if chr == 1 {
        let mask = summon_mask(t, save);
        out.extend((8..0x10u16).filter(|&c| mask & 1 << c != 0).map(|c| Some(Entry { id: c, kind: 2 })));
    }
    let skip_unlearned = matches!(chr, 0 | 1 | 2 | 4);
    for id in t.menu.list(chr, 0) {
        if crate::stats::has_command(save, usize::from(chr), u32::from(id)) {
            out.push(Some(Entry { id, kind: 1 }));
        } else if !skip_unlearned && super::status::command_seen(save, id) {
            out.push(None);
        }
    }
    out
}

/// 8c2390(1): the modes learned, in the game's order.
fn mode_entries(save: &[u8], chr: u8) -> Vec<Option<Entry>> {
    let mask = learned_modes(save, chr);
    MODE_ORDER
        .iter()
        .filter(|&&m| mask & 1 << m != 0)
        .map(|&m| Some(Entry { id: u16::from(m), kind: 3 }))
        .collect()
}

impl Overdrive {
    /// 8d0a20: each character's Set Mode place on its mode; the bar (View / Set Mode) and the View list.
    pub fn open(t: Tables, save: &[u8], party: &PartyList) -> Overdrive {
        let mut mode_places = [(0i16, 0i16); 16];
        for &chr in &party.list {
            let entries = mode_entries(save, chr);
            let mode = u16::from(u8_at(save, record_at(chr) + record::MODE));
            let at = entries.iter().position(|e| e.is_some_and(|e| e.id == mode)).unwrap_or(0) as i32;
            let mut top = 0;
            if at >= 7 {
                top = at / 2 - 3;
                let rows = (entries.len() as i32 + 1) / 2;
                if rows <= at / 2 + 4 {
                    top = (rows - 7).max(0);
                }
            }
            if let Some(p) = mode_places.get_mut(usize::from(chr)) {
                *p = (top as i16, at as i16);
            }
        }
        let mut bar = CommandBar::new(2, crate::ui2d::hd_to_ps2_x(1500.0).trunc() as i16, 0);
        bar.y = crate::ui2d::hd_to_ps2_y(155.0).trunc() as i16;
        bar.h = crate::ui2d::hd_to_ps2_y(54.0).trunc() as i16;
        bar.x = (0x200 - bar.w) / 2;
        bar.choose_at(0);
        let chr = party.at(party.current as i32);
        let entries = view_entries(t, save, chr);
        Overdrive {
            state: 0,
            bar: Some(bar),
            view: Some(OdList::new(true, entries.len() as u16)),
            modes: None,
            entries,
            bar_line: Default::default(),
            view_places: [(0, 0); 16],
            mode_places,
        }
    }

    /// 8d1a20: the help of the entry under the cursor.
    fn help(&self) -> Option<super::HelpRef> {
        let w = self.view.as_ref().or(self.modes.as_ref())?;
        let e = (*self.entries.get(w.cursor.max(0) as usize)?)?;
        match e.kind {
            1 if e.id != 0 => Some(super::HelpRef::CommandHelp(e.id)),
            2 if e.id == 0xf => Some(super::HelpRef::CommandHelp(0x30ff)),
            // (MsGetMenuChrInfo(id, 0) out of battle: ply_rom's first text.)
            2 => Some(super::HelpRef::PlyRom(e.id)),
            3 => Some(super::HelpRef::MenuTextHelp(0x1033 + e.id)),
            _ => None,
        }
    }

    /// The windows: the lists (update group 2) and the bar (1), after the modules.
    pub fn windows_after(
        &mut self,
        input: &MenuPad,
        party: &mut PartyList,
        choosable: usize,
        turn: &mut i8,
        out: &mut Vec<OverdriveAsk>,
    ) {
        let mut asks = Vec::new();
        if let Some(b) = self.bar.as_mut() {
            b.update(input, &|_| true, choosable, &mut asks);
        }
        let bar_help =
            self.bar.as_ref().map(|b| super::HelpRef::StatusTextHelp(2 + b.cursor.clamp(0, 1) as u16));
        for a in asks.drain(..) {
            match a {
                WindowAsk::Play(n) => out.push(OverdriveAsk::Play(n)),
                WindowAsk::Help => out.push(OverdriveAsk::Help(bar_help)),
                WindowAsk::Turn(d) => {
                    if d < 0 {
                        party.current = if party.current == 0 { choosable - 1 } else { party.current - 1 };
                    } else {
                        party.current = if party.current + 1 >= choosable { 0 } else { party.current + 1 };
                    }
                    *turn = d;
                }
            }
        }
        for w in [self.view.as_mut(), self.modes.as_mut()].into_iter().flatten() {
            w.update(input, &mut asks);
        }
        let help = self.help();
        for a in asks {
            match a {
                WindowAsk::Play(n) => out.push(OverdriveAsk::Play(n)),
                WindowAsk::Help => out.push(OverdriveAsk::Help(help)),
                WindowAsk::Turn(_) => {}
            }
        }
        // The line under the chosen entry (8ff260, each frame it is drawn).
        if let Some(b) = &self.bar {
            super::items::bar_line_frame(&mut self.bar_line, b);
        }
    }

    /// The character's list rebuilt at its kept place.
    fn rebuild(&mut self, t: Tables, save: &[u8], chr: u8, view: bool) {
        self.entries = if view { view_entries(t, save, chr) } else { mode_entries(save, chr) };
        let n = self.entries.len() as u16;
        let place = if view { self.view_places } else { self.mode_places }[usize::from(chr) & 0xf];
        let w = if view { self.view.as_mut() } else { self.modes.as_mut() };
        if let Some(w) = w {
            w.count = n;
            w.top = place.0;
            w.next_top = place.0;
            w.cursor = place.1;
        }
    }

    fn keep(&mut self, chr: u8, view: bool) {
        let w = if view { self.view.as_ref() } else { self.modes.as_ref() };
        let Some(w) = w else { return };
        let p = (w.top, w.cursor);
        if view {
            self.view_places[usize::from(chr) & 0xf] = p;
        } else {
            self.mode_places[usize::from(chr) & 0xf] = p;
        }
    }

    /// A frame of the update (8d0460).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        t: Tables,
        save: &mut [u8],
        party: &mut PartyList,
        choosable: usize,
        input: &MenuPad,
        turn: &mut i8,
        out: &mut Vec<OverdriveAsk>,
    ) {
        let (held, rep) = (input.held, input.repeat);
        loop {
            let chr = party.at(party.current as i32);
            match self.state {
                0 | 1 => self.state = 3,
                2 => {
                    if let Some(b) = self.bar.as_mut() {
                        b.again();
                    }
                    self.state = 3;
                }
                3 => {
                    let Some(b) = self.bar.clone() else { return };
                    match b.cursor {
                        0 => {
                            if self.view.is_none() {
                                let mut w = OdList::new(true, 0);
                                w.result = -1;
                                self.view = Some(w);
                            }
                            self.rebuild(t, save, chr, true);
                            self.modes = None;
                        }
                        1 => {
                            if self.modes.is_none() {
                                self.modes = Some(OdList::new(false, 0));
                            }
                            self.rebuild(t, save, chr, false);
                            self.view = None;
                        }
                        _ => {}
                    }
                    if b.result < 1 {
                        if b.result < 0 {
                            self.state = 10;
                            continue;
                        }
                        return;
                    }
                    self.state = if b.cursor == 0 { 8 } else { 4 };
                }
                4 | 5 => {
                    if let Some(w) = self.modes.as_mut() {
                        w.again();
                    }
                    self.state = 6;
                }
                6 => {
                    if let Some(w) = self.modes.clone() {
                        if w.result > 0 {
                            let id = self
                                .entries
                                .get(w.cursor.max(0) as usize)
                                .copied()
                                .flatten()
                                .map_or(0, |e| e.id);
                            // (The game weighs the mode against the modes learned, not the mode set.)
                            if learned_modes(save, chr) == u32::from(id) {
                                out.push(OverdriveAsk::Play(sound::REFUSED));
                            } else {
                                out.push(OverdriveAsk::Play(MODE_SET));
                            }
                            self.entries = mode_entries(save, chr);
                            if let Some(b) = save.get_mut(record_at(chr) + record::MODE) {
                                *b = id as u8;
                            }
                            if let Some(w) = self.modes.as_mut() {
                                w.again();
                            }
                            return;
                        }
                        if w.result < 0 {
                            self.keep(chr, false);
                            self.state = 2;
                            return;
                        }
                    }
                    self.turn_character(t, save, party, choosable, turn, (held, rep), false, out);
                    return;
                }
                7 | 8 => {
                    if let Some(w) = self.view.as_mut() {
                        w.again();
                    }
                    self.state = 9;
                }
                9 => {
                    if let Some(w) = self.view.as_mut()
                        && w.result != 0
                    {
                        let p = (w.top, w.cursor);
                        self.view_places[usize::from(chr) & 0xf] = p;
                        w.result = -1;
                        self.state = 2;
                        return;
                    }
                    self.turn_character(t, save, party, choosable, turn, (held, rep), true, out);
                    return;
                }
                10 | 0xb => self.state += 1,
                0xc => {
                    // (Its sleep lets the bar and the lists go.)
                    self.bar = None;
                    self.view = None;
                    self.modes = None;
                    self.state = 0xd;
                    out.push(OverdriveAsk::End);
                    return;
                }
                _ => return,
            }
        }
    }

    /// L1 / R1 while a list is up: the character changes, its list at its kept place.
    #[allow(clippy::too_many_arguments)]
    fn turn_character(
        &mut self,
        t: Tables,
        save: &[u8],
        party: &mut PartyList,
        choosable: usize,
        turn: &mut i8,
        (held, rep): (u16, u16),
        view: bool,
        out: &mut Vec<OverdriveAsk>,
    ) {
        if choosable < 2 {
            return;
        }
        let back = rep & pad::L1 != 0 && held == pad::L1;
        let on = !back && rep & pad::R1 != 0 && held == pad::R1;
        if !back && !on {
            return;
        }
        let chr = party.at(party.current as i32);
        out.push(OverdriveAsk::Play(sound::BACK));
        self.keep(chr, view);
        if back {
            party.current = if party.current == 0 { choosable - 1 } else { party.current - 1 };
            *turn = -1;
        } else {
            party.current = if party.current + 1 >= choosable { 0 } else { party.current + 1 };
            *turn = 1;
        }
        let chr = party.at(party.current as i32);
        self.rebuild(t, save, chr, view);
        out.push(OverdriveAsk::Help(self.help()));
    }

    pub fn view(&self, t: Tables, party: &PartyList, save: &[u8]) -> OverdriveView {
        let second = super::second_text(save);
        let chr = party.at(party.current as i32);
        let rec = record_at(chr);
        let bt = t.battle;
        let command_name = |id: u16| {
            crate::battle::kernel_record(&bt.command, u32::from(id) & 0xfff)
                .and_then(|k| bt.command.text(&k, if second { 4 } else { 0 }))
                .unwrap_or_default()
                .to_vec()
        };
        let mode_name =
            |m: u16| super::table_text(bt.menu_text.as_ref(), 0x1033 + u32::from(m), false, second);
        let entry = |e: &Option<Entry>| {
            e.map(|e| match e.kind {
                1 => {
                    let r = crate::battle::kernel_record(&bt.command, u32::from(e.id) & 0xfff);
                    let icon = r.and_then(|r| r.bytes.get(0x14).copied()).unwrap_or(0);
                    ListEntry { kind: 1, icon, name: command_name(e.id) }
                }
                // 873b50: the aeon's name in the save, the Magus Sisters' a command's.
                2 if e.id >= 0xf => ListEntry { kind: 2, icon: 0, name: command_name(0x30ff) },
                2 => ListEntry { kind: 2, icon: 0, name: super::character_name(save, e.id as u8) },
                _ => ListEntry { kind: 3, icon: 0, name: mode_name(e.id) },
            })
        };
        let list = self.view.as_ref().or(self.modes.as_ref()).map(|w| OdListView {
            entries: self.entries.iter().map(entry).collect(),
            top: w.top,
            next_top: w.next_top,
            scroll: w.scroll,
            cursor: w.cursor,
            result: w.result,
            view: w.view,
            visible: w.visible,
        });
        let name = t.menu.list(chr, OVERDRIVE_NAME).first().map(|&id| command_name(id)).unwrap_or_default();
        let bar = self.bar.as_ref().and_then(|b| {
            let text = |n: u32| super::table_text(t.menu.status_text.as_ref(), n, false, second);
            super::items::bar_view(b, vec![(text(2), true), (text(3), true)], self.bar_line)
        });
        OverdriveView {
            bar,
            list,
            overdrive_name: name,
            gauge: (i32::from(u8_at(save, rec + 0x39)), i32::from(u8_at(save, rec + 0x3a))),
            mode_name: mode_name(u16::from(u8_at(save, rec + record::MODE))),
            title_at: t
                .menu
                .script
                .as_ref()
                .and_then(|s| s.numbers::<2>("rect_lmojiplt"))
                .map_or((0, 0), |r| (i32::from(r[0]), i32::from(r[1]))),
            chr,
            plate: super::status::player_plate(bt, save, party, chr),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListEntry {
    pub kind: u8,
    pub icon: u8,
    pub name: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OdListView {
    pub entries: Vec<Option<ListEntry>>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub cursor: i16,
    pub result: i8,
    pub view: bool,
    pub visible: u16,
}

/// What the Overdrive screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct OverdriveView {
    pub bar: Option<super::items::BarView>,
    pub list: Option<OdListView>,
    pub overdrive_name: Vec<u8>,
    pub gauge: (i32, i32),
    pub mode_name: Vec<u8>,
    /// rect_lmojiplt: where Set Mode's title goes.
    pub title_at: (i32, i32),
    pub chr: u8,
    pub plate: super::status::PlayerPlate,
}

mod paint {
    use super::super::draw::Draw;
    use super::{FULL, OdListView, OverdriveView};
    use crate::menu_text::colour;
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;

    impl Draw<'_, '_> {
        /// 8d09b0 (the ground, the lines, the character's plate, 8d2270 the gauge and mode), then the list
        /// (group 1) and the bar (group 2).
        pub(in super::super) fn overdrive_screen(&mut self, v: &OverdriveView) {
            self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
            self.rules(5);
            self.c.finish();
            self.player_plate(&v.plate, hx(210.0), hy(231.0));
            // 8d2270.
            self.plate(0xd, [hx(210.0), hy(327.0), hx(1500.0), hy(60.0)]);
            for x in [520.0, 1040.0] {
                self.shape(
                    -1,
                    [hx(x), hy(328.0), hx(444.0), hy(58.0)],
                    [1515.0, 170.0, 1959.0, 228.0],
                    PLAIN,
                    PLAIN,
                );
            }
            self.shape(
                200,
                [hx(1078.0), hy(334.0), hx(394.0), hy(28.0)],
                [0.355_468_75, 0.176_757_81, 0.740_234_4, 0.204_101_56],
                PLAIN,
                PLAIN,
            );
            self.shape(
                -1,
                [hx(569.0), hy(334.0), hx(332.0), hy(32.0)],
                [274.0, 61.0, 606.0, 93.0],
                PLAIN,
                PLAIN,
            );
            self.shape(
                400,
                [hx(603.0), hy(338.0), hx(201.0), hy(24.0)],
                [0.0625, 0.456_054_7, 0.334_960_94, 0.492_187_5],
                PLAIN,
                PLAIN,
            );
            self.bar([hx(602.0), hy(371.0), hx(450.0), hy(8.0)], v.gauge.0, v.gauge.1);
            self.c.finish();
            if v.chr < 8 {
                let w = self.f.width(&v.mode_name, 0.78);
                self.f.text_shadowed(
                    self.c,
                    &v.mode_name,
                    [hx(1550.0) - w * 0.5, hy(344.0)],
                    colour::WHITE,
                    0.78,
                );
            }
            self.c.finish();
            if let Some(l) = &v.list {
                self.od_list(v, l);
            }
            if let Some(b) = &v.bar {
                self.command_bar(b, false);
            }
        }

        /// TkMn2MainStatusPlayerInfo1 (8d16f0): the list's head, then 8d1400 its rows, the scroll bar, the hand.
        fn od_list(&mut self, v: &OverdriveView, l: &OdListView) {
            if l.view {
                let w = self.f.width(&v.overdrive_name, 0.78);
                self.f.text_shadowed(
                    self.c,
                    &v.overdrive_name,
                    [hx(405.0) - w * 0.5, hy(336.0)],
                    colour::WHITE,
                    0.78,
                );
            } else {
                self.titled_plate(0, v.title_at.0 as f32, v.title_at.1 as f32, 0x80);
            }
            self.c.finish();
            let (y, h) = (hy(475.0).trunc() as i32, hy(545.0).trunc() as i32);
            let rows = |d: &mut Self, top: i16, offset: i32, slide: bool| {
                let mut y = hy(403.0) + offset as f32;
                let mut i = i32::from(top) * 2 - 2;
                for _ in 0..9 {
                    for x in [210.0, 970.0] {
                        let yy = if slide { y - ((l.scroll * 0x20) >> 12) as f32 } else { y };
                        d.od_entry(l, hx(x), yy, i);
                        i += 1;
                    }
                    y += hy(77.0);
                }
            };
            if l.top == l.next_top {
                self.c.finish();
                self.c.set_scissor(0.0, y as f32, 512.0, (h - 1) as f32);
                rows(self, l.top, 0, true);
            } else {
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, 0, false);
                self.list_clip(y, h, 2, l.scroll);
                rows(self, l.next_top, (hy(545.0) * l.scroll as f32 * (-1.0 / 4096.0)).trunc() as i32, false);
            }
            self.c.finish();
            self.c.set_window_scissor();
            let rows_total = ((l.entries.len() + 1) >> 1) as u16;
            self.scroll_bar([hx(955.0), hy(480.0), hx(10.0), hy(530.0)], l.top, l.visible, rows_total);
            if l.result >= 0 {
                // 8d15a0 / 8d1bc0: by the overdrives' icons, else centred on the widest word.
                let col = if l.cursor & 1 == 0 { hx(210.0) } else { hx(970.0) };
                let x = if l.entries.iter().flatten().any(|e| e.kind == 1) {
                    hx(140.0) + col
                } else {
                    let wide =
                        l.entries.iter().flatten().map(|e| self.f.width(&e.name, 0.78)).fold(0.0, f32::max);
                    (hx(740.0) - wide) * 0.5 + col - hx(40.0)
                };
                let y = hy(493.0) + hy(77.0) * f32::from((l.cursor >> 1) - l.top);
                self.hand(x, y);
            }
            self.c.finish();
        }

        /// 8d1820: an entry on its plate: an overdrive with its icon, an aeon or a mode centred.
        fn od_entry(&mut self, l: &OdListView, x: f32, y: f32, i: i32) {
            if i < 0 || i >= l.entries.len() as i32 {
                return;
            }
            self.plate(0xe, [x, y, hx(740.0), hy(60.0)]);
            self.c.finish();
            let Some(Some(e)) = l.entries.get(i as usize) else { return };
            if e.kind == 1 {
                self.icon(e.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                self.c.finish();
                self.f.text_shadowed(self.c, &e.name, [x + hx(240.0), y + hy(8.0)], colour::WHITE, 0.78);
            } else {
                let w = self.f.width(&e.name, 0.78);
                self.f.text_shadowed(
                    self.c,
                    &e.name,
                    [(hx(740.0) - w) * 0.5 + x, hy(8.0) + y],
                    colour::WHITE,
                    0.78,
                );
            }
            let _ = FULL;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(w: &mut OdList, bits: u16) -> Vec<WindowAsk> {
        let mut input = MenuPad::default();
        (input.held, input.pressed, input.repeat) = (bits, bits, bits);
        let mut out = Vec::new();
        w.update(&input, &mut out);
        out
    }

    #[test]
    fn modes_come_in_the_games_order() {
        let mut save = vec![0u8; 0x6a00];
        let at = record_at(3) + record::MODES;
        save[at..at + 4].copy_from_slice(&(1u32 << 0 | 1 << 2 | 1 << 5).to_le_bytes());
        let ids: Vec<u16> = mode_entries(&save, 3).into_iter().flatten().map(|e| e.id).collect();
        assert_eq!(ids, [2, 0, 5]);
    }

    #[test]
    fn the_cursor_keeps_to_the_entries() {
        let mut w = OdList::new(true, 5);
        w.result = 0;
        press(&mut w, 0);
        // Right, then down twice: the last row has one entry, the cursor goes to it.
        press(&mut w, pad::RIGHT);
        assert_eq!(w.cursor, 1);
        press(&mut w, pad::DOWN);
        assert_eq!(w.cursor, 3);
        press(&mut w, pad::DOWN);
        assert_eq!(w.cursor, 4);
        // Right on a lone last entry goes to the one above it.
        press(&mut w, pad::RIGHT);
        assert_eq!(w.cursor, 3);
        press(&mut w, pad::CONFIRM);
        assert_eq!(w.result, 1);
    }
}
