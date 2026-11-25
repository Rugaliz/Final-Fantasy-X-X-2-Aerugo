//! The command lists (DAT 2310cd8, MsBtlGetItemMem: 0x8a88 bytes, 0x478 per slot, 0xff empty): what each
//! combatant's battle menus hold. MsSetRamChrAbility fills a character's or aeon's from the commands it has
//! learned (record +0x664, from the save), 79ca80 its weapons and armour; btl_chr_init writes a monster's top
//! menu from its stats.
//!
//! The lists by kernel command: those with a menu kind (+0x16 & 7) go to the top menu, or with command flag
//! 0x1000 (+0x1c) the overdrive menu, with 0x800 the side menu; the rest by category (+0x18): 1 black magic,
//! 2 white magic, 3 skills, 4 overdrive techniques, 0xe specials. Each list is kept ordered by the command's
//! +0x5c (7aefb0).

use super::records::{self as r, Fields};
use super::setup::{save, save_record};
use super::{Battle, BattleTables, kernel_record};
use crate::items;

/// Entries per slot (0x478 bytes).
pub const SLOT_ENTRIES: usize = 0x23c;
/// An empty entry.
pub const EMPTY: u16 = 0xff;
/// Command ids are 0x3000 + the kernel command's number; equipment 0x5000 + its save slot.
pub const COMMAND: u16 = 0x3000;
pub const EQUIPMENT: u16 = 0x5000;
/// The kernel commands MsSetRamChrAbility walks.
const COMMANDS: u32 = 0x140;

/// One list in a slot's entries: where it starts and how many entries it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct List {
    pub at: usize,
    pub len: usize,
}

pub const TOP: List = List { at: 0, len: 0x14 };
/// Overdrives (Swordplay, Grand Summon, the aeons') and the scripts' trigger commands (Talk, Use crane…).
pub const OVERDRIVE_MENU: List = List { at: 0x14, len: 8 };
/// Escape, Weapon, Armor, Shield, Boost, Dismiss.
pub const SIDE_MENU: List = List { at: 0x1c, len: 8 };
pub const WHITE_MAGIC: List = List { at: 0x24, len: 0x18 };
pub const BLACK_MAGIC: List = List { at: 0x3c, len: 0x18 };
pub const SKILLS: List = List { at: 0x54, len: 0x20 };
pub const SPECIALS: List = List { at: 0x74, len: 0x20 };
pub const OVERDRIVE_TECHNIQUES: List = List { at: 0x94, len: 0x18 };
pub const WEAPONS: List = List { at: 0xac, len: 200 };
pub const ARMOUR: List = List { at: 0x174, len: 200 };

/// MsGetSaveWindow: the window kinds that show one of the slot's own lists (the others are built from the
/// party, the monsters or the inventory).
pub fn window_list(window: u8) -> Option<List> {
    Some(match window {
        0 => TOP,
        1 => BLACK_MAGIC,
        2 => WHITE_MAGIC,
        3 => SKILLS,
        4 => OVERDRIVE_TECHNIQUES,
        7 => WEAPONS,
        0xc => OVERDRIVE_MENU,
        0xd => SIDE_MENU,
        0xe => SPECIALS,
        0xf => ARMOUR,
        _ => return None,
    })
}

/// The lists 7aefb0 keeps in order.
const SORTED: [List; 8] =
    [TOP, OVERDRIVE_MENU, SIDE_MENU, WHITE_MAGIC, BLACK_MAGIC, SKILLS, SPECIALS, OVERDRIVE_TECHNIQUES];

/// 7ad970's sort keys go into slot 0x12's lists (DAT 2310cd8 + 0x5070 on: no record uses them).
const SORT_SCRATCH_SLOT: usize = 0x12;

/// The lists of every slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLists {
    entries: Vec<u16>,
}

impl Default for CommandLists {
    /// MsBtlGetItemMem: all empty.
    fn default() -> Self {
        CommandLists { entries: vec![EMPTY; r::FULL_SLOTS * SLOT_ENTRIES] }
    }
}

impl CommandLists {
    fn index(slot: usize, list: List, i: usize) -> usize {
        slot * SLOT_ENTRIES + list.at + i
    }

    /// A slot's list (all of it, empty entries included).
    pub fn list(&self, slot: usize, list: List) -> &[u16] {
        let at = Self::index(slot, list, 0);
        self.entries.get(at..at + list.len).unwrap_or(&[])
    }

    pub fn get(&self, slot: usize, list: List, i: usize) -> u16 {
        self.entries.get(Self::index(slot, list, i)).copied().unwrap_or(EMPTY)
    }

