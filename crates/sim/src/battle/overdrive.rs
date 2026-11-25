//! Overdrive charge (MsLimitUp) and the overdrive modes' events: what each mode (+0x5bb, the save record's
//! +0x38) charges for, and the counts toward learning a mode (MsLimitTypeDamageCheck: save record +0x60 a u16
//! count per mode, +0x88 the learned modes; the battle record +0x6f0 the modes counted since the last input,
//! MsCheckStatusAfterInput clearing it).
//!
//! Mode numbers as the charge code tests them: 0 damage dealt, 1 an ally hurt, 2 damage taken, 3 healing an
//! ally, 4–6 / 10 statuses, 7–9 kills, 0xb a victory, 0xc, 0xd every turn, 0xf a turn while weak, 0x10 a turn
//! alone, 0x13 damage taken by its formula's plain value.

use super::Battle;
use super::damage::{self, Against};
use super::records::{self as r, Fields};

/// Save record fields for the modes.
mod save_record {
    pub const RECORDS: usize = 0x55cc;
    pub const SIZE: usize = 0x94;
    pub const MODE_COUNTS: usize = 0x60;
    pub const LEARNED_MODES: usize = 0x88;
}

/// The record's damage image (MsSetChrImageDamageAttack): the larger of formulas 0xe (strength) and 0x14
/// (magic) with power 16 on itself, no variance; kept at +0x6f4.
pub fn damage_image(rec: &mut [u8]) {
    let own = rec.to_vec();
    let mut none = || 0u32;
    let (strength, _) =
        damage::formula(&own, &own, None, 0xe, 0x10, 0, Against::Hp, false, &mut none, 0, None);
    let (magic, _) = damage::formula(&own, &own, None, 0x14, 0x10, 0, Against::Hp, false, &mut none, 0, None);
    rec.set_i32(r::DAMAGE_IMAGE, if strength < magic { magic } else { strength });
}

/// MsLimitUp: charge a record's overdrive (none while status word 2 bit 10, fallen or falling): ×3 with
/// ability word 2 bit 1, ×2 with bit 0 (or bit 2 while weak), ×1.5 / ×2 with limit flags 0x20 / 0x40, none
/// with status word 2 bit 6, ×2 with its bit 7; ability word 2 bit 3 turns the charge into AP instead (not
/// ported). Returns the charge.
pub fn charge(b: &mut Battle, slot: usize, amount: u32) -> u32 {
    let rec = b.records.get(slot);
    if rec.u16_at(r::STATUS2) & 0x400 != 0 || rec.u8_at(r::DEATH_STATE) != 0 || rec.u8_at(r::FALLING) != 0 {
        return amount;
    }
    let words = rec.u16_at(0x6be);
    let mut amount = amount;
    let weak = super::setup::weak_level(rec.i32_at(r::HP), rec.i32_at(r::MAX_HP)) > 0;
    if words & 2 != 0 {
        amount *= 3;
    } else if words & 1 != 0 || (words & 4 != 0 && weak) {
        amount *= 2;
    }
    let limit = rec.u8_at(0x640);
    if limit & 0x20 != 0 {
        amount = (amount as i32 * 3 / 2) as u32;
    }
    if limit & 0x40 != 0 {
        amount *= 2;
    }
    let status2 = rec.u16_at(r::STATUS2);
    let mut gain = if status2 & 0x40 != 0 { 0 } else { amount };
    if status2 as u8 & 0x80 != 0 {
        gain *= 2;
    }
    if words as u8 & 8 != 0 {
        log::error!("GAP: overdrive charge into AP (ability word 2 bit 3, chr_ap_to_next) is not ported");
    }
    let rec = b.records.get_mut(slot);
    let before = rec.u8_at(r::OVERDRIVE);
    let max = rec.u8_at(r::OVERDRIVE_MAX);
    let after = r::clamp(i32::from(before) + gain as i32, 0, i32::from(max)) as u8;
    rec.set_u8(r::OVERDRIVE, after);
    if before < after && after == max {
        log::trace!(
            "battle: slot {slot:#x}'s overdrive full (the save's count, MsSaveAddInfoData, not kept)"
        );
    }
    gain
}

