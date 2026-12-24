//! The statuses between commands: what happens before a record acts (MsCheckStatusBeforeAction: regeneration
//! for everyone, its own countdowns), after every input (MsCheckStatusAfterInput) and after its action
//! (MsCheckStatusAfterAction: the other countdowns), poison when its command ends (MsPoisonProcess), and the
//! record changes a hit's statuses bring (78e230's HP rules, MsLimitStatusProcess, MsRelife).

use super::Battle;
use super::records::{self as r, Fields, clamp};
use crate::field::rng_streams::RngStreams;
use crate::traced_tables::COUNTER_STATUSES;

/// A number as a change shows it: the other number shown with it, which numbers are (bit 0 HP, bit 1 MP) and its
/// mode (see [`super::numbers::register`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownAs {
    pub other: i32,
    pub shown: u32,
    pub mode: u8,
}

/// `amount` off a record's HP (negative heals), within 0 and the maximum, its number shown.
/// Two battles keep a monster standing: 0x159/0 slot 0x15 once slot 0x14 has been hit (slot 0x17 ends that),
/// 0x20/1 slot 0x14; battle 0x209/0 marks its end (DAT 11334c4) when a 24000 / 48000 HP monster falls during
/// the one command counted by DAT ca15. (The debug switches a8f8 / a8f9 that keep either side's HP, and 113338c, are off.)
pub fn change_hp(b: &mut Battle, slot: usize, amount: i32, how: ShownAs) {
    let label = b.label();
    let hp = b.records.get(slot).i32_at(r::HP);
    let mut amount = amount;
    if label == 0x159_0000 {
        match slot {
            0x14 => b.globals.first_monster_hit = true,
            0x15 if b.globals.first_monster_hit && hp <= amount => amount = hp - 1,
            0x17 => b.globals.first_monster_hit = false,
            _ => {}
        }
    } else if label == 0x20_0001 && slot == 0x14 && hp <= amount {
        amount = hp - 1;
    }
    if how.shown & 1 != 0 {
        super::numbers::register(b, slot, super::numbers::Of::Hp, amount, how.other, how.shown, how.mode);
    }
    let rec = b.records.get_mut(slot);
    let max = rec.i32_at(r::MAX_HP);
    rec.set_i32(r::HP, clamp(hp.wrapping_sub(amount), 0, max));
    if label == 0x209_0000
        && (max == 24000 || max == 48000)
        && b.globals.end_rule == 1
        && rec.i32_at(r::HP) < 1
    {
        b.globals.end_struck = true;
    }
}

/// MsSubHP without the number shown: `amount` off a record's MP.
pub fn change_mp(rec: &mut [u8], amount: i32) {
    let max = rec.i32_at(r::MAX_MP);
    rec.set_i32(r::MP, clamp(rec.i32_at(r::MP).wrapping_sub(amount), 0, max));
}

/// MsLimitStatusProcess: new limit flags (+0x640; `None` keeps them): bit 0 doubles the maximum HP (from +0x59c,
/// up to 9999 / 99999 with ability word 2 bit 9), bit 1 the maximum MP (999 / 9999 with bit 10); a bit turned
/// off brings the maximum back; HP / MP stay within.
pub fn limit_flags(rec: &mut [u8], flags: Option<u8>) {
    let before = rec.u8_at(0x640);
    let given = flags.is_some();
    let flags = match flags {
        Some(f) => {
            rec.set_u8(0x640, f);
            f
        }
        None => before,
    };
    let words = rec.u16_at(0x6be);
    for (bit, base, max, cur, cap) in [
        (1u8, r::BASE_MAX_HP, r::MAX_HP, r::HP, if words & 0x200 != 0 { 99999 } else { 9999 }),
        (2, r::BASE_MAX_MP, r::MAX_MP, r::MP, if words & 0x400 != 0 { 9999 } else { 999 }),
    ] {
        let now = flags & bit != 0;
        let was = before & bit != 0;
        let value = if now && !(was && given) {
            clamp(rec.i32_at(base).wrapping_mul(2), 0, cap)
        } else if !(!was && given) && !now {
            rec.i32_at(base)
        } else {
            continue;
        };
        rec.set_i32(max, value);
        let c = clamp(rec.i32_at(cur), 0, value);
        rec.set_i32(cur, c);
    }
}

