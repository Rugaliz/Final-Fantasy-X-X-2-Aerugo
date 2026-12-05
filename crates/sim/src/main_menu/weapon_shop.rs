//! The Weapon Shop (menu module 0xc, c5a820: update TkBtlEndCtrl 8d6e40, draw 8d7560, open 8d7590 (the shop's
//! number), close 8d75b0), menu mode 0x4004_00nn: the only module of its menu (8aa780 starts no top menu).
//!
//! The item shop's bar (Buy, Sell, Exit) over a window of its own (8d83e0: the lines, the owner's plate, what the
//! owner wears beside the piece under the hand, the gil) and the shop's equipment (8d8260) or the equipment held
//! (8d8370). A piece bought is confirmed (8d81d0: the price window and "Are you sure?"), added and paid for, and
//! its owner may put it on at once (the warning when HP or MP would fall); a piece sold is confirmed (8d82d0:
//! "Sell <name>."), dropped and paid for. Trace: re/spec/shops.md.

use super::equip::{YesNo, YesNoView};
use super::items::{
    BarView, OwnerView, PieceView, SlotsView, WORN, bar_layout, equipment, equipment_record, line_frame,
    owner_view, piece_of, slots_of,
};
use super::widgets::{CommandBar, FileList, Underline, WindowAsk};
use super::{HelpRef, PartyList, record, record_at, sound, u8_at, u32_at};
use crate::battle::menu::MenuPad;
use crate::items::{EQUIPMENT_SIZE, ItemTables};

type Piece = [u8; EQUIPMENT_SIZE];

/// The bar's texts and helps (mmain_txt): Buy, Sell, Exit.
const BAR: [u8; 3] = [0x16, 0x17, 0x18];
/// The messages (mmain_txt).
mod text {
    pub const NO_ROOM: u32 = 0x19;
    pub const NO_GIL: u32 = 0x1a;
    pub const SURE: u32 = 0x1b;
    pub const YES: u32 = 0x1c;
    pub const NO: u32 = 0x1d;
    pub const EQUIP: u32 = 0x28;
    /// "Sell <var 0>."
    pub const SELL: u32 = 0x29;
    pub const HP_LOWER: u32 = 0x31;
    pub const MP_LOWER: u32 = 0x32;
    pub const BOTH_LOWER: u32 = 0x33;
    /// The weapon or the armour worn, or a piece that cannot be sold.
    pub const WORN_WEAPON: u32 = 0x34;
    pub const WORN_ARMOUR: u32 = 0x35;
    pub const NOT_SOLD: u32 = 0x36;
}
/// The sound of a purchase or a sale, and of a piece put on.
const PAID: u32 = 0xe;
const PUT_ON: u32 = 0x38;
/// The rows the lists show.
const VISIBLE: u16 = 9;
/// The character records 7abca0 goes through.
const RECORDS: u8 = 18;

/// What the shop asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum WeaponShopAsk {
    Play(u32),
    Help(Option<HelpRef>),
    End,
}

/// A confirm window (8d81d0 buying, 8d82d0 selling): the price window and its "Are you sure?" / "Sell …".
#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    state: u8,
    /// +0x45: 1 yes, −1 no.
    pub result: i8,
    /// +0x5c the piece, +0x60 its price, +0x68 the gil at the opening; +0x6c the piece's id (selling).
    pub piece: Piece,
    pub price: i32,
    pub gil: i32,
    pub id: u16,
    pub selling: bool,
}

impl Confirm {
    fn new(piece: Piece, price: i32, save: &[u8], id: u16, selling: bool) -> Confirm {
        Confirm { state: 0, result: 0, piece, price, gil: crate::items::gil(save), id, selling }
    }

    /// 8d7690 (buying: the piece added and paid for on yes) / 8d7860 (selling). The message window is the
    /// shop's (023cc120).
    fn update(
        &mut self,
        save: &mut [u8],
        message: &mut Option<YesNo>,
        bought: &mut u16,
        out: &mut Vec<WeaponShopAsk>,
    ) {
        loop {
            match self.state {
                0 => {
                    self.state = 1;
                    if self.selling {
                        return;
                    }
                }
                1 => self.state = 2,
                2 => {
                    // (Selling: the piece's name is the message's variable 0, 8c2c60.)
                    let mut w = YesNo::new(if self.selling { text::SELL } else { text::SURE });
                    w.sounds = false;
                    // (Its middle at 493 of the layout: ftol(remap(493) − 208).)
                    w.lower = (crate::ui2d::hd_to_ps2_y(493.0) - 208.0) as i32;
                    *message = Some(w);
                    self.state = 3;
                }
                3 => {
                    let Some(w) = message.as_ref() else { return };
                    if w.result == 0 {
                        return;
                    }
                    let yes = w.result > 0 && w.chosen == 0;
                    if w.result > 0 && !yes {
                        out.push(WeaponShopAsk::Play(sound::MOVE));
                    }
                    // 8e2de0.
                    *message = None;
                    self.state = if yes { 4 } else { 6 };
                }
                4 => {
                    if !self.selling {
                        // MsAddSaveWeapon, MsPayGIL.
                        out.push(WeaponShopAsk::Play(PAID));
                        *bought = crate::items::add_equipment(save, &self.piece).unwrap_or(0xff);
                        crate::items::add_gil(save, -self.price);
                    }
                    self.result = 1;
                    self.state = 5;
                    return;
                }
                6 => {
                    self.result = -1;
                    self.state = 7;
                    return;
                }
                _ => return,
            }
        }
    }
}

