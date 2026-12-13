//! Making room when the equipment won does not fit the bag (the results module's states 0x1c–0x2b): the bag's
//! pieces on the left, the ones won on the right. A piece of the bag is picked and changes places with one of the
//! right; what stands on the right when the player leaves is gone. Trace: re/spec/discard-equipment.md.

use super::{Ask, FULL, Results, Slide, State, sound, text};
use crate::battle::menu::MenuPad;
use crate::items::{self, EQUIPMENT_SIZE, EQUIPMENT_SLOTS, ItemTables};

/// A piece of equipment's record.
pub type Piece = [u8; EQUIPMENT_SIZE];

/// The equipment record's bytes.
mod piece {
    pub const IN_USE: usize = 2;
    pub const FLAGS: usize = 3;
    pub const OWNER: usize = 4;
    pub const ARMOR: usize = 5;
    pub const WORN_BY: usize = 6;
    pub const SLOTS: usize = 0xb;
    pub const ABILITIES: usize = 0xe;
    /// Nobody wears it.
    pub const NOBODY: u8 = 0xff;
    /// The flag of the pieces no list shows.
    pub const HIDDEN: u8 = 2;
    /// The flags of the pieces that must not be lost (celestial weapons and the like).
    pub const KEPT: u8 = 0xd;
}

/// The characters' weapon and armour in their save records, and the records a change of places goes through.
const WORN: [usize; 2] = [0x2d, 0x2e];
const WEARERS: usize = 18;

/// The rows a list shows.
pub const ROWS: usize = 6;
/// How a page slides in a frame, and a single row.
const PAGE_STEP: i32 = 0x111;
const ROW_STEP: i32 = 0x333;

/// The pad's buttons.
mod pad {
    pub const PAGE_UP: u16 = 1;
    pub const PAGE_DOWN: u16 = 2;
    pub const CONFIRM: u16 = 0x20;
    pub const CANCEL: u16 = 0x40;
    pub const DONE: u16 = 0x100;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
}

/// The window's states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// After a battle (the script's scene "scene6" starts too, which nothing of this module draws).
    Open,
    /// On its own, for a treasure.
    OpenAlone,
    Come,
    Shown,
    Browse,
    Scroll,
    Refuse,
    Refused,
    Pick,
    Change,
    ChangeScroll,
    Unpick,
    ChangeRefuse,
    ChangeRefused,
    Go,
    Gone,
}

/// The window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Discard {
    /// The bag's slots listed: the empty ones too, the hidden pieces not (MsGetSaveWeaponList).
    pub list: Vec<u16>,
    /// The first row shown and the one a slide goes to.
    pub top: i32,
    pub next_top: i32,
    /// The slide's way left (its sign the direction) and what it runs a frame.
    pub scroll: i32,
    scroll_step: i32,
    /// The side the hand is on (0 the bag, 1 the pieces won) and the row on each.
    pub side: usize,
    pub rows: [i32; 2],
    /// A piece of the bag is picked: the hand is on the other side.
    pub picked: bool,
    pub slide: Slide,
    /// The screen's frames (the picked piece's hand blinks by bit 1).
    pub frames: u32,
}

fn record(image: &[u8], slot: u16) -> Piece {
    let at = items::offset::EQUIPMENT + usize::from(slot) * EQUIPMENT_SIZE;
    image.get(at..at + EQUIPMENT_SIZE).map_or([0; EQUIPMENT_SIZE], |r| r.try_into().unwrap())
}

/// The bag's slots without a piece in them (the hidden pieces count as pieces: 7abc60).
pub(super) fn room(image: &[u8]) -> usize {
    (0..EQUIPMENT_SLOTS as u16).filter(|&i| record(image, i)[piece::IN_USE] == 0).count()
}

/// The ones won, up to the six rows with empty ones (TkBtlEndInit clears the records past the count).
pub(super) fn six(won: &mut Vec<Piece>) {
    while won.len() < ROWS {
        won.push([0; EQUIPMENT_SIZE]);
    }
}