/// MsResetAutoStatus: the statuses the auto-statuses forced go back to what they were (+0x618, +0x61a.., +0x628).
pub fn reset_auto_status(rec: &mut [u8]) {
    let mut status = rec.u16_at(r::STATUS);
    let forced = rec.u16_at(r::AUTO_STATUSES);
    for bit in 0..12 {
        if forced >> bit & 1 != 0 {
            let b = 1u16 << bit;
            status = !b & status | b & rec.u16_at(0x618);
        }
    }
    rec.set_u16(r::STATUS, status);
    let counters = rec.u16_at(r::AUTO_COUNTERS);
    for i in 0..13 {
        if counters >> i & 1 != 0 {
            let v = rec.u8_at(0x61a + i);
            rec.set_u8(r::STATUS_COUNTERS + i, v);
        }
    }
    let mut second = rec.u16_at(r::STATUS2);
    let forced2 = rec.u16_at(r::AUTO_STATUSES2);
    for bit in 0..16 {
        if forced2 >> bit & 1 != 0 {
            let b = 1u16 << bit;
            second = !b & second | b & rec.u16_at(0x628);
        }
    }
    rec.set_u16(r::STATUS2, second);
}

/// MsCheckAutoStatus: a record with the second auto-statuses (+0x63c) whose weak level changed (+0x63e vs
/// +0x63f) has them put again. Returns whether.
pub fn check_auto_status(rec: &mut [u8]) -> bool {
    if rec.u8_at(r::AUTO_STATUS2_ON) == 0 || rec.u8_at(0x63e) == rec.u8_at(0x63f) {
        return false;
    }
    reset_auto_status(rec);
    super::setup::set_auto_status(rec);
    true
}

/// MsCheckAutoStatus (7af260): [`check_auto_status`], then the record's status display (79eff0) when they were
/// put again.
pub fn check_auto_status_shown(b: &mut Battle, slot: usize) -> bool {
    let again = check_auto_status(b.records.get_mut(slot));
    if again {
        super::display::status_display(b, slot);
    }
    again
}

/// MsRelife: a fallen record stands again (HP at least 1, the knocked-out bit and the death state cleared, a
/// full wait, back on the field); with `states` its weak state and auto-statuses again.
pub fn relife(rec: &mut [u8], states: bool, special: bool) {
    if rec.i32_at(r::HP) < 1 {
        rec.set_i32(r::HP, 1);
    }
    // MsSetEternalRelife.
    if rec.u8_at(0x3b) != 0 {
        let v = rec.u16_at(r::STATUS2) | 0x200;
        rec.set_u16(r::STATUS2, v);
    }
    let v = rec.u16_at(r::STATUS) & !1;
    rec.set_u16(r::STATUS, v);
    let v = rec.u8_at(0x3f6);
    rec.set_u8(0x3f5, v);
    rec.set_u32(r::DEATH_STATE, 0);
    rec.set_u16(0xdd0, 0);
    rec.set_u8(0xe17, 0);
    rec.set_u16(0x700, 0);
    // MsSetEscapeFlag(0).
    rec.set_u8(r::ESCAPED, 0);
    rec.set_u8(r::ACTIVE, 1);
    rec.set_u8(0x449, 0);
    let v = rec.u8_at(r::CTB_TURN);
    rec.set_u8(r::CTB, v);
    rec.set_u8(0x41c, 1);
    rec.set_u8(0x3f4, 0);
    rec.set_u8(0xdec, 0);
    rec.set_u8(0xf5f, 0);
    if states {
        rec.set_u8(0x43e, 1);
        super::setup::weak_state(rec, special);
        reset_auto_status(rec);
        super::setup::set_auto_status(rec);
    }
}

/// MsAliveProcess: the knocked-out bit changed: cleared, the record stands (MsRelife); set, its HP is 0.
/// Whether it stood (then [`alive_body`]: its body steps and its raise motion entry 10).
pub fn alive_change(rec: &mut [u8], special: bool) -> bool {
    if rec.u8_at(r::STATUS) & 1 == 0 {
        relife(rec, true, special);
        true
    } else {
        rec.set_i32(r::HP, 0);
        false
    }
}

/// MsRelife's slot and body steps: no longer broken in the stone queue (DAT c90c), its body's push weight its
/// record's (msSetChrWeight), body hit part 3 on (msSetChrBodyHit).
pub fn relife_body(b: &mut Battle, slot: usize) {
    b.globals.stones_broken &= !(1 << (slot & 0x1f));
    if slot < r::FULL_SLOTS {
        let w = b.records.get(slot).f32_at(r::WEIGHT);
        if let Some(body) = b.bodies.get_mut(slot) {
            body.chr.set_f32(crate::chr::PUSH_WEIGHT, w);
        }
    }
    super::bodies::set_body_hit(b, slot, 3, 1);
}