/// The Weapon Shop module.
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponShop {
    state: u8,
    /// [0186ab1c] the shop; its equipment as the save holds it (TkMn2GetExcelData of its entries, named, worn by
    /// nobody: 8d94a0), [0186ab10] their count.
    pub shop: u16,
    pub entries: Vec<Piece>,
    /// [0186ab14]: a free equipment record (else nothing can be bought).
    room: bool,
    /// [0186ab18]: the piece just bought.
    bought: u16,
    /// [0186aba0]: the owner of the piece under the hand (−1 none).
    pub owner: i32,
    pub bar: Option<CommandBar>,
    pub bar_line: Underline,
    /// [0186ab00]: the shop's own window (8d83e0).
    pub frame: bool,
    /// [0186aaf0] the buy list, [0186aaf4] the sell list and its entries (DAT 1597770: an equipment id a record,
    /// 0 for none, and whether it may be sold).
    pub buy: Option<FileList>,
    pub sell: Option<FileList>,
    pub sell_items: Vec<(u16, bool)>,
    /// [0186aaf8] / [0186aafc] the confirm windows, [023cc120] the message.
    pub confirm: Option<Confirm>,
    pub message: Option<YesNo>,
    /// The price rate ([01326b6c], percent).
    pub rate: i32,
}

impl WeaponShop {
    /// 8d7590: the shop's number.
    pub fn open(shop: u16, rate: i32) -> WeaponShop {
        WeaponShop {
            state: 0,
            shop,
            entries: Vec::new(),
            room: false,
            bought: 0xff,
            owner: -1,
            bar: None,
            bar_line: Underline::default(),
            frame: false,
            buy: None,
            sell: None,
            sell_items: Vec::new(),
            confirm: None,
            message: None,
            rate,
        }
    }

    /// 8d94a0: whether a record is free, the shop's pieces.
    fn refresh(&mut self, t: &ItemTables, save: &[u8]) {
        self.room = (0..crate::items::EQUIPMENT_SLOTS)
            .any(|i| equipment_record(save, 0x5000 + i as u16)[equipment::IN_USE] == 0);
        self.entries = t.weapon_shop(self.shop);
        for e in &mut self.entries {
            e[equipment::WORN_BY] = 0xff;
        }
    }

    /// 8c2390(0x13): the equipment records in their order, each (id, may be sold) or none (not held, hidden),
    /// up to the last held (one at least).
    fn refresh_sell(&mut self, save: &[u8]) {
        let ids: Vec<u16> = (0..crate::items::EQUIPMENT_SLOTS).map(|i| 0x5000 + i as u16).collect();
        let mut list: Vec<(u16, bool)> = ids
            .iter()
            .map(|&id| {
                let r = equipment_record(save, id);
                if r[equipment::IN_USE] == 0 || r[equipment::FLAGS] & 2 != 0 {
                    (0, false)
                } else {
                    (id, r[equipment::FLAGS] & 0xd == 0 && r[equipment::WORN_BY] == 0xff)
                }
            })
            .collect();
        let last = ids.iter().rposition(|&id| equipment_record(save, id)[equipment::IN_USE] != 0);
        list.truncate(last.map_or(0, |i| i + 1));
        if list.is_empty() {
            list.push((0, false));
        }
        self.sell_items = list;
        if let Some(w) = self.sell.as_mut() {
            w.enabled = Some(self.sell_items.iter().map(|&(id, _)| id != 0).collect());
        }
    }

    /// 8d85d0: a piece may be bought (a free record, the price within the gil).
    fn buyable(&self, t: &ItemTables, save: &[u8], piece: &Piece) -> bool {
        self.room && t.equipment_buy_price(piece, self.rate) <= crate::items::gil(save)
    }

    /// 8d8260: the buy list.
    fn buy_list(&mut self) {
        let mut w = FileList::new(self.entries.len() as u16, VISIBLE, 1);
        w.result = -1;
        self.buy = Some(w);
    }

