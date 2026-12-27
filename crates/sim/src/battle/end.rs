//! The battle's spoils and its end.
//!
//! Every monster that falls adds its rewards (7990d0, from its file's rewards record: +0 gil, +2 AP (+4 when
//! overkilled), two drops with chances +8 / +9, items +0xc (normal, rare) and amounts +0x14, the overkill
//! ones at +0x18 / +0x20, an equipment chance +0xb) to the spoils (DAT 2310ea0). At the end MsBtlGetTerm keeps
//! the AP only of characters who acted and still stand, 785fc0 writes the records back to the save, and the
//! results screen pays the spoils out (AP into sphere levels, chr_gain_ap).

use super::Battle;
use super::records::{self as r, Fields};
use crate::field::rng_streams::RngStreams;

/// The spoils (DAT 2310ea0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spoils {
    /// In the battle at some point (+0, per character and aeon).
    pub appeared: [bool; r::PARTY_SLOTS],
    /// Ran a command (+0x24, characters).
    pub acted: [bool; r::PARTY_SLOTS],
    /// The AP at the battle's start (+0x38) and now (+0x80).
    pub ap_start: [i32; r::PARTY_SLOTS],
    pub ap: [i32; r::PARTY_SLOTS],
    pub gil: i32,
    /// Up to eight item stacks (+0xd4 ids, +0xe4 amounts, 99 at most).
    pub items: Vec<(u16, u8)>,
    /// Up to eight pieces of equipment dropped (+0xd2 count, +0xfe records of 0x16; ids 0x7000 + n at +0xee).
    pub equipment: Vec<[u8; 0x16]>,
}

/// 798ac0: an item joins the spoils.
pub(crate) fn add_item(spoils: &mut Spoils, id: u16, amount: i32) {
    if id == 0 || amount < 1 {
        return;
    }
    if let Some(e) = spoils.items.iter_mut().find(|e| e.0 == id) {
        e.1 = r::clamp(i32::from(e.1) + amount, 0, 99) as u8;
        return;
    }
    if spoils.items.len() < 8 {
        spoils.items.push((id, r::clamp(amount, 0, 99) as u8));
    }
}

/// MsApUp: a record's share of a monster's AP (none escaped; none with ability word 2 bit 6; doubled with
/// bit 4, tripled with bit 5 while standing on the field). Returns the gil factor (2 with bit 14).
pub(super) fn ap_up(rec: &[u8], ap: &mut i32, base: u32, gil_factor: i32) -> i32 {
    if rec.u8_at(r::ESCAPED) != 0 {
        return gil_factor;
    }
    let words = rec.u16_at(0x6be);
    let mut gain = if words & 0x40 != 0 { 0 } else { base };
    let mut factor = gil_factor;
    if rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(r::DEATH_STATE) == 0 {
        if words & 0x4000 != 0 {
            factor = 2;
        }
        if words & 0x20 != 0 {
            gain *= 3;
        } else if words & 0x10 != 0 {
            gain *= 2;
        }
    }
    *ap = r::clamp(ap.wrapping_add(gain as i32), 0, 999_999_999);
    factor
}