/// MsAliveProcess's rest once the record stood: [`relife_body`], then its raise motion entry 10 (7a07b0).
pub fn alive_body(b: &mut Battle, slot: usize) {
    relife_body(b, slot);
    b.motion_requests.push(super::moves::Deferred::Entry { slot: slot as u8, entry: 10 });
}

/// Whether a record regenerates now (+0x612 set, on the field, its gain not 0).
fn regenerates(rec: &[u8]) -> bool {
    rec.u8_at(r::ACTIVE) != 0
        && rec.u8_at(r::STATUS_COUNTERS + 0xa) != 0
        && (u32::from(rec.u8_at(r::TICKS)).wrapping_mul(rec.u32_at(r::MAX_HP)) >> 8) != 0xffff_ff9c
}

/// 7af770: before `slot` acts, whether some record regenerates (2 one under status bit 1, which hurts it; 1
/// otherwise; 0 none). 792a90 waits for the command cue (2) or the effects (1) first.
pub fn regen_pending(b: &Battle, slot: usize) -> u8 {
    let rec = b.records.get(slot);
    if rec.u8_at(r::ACTIVE) == 0 || rec.u8_at(0x716) != 0 {
        return 0;
    }
    let (mut healed, mut hurt) = (0, 0);
    for s in 0..r::FULL_SLOTS {
        let o = b.records.get(s);
        if regenerates(o) {
            if o.u8_at(r::STATUS) & 2 == 0 {
                healed += 1;
            } else {
                hurt += 1;
            }
        }
    }
    if hurt != 0 { 2 } else { u8::from(healed != 0) }
}

/// MsCheckStatusBeforeAction: before `slot` acts (on the field, +0x716 clear), every standing record with
/// regeneration (+0x612) gains its ticks' share (+0x6d2 · maximum HP / 256 + 100; under status bit 1 it is
/// hurt instead and may fall), then the slot's countdowns of class bit 0 go down; then the second-word
/// statuses 0x800 / 0x1000 / 0x2000 / 0x40 / 0x80 end unless auto; then 78e410 (bit 11's link ends).
pub fn before_action(b: &mut Battle, slot: usize, random: &mut RngStreams, save: &mut [u8]) {
    let special = b.special();
    let rec = b.records.get(slot);
    if rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(0x716) == 0 {
        for s in 0..r::FULL_SLOTS {
            let o = b.records.get(s);
            if o.u8_at(r::STATUS_COUNTERS + 0xa) == 0
                || o.u8_at(r::ACTIVE) == 0
                || o.i32_at(r::HP) < 1
                || o.u8_at(r::DEATH_STATE) != 0
                || o.u8_at(r::FALLING) != 0
            {
                continue;
            }
            let gain = ((u32::from(o.u8_at(r::TICKS)).wrapping_mul(o.u32_at(r::MAX_HP)) >> 8) as i32)
                .wrapping_add(100);
            if gain != 0 {
                b.records.get_mut(s).set_u8(0xdd0, 0);
                if b.records.get(s).u8_at(r::STATUS) & 2 == 0 {
                    change_hp(b, s, -gain, ShownAs { other: -gain, shown: 1, mode: 3 });
                    let o = b.records.get_mut(s);
                    super::setup::weak_state(o, special);
                    check_auto_status_shown(b, s);
                    if super::moves::check_set_motion(b.records.get(s), 2) {
                        super::moves::queue_damage_motion(b, s, 2, 1);
                    }
                } else {
                    b.records.get_mut(s).set_u8(r::LAST_ATTACKER, s as u8);
                    let mode = if b.records.get(s).u8_at(0xddb) != 0 { 0x81 } else { 3 };
                    change_hp(b, s, gain, ShownAs { other: gain, shown: 1, mode });
                    let o = b.records.get_mut(s);
                    super::setup::weak_state(o, special);
                    check_auto_status_shown(b, s);
                    if !super::hits::falls(b, s, s, random, save, 1) {
                        super::moves::queue_damage_motion(b, s, 8, 1);
                    }
                }
            }
            b.records.get_mut(s).set_u8(r::TICKS, 0);
        }
        for (j, status) in COUNTER_STATUSES.iter().enumerate() {
            let rec = b.records.get_mut(slot);
            let v = rec.u8_at(r::STATUS_COUNTERS + j).wrapping_sub(1);
            if v < 0xfd && status[3] & 1 != 0 {
                rec.set_u8(r::STATUS_COUNTERS + j, v);
                if status[3] & 2 != 0 {
                    super::display::status_effect(b, slot, *status, v != 0);
                }
            }
        }
    }
    let rec = b.records.get_mut(slot);
    for (bit, threat) in [(0x800u16, true), (0x1000, false), (0x2000, true), (0x40, true), (0x80, false)] {
        if rec.u16_at(r::STATUS2) & bit != 0 && rec.u16_at(r::AUTO_STATUSES2) & bit == 0 {
            let v = rec.u16_at(r::STATUS2) & !bit;
            rec.set_u16(r::STATUS2, v);
            // MsThreatOff (7af840): one that may (MsCheckSetMotion 1) holds (+0x433) and plays 0x36.
            if threat && super::moves::check_set_motion(rec, 1) {
                rec.set_u8(0x433, 1);
                let q = super::moves::MotionRequest {
                    slot: slot as u8,
                    motion: 0x36,
                    wait: true,
                    command_wait: 0,
                    mode: 1,
                };
                b.motion_requests.push(super::moves::Deferred::Motion(q));
            }
        }
    }
    link_ends(b, slot);
}

