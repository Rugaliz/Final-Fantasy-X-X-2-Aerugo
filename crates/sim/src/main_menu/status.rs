//! The Status screen (menu module 6, c5a7d8: update 8d1e00, open 8d1d80, its windows' set-up 8d1d30, sleep 8d1dd0).
//!
//! It opens on the character chosen at the top menu with its window (8d3100: draw group 2, its way in 0x155 a
//! frame): the face, the weapon and armour, the overdrive, the character's plate and the eight stats. L1 and R1
//! go through the characters (the face slides over to the next). Confirm opens the pages one after another (each a
//! window of its own, 8d3140: draw group 3 + its number, 0xaa a frame): the equipment's abilities, then the four
//! lists of the status table (0x40, 0x41, 0x45, 0x44); while they are up the ground covers the stats (186aa00).
//! Cancel closes the page, or ends the screen (two frames, then the top menu wakes).

use super::tables::MenuTables;
use super::{FULL, PartyList, pad, record_at, sound, u8_at, u16_at, u32_at};
use crate::battle::{BattleTables, kernel_record};

/// The status table's lists the pages after the first show, and the title each page has (strtex).
const PAGES: [(u8, u8); 5] = [(0, 1), (0x40, 2), (0x41, 3), (0x45, 5), (0x44, 4)];
/// The aeons' pages' lists (the Aeons screen's 8ccb60: pages 1–4).
const AEON_PAGES: [u8; 5] = [0, 0x42, 0x43, 0x47, 0x46];

/// The status texts the screen uses (status_txt).
mod text {
    pub const WEAPON: u32 = 5;
    pub const ARMOR: u32 = 6;
    pub const NO_ARMOR: u32 = 0x17;
    pub const BUTTONS: u32 = 0x1a;
}

/// The stats (DAT c5a790): each one's text and its byte in the character's record.
const STATS: [(u32, usize); 8] =
    [(7, 0x2f), (8, 0x30), (9, 0x31), (0xa, 0x32), (0xb, 0x33), (0xc, 0x34), (0xd, 0x35), (0xe, 0x36)];

/// A character record's bytes the screen reads.
mod record {
    pub const WEAPON: usize = 0x2d;
    pub const ARMOR: usize = 0x2e;
    pub const OVERDRIVE_MODE: usize = 0x38;
    pub const OVERDRIVE: usize = 0x39;
    pub const OVERDRIVE_FULL: usize = 0x3a;
    pub const TOWARD_NEXT: usize = 0x18;
}

/// The save's command panel (MsGetSaveCommandMenuPanel): the commands seen.
const COMMAND_PANEL: usize = 0x3d28;

/// What the update does (8d1e00's states).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waits for the menu's first reads.
    Start,
    Settle,
    BackFromPages,
    Ready,
    Choose,
    /// A page opens (its number), then waits for confirm or cancel.
    OpenPage(u8),
    Page(u8),
    LastPageClosed,
    Leave(u8),
    Gone,
}

/// The face's slide when the character changes (TkMn2CtrlFace, 23cc3c8 / 23cc3c4 / 23cc3c0 / 23cc3bc): the way
/// left (±0x1000 to 0), the row shown under and the one coming, the row last seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Face {
    pub shift: i32,
    pub under: usize,
    pub coming: usize,
    pub(super) last: usize,
}

impl Face {
    pub(super) fn step(&mut self, current: usize, turn: i8) {
        self.settle(current);
        if self.last != current {
            self.shift = i32::from(turn) << 12;
            self.under = self.last;
            self.coming = current;
            self.last = current;
        }
    }

    /// 8bf7e0: the slide's frame; at its end `current` stands alone.
    pub(super) fn settle(&mut self, current: usize) {
        let s = self.shift;
        let settled = if s < 1 {
            s != 0 && {
                self.shift = s + 0x199;
                self.shift >= 0
            }
        } else {
            self.shift = s - 0x199;
            self.shift <= 0
        };
        if settled {
            self.shift = 0;
            self.under = current;
            self.coming = current;
        }
    }
}

/// The Status module.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    state: State,
    /// +0x20: opened by another module than the top menu (then the top menu is not woken at the end).
    from_other: bool,
    pub face: Face,
    /// The ground over the stats (186aa00, 0–0x1000) and its step a frame (186a9fc).
    pub cover: i32,
    cover_step: i32,
}

/// A window of the menu's that slides by its way (0–0x1000) and step: the Status window and its pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlideWindow {
    pub way: i32,
    pub step: i32,
    /// +0x41: to be freed (once its check passes).
    pub(super) closing: bool,
    /// The page's number (−1 the Status window).
    pub page: i8,
    /// +0x64: an aeon's page (its lists are the aeons').
    pub aeon: bool,
}

impl SlideWindow {
    /// The Status window (8d3100).
    pub fn status() -> SlideWindow {
        SlideWindow { way: 0, step: 0x155, closing: false, page: -1, aeon: false }
    }

    /// A page (TkMenuCloseStatusPageWindow(0, page, list, 0)).
    fn page(page: u8) -> SlideWindow {
        SlideWindow { way: 0, step: 0xaa, closing: false, page: page as i8, aeon: false }
    }

    /// A frame of its update (8d26c0 TkMn2CalcRatio / 8d26d0); whether it is freed after (8d31f0: the Status
    /// window at once, 8d3200: a page once its way is 0).
    pub fn update(&mut self) -> bool {
        if self.page < 0 || self.step != 0 {
            self.way = (self.way + self.step).clamp(0, FULL);
        }
        self.closing && (self.page < 0 || self.way == 0)
    }
}