    /// 8d8370 with 8d9580: the sell list, its hand on the first piece that may be sold.
    fn sell_list(&mut self) {
        let rows = self.sell_items.len() as u16;
        let mut w = FileList::new(rows, VISIBLE, 1);
        w.result = -1;
        w.enabled = Some(self.sell_items.iter().map(|&(id, _)| id != 0).collect());
        let first = self.sell_items.iter().position(|&(_, ok)| ok).unwrap_or(0) as i16;
        w.cursor = first;
        let mut top = first - (VISIBLE >> 1) as i16;
        if i32::from(rows) - i32::from(VISIBLE) <= i32::from(top) {
            top = rows as i16 - VISIBLE as i16;
        }
        w.top = top.max(0);
        w.next_top = w.top;
        self.sell = Some(w);
    }

    /// 8d8450: the sell list from the top again, its hand within its rows.
    fn sell_again(&mut self) {
        let Some(w) = self.sell.as_mut() else { return };
        if i32::from(w.rows) <= i32::from(w.cursor) {
            w.cursor = w.rows as i16 - 1;
        }
        if w.cursor < w.top {
            w.top = w.cursor;
        }
        if i32::from(w.top) + i32::from(w.visible) <= i32::from(w.cursor) {
            w.top = (w.cursor - w.visible as i16 - 1).max(0);
        }
        w.next_top = w.top;
        w.state = 0;
        w.result = 0;
    }

    /// The piece under the sell list's hand.
    fn sell_id(&self) -> u16 {
        self.sell.as_ref().and_then(|w| self.sell_items.get(w.cursor.max(0) as usize)).map_or(0, |e| e.0)
    }

    /// The window of update group 0 (the confirm window), before the module.
    pub fn windows_first(&mut self, save: &mut [u8], out: &mut Vec<WeaponShopAsk>) {
        if let Some(w) = self.confirm.as_mut() {
            w.update(save, &mut self.message, &mut self.bought, out);
        }
    }