/// 78e410: a record under status bit 11 (linked to +0x5c6) leaves it, and MsDefenseStartProcess unlinks both.
pub(crate) fn link_ends(b: &mut Battle, slot: usize) {
    if b.records.get(slot).u16_at(r::STATUS) & 0x800 == 0 {
        return;
    }
    let other = b.records.get(slot).u8_at(0x5c6);
    let s = if other != 0xff { usize::from(other) } else { slot };
    let rec = b.records.get_mut(s);
    let v = rec.u16_at(r::STATUS) & 0xf7ff;
    rec.set_u16(r::STATUS, v);
    defense_ends(b, s);
}

/// MsDefenseStartProcess (78e460): with status bit 11 the record links to +0x5c5 (that one takes bit 11, +0x5c6
/// the record, its +0x51c the heading toward the record, both facing mode 2); without, the record and the one it
/// was linked to (+0x5c5, else +0x5c6) unlink (+0x5c5 none, the other's bit 11 off), face as their modes say and
/// turn back (MsVectorNormal2).
pub fn defense_ends(b: &mut Battle, slot: usize) {
    let rec = b.records.get(slot);
    if rec.u16_at(r::STATUS) & 0x800 != 0 {
        let other = rec.u8_at(0x5c5);
        // The record's own +0x51c is the heading from its battle place to a vector the original never loads
        // (its stack's leftovers, local_18).
        log::error!(
            "GAP: battle MsDefenseStartProcess: slot {slot:#x}'s linked facing (+0x51c) comes from a vector the \
             original never sets"
        );
        super::places::set_dir_theta_mode(b, slot);
        if other != 0xff {
            let o = usize::from(other);
            let here = super::places::battle_place(b, slot);
            let there = super::places::battle_place(b, o);
            let h = super::places::polar(here, Some(there)).0;
            let rec = b.records.get_mut(o);
            rec.set_f32(0x51c, h);
            let v = rec.u16_at(r::STATUS) | 0x800;
            rec.set_u16(r::STATUS, v);
            rec.set_u8(0x5c6, slot as u8);
            super::places::set_dir_theta_mode(b, o);
        }
        return;
    }
    let mut other = rec.u8_at(0x5c5);
    if other == 0xff {
        other = rec.u8_at(0x5c6);
    }
    b.records.get_mut(slot).set_u16(0x5c5, 0xffff);
    super::places::set_dir_theta_mode(b, slot);
    super::places::vector_normal2(b, slot);
    if other != 0xff {
        let o = usize::from(other);
        let rec = b.records.get_mut(o);
        let v = rec.u16_at(r::STATUS) & 0xf7ff;
        rec.set_u16(r::STATUS, v);
        rec.set_u16(0x5c5, 0xffff);
        super::places::set_dir_theta_mode(b, o);
        super::places::vector_normal2(b, o);
    }
}

/// MsCheckStatusAfterInput: every record's modes counted this turn (+0x6f0), +0x6da, its places (7ac600) and
/// its auto-statuses.
pub fn after_input(b: &mut Battle) {
    for s in 0..r::FULL_SLOTS {
        let rec = b.records.get_mut(s);
        rec.set_u32(r::MODES_COUNTED, 0);
        rec.set_u8(0x6da, 0);
        for k in 0..3 {
            let v = rec.u8_at(0x509 + k);
            rec.set_u8(0x4fc + k, v);
        }
        check_auto_status_shown(b, s);
    }
}

