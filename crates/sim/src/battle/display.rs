//! The battle's display of the records' states through the battle's ET file (DAT 0112a95c): each look is a bind
//! effect (op_et_bindeff, which in the game always starts it) whose id is MsSetWeaponEffectAttribute(the record's
//! counter for the kind, the kind, the slot): the statuses' looks (79eff0 / MsStatusEffect, ids kept at +0xe30),
//! the status-look object (7faed0), stone and the other falls (MsStoneProcess), a critical hit, the hit and normal
//! looks (counted at +0xe13 / +0xe12 until MsEffectTerminate counts them back), the weapon looks (79ed40, ids at
//! +0xe90), the hit's status looks (79ee20, counted in DAT c8f8) and the reflection (+0xea4).

use super::Battle;
use super::records::{self as r, Fields};
use crate::et::status::{EtCall, EtFile, effect_attribute};

/// A look from the battle's ET file: thread `thread` of its program `n`, bound to `id`.
fn bind(b: &mut Battle, n: u32, thread: u32, id: u32) {
    b.et_calls.push(EtCall::BindEffect { file: EtFile::Battle, n, thread, id });
}

/// The id of the record's next look of a kind: MsSetWeaponEffectAttribute(its counter at `counter`, the kind, the
/// slot), the counter counted on.
fn next_id(b: &mut Battle, slot: usize, counter: usize, kind: u8) -> u32 {
    let rec = b.records.get_mut(slot);
    let c = rec.u16_at(counter);
    rec.set_u16(counter, c.wrapping_add(1));
    effect_attribute(c, kind, slot as u8)
}

/// MsStatusEffect (79ef40): one status record's look (`entry`: the look, the look in a special formation, the id
/// slot, flags): with the status off its kept look ends (MsStatusEffectClear); on and none kept, a new id (kind 3,
/// counter +0xe20) and, unless the flags' 0x10, the look started and its id kept.
pub fn status_effect(b: &mut Battle, slot: usize, entry: [u8; 4], on: bool) {
    if entry[0] == 0xff {
        return;
    }
    let at = 0xe30 + usize::from(entry[2]) * 4;
    let kept = b.records.get(slot).u32_at(at);
    if !on {
        if kept != 0 {
            b.et_calls.push(EtCall::BindFlags(kept, 0x4000));
            b.records.get_mut(slot).set_u32(at, 0);
        }
        return;
    }
    if kept != 0 {
        return;
    }
    let id = next_id(b, slot, 0xe20, 3);
    let look = if b.special() { entry[1] } else { entry[0] };
    if entry[3] & 0x10 == 0 {
        bind(b, 0, u32::from(look), id);
        b.records.get_mut(slot).set_u32(at, id);
    }
}

/// MsStatusEffectCheck (79e7c0): the record's status-look bits: 1 status bit 1, 2 +0xdce, 4 status bit 9, 8
/// +0x613, 0x10 +0x614, 0x20 the second word's bit 10.
fn status_look_bits(b: &Battle, slot: usize) -> u32 {
    let rec = b.records.get(slot);
    let status = rec.u16_at(r::STATUS);
    let mut v = u32::from(status & 2 != 0);
    if rec.u8_at(0xdce) != 0 {
        v |= 2;
    }
    if status & 0x200 != 0 {
        v |= 4;
    }
    if rec.u8_at(0x613) != 0 {
        v |= 8;
    }
    if rec.u8_at(0x614) != 0 {
        v |= 0x10;
    }
    if rec.u16_at(0x616) & 0x400 != 0 {
        v |= 0x20;
    }
    v
}

/// 79eff0: the record's status display: unless +0xdcd, every status record's look by its bit (the first word's
/// 12, the counters' 13, the second word's 16); then the status-look bits (+0x6f8) and, when they changed (+0x6fc)
/// and the record has a body, its status-look object (7faed0).
pub fn status_display(b: &mut Battle, slot: usize) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    if b.records.get(slot).u8_at(0xdcd) == 0 {
        use crate::traced_tables::{COUNTER_STATUSES, FLAG_STATUSES, SECOND_STATUSES};
        for (i, e) in FLAG_STATUSES.iter().enumerate() {
            let on = b.records.get(slot).u16_at(r::STATUS) >> i & 1 != 0;
            status_effect(b, slot, *e, on);
        }
        for (i, e) in COUNTER_STATUSES.iter().enumerate() {
            let on = b.records.get(slot).u8_at(0x608 + i) != 0;
            status_effect(b, slot, *e, on);
        }
        for (i, e) in SECOND_STATUSES.iter().enumerate() {
            let on = b.records.get(slot).u16_at(0x616) >> i & 1 != 0;
            status_effect(b, slot, *e, on);
        }
    }
    let look = status_look_bits(b, slot);
    b.records.get_mut(slot).set_u32(0x6f8, look);
    if look != b.records.get(slot).u32_at(0x6fc) && b.bodies.get(slot).is_some() {
        b.et_calls.push(EtCall::StatusLook { slot: slot as u8, look });
    }
    b.records.get_mut(slot).set_u32(0x6fc, look);
}