/// MsLimitTypeDamageCheck: once per input per mode, an event of `mode` counts toward learning it (characters
/// 0–6 standing, or any with `anyway`): the save's count goes down; at 0 for a mode not learned, a mode is
/// learned (DAT c02b, the message, set). Returns whether one was.
pub fn count_mode(b: &mut Battle, save: &mut [u8], slot: usize, mode: u32, anyway: bool) -> bool {
    if b.globals.battle_kind != 0 || slot >= 7 || mode >= 0x11 {
        return false;
    }
    let rec = b.records.get(slot);
    if !((rec.u8_at(r::DEATH_STATE) == 0 && rec.u8_at(r::FALLING) == 0) || anyway) {
        return false;
    }
    let bit = 1u32 << mode;
    if rec.u32_at(r::MODES_COUNTED) & bit != 0 {
        return false;
    }
    let base = save_record::RECORDS + slot * save_record::SIZE;
    let at = base + save_record::MODE_COUNTS + mode as usize * 2;
    let count = save.u16_at(at) as i16;
    if count == -1 {
        return false;
    }
    let counted = b.records.get(slot).u32_at(r::MODES_COUNTED) | bit;
    b.records.get_mut(slot).set_u32(r::MODES_COUNTED, counted);
    let learned = save.u32_at(base + save_record::LEARNED_MODES);
    let count = if count != 0 { count - 1 } else { count };
    save.set_u16(at, count as u16);
    if count == 0 && learned >> mode & 1 == 0 {
        b.globals.mode_learned = true;
        return true;
    }
    false
}

/// Count the mode and charge when it is the record's.
fn mode_event(b: &mut Battle, save: &mut [u8], slot: usize, mode: u8, anyway: bool, amount: u32) {
    count_mode(b, save, slot, u32::from(mode), anyway);
    if b.records.get(slot).u8_at(r::OVERDRIVE_MODE) == mode {
        charge(b, slot, amount);
    }
}

/// 7b0d50: a hit's HP result `hp` (and its formula's plain value) between `attacker` and `target`.
pub fn on_hit(
    b: &mut Battle,
    save: &mut [u8],
    attacker: usize,
    target: usize,
    hp: i32,
    plain: i32,
    counted: bool,
) {
    let a_monster = r::is_monster_slot(attacker);
    let t_monster = r::is_monster_slot(target);
    let t_max = b.records.get(target).u32_at(r::MAX_HP).max(1);
    if b.records.get(target).u8_at(r::OVERDRIVE_MODE) == 0x13 && hp >= 0 && a_monster && !t_monster {
        charge(b, target, (plain as u32).wrapping_mul(0x12) / t_max + 1);
    }
    if hp < 1 {
        if hp < 0 && !a_monster && !t_monster && attacker != target {
            count_mode(b, save, attacker, 3, false);
            if b.records.get(attacker).u8_at(r::OVERDRIVE_MODE) == 3 {
                let t = b.records.get(target);
                let missing = t.u32_at(r::MAX_HP) as i32 - t.i32_at(r::HP);
                let healed = if -missing != hp && missing <= -hp { missing } else { -hp };
                charge(b, attacker, ((healed << 4) as u32) / t_max + 1);
            }
        }
    } else if a_monster {
        if !t_monster {
            mode_event(b, save, target, 2, false, (hp as u32).wrapping_mul(0x1e) / t_max + 1);
            for ally in 0..7 {
                if b.records.get(ally).u8_at(r::ACTIVE) != 0 && ally != target {
                    mode_event(b, save, ally, 1, false, (hp as u32).wrapping_mul(0x14) / t_max + 1);
                }
            }
        }
    } else if t_monster && counted {
        count_mode(b, save, attacker, 0, false);
        let image = b.records.get(attacker).i32_at(r::DAMAGE_IMAGE);
        let mode = b.records.get(attacker).u8_at(r::OVERDRIVE_MODE);
        if image != 0 {
            if mode == 0 {
                charge(b, attacker, ((hp * 10 / image + 1) as u32).min(0x10));
            }
            if mode == 0x13 {
                charge(b, attacker, (((hp << 4) / image) / 10 + 1) as u32);
            }
        } else if mode == 0 || mode == 0x13 {
            log::error!("GAP: overdrive charge for damage dealt with no damage image (+0x6f4 is 0)");
        }
    }
}