/// 7ab9f0 for a slot of the bag and a piece won: they change places. Who wore the bag's piece wears nothing.
fn change_places(image: &mut [u8], slot: u16, won: &mut Piece) {
    let at = items::offset::EQUIPMENT + usize::from(slot) * EQUIPMENT_SIZE;
    let Some(held) = image.get_mut(at..at + EQUIPMENT_SIZE) else { return };
    held.swap_with_slice(won);
    for chr in 0..WEARERS {
        for worn in WORN {
            let at = super::record(chr) + worn;
            if image.get(at).is_some_and(|&b| u16::from(b) == slot) {
                image[at] = piece::NOBODY;
                won[piece::WORN_BY] = piece::NOBODY;
            }
        }
    }
}

impl Discard {
    /// TkBtlEndInit: the list, opened on the bag's first empty slot (its fourth row from the top, else the list's
    /// end), else on its start.
    pub(super) fn new(image: &[u8]) -> Discard {
        let list: Vec<u16> = (0..EQUIPMENT_SLOTS as u16)
            .filter(|&i| {
                let r = record(image, i);
                r[piece::IN_USE] == 0 || r[piece::FLAGS] & piece::HIDDEN == 0
            })
            .collect();
        let count = list.len() as i32;
        let empty = list.iter().position(|&i| record(image, i)[piece::IN_USE] == 0).map(|i| i as i32);
        let mut top = empty.map_or(0, |i| i - 3);
        // (The sum is compared as it is, below 0 too.)
        if count <= top + 6 {
            top = count - 7;
        }
        let top = top.max(0);
        let row = (empty.unwrap_or(0) - top).clamp(0, 5);
        Discard { list, top, next_top: top, rows: [row, 0], ..Discard::default() }
    }

    fn count(&self) -> i32 {
        self.list.len() as i32
    }

    fn bag_slot(&self) -> Option<u16> {
        self.list.get((self.top + self.rows[0]) as usize).copied()
    }

    /// 8bda80: the piece under the hand (while one is picked, the picked one's).
    fn under_hand(&self, image: &[u8], won: &[Piece]) -> Piece {
        let side = if self.picked { usize::from(self.side == 0) } else { self.side };
        if side == 0 {
            self.bag_slot().map_or([0; EQUIPMENT_SIZE], |s| record(image, s))
        } else {
            won.get(self.rows[1] as usize).copied().unwrap_or([0; EQUIPMENT_SIZE])
        }
    }

    /// Run the slide; whether it has ended (the row it went to is then the first).
    fn run_slide(&mut self) -> bool {
        if self.scroll < 1 {
            self.scroll += self.scroll_step;
            if self.scroll < 0 {
                return false;
            }
        } else if self.scroll - self.scroll_step > 0 {
            self.scroll -= self.scroll_step;
            return false;
        }
        self.scroll = 0;
        self.top = self.next_top;
        true
    }

    /// A row up or down in the bag's list; whether the list slides for it. (Out: the click.)
    fn bag_row(&mut self, by: i32, out: &mut Vec<Ask>) -> bool {
        self.rows[0] += by;
        if (0..ROWS as i32).contains(&self.rows[0]) {
            out.push(Ask::Play(sound::CONFIRM));
            return false;
        }
        self.rows[0] = if by < 0 { 0 } else { 5 };
        if by < 0 && self.top < 1 || by > 0 && self.count() - 7 < self.top {
            return false;
        }
        self.top += by;
        self.next_top = self.top;
        (self.scroll, self.scroll_step) = (by * FULL, ROW_STEP);
        out.push(Ask::Play(sound::CONFIRM));
        true
    }

    /// A row up or down among the six won.
    fn won_row(&mut self, by: i32, out: &mut Vec<Ask>) {
        self.rows[1] += by;
        if (0..ROWS as i32).contains(&self.rows[1]) {
            out.push(Ask::Play(sound::CONFIRM));
        } else {
            self.rows[1] = self.rows[1].clamp(0, 5);
        }
    }

