//! The screen after a battle: the characters' rows with the ability points running into their sphere levels, then
//! the items, the equipment and the gil. The spoils are paid here: the battle only leaves them. A bag without room
//! for the equipment is gone through in the window of `discard`, which a treasure opens on its own.

pub mod discard;
pub mod draw;

use crate::battle::BattleTables;
use crate::battle::end::{self, Spoils};
use crate::battle::menu::MenuPad;
use crate::battle::records::Fields;
use crate::items::{self, ItemTables};
use discard::Discard;

/// What a battle leaves for its results screen (DAT 2310ea0: a treasure goes through it too).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Earned {
    pub spoils: Spoils,
    /// The characters' names as the battle had them.
    pub names: Vec<Vec<u8>>,
}

/// How many characters a row can be of.
const CHARACTERS: usize = 8;
/// Sphere levels a character can hold unused.
const LEVELS: u8 = 99;
/// The full way of everything that slides or fades here.
const FULL: i32 = 0x1000;
/// The pad's confirm.
const CONFIRM: u16 = 0x20;

/// The screen's sounds.
mod sound {
    pub const CONFIRM: u32 = 1;
    pub const REFUSE: u32 = 3;
    pub const CANCEL: u32 = 4;
    pub const LEVEL_UP: u32 = 0x17;
    pub const COUNTING: u32 = 0x18;
}

/// The screen's texts.
mod text {
    pub const ABILITY_POINTS: u16 = 0;
    pub const NEXT: u16 = 4;
    pub const EXIT: u16 = 5;
    pub const ITEMS: u16 = 6;
    /// The bag is full (the help line), and what the buttons do there (two lines).
    pub const MAKE_ROOM: u16 = 9;
    pub const MAKE_ROOM_BUTTONS: u16 = 0xa;
    pub const NO_ABILITY_POINTS: u16 = 0x13;
    pub const NO_ITEMS: u16 = 0x14;
    /// A piece that must not be lost is among those left behind ({12:30} its name); several are.
    pub const KEPT_PIECE: u16 = 0x1b;
    pub const KEPT_PIECES: u16 = 0x1c;
}

/// The save's words the screen reads.
mod save {
    pub const PARTY: usize = 0x3d58;
    pub const RECORDS: usize = 0x55cc;
    pub const RECORD_SIZE: usize = 0x94;
    pub const TOWARD: usize = 0x18;
    pub const LEVEL: usize = 0x3b;
}

/// The return mode's bits the screen looks at.
mod mode {
    /// No fanfare first.
    pub const NO_FANFARE: u32 = 1 << 8;
    /// The screen does not fade back in by itself.
    pub const NO_FADE_IN: u32 = 1 << 12;
    /// It fades to white.
    pub const WHITE: u32 = 1 << 13;
}

/// Where a character's row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    WaitingToCome,
    Coming,
    There,
    WaitingToGo,
    Going,
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub slot: usize,
    member: bool,
    pub place: Place,
    /// The frames left to wait, or the way come or gone.
    pub value: i32,
    /// Frames its level-up sign still shows.
    pub level_up: i32,
}

impl Row {
    /// A frame of the row's way; whether it is where it was going.
    fn step(&mut self) -> bool {
        match self.place {
            Place::WaitingToCome => {
                self.value -= 1;
                if self.value < 0 {
                    (self.place, self.value) = (Place::Coming, 0);
                }
            }
            Place::Coming => {
                self.value += ROW_STEP;
                if self.value >= FULL {
                    (self.place, self.value) = (Place::There, FULL);
                }
            }
            Place::WaitingToGo => {
                self.value -= 1;
                if self.value < 0 {
                    (self.place, self.value) = (Place::Going, 0);
                }
            }
            Place::Going => {
                self.value += ROW_STEP;
                if self.value >= FULL {
                    (self.place, self.value) = (Place::Gone, FULL);
                }
            }
            Place::There | Place::Gone => return true,
        }
        false
    }
}