    /// TkBtlEndCtrl (8d6e40). `recompute` is MsSetSaveParam of a character.
    pub fn update(
        &mut self,
        t: &ItemTables,
        save: &mut [u8],
        recompute: &mut dyn FnMut(&mut [u8], u8),
        out: &mut Vec<WeaponShopAsk>,
    ) {
        loop {
            match self.state {
                // The reads of set 0x2f's files 0, 2 and 4 (each started once the reader is idle).
                0 | 1 => {
                    self.state += 1;
                    return;
                }
                2 | 3 => {
                    self.state = 4;
                    return;
                }
                4 | 5 => {
                    self.state = 6;
                    return;
                }
                6 => {
                    // 8d94a0, 8d9550, 8d8110 (the bar, 8d83e0 the shop's window).
                    self.refresh(t, save);
                    self.refresh_sell(save);
                    let mut bar = CommandBar::new(3, crate::ui2d::hd_to_ps2_x(1180.0).trunc() as i16, 2);
                    bar.x = crate::ui2d::hd_to_ps2_x(210.0).trunc() as i16;
                    bar.y = crate::ui2d::hd_to_ps2_y(156.0).trunc() as i16;
                    bar.h = crate::ui2d::hd_to_ps2_y(54.0).trunc() as i16;
                    self.bar = Some(bar);
                    self.frame = true;
                    self.buy = None;
                    self.sell = None;
                    self.state = 7;
                }
                7 => self.state = 9,
                8 => {
                    if let Some(b) = self.bar.as_mut() {
                        b.again();
                    }
                    self.state = 9;
                }
                9 => {
                    let Some(b) = self.bar.clone() else { return };
                    match b.cursor {
                        0 => {
                            if self.buy.is_none() {
                                self.buy_list();
                            }
                            self.sell = None;
                        }
                        1 => {
                            if self.sell.is_none() {
                                self.sell_list();
                            }
                            self.buy = None;
                        }
                        _ => {}
                    }
                    if b.result < 0 {
                        self.state = 0x22;
                        continue;
                    }
                    if b.result == 0 {
                        return;
                    }
                    match b.cursor {
                        0 => {
                            self.state = 10;
                            return;
                        }
                        1 => {
                            self.state = 0x17;
                            return;
                        }
                        2 => self.state = 0x22,
                        _ => {
                            self.state = 8;
                            return;
                        }
                    }
                }
                10 | 0xb => {
                    // 8d8420.
                    if let Some(w) = self.buy.as_mut() {
                        w.state = 0;
                        w.result = 0;
                    }
                    self.state = 0xc;
                    return;
                }
                0xc => {
                    let Some(w) = self.buy.as_ref() else { return };
                    if w.result < 0 {
                        self.state = 0xe;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    let piece = self.entries.get(w.cursor.max(0) as usize).copied();
                    if piece.is_some_and(|p| self.buyable(t, save, &p)) {
                        out.push(WeaponShopAsk::Play(sound::MOVE));
                        self.state = 0xd;
                    } else {
                        out.push(WeaponShopAsk::Play(sound::REFUSED));
                        self.state = 0xf;
                    }
                }
                0xd => {
                    self.state = 0x11;
                    return;
                }
                0xe | 0x1b => {
                    self.state = 8;
                    return;
                }
                0xf => {
                    self.message = Some(YesNo::new(if self.room { text::NO_GIL } else { text::NO_ROOM }));
                    self.state = 0x10;
                    return;
                }
                0x10 => {
                    if self.message.as_ref().is_none_or(|m| m.result == 0) {
                        return;
                    }
                    self.message = None;
                    self.state = 0xb;
                    return;
                }
                0x11 => {
                    // 8d81d0.
                    let piece = self.buy.as_ref().and_then(|w| self.entries.get(w.cursor.max(0) as usize));
                    let piece = piece.copied().unwrap_or([0; EQUIPMENT_SIZE]);
                    let price = t.equipment_buy_price(&piece, self.rate);
                    self.confirm = Some(Confirm::new(piece, price, save, 0, false));
                    self.state = 0x12;
                    return;
                }
                0x12 => {
                    let Some(c) = self.confirm.as_ref() else { return };
                    if c.result == 0 {
                        return;
                    }
                    let yes = c.result > 0;
                    // 8d75f0.
                    self.confirm = None;
                    if !yes {
                        self.state = 0xb;
                        return;
                    }
                    self.refresh(t, save);
                    self.refresh_sell(save);
                    self.state = 0x15;
                    return;
                }
                0x15 => {
                    // 8d8520: what putting it on would do to HP and MP.
                    let lower = trial_wear(save, self.bought, recompute);
                    let warning = match lower {
                        1 => text::HP_LOWER,
                        2 => text::MP_LOWER,
                        3 => text::BOTH_LOWER,
                        _ => text::EQUIP,
                    };
                    let mut w = YesNo::new(warning);
                    w.sounds = false;
                    self.message = Some(w);
                    self.state = 0x16;
                    return;
                }
                0x16 => {
                    let Some(w) = self.message.as_ref() else { return };
                    if w.result == 0 {
                        return;
                    }
                    let (result, chosen) = (w.result, w.chosen);
                    self.message = None;
                    if result > 0 {
                        if chosen == 0 {
                            out.push(WeaponShopAsk::Play(PUT_ON));
                            wear(save, self.bought, recompute);
                        } else {
                            out.push(WeaponShopAsk::Play(sound::MOVE));
                        }
                    }
                    self.refresh(t, save);
                    self.refresh_sell(save);
                    self.state = 0xb;
                    return;
                }
                0x17 => {
                    self.sell_again();
                    self.state = 0x19;
                    return;
                }
                0x18 => {
                    self.refresh(t, save);
                    self.refresh_sell(save);
                    self.sell_again();
                    self.state = 0x19;
                    return;
                }
                0x19 => {
                    let Some(w) = self.sell.as_ref() else { return };
                    if w.result < 0 {
                        self.state = 0x1b;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    self.state = 0x1a;
                }
                0x1a => {
                    let ok = self.sell.as_ref().and_then(|w| self.sell_items.get(w.cursor.max(0) as usize));
                    if ok.is_some_and(|e| e.1) {
                        out.push(WeaponShopAsk::Play(sound::MOVE));
                        self.state = 0x1e;
                    } else {
                        out.push(WeaponShopAsk::Play(sound::REFUSED));
                        self.state = 0x1c;
                    }
                    return;
                }
                0x1c => {
                    let id = self.sell_id();
                    let r = equipment_record(save, id);
                    let why = if id == 0 || r[equipment::FLAGS] & 0xd != 0 {
                        text::NOT_SOLD
                    } else if r[equipment::ARMOR] == 0 {
                        text::WORN_WEAPON
                    } else {
                        text::WORN_ARMOUR
                    };
                    self.message = Some(YesNo::new(why));
                    self.state = 0x1d;
                    return;
                }
                0x1d => {
                    if self.message.as_ref().is_none_or(|m| m.result == 0) {
                        return;
                    }
                    self.message = None;
                    self.state = 0x18;
                    return;
                }
                0x1e => {
                    // 8d82d0.
                    let id = self.sell_id();
                    let piece = equipment_record(save, id);
                    let price = t.equipment_sell_price(&piece);
                    self.confirm = Some(Confirm::new(piece, price, save, id, true));
                    self.state = 0x1f;
                    return;
                }
                0x1f => {
                    let Some(c) = self.confirm.as_ref() else { return };
                    if c.result == 0 {
                        return;
                    }
                    if c.result > 0 {
                        // 7abca0 and MsPayGIL(−price).
                        out.push(WeaponShopAsk::Play(PAID));
                        let (id, price) = (c.id, c.price);
                        drop_equipment(save, id);
                        crate::items::add_gil(save, price);
                    }
                    // 8d7630.
                    self.confirm = None;
                    self.state = 0x18;
                    return;
                }
                0x22 => {
                    // TkMn2ArmsRefreshArms (the field reads the save's models), the lists closed.
                    self.buy = None;
                    self.sell = None;
                    self.state = 0x23;
                    return;
                }
                0x23 => {
                    self.state = 0x24;
                    return;
                }
                0x24 => {
                    // 8e36f0 and the module's end (8d75b0: its window closed).
                    self.bar = None;
                    self.frame = false;
                    self.state = 0x25;
                    out.push(WeaponShopAsk::End);
                    return;
                }
                _ => return,
            }
        }
    }

    /// The windows of update group 1 (the bar, the lists, the message), after the module.
    pub fn windows_after(&mut self, input: &MenuPad, save: &[u8], out: &mut Vec<WeaponShopAsk>) {
        let mut asks = Vec::new();
        if let Some(w) = self.bar.as_mut() {
            w.update(input, &|_| true, 0, &mut asks);
            let help = Some(HelpRef::Command(BAR[w.cursor.clamp(0, 2) as usize]));
            relay(asks.drain(..), help, out);
        }
        let chosen = self.bar.as_ref().is_some_and(|b| b.result > 0 && b.cursor != 2);
        // 8d77f0 / 8d79c0: the list while Buy or Sell is chosen, and the owner of the piece under its hand.
        self.owner = -1;
        if let Some(w) = self.buy.as_mut()
            && chosen
        {
            w.update(input, &mut asks);
            relay(asks.drain(..), None, out);
            if w.cursor >= 0
                && let Some(p) = self.entries.get(w.cursor as usize)
            {
                self.owner = i32::from(p[equipment::OWNER]);
            }
        }
        if let Some(w) = self.sell.as_mut()
            && chosen
        {
            w.update(input, &mut asks);
            relay(asks.drain(..), None, out);
            if w.cursor >= 0
                && let Some(&(id, _)) = self.sell_items.get(w.cursor as usize)
                && id != 0
            {
                let r = equipment_record(save, id);
                if r[equipment::IN_USE] != 0 {
                    self.owner = i32::from(r[equipment::OWNER]);
                }
            }
        }
        if let Some(w) = self.message.as_mut() {
            w.update(input, &mut asks);
            relay(asks.drain(..), None, out);
        }
        if let Some(b) = &self.bar {
            line_frame(&mut self.bar_line, b, bar_layout(b).map(|l| l.0));
        }
    }
}

/// 7abca0: a piece no longer held; whoever wore it wears nothing there (pieces 0x7000 and up are worn by none).
fn drop_equipment(save: &mut [u8], id: u16) {
    if id == 0xff {
        return;
    }
    let Some(at) = crate::stats::equipment_at(u32::from(id)) else { return };
    if save.get(at + equipment::IN_USE).is_none_or(|&b| b == 0) {
        return;
    }
    save[at + equipment::IN_USE] = 0;
    if id & 0xf000 == 0x7000 {
        return;
    }
    for chr in 0..RECORDS {
        for slot in WORN {
            if let Some(b) = save.get_mut(record_at(chr) + slot)
                && u16::from(*b) == id & 0xfff
            {
                *b = 0xff;
            }
        }
    }
}

fn hp_mp(save: &[u8], chr: u8) -> (i32, i32) {
    let rec = record_at(chr);
    (u32_at(save, rec + record::HP) as i32, u32_at(save, rec + record::MP) as i32)
}

/// 8c3070: the character's figures again, HP and MP within the new most.
fn refigure(save: &mut [u8], chr: u8, recompute: &mut dyn FnMut(&mut [u8], u8)) {
    recompute(save, chr);
    let rec = record_at(chr);
    for (cur, most) in [(record::HP, record::MAX_HP), (record::MP, record::MAX_MP)] {
        let m = u32_at(save, rec + most);
        if u32_at(save, rec + cur) > m
            && let Some(b) = save.get_mut(rec + cur..rec + cur + 4)
        {
            b.copy_from_slice(&m.to_le_bytes());
        }
    }
}

/// 8d9120: the piece's owner puts it on.
fn wear(save: &mut [u8], id: u16, recompute: &mut dyn FnMut(&mut [u8], u8)) {
    let r = equipment_record(save, id);
    let (chr, kind) = (r[equipment::OWNER], r[equipment::ARMOR]);
    crate::stats::equip(save, chr, i32::from(kind), u32::from(id));
    refigure(save, chr, recompute);
}

/// 8d8520: the piece put on and taken off again; bit 0 HP would fall, bit 1 MP would.
fn trial_wear(save: &mut [u8], id: u16, recompute: &mut dyn FnMut(&mut [u8], u8)) -> u8 {
    let r = equipment_record(save, id);
    let (chr, kind) = (r[equipment::OWNER], r[equipment::ARMOR]);
    let before = hp_mp(save, chr);
    let worn = u8_at(save, record_at(chr) + WORN[usize::from(kind != 0)]);
    crate::stats::equip(save, chr, i32::from(kind), u32::from(id));
    refigure(save, chr, recompute);
    let after = hp_mp(save, chr);
    let lower = u8::from(after.0 < before.0) | u8::from(after.1 < before.1) << 1;
    crate::stats::equip(save, chr, i32::from(kind), u32::from(worn));
    refigure(save, chr, recompute);
    // 8aae90 / 8aaef0.
    let rec = record_at(chr);
    for (at, v) in [(rec + record::HP, before.0), (rec + record::MP, before.1)] {
        if let Some(b) = save.get_mut(at..at + 4) {
            b.copy_from_slice(&(v as u32).to_le_bytes());
        }
    }
    if before.0 != 0
        && let Some(b) = save.get_mut(rec + 0x3d)
    {
        *b = 0;
    }
    lower
}

fn relay(asks: impl Iterator<Item = WindowAsk>, help: Option<HelpRef>, out: &mut Vec<WeaponShopAsk>) {
    for a in asks {
        match a {
            WindowAsk::Play(n) => out.push(WeaponShopAsk::Play(n)),
            WindowAsk::Help => out.push(WeaponShopAsk::Help(help)),
            WindowAsk::Turn(_) => {}
        }
    }
}

/// The tables the view reads.
pub struct ViewTables<'a> {
    pub shops: &'a ItemTables,
    pub items: super::items::Tables<'a>,
    /// mmain_txt (a text and whether its help).
    pub text: &'a dyn Fn(u32) -> Vec<u8>,
    /// status_txt 0x17 (nothing worn).
    pub nothing: Vec<u8>,
}

impl std::fmt::Debug for ViewTables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewTables")
    }
}