/// 79f110: every status look the record keeps (+0xe30, 0x18) ended (MsStatusEffectClear); how many.
pub fn clear_status_looks(b: &mut Battle, slot: usize) -> u32 {
    let mut n = 0;
    for k in 0..0x18 {
        let at = 0xe30 + k * 4;
        let id = b.records.get(slot).u32_at(at);
        if id != 0 {
            b.et_calls.push(EtCall::BindFlags(id, 0x4000));
            b.records.get_mut(slot).set_u32(at, 0);
            n += 1;
        }
    }
    n
}

/// MsResetWeaponEffectAttribute (79ea90): the weapon looks the record keeps (+0xe90, four) ended; how many.
pub fn clear_weapon_looks(b: &mut Battle, slot: usize) -> u32 {
    let mut n = 0;
    for k in 0..4 {
        let at = 0xe90 + k * 4;
        let id = b.records.get(slot).u32_at(at);
        if id != 0 {
            n += 1;
            b.et_calls.push(EtCall::BindFlags(id, 0x4000));
            b.records.get_mut(slot).set_u32(at, 0);
        }
    }
    n
}

/// 79e830(slot): the record's magic start look (+0xea0) lets go (7fc920: its object's +0xb0 0x1000) and is
/// forgotten; for a record whose command's end is 8 (+0xdea) slots 0x10 and 0x11 first.
pub fn magic_start_release(b: &mut Battle, slot: u8) {
    if slot == 0xff {
        return;
    }
    let s = usize::from(slot);
    if b.records.get(s).u8_at(r::AFTER_COMMAND) == 8 {
        magic_start_release(b, 0x10);
        magic_start_release(b, 0x11);
    }
    let id = b.records.get(s).u32_at(0xea0);
    if id != 0 {
        b.et_calls.push(EtCall::BindFlags(id, 0x1000));
        b.records.get_mut(s).set_u32(0xea0, 0);
    }
}

/// MsStoneProcess (79e3d0)(slot, kind): a fall's look by kind (kind 1 for a record of class 3, +0x701): 2 thread
/// 0x29, 3 0x2a, 4 0x2b, 5 0x2c, 7 0x39 (look kind 0xf, +0xe17 off), each with its sound (MsRegSEplay: 0x4c, 0x1c,
/// 0x1b, 0x49, 0x58), 8 0x2c without one; the look bound (kind 4, counter +0xe1e) and +0x3f7 set. Whether one came.
pub fn stone(b: &mut Battle, slot: u8, kind: u32) -> bool {
    if slot == 0xff {
        return false;
    }
    let s = usize::from(slot);
    let kind = if b.records.get(s).u8_at(0x701) == 3 { 1 } else { kind };
    let mut look_kind = 4;
    let (thread, sound) = match kind {
        2 => (0x29, Some(0x4c)),
        3 => (0x2a, Some(0x1c)),
        4 => (0x2b, Some(0x1b)),
        5 => (0x2c, Some(0x49)),
        7 => {
            look_kind = 0xf;
            b.records.get_mut(s).set_u8(0xe17, 0);
            (0x39, Some(0x58))
        }
        8 => (0x2c, None),
        _ => return false,
    };
    if let Some(snd) = sound {
        super::sounds::reg_play(b, slot, snd);
    }
    let id = next_id(b, s, 0xe1e, look_kind);
    b.records.get_mut(s).set_u8(0x3f7, 1);
    bind(b, 0, thread, id);
    true
}

/// MsEtCriticalEffect (79e590): a critical hit's look (thread 0x36, kind 0xc, counter +0xe1e); its id.
pub fn critical(b: &mut Battle, slot: u8) -> u32 {
    let id = next_id(b, usize::from(slot), 0xe1e, 0xc);
    bind(b, 0, 0x36, id);
    id
}

/// MsSetChrEffect (79eb10)(slot, n, kind, thread, own) with DAT a917 (a menu switch) off: a look of the body's
/// own ET data (its record's +0x4c), its id from the counter +0xe22 (kind 1) or +0xe1e; the id.
pub fn chr_effect(b: &mut Battle, slot: u8, n: u32, kind: u8, thread: u32) -> u32 {
    if slot == 0xff {
        return 0;
    }
    let counter = if kind == 1 { 0xe22 } else { 0xe1e };
    let id = next_id(b, usize::from(slot), counter, kind);
    b.et_calls.push(EtCall::BindEffect { file: EtFile::Body(slot), n, thread, id });
    id
}