/// What the Status module asks of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAsk {
    Play(u32),
    /// 8aa410(0): the windows of group 0 (the pages) go at once.
    FreePages,
    OpenPage(u8),
    /// TkMn2CheckNextPlayerEnable: the page closes.
    ClosePage(u8),
    /// The module ends (its sleep closes every page); the top menu wakes unless another module opened it.
    End {
        wake_top: bool,
    },
}

impl Status {
    /// 8d1d80: the face on the character the menu is on, the update from its start, the cover off.
    pub fn open(party: &PartyList, from_other: bool) -> Status {
        let c = party.current;
        Status {
            state: State::Start,
            from_other,
            face: Face { shift: 0, under: c, coming: c, last: c },
            cover: 0,
            cover_step: 0,
        }
    }

    /// A frame of the update (8d1e00). `choosable` how many rows may be chosen (8a9b30), `held` the buttons down
    /// alone (8be410), `turn` the way the last change of character went (1840886).
    pub fn update(
        &mut self,
        party: &mut PartyList,
        choosable: usize,
        reads_done: bool,
        (held, repeat, trigger): (u16, u16, u16),
        turn: &mut i8,
    ) -> Vec<StatusAsk> {
        use StatusAsk::*;
        let mut out = Vec::new();
        self.face.step(party.current, *turn);
        self.cover = (self.cover + self.cover_step).clamp(0, FULL);
        match self.state {
            State::Start => {
                if reads_done {
                    self.state = State::Settle;
                }
            }
            State::Settle => self.state = State::Ready,
            State::BackFromPages => {
                self.cover_step = -0x155;
                self.state = State::Choose;
            }
            State::Ready => self.state = State::Choose,
            State::Choose => {
                if trigger & pad::CONFIRM != 0 {
                    out.push(Play(sound::MOVE));
                    out.push(FreePages);
                    // (State 5 opens the first page on the next frame.)
                    self.state = State::OpenPage(0);
                } else if trigger & pad::CANCEL != 0 {
                    out.push(Play(sound::BACK));
                    self.state = State::Leave(0);
                } else if choosable > 1 {
                    // L1 alone goes back a character, R1 alone on (TkMenuSetNextPlayer / TkMenuSetPrevPlayer).
                    if repeat & pad::L1 != 0 && held == pad::L1 {
                        out.push(Play(sound::BACK));
                        party.current = if party.current == 0 { choosable - 1 } else { party.current - 1 };
                        *turn = -1;
                    } else if repeat & pad::R1 != 0 && held == pad::R1 {
                        out.push(Play(sound::BACK));
                        party.current = if party.current + 1 >= choosable { 0 } else { party.current + 1 };
                        *turn = 1;
                    }
                }
            }
            State::OpenPage(n) => {
                if n == 0 {
                    // (State 5: the cover comes in with the first page.)
                    self.cover_step = 0x155;
                }
                out.push(OpenPage(n));
                self.state = State::Page(n);
            }
            State::Page(n) => {
                if trigger & pad::CONFIRM != 0 {
                    out.push(Play(sound::MOVE));
                    out.push(ClosePage(n));
                    self.state = if usize::from(n) + 1 < PAGES.len() {
                        State::OpenPage(n + 1)
                    } else {
                        State::LastPageClosed
                    };
                } else if trigger & pad::CANCEL != 0 {
                    out.push(Play(sound::BACK));
                    out.push(ClosePage(n));
                    self.state = State::BackFromPages;
                }
            }
            State::LastPageClosed => self.state = State::BackFromPages,
            State::Leave(k) => {
                if k < 2 {
                    self.state = State::Leave(k + 1);
                } else {
                    // switchD_008d9622::caseD_8aad70(6): the sleep closes the pages and takes the cover off.
                    self.cover = 0;
                    self.cover_step = 0;
                    self.state = State::Gone;
                    out.push(End { wake_top: !self.from_other });
                }
            }
            State::Gone => {}
        }
        out
    }
}

/// The page's entries (TkMenuGetDispCommand): the equipment's abilities for the first (eight places), else the
/// list's commands the character has learned, an empty place for one seen but not learned (characters only), none
/// for the rest.
fn page_entries(menu: &MenuTables, save: &[u8], page: u8, chr: u8, aeon: bool) -> Vec<u16> {
    let list = if aeon { AEON_PAGES[usize::from(page).min(4)] } else { PAGES[usize::from(page)].0 };
    if page == 0 {
        let mut out = Vec::new();
        for slot in [record::WEAPON, record::ARMOR] {
            let id = u8_at(save, record_at(chr) + slot);
            let Some(at) = crate::stats::equipment_at(u32::from(id)) else { continue };
            for k in 0..4 {
                let a = u16_at(save, at + 0xe + k * 2);
                if a != 0 && a != 0xff {
                    out.push(a);
                }
            }
        }
        out.resize(8, 0);
        return out;
    }
    let mut out = Vec::new();
    for id in menu.list(list, 0) {
        if crate::stats::has_command(save, usize::from(chr), u32::from(id)) {
            out.push(id);
        } else if chr < 8 && command_seen(save, id) {
            out.push(0);
        }
    }
    out
}

