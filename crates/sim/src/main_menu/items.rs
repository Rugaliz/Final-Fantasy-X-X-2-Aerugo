//! The Items screen (menu module 3, c5a2fc: update 8c5450, draw 8c5ee0 (the ground), open 8c5f20, sleep 8c6050).
//!
//! A command bar (Use, Sort, Equipment, Key Items: item_txt 0, 1, 9, 2) over a list of two columns. It opens with
//! Use chosen and the item list in hand: an item that heals goes to the window of characters (8c9240) and is used
//! on the one chosen (or on all), again while some are left; the Map and the Rename Card go to their own modules.
//! Sort asks Auto or Manual (the two-choice window): Auto lays the items out in the game's order, Manual swaps
//! two. Key Items shows those held in their order. Cancel in the list gives the bar back; cancel on the bar ends
//! the screen.

use super::widgets::{CommandBar, FileList, ListWindow, TargetWindow, Underline, WindowAsk};
use super::{FULL, PartyList, record_at, sound, u8_at, u16_at, u32_at};
use crate::battle::menu::MenuPad;
use crate::items::{ITEM_SLOTS, offset};

/// The bar's entries (item_txt): Use, Sort, Equipment, Key Items.
const BAR: [u8; 4] = [0, 1, 9, 2];
/// The two-choice window's: Manual then Auto (8c5a7a hands 8e46b0 its texts from the stack upward: item_txt 4,
/// 3; the equipment's 0xd, 0xc).
const SORT_ITEMS: [u8; 2] = [4, 3];
const SORT_EQUIPMENT: [u8; 2] = [0xd, 0xc];

/// An equipment record's bytes (22 a record in the save): +0..2 its name, +2 in use, +3 flags (2 hidden, 1 / 4 /
/// 8 kept from moving), +4 its owner, +5 armour, +6 who wears it (0xff none), +0xb its slots, +0xe four
/// abilities.
pub(super) mod equipment {
    pub const IN_USE: usize = 2;
    pub const FLAGS: usize = 3;
    pub const OWNER: usize = 4;
    pub const ARMOR: usize = 5;
    pub const WORN_BY: usize = 6;
    pub const SLOTS: usize = 0xb;
    pub const ABILITIES: usize = 0xe;
}

/// The character records' weapon and armour (their equipment slots).
pub(super) const WORN: [usize; 2] = [0x2d, 0x2e];
/// The character records 7ab9f0 goes through.
const RECORDS: u8 = 18;

/// The item use sound.
const HEALED: u32 = 0x62;

/// The item order Auto lays the items out in (DAT c87578, traced: up to 0xffff).
const ITEM_ORDER: [u16; 112] = [
    0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2008, 0x2009, 0x2006, 0x2007, 0x200a, 0x200b, 0x200c,
    0x200d, 0x200e, 0x200f, 0x2010, 0x2011, 0x2012, 0x2013, 0x2014, 0x2015, 0x2016, 0x201a, 0x201b, 0x201c,
    0x201d, 0x201e, 0x201f, 0x2020, 0x2021, 0x2022, 0x2017, 0x2018, 0x2019, 0x2023, 0x2024, 0x2025, 0x2026,
    0x2027, 0x2028, 0x2029, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x202f, 0x2030, 0x2031, 0x2032, 0x2033,
    0x2035, 0x2036, 0x2037, 0x2038, 0x2039, 0x203a, 0x203b, 0x203c, 0x203d, 0x203e, 0x203f, 0x2040, 0x2041,
    0x2043, 0x2044, 0x2042, 0x2045, 0x2046, 0x2047, 0x2048, 0x2049, 0x204a, 0x204b, 0x204c, 0x204d, 0x204e,
    0x204f, 0x2050, 0x2051, 0x2052, 0x2053, 0x2054, 0x2055, 0x2056, 0x2057, 0x2058, 0x2059, 0x205a, 0x205b,
    0x205c, 0x205d, 0x205e, 0x205f, 0x2060, 0x2061, 0x2062, 0x2063, 0x2064, 0x2065, 0x2066, 0x2067, 0x2068,
    0x2069, 0x206a, 0x2034, 0x206b, 0x206c, 0x206d, 0x206e, 0x206f,
];

/// An item record's bytes the screen reads (item.bin).
mod item {
    /// Bit 0: may be used from the menu.
    pub const MENU_USE: usize = 0x1c;
    /// Bits 2–3: 1 and 2 for the whole party.
    pub const RANGE: usize = 0x1a;
    /// 0x80 aeons, 0x40 characters, 0x10 its own window (the Rename Card), 8 its own module (the Map).
    pub const TARGETS: usize = 0x22;
    /// 2 MP, 3 HP and MP, else HP.
    pub const RESTORES: usize = 0x23;
    /// How it heals (6 by 50s, 7 by magic, 8 by sixteenths of the most) and by how much.
    pub const HEAL_KIND: usize = 0x28;
    pub const HEAL: usize = 0x2a;
    pub const ICON: usize = 0x14;
}

/// A key item record's bytes (important.bin): +0x10 0xff past the last, +0x12 its icon, +0x13 its place.
mod key_item {
    pub const END: usize = 0x10;
    pub const ICON: usize = 0x12;
    pub const PLACE: usize = 0x13;
}

/// An entry of the item list (DAT 1597770): the id, the count, whether it may be chosen now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u16,
    pub count: u8,
    pub enabled: bool,
}

/// What the screen asks the menu for.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemsAsk {
    Play(u32),
    Help(Option<super::HelpRef>),
    /// The world map opens over the screen, which waits for it ([`Items::map_open`]).
    WorldMap,
    /// The name entry of an aeon opens over the screen, which waits for it ([`Items::naming`]).
    Rename(u8),
    /// The module ends; the top menu wakes.
    End,
}

/// The tables the screen reads.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub items: &'a aerugo_formats::KernelTable,
    pub key_items: Option<&'a aerugo_formats::KernelTable>,
    /// For the equipment's names and abilities and the status texts (the views only).
    pub equipment_names: Option<&'a crate::items::ItemTables>,
    pub abilities: Option<&'a aerugo_formats::KernelTable>,
    pub status_text: Option<&'a aerugo_formats::KernelTable>,
}

impl std::fmt::Debug for Tables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tables")
    }
}

/// DrawCrossMenuIconItemName's icon and name of an item (item.bin: +0x14, its first text).
pub(super) fn item_icon_name(t: &aerugo_formats::KernelTable, id: u16) -> (u8, Vec<u8>) {
    let k = crate::battle::kernel_record(t, u32::from(id) & 0xfff);
    (byte(item_record(t, id), item::ICON), k.and_then(|k| t.text(&k, 0)).unwrap_or_default().to_vec())
}

fn item_record(t: &aerugo_formats::KernelTable, id: u16) -> &[u8] {
    crate::battle::kernel_record(t, u32::from(id) & 0xfff).map_or(&[], |k| k.bytes)
}

fn byte(r: &[u8], at: usize) -> u8 {
    r.get(at).copied().unwrap_or(0)
}

/// The Items module.
#[derive(Debug, Clone, PartialEq)]
pub struct Items {
    state: u8,
    /// 186a40c: 0, 1 an item of its own module, 2 an item used on characters.
    use_mode: u8,
    /// The world map is up (the menu puts it off once it is over).
    pub map_open: bool,
    /// 186a3a0: an aeon's name entry is up (the menu puts it off once it is over).
    pub naming: bool,
    /// The aeons the menu lists (1841c38).
    aeons: Vec<u8>,
    pub list: Option<ListWindow>,
    pub key_list: Option<ListWindow>,
    /// The equipment list (186a37c), its entries (id, kind 0 empty / 1 held, may move) and whether two are being
    /// swapped (186a393).
    pub equipment_list: Option<FileList>,
    pub equipment: Vec<(u16, u8, bool)>,
    arranging: bool,
    pub target: Option<TargetWindow>,
    pub bar: Option<CommandBar>,
    pub choice: Option<(CommandBar, [u8; 2])>,
    /// The lines under the bar's chosen entry and the two-choice window's.
    pub bar_line: Underline,
    pub choice_line: Underline,
    /// The item being used (186a3a8), what it restores (186a392), whether it is for one (186a391), whom it may be
    /// used on (186a3a4); the target windows' cursors (186a3ac).
    item: u16,
    restores: u8,
    single: bool,
    usable: u32,
    remembered: [u8; 2],
    /// The list's entries (TkMenuItemRefresh) and the key items in their places (1596f70; 186a380 the last place
    /// held + 1).
    pub entries: Vec<Entry>,
    pub key_items: Vec<u16>,
    pub key_places: usize,
}

impl Items {
    /// 8c5f20.
    pub fn open(save: &[u8], t: Tables, aeons: &[u8]) -> Items {
        let mut m = Items {
            state: 0,
            use_mode: 0,
            map_open: false,
            naming: false,
            aeons: Vec::new(),
            list: None,
            key_list: None,
            equipment_list: None,
            equipment: Vec::new(),
            arranging: false,
            target: None,
            bar: None,
            choice: None,
            bar_line: Underline::default(),
            choice_line: Underline::default(),
            item: 0,
            restores: 0,
            single: false,
            usable: 0,
            remembered: [0; 2],
            entries: Vec::new(),
            key_items: Vec::new(),
            key_places: 0,
        };
        m.aeons = aeons.to_vec();
        m.refresh(save, t, 0);
        m.order_key_items(save, t);
        m.list = Some(ListWindow::new(0, m.entries.len() as i32));
        // (8c2c10("scene31") stops a scene nobody starts.)
        let x = crate::ui2d::hd_to_ps2_x(210.0).trunc() as i16;
        let mut bar = CommandBar::new(4, crate::ui2d::hd_to_ps2_x(1500.0).trunc() as i16, 2);
        bar.x = x;
        bar.y = crate::ui2d::hd_to_ps2_y(155.0).trunc() as i16;
        bar.h = crate::ui2d::hd_to_ps2_y(54.0).trunc() as i16;
        // 8e4ad0: centred.
        bar.x = (0x200 - bar.w) / 2;
        bar.choose_at(0);
        m.bar = Some(bar);
        m
    }

