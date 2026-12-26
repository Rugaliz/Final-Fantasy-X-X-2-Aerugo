//! The Aeons screen (menu module 7: update 8cc330, draw 8f5c10, open 8cc1b0, sleep 8cc300).
//!
//! A bar of up to three commands (summon_txt 0–2: always the first; the second with key item 0xa01e or 0xa022;
//! the third with 0xa01f), shown only when there are two or more, starts chosen on its first; the aeon window
//! (8cd1b0) is the one that takes the pad: up / down or L1 / R1 change the aeon, confirm opens the command the bar
//! is on, cancel goes to the bar (or leaves with one command). The commands: the aeon's status (8cd140: its pages
//! one after another), its abilities to learn with items (8ced30: the list 8c2390 mode 3 makes of sum_grow), and its
//! attributes to raise with items (8ceda0: ten rows of c5a608). A choice asks first (8e33a0's yes / no) and then
//! says what happened.

use aerugo_formats::KernelTable;

use super::equip::YesNo;
use super::status::Face;
use super::widgets::{CommandBar, FileList, Underline, WindowAsk};
use super::{FULL, HelpRef, pad, record_at, sound, u8_at, u32_at};

/// The key items that open the commands (Summoner's Soul and Aeon's Soul, the third's).
const LEARN_KEYS: [u16; 2] = [0xa01e, 0xa022];
const RAISE_KEY: u16 = 0xa01f;
/// Every aeon may learn what the table allows only one (8c2390 mode 3: without it, a row's aeon mask decides).
const ALL_AEONS_KEY: u16 = 0xa022;

/// The module's sounds.
mod play {
    pub const LEARNED: u32 = 0x66;
    pub const RAISED: u32 = 0x67;
}

/// summon_txt's texts the module shows.
mod text {
    pub const YES: u32 = 0xb;
    pub const NO: u32 = 0xc;
    pub const LEARN_ASK: u32 = 10;
    pub const LEARNED: u32 = 0xd;
    pub const RAISE_ASK: u32 = 0xe;
    pub const RAISED: u32 = 0xf;
    pub const TOO_FEW: u32 = 6;
    pub const NOT_THIS_AEON: u32 = 7;
    pub const LEARNT_ALREADY: u32 = 8;
    pub const AT_MOST: u32 = 9;
}

/// The learnable list's kinds (8c2390 mode 3).
pub mod kind {
    pub const LEARNABLE: u8 = 4;
    pub const LEARNT: u8 = 5;
    pub const NOT_THIS_AEON: u8 = 6;
    pub const TOO_FEW: u8 = 7;
}

/// The attributes (c5a608, 0x1c a row): its texts (summon_txt +4, status_txt +8), the record's value now (+0xc)
/// and its base (+0xe), the value's size (+0x10), the most (+0x14), the items one raise takes (+0x18).
#[derive(Debug)]
pub struct Attribute {
    pub name: u32,
    pub status_text: u32,
    pub now: usize,
    pub base: usize,
    pub size: u8,
    pub most: u32,
    pub cost: fn(u8, u32) -> i32,
}

/// a5c7b0: trunc(√v · 0.25 + 16) (at least 1).
fn hp_cost(_: u8, v: u32) -> i32 {
    ((f64::from(v)).sqrt() * 0.25 + 16.0).trunc().max(1.0) as i32
}

/// a5c8d0: trunc(√v · 2 / 3 + 10) (at least 1).
fn mp_cost(_: u8, v: u32) -> i32 {
    ((f64::from(v)).sqrt() * 2.0 / 3.0 + 10.0).trunc().max(1.0) as i32
}

/// a5c660 and the others: the value's half for the aeons (8–0x11; at least 1), else 100.
fn stat_cost(aeon: u8, v: u32) -> i32 {
    match aeon {
        8..=0x11 => (v as i32 / 2).max(1),
        _ => {
            log::error!("GAP: an attribute's cost asked for character {aeon} (not an aeon)");
            100
        }
    }
}

pub const ATTRIBUTES: [Attribute; 10] = [
    Attribute { name: 0x10, status_text: 0, now: 0x24, base: 0x4, size: 4, most: 99_999, cost: hp_cost },
    Attribute { name: 0x11, status_text: 1, now: 0x28, base: 0x8, size: 4, most: 9_999, cost: mp_cost },
    Attribute { name: 0x12, status_text: 7, now: 0x2f, base: 0xc, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x13, status_text: 8, now: 0x30, base: 0xd, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x14, status_text: 9, now: 0x31, base: 0xe, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x15, status_text: 0xa, now: 0x32, base: 0xf, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x16, status_text: 0xb, now: 0x33, base: 0x10, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x17, status_text: 0xc, now: 0x34, base: 0x11, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x18, status_text: 0xd, now: 0x35, base: 0x12, size: 1, most: 0xff, cost: stat_cost },
    Attribute { name: 0x19, status_text: 0xe, now: 0x36, base: 0x13, size: 1, most: 0xff, cost: stat_cost },
];

/// 8ceca0: a record's value (`now`) or base.
fn value(save: &[u8], aeon: u8, a: &Attribute, now: bool) -> u32 {
    let at = record_at(aeon) + if now { a.now } else { a.base };
    if a.size == 4 { u32_at(save, at) } else { u32::from(u8_at(save, at)) }
}

/// 8cee70.
fn set_value(save: &mut [u8], aeon: u8, a: &Attribute, now: bool, v: u32) {
    let at = record_at(aeon) + if now { a.now } else { a.base };
    if a.size == 4 {
        if let Some(b) = save.get_mut(at..at + 4) {
            b.copy_from_slice(&v.to_le_bytes());
        }
    } else if let Some(b) = save.get_mut(at) {
        *b = v as u8;
    }
}

/// The aeons the menu lists (8a9090: TkMenuGetCommandMax(·, 5, 1, 0), its 5 only a flag): status table list 1 /
/// 0 in order, each that is in the party; the entry 100
/// stands for the Magus Sisters (0xf–0x11, all three with 0xf). Which one the menu is on (1841c54).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AeonList {
    pub list: Vec<u8>,
    pub current: usize,
}

impl AeonList {
    pub fn read(menu: &super::tables::MenuTables, save: &[u8]) -> AeonList {
        let joined = |c: u8| u8_at(save, record_at(c) + super::record::PARTY_FLAGS) & 1 != 0;
        let mut list = Vec::new();
        for id in menu.list(1, 0) {
            if id == 100 {
                if joined(0xf) {
                    list.extend([0xf, 0x10, 0x11]);
                }
            } else if joined(id as u8) {
                list.push(id as u8);
            }
        }
        AeonList { list, current: 0 }
    }

    /// TkMenuGetCurrentSummon (0xff with none).
    pub fn current(&self) -> u8 {
        self.list.get(self.current).copied().unwrap_or(0xff)
    }