const ROW_STEP: i32 = 0xe3;

/// A value that moves between nothing and full.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slide {
    pub at: i32,
    pub speed: i32,
}

impl Slide {
    fn step(&mut self) {
        self.at = (self.at + self.speed).clamp(0, FULL);
    }

    fn full(self) -> bool {
        self.at == FULL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The scripts' screens first: the fanfare read and started.
    Fanfare,
    FanfareRead,
    FanfareReady,
    FanfareStandby,
    FanfareStart,
    Start,
    Choose,
    RowsCome,
    PointsBegin,
    CountPoints,
    PointsCounted,
    WaitRows,
    RowsGo,
    NothingEarned,
    NothingBox,
    WaitNothing,
    OpenPage,
    BoxGoes,
    PageComes,
    GilBegin,
    CountGil,
    GilCounted,
    WaitPage,
    PageGoes,
    Discard(discard::Step),
    Leave,
    FadeOut,
    Over,
}

/// How the screen opens (8bdeb0, by the menu mode's low byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// 2: after a battle, whose end has started the music.
    Battle,
    /// 1: a treasure did not fit the bag: the discarding alone.
    FullBag,
    /// Any other: the scripts', with the fanfare (whether it is the current music).
    Script { fanfare_on: bool },
}

/// What the screen asks of the field this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Play(u32),
    Stop(u32),
    /// The fanfare is read, and started.
    FanfareRead,
    FanfareStart,
    /// The event's music comes back.
    EventMusic,
    /// The screen closes, and fades in from black over these frames.
    Close {
        fade_in: Option<i16>,
    },
}

/// The screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Results {
    earned: Earned,
    mode: u32,
    state: State,
    /// The battle's return on the field's side still runs ([13270f0]); the host keeps it.
    pub returning: bool,
    pub rows: Vec<Row>,
    pub fade: Slide,
    pub page: Slide,
    pub box_open: Slide,
    box_wait: i32,
    gil_left: i32,
    gil_step: i32,
    help: u16,
    button: u16,
    box_text: u16,
    paid_items: bool,
    pad: MenuPad,
    fanfare_on: bool,
    /// The equipment does not fit (186a184), and the window to make room.
    no_room: bool,
    pub discard: Discard,
    /// The piece the box names.
    box_piece: Option<discard::Piece>,
    /// The running patterns' clock (graphicGetTime) in seconds, a step at a time.
    clock: f32,
}

/// How much of a count runs in a frame.
fn count_step(whole: u32) -> i32 {
    let step = (whole / 0xbd) | 1;
    (if step.is_multiple_of(5) { step + 2 } else { step }) as i32
}

fn record(slot: usize) -> usize {
    save::RECORDS + slot * save::RECORD_SIZE
}

fn level(image: &[u8], slot: usize) -> u8 {
    image.u8_at(record(slot) + save::LEVEL)
}

fn toward(image: &[u8], slot: usize) -> i32 {
    image.i32_at(record(slot) + save::TOWARD)
}