    /// TkMenuItemRefresh: the items held (`mode` 0: those that may be used from the menu chosen; 4: all
    /// chosen).
    fn refresh(&mut self, save: &[u8], t: Tables, mode: u8) {
        self.entries.clear();
        for i in 0..ITEM_SLOTS {
            let id = u16_at(save, offset::ITEM_IDS + i * 2);
            let count = u8_at(save, offset::ITEM_COUNTS + i);
            if count == 0 {
                continue;
            }
            let r = item_record(t.items, id);
            let mut usable = false;
            if byte(r, item::MENU_USE) & 1 != 0 {
                let targets = byte(r, item::TARGETS);
                // (An item for the aeons alone needs them; TkMenuSummonEnableMask is the aeons' list.)
                usable = !(targets & 0x80 != 0 && targets & 0x40 == 0 && self.aeons.is_empty());
            }
            self.entries.push(Entry { id, count, enabled: mode == 4 || usable });
        }
    }

    /// TkMenuGetSummonFromIndex: the aeon of a row (the last past the end).
    fn aeon(&self, i: usize) -> u8 {
        self.aeons.get(i).or(self.aeons.last()).copied().unwrap_or(0xff)
    }

    /// 8c6790 / 8c8ba0: the key items held in their places.
    fn order_key_items(&mut self, save: &[u8], t: Tables) {
        let Some(table) = t.key_items else { return };
        let mut n = 0u16;
        while byte(item_record(table, 0xa000 + n), key_item::END) != 0xff && n < 0x1000 {
            n += 1;
        }
        self.key_items = vec![0; usize::from(n)];
        self.key_places = 0;
        for id in 0xa000..0xa000 + n {
            if crate::items::has_key_item(save, id) {
                let place = usize::from(byte(item_record(table, id), key_item::PLACE));
                if let Some(slot) = self.key_items.get_mut(place) {
                    *slot = id;
                }
                self.key_places = self.key_places.max(place + 1);
            }
        }
    }

    fn entry_at(&self, i: i32) -> Option<Entry> {
        usize::try_from(i).ok().and_then(|i| self.entries.get(i)).copied()
    }

    /// The help of the list's entry (8c7650).
    fn list_help(&self, w: &ListWindow) -> Option<super::HelpRef> {
        let i = w.entry();
        match w.kind {
            0 => self.entry_at(i).filter(|e| e.count != 0).map(|e| super::HelpRef::Item(e.id)),
            1 => usize::try_from(i)
                .ok()
                .filter(|&i| i < self.key_items.len())
                .map(|i| self.key_items[i])
                .filter(|&id| id != 0)
                .map(super::HelpRef::KeyItem),
            _ => None,
        }
    }

    /// The windows of update group 0 (8c6dd0: the item and key item lists, the two-choice window), before the
    /// modules.
    pub fn windows_first(&mut self, input: &MenuPad, out: &mut Vec<ItemsAsk>) {
        let entries = self.entries.clone();
        let mut asks = Vec::new();
        if let Some(w) = self.list.as_mut() {
            w.update(input, &|i| entries.get(i as usize).is_some_and(|e| e.enabled), &mut asks);
            let help = self.list.as_ref().map(|w| self.list_help(w));
            self.relay(asks.drain(..), help.flatten(), out);
        }
        if let Some(w) = self.key_list.as_mut() {
            w.update(input, &|_| true, &mut asks);
            let help = self.key_list.as_ref().map(|w| self.list_help(w));
            self.relay(asks.drain(..), help.flatten(), out);
        }
        if let Some((w, texts)) = self.choice.as_mut() {
            w.update(input, &|_| true, 0, &mut asks);
            let help = Some(super::HelpRef::ItemTextHelp(texts[w.cursor as usize & 1]));
            self.relay(asks.drain(..), help, out);
        }
    }

    /// The windows of update group 1 (the bar, the target window), after the modules.
    pub fn windows_after(&mut self, input: &MenuPad, choosable: usize, out: &mut Vec<ItemsAsk>) {
        let mut asks = Vec::new();
        let key_places = self.key_places;
        if let Some(w) = self.bar.as_mut() {
            w.update(input, &|n| n != 3 || key_places != 0, 0, &mut asks);
            let help = Some(super::HelpRef::ItemTextHelp(BAR[w.cursor as usize & 3]));
            self.relay(asks.drain(..), help, out);
        }
        // 8c7630: not once cancelled.
        if let Some(w) = self.equipment_list.as_mut().filter(|w| w.result >= 0) {
            w.update(input, &mut asks);
            self.relay(asks.drain(..), None, out);
        }
        let (single, usable) = (self.single, self.usable);
        if let Some(w) = self.target.as_mut() {
            let count = if w.aeons { self.aeons.len() } else { choosable } as i32;
            let slot = usize::from(w.aeons);
            w.update(input, (single, usable, count), &mut self.remembered[slot], &mut asks);
            self.relay(asks.drain(..), None, out);
        }
        // The lines under chosen entries (8ff260 / 8ff140, each frame they are drawn).
        self.lines();
    }

    fn relay(
        &self,
        asks: impl Iterator<Item = WindowAsk>,
        help: Option<super::HelpRef>,
        out: &mut Vec<ItemsAsk>,
    ) {
        for a in asks {
            match a {
                WindowAsk::Play(n) => out.push(ItemsAsk::Play(n)),
                WindowAsk::Help => out.push(ItemsAsk::Help(help)),
                WindowAsk::Turn(_) => {}
            }
        }
    }

    /// The underlines' frames: on under a chosen entry, off where the hand is.
    fn lines(&mut self) {
        if let Some(b) = &self.bar {
            line_frame(&mut self.bar_line, b, bar_layout(b).map(|l| l.0));
        }
        if let (Some((c, _)), Some(b)) = (&self.choice, &self.bar) {
            line_frame(&mut self.choice_line, c, choice_layout(b, c).map(|l| l.0));
        }
    }

    /// 8c8a30: what the item restores, whether it is for one, whom it may be used on; whether its targets are the
    /// aeons.
    fn prepare_use(&mut self, t: Tables, save: &[u8], party: &PartyList, choosable: usize) -> bool {
        let r = item_record(t.items, self.item);
        self.restores = match byte(r, item::RESTORES) {
            2 => 1,
            3 => 2,
            _ => 0,
        };
        if byte(r, item::TARGETS) & 0x10 != 0 {
            // (Not in the eleventh language: the Rename Card.)
            self.restores = 3;
        }
        let range = u16::from_le_bytes([byte(r, item::RANGE), byte(r, item::RANGE + 1)]) >> 2 & 3;
        self.single = !matches!(range, 1 | 2);
        let mut mask = 0u32;
        let mut aeons = false;
        if byte(r, item::TARGETS) & 0x80 != 0 {
            for (i, &chr) in self.aeons.iter().enumerate() {
                if may_use(self.restores, save, chr) {
                    mask |= 1 << i;
                }
            }
            aeons = true;
        }
        if byte(r, item::TARGETS) & 0x40 != 0 {
            for i in 0..choosable {
                if may_use(self.restores, save, row(party, choosable, i)) {
                    mask |= 1 << i;
                }
            }
            self.usable = mask;
            return false;
        }
        self.usable = mask;
        aeons
    }

    /// 8c8c40 / 8c8d50: the item heals HP or MP of the one chosen, or of all.
    fn heal(&self, t: Tables, save: &mut [u8], party: &PartyList, choosable: usize, chr: u8, mp: bool) {
        let r = item_record(t.items, self.item);
        let one = |save: &mut [u8], chr: u8| {
            let amount = heal_amount(r, save, chr, mp);
            let rec = record_at(chr);
            let (at, most) = if mp {
                (rec + super::record::MP, u32_at(save, rec + super::record::MAX_MP) as i32)
            } else {
                (rec + super::record::HP, u32_at(save, rec + super::record::MAX_HP) as i32)
            };
            let v = (u32_at(save, at) as i32 + amount).min(most);
            set_u32(save, at, v as u32);
            if !mp && v != 0 {
                // 8aae90: alive again.
                if let Some(b) = save.get_mut(rec + 0x3d) {
                    *b = 0;
                }
            }
        };
        if self.single {
            one(save, chr);
            return;
        }
        if byte(r, item::TARGETS) & 0x80 != 0 {
            for &chr in &self.aeons {
                one(save, chr);
            }
        }
        if byte(r, item::TARGETS) & 0x40 != 0 {
            for i in 0..choosable {
                one(save, row(party, choosable, i));
            }
        }
    }

