//! The party's items in battle: the Item and Use lists (7906a0, from the save's inventory in its order) and
//! MsUseItem, which takes a queued command's items out of the inventory (MsSetBtlCommand) and puts them back
//! when the command does not happen (MsBtlReadManage).

use super::Battle;
use super::records::{self as r, Fields};
use crate::items;

/// The lists' length (0x70, the inventory's).
pub const LIST_LEN: usize = items::ITEM_SLOTS;

/// The battle's item lists (DAT c6b6 / c796), 0xff after the last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLists {
    /// Items the Item command offers (kernel item +0x1c bit 1 without bit 10).
    pub item: Vec<u16>,
    /// Items only Use offers (bits 1 and 10: grenades, gems, Al Bhed potions…).
    pub usable: Vec<u16>,
}

impl Default for ItemLists {
    fn default() -> Self {
        ItemLists { item: vec![0xff; LIST_LEN], usable: vec![0xff; LIST_LEN] }
    }
}

/// 7906a0: both lists from the inventory's ids (save +0x3ecc, MsSaveItemTypeBuffer), in its order: every id
/// not 0xff whose item has +0x1c bit 1, into the Use list with bit 10, else the Item list.
pub fn set_up_lists(b: &mut Battle, tables: &super::BattleTables, save: &[u8]) {
    let mut lists = ItemLists { item: Vec::new(), usable: Vec::new() };
    for i in 0..LIST_LEN {
        let id = save.u16_at(items::offset::ITEM_IDS + 2 * i);
        if id == 0xff {
            continue;
        }
        let flags =
            super::kernel_record(&tables.items, u32::from(id) & 0xfff).map_or(0, |k| k.bytes.u32_at(0x1c));
        if flags & 2 != 0 {
            if flags & 0x400 == 0 { lists.item.push(id) } else { lists.usable.push(id) }
        }
    }
    lists.item.resize(LIST_LEN, 0xff);
    lists.usable.resize(LIST_LEN, 0xff);
    b.item_lists = lists;
}

/// MsSaveItemUse in battle: the inventory's change (items::add_item), then the lists again. Whether it changed.
pub fn save_item_use(b: &mut Battle, save: &mut [u8], id: u16, n: i32) -> bool {
    if id & 0xf000 != 0x2000 || n == 0 {
        return false;
    }
    let changed = items::add_item(save, id, n);
    if changed && let Some(tables) = b.tables.clone() {
        set_up_lists(b, &tables, save);
    }
    changed
}

/// MsUseItem: `n` of each item a command record's commands name (MsGetCommand's id 0x2nnn), for a character
/// (not a monster slot); a 0x311e (Mix) command stops it. Returns how many changes failed (MsSaveItemUse's −1
/// each).
pub fn use_items(b: &mut Battle, save: &mut [u8], slot: u8, record: &[u8], n: i32) -> i32 {
    let Some(tables) = b.tables.clone() else { return 0 };
    let mut failed = 0;
    for i in 0..usize::from(record.u8_at(3)) {
        let at = 8 + i * 0x10;
        let id = super::hits::command_record(&tables, &record[at..at + 4]).map_or(0xffff_ffff, |(_, id)| id);
        if id == 0x311e {
            return failed;
        }
        if id & 0xffff_f000 == 0x2000
            && !r::is_monster_slot(usize::from(slot))
            && !save_item_use(b, save, id as u16, n)
        {
            failed -= 1;
        }
    }
    failed
}