/// 7850b0: a command the party has seen (the save's command panel).
pub(super) fn command_seen(save: &[u8], id: u16) -> bool {
    let id = u32::from(id);
    if id & 0xffff_f000 != 0x3000 {
        return false;
    }
    let bits = if id < 0x3060 {
        u16_at(save, COMMAND_PANEL + ((id & 0xfff) >> 4) as usize * 2) & 1 << (id & 0xf)
    } else {
        let k = ((id - 0x60) & 0xfff) >> 4;
        if k > 9 {
            return false;
        }
        u16_at(save, COMMAND_PANEL + 0xc + k as usize * 2) & 1 << ((id - 0x60) & 0xf)
    };
    bits != 0
}

/// A piece of equipment as shown: its icon, whether it is another's (the second icon over it), its name.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipmentView {
    pub icon: u8,
    pub others: bool,
    pub name: Vec<u8>,
}

/// An entry of a page: its icon and name (none for an empty place).
#[derive(Debug, Clone, PartialEq)]
pub struct EntryView {
    pub icon: u8,
    pub name: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageView {
    pub page: u8,
    /// +0x64: an aeon's page (the title 0x23 under the top, rows from 375 every 58).
    pub aeon: bool,
    pub title: u8,
    pub way: i32,
    pub step: i32,
    pub entries: Vec<Option<EntryView>>,
}

/// The character's plate (TOMenuDrawCrossStatusPlayerPlate): the Status and Abilities screens'.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerPlate {
    pub in_party: bool,
    pub name: Vec<u8>,
    pub name_colour: u8,
    pub hp: (i32, i32),
    pub mp: (i32, i32),
    pub level: i32,
    pub ap_left: i32,
    /// An aeon's: its overdrive and, while it is fallen, its name and battles in the place of its HP and MP.
    pub aeon: Option<AeonParts>,
}

/// What an aeon's plate shows where a character's has the sphere level and AP.
#[derive(Debug, Clone, PartialEq)]
pub struct AeonParts {
    pub overdrive: (i32, i32),
    pub fallen: Option<super::aeons::AeonPlate>,
}

/// An aeon's overdrive and how much fills it.
pub(super) fn overdrive_of(save: &[u8], chr: u8) -> (i32, i32) {
    let rec = record_at(chr);
    (i32::from(u8_at(save, rec + record::OVERDRIVE)), i32::from(u8_at(save, rec + record::OVERDRIVE_FULL)))
}

/// A character's plate as shown.
pub fn player_plate(t: &BattleTables, save: &[u8], party: &PartyList, chr: u8) -> PlayerPlate {
    let rec = record_at(chr);
    let hp = (u32_at(save, rec + super::record::HP) as i32, u32_at(save, rec + super::record::MAX_HP) as i32);
    PlayerPlate {
        in_party: party.list[..party.in_party.min(party.list.len())].contains(&chr),
        name: super::character_name(save, chr),
        name_colour: super::name_colour(save, chr, hp.0, hp.1),
        hp,
        mp: (u32_at(save, rec + super::record::MP) as i32, u32_at(save, rec + super::record::MAX_MP) as i32),
        level: i32::from(u8_at(save, rec + super::record::SPHERE_LEVEL)),
        ap_left: crate::battle::end::ap_to_next(t, save, usize::from(chr)) as i32
            - u32_at(save, rec + record::TOWARD_NEXT) as i32,
        aeon: None,
    }
}

/// What the Status screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusView {
    pub chr: u8,
    /// The Status window's way in (none once it is freed).
    pub way: Option<i32>,
    pub cover: i32,
    /// The face: the way left of its slide, the character under, the one coming.
    pub face: (i32, u8, u8),
    pub faces_read: bool,
    /// Whether the face is an aeon's (face_smn) and its cell, for each of the two.
    pub face_cells: [(bool, u8); 2],
    pub plate: PlayerPlate,
    pub weapon: Option<EquipmentView>,
    pub armor: Option<EquipmentView>,
    pub overdrive: (i32, i32),
    pub overdrive_mode: Vec<u8>,
    pub stats: Vec<(Vec<u8>, i32)>,
    pub weapon_label: Vec<u8>,
    pub armor_label: Vec<u8>,
    pub no_armor: Vec<u8>,
    pub buttons: Option<Vec<u8>>,
    pub pages: Vec<PageView>,
    /// rect_smojiplt's top (the pages' titles go by it).
    pub title_top: i32,
    /// num_face1: how far the next face comes from.
    pub face_step: i32,
}

/// Everything the view reads.
#[derive(Debug)]
pub struct ViewTables<'a> {
    pub battle: &'a BattleTables,
    pub items: Option<&'a crate::items::ItemTables>,
    pub menu: &'a MenuTables,
}

/// 8c0250's face cell: an aeon's (8 on, five a row) or a character's (four a row; Seymour's second face when the
/// save's +0xd1 is 1).
pub(super) fn face_cell_of(save: &[u8], chr: u8) -> (bool, u8) {
    face_cell(save, chr)
}

fn face_cell(save: &[u8], chr: u8) -> (bool, u8) {
    if chr > 6 {
        return (true, chr.wrapping_sub(8));
    }
    if chr == 6 && u8_at(save, 0xd1) == 1 {
        return (false, 7);
    }
    (false, chr)
}