    /// TkMenuGetSummonFromIndex: the aeon of a row (the first before, the last past the end).
    pub fn at(&self, i: i32) -> u8 {
        let last = self.list.len().saturating_sub(1);
        let i = if i < 0 { 0 } else { (i as usize).min(last) };
        self.list.get(i).copied().unwrap_or(0xff)
    }

    /// TkMenuSetNextSummon: a row back (the turn −1).
    pub fn next(&mut self, turn: &mut i8) {
        *turn = -1;
        self.current = if self.current == 0 { self.list.len().saturating_sub(1) } else { self.current - 1 };
    }

    /// TkMenuSetPrevSummon: a row on (the turn 1).
    pub fn previous(&mut self, turn: &mut i8) {
        *turn = 1;
        self.current = if self.current + 1 >= self.list.len() { 0 } else { self.current + 1 };
    }
}

/// An entry of the learnable list (1597770 by 8c2390 mode 3): the command, its kind, its row of sum_grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Learnable {
    pub command: u16,
    pub kind: u8,
    pub row: u8,
}

/// sum_grow's rows (8 bytes: +0 the aeons' mask, +2 the command, +4 the item, +6 how many; the learning rows come
/// first, while +7 is 0 (8c1910), then the ten attributes' (+4 the item, +6 how much one raise gives)).
fn grow_rows(t: &KernelTable) -> Vec<&[u8]> {
    t.records().map(|r| r.bytes).collect()
}

fn learning_rows(t: &KernelTable) -> usize {
    grow_rows(t).iter().take_while(|r| r.get(7).copied() == Some(0)).count()
}

fn u16_of(r: &[u8], at: usize) -> u16 {
    r.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// 8c2390 mode 3: the aeon's learnable list (at least one entry, a blank one when none).
pub fn learnable(t: &KernelTable, save: &[u8], aeon: u8) -> Vec<Learnable> {
    let every = crate::items::has_key_item(save, ALL_AEONS_KEY);
    let mut out = Vec::new();
    for (i, r) in grow_rows(t).into_iter().take(learning_rows(t)).enumerate() {
        let command = u16_of(r, 2);
        let row = i as u8;
        if crate::stats::has_command(save, usize::from(aeon), u32::from(command)) {
            out.push(Learnable { command, kind: kind::LEARNT, row });
            continue;
        }
        let held = crate::items::item_count(save, u16_of(r, 4));
        if held == 0 {
            continue;
        }
        let kind = if held < r[6] {
            kind::TOO_FEW
        } else if r[0] & (1u8.wrapping_shl(u32::from(aeon.wrapping_sub(8)) & 0x1f)) == 0 && !every {
            kind::NOT_THIS_AEON
        } else {
            kind::LEARNABLE
        };
        out.push(Learnable { command, kind, row });
    }
    if out.is_empty() {
        out.push(Learnable::default());
    }
    out
}

/// 8cecf0: an attribute's row of sum_grow (after the learning rows): its item and how much a raise gives.
fn growth(t: &KernelTable, attribute: usize) -> Option<(u16, u8)> {
    let r = *grow_rows(t).get(learning_rows(t) + attribute)?;
    Some((u16_of(r, 4), r[6]))
}

/// 8cd320: what raising an attribute takes now (its item, how many) and whether it can be raised (below the most).
pub fn raise_cost(t: &KernelTable, save: &[u8], aeon: u8, attribute: usize) -> (Option<u16>, i32, bool) {
    let (Some(a), Some((item, _))) = (ATTRIBUTES.get(attribute), growth(t, attribute)) else {
        return (None, 0, false);
    };
    let v = value(save, aeon, a, true);
    if v < a.most { (Some(item), (a.cost)(aeon, v).clamp(1, 99), true) } else { (Some(item), 0, false) }
}

/// QuickRecoverUseItem (8cd240): the items one raise takes used, the base raised by the row's amount (at most the
/// most).
fn raise(t: &KernelTable, save: &mut [u8], aeon: u8, attribute: usize) {
    let (Some(a), Some((item, amount))) = (ATTRIBUTES.get(attribute), growth(t, attribute)) else { return };
    let now = value(save, aeon, a, true);
    let n = (a.cost)(aeon, now).clamp(1, 99);
    crate::items::add_item(save, item, -n);
    let base = (value(save, aeon, a, false) + u32::from(amount)).min(a.most);
    set_value(save, aeon, a, false, base);
}

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AeonsAsk {
    Play(u32),
    Help(Option<HelpRef>),
    /// 8c3070: the aeon's stats again (MsSetSaveParam, its HP and MP kept below their most).
    Recompute(u8),
    OpenPage(u8),
    ClosePage(u8),
    End,
}

/// The aeon window (186a5a0: update 8cced0, draw 8cebe0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub state: u8,
    /// +0x45: 1 chosen, −2 cancelled.
    pub result: i8,
    /// +0x52 / +0x54: its way in and its step.
    pub way: i32,
    pub step: i32,
}

/// The status window (186a5a4: update 8ccb60, draw 8cd080).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusWindow {
    pub state: u8,
    pub result: i8,
}

/// The message under a choice (8e33a0): the yes / no window with summon_txt texts and their variables.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub window: YesNo,
    pub choices: bool,
    pub vars: Vec<Var>,
}

/// A text variable (8c2c60(slot, kind, value)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Var {
    /// 0x13: a character's name.
    Name(u8),
    /// 0x35: a command's name.
    Command(u16),
    /// 0: a status_txt text.
    StatusText(u32),
    /// 1: a number.
    Number(i32),
}

/// The module.
#[derive(Debug, Clone, PartialEq)]
pub struct Aeons {
    state: u8,
    /// The bar's entries (186a5b0: 0 status, 1 learn, 2 raise) and the bar (023cc128: two or more).
    pub kinds: Vec<u8>,
    pub bar: Option<CommandBar>,
    pub pick: Option<Pick>,
    pub status: Option<StatusWindow>,
    pub learn: Option<FileList>,
    pub attributes: Option<FileList>,
    pub message: Option<Message>,
    pub learnable: Vec<Learnable>,
    /// 186a600: the attributes that can be raised now; 186a604: those whose items are enough.
    pub raisable: u32,
    pub affordable: u32,
    pub face: Face,
    /// The stats' cover (186aa00) and its step (186a9fc).
    pub cover: i32,
    cover_step: i32,
    /// The bar's underline.
    pub bar_line: Underline,
}

/// The tables the module reads.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub menu: &'a super::tables::MenuTables,
    pub battle: &'a crate::battle::BattleTables,
}

impl std::fmt::Debug for Tables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("aeons::Tables")
    }
}