    pub fn set(&mut self, slot: usize, list: List, i: usize, id: u16) {
        if let Some(e) = self.entries.get_mut(Self::index(slot, list, i)) {
            *e = id;
        }
    }

    /// The commands a slot's list holds, in order, empty entries left out.
    pub fn commands(&self, slot: usize, list: List) -> Vec<u16> {
        self.list(slot, list).iter().copied().filter(|&e| e != EMPTY).collect()
    }

    /// Insert `id` at `pos` of the overdrive menu, the entries from there moving down one (the last drops).
    fn insert_overdrive(&mut self, slot: usize, pos: usize, id: u16) {
        for i in (pos + 1..OVERDRIVE_MENU.len).rev() {
            let above = self.get(slot, OVERDRIVE_MENU, i - 1);
            self.set(slot, OVERDRIVE_MENU, i, above);
        }
        self.set(slot, OVERDRIVE_MENU, pos, id);
    }
}

/// 79ad30: a command's learned bit (1, record +0x664) and its command flag (2, +0x690).
pub fn learned(rec: &[u8], command: u32) -> u8 {
    let word = (command & 0xfff) as usize >> 4;
    let bit = 1u16 << (command & 0xf);
    let mut v = u8::from(rec.u16_at(r::LEARNED + word * 2) & bit != 0);
    if rec.u16_at(r::COMMAND_FLAGS + word * 2) & bit != 0 {
        v |= 2;
    }
    v
}

/// 79c070: set or clear a command's learned bit.
pub fn set_learned(rec: &mut [u8], command: u32, on: bool) {
    let at = r::LEARNED + ((command & 0xfff) as usize >> 4) * 2;
    let bit = 1u16 << (command & 0xf);
    let v = rec.u16_at(at);
    rec.set_u16(at, if on { v | bit } else { v & !bit });
}

/// An equipment save record of `kind` (0 weapon, 1 armour) the slot owns and may use (+2 present, +3 flags
/// bit 1 not set, +4 owner, +5 kind), by save slot.
fn owned_equipment(save: &[u8], slot: usize, kind: u8) -> impl Iterator<Item = usize> + '_ {
    (0..items::EQUIPMENT_SLOTS).filter(move |&i| {
        let e = save::EQUIPMENT + i * save::EQUIPMENT_SIZE;
        save.u8_at(e + 2) != 0
            && save.u8_at(e + 5) == kind
            && usize::from(save.u8_at(e + 4)) == slot
            && save.u8_at(e + 3) & 2 == 0
    })
}

/// MsGetBattleList(10): who the party can switch in: the reserve order's (save +0x3d5b as copied, 0x11) in
/// battle, not escaped and on the field (or counted so) — the summoner's index in that order left out — then
/// characters 0–7 so, the summoner left out, not listed yet.
pub fn switch_list(b: &Battle) -> Vec<u8> {
    let standing = |s: usize| {
        let rec = b.records.get(s);
        rec.u8_at(r::IN_BATTLE) != 0
            && rec.u8_at(r::ESCAPED) == 0
            && (rec.u8_at(r::ACTIVE) != 0 || rec.u8_at(r::COUNTS_AS_ACTIVE) != 0)
    };
    let summoner = b.globals.summoner;
    let mut list = Vec::new();
    for (i, &who) in b.reserve_order.iter().take(0x11).enumerate() {
        // The original compares the summoner with the index into the order here, with the slot below.
        if who != 0xff && standing(usize::from(who)) && usize::from(summoner) != i {
            list.push(who);
        }
    }
    for s in 0..8u8 {
        if standing(usize::from(s)) && summoner != s && !list.contains(&s) {
            list.push(s);
        }
    }
    list
}