impl Results {
    /// Open the screen on what a battle left. The equipment goes into the save at once when all of it fits.
    pub fn open(mut earned: Earned, opening: Opening, return_mode: u32, image: &mut [u8]) -> Results {
        let party = &image[save::PARTY..save::PARTY + 3];
        let mut rows: Vec<Row> = (0..CHARACTERS)
            .filter(|&s| earned.spoils.appeared[s])
            .enumerate()
            .map(|(k, slot)| Row {
                slot,
                member: party.contains(&(slot as u8)),
                place: Place::WaitingToCome,
                value: k as i32 * 6,
                level_up: 0,
            })
            .collect();
        // The active party comes first (each row keeps its place's wait).
        let mut front = 0;
        for i in 0..rows.len() {
            if front >= 3 {
                break;
            }
            if rows[i].member {
                let wait = (rows[front].value, rows[i].value);
                rows.swap(front, i);
                (rows[front].value, rows[i].value) = wait;
                front += 1;
            }
        }
        // (TkBtlEndInit takes the list before the pieces go into the bag.)
        let discard = Discard::new(image);
        let no_room = discard::room(image) < earned.spoils.equipment.len();
        if !no_room {
            for e in &earned.spoils.equipment {
                items::add_equipment(image, e);
            }
        }
        discard::six(&mut earned.spoils.equipment);
        let gil = earned.spoils.gil;
        Results {
            mode: return_mode,
            returning: false,
            state: match opening {
                Opening::Battle => State::Start,
                Opening::FullBag => State::Discard(discard::Step::OpenAlone),
                Opening::Script { .. } => State::Fanfare,
            },
            rows,
            fade: Slide { at: 0, speed: 0x80 },
            page: Slide::default(),
            box_open: Slide::default(),
            box_wait: 0,
            gil_left: gil,
            gil_step: count_step(gil as u32),
            help: text::ABILITY_POINTS,
            button: text::NEXT,
            box_text: text::NO_ABILITY_POINTS,
            paid_items: false,
            pad: MenuPad::default(),
            fanfare_on: opening == Opening::Script { fanfare_on: true },
            no_room,
            discard,
            box_piece: None,
            clock: 0.0,
            earned,
        }
    }

    fn step_rows(&mut self, image: &[u8]) -> (bool, bool) {
        let (mut all, mut last) = (true, false);
        for row in &mut self.rows {
            let waiting = row.place == Place::WaitingToCome;
            last = row.step();
            all &= last;
            // A character with no room for another level earns nothing.
            if !waiting && level(image, row.slot) >= LEVELS {
                self.earned.spoils.ap[row.slot] = 0;
            }
        }
        (all, last)
    }

    /// A frame of the points running into the levels; whether any are left.
    fn count_points(&mut self, tables: &BattleTables, image: &mut [u8], out: &mut Vec<Ask>) -> bool {
        let mut left = false;
        for row in &mut self.rows {
            let ap = &mut self.earned.spoils.ap[row.slot];
            let need = end::ap_to_next(tables, image, row.slot);
            let step = count_step(need);
            if level(image, row.slot) >= LEVELS {
                *ap = 0;
                continue;
            }
            let part = (*ap).min(step);
            let (need, held) = (need as i32, toward(image, row.slot));
            let mut gain = part;
            if held + gain >= need {
                if level(image, row.slot) == LEVELS - 1 {
                    gain = need - held;
                }
                row.level_up = LEVEL_UP_FRAMES;
                if !out.contains(&Ask::Play(sound::LEVEL_UP)) {
                    out.extend([Ask::Stop(sound::LEVEL_UP), Ask::Play(sound::LEVEL_UP)]);
                }
            }
            end::gain_ap(tables, image, row.slot, gain);
            left |= *ap > step;
            *ap -= part;
        }
        left
    }

    fn count_gil(&mut self, image: &mut [u8]) -> bool {
        let part = self.gil_left.min(self.gil_step);
        let left = self.gil_step < self.gil_left;
        self.gil_left -= part;
        items::add_gil(image, part);
        left
    }

    fn pay_items(&mut self, image: &mut [u8]) {
        if !std::mem::replace(&mut self.paid_items, true) {
            for &(id, n) in &self.earned.spoils.items {
                items::add_item(image, id, i32::from(n));
            }
        }
    }

    /// Pay all that is left at once (the host closes the screen before its own end).
    pub fn pay_all(&mut self, tables: &BattleTables, image: &mut [u8]) {
        let mut unheard = Vec::new();
        while self.count_points(tables, image, &mut unheard) {}
        while self.count_gil(image) {}
        self.pay_items(image);
    }