impl Aeons {
    /// 8cc1b0.
    pub fn open(save: &[u8], aeons: &AeonList) -> Aeons {
        let mut kinds = vec![0];
        if LEARN_KEYS.iter().any(|&k| crate::items::has_key_item(save, k)) {
            kinds.push(1);
        }
        if crate::items::has_key_item(save, RAISE_KEY) {
            kinds.push(2);
        }
        let bar = (kinds.len() > 1).then(|| {
            // 8e4930 at (210, 155) 1500 × 54 (turns 1: the aeons'), centred (8e4ab0), chosen on its first (8e3b80).
            let mut b =
                CommandBar::new(kinds.len() as u16, crate::ui2d::hd_to_ps2_x(1500.0).trunc() as i16, 1);
            b.y = crate::ui2d::hd_to_ps2_y(155.0).trunc() as i16;
            b.h = crate::ui2d::hd_to_ps2_y(54.0).trunc() as i16;
            b.x = (0x200 - b.w) / 2;
            b.choose_at(0);
            b
        });
        let c = aeons.current;
        Aeons {
            state: 0,
            kinds,
            bar,
            pick: None,
            status: None,
            learn: None,
            attributes: None,
            message: None,
            learnable: Vec::new(),
            raisable: 0,
            affordable: 0,
            face: Face { shift: 0, under: c, coming: c, last: c },
            cover: 0,
            cover_step: 0,
            bar_line: Underline::default(),
        }
    }

    /// The bar's entry kind now (186a5b0[bar +0x48]; 0 without a bar).
    fn kind(&self) -> u8 {
        self.bar.as_ref().and_then(|b| self.kinds.get(b.cursor.max(0) as usize).copied()).unwrap_or(0)
    }

    /// MsSetWeaponName: the stats' cover off.
    fn cover_off(&mut self) {
        self.cover = 0;
        self.cover_step = 0;
    }

    /// 8cd3b0.
    fn refresh_raisable(&mut self, t: &KernelTable, save: &[u8], aeon: u8) {
        self.raisable = 0;
        self.affordable = 0;
        for k in 0..ATTRIBUTES.len() {
            let (item, n, can) = raise_cost(t, save, aeon, k);
            let held = item.map_or(0, |i| i32::from(crate::items::item_count(save, i)));
            if n <= held {
                self.affordable |= 1 << k;
                if can {
                    self.raisable |= 1 << k;
                }
            }
        }
    }

    fn message(&mut self, text: u32, choices: bool, vars: Vec<Var>, lower_sound: bool) {
        let mut w = YesNo::new(text);
        w.sounds = lower_sound;
        self.message = Some(Message { window: w, choices, vars });
    }

    /// The windows' updates in the menu's order (the bar, the aeon window, the status window, the lists, the
    /// message), before the module's.
    pub fn windows(
        &mut self,
        t: Tables,
        save: &[u8],
        aeons: &mut AeonList,
        input: &super::MenuPad,
        turn: &mut i8,
        out: &mut Vec<AeonsAsk>,
    ) {
        let mut asks = Vec::new();
        if let Some(b) = self.bar.as_mut() {
            b.update(input, &|_| true, aeons.list.len(), &mut asks);
            super::items::bar_line_frame(&mut self.bar_line, b);
        }
        self.pick_update(aeons, input, turn, out);
        self.status_update(aeons, input, turn, out);
        if let Some(w) = self.learn.as_mut() {
            w.update(input, &mut asks);
            self.cover = (self.cover + self.cover_step).clamp(0, FULL);
            if w.result == 0 {
                // 8d1a20: the command's help (none for the blank entry).
                let e = self.learnable.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
                out.push(AeonsAsk::Help((e.command != 0).then_some(HelpRef::CommandHelp(e.command))));
            }
        }
        if let Some(w) = self.attributes.as_mut() {
            w.update(input, &mut asks);
            if w.result == 0
                && let Some(a) = ATTRIBUTES.get(w.cursor.max(0) as usize)
            {
                out.push(AeonsAsk::Help(Some(HelpRef::SummonTextHelp(a.name as u16))));
            }
        }
        if let Some(m) = self.message.as_mut() {
            if m.choices {
                m.window.update(input, &mut asks);
            } else {
                // 8e2e20 state 2: the message alone, any button.
                match m.window.state {
                    0 => {
                        m.window.result = 0;
                        m.window.state = 2;
                    }
                    2 if input.pressed != 0 => {
                        asks.push(WindowAsk::Play(sound::MOVE));
                        m.window.state = 4;
                    }
                    4 => {
                        m.window.result = 1;
                        m.window.chosen = m.window.cursor;
                        m.window.state = 5;
                    }
                    _ => {}
                }
            }
        }
        let _ = (t, save);
        for a in asks {
            match a {
                WindowAsk::Play(n) => out.push(AeonsAsk::Play(n)),
                // (L1 TkMenuSetNextSummon, R1 TkMenuSetPrevSummon: the bar's.)
                WindowAsk::Turn(-1) => aeons.next(turn),
                WindowAsk::Turn(_) => aeons.previous(turn),
                WindowAsk::Help => {}
            }
        }
    }

    /// 8cced0.
    fn pick_update(
        &mut self,
        aeons: &mut AeonList,
        input: &super::MenuPad,
        turn: &mut i8,
        out: &mut Vec<AeonsAsk>,
    ) {
        let kind = self.kind();
        if self.pick.is_some() {
            self.face.step(aeons.current, *turn);
        }
        let Some(p) = self.pick.as_mut() else { return };
        let (held, rep, trg) = (input.held, input.repeat, input.pressed);
        p.way = (p.way + p.step).clamp(0, FULL);
        match p.state {
            0 => {
                p.step = 0x155;
                // (State 1's wait falls through to 2 as the code stands: the next frame is 3.)
                p.state = 3;
            }
            1 | 2 => p.state = 3,
            3 => {
                if trg & pad::CONFIRM != 0 {
                    // 8ccad0: learning only for the aeons below 0xe.
                    if kind == 1 && aeons.current() >= 0xe {
                        out.push(AeonsAsk::Play(sound::REFUSED));
                    } else {
                        p.state = 4;
                    }
                } else if trg & pad::CANCEL != 0 {
                    p.state = 6;
                } else if aeons.list.len() > 1 {
                    if rep & pad::UP != 0 || (rep & pad::L1 != 0 && held == pad::L1) {
                        out.push(AeonsAsk::Play(sound::MOVE));
                        aeons.next(turn);
                    } else if rep & pad::DOWN != 0 || (rep & pad::R1 != 0 && held == pad::R1) {
                        out.push(AeonsAsk::Play(sound::MOVE));
                        aeons.previous(turn);
                    }
                }
            }
            4 => {
                p.result = 1;
                p.step = -0x155;
                p.state = 5;
            }
            6 => {
                p.result = -2;
                p.step = -0x155;
                p.state = 7;
            }
            _ => {}
        }
    }