impl WeaponShop {
    /// What the shop shows.
    pub fn view(&self, t: &ViewTables, save: &[u8], party: &PartyList) -> WeaponShopView {
        let bar = self.bar.as_ref().and_then(|b| {
            let entries = BAR.iter().map(|&n| ((t.text)(u32::from(n)), true)).collect();
            super::items::bar_view(b, entries, self.bar_line)
        });
        let gil = crate::items::gil(save);
        let list = |w: &FileList, rows: Vec<Option<(PieceView, i32, bool)>>| ListView {
            rows,
            top: w.top,
            next_top: w.next_top,
            scroll: w.scroll,
            cursor: w.cursor,
            result: w.result,
        };
        let buy = self.buy.as_ref().map(|w| {
            let rows = self
                .entries
                .iter()
                .map(|p| {
                    Some((
                        piece_of(t.items, save, p),
                        t.shops.equipment_buy_price(p, self.rate),
                        self.buyable(t.shops, save, p),
                    ))
                })
                .collect();
            list(w, rows)
        });
        let sell = self.sell.as_ref().map(|w| {
            let rows = self
                .sell_items
                .iter()
                .take(usize::from(w.rows))
                .map(|&(id, ok)| {
                    (id != 0).then(|| {
                        let r = equipment_record(save, id);
                        (piece_of(t.items, save, &r), t.shops.equipment_sell_price(&r), ok)
                    })
                })
                .collect();
            list(w, rows)
        });
        // 8d8620: the piece under the hand of the list shown beside what its owner wears of that kind.
        let shown = if let Some(w) = &self.buy {
            self.entries.get(w.cursor.max(0) as usize).copied()
        } else if let Some(w) = &self.sell {
            self.sell_items.get(w.cursor.max(0) as usize).map(|&(id, _)| equipment_record(save, id))
        } else {
            None
        };
        let details = (0..=6).contains(&self.owner).then_some(()).and(shown).map(|p| {
            let chr = self.owner as u8;
            let worn = u8_at(save, record_at(chr) + WORN[usize::from(p[equipment::ARMOR] != 0)]);
            let worn = if worn == 0xff {
                Err(t.nothing.clone())
            } else {
                Ok(slots_of(t.items, save, &equipment_record(save, 0x5000 + u16::from(worn))))
            };
            Details { worn, here: slots_of(t.items, save, &p), selling: self.buy.is_none() }
        });
        let frame = self.frame.then(|| FrameView {
            owner: (0..8).contains(&self.owner).then(|| owner_view(save, party, self.owner as u8)),
            details,
            gil,
        });
        let confirm = self.confirm.as_ref().map(|c| ConfirmView {
            piece: piece_of(t.items, save, &c.piece),
            price: if c.selling { -c.price } else { c.price },
            gil: c.gil,
            selling: c.selling,
        });
        let message = self.message.as_ref().map(|m| {
            let choices = !matches!(m.text, text::NO_ROOM | text::NO_GIL)
                && !matches!(m.text, text::WORN_WEAPON | text::WORN_ARMOUR | text::NOT_SOLD);
            let name = self.confirm.as_ref().map(|c| piece_of(t.items, save, &c.piece).name);
            YesNoView {
                text: super::expand_vars(&(t.text)(m.text), &[name.unwrap_or_default()]),
                yes: if choices { (t.text)(text::YES) } else { Vec::new() },
                no: if choices { (t.text)(text::NO) } else { Vec::new() },
                cursor: m.cursor,
                choices,
                lower: m.lower as f32,
            }
        });
        WeaponShopView {
            bar,
            bar_result: self.bar.as_ref().map_or(0, |b| b.result),
            frame,
            buy,
            sell,
            confirm,
            message,
        }
    }
}