    /// Six rows up or down in the bag's list; whether it slides.
    fn page(&mut self, up: bool, out: &mut Vec<Ask>) -> bool {
        let to = if up {
            (self.top - 6).max(0)
        } else {
            let (to, last) = (self.top + 6, self.count() - 6);
            if last <= to { last.max(0) } else { to }
        };
        self.next_top = to;
        if to == self.top {
            return false;
        }
        out.push(Ask::Play(sound::CONFIRM));
        (self.scroll, self.scroll_step) = (if up { -FULL } else { FULL }, PAGE_STEP);
        true
    }
}

impl Results {
    /// TkBtlEndCheckLegendWeapon: whether a piece that must not be lost stands among those on the right; the
    /// box's text for it (one: with its name; more).
    fn kept_piece(&mut self) -> bool {
        let kept = |p: &&Piece| p[piece::IN_USE] != 0 && p[piece::FLAGS] & piece::KEPT != 0;
        let found: Vec<Piece> =
            self.earned.spoils.equipment.iter().take(ROWS).filter(kept).copied().collect();
        self.box_text = if let [one] = found[..] {
            self.box_piece = Some(one);
            text::KEPT_PIECE
        } else {
            text::KEPT_PIECES
        };
        !found.is_empty()
    }

    /// Leave with what stands on the right lost, or say why not.
    fn leave_or_refuse(&mut self, refuse: Step, out: &mut Vec<Ask>) -> Step {
        if self.kept_piece() {
            out.push(Ask::Play(sound::REFUSE));
            refuse
        } else {
            out.push(Ask::Play(sound::CONFIRM));
            Step::Go
        }
    }