    /// 8ccb60: the status window's pages.
    fn status_update(
        &mut self,
        aeons: &mut AeonList,
        input: &super::MenuPad,
        turn: &mut i8,
        out: &mut Vec<AeonsAsk>,
    ) {
        self.cover = (self.cover + self.cover_step).clamp(0, FULL);
        if self.status.is_some() {
            self.face.step(aeons.current, *turn);
        }
        let Some(s) = self.status.as_mut() else { return };
        let (held, rep, trg) = (input.held, input.repeat, input.pressed);
        let aeon = aeons.current();
        let pages: [(u8, u8); 4] = [(7, 1), (9, 2), (0xb, 3), (0xd, 4)];
        match s.state {
            0..=2 => s.state = 4,
            3 => {
                self.cover_step = -0x155;
                s.state = 4;
            }
            4 => {
                if !(0xe..=0x11).contains(&aeon) && trg & pad::CONFIRM != 0 {
                    out.push(AeonsAsk::Play(sound::MOVE));
                    s.state = 7;
                    return;
                }
                if trg & pad::CANCEL != 0 {
                    out.push(AeonsAsk::Play(sound::BACK));
                    s.state = 0xf;
                }
                if aeons.list.len() > 1 {
                    if rep & pad::L1 != 0 && held == pad::L1 {
                        out.push(AeonsAsk::Play(sound::BACK));
                        aeons.next(turn);
                    } else if rep & pad::R1 != 0 && held == pad::R1 {
                        out.push(AeonsAsk::Play(sound::BACK));
                        aeons.previous(turn);
                    }
                }
            }
            5 => s.state = 6,
            n @ (7 | 9 | 0xb | 0xd) => {
                if n == 7 {
                    self.cover_step = 0x155;
                }
                let page = pages.iter().find(|p| p.0 == n).map_or(1, |p| p.1);
                out.push(AeonsAsk::OpenPage(page));
                s.state = n + 1;
            }
            n @ (8 | 10 | 0xc | 0xe) => {
                let page = (n - 6) / 2;
                if trg & pad::CONFIRM != 0 {
                    out.push(AeonsAsk::Play(sound::MOVE));
                    out.push(AeonsAsk::ClosePage(page));
                    s.state = if n == 0xe { 3 } else { n + 1 };
                } else if trg & pad::CANCEL != 0 {
                    out.push(AeonsAsk::Play(sound::BACK));
                    out.push(AeonsAsk::ClosePage(page));
                    s.state = 3;
                }
            }
            0xf => {
                s.result = -1;
                s.state = 0x10;
            }
            _ => {}
        }
    }