/// 7afb60: a record with +0x714 gains overdrive (+0x728 / +0x729 by whether it acted, +0x715) and +0x6e1 (+0x726 /
/// +0x727, up to 100).
pub fn turn_gains(rec: &mut [u8]) {
    if rec.u8_at(0x714) == 0 {
        return;
    }
    let k = usize::from(rec.u8_at(0x715) & 1);
    let od = clamp(
        i32::from(rec.u8_at(0x728 + k) as i8) + i32::from(rec.u8_at(r::OVERDRIVE)),
        0,
        i32::from(rec.u8_at(r::OVERDRIVE_MAX)),
    );
    rec.set_u8(r::OVERDRIVE, od as u8);
    let v = clamp(i32::from(rec.u8_at(0x726 + k) as i8) + i32::from(rec.u8_at(0x6e1)), 0, 100);
    rec.set_u8(0x6e1, v as u8);
}

/// MsCheckStatusAfterAction: after its action, a record's countdowns of class bit 2 go down; sleep (+0x608)
/// ending wakes it (+0x50e, +0x433), +0x609 / +0x60a ending changes its motion.
pub fn after_action(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    if rec.u8_at(r::ACTIVE) == 0 {
        return;
    }
    let before = [rec.u8_at(0x608), rec.u8_at(0x609), rec.u8_at(0x60a)];
    for (j, status) in COUNTER_STATUSES.iter().enumerate() {
        let rec = b.records.get_mut(slot);
        let v = rec.u8_at(r::STATUS_COUNTERS + j).wrapping_sub(1);
        if v < 0xfd && status[3] & 4 != 0 {
            rec.set_u8(r::STATUS_COUNTERS + j, v);
            if status[3] & 8 != 0 && rec.u8_at(0xdcb) == 0 {
                super::display::status_effect(b, slot, *status, v != 0);
            }
        }
    }
    let rec = b.records.get_mut(slot);
    if before[0] != 0 && rec.u8_at(0x608) == 0 {
        rec.set_u16(0x50e, 1);
        rec.set_u8(0x433, 1);
        // The waking motion (7ab360(slot, 0x1b, wait, 0, 1)).
        let q = super::moves::MotionRequest {
            slot: slot as u8,
            motion: 0x1b,
            wait: true,
            command_wait: 0,
            mode: 1,
        };
        b.motion_requests.push(super::moves::Deferred::Motion(q));
        return;
    }
    if ((before[1] != 0 && rec.u8_at(0x609) == 0) || (before[2] != 0 && rec.u8_at(0x60a) == 0))
        && super::moves::check_set_motion(rec, 0)
    {
        super::moves::queue_damage_motion(b, slot, 2, 1);
    }
}

/// MsPoisonProcess: when `slot`'s command ends and it is the poisoned record (DAT c9e4), it loses +0x5ba% of
/// its maximum HP (its action 8 is asked for) and may fall. The mark is cleared either way.
pub fn poison(b: &mut Battle, slot: usize, random: &mut RngStreams, save: &mut [u8]) -> bool {
    let special = b.special();
    b.records.get_mut(slot).set_u8(0xdf8, 0);
    let bites = usize::from(b.globals.poisoned) == slot;
    if bites {
        let rec = b.records.get_mut(slot);
        rec.set_u8(0xdd0, 0);
        let amount =
            (u32::from(rec.u8_at(r::POISON_PERCENT)).wrapping_mul(rec.u32_at(r::MAX_HP)) / 100) as i32;
        rec.set_u8(0x41c, 1);
        change_hp(b, slot, amount, ShownAs { other: amount, shown: 1, mode: 0x82 });
        b.reactions.push(super::commands::Reaction::Action {
            slot: slot as u8,
            by: slot as u8,
            entry: super::commands::action::POISONED,
            kind: 1,
        });
        let rec = b.records.get_mut(slot);
        super::setup::weak_state(rec, special);
        check_auto_status_shown(b, slot);
        b.records.get_mut(slot).set_u8(r::LAST_ATTACKER, slot as u8);
        if !super::hits::falls(b, slot, slot, random, save, 1) {
            super::moves::queue_damage_motion(b, slot, 8, 1);
        }
    }
    b.globals.poisoned = 0xff;
    bites
}