    /// A frame: the pad's buttons (down, and gone down since the last frame), `seconds` after the last one.
    pub fn step(
        &mut self,
        tables: &BattleTables,
        image: &mut [u8],
        (held, pressed): (u16, u16),
        seconds: f32,
    ) -> Vec<Ask> {
        let mut out = Vec::new();
        self.pad.read(held, pressed, seconds);
        self.clock += seconds;
        let confirm = self.pad.repeat & CONFIRM != 0;
        self.fade.step();
        self.page.step();
        self.discard.slide.step();
        self.discard.frames = self.discard.frames.wrapping_add(1);
        self.box_open.step();
        for row in &mut self.rows {
            row.level_up = (row.level_up - 1).max(0);
        }
        // Some states go on to their next within the frame.
        loop {
            match self.state {
                State::Fanfare => {
                    self.state =
                        if self.mode & mode::NO_FANFARE == 0 { State::FanfareRead } else { State::Start };
                }
                State::FanfareRead => self.state = State::FanfareReady,
                State::FanfareReady => self.state = State::FanfareStandby,
                State::FanfareStandby => {
                    self.state = if self.fanfare_on {
                        State::Start
                    } else {
                        out.push(Ask::FanfareRead);
                        State::FanfareStart
                    };
                }
                State::FanfareStart => {
                    out.push(Ask::FanfareStart);
                    self.state = State::Start;
                }
                State::Start => {
                    self.state = State::Choose;
                    continue;
                }
                State::Choose => {
                    let earned = self.rows.iter().any(|r| self.earned.spoils.ap[r.slot] != 0);
                    self.state = if earned { State::RowsCome } else { State::NothingEarned };
                    continue;
                }
                State::RowsCome => {
                    if self.step_rows(image).0 {
                        self.state = State::PointsBegin;
                    }
                }
                State::PointsBegin => {
                    if self.rows.iter().any(|r| level(image, r.slot) < LEVELS) {
                        out.push(Ask::Play(sound::COUNTING));
                    }
                    self.state = State::CountPoints;
                    continue;
                }
                State::CountPoints => {
                    if !self.count_points(tables, image, &mut out) {
                        self.state = State::PointsCounted;
                    }
                    if confirm {
                        out.push(Ask::Play(sound::CONFIRM));
                        while self.count_points(tables, image, &mut out) {}
                        self.state = State::PointsCounted;
                    }
                }
                State::PointsCounted => {
                    out.push(Ask::Stop(sound::COUNTING));
                    self.state = State::WaitRows;
                }
                State::WaitRows => {
                    if confirm {
                        out.push(Ask::Play(sound::CONFIRM));
                        let n = self.rows.len() as i32;
                        for (i, row) in self.rows.iter_mut().enumerate() {
                            (row.place, row.value) = (Place::WaitingToGo, (n - 1 - i as i32) * 2);
                        }
                        self.state = State::RowsGo;
                    }
                }
                State::RowsGo => {
                    let (all, last) = self.step_rows(image);
                    if last {
                        self.page.speed = 0x80;
                    }
                    if all {
                        self.state = State::OpenPage;
                    }
                }
                State::NothingEarned => {
                    if self.fade.full() {
                        self.box_open.speed = 0x200;
                        self.state = State::NothingBox;
                    }
                }
                State::NothingBox => {
                    if self.box_open.full() {
                        self.state = State::WaitNothing;
                    }
                }
                State::WaitNothing => {
                    if confirm {
                        out.push(Ask::Play(sound::CONFIRM));
                        self.box_open.speed = -0x200;
                        self.page.speed = 0x80;
                        self.state = State::OpenPage;
                    }
                }
                State::OpenPage => {
                    self.box_wait = 0;
                    self.help = text::ITEMS;
                    self.state = State::BoxGoes;
                }
                State::BoxGoes => {
                    if self.box_open.at == 0 {
                        self.box_wait += 1;
                        self.box_text = text::NO_ITEMS;
                        if self.box_wait >= 7 {
                            let s = &self.earned.spoils;
                            if s.items.is_empty() && s.equipment.iter().all(|e| e[2] == 0) {
                                self.box_open.speed = 0x200;
                            }
                            self.state = State::PageComes;
                        }
                    }
                }
                State::PageComes => {
                    if self.page.full() {
                        self.state = State::GilBegin;
                    }
                }
                State::GilBegin => {
                    if self.gil_left != 0 {
                        out.push(Ask::Play(sound::COUNTING));
                    }
                    self.state = State::CountGil;
                    continue;
                }
                State::CountGil => {
                    let left = self.count_gil(image);
                    if !left {
                        self.state = State::GilCounted;
                        continue;
                    }
                    if confirm {
                        out.push(Ask::Play(sound::CONFIRM));
                        while self.count_gil(image) {}
                        self.state = State::GilCounted;
                    }
                }
                State::GilCounted => {
                    out.push(Ask::Stop(sound::COUNTING));
                    if !self.no_room {
                        self.button = text::EXIT;
                    }
                    self.state = State::WaitPage;
                }
                State::WaitPage => {
                    if confirm {
                        out.push(Ask::Play(sound::CONFIRM));
                        self.page.speed = -0x80;
                        self.box_open.speed = -0x200;
                        self.state = if self.no_room {
                            State::Discard(discard::Step::Open)
                        } else {
                            self.fade.speed = -0x80;
                            State::PageGoes
                        };
                    }
                }
                State::PageGoes => {
                    if self.page.at == 0 {
                        self.state = State::Leave;
                    }
                }
                State::Discard(step) => {
                    let (next, on) = self.discard_step(step, image, &mut out);
                    self.state = next;
                    if on {
                        continue;
                    }
                }
                // (872b50: it waits for the battle's return on the field's side, its last task DONE.)
                State::Leave => {
                    if !self.returning {
                        out.push(Ask::EventMusic);
                        self.state = State::FadeOut;
                    }
                }
                State::FadeOut => {
                    if self.fade.at == 0 {
                        self.pay_items(image);
                        let fade_in = (self.mode & mode::NO_FADE_IN == 0).then_some(15);
                        out.push(Ask::Close { fade_in });
                        self.state = State::Over;
                    }
                }
                State::Over => {}
            }
            return out;
        }
    }
}