/// MsSetHitEffect (79eba0)(slot, n, thread): the body's own hit look (kind 8), counted at +0xe13.
pub fn hit_effect(b: &mut Battle, slot: u8, n: u32, thread: u32) -> bool {
    if chr_effect(b, slot, n, 8, thread) == 0 {
        return false;
    }
    let s = usize::from(slot);
    let c = b.records.get(s).u8_at(0xe13);
    b.records.get_mut(s).set_u8(0xe13, c.wrapping_add(1));
    true
}

/// MsSetRegHitEffect (79ec40)(slot, n, thread): a hit look (kind 8, counter +0xe1e), counted at +0xe13.
pub fn reg_hit(b: &mut Battle, slot: u8, n: u32, thread: u32) -> bool {
    let s = usize::from(slot);
    let id = next_id(b, s, 0xe1e, 8);
    bind(b, n, thread, id);
    let c = b.records.get(s).u8_at(0xe13);
    b.records.get_mut(s).set_u8(0xe13, c.wrapping_add(1));
    true
}

/// MsSetRegNomEffect (79eca0)(slot, n, thread): a normal look (kind 7, counter +0xe1e), counted at +0xe12.
pub fn reg_nom(b: &mut Battle, slot: u8, n: u32, thread: u32) -> bool {
    let s = usize::from(slot);
    let id = next_id(b, s, 0xe1e, 7);
    bind(b, n, thread, id);
    let c = b.records.get(s).u8_at(0xe12);
    b.records.get_mut(s).set_u8(0xe12, c.wrapping_add(1));
    true
}

/// 79ed40(slot): unless +0xdcd, the weapon's looks by +0x5d9's low four bits (threads 0x3c..0x3f, kind 0xd,
/// counter +0xe28) that are not on yet (+0xe90 + 4k), their ids kept; how many came.
pub fn weapon_looks(b: &mut Battle, slot: u8) -> u32 {
    let s = usize::from(slot);
    if b.records.get(s).u8_at(0xdcd) != 0 {
        return 0;
    }
    let bits = b.records.get(s).u8_at(0x5d9);
    let mut n = 0;
    for k in 0..4usize {
        if bits >> k & 1 != 0 && b.records.get(s).u32_at(0xe90 + k * 4) == 0 {
            let id = next_id(b, s, 0xe28, 0xd);
            bind(b, 0, 0x3c + k as u32, id);
            n += 1;
            b.records.get_mut(s).set_u32(0xe90 + k * 4, id);
        }
    }
    n
}

/// 79ebe0(slot, n, thread): a hit's status look (kind 0xe, counter +0xe2a), counted in DAT c8f8.
fn hit_status_look(b: &mut Battle, slot: u8, n: u32, thread: u32) {
    let id = next_id(b, usize::from(slot), 0xe2a, 0xe);
    bind(b, n, thread, id);
    b.globals.hit_looks += 1;
}

/// 79ed00 / 79ed20: the look of an item or gil taken, one of the hits' status looks.
pub fn stolen_look(b: &mut Battle, slot: u8, thread: u32) {
    hit_status_look(b, slot, 0, thread);
}

/// 79ee20(_, slot, bits): a hit's status looks by the bits it gave (0x20 thread 0xd, 0x40 0xe, 8 0x15, 0x10 0x4b,
/// 0x200..0x4000 threads 2..7, 0x8000 0x49); how many.
pub fn hit_status_looks(b: &mut Battle, slot: u8, bits: u32) -> u32 {
    const LOOKS: [(u32, u32); 11] = [
        (0x20, 0xd),
        (0x40, 0xe),
        (8, 0x15),
        (0x10, 0x4b),
        (0x200, 2),
        (0x400, 3),
        (0x800, 4),
        (0x1000, 5),
        (0x2000, 6),
        (0x4000, 7),
        (0x8000, 0x49),
    ];
    let mut n = 0;
    for (bit, thread) in LOOKS {
        if bits & bit != 0 {
            hit_status_look(b, slot, 0, thread);
            n += 1;
        }
    }
    n
}

/// MsStatusEffectReflect (79f160): with no reflection look on (+0xea4), one (thread 0xf, kind 9, counter +0xe26)
/// and its id kept; the id, or 0.
pub fn reflect(b: &mut Battle, slot: u8) -> u32 {
    let s = usize::from(slot);
    if b.records.get(s).u32_at(0xea4) != 0 {
        return 0;
    }
    let id = next_id(b, s, 0xe26, 9);
    bind(b, 0, 0xf, id);
    b.records.get_mut(s).set_u32(0xea4, id);
    id
}