/// 7990d0: a fallen monster's rewards into the spoils. `status2` is its second status word as it fell.
pub fn monster_rewards(
    b: &mut Battle,
    killer: usize,
    monster: usize,
    status2: u16,
    random: &mut RngStreams,
    save: &[u8],
) {
    let rewards = b.records.rewards[monster * r::REWARD_SIZE..(monster + 1) * r::REWARD_SIZE].to_vec();
    let overkilled = b.records.get(monster).u8_at(0xf5f) != 0;
    let (ap, items_at, amounts_at) =
        if overkilled { (rewards.u16_at(4), 0x18, 0x20) } else { (rewards.u16_at(2), 0xc, 0x14) };
    let gil = i32::from(rewards.u16_at(0));
    let mut factor = 1;
    for slot in 0..r::PARTY_SLOTS {
        let rec = b.records.get(slot);
        factor = ap_up(rec, &mut b.spoils.ap[slot], u32::from(ap), factor);
    }
    let lang_b = b.language_type == Some(0xb);
    if b.records.get(monster).u8_at(0x701) == 2 {
        // Bribed: its bribe item (+0x2a) in an amount by the gil's chance (+0x708): (rewards +0x2c ·
        // √chance / 16 · (rng % 11 + 20) / 25 + rng & 1, the killer's damage stream), 1 to 99.
        let stream = super::setup::damage_stream(&b.records, killer);
        let r1 = (random.next(stream) as i32 % 0xb + 0x14) as f32;
        let root = f64::from(b.records.get(monster).i32_at(0x708)).sqrt() as f32;
        let x = f64::from(root) * f64::from(rewards.u8_at(0x2c)) * 0.0625 * f64::from(r1) / 25.0;
        let r2 = (random.next(stream) & 1) as f32;
        let mut amount = r::clamp((f64::from(r2) + x) as f32 as i32, 1, 99);
        let mut item = rewards.u16_at(0x2a);
        if lang_b && item == 0x2065 {
            item = 0x2048;
            amount = 4;
        }
        add_item(&mut b.spoils, item, amount);
    } else {
        b.spoils.gil = r::clamp(factor * gil + b.spoils.gil, 0, 999_999_999);
        for k in 0..2 {
            let chance = i32::from(rewards.u8_at(8 + k));
            if (random.next(10) as i32) % 0xff >= chance {
                continue;
            }
            let rare = usize::from(random.next(11) & 0xff < 0x20);
            let mut id = rewards.u16_at(items_at + 2 * (2 * k + rare));
            let amount = i32::from(rewards.u8_at(amounts_at + 2 * k + rare));
            // A monster that fell under one of five statuses drops that status's item instead.
            id = match status2 {
                s if s & 2 != 0 => 0x2046,
                s if s & 4 != 0 => 0x2047,
                s if s & 8 != 0 => 0x2048,
                s if s & 0x10 != 0 => id,
                s if s & 0x20 != 0 => 0x2049,
                _ => id,
            };
            let mut amount = amount;
            if lang_b && id == 0x2065 {
                id = 0x2032;
                amount = if overkilled { 8 } else { 4 };
            }
            add_item(&mut b.spoils, id, amount);
        }
    }
    let equipment_chance = i32::from(rewards.u8_at(0xb));
    if (random.next(10) as i32) % 0xff < equipment_chance {
        equipment_drop(b, killer, &rewards, random, save);
    }
}

/// MsGetItem: a piece of equipment from the monster's rewards into the spoils (eight at most, 798bd0): for a
/// character who has joined (save record +0x2c bit 4), the killer counting three more times (Tidus when the
/// killer is no character), a weapon or armour (stream 0xc), +8..+0xa from the rewards' +0x2e / +0x30 / +0x2f,
/// (+0x2d ± 4) / 4 slots (1–4), the owner's and kind's ability table (+0x32 + (kind + owner · 2) · 0x10): its
/// first ability, then (+0x31 ± 4) / 8 draws (stream 0xd) of the other seven, one per ability group (a_ability
/// +0x69); named by its abilities (MsWeaponNameNum) with the owner's model.
fn equipment_drop(b: &mut Battle, killer: usize, rewards: &[u8], random: &mut RngStreams, save: &[u8]) {
    if b.spoils.equipment.len() >= 8 {
        return;
    }
    let joined = |c: usize| {
        save.u8_at(super::setup::save::RECORDS + c * super::setup::save::RECORD_SIZE + 0x2c) >> 4 & 1 != 0
    };
    let mut weight = (0..7).filter(|&c| joined(c)).count() as i32;
    let fallback = if killer < 7 {
        weight += 3;
        killer as u8
    } else {
        0
    };
    let roll = random.next(0xc) as i32 % weight.max(1);
    let mut seen = 0;
    let owner = (0..7u8)
        .find(|&c| {
            joined(usize::from(c)) && {
                seen += 1;
                roll < seen
            }
        })
        .unwrap_or(fallback);
    let mut e = [0u8; 0x16];
    e[2] = 1;
    e[4] = owner;
    e[5] = (random.next(0xc) & 1) as u8;
    e[6] = 0xff;
    e[8] = rewards.u8_at(0x2e);
    e[9] = rewards.u8_at(0x30);
    e[10] = rewards.u8_at(0x2f);
    let r1 = random.next(0xc);
    let r2 = random.next(0xc);
    let s = i32::from(rewards.u8_at(0x2d)) + ((r1 & 7) as i32 - 4);
    let slots = r::clamp((s + ((s >> 31) & 3)) >> 2, 1, 4) as u8;
    e[0xb] = slots;
    let a = i32::from(rewards.u8_at(0x31)) + ((r2 & 7) as i32 - 4);
    let mut draws = (a + ((a >> 31) & 7)) >> 3;
    let table = 0x32 + (usize::from(e[5]) + usize::from(owner) * 2) * 0x10;
    let entry = |k: usize| rewards.u16_at(table + 2 * k);
    let mut abilities: Vec<u16> = Vec::new();
    if slots != 0 && entry(0) != 0 {
        abilities.push(entry(0));
    }
    let group = |id: u16| {
        b.tables
            .as_ref()
            .and_then(|t| {
                super::kernel_record(&t.abilities, u32::from(id) & 0xfff).map(|k| k.bytes.u8_at(0x69))
            })
            .unwrap_or(0xff)
    };
    while draws > 0 {
        if usize::from(e[0xb]) <= abilities.len() {
            break;
        }
        let pick = entry(random.next(0xd) as usize % 7 + 1);
        if pick != 0 && !abilities.iter().any(|&h| group(h) == group(pick)) {
            abilities.push(pick);
        }
        draws -= 1;
    }
    for k in 0..4 {
        let id = abilities.get(k).copied().unwrap_or(0xff);
        e[0xe + 2 * k..0x10 + 2 * k].copy_from_slice(&id.to_le_bytes());
    }
    let name = crate::items::equipment_name_id(&e);
    e[0..2].copy_from_slice(&name.to_le_bytes());
    match b.item_tables.as_ref() {
        Some(t) => {
            let model = t.equipment_model(name, owner);
            e[0xc..0xe].copy_from_slice(&model.to_le_bytes());
        }
        None => log::error!("GAP: battle equipment drop without the item tables (its model, equip_name)"),
    }
    b.spoils.equipment.push(e);
}