    /// A frame of the update (8c5450).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        t: Tables,
        save: &mut [u8],
        party: &PartyList,
        choosable: usize,
        out: &mut Vec<ItemsAsk>,
    ) {
        loop {
            match self.state {
                0 => {
                    self.state = 1;
                    return;
                }
                1 => {
                    self.state = 2;
                    return;
                }
                2 => {
                    self.use_mode = 0;
                    if let Some(w) = self.list.as_mut() {
                        w.again();
                        w.picks = 1;
                        w.checked = true;
                    }
                    self.refresh(save, t, 0);
                    self.state = 3;
                    return;
                }
                3 => {
                    self.state = 4;
                    return;
                }
                4 => {
                    self.state = 6;
                    return;
                }
                5 => {
                    self.use_mode = 0;
                    if let Some(w) = self.list.as_mut() {
                        w.again();
                    }
                    self.state = 6;
                    return;
                }
                6 => {
                    self.use_mode = 0;
                    let Some(w) = &self.list else { return };
                    if w.result < 0 {
                        self.state = 0x13;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    self.state = 0xb;
                }
                0xb | 0xc => {
                    let Some(e) = self.list.as_ref().and_then(|w| self.entry_at(w.entry())) else { return };
                    self.item = e.id;
                    let r = item_record(t.items, e.id);
                    if byte(r, item::TARGETS) & 8 != 0 {
                        self.use_mode = 1;
                        self.state = 7;
                        continue;
                    }
                    let aeons = self.prepare_use(t, save, party, choosable);
                    if self.state == 0xb {
                        self.use_mode = 2;
                        let side = if self.list.as_ref().is_some_and(|w| w.columns[0] != 0) { 1 } else { 2 };
                        let cursor = self.remembered[usize::from(aeons)];
                        self.target = Some(TargetWindow::new(aeons, self.restores, side, cursor));
                    }
                    self.state = 0xd;
                    return;
                }
                7 => {
                    // 8aa100(0x17): the Map's module.
                    self.refresh(save, t, 0);
                    out.push(ItemsAsk::WorldMap);
                    self.map_open = true;
                    self.state = 8;
                }
                8 => {
                    if !self.map_open {
                        self.state = 9;
                    }
                    return;
                }
                9 => {
                    self.state = 10;
                }
                10 => {
                    self.state = 5;
                    return;
                }
                0xd => {
                    let Some(w) = &self.target else { return };
                    if w.result < 0 {
                        self.use_mode = 0;
                        self.target = None;
                        self.state = 5;
                        return;
                    }
                    if w.result < 1 {
                        return;
                    }
                    self.state = 0xe;
                }
                0xe => {
                    let Some(w) = &self.target else { return };
                    let i = w.cursor.max(0) as usize;
                    let chr = if w.aeons { self.aeon(i) } else { row(party, choosable, i) };
                    match self.restores {
                        3 => {
                            out.push(ItemsAsk::Play(sound::MOVE));
                            self.state = 0x11;
                            continue;
                        }
                        n => {
                            out.push(ItemsAsk::Play(HEALED));
                            if n != 1 {
                                self.heal(t, save, party, choosable, chr, false);
                            }
                            if n != 0 {
                                self.heal(t, save, party, choosable, chr, true);
                            }
                        }
                    }
                    self.state = 0xf;
                }
                0xf => {
                    crate::items::add_item(save, self.item, -1);
                    self.refresh(save, t, 0);
                    let left = self
                        .list
                        .as_ref()
                        .and_then(|w| self.entry_at(w.entry()))
                        .is_some_and(|e| e.count != 0);
                    if left {
                        if let Some(w) = self.target.as_mut() {
                            w.again();
                        }
                        self.state = 0xc;
                        return;
                    }
                    self.target = None;
                    self.state = 5;
                    return;
                }
                0x10 => {
                    self.state = 5;
                    return;
                }
                0x11 => {
                    // 8c4250(0, the aeon): the name entry's window over the screen.
                    let i = self.target.as_ref().map_or(0, |w| w.cursor.max(0) as usize);
                    out.push(ItemsAsk::Rename(self.aeon(i)));
                    self.naming = true;
                    self.state = 0x12;
                    return;
                }
                0x12 => {
                    if !self.naming {
                        self.state = 0xf;
                    }
                    return;
                }
                0x13 => {
                    self.state = 0x14;
                    return;
                }
                0x14 => {
                    self.refresh(save, t, 4);
                    self.state = 0x34;
                }
                0x34 => {
                    if let Some(b) = self.bar.as_mut() {
                        b.again();
                        b.spread_step = 0x199;
                    }
                    self.state = 0x35;
                    return;
                }
                0x35 => {
                    let Some(b) = self.bar.clone() else { return };
                    match b.cursor {
                        0 | 1 => {
                            if self.list.is_none() {
                                self.refresh(save, t, 4);
                                let mut w = ListWindow::new(0, self.entries.len() as i32);
                                w.result = -1;
                                self.list = Some(w);
                            }
                            self.key_list = None;
                            self.equipment_list = None;
                        }
                        2 => {
                            if self.equipment_list.is_none() {
                                // 8c9330.
                                self.refresh_equipment(save);
                                self.arranging = false;
                                let mut w = FileList::new(self.equipment.len() as u16, 9, 2);
                                w.result = -1;
                                self.equipment_list = Some(w);
                            }
                            self.key_list = None;
                            self.list = None;
                        }
                        3 => {
                            if self.key_list.is_none() {
                                let mut w = ListWindow::new(1, self.key_places as i32);
                                w.result = -1;
                                self.key_list = Some(w);
                            }
                            self.list = None;
                            self.equipment_list = None;
                        }
                        _ => {}
                    }
                    if b.result < 0 {
                        self.state = 0x36;
                    }
                    if b.result < 1 {
                        return;
                    }
                    self.state = match b.cursor {
                        0 => 2,
                        1 => 0x15,
                        2 => 0x1e,
                        3 => 0x2c,
                        _ => return,
                    };
                    return;
                }
                0x15 => {
                    self.open_choice(SORT_ITEMS);
                    self.state = 0x16;
                    return;
                }
                0x16 => {
                    self.state = 0x17;
                    return;
                }
                0x17 => {
                    self.refresh(save, t, 4);
                    self.state = 0x19;
                    return;
                }
                0x18 => {
                    if let Some((c, _)) = self.choice.as_mut() {
                        c.again();
                    }
                    self.refresh(save, t, 4);
                    self.state = 0x19;
                    return;
                }
                0x19 => {
                    let Some((c, _)) = &self.choice else { return };
                    if c.result < 0 {
                        self.state = 0x32;
                        return;
                    }
                    if c.result < 1 {
                        return;
                    }
                    match c.cursor {
                        0 => self.state = 0x1a,
                        1 => self.state = 0x1c,
                        _ => return,
                    }
                }
                0x1a => {
                    if let Some(w) = self.list.as_mut() {
                        w.again();
                        w.picks = 2;
                        w.checked = false;
                    }
                    self.refresh(save, t, 4);
                    self.state = 0x1b;
                }
                0x1b => {
                    let Some(w) = &self.list else { return };
                    if w.result < 0 {
                        self.state = 0x18;
                        return;
                    }
                    if (w.result as u8) < w.picks {
                        return;
                    }
                    let a = (w.columns[0] + i32::from(w.picked[0]) * 2) as usize;
                    let b = (w.columns[1] + i32::from(w.picked[1]) * 2) as usize;
                    swap_slots(save, a, b);
                    self.refresh(save, t, 4);
                    if let Some(w) = self.list.as_mut() {
                        w.columns[0] = w.columns[1];
                    }
                    self.state = 0x1a;
                }
                0x1c => {
                    self.sort(save, t);
                    self.state = 0x1d;
                }
                0x1d => {
                    self.state = 0x18;
                }
                0x1e => {
                    self.open_choice(SORT_EQUIPMENT);
                    self.state = 0x1f;
                    return;
                }
                0x1f => {
                    self.state = 0x20;
                    return;
                }
                0x20 | 0x21 => {
                    if self.state == 0x21
                        && let Some((c, _)) = self.choice.as_mut()
                    {
                        c.again();
                    }
                    self.refresh_equipment(save);
                    self.state = 0x22;
                    return;
                }
                0x22 => {
                    let Some((c, _)) = &self.choice else { return };
                    if c.result < 0 {
                        self.state = 0x23;
                        return;
                    }
                    if c.result < 1 {
                        return;
                    }
                    match c.cursor {
                        0 => self.state = 0x26,
                        1 => self.state = 0x25,
                        _ => return,
                    }
                }
                0x23 => {
                    if let Some((c, _)) = self.choice.as_mut() {
                        c.spread_step = -0x199;
                    }
                    if let Some(b) = self.bar.as_mut() {
                        b.spread_step = 0x199;
                    }
                    self.choice = None;
                    self.refresh_equipment(save);
                    self.state = 0x34;
                    return;
                }
                0x25 => {
                    self.sort_equipment(save);
                    self.state = 0x21;
                }
                0x26 => {
                    self.arranging = true;
                    if let Some(w) = self.equipment_list.as_mut() {
                        w.result = 0;
                        w.state = 0;
                        w.always_sound = false;
                    }
                    self.state = 0x27;
                }
                0x27 => {
                    let Some(w) = &self.equipment_list else { return };
                    if w.result < 0 {
                        self.state = 0x28;
                    }
                    if w.result < 2 {
                        return;
                    }
                    self.state = 0x2a;
                }
                0x28 => {
                    if let Some(w) = self.equipment_list.as_mut() {
                        w.result = -1;
                        w.state = 0;
                    }
                    self.arranging = false;
                    self.state = 0x21;
                    return;
                }
                0x2a => {
                    let Some(w) = &self.equipment_list else { return };
                    let id = |i: i16| self.equipment.get(i.max(0) as usize).map_or(0, |e| e.0);
                    let (a, b) = (id(w.cursor), id(w.picked[0]));
                    if a == b {
                        out.push(ItemsAsk::Play(sound::REFUSED));
                    } else {
                        out.push(ItemsAsk::Play(sound::MOVE));
                        swap_equipment(save, a, b);
                    }
                    self.refresh_equipment(save);
                    self.state = 0x26;
                    return;
                }
                0x2c => {
                    if let Some(w) = self.key_list.as_mut() {
                        w.result = 0;
                    }
                    self.state = 0x2d;
                    return;
                }
                0x2d => {
                    self.state = 0x2e;
                    return;
                }
                0x2e => {
                    self.state = 0x2f;
                    return;
                }
                0x2f => {
                    if self.key_list.as_ref().is_none_or(|w| w.result == 0) {
                        return;
                    }
                    self.state = 0x30;
                    return;
                }
                0x30 => {
                    if let Some(w) = self.key_list.as_mut() {
                        w.state = 0;
                        w.result = -1;
                    }
                    self.state = 0x31;
                    return;
                }
                0x31 | 0x33 => {
                    self.state = 0x34;
                    return;
                }
                0x32 => {
                    if let Some((c, _)) = self.choice.as_mut() {
                        c.spread_step = -0x199;
                    }
                    if let Some(b) = self.bar.as_mut() {
                        b.spread_step = 0x199;
                    }
                    self.choice = None;
                    self.refresh(save, t, 4);
                    self.state = 0x34;
                    return;
                }
                0x36 => {
                    self.state = 0x37;
                }
                0x37 => {
                    self.state = 0x38;
                    self.end(out);
                    return;
                }
                0x38 => {
                    self.end(out);
                    return;
                }
                _ => return,
            }
        }
    }

    /// The module ends (its sleep 8c6050 lets its windows and the bar go).
    fn end(&mut self, out: &mut Vec<ItemsAsk>) {
        self.list = None;
        self.equipment_list = None;
        self.key_list = None;
        self.target = None;
        self.choice = None;
        self.bar = None;
        out.push(ItemsAsk::End);
    }

    /// 8e46b0: the two-choice window under the bar (the bar folds up to its chosen entry).
    fn open_choice(&mut self, texts: [u8; 2]) {
        let Some(b) = self.bar.as_mut() else { return };
        b.spread_step = -0x199;
        let mut c = CommandBar::new(2, b.w, 2);
        c.spread = 0;
        c.spread_step = 0x199;
        c.plain = true;
        c.y = 0x25;
        self.choice = Some((c, texts));
    }

    /// 8c2390(0x15): the equipment records in their order (MsGetSaveWeaponList, hidden ones left out) up to the
    /// last held; their rows (186a250, one at least).
    fn refresh_equipment(&mut self, save: &[u8]) {
        let mut list = Vec::new();
        for slot in 0..crate::items::EQUIPMENT_SLOTS {
            let r = equipment_record(save, slot as u16);
            if r[equipment::IN_USE] != 0 && r[equipment::FLAGS] & 2 != 0 {
                continue;
            }
            list.push(0x5000 + slot as u16);
        }
        self.equipment = list
            .iter()
            .map(|&id| {
                let r = equipment_record(save, id);
                if r[equipment::IN_USE] == 0 || r[equipment::FLAGS] & 2 != 0 {
                    (id, 0, false)
                } else {
                    (id, 1, r[equipment::FLAGS] & 0xd == 0 && r[equipment::WORN_BY] == 0xff)
                }
            })
            .collect();
        let last = list.iter().rposition(|&id| equipment_record(save, id)[equipment::IN_USE] != 0);
        let rows = last.map_or(0, |i| i + 1);
        self.equipment.truncate(rows);
        if self.equipment.is_empty() {
            self.equipment.push((0, 0, false));
        }
        if let Some(w) = self.equipment_list.as_mut() {
            w.rows = self.equipment.len() as u16;
        }
    }

    /// State 0x25: the equipment sorted: the held first (8ca120), then by owner (8c9fb0), weapons before
    /// armour (8ca1b0), each group by its abilities (8c9bf0).
    fn sort_equipment(&mut self, save: &mut [u8]) {
        // 8ca120.
        let n = self.equipment.len();
        let mut from = 0;
        for i in 0..n {
            if self.equipment[i].1 == 0 {
                from = from.max(i + 1);
                let Some(j) = (from..n).find(|&j| self.equipment[j].1 != 0) else { break };
                from = j;
                swap_equipment(save, self.equipment[i].0, self.equipment[j].0);
                let k = self.equipment[i].1;
                self.equipment[i].1 = self.equipment[j].1;
                self.equipment[j].1 = k;
            }
        }
        self.refresh_equipment(save);
        // 8c94e0: how many of each owner and kind.
        let n = self.equipment.len();
        let ids: Vec<u16> = self.equipment.iter().map(|e| e.0).collect();
        let mut counts = [0usize; 14];
        for &id in &ids {
            let r = equipment_record(save, id);
            if r[equipment::OWNER] < 7 {
                counts[usize::from(r[equipment::OWNER]) * 2 + usize::from(r[equipment::ARMOR] != 0)] += 1;
            }
        }
        // 8c9fb0: by owner.
        let mut owners: Vec<u8> =
            ids.iter().map(|&id| equipment_record(save, id)[equipment::OWNER]).collect();
        let mut start = 0;
        for owner in 0..7u8 {
            let g = counts[usize::from(owner) * 2] + counts[usize::from(owner) * 2 + 1];
            let end = (start + g).min(n);
            let mut search = end;
            for pos in start..end {
                if owners[pos] != owner {
                    let Some(j) = (search..n).find(|&j| owners[j] == owner) else { return };
                    swap_equipment(save, ids[pos], ids[j]);
                    owners.swap(pos, j);
                    search = j + 1;
                }
            }
            start = end;
        }
        // 8ca1b0: weapons first (where it gives up, the abilities' order still runs).
        let mut armor: Vec<bool> =
            ids.iter().map(|&id| equipment_record(save, id)[equipment::ARMOR] != 0).collect();
        let mut start = 0;
        'owners: for owner in 0..7 {
            let (weapons, armors) = (counts[owner * 2], counts[owner * 2 + 1]);
            let mut search = start + weapons;
            for pos in start..(start + weapons).min(n) {
                if armor[pos] {
                    let Some(j) = (search..n).find(|&j| !armor[j]) else { break 'owners };
                    swap_equipment(save, ids[pos], ids[j]);
                    armor.swap(pos, j);
                    search = j + 1;
                }
            }
            start += weapons + armors;
        }
        // 8c9bf0: each group by its abilities.
        let mut start = 0;
        for &g in &counts {
            sort_group(save, &ids[start..(start + g).min(n)]);
            start += g;
        }
    }

    /// 8c8fe0: the items laid out in the game's order.
    fn sort(&mut self, save: &mut [u8], t: Tables) {
        let mut counts = [0u8; 0x100];
        for e in &self.entries {
            if e.count != 0 && (e.id & 0xfff) < 0x100 {
                counts[usize::from(e.id & 0xfff)] = e.count;
            }
        }
        for i in 0..ITEM_SLOTS {
            set_u16(save, offset::ITEM_IDS + i * 2, 0xff);
            if let Some(b) = save.get_mut(offset::ITEM_COUNTS + i) {
                *b = 0;
            }
        }
        let mut slot = 0;
        for id in ITEM_ORDER {
            let n = counts[usize::from(id & 0xfff)];
            if n != 0 && slot < ITEM_SLOTS {
                set_u16(save, offset::ITEM_IDS + slot * 2, id);
                if let Some(b) = save.get_mut(offset::ITEM_COUNTS + slot) {
                    *b = n;
                }
                slot += 1;
            }
        }
        self.refresh(save, t, 4);
    }
}