pub(super) fn equipment_view(t: &ViewTables, save: &[u8], slot: u8, second: bool) -> Option<EquipmentView> {
    let at = crate::stats::equipment_at(u32::from(slot))?;
    let e = save.get(at..at + crate::items::EQUIPMENT_SIZE)?;
    let name = t
        .items
        .map(|i| i.equipment_name_text(u16::from_le_bytes([e[0], e[1]]), e[4], second))
        .unwrap_or_default();
    Some(EquipmentView {
        icon: e[4].wrapping_mul(2).wrapping_add(1).wrapping_add(e[5]),
        others: e[4] == e[6],
        name,
    })
}

/// A page entry's icon and name: an auto-ability's (a_ability +0x68) or a command's (command +0x14).
fn entry_view(t: &ViewTables, page: u8, id: u16) -> Option<EntryView> {
    if id == 0 {
        return None;
    }
    let (table, icon_at) = if page == 0 { (&t.battle.abilities, 0x68) } else { (&t.battle.command, 0x14) };
    let k = kernel_record(table, u32::from(id) & 0xfff)?;
    Some(EntryView {
        icon: k.bytes.get(icon_at).copied().unwrap_or(0),
        name: table.text(&k, 0).unwrap_or_default().to_vec(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn view(
    (face, cover): (Face, i32),
    window: Option<&SlideWindow>,
    pages: &[SlideWindow],
    party: &PartyList,
    choosable: usize,
    reads_done: bool,
    t: &ViewTables,
    save: &[u8],
) -> StatusView {
    let second = super::second_text(save);
    let status_text = |id| super::table_text(t.menu.status_text.as_ref(), id, false, second);
    // 8a9ad0: a row's character, the last that may be chosen past the end.
    let row = |i: usize| party.list.get(i.min(choosable.saturating_sub(1))).copied().unwrap_or(0);
    let chr = party.at(party.current as i32);
    let rec = record_at(chr);
    let (under, coming) = (row(face.under), row(face.coming));
    let mode = u8_at(save, rec + record::OVERDRIVE_MODE);
    StatusView {
        chr,
        way: window.map(|w| w.way),
        cover,
        face: (face.shift, under, coming),
        faces_read: reads_done,
        face_cells: [face_cell(save, under), face_cell(save, coming)],
        plate: player_plate(t.battle, save, party, chr),
        weapon: equipment_view(t, save, u8_at(save, rec + record::WEAPON), second),
        armor: equipment_view(t, save, u8_at(save, rec + record::ARMOR), second),
        overdrive: overdrive_of(save, chr),
        overdrive_mode: super::table_text(
            t.battle.menu_text.as_ref(),
            0x1033 + u32::from(mode),
            false,
            second,
        ),
        stats: STATS
            .iter()
            .map(|&(label, at)| (status_text(label), i32::from(u8_at(save, rec + at))))
            .collect(),
        weapon_label: status_text(text::WEAPON),
        armor_label: status_text(text::ARMOR),
        no_armor: status_text(text::NO_ARMOR),
        buttons: (!(0xe..=0x11).contains(&chr)).then(|| status_text(text::BUTTONS)),
        pages: pages
            .iter()
            .filter(|w| w.page >= 0)
            .map(|w| {
                let page = w.page as u8;
                PageView {
                    page,
                    aeon: w.aeon,
                    title: PAGES[usize::from(page)].1,
                    way: w.way,
                    step: w.step,
                    entries: page_entries(t.menu, save, page, chr, w.aeon)
                        .into_iter()
                        .map(|id| entry_view(t, page, id))
                        .collect(),
                }
            })
            .collect(),
        title_top: t
            .menu
            .script
            .as_ref()
            .and_then(|s| s.numbers::<4>("rect_smojiplt"))
            .map_or(0, |r| i32::from(r[1])),
        face_step: t
            .menu
            .script
            .as_ref()
            .and_then(|s| s.numbers::<1>("num_face1"))
            .map_or(0, |n| i32::from(n[0])),
    }
}

/// The menu's helpers this module uses from the module above.
pub(super) fn open_page(pages: &mut Vec<SlideWindow>, page: u8) {
    pages.push(SlideWindow::page(page));
}

/// TkMenuCloseStatusPageWindow(1, page, list, 0): an aeon's page.
pub(super) fn open_aeon_page(pages: &mut Vec<SlideWindow>, page: u8) {
    pages.push(SlideWindow { aeon: true, ..SlideWindow::page(page) });
}

/// TkMn2CheckNextPlayerEnable: the page's window (the one not yet closing) closes.
pub(super) fn close_page(pages: &mut [SlideWindow], page: u8) {
    if let Some(w) = pages.iter_mut().find(|w| w.page == page as i8 && !w.closing) {
        w.closing = true;
        w.step = -0xaa;
    }
}

/// The Status window's end (state 0x13: +0x41 set; it is freed by its update the same frame).
pub(super) fn close_window(w: &mut SlideWindow) {
    w.closing = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_slides_over_and_settles() {
        let mut f = Face::default();
        f.step(1, 1);
        assert_eq!((f.shift, f.under, f.coming), (0x1000, 0, 1));
        // (0x199 a frame: eleven frames from the whole way.)
        for _ in 0..11 {
            f.step(1, 1);
        }
        assert_eq!((f.shift, f.under, f.coming), (0, 1, 1));
        f.step(0, -1);
        assert_eq!(f.shift, -0x1000);
    }

    #[test]
    fn pages_open_one_after_another() {
        let party = PartyList { list: vec![0, 1], in_party: 2, with_reserve: 2, current: 0 };
        let mut p = party.clone();
        let mut s = Status::open(&party, false);
        let mut turn = 1;
        let mut frame = |s: &mut Status, trigger| s.update(&mut p, 2, true, (0, 0, trigger), &mut turn);
        for _ in 0..3 {
            frame(&mut s, 0);
        }
        assert!(frame(&mut s, pad::CONFIRM).contains(&StatusAsk::FreePages));
        assert_eq!(frame(&mut s, 0), vec![StatusAsk::OpenPage(0)]);
        let asks = frame(&mut s, pad::CONFIRM);
        assert!(asks.contains(&StatusAsk::ClosePage(0)));
        assert_eq!(frame(&mut s, 0), vec![StatusAsk::OpenPage(1)]);
        assert!(frame(&mut s, pad::CANCEL).contains(&StatusAsk::ClosePage(1)));
        assert_eq!(s.state, State::BackFromPages);
    }
}

mod paint {
    use super::super::draw::{Draw, ratio_back};
    use super::{FULL, PageView, StatusView};
    use crate::menu_text::{colour, digits};
    use crate::ui2d::{Image, hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    const NUMBER: u8 = 0x25;
    /// The language type the menu moves its HP / MP / level words for.
    const ELEVENTH: u32 = 0xb;
    /// The strip over the right end of the plain plates (battle_kuang pixels).
    const STRIP: [f32; 4] = [1515.0, 170.0, 1959.0, 228.0];
    /// The sign a number stands in (meswin).
    const SIGN: [f32; 4] = [0.486_328_12, 0.588_867_2, 0.559_570_3, 0.662_109_4];

    /// TkMenuCalcMoveParamY: a row's way down (`way` · (row + 2) / 2).
    fn move_down(way: i32, row: i32) -> i32 {
        (row + 2) * way * 2 / 4
    }

    /// 8bf100: a row's way sideways.
    fn move_aside(way: i32, row: i32) -> i32 {
        way * row / 32 + way
    }

    impl Draw<'_, '_> {
        /// The Status window (8d2710) and the pages (8d2790), by their draw groups.
        pub(in super::super) fn status_window(&mut self, s: &StatusView) {
            let Some(way) = s.way else { return };
            let dx = ((ratio_back(way) * 0x155) >> 12) as f32;
            // 8f5c10 / 8e71d0(4): the ground and the lines across.
            self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
            self.rules(4);
            self.c.finish();
            self.window_top(s, dx);
            self.stats(s, way, 0);
            self.cover(s.cover);
            self.c.finish();
        }

        /// 8cd080: an aeon's status: the lines, its face, its stats (55 lower), its plate, the ground over them.
        pub(in super::super) fn aeon_status(&mut self, s: &StatusView) {
            self.rules(6);
            self.c.finish();
            self.face(s, [hx(236.0), hy(347.5), hx(200.0), hy(200.0)]);
            self.c.finish();
            self.stats(s, FULL, hy(55.0).trunc() as i32);
            self.player_plate(&s.plate, hx(210.0), hy(226.0));
            self.cover_from(s.cover, hy(310.0).trunc());
            self.c.finish();
        }

        /// TkMenuGetWindowPosRatio's kind 0 (the Status and Equip screens): the face, the weapon and armour, the
        /// overdrive, the character's plate (all but the face `dx` in from the right).
        pub(in super::super) fn window_top(&mut self, s: &StatusView, dx: f32) {
            self.face(s, [hx(236.0), hy(282.0), hx(200.0), hy(200.0)]);
            self.equipment(s, dx);
            self.overdrive(s, dx);
            self.player_plate(&s.plate, hx(210.0) + dx, hy(165.0));
            self.c.finish();
        }

        /// 8d32b0: the face, and while the character changes the next one sliding in over it.
        fn face(&mut self, s: &StatusView, at: [f32; 4]) {
            let [x, y, w, h] = at;
            if s.faces_read {
                self.face_picture(s.face_cells[0], [x, y, w, h], PLAIN);
            }
            let shift = s.face.0;
            if shift == 0 {
                return;
            }
            let x2 = (x + (s.face_step * shift / 4096) as f32).trunc();
            let alpha = ((FULL - shift.abs()) >> 5) as u32;
            if s.faces_read {
                self.face_picture(s.face_cells[1], [x2, y, w, h], alpha << 24 | 0x0080_8080);
            }
            self.c.finish();
        }

        /// 8c0250: a face of 100 × 100 pixels out of face_ply (four a row) or face_smn (five a row).
        pub(in super::super) fn face_picture(&mut self, (aeon, n): (bool, u8), at: [f32; 4], colour: u32) {
            use super::super::tables::{FACE_PLAYER, FACE_SHEET as size, FACE_SUMMON};
            let (path, a_row) = if aeon { (FACE_SUMMON, 5) } else { (FACE_PLAYER, 4) };
            let (u, v) = (f32::from(n % a_row) * 100.0, f32::from(n / a_row) * 100.0);
            let uv = [u / size.0, v / size.1, (u + 100.0) / size.0, (v + 100.0) / size.1];
            self.c.image_box(Image::Asset(path.into()), at[0], at[1], at[2], at[3], uv, colour, colour);
        }

        /// 8d4540: the weapon's and the armour's plates.
        fn equipment(&mut self, s: &StatusView, dx: f32) {
            for y in [352.0, 422.0] {
                self.plate(0xd, [hx(470.0) + dx, hy(y), hx(1240.0), hy(60.0)]);
                self.shape(
                    -1,
                    [hx(1036.0) + dx, hy(y + 3.0), hx(421.0), hy(55.0)],
                    STRIP,
                    0x4080_8080,
                    0x4080_8080,
                );
            }
            self.c.finish();
            let f = self.f;
            for (label, y) in [(&s.weapon_label, 361.0), (&s.armor_label, 431.0)] {
                let w = f.width(label, 0.78);
                f.text_shadowed(self.c, label, [hx(1030.0) + dx - w, hy(y)], colour::WHITE, 0.78);
            }
            if let Some(e) = &s.weapon {
                self.equipment_name(e, hx(1032.0) + dx, hy(354.0));
            }
            match &s.armor {
                Some(e) => self.equipment_name(e, hx(1032.0) + dx, hy(423.0)),
                None => {
                    f.text_shadowed(self.c, &s.no_armor, [hx(1212.0) + dx, hy(433.0)], colour::WHITE, 0.78)
                }
            }
            self.c.finish();
        }

        /// DrawCrossMenuIconWeaponName: the icon (another's has a second over it) and the name.
        pub(in super::super) fn equipment_name(&mut self, e: &super::EquipmentView, x: f32, y: f32) {
            let at = [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)];
            self.icon(e.icon, at, PLAIN);
            self.c.finish();
            self.f.text_shadowed(self.c, &e.name, [x + hx(240.0), y + hy(8.0)], colour::WHITE, 0.78);
            if e.others {
                self.icon(0x31, at, PLAIN);
            }
            self.c.finish();
        }

        /// 8d3d70: the overdrive's plate: its bar and its mode.
        fn overdrive(&mut self, s: &StatusView, dx: f32) {
            self.plate(0xd, [hx(470.0) + dx, hy(282.0), hx(1240.0), hy(60.0)]);
            self.shape(
                -1,
                [hx(1036.0) + dx, hy(285.0), hx(421.0), hy(55.0)],
                STRIP,
                0x4080_8080,
                0x4080_8080,
            );
            self.shape(
                200,
                [hx(1078.0) + dx, hy(289.0), hx(394.0), hy(28.0)],
                [0.355_468_75, 0.176_757_81, 0.740_234_4, 0.204_101_56],
                PLAIN,
                PLAIN,
            );
            self.shape(
                -1,
                [hx(569.0) + dx, hy(290.0), hx(332.0), hy(32.0)],
                [274.0, 61.0, 606.0, 93.0],
                PLAIN,
                PLAIN,
            );
            self.shape(
                400,
                [hx(603.0) + dx, hy(294.0), hx(201.0), hy(24.0)],
                [0.0625, 0.456_054_7, 0.334_960_94, 0.492_187_5],
                PLAIN,
                PLAIN,
            );
            self.bar([hx(598.0) + dx, hy(326.0), hx(450.0), hy(8.0)], s.overdrive.0, s.overdrive.1);
            self.c.finish();
            self.f.text_shadowed(
                self.c,
                &s.overdrive_mode,
                [hx(1454.0) + dx, hy(298.0)],
                colour::WHITE,
                0.78,
            );
        }

        /// 8d3690: a gauge; full, it glows.
        pub(in super::super) fn bar(&mut self, at: [f32; 4], value: i32, full: i32) {
            let [x, y, w, h] = at;
            let is_full = full <= value;
            if is_full {
                let glow = ((f64::from(self.v.clock) * 3.0).cos() * 32.0 + 96.0).round() as u32;
                let c = glow << 24 | 0x0080_8080;
                self.shape(
                    -1,
                    [x - hx(6.0), y - hy(4.0), w + hx(12.0), h + hy(8.0)],
                    [870.0, 260.0, 1332.0, 277.0],
                    c,
                    c,
                );
            }
            self.shaded_box([x - hx(2.0), y - hy(2.0), w + hx(4.0), h + hy(4.0)], 0x8000_0000, 0x8000_0000);
            self.shaded_box([x + hx(1.0), y + hy(1.0), w - hx(2.0), h - hy(2.0)], 0x401a_1a1a, 0x401a_1a1a);
            if full == 0 {
                return;
            }
            let fill = [x + hx(1.0), y + hy(1.0), (w - hx(2.0)) * value as f32 / full as f32, h - hy(2.0)];
            if is_full {
                self.shaded_box(fill, 0x8000_53ff, 0x8000_53ff);
            } else if value > 0 {
                self.shaded_box(fill, 0x8000_d2ff, 0x8000_8aff);
            }
        }

        /// TOMenuDrawCrossStatusPlayerPlate (8ff490) for a character: the plate (with its running pattern in the
        /// party), the name, HP and MP, the sphere level and the AP to the next.
        pub(in super::super) fn player_plate(&mut self, s: &super::PlayerPlate, x: f32, y: f32) {
            let running = |d: &mut Self| {
                let (w, h) = (hx(250.0), hy(64.0));
                d.pattern([x, y, w, h], [0.0, 64.0], [50.0, -20.0], 0x00c5_6870, 0x1ac5_6870);
                d.pattern([x + w, y, w, h], [250.0, 64.0], [50.0, -20.0], 0x1ac5_6870, 0x00c5_6870);
                d.pattern([x, y, w, h], [300.0, 64.0], [-80.0, -10.0], 0x00c5_6870, 0x33c5_6870);
                d.pattern([x + w, y, w, h], [550.0, 64.0], [-80.0, -10.0], 0x33c5_6870, 0x00c5_6870);
            };
            if s.aeon.is_some() {
                let uv = [0.0, 0.0, 1.0, 71.0 / 1024.0];
                self.summon_strip([x, y, hx(1110.0), hy(70.0)], uv);
            } else if s.in_party {
                self.shape(-3, [x, y, hx(1110.0), hy(72.0)], [0.0, 0.0, 1110.0, 72.0], PLAIN, PLAIN);
                running(self);
            } else {
                self.shape(-3, [x, y, hx(1110.0), hy(72.0)], [0.0, 700.0, 1110.0, 772.0], PLAIN, PLAIN);
            }
            self.shape(
                -3,
                [hx(1090.0) + x, y, hx(415.0), hy(70.0)],
                [689.0, 618.0, 1104.0, 688.0],
                PLAIN,
                PLAIN,
            );
            if s.aeon.is_some() {
                running(self);
            }
            self.c.finish();
            if let Some(a) = &s.aeon {
                match &a.fallen {
                    // 8ceb00.
                    Some(plate) => self.aeon_plate(plate, x.trunc(), y.trunc()),
                    None => self.name_and_points(s, x, y),
                }
                self.overdrive_part(a.overdrive, x, y);
                return;
            }
            self.name_and_points(s, x, y);
            self.level_part(s, x, y);
        }

        /// The overdrive of an aeon's plate.
        fn overdrive_part(&mut self, (value, full): (i32, i32), x: f32, y: f32) {
            self.shape(
                -1,
                [hx(1102.0) + x, hy(4.0) + y, hx(332.0), hy(32.0)],
                [274.0, 61.0, 606.0, 93.0],
                PLAIN,
                PLAIN,
            );
            self.shape(
                400,
                [hx(1136.0) + x, hy(8.0) + y, hx(201.0), hy(24.0)],
                [0.0625, 0.456_054_7, 0.334_960_94, 0.492_187_5],
                PLAIN,
                PLAIN,
            );
            self.bar([hx(1130.0) + x, hy(40.0) + y, hx(350.0), hy(8.0)], value, full);
            self.c.finish();
        }

        /// The plate's name, HP and MP.
        fn name_and_points(&mut self, s: &super::PlayerPlate, x: f32, y: f32) {
            let f = self.f;
            f.text(self.c, &s.name, [hx(160.0) + x, hy(9.0) + y], s.name_colour, 0.82);
            let eleventh = self.language == ELEVENTH;
            let (dx, dy, dn) = if eleventh { (22.0, 1.0, 11.0) } else { (0.0, 0.0, 0.0) };
            self.shape(
                0x21,
                [hx(490.0) + x, hy(7.0) + y, hx(dx + 61.5), hy(dy + 23.0)],
                [0.347_656_25, 0.014_648_437_5, (dx + 436.0) / 1024.0, (dy + 41.0) / 1024.0],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            // 901660 (the easy string) of sprintf("%5d/%5d").
            let hp = format!("{:5}/{:5}", s.hp.0, s.hp.1);
            f.easy_text(self.c, &hp, [hx(604.0) + x + dn, hy(8.0) + y], NUMBER, 0.68, 0.0, self.language);
            self.shape(
                0x22,
                [hx(540.0) + x, hy(34.0) + y, hx(dx + 49.0), hy(23.0)],
                [0.498_046_88, 0.014_648_437_5, (dx + 570.0) / 1024.0, 0.040_039_062],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            let mp = format!("{:4}/{:4}", s.mp.0, s.mp.1);
            f.easy_text(self.c, &mp, [hx(625.0) + x + dn, hy(36.0) + y], NUMBER, 0.68, 0.0, self.language);
        }

        /// A character's plate: the sphere level and the AP to the next.
        fn level_part(&mut self, s: &super::PlayerPlate, x: f32, y: f32) {
            let f = self.f;
            let eleventh = self.language == ELEVENTH;
            let dx = if eleventh { 22.0 } else { 0.0 };
            self.shape(
                200,
                [hx(1096.0) + x, hy(2.0) + y, hx(384.0), hy(28.0)],
                [0.367_187_5, 0.124_023_44, 0.742_187_5, 0.152_343_75],
                PLAIN,
                PLAIN,
            );
            self.shape(
                -1,
                [hx(844.0) + x, hy(28.0) + y, hx(208.0), hy(33.0)],
                [0.0, 603.0, 208.0, 636.0],
                PLAIN,
                PLAIN,
            );
            self.shape(0x3d, [hx(1038.0) + x, y - hy(3.0), hx(75.0), hy(75.0)], SIGN, PLAIN, PLAIN);
            let (a, b, c, d) = if eleventh { (-35.0, 20.0, -10.0, 25.0) } else { (0.0, 0.0, 0.0, 0.0) };
            self.shape(
                0x3d,
                [hx(c + 952.0) + x, hy(35.0) + y, hx(d + 117.0), hy(26.0)],
                [(a + 834.0) / 1024.0, 0.082_031_25, (b + 978.0) / 1024.0, 0.113_281_25],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            let level = digits(s.level);
            let w = f.width(&level, 0.68);
            f.text(self.c, &level, [hx(1076.0) + x - w * 0.5, hy(16.0) + y], colour::WHITE, 0.68);
            self.shape(
                200,
                [hx(1348.0) + x, hy(34.0) + y, hx(dx + 55.0), hy(28.0)],
                [0.373_046_88, 0.075_195_31, (dx + 434.0) / 1024.0, 0.102_539_06],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            f.number(self.c, s.ap_left, hx(1333.0) + x, hy(28.0) + y, NUMBER, 0.68);
            self.c.finish();
        }

        /// TkMn2MainStatusPlayerStatus: the eight stats in two columns, coming up with the window; the buttons'
        /// line at the bottom.
        fn stats(&mut self, s: &StatusView, way: i32, lower: i32) {
            let m = (ratio_back(way) * 0xd0) >> 12;
            let (mut x, mut y) = (hx(210.0).trunc() as i32, hy(552.0).trunc() as i32);
            for (i, (label, value)) in s.stats.iter().enumerate() {
                if i == 4 {
                    (x, y) = (hx(970.0).trunc() as i32, hy(552.0).trunc() as i32);
                }
                let at = [x as f32, (y + move_down(m, i as i32 & 3) + lower) as f32];
                self.stat(at, label, *value);
                y = (hy(81.0) + y as f32).trunc() as i32;
            }
            let Some(text) = &s.buttons else { return };
            let f = self.f;
            let wide = hx(80.0) + f.width(text, 0.78);
            let width = if wide <= hx(660.0) { hx(740.0) } else { hx(80.0) + wide };
            let x = hx(1806.0) - width;
            let icon_x = (width - wide) * 0.5 + x;
            self.plate(2, [x, hy(925.0), width, hy(48.0)]);
            self.shape(
                0xf3,
                [icon_x, hy(920.0), hx(64.0), hy(64.0)],
                [0.926_757_8, 0.228_515_62, 0.999_023_44, 0.301_757_8],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            f.text(self.c, text, [hx(80.0) + icon_x, hy(928.0)], colour::WHITE, 0.78);
        }

        /// 8c1490: a stat on its plate, its value in the sign.
        fn stat(&mut self, at: [f32; 2], label: &[u8], value: i32) {
            let [x, y] = at;
            self.plate(0xe, [x, y, hx(740.0), hy(60.0)]);
            self.shape(200, [hx(596.0) + x, y - hy(8.0), hx(80.0), hy(80.0)], SIGN, PLAIN, PLAIN);
            self.c.finish();
            let f = self.f;
            let w = f.width(label, 0.78);
            f.text_shadowed(self.c, label, [(hx(740.0) - w) * 0.5 + x, hy(8.0) + y], colour::WHITE, 0.78);
            let n = digits(value);
            let w = f.width(&n, 0.68);
            f.text(self.c, &n, [hx(637.0) + x - w * 0.5, hy(15.0) + y], colour::WHITE, 0.68);
            self.c.finish();
        }

        /// 8d4170: the ground over the stats while the pages are up.
        fn cover(&mut self, cover: i32) {
            self.cover_from(cover, hy(254.0).trunc());
        }

        /// 8d4170 with its top (kind 4: 0x25; others HD 254, kind 1 HD 310).
        pub(in super::super) fn cover_from(&mut self, cover: i32, top: f32) {
            let c = ((cover as u32) >> 5) << 24;
            if c == 0 {
                return;
            }
            let c = c | 0x0080_8080;
            self.shape(
                -2,
                [0.0, top, 512.0, (416.0 - top) - hy(80.0)],
                [0.0, top * 1024.0 / 416.0, 1920.0, 948.148_1],
                c,
                c,
            );
        }

        /// 8d2790: a page: its title, its entries two a row sliding in from below (out to the sides when it
        /// closes).
        pub(in super::super) fn status_page(&mut self, s: &StatusView, p: &PageView) {
            let eased = if p.step < 0 { FULL - ratio_back(FULL - p.way) } else { ratio_back(p.way) };
            let (aside, down) =
                if p.step < 1 { ((eased * 0x200 / 2) >> 12, 0) } else { (0, (eased * 0x1a0 / 2) >> 12) };
            let alpha = (p.way >> 5) as u32;
            let title_top = s.title_top + if p.aeon { 0x23 } else { 0xc };
            self.titled_plate(p.title, hx(590.0), (down - 8 + title_top) as f32, alpha);
            self.c.finish();
            let f = self.f;
            for (i, entry) in p.entries.iter().enumerate() {
                let row = (i >> 1) as i32;
                let (top, step) = if p.aeon { (375.0, 58.0) } else { (316.0, 63.0) };
                let y = move_down(down, row) as f32 + (hy(top) + hy(step) * row as f32);
                let x = if i & 1 == 0 {
                    hx(210.0) - move_aside(aside, row) as f32
                } else {
                    hx(970.0) + move_aside(aside, row) as f32
                };
                if !(y <= 416.0 && (-512.0..=512.0).contains(&x)) {
                    continue;
                }
                self.plate(0xe, [x, y, hx(740.0), hy(48.0)]);
                if let Some(e) = entry {
                    // TODrawCrossMenuIconAbilityName (the first page) / TODrawCrossMenuIconCommandName.
                    let (icon_x, text_at, top) =
                        if p.page == 0 { (170.0, [236.0, 10.0], 7.0) } else { (180.0, [240.0, 8.0], 6.0) };
                    let y = y - hy(top);
                    self.icon(e.icon, [x + hx(icon_x), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                    self.c.finish();
                    f.text_shadowed(
                        self.c,
                        &e.name,
                        [x + hx(text_at[0]), y + hy(text_at[1])],
                        colour::WHITE,
                        0.78,
                    );
                }
                self.c.finish();
            }
        }
    }
}