    /// A frame of the window in state `step`: the next state, and whether the frame goes on with it.
    pub(super) fn discard_step(&mut self, step: Step, image: &mut [u8], out: &mut Vec<Ask>) -> (State, bool) {
        let MenuPad { held, pressed, repeat, .. } = self.pad;
        let any = pressed != 0;
        let stay = (State::Discard(step), false);
        let next = |s| (State::Discard(s), false);
        let on = |s| (State::Discard(s), true);
        match step {
            Step::Open | Step::OpenAlone => {
                self.discard.slide.speed = 0x80;
                self.help = text::MAKE_ROOM;
                next(Step::Come)
            }
            Step::Come => {
                if self.discard.slide.full() {
                    return next(Step::Shown);
                }
                stay
            }
            Step::Shown | Step::Unpick => {
                if step == Step::Unpick {
                    self.discard.picked = false;
                }
                next(Step::Browse)
            }
            Step::Browse => {
                if pressed & pad::DONE != 0 {
                    return on(self.leave_or_refuse(Step::Refuse, out));
                }
                if pressed & pad::CONFIRM != 0 {
                    let under = self.discard.under_hand(image, &self.earned.spoils.equipment);
                    if under[piece::WORN_BY] == piece::NOBODY {
                        out.push(Ask::Play(sound::CONFIRM));
                        return next(Step::Pick);
                    }
                    out.push(Ask::Play(sound::REFUSE));
                    return stay;
                }
                if pressed & pad::CANCEL != 0 {
                    out.push(Ask::Play(sound::REFUSE));
                    return stay;
                }
                let d = &mut self.discard;
                if repeat & (pad::UP | pad::DOWN) != 0 {
                    let by = if repeat & pad::UP != 0 { -1 } else { 1 };
                    if d.side != 0 {
                        d.won_row(by, out);
                        return stay;
                    }
                    return if d.bag_row(by, out) { on(Step::Scroll) } else { stay };
                }
                if pressed & (pad::LEFT | pad::RIGHT) != 0 {
                    let side = usize::from(pressed & pad::LEFT == 0);
                    if d.side != side {
                        d.side = side;
                        out.push(Ask::Play(sound::CONFIRM));
                    }
                    return stay;
                }
                // (Only with nothing else held down.)
                if d.side == 0
                    && (repeat & pad::PAGE_UP != 0 && held == pad::PAGE_UP && d.page(true, out)
                        || repeat & pad::PAGE_DOWN != 0 && held == pad::PAGE_DOWN && d.page(false, out))
                {
                    return on(Step::Scroll);
                }
                stay
            }
            Step::Scroll => {
                if self.discard.run_slide() {
                    return on(Step::Browse);
                }
                stay
            }
            Step::Refuse | Step::ChangeRefuse => {
                self.box_open.speed = 0x200;
                next(if step == Step::Refuse { Step::Refused } else { Step::ChangeRefused })
            }
            Step::Refused | Step::ChangeRefused => {
                if !any || !self.box_open.full() {
                    return stay;
                }
                self.box_open.speed = -0x200;
                if step == Step::ChangeRefused {
                    return next(Step::Change);
                }
                self.discard.top = self.discard.next_top;
                next(Step::Browse)
            }
            Step::Pick => {
                self.discard.picked = true;
                on(Step::Change)
            }
            Step::Change => {
                if pressed & pad::DONE != 0 {
                    return on(self.leave_or_refuse(Step::ChangeRefuse, out));
                }
                if pressed & pad::CANCEL != 0 {
                    out.push(Ask::Play(sound::CANCEL));
                    return on(Step::Unpick);
                }
                if pressed & pad::CONFIRM != 0 {
                    // (The bag's piece as it is, whichever side the picked one is on.)
                    let slot = self.discard.bag_slot();
                    let held = slot.map_or([0; EQUIPMENT_SIZE], |s| record(image, s));
                    if held[piece::WORN_BY] != piece::NOBODY && held[piece::IN_USE] != 0 {
                        out.push(Ask::Play(sound::REFUSE));
                        return stay;
                    }
                    out.push(Ask::Play(sound::CONFIRM));
                    let won = self.earned.spoils.equipment.get_mut(self.discard.rows[1] as usize);
                    if let (Some(slot), Some(won)) = (slot, won) {
                        change_places(image, slot, won);
                    }
                    return on(Step::Unpick);
                }
                let d = &mut self.discard;
                if repeat & (pad::UP | pad::DOWN) != 0 {
                    let by = if repeat & pad::UP != 0 { -1 } else { 1 };
                    if d.side == 0 {
                        d.won_row(by, out);
                        return stay;
                    }
                    return if d.bag_row(by, out) { on(Step::ChangeScroll) } else { stay };
                }
                if d.side != 0
                    && (repeat & pad::PAGE_UP != 0 && d.page(true, out)
                        || repeat & pad::PAGE_DOWN != 0 && d.page(false, out))
                {
                    return on(Step::ChangeScroll);
                }
                stay
            }
            Step::ChangeScroll => {
                if self.discard.run_slide() {
                    return on(Step::Change);
                }
                stay
            }
            Step::Go => {
                self.fade.speed = -0x80;
                self.discard.slide.speed = -0x80;
                next(Step::Gone)
            }
            Step::Gone => {
                if self.discard.slide.at == 0 {
                    return (State::Leave, false);
                }
                stay
            }
        }
    }
}

/// A piece as a row shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceView {
    pub icon: u8,
    pub name: Vec<u8>,
    /// Its name is grey (worn, on the left; not to be lost, on the right).
    pub grey: bool,
    pub worn: bool,
}

/// The window as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscardView {
    pub slide: Slide,
    /// The bag's rows by their place in the list (none: no piece there), and how many the list has.
    pub bag: Vec<Option<PieceView>>,
    pub won: Vec<Option<PieceView>>,
    pub top: i32,
    pub next_top: i32,
    pub scroll: i32,
    pub side: usize,
    pub rows: [i32; 2],
    pub picked: bool,
    pub blink: bool,
    /// The slots of the piece under the hand: each its auto-ability's icon and name.
    pub slots: Vec<Option<(u8, Vec<u8>)>>,
    /// What the buttons do.
    pub buttons: [Vec<u8>; 2],
}