/// MsSetRamChrAbility (79bb50): a character's or aeon's learned commands (its own six words from the save
/// record +0x3e, the shared sixteen from save +0x3d6c), the submenu entries learned when any of their
/// category is (or by the category's own rule), the commands of other owners unlearned, then every command
/// placed in or taken out of its list, the lists sorted and the scripts' added commands put back.
pub fn set_up(b: &mut Battle, tables: &BattleTables, save: &[u8], slot: usize) {
    let base = save::RECORDS + slot * save::RECORD_SIZE;
    {
        let rec = b.records.get_mut(slot);
        for i in 0..6 {
            rec.set_u16(r::LEARNED + 2 * i, save.u16_at(base + save_record::LEARNED + 2 * i));
        }
        for i in 0..16 {
            rec.set_u16(r::SHARED_LEARNED + 2 * i, save.u16_at(save::SHARED_COMMANDS + 2 * i));
        }
    }
    let command =
        |id: u32| kernel_record(&tables.command, id & 0xfff).map(|k| k.bytes.to_vec()).unwrap_or_default();
    let magus = (0xf..=0x11).contains(&slot);
    for id in 0..COMMANDS {
        let k = command(id);
        if k.u8_at(0x16) & 0xf8 == 8 {
            let category = k.u8_at(0x17);
            let rec = b.records.get(slot);
            let mut on = (0..COMMANDS).any(|other| {
                let o = command(other);
                o.u8_at(0x16) & 7 == 0 && o.u8_at(0x18) == category && learned(rec, other) & 1 != 0
            });
            match category {
                // An aeon has joined (save records 8–0x11, +0x2c bit 0).
                5 => {
                    if (8..0x12).any(|a| {
                        save.u8_at(save::RECORDS + a * save::RECORD_SIZE + save_record::PARTY_FLAGS) & 1 != 0
                    }) {
                        on = true;
                    }
                }
                // An item is held.
                6 | 0x11 => {
                    if (0..items::ITEM_SLOTS).any(|i| {
                        save.u16_at(items::offset::ITEM_IDS + 2 * i) != 0
                            && save.u8_at(items::offset::ITEM_COUNTS + i) != 0
                    }) {
                        on = true;
                    }
                }
                7 => {
                    if owned_equipment(save, slot, 0).next().is_some() {
                        on = true;
                    }
                }
                0xf => {
                    if owned_equipment(save, slot, 1).next().is_some() {
                        on = true;
                    }
                }
                10 => on = !switch_list(b).is_empty(),
                _ => {}
            }
            set_learned(b.records.get_mut(slot), id, on);
        }
        let owner = k.u8_at(0x19);
        let keep = if owner == 0xff { slot != 0xe && !magus } else { usize::from(owner) == slot };
        if !keep {
            set_learned(b.records.get_mut(slot), id, false);
        }
    }
    for id in 0..COMMANDS {
        let k = command(id);
        let list = if k.u8_at(0x16) & 7 != 0 {
            let flags = k.u32_at(0x1c);
            Some(if flags & 0x1000 != 0 {
                OVERDRIVE_MENU
            } else if flags & 0x800 != 0 {
                SIDE_MENU
            } else {
                TOP
            })
        } else {
            match k.u8_at(0x18) {
                1 => Some(BLACK_MAGIC),
                2 => Some(WHITE_MAGIC),
                3 => Some(SKILLS),
                4 => Some(OVERDRIVE_TECHNIQUES),
                0xe => Some(SPECIALS),
                _ => None,
            }
        };
        let Some(list) = list else { continue };
        // 1 to place, 0 to take out, −1 once found placed.
        let mut place = i32::from(learned(b.records.get(slot), id) & 1);
        let mut free = None;
        let entry = COMMAND + id as u16;
        for i in 0..list.len {
            let e = b.command_lists.get(slot, list, i);
            if e == EMPTY && free.is_none() {
                free = Some(i);
            }
            if e == entry {
                if place == 0 {
                    b.command_lists.set(slot, list, i, EMPTY);
                } else {
                    place = -1;
                }
            }
        }
        if let (true, Some(i)) = (place > 0, free) {
            b.command_lists.set(slot, list, i, entry);
        }
    }
    sort(&mut b.command_lists, tables, slot);
    let rec = b.records.get(slot);
    for n in 0..usize::from(rec.u8_at(r::ADDED_COUNT)) {
        let pos = usize::from(rec.u8_at(r::ADDED_POSITIONS + n));
        let id = rec.u16_at(r::ADDED_COMMANDS + 2 * n);
        b.command_lists.insert_overdrive(slot, pos, id);
    }
}

/// 7aefb0 / 7ad970: each of a slot's menus ordered by its commands' +0x5c (empty entries and other ids last),
/// a bubble sort that swaps only on a strictly greater key.
fn sort(lists: &mut CommandLists, tables: &BattleTables, slot: usize) {
    for list in SORTED {
        for i in 0..list.len {
            let e = lists.get(slot, list, i);
            let key = if e != EMPTY && u32::from(e) & 0xffff_f000 == 0x3000 {
                kernel_record(&tables.command, u32::from(e) & 0xfff)
                    .map_or(0, |k| u16::from(k.bytes.u8_at(0x5c)))
            } else {
                0x100
            };
            lists.set(SORT_SCRATCH_SLOT, list, i, key);
        }
        loop {
            let mut swapped = false;
            for i in 0..list.len.saturating_sub(1) {
                let (a, b) =
                    (lists.get(SORT_SCRATCH_SLOT, list, i), lists.get(SORT_SCRATCH_SLOT, list, i + 1));
                if b < a {
                    lists.set(SORT_SCRATCH_SLOT, list, i, b);
                    lists.set(SORT_SCRATCH_SLOT, list, i + 1, a);
                    let (x, y) = (lists.get(slot, list, i), lists.get(slot, list, i + 1));
                    lists.set(slot, list, i, y);
                    lists.set(slot, list, i + 1, x);
                    swapped = true;
                }
            }
            if !swapped {
                break;
            }
        }
    }
}