/// 8a9ad0: a row's character (the last that may be chosen past the end).
fn row(party: &PartyList, choosable: usize, i: usize) -> u8 {
    party.list.get(i.min(choosable.saturating_sub(1))).copied().unwrap_or(0)
}

/// 8c6a70: the item may be used on the character (HP or MP short of the most).
pub(super) fn may_use(restores: u8, save: &[u8], chr: u8) -> bool {
    let rec = record_at(chr);
    let short =
        |cur: usize, most: usize| (u32_at(save, rec + cur) as i32) < (u32_at(save, rec + most) as i32);
    let hp = short(super::record::HP, super::record::MAX_HP);
    let mp = short(super::record::MP, super::record::MAX_MP);
    match restores {
        0 => hp,
        1 => mp,
        2 => hp || mp,
        _ => true,
    }
}

/// CheckPlayerItemRecoverUseNum.
fn heal_amount(r: &[u8], save: &[u8], chr: u8, mp: bool) -> i32 {
    let v = i32::from(byte(r, item::HEAL));
    let rec = record_at(chr);
    match byte(r, item::HEAL_KIND) {
        6 => v * 50,
        7 => (i32::from(u8_at(save, rec + 0x31)) + v) / 2 * v,
        8 => {
            let most = if mp { super::record::MAX_MP } else { super::record::MAX_HP };
            u32_at(save, rec + most) as i32 * v / 16
        }
        _ => 0,
    }
}