    /// 8cc330.
    pub fn update(&mut self, t: Tables, save: &mut [u8], aeons: &mut AeonList, out: &mut Vec<AeonsAsk>) {
        let Some(grow) = t.menu.sum_grow.as_ref() else {
            log::error!("GAP: sum_grow did not read: the Aeons screen leaves");
            out.push(AeonsAsk::End);
            return;
        };
        loop {
            match self.state {
                0 => {
                    self.state = 1;
                    return;
                }
                1 => {
                    self.state = 9;
                    return;
                }
                3 => {
                    // 8e49d0: the bar chooses again.
                    if let Some(b) = self.bar.as_mut() {
                        b.again();
                    }
                    self.state = 4;
                    return;
                }
                4 => {
                    self.state = 5;
                    return;
                }
                5 => {
                    self.state = 6;
                    return;
                }
                6 => {
                    let r = self.bar.as_ref().map_or(0, |b| b.result);
                    if r < 0 {
                        self.state = 0x22;
                    } else if r != 0 {
                        self.state = 10;
                    }
                    return;
                }
                9 => {
                    // 8cd1b0.
                    self.pick = Some(Pick { state: 0, result: 0, way: 0, step: 0x155 });
                    self.state = 0xb;
                    return;
                }
                10 => {
                    // 8cd1f0: the aeon window again.
                    if let Some(p) = self.pick.as_mut() {
                        p.result = 0;
                        p.state = if self.kinds.len() < 2 { 0 } else { 2 };
                    }
                    self.cover_off();
                    self.state = 0xb;
                    return;
                }
                0xb => {
                    self.state = 0xc;
                    return;
                }
                0xc => {
                    self.state = 0xd;
                    return;
                }
                0xd => {
                    let r = self.pick.as_ref().map_or(0, |p| p.result);
                    if r < 0 {
                        out.push(AeonsAsk::Play(sound::BACK));
                        self.state = if self.kinds.len() < 2 { 0x22 } else { 3 };
                        return;
                    }
                    if r < 1 {
                        return;
                    }
                    match self.kind() {
                        0 => {
                            out.push(AeonsAsk::Play(sound::MOVE));
                            self.pick = None;
                            self.state = 0xe;
                        }
                        1 => {
                            if aeons.current() > 0xd {
                                out.push(AeonsAsk::Play(sound::REFUSED));
                                return;
                            }
                            out.push(AeonsAsk::Play(sound::MOVE));
                            self.pick = None;
                            self.state = 0x10;
                        }
                        2 => {
                            out.push(AeonsAsk::Play(sound::MOVE));
                            self.pick = None;
                            self.state = 0x18;
                        }
                        _ => return,
                    }
                }
                0xe => {
                    // 8cd140.
                    self.status = Some(StatusWindow { state: 0, result: 0 });
                    self.face =
                        Face { shift: 0, under: aeons.current, coming: aeons.current, last: aeons.current };
                    self.cover_off();
                    self.state = 0xf;
                    return;
                }
                0xf => {
                    if self.status.as_ref().is_none_or(|s| s.result >= 0) {
                        return;
                    }
                    // 8ccb10.
                    self.cover_off();
                    self.status = None;
                    self.state = 9;
                    continue;
                }
                0x10 | 0x11 => {
                    if self.state == 0x10 {
                        // 8ced30 (its set-up 8cd2e0 makes the list).
                        self.learnable = learnable(grow, save, aeons.current());
                        let mut w = FileList::new(self.learnable.len() as u16, 9, 1);
                        w.state = 0;
                        self.learn = Some(w);
                        self.cover_off();
                    } else if let Some(w) = self.learn.as_mut() {
                        // TkMenuRestartSelFileWindow.
                        w.result = 0;
                        w.state = 1;
                    }
                    self.state = 0x12;
                    return;
                }
                0x12 => {
                    let Some(w) = self.learn.as_ref() else { return };
                    if w.result < 0 {
                        // 8cd430.
                        self.learn = None;
                        self.state = 9;
                        continue;
                    }
                    if w.result == 0 {
                        return;
                    }
                    self.cover_off();
                    self.state = 0x13;
                    continue;
                }
                0x13 => {
                    let Some(w) = self.learn.as_ref() else { return };
                    let e = self.learnable.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
                    let aeon = aeons.current();
                    let vars = vec![Var::Name(aeon), Var::Command(e.command)];
                    if e.kind == kind::LEARNABLE {
                        self.message(text::LEARN_ASK, true, vars, false);
                        out.push(AeonsAsk::Play(sound::MOVE));
                        self.state = 0x15;
                    } else {
                        let text = match e.kind {
                            kind::LEARNT => text::LEARNT_ALREADY,
                            kind::TOO_FEW => text::TOO_FEW,
                            _ => text::NOT_THIS_AEON,
                        };
                        self.message(text, false, vars, true);
                        out.push(AeonsAsk::Play(sound::REFUSED));
                        self.state = 0x14;
                    }
                    return;
                }
                0x14 | 0x17 => {
                    if self.message.as_ref().is_some_and(|m| m.window.result != 0) {
                        self.message = None;
                        self.state = 0x11;
                        continue;
                    }
                    return;
                }
                0x15 => {
                    let Some(m) = self.message.as_ref() else { return };
                    if m.window.result < 0 {
                        self.message = None;
                        self.state = 0x11;
                        continue;
                    }
                    if m.window.result == 0 {
                        return;
                    }
                    let yes = m.window.chosen == 0;
                    self.message = None;
                    if !yes {
                        out.push(AeonsAsk::Play(sound::MOVE));
                        self.state = 0x11;
                        return;
                    }
                    let Some(w) = self.learn.as_ref() else { return };
                    let e = self.learnable.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
                    let aeon = aeons.current();
                    crate::stats::set_command(save, usize::from(aeon), u32::from(e.command), true);
                    if let Some(r) = grow_rows(grow).get(usize::from(e.row)) {
                        crate::items::add_item(save, u16_of(r, 4), -i32::from(r[6]));
                    }
                    out.push(AeonsAsk::Play(play::LEARNED));
                    self.learnable = learnable(grow, save, aeon);
                    if let Some(w) = self.learn.as_mut() {
                        w.rows = self.learnable.len() as u16;
                    }
                    self.message(text::LEARNED, false, vec![Var::Name(aeon), Var::Command(e.command)], true);
                    self.state = 0x17;
                    return;
                }
                0x18 | 0x19 => {
                    if self.state == 0x18 {
                        // 8ceda0.
                        let mut w = FileList::new(10, 9, 1);
                        w.state = 0;
                        self.attributes = Some(w);
                        self.cover_off();
                        self.refresh_raisable(grow, save, aeons.current());
                    } else if let Some(w) = self.attributes.as_mut() {
                        w.result = 0;
                        w.state = 1;
                    }
                    self.state = 0x1a;
                    return;
                }
                0x1a => {
                    let Some(w) = self.attributes.as_ref() else { return };
                    if w.result < 0 {
                        // 8cd440.
                        self.attributes = None;
                        self.state = 9;
                        continue;
                    }
                    if w.result != 0 {
                        self.state = 0x1b;
                    }
                    return;
                }
                0x1b | 0x1e => {
                    let Some(w) = self.attributes.as_ref() else { return };
                    let row = w.cursor.max(0) as usize;
                    let aeon = aeons.current();
                    let Some(a) = ATTRIBUTES.get(row) else { return };
                    let amount = growth(grow, row).map_or(0, |g| g.1);
                    let vars =
                        vec![Var::Name(aeon), Var::StatusText(a.status_text), Var::Number(i32::from(amount))];
                    if self.state == 0x1e {
                        self.message(text::RAISED, false, vars, true);
                        if let Some(m) = self.message.as_mut() {
                            m.window.sounds = true;
                        }
                        self.state = 0x1f;
                        return;
                    }
                    let bit = 1 << row;
                    if self.raisable & bit != 0 {
                        self.message(text::RAISE_ASK, true, vars, false);
                        out.push(AeonsAsk::Play(sound::MOVE));
                        self.state = 0x1d;
                    } else {
                        let text = if self.affordable & bit == 0 { text::TOO_FEW } else { text::AT_MOST };
                        self.message(text, false, vars, true);
                        out.push(AeonsAsk::Play(sound::REFUSED));
                        self.state = 0x1c;
                    }
                    return;
                }
                0x1c | 0x1f => {
                    if self.message.as_ref().is_some_and(|m| m.window.result != 0) {
                        self.message = None;
                        self.state = 0x19;
                        continue;
                    }
                    return;
                }
                0x1d => {
                    let Some(m) = self.message.as_ref() else { return };
                    if m.window.result < 0 {
                        self.message = None;
                        self.state = 0x19;
                        continue;
                    }
                    if m.window.result == 0 {
                        return;
                    }
                    let yes = m.window.chosen == 0;
                    self.message = None;
                    if !yes {
                        out.push(AeonsAsk::Play(sound::MOVE));
                        self.state = 0x19;
                        return;
                    }
                    let row = self.attributes.as_ref().map_or(0, |w| w.cursor.max(0) as usize);
                    let aeon = aeons.current();
                    raise(grow, save, aeon, row);
                    out.push(AeonsAsk::Recompute(aeon));
                    out.push(AeonsAsk::Play(play::RAISED));
                    self.refresh_raisable(grow, save, aeon);
                    self.state = 0x1e;
                    continue;
                }
                0x20 => {
                    self.state = 0x21;
                    return;
                }
                0x22 => {
                    self.state = 0x23;
                    return;
                }
                0x23 => {
                    self.state = 0x24;
                    return;
                }
                0x24 => {
                    // 8aad70(7), 8aa100(1): the module closed, the top menu woken; its sleep (8cc300) closes the bar
                    // and the aeon window.
                    self.bar = None;
                    self.pick = None;
                    out.push(AeonsAsk::End);
                    self.state = 0x25;
                    return;
                }
                _ => return,
            }
        }
    }
}

/// An aeon's plate in the aeon window (8ceb00).
#[derive(Debug, Clone, PartialEq)]
pub struct AeonPlate {
    pub name: Vec<u8>,
    /// 8a99f0's colour (0, 1 or 2) and whether the plate shows its HP and MP (HP above 0).
    pub colour: u8,
    pub alive: bool,
    pub hp: (i32, i32),
    pub mp: (i32, i32),
    /// The battles fought (+0x3d) and its plate's words (status_txt 0x18 / 0x19).
    pub battles: Vec<u8>,
    pub battles_label: Vec<u8>,
    pub learned_label: Vec<u8>,
}

/// The aeon window as shown (8cebe0).
#[derive(Debug, Clone, PartialEq)]
pub struct PickView {
    pub face_cells: [(bool, u8); 2],
    pub face_shift: i32,
    pub face_step: i32,
    pub plates: Vec<AeonPlate>,
    pub current: usize,
    pub result: i8,
    /// How far the plates stand right of their place while the window comes in.
    pub offset: i32,
}

/// A list row (8cdab0 / 8ce5c0).
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub icon: u8,
    pub name: Vec<u8>,
    pub grey: bool,
    /// The attribute's value (the attributes' list).
    pub value: Option<i32>,
}

/// What raising or learning takes (TkMn2ItemRequireWindow): the item's icon and name, held, needed, the words when
/// too few (mmain_txt 0x15).
#[derive(Debug, Clone, PartialEq)]
pub struct RequireView {
    pub icon: u8,
    pub name: Vec<u8>,
    pub held: i32,
    pub needed: i32,
    pub too_few: Vec<u8>,
}