/// 79ca80: the weapons, then the armour, the slot owns and may use, by save slot, from each list's start.
pub fn set_up_equipment(lists: &mut CommandLists, save: &[u8], slot: usize) {
    for (kind, list) in [(0u8, WEAPONS), (1, ARMOUR)] {
        for (i, e) in owned_equipment(save, slot, kind).enumerate() {
            lists.set(slot, list, i, EQUIPMENT + e as u16);
        }
    }
}

/// btl_chr_init's monster menu: 0x3001 first, then the stats' sixteen words (+0x50) that are not 0, the rest
/// empty.
pub fn set_up_monster(lists: &mut CommandLists, stats: &[u8], slot: usize) {
    lists.set(slot, TOP, 0, 0x3001);
    let mut n = 1;
    for k in 0..16 {
        let id = stats.u16_at(0x50 + 2 * k);
        if n < TOP.len && id != 0 {
            lists.set(slot, TOP, n, id);
            n += 1;
        }
    }
    for i in n..TOP.len {
        lists.set(slot, TOP, i, EMPTY);
    }
}

/// 7ac840: the scripts add `id` to the overdrive menus of the slots `target` picks (from `own`) at `pos` (0–7),
/// each record keeping it (four at most) so the lists' next set-up puts it back. Returns how many took it.
pub fn add_overdrive_command(b: &mut Battle, own: u8, id: u16, target: i32, pos: i32) -> i32 {
    let picked = super::natives::select(b, own, target, false, true);
    let pos = pos.clamp(0, 7) as usize;
    let mut added = 0;
    for slot in 0..r::FULL_SLOTS {
        if picked >> slot & 1 == 0 {
            continue;
        }
        let rec = b.records.get_mut(slot);
        let n = usize::from(rec.u8_at(r::ADDED_COUNT));
        if n < 4 {
            rec.set_u16(r::ADDED_COMMANDS + 2 * n, id);
            rec.set_u8(r::ADDED_POSITIONS + n, pos as u8);
            rec.set_u8(r::ADDED_COUNT, n as u8 + 1);
            b.command_lists.insert_overdrive(slot, pos, id);
            added += 1;
        }
    }
    added
}

/// MsActDelCom (7acb40): the scripts take `id` out of the overdrive menus of the slots `target` picks: out of
/// the record's added commands (the later ones moving up; their positions stay where they were, as in the
/// original) and out of the menu (the entries below moving up, the last emptied).
pub fn remove_overdrive_command(b: &mut Battle, own: u8, id: u16, target: i32) {
    let picked = super::natives::select(b, own, target, false, true);
    for slot in 0..r::FULL_SLOTS {
        if picked >> slot & 1 == 0 {
            continue;
        }
        let rec = b.records.get_mut(slot);
        let Some(n) = (0..4).find(|&n| rec.u16_at(r::ADDED_COMMANDS + 2 * n) == id) else { continue };
        for k in n..3 {
            let next = rec.u16_at(r::ADDED_COMMANDS + 2 * (k + 1));
            rec.set_u16(r::ADDED_COMMANDS + 2 * k, next);
        }
        rec.set_u16(r::ADDED_COMMANDS + 6, EMPTY);
        let count = rec.u8_at(r::ADDED_COUNT).wrapping_sub(1);
        rec.set_u8(r::ADDED_COUNT, count);
        let Some(at) = (0..OVERDRIVE_MENU.len).find(|&i| b.command_lists.get(slot, OVERDRIVE_MENU, i) == id)
        else {
            continue;
        };
        for i in at..OVERDRIVE_MENU.len - 1 {
            let below = b.command_lists.get(slot, OVERDRIVE_MENU, i + 1);
            b.command_lists.set(slot, OVERDRIVE_MENU, i, below);
        }
        b.command_lists.set(slot, OVERDRIVE_MENU, OVERDRIVE_MENU.len - 1, EMPTY);
    }
}