/// A list: its rows (the piece, its price, whether it may be bought or sold; none for an empty record).
#[derive(Debug, Clone, PartialEq)]
pub struct ListView {
    pub rows: Vec<Option<(PieceView, i32, bool)>>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub cursor: i16,
    pub result: i8,
}

/// 8d8620: what the owner wears of the kind (none: the text for it) and the piece under the hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    pub worn: Result<SlotsView, Vec<u8>>,
    pub here: SlotsView,
    pub selling: bool,
}

/// The shop's own window (8d7f50).
#[derive(Debug, Clone, PartialEq)]
pub struct FrameView {
    pub owner: Option<OwnerView>,
    pub details: Option<Details>,
    pub gil: i32,
}

/// TkMn2WeaponBuySellWindow: the piece, its price (negative selling), the gil at the opening.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmView {
    pub piece: PieceView,
    pub price: i32,
    pub gil: i32,
    pub selling: bool,
}

/// What the Weapon Shop shows.
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponShopView {
    pub bar: Option<BarView>,
    pub bar_result: i8,
    pub frame: Option<FrameView>,
    pub buy: Option<ListView>,
    pub sell: Option<ListView>,
    pub confirm: Option<ConfirmView>,
    pub message: Option<YesNoView>,
}

mod paint {
    use super::super::draw::Draw;
    use super::{ConfirmView, Details, FrameView, ListView, WeaponShopView};
    use crate::menu_text::{colour, digits};
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    const NUMBER: u8 = 0x25;
    const ROWS: i32 = 9;