/// How long a level-up sign shows.
const LEVEL_UP_FRAMES: i32 = 15;

/// A row as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub place: Place,
    pub value: i32,
    pub name: Vec<u8>,
    pub points: i32,
    pub level: u8,
    /// The points to the next level (none left to gain).
    pub next: Option<i32>,
    pub level_up: i32,
}

/// An item or a piece of equipment as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Prize {
    pub icon: u8,
    pub name: Vec<u8>,
    pub count: u8,
}

/// The screen as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultsView {
    /// The running patterns' clock: the game's steps, so that the pictures between them have all of the screen to
    /// carry on with (a list changed in every picture stands still between its steps).
    pub clock: f32,
    pub rows: Vec<RowView>,
    pub items: Vec<Prize>,
    pub equipment: Vec<Prize>,
    pub gil_left: i32,
    pub gil: i32,
    pub fade: i32,
    pub white: bool,
    pub page: Slide,
    pub box_open: i32,
    pub help: Vec<u8>,
    pub button: Vec<u8>,
    pub box_text: Vec<u8>,
    /// The window to make room, while any of it is in.
    pub discard: Option<discard::DiscardView>,
}

impl Results {
    pub fn view(&self, tables: &BattleTables, items: &ItemTables, image: &[u8]) -> ResultsView {
        let variant = items::text_variant(image);
        let words = |table, id: u16| {
            let text = |field| ItemTables::text_bytes(table, id, field).filter(|t| !t.is_empty());
            variant.then(|| text(4)).flatten().or_else(|| text(0)).unwrap_or_default().to_vec()
        };
        let message = |id: u16| words(&items.messages, id);
        let spoils = &self.earned.spoils;
        ResultsView {
            clock: self.clock,
            rows: self
                .rows
                .iter()
                .map(|r| {
                    let level = level(image, r.slot);
                    let need = end::ap_to_next(tables, image, r.slot) as i32;
                    RowView {
                        place: r.place,
                        value: r.value,
                        name: self.earned.names.get(r.slot).cloned().unwrap_or_default(),
                        points: spoils.ap[r.slot],
                        level,
                        next: (level < LEVELS).then(|| need - toward(image, r.slot)),
                        level_up: r.level_up,
                    }
                })
                .collect(),
            items: spoils
                .items
                .iter()
                .map(|&(id, count)| Prize {
                    icon: items
                        .items
                        .record(u32::from(id & 0xfff))
                        .and_then(|r| r.bytes.get(ITEM_ICON).copied())
                        .unwrap_or(0),
                    name: words(&items.items, id),
                    count,
                })
                .collect(),
            equipment: spoils
                .equipment
                .iter()
                .filter(|e| e[2] != 0)
                .map(|e| Prize {
                    icon: e[4] * 2 + 1 + e[5],
                    name: items.equipment_name_text(u16::from_le_bytes([e[0], e[1]]), e[4], variant),
                    count: 1,
                })
                .collect(),
            gil_left: self.gil_left,
            gil: items::gil(image),
            fade: self.fade.at,
            white: self.mode & mode::WHITE != 0,
            page: self.page,
            box_open: self.box_open.at,
            help: message(self.help),
            button: message(self.button),
            box_text: match self.box_piece {
                Some(p) if self.box_text == text::KEPT_PIECE => {
                    named(&message(self.box_text), &discard::piece_name(items, &p, variant))
                }
                _ => message(self.box_text),
            },
            discard: (self.discard.slide.at != 0).then(|| {
                // 8b9f30: the two lines of the text.
                let text = message(text::MAKE_ROOM_BUTTONS);
                let cut = text.iter().position(|&b| b <= 3).unwrap_or(text.len());
                let second = text.get(cut + 1..).unwrap_or_default().to_vec();
                self.discard.view(items, image, &spoils.equipment, [text[..cut].to_vec(), second])
            }),
        }
    }
}