/// A piece's name, in the text variant.
pub(super) fn piece_name(items: &ItemTables, p: &Piece, variant: bool) -> Vec<u8> {
    items.equipment_name_text(u16::from_le_bytes([p[0], p[1]]), p[piece::OWNER], variant)
}

impl Discard {
    pub(super) fn view(
        &self,
        items: &ItemTables,
        image: &[u8],
        won: &[Piece],
        buttons: [Vec<u8>; 2],
    ) -> DiscardView {
        let variant = items::text_variant(image);
        let row = |p: &Piece, grey: bool| {
            (p[piece::IN_USE] != 0).then(|| PieceView {
                icon: p[piece::OWNER].wrapping_mul(2).wrapping_add(1).wrapping_add(p[piece::ARMOR]),
                name: piece_name(items, p, variant),
                grey,
                worn: p[piece::OWNER] == p[piece::WORN_BY],
            })
        };
        let bag = |&slot: &u16| {
            let p = record(image, slot);
            row(&p, p[piece::WORN_BY] != piece::NOBODY)
        };
        let shown = self.under_hand(image, won);
        let ability = |k: usize| {
            let at = piece::ABILITIES + k * 2;
            let id = u16::from_le_bytes([shown[at], shown[at + 1]]);
            (id != 0 && id != 0xff).then(|| {
                let icon =
                    items.abilities.record(u32::from(id & 0xfff)).and_then(|r| r.bytes.get(0x68).copied());
                let name = ItemTables::text_bytes(&items.abilities, id, 0).unwrap_or_default().to_vec();
                (icon.unwrap_or(0), name)
            })
        };
        let abilities: [Option<(u8, Vec<u8>)>; 4] = std::array::from_fn(ability);
        // (MsCalcWeaponCap: never fewer slots than abilities.)
        let held = abilities.iter().flatten().count();
        let slots = if shown[piece::IN_USE] != 0 { usize::from(shown[piece::SLOTS]).max(held) } else { 0 };
        DiscardView {
            slide: self.slide,
            bag: self.list.iter().map(bag).collect(),
            won: won.iter().take(ROWS).map(|p| row(p, p[piece::FLAGS] & piece::KEPT != 0)).collect(),
            top: self.top,
            next_top: self.next_top,
            scroll: self.scroll,
            side: self.side,
            rows: self.rows,
            picked: self.picked,
            blink: self.frames >> 1 & 1 != 0,
            slots: abilities.into_iter().take(slots).collect(),
            buttons,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Earned, Opening};
    use super::*;
    use crate::battle::BattleTables;

    fn slot_at(slot: usize) -> usize {
        items::offset::EQUIPMENT + slot * EQUIPMENT_SIZE
    }

    /// A save whose slots but `empty` hold a piece nobody wears, its number in its name.
    fn bag(empty: &[usize]) -> Vec<u8> {
        let mut image = vec![0u8; 0x8000];
        for slot in (0..EQUIPMENT_SLOTS).filter(|s| !empty.contains(s)) {
            let r = &mut image[slot_at(slot)..slot_at(slot) + EQUIPMENT_SIZE];
            (r[0], r[piece::IN_USE], r[piece::WORN_BY]) = (slot as u8, 1, piece::NOBODY);
        }
        // Nobody wears anything.
        for chr in 0..WEARERS {
            for worn in WORN {
                image[super::super::record(chr) + worn] = piece::NOBODY;
            }
        }
        image
    }

    fn won(flags: &[u8]) -> Earned {
        let mut e = Earned::default();
        for (i, &f) in flags.iter().enumerate() {
            let mut p = [0u8; EQUIPMENT_SIZE];
            (p[0], p[1], p[piece::IN_USE], p[piece::FLAGS]) = (i as u8, 0x40, 1, f);
            p[piece::WORN_BY] = piece::NOBODY;
            e.spoils.equipment.push(p);
        }
        e
    }

    /// The game's battle tables (the screen's points need them; None without the game's files).
    fn tables() -> Option<&'static BattleTables> {
        static TABLES: std::sync::OnceLock<Option<std::sync::Arc<BattleTables>>> = std::sync::OnceLock::new();
        let load = || {
            let mut vfs = aerugo_vfs::Vfs::new();
            vfs.mount_install(&aerugo_vfs::install_from_env()?).ok()?;
            BattleTables::load(&vfs, aerugo_vfs::Language::English)
        };
        TABLES.get_or_init(load).as_deref()
    }