    impl Draw<'_, '_> {
        /// The Weapon Shop's windows: its own, the bar, the list shown, the confirm window, the message.
        pub(in super::super) fn weapon_shop(&mut self, v: &WeaponShopView) {
            if let Some(f) = &v.frame {
                self.weapon_shop_frame(f);
            }
            if let Some(b) = &v.bar {
                self.command_bar(b, false);
            }
            if let Some(l) = &v.buy {
                self.weapon_list(v, l, false);
            }
            if let Some(l) = &v.sell {
                self.weapon_list(v, l, true);
            }
            if let Some(c) = &v.confirm {
                let x = if c.selling { hx(656.0) } else { hx(680.0) };
                self.weapon_confirm(c, x, hy(594.0));
            }
            if let Some(m) = &v.message {
                self.yes_no(m);
            }
            self.c.finish();
        }

        /// 8d7f50: the lines, the owner's plate, the pieces compared, the gil.
        fn weapon_shop_frame(&mut self, f: &FrameView) {
            self.shape(
                -1,
                [hx(970.0), hy(645.0), hx(750.0), hy(2.0)],
                [362.0, 53.0, 462.0, 55.0],
                PLAIN,
                PLAIN,
            );
            self.turned_shape([626.0, 654.0, 690.0, 2.0], [362.0, 53.0, 462.0, 55.0], 1.57, PLAIN);
            self.c.finish();
            self.rules(2);
            self.owner_plate(f.owner.as_ref(), hx(210.0), hy(231.0));
            if let Some(d) = &f.details {
                self.weapon_details(d);
            }
            self.button_data([hx(1390.0), hy(176.0), hx(320.0), hy(32.0)], f.gil);
            self.c.finish();
        }