fn set_u16(save: &mut [u8], at: usize, v: u16) {
    if let Some(b) = save.get_mut(at..at + 2) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

fn set_u32(save: &mut [u8], at: usize, v: u32) {
    if let Some(b) = save.get_mut(at..at + 4) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

/// An equipment record by its id (7abbd0: past the last the first; none for 0xff).
pub(super) fn equipment_record(save: &[u8], id: u16) -> [u8; crate::items::EQUIPMENT_SIZE] {
    let mut out = [0u8; crate::items::EQUIPMENT_SIZE];
    if let Some(at) = crate::stats::equipment_at(u32::from(id))
        && let Some(b) = save.get(at..at + crate::items::EQUIPMENT_SIZE)
    {
        out.copy_from_slice(b);
    }
    out
}

/// 7ab9f0: two equipment records trade places; whoever wore one wears it at its new place.
fn swap_equipment(save: &mut [u8], a: u16, b: u16) {
    if a == 0xff || b == 0xff {
        return;
    }
    let (Some(pa), Some(pb)) =
        (crate::stats::equipment_at(u32::from(a)), crate::stats::equipment_at(u32::from(b)))
    else {
        return;
    };
    let size = crate::items::EQUIPMENT_SIZE;
    if save.len() < pa.max(pb) + size {
        return;
    }
    let ra: Vec<u8> = save[pa..pa + size].to_vec();
    let rb: Vec<u8> = save[pb..pb + size].to_vec();
    save[pa..pa + size].copy_from_slice(&rb);
    save[pb..pb + size].copy_from_slice(&ra);
    let battle = |id: u16| id & 0xf000 == 0x7000;
    let short = |id: u16| if battle(id) { id } else { id & 0xfff };
    let (sa, sb) = (short(a), short(b));
    let either = battle(a) || battle(b);
    for chr in 0..RECORDS {
        for field in WORN {
            let at = record_at(chr) + field;
            let v = u16::from(u8_at(save, at));
            let (moved_to, to) = if v == sa {
                (pb, sb)
            } else if v == sb {
                (pa, sa)
            } else {
                continue;
            };
            if either {
                save[moved_to + equipment::WORN_BY] = 0xff;
                save[at] = 0xff;
            } else {
                save[moved_to + equipment::WORN_BY] = chr;
                save[at] = to as u8;
            }
        }
    }
}

/// 8c9c40: a group of equipment ordered by its abilities (each a bit, from the highest word), then its slots,
/// then its ability ids.
fn sort_group(save: &mut [u8], ids: &[u16]) {
    let mask = |save: &[u8], id: u16| {
        let r = equipment_record(save, id);
        let mut m = [0u32; 8];
        for k in 0..usize::from(r[equipment::SLOTS]).min(4) {
            let a =
                u16::from_le_bytes([r[equipment::ABILITIES + k * 2], r[equipment::ABILITIES + k * 2 + 1]]);
            if a != 0xff {
                m[usize::from((a & 0xff) >> 5)] |= 1 << (31 - (a & 0x1f));
            }
        }
        m
    };
    let mut masks: Vec<[u32; 8]> = ids.iter().map(|&id| mask(save, id)).collect();
    let n = ids.len();
    for i in 0..n.saturating_sub(1) {
        let mut best = i;
        for j in i + 1..n {
            match masks[j].cmp(&masks[best]) {
                std::cmp::Ordering::Greater => best = j,
                std::cmp::Ordering::Equal => {
                    let (rb, rj) = (equipment_record(save, ids[best]), equipment_record(save, ids[j]));
                    let slots = rb[equipment::SLOTS];
                    if slots < rj[equipment::SLOTS] {
                        best = j;
                    } else if slots == rj[equipment::SLOTS] {
                        for k in 0..usize::from(slots).min(4) {
                            let at = equipment::ABILITIES + k * 2;
                            let (x, y) = (
                                u16::from_le_bytes([rb[at], rb[at + 1]]),
                                u16::from_le_bytes([rj[at], rj[at + 1]]),
                            );
                            if x < y {
                                best = j;
                                break;
                            }
                            if y < x {
                                break;
                            }
                        }
                    }
                }
                std::cmp::Ordering::Less => {}
            }
        }
        if best != i {
            swap_equipment(save, ids[i], ids[best]);
            masks.swap(i, best);
        }
    }
}

/// State 0x1b: two item slots trade places (ids and counts).
fn swap_slots(save: &mut [u8], a: usize, b: usize) {
    if a >= ITEM_SLOTS || b >= ITEM_SLOTS {
        return;
    }
    let (ia, ib) = (u16_at(save, offset::ITEM_IDS + a * 2), u16_at(save, offset::ITEM_IDS + b * 2));
    let (na, nb) = (u8_at(save, offset::ITEM_COUNTS + a), u8_at(save, offset::ITEM_COUNTS + b));
    set_u16(save, offset::ITEM_IDS + a * 2, ib);
    set_u16(save, offset::ITEM_IDS + b * 2, ia);
    save[offset::ITEM_COUNTS + a] = nb;
    save[offset::ITEM_COUNTS + b] = na;
}

/// The bar's layout (8e3cf0): each entry's place and the spacing, where the entries start, the scissor's
/// width.
#[derive(Debug)]
pub struct BarLayout {
    pub spacing: f32,
    pub start: f32,
    pub clip_x: i32,
    pub clip_w: i32,
    pub text_y: f32,
}

pub(super) fn bar_layout(b: &CommandBar) -> Option<(i32, BarLayout)> {
    let t = b.spread as f32;
    let (x0, n) = (f32::from(b.x), f32::from(b.count.max(1)));
    let wide = f32::from(b.w) - crate::ui2d::hd_to_ps2_x(320.0);
    let c = wide / n;
    let start = ((x0 - f32::from(b.cursor) * c) * (4096.0 - t) + t * x0) / 4096.0;
    let clip_w = ((t * wide + (4096.0 - t) * c) / 4096.0).trunc() as i32;
    let text_y = crate::ui2d::hd_to_ps2_y(8.0) + f32::from(b.y);
    let layout = BarLayout {
        spacing: c,
        start: start + crate::ui2d::hd_to_ps2_x(160.0),
        clip_x: (crate::ui2d::hd_to_ps2_x(170.0) + x0).trunc() as i32,
        clip_w,
        text_y,
    };
    let x = layout.start + f32::from(b.cursor) * c;
    Some(((c * 0.5 + x - crate::ui2d::hd_to_ps2_x(298.0) * 0.5).trunc() as i32, layout))
}

fn choice_layout(bar: &CommandBar, c: &CommandBar) -> Option<(i32, BarLayout)> {
    let (bw, bx, bn) = (f32::from(bar.w), f32::from(bar.x), f32::from(bar.count.max(1)));
    let right = bw + bx - crate::ui2d::hd_to_ps2_x(160.0);
    let start = right
        - ((bw - crate::ui2d::hd_to_ps2_x(320.0)) * (bn - 1.0) / bn) * (4096 - bar.spread) as f32 / 4096.0;
    let spacing = (right - start) / f32::from(c.count.max(1));
    let layout = BarLayout {
        spacing,
        start,
        clip_x: start.trunc() as i32,
        clip_w: (right - start).trunc() as i32,
        text_y: (crate::ui2d::hd_to_ps2_y(8.0) + f32::from(bar.y)).trunc(),
    };
    let x = (start + f32::from(c.cursor) * spacing).trunc();
    Some(((spacing * 0.5 + x - crate::ui2d::hd_to_ps2_x(298.0) * 0.5).trunc() as i32, layout))
}

/// A frame of an underline: placed and grown under a chosen entry, off under the hand.
pub(super) fn line_frame(line: &mut Underline, w: &CommandBar, x: Option<i32>) {
    let Some(x) = x else { return };
    if w.result > 0 {
        let y = bar_text_y(w) + crate::ui2d::hd_to_ps2_y(34.0);
        line.place(x, y.trunc() as i32, crate::ui2d::hd_to_ps2_x(298.0).trunc() as i32);
        line.step();
    } else if w.spread == FULL || !w.plain {
        line.clear();
    }
}

/// Another screen's bar (8e4930): its view and its underline's frame, as the Items screen's.
pub(super) fn bar_view(b: &CommandBar, entries: Vec<(Vec<u8>, bool)>, line: Underline) -> Option<BarView> {
    let (_, l) = bar_layout(b)?;
    Some(BarView {
        entries,
        cursor: b.cursor,
        result: b.result,
        spread: b.spread,
        plain: b.plain,
        x: b.x,
        y: b.y,
        w: b.w,
        h: b.h,
        layout_spacing: l.spacing,
        layout_start: l.start,
        clip: (l.clip_x, l.clip_w),
        text_y: l.text_y,
        line,
        mark_first: false,
    })
}

pub(super) fn bar_line_frame(line: &mut Underline, b: &CommandBar) {
    line_frame(line, b, bar_layout(b).map(|l| l.0));
}

fn bar_text_y(w: &CommandBar) -> f32 {
    crate::ui2d::hd_to_ps2_y(8.0) + f32::from(w.y)
}

/// What the Items screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemsView {
    pub bar: Option<BarView>,
    pub choice: Option<BarView>,
    pub list: Option<ListView>,
    pub key_list: Option<ListView>,
    pub target: Option<TargetView>,
    pub use_mode: u8,
    pub equipment: Option<EquipmentListView>,
}

/// A piece of equipment as a row shows it (DrawCrossMenuIconWeaponName2).
#[derive(Debug, Clone, PartialEq)]
pub struct PieceView {
    pub icon: u8,
    pub worn_by_owner: bool,
    pub name: Vec<u8>,
}

/// A piece with its ability slots (8d8aa0).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotsView {
    pub piece: PieceView,
    pub slots: u8,
    pub abilities: [Option<(u8, Vec<u8>)>; 4],
}