/// A list window as shown (8cdba0 / 8ce750).
#[derive(Debug, Clone, PartialEq)]
pub struct ListView {
    pub attributes: bool,
    pub plate: super::status::PlayerPlate,
    pub rows: Vec<RowView>,
    pub cursor: i16,
    pub top: i16,
    pub next_top: i16,
    pub visible: u16,
    pub scroll: i32,
    pub result: i8,
    pub require: Option<RequireView>,
    pub help: Vec<u8>,
    pub cover: i32,
}

/// The screen as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct AeonsView {
    pub bar: Option<super::items::BarView>,
    pub pick: Option<PickView>,
    pub status: Option<super::status::StatusView>,
    pub list: Option<ListView>,
    pub message: Option<super::equip::YesNoView>,
}

impl Aeons {
    #[allow(clippy::too_many_arguments)]
    pub fn view(
        &self,
        t: &super::status::ViewTables,
        save: &[u8],
        aeons: &AeonList,
        party: &super::PartyList,
        pages: &[super::status::SlideWindow],
        reads_done: bool,
        frames: u32,
    ) -> AeonsView {
        let second = super::second_text(save);
        let summon = |id: u32| super::table_text(t.menu.summon_text.as_ref(), id, false, second);
        let status_text = |id: u32| super::table_text(t.menu.status_text.as_ref(), id, false, second);
        let aeon = aeons.current();
        let _ = frames;
        let bar = self.bar.as_ref().and_then(|b| {
            let entries = self.kinds.iter().map(|&k| (summon(u32::from(k)), true)).collect();
            super::items::bar_view(b, entries, self.bar_line)
        });
        // 8ceb00's inputs for an aeon.
        let plate_of = |a: u8| {
            let rec = record_at(a);
            let hp = (
                u32_at(save, rec + super::record::HP) as i32,
                u32_at(save, rec + super::record::MAX_HP) as i32,
            );
            let mp = (
                u32_at(save, rec + super::record::MP) as i32,
                u32_at(save, rec + super::record::MAX_MP) as i32,
            );
            let mut colour = super::name_colour(save, a, hp.0, hp.1);
            let learning_out = self.kind() == 1 && a > 0xd;
            if learning_out {
                colour = 1;
            }
            AeonPlate {
                name: super::character_name(save, a),
                colour: if hp.0 > 0 || learning_out { colour } else { 0x53 },
                alive: hp.0 > 0,
                hp,
                mp,
                battles: crate::menu_text::digits(i32::from(u8_at(save, rec + 0x3d))),
                battles_label: status_text(0x18),
                learned_label: status_text(0x19),
            }
        };
        // TOMenuDrawCrossStatusPlayerPlate (8ff490) for an aeon.
        let own_plate = |a: u8| {
            let mut plate = super::status::player_plate(t.battle, save, party, a);
            plate.aeon = Some(super::status::AeonParts {
                overdrive: super::status::overdrive_of(save, a),
                fallen: (plate.hp.0 < 1).then(|| plate_of(a)),
            });
            plate
        };
        let pick = self.pick.as_ref().map(|p| {
            let offset = if p.step < 0 { 0 } else { (super::draw::ratio_back(p.way) * 0x180) >> 12 };
            let plates = aeons.list.iter().map(|&a| plate_of(a)).collect();
            let f = self.face;
            PickView {
                face_cells: [
                    super::status::face_cell_of(save, aeons.at(f.under as i32)),
                    super::status::face_cell_of(save, aeons.at(f.coming as i32)),
                ],
                face_shift: f.shift,
                face_step: t
                    .menu
                    .script
                    .as_ref()
                    .and_then(|s| s.numbers::<1>("num_face1"))
                    .map_or(0, |n| i32::from(n[0])),
                plates,
                current: aeons.current,
                result: p.result,
                offset,
            }
        });
        let status = self.status.as_ref().map(|_| {
            // 8cd080: the aeon's status as the Status screen draws a character's (TkMn2MainStatusPlayerStatus),
            // fully in, its pages over it.
            let one = super::PartyList {
                list: aeons.list.clone(),
                in_party: 0,
                with_reserve: 0,
                current: aeons.current,
            };
            let window = super::status::SlideWindow { way: FULL, ..super::status::SlideWindow::status() };
            let mut view = super::status::view(
                (self.face, self.cover),
                Some(&window),
                pages,
                &one,
                aeons.list.len(),
                reads_done,
                t,
                save,
            );
            view.plate = own_plate(aeon);
            view
        });
        let list = if let Some(w) = &self.learn {
            let e = self.learnable.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
            let require = (e.kind != 0)
                .then(|| {
                    t.menu.sum_grow.as_ref().and_then(|g| {
                        grow_rows(g).get(usize::from(e.row)).map(|r| (u16_of(r, 4), i32::from(r[6])))
                    })
                })
                .flatten()
                .map(|(item, needed)| self.require(t, save, item, needed));
            Some(ListView {
                attributes: false,
                plate: own_plate(aeon),
                rows: self
                    .learnable
                    .iter()
                    .map(|e| {
                        let (icon, name) = command_icon_name(t.battle, e.command);
                        RowView { icon, name, grey: e.kind != kind::LEARNABLE, value: None }
                    })
                    .collect(),
                cursor: w.cursor,
                top: w.top,
                next_top: w.next_top,
                visible: w.visible,
                scroll: w.scroll,
                result: w.result,
                require,
                help: summon(5),
                cover: self.cover,
            })
        } else if let Some(w) = &self.attributes {
            let grow = t.menu.sum_grow.as_ref();
            let require = grow.and_then(|g| {
                let (item, n, _) = raise_cost(g, save, aeon, w.cursor.max(0) as usize);
                Some(self.require(t, save, item?, n))
            });
            Some(ListView {
                attributes: true,
                plate: own_plate(aeon),
                rows: ATTRIBUTES
                    .iter()
                    .enumerate()
                    .map(|(k, a)| RowView {
                        icon: 0,
                        name: summon(a.name),
                        grey: self.raisable & (1 << k) == 0,
                        value: Some(value(save, aeon, a, true) as i32),
                    })
                    .collect(),
                cursor: w.cursor,
                top: w.top,
                next_top: w.next_top,
                visible: w.visible,
                scroll: w.scroll,
                result: w.result,
                require,
                help: Vec::new(),
                cover: self.cover,
            })
        } else {
            None
        };
        let message = self.message.as_ref().map(|m| {
            let vars: Vec<Vec<u8>> = m
                .vars
                .iter()
                .map(|v| match *v {
                    Var::Name(c) => super::character_name(save, c),
                    Var::Command(c) => command_icon_name(t.battle, c).1,
                    Var::StatusText(n) => status_text(n),
                    Var::Number(n) => crate::menu_text::digits(n),
                })
                .collect();
            super::equip::YesNoView {
                text: super::expand_vars(&summon(m.window.text), &vars),
                yes: summon(text::YES),
                no: summon(text::NO),
                cursor: m.window.cursor,
                choices: m.choices,
                lower: 0.0,
            }
        });
        AeonsView { bar, pick, status, list, message }
    }