        /// 8d8620.
        fn weapon_details(&mut self, d: &Details) {
            self.plate(2, [hx(1144.0), hy(295.0), hx(740.0), hy(60.0)]);
            self.title_picture(0x12, [hx(1299.0), hy(310.0), hx(430.0), hy(36.0)]);
            self.c.finish();
            match &d.worn {
                Err(none) => {
                    self.plate(9, [hx(1164.0), hy(231.0), hx(700.0), hy(64.0)]);
                    self.c.finish();
                    let w = self.f.width(none, 0.78);
                    self.f.text_shadowed(
                        self.c,
                        none,
                        [hx(1514.0) - w * 0.5, hy(243.0)],
                        colour::WHITE,
                        0.78,
                    );
                }
                Ok(s) => {
                    self.slot_plates(hx(1144.0), hy(363.0), s);
                    self.plate(9, [hx(1164.0), hy(231.0), hx(700.0), hy(64.0)]);
                    self.c.finish();
                    self.piece(&s.piece, hx(1164.0), hy(231.0));
                }
            }
            self.plate(2, [hx(970.0), hy(659.0), hx(740.0), hy(60.0)]);
            self.title_picture(0x13, [hx(1125.0), hy(671.0), hx(430.0), hy(36.0)]);
            self.c.finish();
            self.slot_plates(hx(970.0), hy(727.0), &d.here);
        }

        /// 8d7aa0 / 8d7d20: the rows (a page turning wipes), the hand, the scroll bar.
        fn weapon_list(&mut self, v: &WeaponShopView, l: &ListView, selling: bool) {
            if selling {
                self.rules(2);
            }
            let y0 = hy(317.0);
            let rows = |d: &mut Self, top: i16, mut y: f32| {
                for i in 0..ROWS {
                    d.weapon_row(l, hx(210.0), y, i + i32::from(top));
                    y += hy(77.0);
                }
            };
            if l.top == l.next_top {
                rows(self, l.top, y0);
            } else {
                let h = (hy(77.0) * ROWS as f32 + hy(10.0)).trunc() as i32;
                let y = hy(312.0).trunc() as i32;
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, y0);
                self.list_clip(y, h, 2, l.scroll);
                rows(self, l.next_top, y0 - hy(77.0) * ROWS as f32 * l.scroll as f32 / 4096.0);
            }
            self.c.set_window_scissor();
            if v.bar_result > 0 {
                // 8d8bb0 / 8d8e60.
                self.hand(hx(339.0), hy(77.0) * f32::from(l.cursor - l.top) + hy(331.0));
            }
            self.scroll_bar(
                [hx(955.0), hy(317.0), hx(10.0), hy(683.0)],
                l.top,
                ROWS as u16,
                l.rows.len() as u16,
            );
            self.c.finish();
        }

        /// 8d8cb0 / 8d8f60: a row: its plate, the price's plate and the price, the piece (greyed when it cannot
        /// be bought or sold).
        fn weapon_row(&mut self, l: &ListView, x: f32, y: f32, i: i32) {
            if i < 0 || i >= l.rows.len() as i32 {
                return;
            }
            self.plate(5, [x, y, hx(740.0), hy(60.0)]);
            self.shape(
                -1,
                [x + hx(460.0), y + hy(3.0), hx(250.0), hy(54.0)],
                [1515.0, 170.0, 1715.0, 228.0],
                PLAIN,
                0x0080_8080,
            );
            self.c.finish();
            let Some(Some((piece, price, ok))) = l.rows.get(i as usize) else { return };
            let p = digits(*price);
            let w = self.f.width(&p, 0.78);
            self.f.text_shadowed(self.c, &p, [x + hx(686.0) - w, y + hy(9.0)], NUMBER, 0.78);
            let col = if *ok { colour::WHITE } else { colour::GREY };
            self.piece_coloured(piece, x - hx(50.0), y, col);
            self.c.finish();
        }

        /// TkMn2WeaponBuySellWindow.
        fn weapon_confirm(&mut self, c: &ConfirmView, x: f32, y: f32) {
            self.plate(10, [x, y, hx(560.0), hy(240.0)]);
            self.shaded_box([x + hx(10.0), y + hy(10.0), hx(540.0), hy(220.0)], 0x40ff_ffff, 0x40ff_ffff);
            self.plate(5, [x + hx(10.0), y + hy(10.0), hx(540.0), hy(60.0)]);
            self.c.finish();
            self.piece(&c.piece, x - hx(85.0), y + hy(10.0));
            self.frame_plate([x + hx(10.0), y + hy(70.0), hx(540.0), hy(160.0)]);
            self.plate(2, [x + hx(13.0), y + hy(73.0), hx(534.0), hy(60.0)]);
            self.title_picture(0x14, [x + hx(65.0), y + hy(85.0), hx(430.0), hy(36.0)]);
            self.c.finish();
            self.button_data([x + hx(24.0), y + hy(137.0), hx(520.0), hy(32.0)], c.price.abs());
            self.button_data(
                [x + hx(24.0), y + hy(187.0), hx(520.0), hy(32.0)],
                (c.gil - c.price).min(999_999_999),
            );
            self.c.finish();
        }
    }
}