/// The owner's plate over the equipment list (8f51e0): none, or the owner's name and HP / MP.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnerView {
    pub in_party: bool,
    pub name: Vec<u8>,
    pub colour: u8,
    pub hp: (i32, i32),
    pub mp: (i32, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EquipmentListView {
    pub rows: Vec<Option<PieceView>>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub visible: u16,
    pub cursor: i16,
    pub result: i8,
    pub picked: i16,
    pub owner: Option<OwnerView>,
    /// While swapping: what the owner wears of that kind (none: the text for it) and the piece under the cursor.
    pub details: Option<(Result<SlotsView, Vec<u8>>, SlotsView)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarView {
    pub entries: Vec<(Vec<u8>, bool)>,
    pub cursor: i16,
    pub result: i8,
    pub spread: i32,
    pub plain: bool,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    pub layout_spacing: f32,
    pub layout_start: f32,
    pub clip: (i32, i32),
    pub text_y: f32,
    pub line: Underline,
    /// The two-choice window's mark before its first entry (the bar on its last).
    pub mark_first: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListEntryView {
    pub icon: u8,
    pub name: Vec<u8>,
    pub count: Option<u8>,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListView {
    pub kind: u8,
    pub entries: Vec<Option<ListEntryView>>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub visible: u16,
    pub rows: u16,
    pub cursor: i16,
    pub columns: [i32; 4],
    pub picked: [i16; 4],
    pub picks: u8,
    pub result: i8,
    pub count: i32,
    /// 186a408 clear: the list and its scroll bar lower (the Abilities screen).
    pub low: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetRow {
    pub name: Vec<u8>,
    pub colour: u8,
    pub value: (i32, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetView {
    pub rows: Vec<TargetRow>,
    pub mp: bool,
    pub side: u8,
    pub way: i32,
    pub step: i32,
    pub cursor: i16,
    pub single: bool,
    pub usable: u32,
    pub low: bool,
}

/// DrawCrossMenuIconWeaponName2's piece: its icon (owner · 2 + 1 + armour), whether its owner wears it, its name.
pub(super) fn piece_of(t: Tables, save: &[u8], r: &[u8; crate::items::EQUIPMENT_SIZE]) -> PieceView {
    let second = super::second_text(save);
    PieceView {
        icon: r[equipment::OWNER].wrapping_mul(2).wrapping_add(1).wrapping_add(r[equipment::ARMOR]),
        worn_by_owner: r[equipment::OWNER] == r[equipment::WORN_BY],
        name: t
            .equipment_names
            .map(|i| i.equipment_name_text(u16::from_le_bytes([r[0], r[1]]), r[equipment::OWNER], second))
            .unwrap_or_default(),
    }
}

/// 8d8aa0's piece: its slots and the abilities in them.
pub(super) fn slots_of(t: Tables, save: &[u8], r: &[u8; crate::items::EQUIPMENT_SIZE]) -> SlotsView {
    let abilities: [Option<(u8, Vec<u8>)>; 4] = std::array::from_fn(|k| {
        let a = u16::from_le_bytes([r[equipment::ABILITIES + k * 2], r[equipment::ABILITIES + k * 2 + 1]]);
        if a == 0 || a == 0xff {
            return None;
        }
        let table = t.abilities?;
        let rec = crate::battle::kernel_record(table, u32::from(a) & 0xfff)?;
        Some((rec.bytes.get(0x68).copied().unwrap_or(0), table.text(&rec, 0).unwrap_or_default().to_vec()))
    });
    // (MsCalcWeaponCap: at least as many slots as abilities.)
    let held = abilities.iter().filter(|a| a.is_some()).count() as u8;
    SlotsView { piece: piece_of(t, save, r), slots: r[equipment::SLOTS].max(held), abilities }
}

/// 8f51e0's character: in the party or not, the name and its colour, HP and MP.
pub(super) fn owner_view(save: &[u8], party: &PartyList, chr: u8) -> OwnerView {
    let rec = record_at(chr);
    let hp = (u32_at(save, rec + super::record::HP) as i32, u32_at(save, rec + super::record::MAX_HP) as i32);
    OwnerView {
        in_party: party.list[..party.in_party.min(party.list.len())].contains(&chr),
        name: super::character_name(save, chr),
        colour: super::name_colour(save, chr, hp.0, hp.1),
        hp,
        mp: (u32_at(save, rec + super::record::MP) as i32, u32_at(save, rec + super::record::MAX_MP) as i32),
    }
}

impl Items {
    fn piece(&self, t: Tables, save: &[u8], id: u16) -> PieceView {
        piece_of(t, save, &equipment_record(save, id))
    }

    fn slots(&self, t: Tables, save: &[u8], id: u16) -> SlotsView {
        slots_of(t, save, &equipment_record(save, id))
    }

    fn equipment_view(&self, t: Tables, save: &[u8], party: &PartyList) -> Option<EquipmentListView> {
        let w = self.equipment_list.as_ref()?;
        let rows = self
            .equipment
            .iter()
            .map(|&(id, kind, _)| (kind != 0).then(|| self.piece(t, save, id)))
            .collect();
        let mut owner_chr = None;
        let mut details = None;
        if self.arranging
            && let Some(&(id, kind, _)) = self.equipment.get(w.cursor.max(0) as usize)
            && id != 0
            && kind != 0
        {
            let r = equipment_record(save, id);
            let owner = r[equipment::OWNER];
            owner_chr = Some(owner);
            let worn = u8_at(save, record_at(owner) + WORN[usize::from(r[equipment::ARMOR] != 0)]);
            let worn = if worn == 0xff {
                Err(super::table_text(t.status_text, 0x17, false, super::second_text(save)))
            } else {
                Ok(self.slots(t, save, 0x5000 + u16::from(worn)))
            };
            details = Some((worn, self.slots(t, save, id)));
        }
        let owner = owner_chr.filter(|&c| c < 8).map(|chr| owner_view(save, party, chr));
        Some(EquipmentListView {
            rows,
            top: w.top,
            next_top: w.next_top,
            scroll: w.scroll,
            visible: w.visible,
            cursor: w.cursor,
            result: w.result,
            picked: w.picked[0],
            owner,
            details,
        })
    }

    pub fn view(
        &self,
        t: Tables,
        item_text: Option<&aerugo_formats::KernelTable>,
        save: &[u8],
        party: &PartyList,
        choosable: usize,
    ) -> ItemsView {
        let second = super::second_text(save);
        let text = |id: u8| super::table_text(item_text, u32::from(id), false, second);
        let bar_view = |b: &CommandBar, texts: &[u8], layout: Option<(i32, BarLayout)>, line: Underline| {
            let (_, l) = layout?;
            Some(BarView {
                entries: texts
                    .iter()
                    .enumerate()
                    .map(|(i, &id)| (text(id), !(texts.len() == 4 && i == 3 && self.key_places == 0)))
                    .collect(),
                cursor: b.cursor,
                result: b.result,
                spread: b.spread,
                plain: b.plain,
                x: b.x,
                y: b.y,
                w: b.w,
                h: b.h,
                layout_spacing: l.spacing,
                layout_start: l.start,
                clip: (l.clip_x, l.clip_w),
                text_y: l.text_y,
                line,
                mark_first: false,
            })
        };
        let bar = self.bar.as_ref().and_then(|b| bar_view(b, &BAR, bar_layout(b), self.bar_line));
        let choice = match (&self.choice, &self.bar) {
            (Some((c, texts)), Some(b)) => {
                bar_view(c, texts, choice_layout(b, c), self.choice_line).map(|mut v| {
                    v.mark_first = b.cursor == b.count as i16 - 1;
                    v
                })
            }
            _ => None,
        };
        let list_view = |w: &ListWindow| {
            let entries = (0..w.count.max(0))
                .map(|i| match w.kind {
                    0 => self.entry_at(i).filter(|e| e.count != 0).map(|e| {
                        let r = item_record(t.items, e.id);
                        let k = crate::battle::kernel_record(t.items, u32::from(e.id) & 0xfff);
                        ListEntryView {
                            icon: byte(r, item::ICON),
                            name: k.and_then(|k| t.items.text(&k, 0)).unwrap_or_default().to_vec(),
                            count: Some(e.count),
                            enabled: e.enabled,
                        }
                    }),
                    _ => {
                        let id = self.key_items.get(i as usize).copied().unwrap_or(0);
                        let table = t.key_items?;
                        (id != 0 && crate::items::has_key_item(save, id)).then(|| {
                            let k = crate::battle::kernel_record(table, u32::from(id) & 0xfff);
                            ListEntryView {
                                icon: byte(item_record(table, id), key_item::ICON),
                                name: k.and_then(|k| table.text(&k, 0)).unwrap_or_default().to_vec(),
                                count: None,
                                enabled: true,
                            }
                        })
                    }
                })
                .collect();
            ListView {
                kind: w.kind,
                entries,
                top: w.top,
                next_top: w.next_top,
                scroll: w.scroll,
                visible: w.visible,
                rows: w.rows,
                cursor: w.cursor,
                columns: w.columns,
                picked: w.picked,
                picks: w.picks,
                result: w.result,
                count: w.count,
                low: false,
            }
        };
        let target = self.target.as_ref().map(|w| {
            let n = if w.aeons { self.aeons.len() } else { choosable };
            TargetView {
                rows: (0..n)
                    .map(|i| {
                        let chr = if w.aeons { self.aeon(i) } else { row(party, choosable, i) };
                        let rec = record_at(chr);
                        let mp = w.restores == 1;
                        let (cur, most) = if mp {
                            (super::record::MP, super::record::MAX_MP)
                        } else {
                            (super::record::HP, super::record::MAX_HP)
                        };
                        let (hp, max_hp) = (
                            u32_at(save, rec + super::record::HP) as i32,
                            u32_at(save, rec + super::record::MAX_HP) as i32,
                        );
                        let colour = if self.usable & 1 << i == 0 {
                            crate::menu_text::colour::GREY
                        } else {
                            super::name_colour(save, chr, hp, max_hp)
                        };
                        TargetRow {
                            name: super::character_name(save, chr),
                            colour,
                            value: (u32_at(save, rec + cur) as i32, u32_at(save, rec + most) as i32),
                        }
                    })
                    .collect(),
                mp: w.restores == 1,
                side: w.side,
                way: w.way,
                step: w.step,
                cursor: w.cursor,
                single: self.single,
                usable: self.usable,
                low: false,
            }
        });
        ItemsView {
            bar,
            choice,
            list: self.list.as_ref().map(list_view),
            key_list: self.key_list.as_ref().map(list_view),
            target,
            use_mode: self.use_mode,
            equipment: self.equipment_view(t, save, party),
        }
    }
}

mod paint {
    use super::super::draw::{Draw, ratio_back};
    use super::{BarView, ItemsView, ListView, TargetView};
    use crate::menu_text::{colour, digits};
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;
    const NUMBER: u8 = 0x25;

    impl Draw<'_, '_> {
        /// 8e71d0: the lines across the screen (under the bar, and at the bottom).
        pub(in super::super) fn rules(&mut self, n: u8) {
            let rule = |d: &mut Self, y: f32| {
                d.shape(
                    -1,
                    [hx(210.0), hy(y), hx(1500.0), hy(2.0)],
                    [1631.0, 567.0, 1829.0, 570.0],
                    PLAIN,
                    PLAIN,
                );
            };
            match n {
                1 => {}
                2 => rule(self, 224.0),
                4 => rule(self, 250.0),
                5 => rule(self, 410.0),
                6 => {
                    rule(self, 305.0);
                    rule(self, 590.0);
                }
                7 => rule(self, 305.0),
                _ => {}
            }
            rule(self, 1015.0);
        }

        /// The Items screen's windows by draw group: the lists (1), the bar and the target window (2), the
        /// two-choice window (3).
        pub(in super::super) fn items_group(&mut self, v: &ItemsView, group: u8) {
            match group {
                1 => {
                    if let Some(l) = &v.list {
                        self.list_window(l, v.use_mode);
                    }
                    if let Some(l) = &v.key_list {
                        self.list_window(l, v.use_mode);
                    }
                    if let Some(e) = &v.equipment {
                        self.equipment_list(e);
                    }
                }
                2 => {
                    if let Some(b) = &v.bar {
                        self.command_bar(b, false);
                    }
                    if let Some(t) = &v.target {
                        self.targets(t);
                    }
                }
                3 => {
                    if let Some(b) = &v.choice {
                        self.command_bar(b, true);
                    }
                }
                _ => {}
            }
        }

        /// 8c87e0: the equipment list: the lines, the owner's plate and (swapping) the pieces compared, the rows
        /// (a page turning wipes), the hand, the scroll bar.
        fn equipment_list(&mut self, e: &super::EquipmentListView) {
            self.rules(2);
            self.owner_plate(e.owner.as_ref(), hx(210.0), hy(231.0));
            if let Some((worn, here)) = &e.details {
                self.plate(2, [hx(1144.0), hy(295.0), hx(740.0), hy(60.0)]);
                self.title_picture(0x12, [hx(1299.0), hy(307.0), hx(430.0), hy(36.0)]);
                match worn {
                    Err(none) => {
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
                        self.piece(&s.piece, hx(1164.0), hy(234.0));
                    }
                }
                self.plate(2, [hx(970.0), hy(659.0), hx(740.0), hy(60.0)]);
                self.title_picture(0x13, [hx(1125.0), hy(671.0), hx(430.0), hy(36.0)]);
                self.slot_plates(hx(970.0), hy(727.0), here);
            }
            self.c.finish();
            let y0 = hy(317.0);
            let rows = |d: &mut Self, top: i16, mut y: f32| {
                for i in 0..9 {
                    d.equipment_row(e, hx(210.0), y, i + i32::from(top));
                    y += hy(77.0);
                }
            };
            if e.top == e.next_top {
                rows(self, e.top, y0);
            } else {
                let h = (hy(77.0) * f32::from(e.visible) + hy(10.0)).trunc() as i32;
                let y = hy(312.0).trunc() as i32;
                self.list_clip(y, h, 1, e.scroll);
                rows(self, e.top, y0);
                self.list_clip(y, h, 2, e.scroll);
                rows(self, e.next_top, y0 - hy(77.0) * 9.0 * e.scroll as f32 / 4096.0);
            }
            self.c.set_window_scissor();
            if e.result >= 0 {
                let x = hx(389.0).trunc();
                let y = (hy(77.0) * f32::from(e.cursor - e.top) + hy(332.0).trunc()).trunc();
                self.hand(x, y);
            }
            self.scroll_bar(
                [hx(955.0), hy(317.0), hx(10.0), hy(683.0)],
                e.top,
                e.visible,
                e.rows.len() as u16,
            );
            self.c.finish();
        }

        /// 8c9a70: a row: its plate, the first pick's still hand, the piece.
        fn equipment_row(&mut self, e: &super::EquipmentListView, x: f32, y: f32, i: i32) {
            if i < 0 || i >= e.rows.len() as i32 {
                return;
            }
            self.plate(5, [x, y, hx(740.0), hy(60.0)]);
            if e.result > 0 && i == i32::from(e.picked) && self.v.frames & 2 == 0 {
                self.shape(
                    200,
                    [x + hx(160.0) - hx(68.0), y + hy(4.0), hx(68.0), hy(45.0)],
                    [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
                    PLAIN,
                    PLAIN,
                );
            }
            self.c.finish();
            if let Some(Some(p)) = e.rows.get(i as usize) {
                self.piece(p, x, y);
            }
        }

        /// DrawCrossMenuIconWeaponName2.
        pub(in super::super) fn piece(&mut self, p: &super::PieceView, x: f32, y: f32) {
            self.piece_coloured(p, x, y, colour::WHITE);
        }

        /// DrawCrossMenuIconWeaponName2 with the name's colour (greyed in the shops).
        pub(in super::super) fn piece_coloured(&mut self, p: &super::PieceView, x: f32, y: f32, col: u8) {
            let at = [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)];
            self.icon(p.icon, at, PLAIN);
            self.c.finish();
            self.f.text_shadowed(self.c, &p.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
            if p.worn_by_owner {
                self.icon(0x31, at, PLAIN);
            }
            self.c.finish();
        }

        /// 8d8aa0: a plate a slot, the abilities in them.
        pub(in super::super) fn slot_plates(&mut self, x: f32, y: f32, s: &super::SlotsView) {
            for i in 0..s.slots {
                self.plate(7, [x, y + hy(68.0) * f32::from(i), hx(740.0), hy(60.0)]);
            }
            self.c.finish();
            for (k, a) in s.abilities.iter().enumerate() {
                if let Some((icon, name)) = a {
                    let yy = y + hy(68.0) * k as f32 - hy(2.0);
                    self.icon(*icon, [x + hx(170.0), yy + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                    self.c.finish();
                    self.f.text_shadowed(self.c, name, [x + hx(236.0), yy + hy(10.0)], colour::WHITE, 0.78);
                }
            }
            self.c.finish();
        }

        /// TODrawMenuStrTex: a title of strtex.
        pub(in super::super) fn title_picture(&mut self, n: u8, at: [f32; 4]) {
            let n = usize::from(n);
            let (u, v) = ((n / 9 * 170) as f32, (n % 9 * 14) as f32);
            let uv = [u / 512.0, v / 128.0, (u + 170.0) / 512.0, (v + 14.0) / 128.0];
            self.c.image_box(crate::ui2d::Image::Titles, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
        }

        /// 8f51e0: the owner's plate (none: the plain plate with the HP and MP words).
        pub(in super::super) fn owner_plate(&mut self, o: Option<&super::OwnerView>, x: f32, y: f32) {
            let eleventh = self.language == 0xb;
            let (dx, dy, dn) = if eleventh { (22.0, 1.0, 11.0) } else { (0.0, 0.0, 0.0) };
            match o {
                Some(o) if o.in_party => {
                    self.shape(-3, [x, y, hx(1110.0), hy(72.0)], [0.0, 0.0, 1110.0, 72.0], PLAIN, PLAIN);
                    let (w, h) = (hx(250.0), hy(64.0));
                    self.pattern([x, y, w, h], [0.0, 64.0], [50.0, -20.0], 0x00c5_6870, 0x1ac5_6870);
                    self.pattern([x + w, y, w, h], [250.0, 64.0], [50.0, -20.0], 0x1ac5_6870, 0x00c5_6870);
                    self.pattern([x, y, w, h], [300.0, 64.0], [-80.0, -10.0], 0x00c5_6870, 0x33c5_6870);
                    self.pattern([x + w, y, w, h], [550.0, 64.0], [-80.0, -10.0], 0x33c5_6870, 0x00c5_6870);
                }
                _ => self.shape(-3, [x, y, hx(1110.0), hy(72.0)], [0.0, 700.0, 1110.0, 772.0], PLAIN, PLAIN),
            }
            self.c.finish();
            if let Some(o) = o {
                self.f.text(self.c, &o.name, [hx(160.0) + x, hy(10.0) + y], o.colour, 0.82);
            }
            self.shape(
                0x21,
                [hx(490.0) + x, hy(8.0) + y, hx(dx + 61.5), hy(dy + 23.0)],
                [0.347_656_25, 0.014_648_437_5, (dx + 436.0) / 1024.0, (dy + 41.0) / 1024.0],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            if let Some(o) = o {
                // 901660 (the easy string) of sprintf("%5d/%5d").
                let hp = format!("{:5}/{:5}", o.hp.0, o.hp.1);
                let at = [hx(dn + 604.0) + x, hy(9.0) + y];
                self.f.easy_text(self.c, &hp, at, NUMBER, 0.68, 0.0, self.language);
            }
            self.shape(
                0x22,
                [hx(540.0) + x, hy(35.0) + y, hx(dx + 49.0), hy(23.0)],
                [0.498_046_88, 0.014_648_437_5, (dx + 570.0) / 1024.0, 0.040_039_062],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            if let Some(o) = o {
                let mp = format!("{:4}/{:4}", o.mp.0, o.mp.1);
                let at = [hx(dn + 625.0) + x, hy(37.0) + y];
                self.f.easy_text(self.c, &mp, at, NUMBER, 0.68, 0.0, self.language);
            }
        }

        /// 8e3cf0 / 8e4140: a command bar's entries (the two-choice window's to the right of the folded bar).
        pub(in super::super) fn command_bar(&mut self, b: &BarView, choice: bool) {
            if !b.plain {
                self.plate(1, [f32::from(b.x), f32::from(b.y), f32::from(b.w), f32::from(b.h)]);
            }
            self.c.finish();
            let ty = b.text_y;
            for (i, (text, enabled)) in b.entries.iter().enumerate() {
                let ex = if choice {
                    (b.layout_start + i as f32 * b.layout_spacing).trunc()
                } else {
                    i as f32 * b.layout_spacing + b.layout_start
                };
                let col = if *enabled { colour::WHITE } else { colour::GREY };
                if i as i16 == b.cursor && b.result > 0 {
                    self.underline(&b.line);
                }
                let mark = if choice { i == 0 && b.mark_first } else { i != 0 };
                self.c.set_scissor(b.clip.0 as f32, 0.0, b.clip.1 as f32, 416.0);
                if mark {
                    self.shape(
                        200,
                        [ex - hx(28.0), ty, hx(28.0), hy(35.0)],
                        [0.813_476_56, 0.011_718_75, 0.844_726_56, 0.042_968_75],
                        PLAIN,
                        PLAIN,
                    );
                    self.c.finish();
                }
                let w = self.f.width(text, 0.78);
                let tx = if choice {
                    ((b.layout_spacing - w) * 0.5 + ex).trunc()
                } else {
                    (b.layout_spacing - w - hx(28.0)) * 0.5 + ex
                };
                self.f.text_shadowed(self.c, text, [tx, ty - 1.5], col, 0.78);
                self.c.finish();
                self.c.set_window_scissor();
                if i as i16 == b.cursor && b.result < 1 && (!choice || b.spread == super::FULL) {
                    self.hand(tx, ty + hy(2.0));
                    self.c.finish();
                }
            }
        }

        /// 8ff260: the line under a chosen command.
        fn underline(&mut self, l: &super::Underline) {
            if !l.on {
                return;
            }
            let k = l.grown();
            let w = (k * l.length as f32).trunc();
            self.shape(
                200,
                [l.x as f32, l.y as f32, w, hy(8.0)],
                [0.0, 0.422_851_56, k * 298.0 / 1024.0, 0.430_664_06],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
        }

        /// 8c7750: the list: the lines, the scroll bar, the rows (a page turning wipes from one top to the
        /// other), the hand.
        pub(in super::super) fn list_window(&mut self, l: &ListView, use_mode: u8) {
            self.rules(if l.kind == 2 { 4 } else { 2 });
            let (bar_y, bar_h) = if l.low { (284.0, 687.0) } else { (240.0, 760.0) };
            self.scroll_bar([hx(955.0), hy(bar_y), hx(10.0), hy(bar_h)], l.top, l.visible, l.rows);
            let y0 = hy(if l.kind == 2 { 284.0 } else { 240.0 });
            let (left, right) = (hx(210.0), hx(978.0));
            let rows = |d: &mut Self, top: i16, mut y: f32| {
                for i in 0..i32::from(l.visible) {
                    d.list_entry(l, left, y, i * 2 + i32::from(top) * 2);
                    d.list_entry(l, right, y, i * 2 + 1 + i32::from(top) * 2);
                    y += hy(77.0);
                }
            };
            if l.top == l.next_top {
                rows(self, l.top, y0);
            } else {
                let h = (hy(77.0) * f32::from(l.visible) + hy(10.0)).trunc() as i32;
                let y = (y0 - hy(5.0)).trunc() as i32;
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, y0);
                let y1 = y0 - (413.0 - (y0 - 2.0)) * l.scroll as f32 / 4096.0;
                self.list_clip(y, h, 2, l.scroll);
                rows(self, l.next_top, y1);
            }
            self.c.set_window_scissor();
            if l.count != 0 {
                self.list_hand(l, left, y0, use_mode);
            }
        }

        /// TkMn2DrawMenuWindowScissor.
        pub(in super::super) fn list_clip(&mut self, mut y: i32, mut h: i32, mode: u8, t: i32) {
            let k = (t.abs() * h) >> 12;
            if mode == 1 {
                if t >= 0 {
                    y = y - k + h;
                }
                h = (k - 2).max(0);
            } else {
                if t < 0 {
                    y = y + 2 + k;
                }
                h = (h - k).max(0);
            }
            self.c.finish();
            self.c.set_scissor(0.0, y as f32, 512.0, (h - 1) as f32);
        }

        /// MsBattleCursorCalc: the scroll bar.
        pub(in super::super) fn scroll_bar(&mut self, at: [f32; 4], top: i16, visible: u16, rows: u16) {
            let [x, y, w, h] = at;
            if visible >= rows {
                return;
            }
            let unit = ((y + h - hy(1.0)) - (hy(1.0) + y)) / f32::from(rows);
            let start = unit * f32::from(top) + (hy(1.0) + y);
            let mut end = unit * f32::from(visible) + start;
            if i32::from(rows) <= i32::from(top) + i32::from(visible) {
                end = y + h - hy(1.0);
            }
            self.shaded_box(at, 0x801a_1a1a, 0x801a_1a1a);
            self.shaded_box(
                [hx(1.0) + x, start, (x + w - hx(1.0)) - (hx(1.0) + x), end - start],
                0x80bb_a09f,
                0x8097_6c6f,
            );
            self.c.finish();
        }

        /// 8c7c30: an entry on its plate.
        fn list_entry(&mut self, l: &ListView, x: f32, y: f32, i: i32) {
            if i < 0 || i >= l.count {
                return;
            }
            let entry = l.entries.get(i as usize).and_then(Option::as_ref);
            match l.kind {
                0 => {
                    self.plate(4, [x, y, hx(740.0), hy(60.0)]);
                    self.c.finish();
                    if let Some(e) = entry {
                        let col = if e.enabled { colour::WHITE } else { colour::GREY };
                        if let Some(n) = e.count {
                            let n = digits(i32::from(n));
                            let w = self.f.width(&n, 0.68);
                            self.f.text(self.c, &n, [hx(636.0) + x - w * 0.5, hy(14.0) + y], col, 0.68);
                        }
                        self.icon(e.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                        self.c.finish();
                        self.f.text_shadowed(self.c, &e.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
                    }
                }
                2 => {
                    // A command: its plate and sign, its name, its MP in the sign.
                    if let Some(e) = entry {
                        let col = if e.enabled { colour::WHITE } else { colour::GREY };
                        self.plate(0xe, [x, y, hx(740.0), hy(60.0)]);
                        self.shape(
                            200,
                            [hx(602.0) + x, y - hy(2.0), hx(68.0), hy(68.0)],
                            [0.486_328_12, 0.588_867_2, 0.559_570_3, 0.662_109_4],
                            PLAIN,
                            PLAIN,
                        );
                        self.icon(e.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                        self.c.finish();
                        self.f.text_shadowed(self.c, &e.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
                        if let Some(n) = e.count.filter(|&n| n != 0) {
                            let n = digits(i32::from(n));
                            let w = self.f.width(&n, 0.68);
                            self.f.text(self.c, &n, [hx(636.0) + x - w * 0.5, hy(14.0) + y], col, 0.68);
                        }
                    }
                }
                _ => {
                    if let Some(e) = entry {
                        self.plate(7, [x, y, hx(740.0), hy(60.0)]);
                        self.icon(e.icon, [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                        self.c.finish();
                        self.f.text_shadowed(
                            self.c,
                            &e.name,
                            [x + hx(240.0), y + hy(8.0)],
                            colour::WHITE,
                            0.78,
                        );
                    }
                }
            }
            // Manual sort: the first pick's hand blinks.
            if l.picks == 2 && l.result > 0 && l.columns[0] + i32::from(l.picked[0]) * 2 == i && self.v.blink
            {
                self.still_hand(hx(170.0) + x, hy(5.0) + y);
            }
            self.c.finish();
        }

        /// 8c7af0: the list's hand.
        fn list_hand(&mut self, l: &ListView, x: f32, y0: f32, use_mode: u8) {
            let mut k = i32::from(l.result);
            let shown = (k < i32::from(l.picks) || {
                k = i32::from(l.picks) - 1;
                l.picks == 2
            }) && l.result >= 0;
            if !(shown || use_mode != 0) {
                return;
            }
            let k = k.clamp(0, 3) as usize;
            let x = if l.columns[k] != 0 { x + hx(768.0) } else { x };
            let y = hy(77.0) * f32::from(l.cursor - l.top) + y0 + hy(8.0);
            let still = use_mode == 2 && l.result > 0;
            if still && self.v.blink {
                return;
            }
            // TkMn2DrawCrossCmdCursor: still (hidden every other two frames) or swaying.
            if still {
                self.shape(
                    200,
                    [x + hx(180.0) - hx(68.0), y, hx(68.0), hy(45.0)],
                    [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
                    PLAIN,
                    PLAIN,
                );
            } else {
                let sway = (f64::from(self.v.clock) * 8.0).cos() as f32 * 3.0;
                self.shape(
                    200,
                    [x + hx(180.0) - hx(68.0) + sway, y, hx(68.0), hy(45.0)],
                    [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
                    PLAIN,
                    PLAIN,
                );
            }
            self.c.finish();
        }

        /// 8c80b0: the characters an item is used on, each sliding in from its side.
        pub(in super::super) fn targets(&mut self, t: &TargetView) {
            let n = t.rows.len() as i32;
            let way = if t.step >= 0 { 1.0 - ratio_back(t.way) as f32 / 4096.0 } else { 1.0 };
            let mut y0 = hy(if t.low { 284.0 } else { 240.0 });
            if n > 8 {
                y0 -= hy(77.0) * (n - 9) as f32;
            }
            for (i, r) in t.rows.iter().enumerate() {
                let k = (((way - 0.4) - i as f32 * 0.05) / (0.6 - n as f32 * 0.06)).clamp(0.0, 1.0);
                let x = if t.side == 1 { hx(-1000.0) * (1.0 - k) } else { hx(1920.0 - k * 1000.0) };
                let y = hy(77.0) * i as f32 + y0;
                self.plate(0xb, [x, y, hx(1000.0), hy(60.0)]);
                self.shape(
                    -1,
                    [hx(524.0) + x, hy(29.0) + y, hx(440.0), hy(2.0)],
                    [1631.0, 567.0, 1829.0, 570.0],
                    PLAIN,
                    PLAIN,
                );
                let eleventh = self.language == 0xb;
                let (dx, dy) = if eleventh { (22.0, 1.0) } else { (0.0, 0.0) };
                if t.mp {
                    self.shape(
                        0x22,
                        [hx(524.0) + x, hy(4.0) + y, hx(dx + 49.0), hy(23.0)],
                        [0.498_046_88, 0.014_648_437_5, (dx + 570.0) / 1024.0, 0.040_039_062],
                        PLAIN,
                        PLAIN,
                    );
                } else {
                    self.shape(
                        0x21,
                        [hx(504.0) + x, hy(4.0) + y, hx(dx + 61.5), hy(dy + 23.0)],
                        [0.347_656_25, 0.014_648_437_5, (dx + 436.0) / 1024.0, (dy + 41.0) / 1024.0],
                        PLAIN,
                        PLAIN,
                    );
                }
                self.c.finish();
                let f = self.f;
                // 905550 (shadowed digits from x) of the value and its most.
                f.text_shadowed(self.c, &digits(r.value.0), [hx(608.0) + x, hy(-3.0) + y], NUMBER, 0.68);
                f.text_shadowed(self.c, &digits(r.value.1), [hx(608.0) + x, hy(24.0) + y], NUMBER, 0.68);
                // 901660("/", rx 582 + x, ry 34 + y, 0x25, 0.7, 0): the easy string.
                f.easy_text(self.c, "/", [hx(582.0) + x, hy(34.0) + y], NUMBER, 0.7, 0.0, self.language);
                f.text(self.c, &r.name, [hx(200.0) + x, hy(8.0) + y], r.colour, 0.82);
                let (on_row, shown) = if t.single {
                    (true, i as i16 == t.cursor)
                } else {
                    (true, (self.v.frames >> 1).wrapping_add(i as u32) & 1 == 0)
                };
                if k >= 1.0 && on_row && shown {
                    if t.single {
                        self.hand(hx(200.0) + x, hy(14.0) + y);
                    } else {
                        self.still_hand(hx(200.0) + x, hy(14.0) + y);
                    }
                }
                self.c.finish();
            }
        }
    }
}

#[cfg(test)]
impl Items {
    fn open_bare() -> Items {
        Items {
            state: 0,
            use_mode: 0,
            map_open: false,
            naming: false,
            aeons: Vec::new(),
            list: None,
            key_list: None,
            equipment_list: None,
            equipment: Vec::new(),
            arranging: false,
            target: None,
            bar: None,
            choice: None,
            bar_line: Underline::default(),
            choice_line: Underline::default(),
            item: 0,
            restores: 0,
            single: false,
            usable: 0,
            remembered: [0; 2],
            entries: Vec::new(),
            key_items: Vec::new(),
            key_places: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save_with_pieces(pieces: &[(u8, u8)]) -> Vec<u8> {
        let mut save = vec![0u8; 0x8000];
        for (slot, &(owner, armor)) in pieces.iter().enumerate() {
            let at = offset::EQUIPMENT + slot * crate::items::EQUIPMENT_SIZE;
            save[at] = slot as u8;
            save[at + equipment::IN_USE] = 1;
            save[at + equipment::OWNER] = owner;
            save[at + equipment::ARMOR] = armor;
            save[at + equipment::WORN_BY] = 0xff;
            for k in 0..4 {
                save[at + equipment::ABILITIES + k * 2] = 0xff;
            }
        }
        for chr in 0..RECORDS {
            for field in WORN {
                save[record_at(chr) + field] = 0xff;
            }
        }
        save
    }

    #[test]
    fn a_swap_takes_the_wearer_along() {
        let mut save = save_with_pieces(&[(0, 0), (1, 0)]);
        save[record_at(0) + WORN[0]] = 0;
        swap_equipment(&mut save, 0x5000, 0x5001);
        assert_eq!(save[record_at(0) + WORN[0]], 1);
        assert_eq!(save[offset::EQUIPMENT + crate::items::EQUIPMENT_SIZE + equipment::WORN_BY], 0);
        assert_eq!(save[offset::EQUIPMENT + equipment::OWNER], 1);
    }

    #[test]
    fn auto_sort_goes_by_owner_then_weapons_first() {
        let mut save = save_with_pieces(&[(1, 1), (0, 1), (1, 0), (0, 0)]);
        let mut m = Items::open_bare();
        m.refresh_equipment(&save);
        m.sort_equipment(&mut save);
        let order: Vec<(u8, u8)> = (0..4)
            .map(|s| {
                let r = equipment_record(&save, 0x5000 + s);
                (r[equipment::OWNER], r[equipment::ARMOR])
            })
            .collect();
        assert_eq!(order, [(0, 0), (0, 1), (1, 0), (1, 1)]);
    }
}