    fn require(&self, t: &super::status::ViewTables, save: &[u8], item: u16, needed: i32) -> RequireView {
        let (icon, name) = super::items::item_icon_name(&t.battle.items, item);
        RequireView {
            icon,
            name,
            held: i32::from(crate::items::item_count(save, item)),
            needed,
            too_few: super::table_text(
                t.battle.main_menu_text.as_ref(),
                0x15,
                false,
                super::second_text(save),
            ),
        }
    }
}

/// A command's icon (+0x14) and name (command.bin).
fn command_icon_name(t: &crate::battle::BattleTables, id: u16) -> (u8, Vec<u8>) {
    if id == 0 {
        return (0, Vec::new());
    }
    let Some(k) = crate::battle::kernel_record(&t.command, u32::from(id) & 0xfff) else {
        return (0, Vec::new());
    };
    (k.bytes.get(0x14).copied().unwrap_or(0), t.command.text(&k, 0).unwrap_or_default().to_vec())
}

mod paint {
    use super::super::draw::Draw;
    use super::{AeonPlate, AeonsView, ListView, PickView, RequireView};
    use crate::menu_text::{colour, digits};
    use crate::ui2d::{Image, hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    const NUMBER: u8 = 0x25;
    const SUMMON_STRIP: &str = "ffx_data/gamedata/ps3data/menu/d3d11/summonbg.dds.phyre";

    impl Draw<'_, '_> {
        /// 8f5c10 (the ground), then the windows: the aeon window, the status window and its pages, the lists,
        /// the bar, the message.
        pub(in super::super) fn aeons_screen(&mut self, v: &AeonsView) {
            self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
            self.c.finish();
            if let Some(p) = &v.pick {
                self.aeon_pick(p);
            }
            if let Some(s) = &v.status {
                // 8cd080.
                self.aeon_status(s);
                for p in &s.pages {
                    self.status_page(s, p);
                }
            }
            if let Some(l) = &v.list {
                self.aeon_list(l);
            }
            if let Some(b) = &v.bar {
                self.command_bar(b, false);
            }
            if let Some(m) = &v.message {
                self.yes_no(m);
            }
        }

        /// 8cebe0: the lines, the face, the aeons' plates with the hand on the one chosen.
        fn aeon_pick(&mut self, p: &PickView) {
            self.rules(2);
            self.c.finish();
            // 8d34a0: the face (and the next sliding over it).
            let at = [hx(236.0), hy(347.5), hx(200.0), hy(200.0)];
            self.face_picture(p.face_cells[0], at, PLAIN);
            if p.face_shift != 0 {
                let x2 = (at[0] + (p.face_step * p.face_shift / 4096) as f32).trunc();
                let alpha = ((0x1000 - p.face_shift.abs()) >> 5) as u32;
                self.face_picture(p.face_cells[1], [x2, at[1], at[2], at[3]], alpha << 24 | 0x0080_8080);
            }
            self.c.finish();
            // 8ce130.
            let x = (hx(606.0) + p.offset as f32).trunc();
            let mut y = hy(246.0).trunc();
            for (i, plate) in p.plates.iter().enumerate() {
                let v0 = i as f32 * 77.88;
                let uv = [0.0, v0 / 1024.0, 1023.0 / 1024.0, (v0 + 71.0) / 1024.0];
                self.summon_strip([x, y, hx(1105.0), hy(71.0)], uv);
                let (w, h) = (hx(250.0), hy(64.0));
                let v = (i as f32 + 1.0) * 64.0;
                self.pattern([x, y, w, h], [0.0, v], [50.0, -20.0], 0x00c5_6870, 0x1ac5_6870);
                self.pattern([x + w, y, w, h], [250.0, v], [50.0, -20.0], 0x1ac5_6870, 0x00c5_6870);
                self.pattern([x, y, w, h], [300.0, v], [-80.0, -10.0], 0x00c5_6870, 0x33c5_6870);
                self.pattern([x + w, y, w, h], [550.0, v], [-80.0, -10.0], 0x33c5_6870, 0x00c5_6870);
                self.c.finish();
                self.aeon_plate(plate, x, y);
                if i == p.current && p.result >= -1 {
                    self.cmd_hand(x + hx(120.0), y + hy(10.0), p.result < 0);
                }
                y = (y + hy(77.8)).trunc();
            }
        }

        /// Texture −6: the ground of an aeon's plate.
        pub(in super::super) fn summon_strip(&mut self, [x, y, w, h]: [f32; 4], uv: [f32; 4]) {
            self.c.image_box(Image::Asset(SUMMON_STRIP.into()), x, y, w, h, uv, PLAIN, PLAIN);
        }

        /// 8ceb00: an aeon's plate: with its HP and MP (TODrawCrossMenuPlayerPlateNoSLV) while above 0 HP,
        /// else its name and its battles (8e7110, TkMn2DrawCrossSummonBattleCountPlate).
        pub(in super::super) fn aeon_plate(&mut self, a: &AeonPlate, x: f32, y: f32) {
            let f = self.f;
            // 905930 (outlined) in both plates (8e6e10 and 8e7110).
            f.text(self.c, &a.name, [hx(160.0) + x, hy(10.0) + y], a.colour, 0.82);
            if !a.alive {
                // TkMn2DrawCrossSummonBattleCountPlate.
                let bx = x + hx(428.0);
                self.shape(
                    -1,
                    [bx, y + hy(5.0), hx(424.0), hy(54.0)],
                    [1515.0, 170.0, 1959.0, 228.0],
                    0x803c_3e1a,
                    0x003c_3e1a,
                );
                self.c.finish();
                f.text(self.c, &a.battles_label, [bx + hx(300.0), y + hy(12.0)], 0x53, 0.78);
                let label = super::super::expand_vars(
                    &a.learned_label,
                    &[Vec::new(), Vec::new(), Vec::new(), Vec::new(), a.battles.clone()],
                );
                f.text(self.c, &label, [bx + hx(86.0), y + hy(12.0)], colour::WHITE, 0.78);
                self.c.finish();
                return;
            }
            // Language type 0xb moves the words (and the lines by 11).
            const ELEVENTH: u32 = 0xb;
            let (dx, dy, dn) = if self.language == ELEVENTH { (22.0, 1.0, 11.0) } else { (0.0, 0.0, 0.0) };
            self.shape(
                0x21,
                [hx(480.0) + x, hy(8.0) + y, hx(dx + 61.5), hy(dy + 23.0)],
                [0.347_656_25, 0.014_648_437_5, (dx + 436.0) / 1024.0, (dy + 41.0) / 1024.0],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            // 901660 (the easy string) of sprintf("%5d/%5d").
            let hp = format!("{:5}/{:5}", a.hp.0, a.hp.1);
            f.easy_text(self.c, &hp, [hx(594.0) + x + dn, hy(9.0) + y], NUMBER, 0.68, 0.0, self.language);
            self.shape(
                0x22,
                [hx(530.0) + x, hy(35.0) + y, hx(dx + 49.0), hy(23.0)],
                [0.498_046_88, 0.014_648_437_5, (dx + 570.0) / 1024.0, 0.040_039_062],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            let mp = format!("{:4}/{:4}", a.mp.0, a.mp.1);
            f.easy_text(self.c, &mp, [hx(615.0) + x + dn, hy(37.0) + y], NUMBER, 0.68, 0.0, self.language);
            self.c.finish();
        }

        /// 8cdba0 / 8ce750: the lines, what it takes, the aeon's plate, the titles, the rows, the hand, the scroll
        /// bar, the help bar (the abilities'), the stats' cover.
        fn aeon_list(&mut self, l: &ListView) {
            if !l.attributes {
                self.rules(7);
                self.c.finish();
            }
            if let Some(r) = &l.require {
                self.require_window(r, hx(970.0).trunc(), hy(380.0).trunc());
            }
            self.player_plate(&l.plate, hx(210.0), hy(226.0));
            self.plate(2, [hx(210.0), hy(312.0), hx(740.0), hy(48.0)]);
            self.title_picture(
                if l.attributes { 0x11 } else { 0xf },
                [hx(365.0), hy(320.0), hx(430.0), hy(36.0)],
            );
            if l.require.is_some() {
                self.plate(2, [hx(970.0), hy(312.0), hx(740.0), hy(48.0)]);
                self.title_picture(0x10, [hx(1125.0), hy(318.0), hx(430.0), hy(36.0)]);
            }
            self.c.finish();
            let y = hy(365.0).trunc() as i32;
            let h = (hy(70.0) * 9.0).trunc() as i32;
            let rows = |d: &mut Self, top: i16, dy: f32, still: bool| {
                let mut yy = hy(300.0) + dy;
                if still {
                    yy -= hy(70.0) * l.scroll as f32 / 4096.0;
                }
                for k in -1..10 {
                    let i = i32::from(top) + k;
                    if let Some(r) = (i >= 0).then(|| l.rows.get(i as usize)).flatten() {
                        d.aeon_row(r, hx(210.0), yy, l.attributes);
                    }
                    yy += hy(70.0);
                }
            };
            if l.top == l.next_top {
                self.list_clip(y, h, 0, l.scroll);
                rows(self, l.top, 0.0, true);
            } else {
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, 0.0, false);
                self.list_clip(y, h, 2, l.scroll);
                rows(self, l.next_top, h as f32, false);
            }
            self.c.set_window_scissor();
            // 8cda20.
            let hy_ = (hy(70.0) * f32::from(l.cursor - l.top) + hy(376.0)).trunc();
            self.cmd_hand(hx(360.0).trunc(), hy_, l.result != 0);
            self.scroll_bar(
                [hx(955.0), hy(370.0), hx(8.0), hy(630.0)],
                l.top,
                l.visible,
                l.rows.len() as u16,
            );
            if !l.attributes {
                // The help bar (summon_txt 5, its sign).
                let f = self.f;
                let w = f.width(&l.help, 0.78);
                let left = hx(80.0) + w;
                let x0 = if left <= hx(660.0) { hx(740.0) } else { hx(80.0) + left };
                let plate_x = hx(1806.0) - x0;
                let sign_x = (x0 - w) * 0.5 + plate_x;
                self.plate(2, [plate_x, hy(925.0), x0, hy(48.0)]);
                self.shape(
                    0xf3,
                    [sign_x, hy(920.0), hx(64.0), hy(64.0)],
                    [0.926_757_8, 0.228_515_62, 0.999_023_44, 0.301_757_8],
                    PLAIN,
                    PLAIN,
                );
                self.c.finish();
                f.text(self.c, &l.help, [hx(80.0) + sign_x, hy(928.0)], colour::WHITE, 0.78);
                self.c.finish();
            }
            self.cover_from(l.cover, hy(310.0).trunc());
            self.c.finish();
        }

        /// 8cdab0 / 8ce5c0: a row's plate, its command (icon and name) or its attribute (name and value).
        fn aeon_row(&mut self, r: &super::RowView, x: f32, y: f32, attribute: bool) {
            self.plate(0xe, [x, y, hx(740.0), hy(54.0)]);
            let f = self.f;
            let col = if r.grey { colour::GREY } else { colour::WHITE };
            if attribute {
                f.text(self.c, &r.name, [x + hx(200.0), y + hy(6.0)], col, 0.78);
                if let Some(v) = r.value {
                    f.number(self.c, v, x + hx(650.0), y + hy(6.0), col, 0.68);
                }
            } else if !r.name.is_empty() {
                let y = y - hy(2.0);
                self.icon(r.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                self.c.finish();
                f.text_shadowed(self.c, &r.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
            }
            self.c.finish();
        }

        /// TkMn2ItemRequireWindow: the item, how many are held and how many are left (or the words for too few).
        pub(in super::super) fn require_window(&mut self, r: &RequireView, x: f32, y: f32) {
            self.plate(5, [x, y, hx(740.0), hy(134.0)]);
            self.shape(
                -1,
                [x + hx(20.0), y + hy(52.0), hx(700.0), hy(2.0)],
                [1631.0, 567.0, 1829.0, 570.0],
                PLAIN,
                PLAIN,
            );
            let box_uv = [0.486_328_12, 0.588_867_2, 0.559_570_3, 0.662_109_4];
            self.shape(200, [x + hx(180.0), y + hy(56.0), hx(75.0), hy(75.0)], box_uv, PLAIN, PLAIN);
            self.shape(
                200,
                [x + hx(337.0), y + hy(68.0), hx(73.0), hy(44.0)],
                [0.717_773_44, 0.013_671_875, 0.789_062_5, 0.056_640_625],
                PLAIN,
                PLAIN,
            );
            self.shape(200, [x + hx(490.0), y + hy(56.0), hx(75.0), hy(75.0)], box_uv, PLAIN, PLAIN);
            self.c.finish();
            let few = r.held < r.needed;
            let col = if few { colour::GREY } else { colour::WHITE };
            let y1 = y - hy(1.0);
            self.icon(r.icon, [x + hx(180.0), y1 + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
            self.c.finish();
            let f = self.f;
            f.text_shadowed(self.c, &r.name, [x + hx(240.0), y1 + hy(8.0)], col, 0.78);
            let centred = |d: &mut Self, n: i32, cx: f32| {
                let s = digits(n);
                let w = d.f.width(&s, 0.68);
                d.f.text(d.c, &s, [cx - w * 0.5, y + hy(75.0)], col, 0.68);
            };
            centred(self, r.held, x + hx(218.0));
            if few {
                let w = f.width(&r.too_few, 0.78);
                f.text(self.c, &r.too_few, [x + hx(528.0) - w * 0.5, y + hy(74.0)], col, 0.78);
            } else {
                centred(self, r.held - r.needed, x + hx(528.0));
            }
            self.c.finish();
        }
    }
}