/// MsLimitTypeStatusCheck: a hit's statuses (`class80` of class 0x80 changed, the hit kind's bits) between
/// `attacker` and `target`: a monster's on a character count modes 5 (status), 6 (kind bit 0), 10 (bit 1) for
/// the target, even fallen; a character's on a monster mode 4.
pub fn on_status(b: &mut Battle, save: &mut [u8], attacker: usize, target: usize, class80: u8, kind: u8) {
    let a_monster = r::is_monster_slot(attacker);
    let t_monster = r::is_monster_slot(target);
    if a_monster && !t_monster {
        if class80 > 0 {
            mode_event(b, save, target, 5, true, 0x10);
        }
        if kind & 1 != 0 {
            mode_event(b, save, target, 6, true, 0x10);
        }
        if kind & 2 != 0 {
            mode_event(b, save, target, 10, true, 10);
        }
    } else if !a_monster && t_monster && class80 > 0 {
        mode_event(b, save, attacker, 4, false, 0x10);
    }
}

/// 7b0f80: `attacker` felled `target`: a character's allies on the field (mode 7) or the killer (8; 9 for a
/// big monster) count and charge.
pub fn on_kill(b: &mut Battle, save: &mut [u8], attacker: usize, target: usize) {
    let a_monster = r::is_monster_slot(attacker);
    let t_monster = r::is_monster_slot(target);
    if !t_monster && a_monster {
        for ally in 0..7 {
            if b.records.get(ally).u8_at(r::ACTIVE) != 0 && ally != target {
                mode_event(b, save, ally, 7, false, 0x1e);
            }
        }
        return;
    }
    if !a_monster && t_monster {
        mode_event(b, save, attacker, 8, false, 0x14);
        let image = b.records.get(attacker).i32_at(r::DAMAGE_IMAGE);
        let t_max = b.records.get(target).i32_at(r::MAX_HP);
        if image * 0x14 < t_max || t_max > 9999 {
            count_mode(b, save, attacker, 9, false);
        }
        if b.records.get(attacker).u8_at(r::OVERDRIVE_MODE) == 9 && ((image * 3) as u32) < t_max as u32 {
            charge(b, attacker, 0x14);
        }
    }
}

/// 7b1540: a victory: characters 0–6 on the field count mode 0xb and charge.
pub fn on_victory(b: &mut Battle, save: &mut [u8]) {
    for slot in 0..7 {
        if b.records.get(slot).u8_at(r::ACTIVE) != 0 {
            mode_event(b, save, slot, 0xb, false, 0x14);
        }
    }
}

/// 7b13c0, the charge part: a character's turn (slots 0–6): mode 0xd every turn, 0xf while weak, 0x10 alone.
pub fn on_turn(b: &mut Battle, save: &mut [u8], slot: usize) {
    if slot > 6 {
        return;
    }
    mode_event(b, save, slot, 0xd, false, 3);
    let rec = b.records.get(slot);
    if super::setup::weak_level(rec.i32_at(r::HP), rec.i32_at(r::MAX_HP)) > 0 {
        mode_event(b, save, slot, 0xf, false, 5);
    }
    let others = (0..r::PARTY_SLOTS).filter(|&s| {
        let o = b.records.get(s);
        s != slot
            && o.u8_at(r::ACTIVE) != 0
            && o.u8_at(r::TAKES_TURNS) != 0
            && o.u8_at(r::DEATH_STATE) == 0
            && o.u8_at(r::FALLING) == 0
    });
    if others.count() == 0 {
        mode_event(b, save, slot, 0x10, false, 0x10);
    }
    log::trace!("battle: 7b13c0's other turn-start checks are not ported");
}