    /// A frame with `pad` gone down (or nothing); what it asked.
    fn press(r: &mut Results, image: &mut [u8], pad: u16) -> Vec<Ask> {
        r.step(tables().unwrap(), image, (pad, pad), 1.0 / 30.0)
    }

    fn until(r: &mut Results, image: &mut [u8], step: Step) -> usize {
        (0..200)
            .position(|_| {
                let there = r.state == State::Discard(step);
                if !there {
                    press(r, image, 0);
                }
                there
            })
            .expect("the state comes")
    }

    #[test]
    fn the_list_opens_on_the_first_empty_slot() {
        // 8bdb70: the slot's place less 3, the count less 7 near the end; the hand's row within the six.
        let at = |empty: &[usize]| {
            let d = Discard::new(&bag(empty));
            (d.count(), d.top, d.rows[0])
        };
        assert_eq!(at(&[]), (200, 0, 0));
        assert_eq!(at(&[2]), (200, 0, 2));
        assert_eq!(at(&[50, 60]), (200, 47, 3));
        assert_eq!(at(&[199]), (200, 193, 5));
        // Hidden pieces are not listed.
        let mut image = bag(&[50]);
        image[slot_at(10) + piece::FLAGS] = piece::HIDDEN;
        let d = Discard::new(&image);
        assert_eq!((d.count(), d.top, d.list[10]), (199, 46, 11));
    }

    #[test]
    fn a_treasure_changes_places_and_the_rest_is_lost() {
        if tables().is_none() {
            return;
        }
        let mut image = bag(&[]);
        let mut r = Results::open(won(&[0]), Opening::FullBag, 0, &mut image);
        assert!(r.no_room);
        // The opening's frame, 32 to come in (0x80 each, the last sees it full), one to 0x1f → 0x20.
        assert_eq!(until(&mut r, &mut image, Step::Browse), 34);
        // Down twice, pick the third piece; the hand works the other side.
        for _ in 0..2 {
            assert_eq!(press(&mut r, &mut image, pad::DOWN), [Ask::Play(1)]);
            press(&mut r, &mut image, 0);
        }
        assert_eq!(press(&mut r, &mut image, pad::CONFIRM), [Ask::Play(1)]);
        press(&mut r, &mut image, 0);
        assert!(r.discard.picked && r.discard.side == 0);
        assert_eq!(press(&mut r, &mut image, pad::CONFIRM), [Ask::Play(1)]);
        assert_eq!(image[slot_at(2)..slot_at(2) + 2], [0, 0x40]);
        assert_eq!(r.earned.spoils.equipment[0][0], 2);
        until(&mut r, &mut image, Step::Browse);
        // Done: out, and the module's end.
        assert_eq!(press(&mut r, &mut image, pad::DONE), [Ask::Play(1)]);
        let mut asks = Vec::new();
        for _ in 0..40 {
            asks.extend(press(&mut r, &mut image, 0));
        }
        assert_eq!(asks, [Ask::EventMusic, Ask::Close { fade_in: Some(15) }]);
        assert_eq!(room(&image), 0);
    }