/// FullCaptureMonster: a capture weapon's kill of a monster that has an arena number (+0x6d6, 0xff none) counts
/// one more of it (save +0x420c, up to 10) unless ten are held; whether it did (its messages 0x300a / 0x300b /
/// 0x300c are not shown).
pub fn capture(save: &mut [u8], index: u16) -> bool {
    if index == 0xff {
        return false;
    }
    let at = CAPTURES + usize::from(index & 0xfff);
    let n = save.u8_at(at);
    if n >= 10 {
        return false;
    }
    save.set_u8(at, (i32::from(n) + 1).min(10) as u8);
    true
}

/// 790af0: how many of a monster (its arena number) the arena holds.
pub fn captured(save: &[u8], index: i32) -> i32 {
    save.get(CAPTURES + (index & 0xfff) as usize).map_or(0, |&n| i32::from(n))
}

/// The monsters captured, a count each (save +0x420c).
const CAPTURES: usize = 0x420c;

/// MsBtlGetTerm: only characters who acted and stand keep their AP.
fn settle(b: &mut Battle, save: &mut [u8]) {
    for slot in 0..r::PARTY_SLOTS {
        let rec = b.records.get(slot);
        if !b.spoils.acted[slot] || rec.u8_at(r::DEATH_STATE) != 0 || rec.u8_at(r::FALLING) != 0 {
            b.spoils.ap[slot] = b.spoils.ap_start[slot];
        }
        if b.spoils.appeared[slot] {
            super::hits::save_add_info(b, save, slot, 0);
        }
    }
}

/// Save offsets the end writes.
mod save {
    pub const PARTY: usize = 0x3d58;
    pub const RECORDS: usize = 0x55cc;
    pub const RECORD_SIZE: usize = 0x94;
}

/// 785fc0 with 786930 / 7860b0: an aeon still out gives the party kept at its call back (7aeec0), then the
/// records back into the save: equipment, HP (a fallen character with no +0x6d8 countdown comes back with 1),
/// MP, the countdown, overdrive mode / charge / maximum; the party order.
fn write_back(b: &mut Battle, save: &mut [u8]) {
    super::party::restore_called_from(b);
    for slot in 0..r::PARTY_SLOTS {
        let rec = b.records.get(slot);
        let base = save::RECORDS + slot * save::RECORD_SIZE;
        save.set_u8(base + 0x2d, rec.u8_at(r::WEAPON));
        save.set_u8(base + 0x2e, rec.u8_at(r::ARMOUR));
        let mut countdown = u32::from(rec.u8_at(0x6d8));
        let mut hp = if rec.i32_at(r::HP) < 1 && countdown == 0 { 1 } else { rec.i32_at(r::HP) };
        let mut mp = rec.i32_at(r::MP);
        if countdown != 0 {
            countdown -= 1;
            if countdown == 0 {
                hp = save.i32_at(base + 0x24);
                mp = save.i32_at(base + 0x28);
            }
        }
        save.set_u8(base + 0x3d, countdown as u8);
        save.set_i32(base + 0x1c, r::clamp(hp, 0, save.i32_at(base + 0x24)));
        save.set_i32(base + 0x20, r::clamp(mp, 0, save.i32_at(base + 0x28)));
        save.set_u8(base + 0x38, rec.u8_at(r::OVERDRIVE_MODE));
        save.set_u8(base + 0x39, rec.u8_at(r::OVERDRIVE));
        save.set_u8(base + 0x3a, rec.u8_at(r::OVERDRIVE_MAX));
    }
    write_order(save, &b.front_line, &b.reserve_order);
}