/// A text with the name its {12:30} stands for (TkBtlEndCheckLegendWeapon's macro value 0 of window 7).
fn named(text: &[u8], name: &[u8]) -> Vec<u8> {
    let Some(at) = text.windows(2).position(|w| w == [0x12, 0x30]) else { return text.to_vec() };
    [&text[..at], name, &text[at + 2..]].concat()
}

/// An item's icon in its record.
const ITEM_ICON: usize = 0x14;

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Vec<u8> {
        let mut v = vec![0; 0x8000];
        v[save::PARTY..save::PARTY + 3].copy_from_slice(&[2, 0, 0xff]);
        v
    }

    fn earned() -> Earned {
        let mut e = Earned::default();
        for s in [0, 1, 2] {
            e.spoils.appeared[s] = true;
        }
        e.spoils.gil = 1000;
        e
    }

    #[test]
    fn the_active_party_comes_first() {
        let r = Results::open(earned(), Opening::Battle, 0, &mut image());
        let slots: Vec<usize> = r.rows.iter().map(|r| r.slot).collect();
        assert_eq!(slots, [0, 2, 1]);
        let waits: Vec<i32> = r.rows.iter().map(|r| r.value).collect();
        assert_eq!(waits, [0, 6, 12]);
    }

    #[test]
    fn gil_runs_in_odd_steps() {
        assert_eq!(count_step(0), 1);
        assert_eq!(count_step(1000), 7);
        let mut img = image();
        let mut r = Results::open(earned(), Opening::Battle, 0, &mut img);
        while r.count_gil(&mut img) {}
        assert_eq!((items::gil(&img), r.gil_left), (1000, 0));
    }
}