    #[test]
    fn a_kept_piece_is_not_left_behind() {
        if tables().is_none() {
            return;
        }
        let mut image = bag(&[]);
        let mut r = Results::open(won(&[0, 8]), Opening::FullBag, 0, &mut image);
        until(&mut r, &mut image, Step::Browse);
        assert_eq!(press(&mut r, &mut image, pad::DONE), [Ask::Play(3)]);
        assert_eq!((r.state, r.box_text), (State::Discard(Step::Refused), text::KEPT_PIECE));
        assert_eq!(r.box_piece.map(|p| p[0]), Some(1));
        // Any button closes the box, once it is open (8 frames of 0x200).
        press(&mut r, &mut image, pad::UP);
        assert_eq!(r.state, State::Discard(Step::Refused));
        for _ in 0..8 {
            press(&mut r, &mut image, 0);
        }
        press(&mut r, &mut image, pad::UP);
        assert_eq!(r.state, State::Discard(Step::Browse));
        // Cancel only refuses there.
        assert_eq!(press(&mut r, &mut image, pad::CANCEL), [Ask::Play(3)]);
    }

    #[test]
    fn a_worn_piece_is_not_picked() {
        if tables().is_none() {
            return;
        }
        let mut image = bag(&[]);
        image[slot_at(0) + piece::WORN_BY] = 1;
        let mut r = Results::open(won(&[0]), Opening::FullBag, 0, &mut image);
        until(&mut r, &mut image, Step::Browse);
        assert_eq!(press(&mut r, &mut image, pad::CONFIRM), [Ask::Play(3)]);
        assert_eq!(r.state, State::Discard(Step::Browse));
    }

    #[test]
    fn the_list_slides() {
        if tables().is_none() {
            return;
        }
        let mut image = bag(&[]);
        let mut r = Results::open(won(&[0]), Opening::FullBag, 0, &mut image);
        until(&mut r, &mut image, Step::Browse);
        // R2 alone: six rows in steps of 0x111 (the slide's first step in the press's frame).
        press(&mut r, &mut image, pad::PAGE_DOWN);
        assert_eq!((r.discard.top, r.discard.next_top, r.discard.scroll), (0, 6, 0x1000 - 0x111));
        until(&mut r, &mut image, Step::Browse);
        assert_eq!((r.discard.top, r.discard.scroll), (6, 0));
        // Up at the first row: one row in steps of 0x333.
        press(&mut r, &mut image, pad::UP);
        assert_eq!((r.discard.top, r.discard.next_top, r.discard.scroll), (5, 5, 0x333 - 0x1000));
        // To the end: the last six.
        until(&mut r, &mut image, Step::Browse);
        for _ in 0..40 {
            press(&mut r, &mut image, pad::PAGE_DOWN);
            until(&mut r, &mut image, Step::Browse);
        }
        assert_eq!(r.discard.top, 194);
    }

    #[test]
    fn equipment_without_room_waits_for_the_window() {
        if tables().is_none() {
            return;
        }
        // Two pieces, one slot free: neither goes in (186a184), and the page's end opens the window, not the fade.
        let mut image = bag(&[7]);
        let mut r = Results::open(won(&[0, 0]), Opening::Battle, 0, &mut image);
        assert!(r.no_room && room(&image) == 1);
        assert_eq!((r.discard.top, r.discard.rows[0]), (4, 3));
        let mut out = Vec::new();
        for _ in 0..200 {
            let confirm = matches!(r.state, State::WaitNothing | State::WaitPage);
            out.extend(press(&mut r, &mut image, if confirm { pad::CONFIRM } else { 0 }));
            if r.state == State::Discard(Step::Browse) {
                break;
            }
        }
        assert_eq!(r.state, State::Discard(Step::Browse));
        assert_eq!((r.fade.at, r.fade.speed, r.page.at), (FULL, 0x80, 0));
        assert_eq!(r.button, text::NEXT);
        // A room for both: both go in at once.
        let mut image = bag(&[7, 9]);
        let r = Results::open(won(&[0, 0]), Opening::Battle, 0, &mut image);
        assert!(!r.no_room && room(&image) == 0);
    }
}