/// 786930 / 7860b0: the party order, three and seventeen bytes; the commands everyone shares follow at once (a Ronso
/// Rage or a Swordplay move learned in this very battle is among the first).
fn write_order(save: &mut [u8], front: &[u8; 7], reserve: &[u8; 0x11]) {
    save[save::PARTY..save::PARTY + 3].copy_from_slice(&front[..3]);
    save[save::PARTY + 3..save::PARTY + 3 + 0x11].copy_from_slice(reserve);
}

/// chr_ap_to_next (784e90): the AP a character's next sphere level needs, by its levels (save record +0x3c and
/// +0x3b) and its ply_rom record's +0x11..+0x13 (+0x14 past level 100).
pub fn ap_to_next(tables: &super::BattleTables, save: &[u8], slot: usize) -> u32 {
    let base = save::RECORDS + slot * save::RECORD_SIZE;
    let rom =
        super::kernel_record(&tables.ply_rom, slot as u32).map(|k| k.bytes.to_vec()).unwrap_or_default();
    let level = u32::from(save.u8_at(base + 0x3c)) + u32::from(save.u8_at(base + 0x3b));
    if level < 0x65 {
        u32::from(rom.u8_at(0x13)) * (level + 1)
            + (u32::from(rom.u8_at(0x11)) * level * level * level) / 100
            + (u32::from(rom.u8_at(0x12)) * level * level) / 10
    } else {
        rom.u32_at(0x14)
    }
}

/// chr_gain_ap (784610): AP into a character's record (+0x14 total, +0x18 toward the next level), sphere
/// levels (+0x3b) gained while the level's need (784e90, from ply_rom +0x11..+0x14) is met, up to 99.
pub fn gain_ap(tables: &super::BattleTables, save: &mut [u8], slot: usize, ap: i32) {
    let base = save::RECORDS + slot * save::RECORD_SIZE;
    let gain = r::clamp(ap, 0, 999_999_999);
    let total = r::clamp(save.i32_at(base + 0x14).wrapping_add(gain), 0, 999_999_999);
    save.set_i32(base + 0x14, total);
    let mut toward = r::clamp(save.i32_at(base + 0x18).wrapping_add(gain), 0, 999_999_999) as u32;
    save.set_u32(base + 0x18, toward);
    let need = |save: &[u8]| ap_to_next(tables, save, slot);
    let mut needed = need(save);
    while needed <= toward {
        if (needed as i32) < 1 || save.u8_at(base + 0x3b) > 0x62 {
            return;
        }
        toward -= needed;
        save.set_u32(base + 0x18, toward);
        let lv = r::clamp(i32::from(save.u8_at(base + 0x3b)) + 1, 0, 99) as u8;
        save.set_u8(base + 0x3b, lv);
        needed = need(save);
    }
}

/// The end once the outcome is known: settle the spoils (the results screen pays them) and write the records back.
/// Returns the battle's result for the host.
pub fn finish(b: &mut Battle, save: &mut [u8]) -> u8 {
    settle(b, save);
    write_back(b, save);
    // 785fc0's end: MsSetSaveParam of the aeons (8–0x11).
    b.save_param_requests.extend(8..r::PARTY_SLOTS);
    // The field decides on a game over from the result (Event::finish_battle, AtelBattleEndCallback).
    b.commands.outcome
}

/// What the battle leaves for the results screen.
pub fn earned(b: &Battle) -> crate::results::Earned {
    let name = |slot| {
        let rec = b.records.get(slot);
        let raw = &rec[r::NAME..r::NAME + 0x28];
        raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())].to_vec()
    };
    crate::results::Earned { spoils: b.spoils.clone(), names: (0..8).map(name).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_battle_taught_stays() {
        let mut save = vec![0u8; crate::save::FFX_IMAGE_SIZE];
        let reserve: [u8; 0x11] = save[save::PARTY + 3..save::PARTY + 3 + 0x11].try_into().unwrap();
        // Seed Cannon by Lancet, a Swordplay move, a reel.
        for (chr, command) in [(3, 0x306a), (0, 0x3061), (4, 0x3075)] {
            crate::stats::set_command(&mut save, chr, command, true);
        }
        write_order(&mut save, &[3, 0, 4, 5, 1, 0xff, 0xff], &reserve);
        for (chr, command) in [(3, 0x306a), (0, 0x3061), (4, 0x3075)] {
            assert!(crate::stats::has_command(&save, chr, command), "{command:#x}");
        }
        assert_eq!(save[save::PARTY..save::PARTY + 3], [3, 0, 4]);
    }
}
