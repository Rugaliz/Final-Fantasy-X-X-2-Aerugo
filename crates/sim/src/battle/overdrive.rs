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
/// with status word 2 bit 6, ×2 with its bit 7; ability word 2 bit 3 turns the charge into AP instead.
/// Returns the charge.
pub fn charge(b: &mut Battle, save: &mut [u8], slot: usize, amount: u32) -> u32 {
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
        // The charge as AP instead: the next sphere level's need × the charge / the gauge, × +0x70c (MsApUp into
        // the spoils, no gil factor); +0x70c then × 0.9.
        let max = i32::from(rec.u8_at(r::OVERDRIVE_MAX));
        let next = b.tables.as_deref().map_or(0, |t| super::end::ap_to_next(t, save, slot)) as i32;
        if b.tables.is_none() {
            log::error!("GAP: overdrive charge into AP without the kernel tables (ply_rom)");
        }
        if max == 0 {
            log::error!("battle: overdrive charge into AP with no gauge: the original divides by 0 here");
        } else {
            let share = (next.wrapping_mul(gain as i32) / max) as f32 * rec.f32_at(0x70c);
            let ap = share as i32;
            let rec = b.records.get(slot);
            super::end::ap_up(rec, &mut b.spoils.ap[slot], ap as u32, 0);
        }
        let rec = b.records.get_mut(slot);
        let k = (f64::from(rec.f32_at(0x70c)) * 0.9) as f32;
        rec.set_f32(0x70c, k);
        gain = 0;
    }
    let rec = b.records.get_mut(slot);
    let before = rec.u8_at(r::OVERDRIVE);
    let max = rec.u8_at(r::OVERDRIVE_MAX);
    let after = r::clamp(i32::from(before) + gain as i32, 0, i32::from(max)) as u8;
    rec.set_u8(r::OVERDRIVE, after);
    if before < after && after == max {
        super::hits::save_add_info(b, save, slot, 3);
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
        charge(b, save, slot, amount);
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
        charge(b, save, target, (plain as u32).wrapping_mul(0x12) / t_max + 1);
    }
    if hp < 1 {
        if hp < 0 && !a_monster && !t_monster && attacker != target {
            count_mode(b, save, attacker, 3, false);
            if b.records.get(attacker).u8_at(r::OVERDRIVE_MODE) == 3 {
                let t = b.records.get(target);
                let missing = t.u32_at(r::MAX_HP) as i32 - t.i32_at(r::HP);
                let healed = if -missing != hp && missing <= -hp { missing } else { -hp };
                charge(b, save, attacker, ((healed << 4) as u32) / t_max + 1);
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
                charge(b, save, attacker, ((hp * 10 / image + 1) as u32).min(0x10));
            }
            if mode == 0x13 {
                charge(b, save, attacker, (((hp << 4) / image) / 10 + 1) as u32);
            }
        } else if mode == 0 || mode == 0x13 {
            log::error!(
                "battle: overdrive charge for damage dealt with no damage image (+0x6f4 0): the original divides by 0 here"
            );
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
            charge(b, save, attacker, 0x14);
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

/// 7b13c0: a character's turn (slots 0–6): mode 0xd every turn, 0xf while weak, 0x10 alone, 0xe under a bad
/// status.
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
    // Mode 0xe under a bad status: status bits 1, 3 or 8, the counters +0x608–+0x60a or +0x614, or status word
    // 2 bit 14.
    let rec = b.records.get(slot);
    let status = rec.u16_at(r::STATUS);
    if status & 10 != 0
        || status & 0x100 != 0
        || rec.u8_at(0x608) != 0
        || rec.u8_at(0x609) != 0
        || rec.u8_at(0x60a) != 0
        || rec.u8_at(0x614) != 0
        || rec.u16_at(r::STATUS2) & 0x4000 != 0
    {
        mode_event(b, save, slot, 0xe, false, 0x10);
    }
}

/// TOBtlOpenLuluLimitWindow (from 7afc90 for Tidus's and Lulu's techniques, from the effect programs of
/// Auron's and Blitz Ace): the technique's input window opens (+0xd24 = 1; Tidus's, Auron's or Lulu's window);
/// the command waits for the host's result (the windows themselves, 890f70 / 891b80 / 892320, are the host's).
pub fn open_window(b: &mut Battle, slot: u8, kind: u8) {
    b.records.get_mut(usize::from(slot)).set_u16(0xd24, 1);
    b.commands.overdrive_window = Some((slot, kind));
    super::limit_windows::open(b, slot, kind);
    if b.commands.limit_window.is_none() {
        log::error!(
            "GAP: battle slot {slot:#x} opened an overdrive window none of the three answers (7b0470 never comes)"
        );
    }
    // The window's camera (MsAtelRequestMagicCamera(0, slot, 0, 0x87)).
    b.motion_requests.push(super::moves::Deferred::MagicCamera { slot, entry: 0x87 });
}

/// 7b0470: the window's result (`count`, the timed bonus's gained and base values) for an open window:
/// +0xd2c / +0xd30 / +0xd28 kept, +0xd24 off; MsMenuLimitSet follows in the battle's next frame.
pub fn window_result(b: &mut Battle, count: i32, gained: f32, base: f32) {
    let Some((slot, _)) = b.commands.overdrive_window else { return };
    let rec = b.records.get_mut(usize::from(slot));
    if rec.u8_at(0xd24) == 0 {
        return;
    }
    rec.set_u32(r::TIMED_BONUS_GAINED, gained.to_bits());
    rec.set_u8(0xd24, 0);
    rec.set_u32(r::TIMED_BONUS_BASE, base.to_bits());
    rec.set_i32(0xd28, count);
    b.commands.overdrive_window = None;
    b.commands.limit_window = None;
    b.commands.overdrive_result = Some((count, gained, base));
    log::info!("battle: slot {slot:#x}'s overdrive window gave {count} ({gained:.2} of {base:.2} s left)");
    // The result's camera (MsAtelRequestMagicCamera(0, slot, 0, 0x88)), after MsMenuLimitSet.
    b.motion_requests.push(super::moves::Deferred::MagicCamera { slot, entry: 0x88 });
}

/// MsMenuLimitSet: the technique's hits once its window gave `count`: Fury keeps `count` (at least 1) of its
/// +0x2b hits, Slice & Dice failed (0x30ec) and Tornado failed (0x310d) the failed one's; hits taken off at
/// random (stream 0x10) for a random-target technique, else off each target. Then each target still hit is
/// calculated again with the technique's success or failure command (Tidus 0x3060.. / 0x30eb.., Auron 0x3064..
/// / 0x310e.. / 0x310a.., Blitz Ace 0x3112 or none), with the timed bonus on for Tidus and Auron (+0xd26).
/// Returns how many buffers it found.
pub fn limit_set(
    ctx: &mut super::hits::Context<'_>,
    b: &mut Battle,
    slot: u8,
    result: (i32, f32, f32),
) -> i32 {
    use super::hits::{BUFFER_SIZE, BUFFERS};
    let (count, _, _) = result;
    let attacker = usize::from(slot);
    let Some(head) = b.commands.cue.first().copied() else { return 0 };
    let index = head[2];
    let id = u32::from(b.records.get(attacker).u16_at(r::COMMAND_ID));
    let command = |id: u32| super::hits::command_record(ctx.tables, &[id as u8, (id >> 8) as u8, 0xff, 0]);
    let Some((mut cmd, _)) = command(id) else { return 0 };
    let kind = cmd.u8_at(0x58);
    let mut left = [0i32; r::FULL_SLOTS];
    let mut buffers: [Option<usize>; r::FULL_SLOTS] = [None; r::FULL_SLOTS];
    let mut found = 0;
    let mut drain = None;
    for s in 0..r::FULL_SLOTS {
        for k in 0..2 {
            let at = BUFFERS + k * BUFFER_SIZE;
            let rec = b.records.get_mut(s);
            if usize::from(rec.u8_at(at + 2)) == attacker && rec.u8_at(at + 3) == index {
                found += 1;
                buffers[s] = Some(at);
                if rec.u8_at(at + 4) & 4 == 0 {
                    left[s] = i32::from(rec.u8_at(at + 1) as i8) - i32::from(rec.u8_at(at) as i8);
                } else {
                    drain = Some((s, at));
                    rec.set_u8(at + 1, 0);
                }
                break;
            }
        }
    }
    if attacker == 0 || attacker == 2 {
        b.records.get_mut(attacker).set_u8(r::TIMED_BONUS_ON, 1);
    }
    let cancel = |b: &mut Battle, s: usize, at: usize| {
        let rec = b.records.get_mut(s);
        let v = rec.u8_at(at);
        rec.set_u8(at + 1, v);
    };
    let trim = match kind {
        0x25 => Some(i32::from(cmd.u8_at(0x2b)) - count.max(1)).filter(|&t| t >= 0),
        0x30 | 0x52 if count == 0 => {
            let failed = if kind == 0x30 { 0x30ec } else { 0x310d };
            command(failed).map(|(c, _)| {
                let t = i32::from(cmd.u8_at(0x2b)) - i32::from(c.u8_at(0x2b));
                cmd = c;
                t
            })
        }
        _ => None,
    };
    if let Some(trim) = trim.filter(|&t| t != 0) {
        if cmd.u32_at(super::damage::command::FLAGS) & 0x8000 != 0 {
            for _ in 0..trim.max(0) {
                let most = left.iter().copied().max().unwrap_or(0);
                if most == 0 {
                    continue;
                }
                let n = left.iter().filter(|&&v| v == most).count() as i32;
                let pick = ctx.random.next(0x10) as i32 % n;
                let mut seen = 0;
                for s in 0..r::FULL_SLOTS {
                    if left[s] == most {
                        seen += 1;
                        if pick < seen {
                            left[s] -= 1;
                            if left[s] < 1 {
                                left[s] = 0;
                                if let Some(at) = buffers[s] {
                                    cancel(b, s, at);
                                }
                            }
                            break;
                        }
                    }
                }
            }
        } else {
            for s in 0..r::FULL_SLOTS {
                if left[s] > 0 {
                    left[s] -= trim;
                    if left[s] < 1 {
                        left[s] = 0;
                        if let Some(at) = buffers[s] {
                            cancel(b, s, at);
                        }
                    }
                }
            }
        }
    }
    let mut mask = 0u32;
    let mut last = None;
    let kept = ctx.drained;
    for s in 0..r::FULL_SLOTS {
        let Some(at) = buffers[s] else { continue };
        if left[s] < 1 {
            continue;
        }
        mask |= 1 << s;
        let changed = b.records.get(s).u8_at(at + 0x16) != 0;
        let (alt, mark): (u32, u8) = match kind {
            0x20 => {
                if count == 0 {
                    (0x30eb, 0)
                } else {
                    (0x3060, 1)
                }
            }
            0x30 => {
                if count == 0 {
                    (0x30ec, 0)
                } else {
                    (0x3061, 1)
                }
            }
            0x40 => {
                if count == 0 {
                    (0x30ed, 0)
                } else {
                    (0x3062, 1)
                }
            }
            0x22 => auron(count, changed, 0x310a, 0x310e, 0x3064),
            0x32 => auron(count, changed, 0x310b, 0x310f, 0x3065),
            0x42 => auron(count, changed, 0x310c, 0x3110, 0x3066),
            0x52 => auron(count, changed, 0x310d, 0x3111, 0x3067),
            0x25 => (id, 0),
            0x50 => {
                if count == 0 {
                    left[s] = 0;
                    cancel(b, s, at);
                    (0, 0)
                } else {
                    (0x3112, 1)
                }
            }
            _ => (0, 0),
        };
        b.records.get_mut(s).set_u8(at + 0x15, mark);
        if alt == 0 {
            continue;
        }
        b.records.get_mut(s).set_u8(at, 0);
        if let Some((c, cid)) = command(alt) {
            // 789740 without the drain's sum.
            super::hits::calculate_target(ctx, b, attacker, s, &c, cid, at, left[s] as u8);
            last = Some(c);
        }
    }
    ctx.drained = kept;
    b.records.get_mut(attacker).set_u32(r::TARGETS, mask);
    if usize::from(index) < usize::from(head[3])
        && let Some(c) = b.commands.cue.first_mut()
    {
        c.set_u32(0x10 + usize::from(index) * 0x10, mask);
    }
    b.records.get_mut(attacker).set_u8(r::TIMED_BONUS_ON, 0);
    // A draining technique's return: over the hits in a shuffled list (MsGetTargetRandomList; its count DAT
    // ca0e), each target's next hit's results (+0x38.. of its buffer, negated) come back to the attacker
    // (MsCalcDrainResult with the last command calculated).
    if let (Some((holder, d)), Some(last)) = (drain, last) {
        let list = super::effects::target_random_list(b, slot, Some(&mut *ctx.random));
        b.globals.drain_returns = list.len() as u8;
        if holder != attacker {
            log::error!(
                "battle: a drain buffer in slot {holder:#x}'s record, not the attacker's {attacker:#x}"
            );
        }
        let mut next = [0usize; r::FULL_SLOTS];
        for &t in &list {
            let t = usize::from(t);
            let Some(at) = buffers[t] else {
                log::error!(
                    "battle: drain return from slot {t:#x} with no buffer: the original reads address 0 here"
                );
                continue;
            };
            let hit = at + 0x38 + next[t] * super::hits::HIT_SIZE;
            let rec = b.records.get(t);
            let values = [-rec.i32_at(hit), -rec.i32_at(hit + 4), -rec.i32_at(hit + 8)];
            super::hits::drain_result(b, attacker, &last, d, values, false);
            next[t] += 1;
        }
    }
    found
}

/// Auron's technique by the window's count and whether its hit changed statuses (+0x16): failed, half, full.
fn auron(count: i32, changed: bool, failed: u32, half: u32, full: u32) -> (u32, u8) {
    if count == 0 {
        (failed, 0)
    } else if !changed {
        (half, 2)
    } else {
        (full, 1)
    }
}

/// Save offsets for Tidus's technique uses (+0x3dac) and the battle's announcement of a learned one.
const TIDUS_USES: usize = 0x3dac;

/// MsLimitTidusLearn: Tidus (slot 0) used an overdrive (not in a battle of kind 2): the save counts it, and a
/// technique he lacks whose uses are reached is the one to learn (DAT c94a, the announcement flag c02b).
pub fn tidus_learn(b: &mut Battle, save: &mut [u8], slot: u8) {
    if slot != 0 || b.globals.battle_kind == 2 {
        return;
    }
    let uses = save.u32_at(TIDUS_USES).wrapping_add(1);
    save.set_u32(TIDUS_USES, uses);
    for (&id, &need) in
        crate::traced_tables::TIDUS_TECHNIQUES.iter().zip(&crate::traced_tables::TIDUS_TECHNIQUE_USES)
    {
        if !crate::stats::has_command(save, 0, u32::from(id)) && need <= uses {
            b.globals.mode_learned = true;
            b.globals.learned_command = id;
        }
    }
}

/// MsLimitTypeProcess (each battle frame, no event running, the battle running (c022), the announcement flag set, no effect running
/// (+0xdf0)): each front-line character learns the overdrive modes whose counts reached 0 (save record +0x88;
/// their message 7 cued); then Tidus's technique (message 6) is learned (MsSetSaveCommand: the save's bit,
/// his command lists again), each once its message has room in the cue.
pub fn learning(b: &mut Battle, save: &mut [u8]) {
    if b.globals.event_running != 0 || b.globals.running_started != 1 || !b.globals.mode_learned {
        return;
    }
    if (0..r::FULL_SLOTS).any(|s| b.records.get(s).u8_at(0xdf0) != 0) {
        return;
    }
    let mut any = false;
    for i in 0..7 {
        let who = b.front_line[i];
        if who == 0xff {
            continue;
        }
        let base = save_record::RECORDS + usize::from(who) * save_record::SIZE;
        let mut learned = save.u32_at(base + save_record::LEARNED_MODES);
        for mode in 0..0x14 {
            if learned >> mode & 1 == 0 && save.u16_at(base + save_record::MODE_COUNTS + 2 * mode) == 0 {
                any = true;
                let notice = super::notices::Notice::Mode { slot: who, mode: mode as u32 };
                if super::notices::cue(b, notice, 0x1e, 0x32) {
                    learned |= 1 << mode;
                }
            }
        }
        save.set_u32(base + save_record::LEARNED_MODES, learned);
    }
    let id = b.globals.learned_command;
    if id == 0 {
        if !any {
            b.globals.mode_learned = false;
        }
        return;
    }
    if !super::notices::cue(b, super::notices::Notice::Learned { slot: 0, command: id }, 0x1e, 0x32) {
        return;
    }
    log::info!("battle: Tidus learned technique {id:#06x}");
    crate::stats::set_command(save, 0, u32::from(id), true);
    if let Some(tables) = b.tables.clone() {
        super::command_lists::set_up(b, &tables, save, 0);
    }
    b.globals.learned_command = 0;
}
