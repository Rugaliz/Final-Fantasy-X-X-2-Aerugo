//! A command's hits: MsGetCommand (the kernel record of a command id), MsCalcCommand (the hit list and a
//! damage buffer per target), 789740 / 78e630 (each hit's results) and MsSetDamage (a hit applied).
//!
//! A target record keeps two damage buffers of 0x2d8 bytes at +0x774 (free while +2 is 0xff): +0 the hits
//! applied, +1 the hits, +2 the attacker, +3 the command's index, +4 flags, +6, +7; the hits from +0x18, 0x2c
//! each: +0 the result code, +1, +3 the hit kind (0 hit, 1 missed, 2 halved), +4, +6 limit flags, +7..+0x13
//! the status counters after it, +0x14 / +0x16 the status words after it, +0x18 the kinds it does (1 HP, 2
//! MP, 4 CTB), +0x1a status flags, +0x1c the formula's plain value, +0x20 / +0x24 / +0x28 the HP / MP / CTB
//! results.

use super::damage::{self, Against, DebugSwitches};
use super::records::{self as r, Fields};
use super::{Battle, BattleTables};
use crate::field::rng_streams::RngStreams;

pub const BUFFERS: usize = 0x774;
pub const BUFFER_SIZE: usize = 0x2d8;
pub const HIT_SIZE: usize = 0x2c;
const FIRST_HIT: usize = 0x18;

/// MsGetCommand: the kernel record (and id) of a command record's ids (+0 and +2, the second taking over
/// unless it is a submenu entry, +0x16 & 0xf8 = 8 or 0x10); 0x311e, 0x3024 and 0x302a stop the search.
pub fn command_record(tables: &BattleTables, ids: &[u8]) -> Option<(Vec<u8>, u32)> {
    let mut found: Option<(Vec<u8>, u32)> = None;
    for k in 0..2 {
        let id = u32::from(ids.u16_at(2 * k));
        let table = match id >> 12 {
            2 => Some(&tables.items),
            3 => Some(&tables.command),
            4 => Some(&tables.monster_magic1),
            6 => Some(&tables.monster_magic2),
            _ => None,
        };
        // kernel_rec: an id no segment holds reads the table's first record.
        if let Some(rec) = table.and_then(|t| super::kernel_record(t, id & 0xfff)) {
            let kind = rec.bytes.u8_at(0x16) & 0xf8;
            if !(found.is_some() && (kind == 8 || kind == 0x10)) {
                found = Some((rec.bytes.to_vec(), id));
            }
        }
        if matches!(id, 0x311e | 0x3024 | 0x302a) {
            break;
        }
    }
    found
}

/// MsCalcCostCTB: the command's rank (+0x24), 3 when it has none.
pub fn command_rank(tables: &BattleTables, b: &Battle, record: &[u8]) -> u8 {
    let slot = usize::from(record.u8_at(0));
    let mut kept = None;
    for k in 0..2 {
        let mut id = record.u16_at(8 + 2 * k);
        if id == 0xff {
            continue;
        }
        if b.records.get(slot).u8_at(0x6de) != 0 {
            id = 0x3028;
        }
        let ids = [id as u8, (id >> 8) as u8, 0xff, 0];
        if let Some(c) = command_record(tables, &ids) {
            kept = Some(c.0);
        }
        if matches!(id, 0x3029 | 0x305f | 0x311e) {
            break;
        }
    }
    kept.map(|c| c.u8_at(0x24)).filter(|&v| v != 0).unwrap_or(3)
}

/// 78d040: a free damage buffer of the record (cleared), by its offset.
fn free_buffer(rec: &mut [u8]) -> Option<usize> {
    for k in 0..2 {
        let at = BUFFERS + k * BUFFER_SIZE;
        if rec.u8_at(at + 2) == 0xff {
            rec[at..at + BUFFER_SIZE].fill(0);
            return Some(at);
        }
    }
    None
}

/// What a command's calculation needs besides the battle.
#[allow(missing_debug_implementations)]
pub struct Context<'a> {
    pub tables: &'a BattleTables,
    pub random: &'a mut RngStreams,
    pub debug: DebugSwitches,
    /// The scripts' guard switch (DAT ca12, 1 at the start; 7119).
    pub guards_on: bool,
    /// The gil the command paid (DAT be90).
    pub paid_gil: i32,
    /// The auto-ability percents by slot (stats' table for the characters).
    pub percents: &'a [[u8; 4]],
    /// The formation's special flag (DAT c9ce).
    pub special: bool,
    /// The game's language type (Bribe's one exception reads it).
    pub language_type: Option<u32>,
    /// The save image (the affection 7845e0 keeps, what Steal takes).
    pub save: &'a mut [u8],
    /// The command's results so far, negated (what a drain gives back; MsCalcCommand's local_54).
    pub drained: [i32; 3],
    /// Hits that got past the roll (local_7c), and the current target's misses (local_68).
    pub landed: i32,
    pub target_misses: i32,
}

fn percents_of(ctx: &Context<'_>, slot: usize) -> [u8; 4] {
    ctx.percents.get(slot).copied().unwrap_or([0; 4])
}

/// MsCalcCommand for the record's command `index`: its rank, a drain buffer on the attacker (flag +0x1c bit 8),
/// the hit list (78ba70), then a damage buffer on every target reached, filled hit by hit, with what Steal
/// (78b760) and the gil theft (78b920) take; the drain's own hit last (MsCalcDrainResult). The record's +0x14
/// gets the targets that reflected, the attacker's +0x6db the hits. Returns whether it ran.
pub fn calculate(ctx: &mut Context<'_>, b: &mut Battle, record: &mut [u8], index: usize) -> bool {
    let attacker = usize::from(record.u8_at(0));
    let at = index * 0x10;
    let ids: Vec<u8> = record[8 + at..12 + at].to_vec();
    let found = command_record(ctx.tables, &ids);
    if let Some((_, id)) = &found {
        b.records.get_mut(attacker).set_u16(r::COMMAND_ID, *id as u16);
    }
    let rank = command_rank(ctx.tables, b, record);
    b.records.get_mut(attacker).set_u8(r::TURN_MARK, rank);
    let mut total = 0i32;
    let ran = match found {
        Some((cmd, id)) if index < usize::from(record.u8_at(3)) => {
            calculate_command(ctx, b, record, index, attacker, &cmd, id, &mut total);
            true
        }
        _ => false,
    };
    b.records.get_mut(attacker).set_u8(0x6db, total as u8);
    ran
}

#[allow(clippy::too_many_arguments)]
fn calculate_command(
    ctx: &mut Context<'_>,
    b: &mut Battle,
    record: &mut [u8],
    index: usize,
    attacker: usize,
    cmd: &[u8],
    id: u32,
    total: &mut i32,
) {
    let at = index * 0x10;
    let flags = cmd.u32_at(damage::command::FLAGS);
    ctx.drained = [0; 3];
    ctx.landed = 0;
    let drain = if flags & 0x100 != 0 {
        let rec = b.records.get_mut(attacker);
        free_buffer(rec).inspect(|&d| {
            rec.set_u8(d + 2, attacker as u8);
            rec.set_u8(d + 3, index as u8);
        })
    } else {
        None
    };
    let mut targets = record.u32_at(0x10 + at);
    let (reached, hits, reflected) = hit_list(ctx, b, attacker, cmd, id, &mut targets, total);
    record.set_u32(0x10 + at, targets);
    record.set_u32(0x14 + at, reflected);
    let mut last_target = None;
    let mut self_hits = 0;
    for target in 0..r::FULL_SLOTS {
        if reached[target] == 0 {
            continue;
        }
        if drain.is_some() && target == attacker {
            self_hits += 1;
            continue;
        }
        last_target = Some(target);
        let Some(buffer) = free_buffer(b.records.get_mut(target)) else { continue };
        let keep = b.records.get(target).u32_at(r::OVERKILL_OR_BASE);
        b.records.get_mut(target).set_u32(0xf60, keep);
        ctx.target_misses = 0;
        calculate_target(ctx, b, attacker, target, cmd, id, buffer, hits[target]);
        let misses = ctx.target_misses;
        let rec = b.records.get_mut(target);
        rec.set_u8(buffer + 0x14, cmd.u8_at(0x58));
        rec.set_u8(buffer + 2, attacker as u8);
        rec.set_u8(buffer + 3, index as u8);
        if flags & 0x200_0000 != 0 && rec.u8_at(r::FALLING) == 0 {
            let v = rec.u8_at(buffer + 4) | 1;
            rec.set_u8(buffer + 4, v);
        }
        if cmd.u8_at(0x1f) & 1 != 0 {
            rec.set_u8(buffer + 6, 1);
        }
        if flags & 0x200 == 0 {
            rec[buffer + 7..buffer + 0xc].fill(0);
        } else {
            steal(ctx, b, attacker, target, buffer, misses);
        }
        let rec = b.records.get_mut(target);
        if cmd.u8_at(0x21) & 1 == 0 {
            rec.set_u8(buffer + 0xc, 0);
            rec.set_u32(buffer + 0x10, 0);
        } else {
            take_gil(ctx, b, target, buffer, misses);
        }
        // A weapon command of an attacker with ability word 3 bit 2 marks the target for a capture.
        let capture = flags & 0x4_0000 != 0
            && b.records.get(attacker).u8_at(0x6c0) & 4 != 0
            && b.globals.battle_kind == 0;
        b.records.get_mut(target).set_u8(0xdd0, u8::from(capture));
    }
    let Some(d) = drain else { return };
    if ctx.landed == 0 {
        if self_hits != 0 {
            drain_result(b, attacker, cmd, d, ctx.drained, true);
        } else {
            b.records.get_mut(attacker).set_u8(d + 2, 0xff);
            b.records.get_mut(attacker).set_u8(d + 3, 0);
        }
    } else {
        drain_result(b, attacker, cmd, d, ctx.drained, false);
    }
    if id == 0x3020
        && let Some(t) = last_target
    {
        let rec = b.records.get_mut(attacker);
        let v = rec.u8_at(d + 4) | 2;
        rec.set_u8(d + 4, v);
        rec.set_u8(d + 0x17, t as u8);
    }
}

/// 78ba70: who the command reaches and with how many hits: +0x2b hits on each target (with flag +0x1c bit 15
/// that many drawn among them, stream 5); a physical hit an ally covers (MsGetChrStatInfo) goes to the cover;
/// with flag bit 7 a target under Reflect (+0x60d, or auto +0x62c bit 5) sends its hits on: to one of the
/// attacker's own side's opponents drawn (stream 6) when on the attacker's side, else back to the attacker.
/// Returns the times each slot is reached, its hits, and the targets that reflected; `targets` becomes the
/// slots reached and `total` gains the hits.
fn hit_list(
    ctx: &mut Context<'_>,
    b: &mut Battle,
    attacker: usize,
    cmd: &[u8],
    id: u32,
    targets: &mut u32,
    total: &mut i32,
) -> ([u8; r::FULL_SLOTS], [u8; r::FULL_SLOTS], u32) {
    let flags = cmd.u32_at(damage::command::FLAGS);
    let mut reached = [0u8; r::FULL_SLOTS];
    let mut hits = [0u8; r::FULL_SLOTS];
    let each = cmd.u8_at(0x2b);
    let mut mask = *targets;
    if flags & 0x8000 == 0 {
        for (s, h) in hits.iter_mut().enumerate() {
            if mask >> s & 1 != 0 {
                *h = each;
                *total += i32::from(each);
            }
        }
    } else {
        for _ in 0..each {
            let (_, pick) = super::natives::filter_by_stat(
                b,
                attacker as u8,
                mask as i32,
                0x5c,
                5,
                0,
                true,
                true,
                Some(&mut *ctx.random),
                None,
            );
            if pick != 0xff {
                hits[usize::from(pick)] += 1;
            }
        }
        *total += i32::from(each);
    }
    if cmd.u8_at(damage::command::CLASS) & 3 == 1 && cmd.u8_at(0x1a) & 0xc == 0 {
        let mut covered = 0u32;
        for s in 0..r::FULL_SLOTS {
            if mask >> s & 1 == 0 {
                continue;
            }
            let to = if s == attacker { s } else { cover(b, ctx.save, attacker, s) };
            covered |= 1 << to;
            if to != s {
                b.globals.threat = 1;
                let rec = b.records.get_mut(to);
                rec.set_u8(0x6d3, attacker as u8);
                rec.set_u8(0x6d4, s as u8);
                hits[to] = hits[to].wrapping_add(hits[s]);
                hits[s] = 0;
                b.records.get_mut(s).set_u8(0x6dd, 0);
                if to == 0 && s < 8 && r::is_monster_slot(attacker) {
                    affection(ctx.save, s, 1);
                }
            }
        }
        mask = covered;
    }
    let a_monster = r::is_monster_slot(attacker);
    let (mut reflected, mut final_targets) = (0u32, 0u32);
    for s in 0..r::FULL_SLOTS {
        if mask >> s & 1 == 0 {
            continue;
        }
        let mut to = s as u8;
        let rec = b.records.get(s);
        if flags >> 7 & 1 != 0 && (rec.u8_at(0x60d) != 0 || rec.u8_at(r::AUTO_COUNTERS) & 0x20 != 0) {
            reflected |= 1 << s;
            b.globals.reflected = true;
            let t_monster = r::is_monster_slot(s);
            if a_monster == t_monster {
                let side = if t_monster { -0xe } else { -0xf };
                let others = reachable(b, attacker, side, cmd, id);
                let (_, pick) = super::natives::filter_by_stat(
                    b,
                    attacker as u8,
                    others as i32,
                    0x5c,
                    6,
                    0,
                    true,
                    true,
                    Some(&mut *ctx.random),
                    None,
                );
                to = pick;
                if pick != 0xff {
                    hits[usize::from(pick)] = hits[usize::from(pick)].wrapping_add(hits[s]);
                }
            } else {
                to = attacker as u8;
                hits[attacker] = hits[attacker].wrapping_add(hits[s]);
            }
            hits[s] = 0;
        }
        if to != 0xff {
            let to = usize::from(to);
            reached[to] += 1;
            final_targets |= 1 << to;
            b.records.get_mut(to).set_u8(r::LAST_ATTACKER, attacker as u8);
        }
    }
    b.globals.command_targets = final_targets;
    *targets = final_targets;
    (reached, hits, reflected)
}

/// MsGetCommandTarget2: of `target` (an expression), those the command can reach: targetable (+0xdd9), in the
/// air or on the ground as the command allows (+0x1a bits 10 / 11; one held by another command, +0xdde, not),
/// within its reach (+0x4ff), and standing unless the command takes the fallen (+0x1a bit 6).
pub(crate) fn reachable(b: &Battle, attacker: usize, target: i32, cmd: &[u8], id: u32) -> u32 {
    let mut mask = super::natives::select(b, attacker as u8, target, false, true);
    let reach = {
        let f = cmd.u16_at(0x1a);
        if f & 0x200 != 0 && matches!(attacker, 4 | 8 | 0xd) { 3 } else { f >> 7 & 3 }
    };
    for s in 0..r::FULL_SLOTS {
        if mask >> s & 1 == 0 {
            continue;
        }
        let rec = b.records.get(s);
        let targetable = rec.u8_at(r::TARGETABLE) as i8 != 0;
        let air = {
            let kind = rec.u8_at(0xddd) as i8;
            if kind != 0 && rec.u16_at(0xdde) != 0xff && u32::from(rec.u16_at(0xdde)) != id {
                2
            } else {
                kind
            }
        };
        let mut excluded = match air {
            0 => cmd.u16_at(0x1a) & 0x400 == 0,
            1 => cmd.u16_at(0x1a) & 0x800 == 0,
            k => k == 2,
        } || !targetable;
        if i32::from(reach) < i32::from(rec.u8_at(0x4ff) as i8) && attacker != s {
            excluded = true;
        }
        if (rec.u8_at(r::DEATH_STATE) != 0 && cmd.u8_at(0x1a) & 0x40 == 0) || excluded {
            mask &= !(1 << s);
        }
    }
    mask
}

/// 7845e0: a character's affection (save +0x2c, a u32 each; characters 1–7) changes by `delta` while it stays
/// below 0xfffffff; returns it.
fn affection(save: &mut [u8], who: usize, delta: i32) -> u32 {
    if (who as u32).wrapping_sub(1) >= 7 {
        return 0;
    }
    let at = AFFECTION + 4 * who;
    let v = save.u32_at(at).wrapping_add(delta as u32);
    if v < 0xfff_ffff {
        save.set_u32(at, v);
        return v;
    }
    v
}

/// 78b760: Steal: the target's rewards record (a monster's) gives its item (+0x24, rare +0x26) with the chance
/// +0xa of 255 (stream 10; none when +0x28 is 0 or in a battle of kind 2), the chance then halved; the rare one
/// with 32 (ability word 2 bit 7: 128, bit 8: 256) of 256 (stream 11). The buffer keeps +7 = 1, +8 the amount
/// (0xffff for nothing left), +0xa the item; the item goes into the inventory. Not after a miss.
fn steal(ctx: &mut Context<'_>, b: &mut Battle, attacker: usize, target: usize, buffer: usize, misses: i32) {
    if !r::is_monster_slot(target) {
        return;
    }
    let rw = target * r::REWARD_SIZE;
    let chance = u32::from(b.records.rewards[rw + 10]);
    let has = chance != 0
        && b.records.rewards[rw + 0x28] != 0
        && b.records.rewards.u16_at(rw + 0x24) & 0xf000 == 0x2000;
    let (chance, none) = if has && b.globals.battle_kind != 2 { (chance, 0xffffu16) } else { (0, 0) };
    {
        let rec = b.records.get_mut(target);
        rec.set_u16(buffer + 8, none);
        rec.set_u8(buffer + 7, 1);
        rec.set_u16(buffer + 10, 0);
    }
    let roll = ctx.random.next(10) as i32;
    let words = b.records.get(attacker).u16_at(0x6be);
    let rare_chance = if words & 0x100 != 0 {
        0x100
    } else if words as u8 & 0x80 != 0 {
        0x80
    } else {
        0x20
    };
    if (roll % 0xff < chance as i32 || ctx.debug.never_miss) && misses == 0 {
        let v = ((u32::from(b.records.rewards[rw + 10]) * 0x32) / 100) as u8;
        b.records.rewards[rw + 10] = v.max(1);
        let pick = ctx.random.next(11);
        let rare = usize::from(
            (pick & 0xff) < rare_chance
                && b.records.rewards[rw + 0x29] != 0
                && b.records.rewards.u16_at(rw + 0x26) & 0xf000 == 0x2000,
        );
        let mut amount = u16::from(b.records.rewards[rw + 0x28 + rare]);
        let mut item = b.records.rewards.u16_at(rw + 0x24 + rare * 2);
        if ctx.language_type.unwrap_or(0) == 0xb && item == 0x2065 {
            b.records.rewards.set_u16(rw + 0x24 + rare * 2, 0x206d);
            b.records.rewards[rw + 0x28 + rare] = 2;
            item = 0x206d;
            amount = 2;
        }
        let rec = b.records.get_mut(target);
        rec.set_u16(buffer + 8, amount);
        rec.set_u16(buffer + 10, item);
        if rec.u8_at(0xdeb) != 0xff {
            let v = rec.u8_at(0xdeb) + 1;
            rec.set_u8(0xdeb, v);
        }
        if rec.u8_at(r::LAST_ATTACKER) == 6 {
            log::trace!("battle: Rikku's steal count for the achievement (DAT 1130840) is not kept");
        }
        crate::items::add_item(ctx.save, item, i32::from(amount as i16));
        log::trace!("battle: the Item and Use lists after a steal (7906a0) are rebuilt at the next change");
    }
}

/// 78b920: the gil theft: the target's rewards (+0x113, of 255 at most +0x712 of 255, stream 10) give
/// (rng % 101 + 100) · +0x113 · 100 / 200 · +0x712 / 255 gil, the chance then halved; none in a battle of kind 2
/// (+0x10 = −1). Not after a miss.
fn take_gil(ctx: &mut Context<'_>, b: &mut Battle, target: usize, buffer: usize, misses: i32) {
    if !r::is_monster_slot(target) {
        return;
    }
    let rw = target * r::REWARD_SIZE;
    let base = u32::from(b.records.rewards[rw + 0x113]);
    b.records.get_mut(target).set_u8(buffer + 0xc, 1);
    if base == 0 || b.globals.battle_kind == 2 {
        b.records.get_mut(target).set_i32(buffer + 0x10, -1);
        return;
    }
    b.records.get_mut(target).set_i32(buffer + 0x10, 0);
    let chance = b.records.get(target).u16_at(0x712) as i16;
    let roll = ctx.random.next(10) as i32;
    if (roll % 0xff < i32::from(chance) || ctx.debug.never_miss) && misses == 0 {
        let r2 = ctx.random.next(10) as i32;
        let gil = ((((r2 % 0x65 + 100) as u32).wrapping_mul(base).wrapping_mul(100) as i32 / 200)
            * i32::from(chance))
            / 0xff;
        let rec = b.records.get_mut(target);
        rec.set_i32(buffer + 0x10, gil);
        let next = (i32::from(chance) * 0x32 / 100).max(1);
        rec.set_u16(0x712, next as u16);
    }
}

/// MsCalcDrainResult: the drain buffer's hit (fewer than 16): what the targets lost comes back to the attacker
/// (the summed results, negative), with the command's kinds (none when only the attacker was reached).
pub(super) fn drain_result(
    b: &mut Battle,
    attacker: usize,
    cmd: &[u8],
    d: usize,
    drained: [i32; 3],
    only_self: bool,
) {
    let rec = b.records.get(attacker);
    let n = rec.u8_at(d + 1);
    if n >= 0x10 {
        return;
    }
    let kinds = if only_self { 0 } else { u32::from(cmd.u8_at(0x23)) };
    let mut hit_counts = [0i32; 2];
    let counts = super::status::Counts::default();
    let code = super::status::result_code(
        attacker,
        attacker,
        rec,
        0,
        false,
        0,
        0,
        &drained,
        &counts,
        0,
        rec.u8_at(r::STATUS_COUNTERS),
        kinds,
        &mut hit_counts,
    );
    let rec = b.records.get_mut(attacker);
    let v = rec.u8_at(d + 4) | 4;
    rec.set_u8(d + 4, v);
    let hit = d + FIRST_HIT + usize::from(n) * HIT_SIZE;
    rec.set_u8(d + 1, n + 1);
    rec.set_u8(hit, code);
    rec.set_u16(hit + 0x18, kinds as u16);
    rec.set_u8(hit + 2, kinds as u8);
    let outcome =
        if hit_counts[1] == 0 && hit_counts[0] != 0 { 2 } else { u8::from(kinds == 0 && hit_counts[1] != 0) };
    rec.set_u8(hit + 1, outcome);
    for (k, v) in drained.iter().enumerate() {
        rec.set_i32(hit + 0x20 + 4 * k, *v);
    }
    // 78dae0 with no hit before: the statuses from the record.
    let status = rec.u16_at(r::STATUS);
    rec.set_u16(hit + 0x14, status);
    for i in 0..0xd {
        let v = rec.u8_at(r::STATUS_COUNTERS + i);
        rec.set_u8(hit + 7 + i, v);
    }
    let v = rec.u16_at(r::STATUS2);
    rec.set_u16(hit + 0x16, v);
    let v = rec.u8_at(0x640);
    rec.set_u8(hit + 6, v);
}

/// MsGetChrStatInfo: an ally covering the target (status word 2 bits 0x3000, able to act: MsAutoCommandStatusCheck):
/// the highest HP (doubled with 0x2000; with Tidus on either end, half the affection added).
fn cover(b: &Battle, save: &mut [u8], attacker: usize, target: usize) -> usize {
    let (first, end) =
        if r::is_monster_slot(target) { (r::FIRST_MONSTER, 0x1c) } else { (0, r::PARTY_SLOTS) };
    let mut best: Option<(i32, usize)> = None;
    for s in first..end {
        let rec = b.records.get(s);
        if s == attacker || s == target || rec.u8_at(r::ACTIVE) == 0 {
            continue;
        }
        if rec.u16_at(r::STATUS2) & 0x3000 == 0
            || rec.u8_at(r::DEATH_STATE) != 0
            || !can_act(rec, true, true, true)
        {
            continue;
        }
        let mut hp = rec.i32_at(r::HP);
        if rec.u16_at(r::STATUS2) & 0x2000 != 0 {
            hp *= 2;
        }
        if target == 0 {
            hp += affection(save, s, 0) as i32 / 2;
        }
        if s == 0 {
            hp += affection(save, target, 0) as i32 / 2;
        }
        if best.is_none_or(|(h, _)| hp > h) {
            best = Some((hp, s));
        }
    }
    best.map_or(target, |(_, s)| s)
}

/// MsAutoCommandStatusCheck: a record that can act on its own: not falling, none of status bits 8–9, not
/// asleep (+0x608), not +0x617 bit 0; with `on_field` on the field, `free` not bit 10, `steady` not bit 11.
pub fn can_act(rec: &[u8], on_field: bool, free: bool, steady: bool) -> bool {
    let status = rec.u16_at(r::STATUS);
    rec.u8_at(r::FALLING) == 0
        && status & 0x300 == 0
        && rec.u8_at(r::STATUS_COUNTERS) == 0
        && rec.u8_at(0x617) & 1 == 0
        && (!on_field || rec.u8_at(r::ACTIVE) != 0)
        && (!free || status & 0x400 == 0)
        && (!steady || status & 0x800 == 0)
}

/// 789740: the target's HP / MP / CTB at the calculation, then `hits` hits after the buffer's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn calculate_target(
    ctx: &mut Context<'_>,
    b: &mut Battle,
    attacker: usize,
    target: usize,
    cmd: &[u8],
    id: u32,
    buffer: usize,
    hits: u8,
) {
    {
        let rec = b.records.get_mut(target);
        let (hp, mp, wait) = (rec.u32_at(r::HP), rec.u32_at(r::MP), u32::from(rec.u8_at(r::CTB)));
        rec.set_u32(r::START_HP, hp);
        rec.set_u32(r::START_MP, mp);
        rec.set_u32(r::START_WAIT, wait);
        rec[0xd34..0xd40].fill(0);
    }
    let first = usize::from(b.records.get(target).u8_at(buffer));
    let mut sum = 0i32;
    let mut status_changes = 0;
    for k in first..first + usize::from(hits) {
        let hit = buffer + FIRST_HIT + k * HIT_SIZE;
        // 78dae0: the hit starts from the statuses the last one left (or the target's).
        let rec = b.records.get_mut(target);
        if k == first {
            let status = rec.u16_at(r::STATUS);
            rec.set_u16(hit + 0x14, status);
            for i in 0..0xd {
                let v = rec.u8_at(r::STATUS_COUNTERS + i);
                rec.set_u8(hit + 7 + i, v);
            }
            let v = rec.u16_at(r::STATUS2);
            rec.set_u16(hit + 0x16, v);
            let v = rec.u8_at(0x640);
            rec.set_u8(hit + 6, v);
        } else {
            let prev = hit - HIT_SIZE;
            let bytes: Vec<u8> = rec[prev + 6..prev + 0x18].to_vec();
            rec[hit + 6..hit + 0x18].copy_from_slice(&bytes);
        }
        let (hp, changes) = calculate_hit(ctx, b, attacker, target, cmd, id, hit);
        sum = sum.wrapping_add(hp);
        status_changes = changes;
    }
    let rec = b.records.get_mut(target);
    let falls = rec.i32_at(r::HP) - sum <= 0;
    rec.set_u8(0xdec, u8::from(falls));
    if attacker == 0 && target < 8 && sum != 0 {
        // Tidus healing a party member raises its affection, hurting it lowers it.
        affection(ctx.save, target, if sum < 0 { 1 } else { -1 });
    }
    // The last hit's status changes (+0x16) and the hits filled (+1).
    let rec = b.records.get_mut(target);
    rec.set_u8(buffer + 0x16, status_changes as u8);
    let n = rec.u8_at(buffer).wrapping_add(hits);
    rec.set_u8(buffer + 1, n);
}

/// The save image's affection values (DAT 112cabc), by character.
const AFFECTION: usize = 0x2c;

/// 78e630: one hit's results into the hit record at `hit` (an offset in the target's record). Returns its HP
/// result and how many statuses it changed.
#[allow(clippy::too_many_arguments)]
fn calculate_hit(
    ctx: &mut Context<'_>,
    b: &mut Battle,
    attacker: usize,
    target: usize,
    cmd: &[u8],
    id: u32,
    hit: usize,
) -> (i32, i32) {
    let overkill = b.records.get(target).i32_at(r::OVERKILL_OR_BASE);
    let weapon = cmd.u32_at(damage::command::FLAGS) & 0x4_0000 != 0;
    let a = b.records.get(attacker).to_vec();
    let (formula, power, element) = if !weapon {
        (cmd.u8_at(0x28), i32::from(cmd.u8_at(0x2a)), cmd.u8_at(0x2d))
    } else {
        (
            a.u8_at(r::WEAPON_FORMULA),
            i32::from(a.u8_at(r::WEAPON_POWER)),
            a.u8_at(r::ABILITY_BITS) | cmd.u8_at(0x2d),
        )
    };
    let mut results = [0i32; 3];
    // 78e630's local_88[1] / [2]: the hit nullified, the hit missed.
    let mut nullified = 0i32;
    let mut missed = 0i32;
    let mut counts = super::status::Counts::default();
    // The defences the HP formula used (local_78 / local_88[0], the target's from the start), and whether the
    // target's armour took the hit (local_88[3]).
    let mut defence = i32::from(b.records.get(target).u8_at(r::STATS + 1));
    let mut magic_defence = i32::from(b.records.get(target).u8_at(r::STATS + 3));
    let mut armoured = false;
    // The second-word statuses asked for (local_9c): the command's, or with flag bit 18 the attacker's too.
    let marks2 = if !weapon {
        u32::from(cmd.u16_at(0x54))
    } else {
        let mut m = u32::from(a.u16_at(r::ABILITY_WORD));
        if cmd.u16_at(0x54) & 0x3e != 0 {
            m &= !0x3e;
        }
        m | u32::from(cmd.u16_at(0x54))
    };
    // The asked kinds kept for the hit record's +2 (local_a4).
    let mut asked_kept = 0u32;
    // 78c1d0(1): the target may counter (all but the fallen-only miss, and a guarded hit only with a guard).
    let mut counter_check = true;
    // The original's local_64 (the kinds asked, cleared where nullified) and local_5c (the kinds and marks the
    // steps build), and the status flags the status steps add (local_74).
    let mut asked = 0u32;
    let mut marks = 0u32;
    let mut status_flags = 0u32;
    let code: u8;
    let mut hit_kind = 0u32;
    let guard = damage::guard_kind(attacker, &a, target, b.records.get(target), cmd, ctx.guards_on);
    let mut hit_bytes: Vec<u8> = b.records.get(target)[hit..hit + HIT_SIZE].to_vec();
    let damage_stream = super::setup::damage_stream(&b.records, attacker);
    let random_on = true;
    if !damage::element_guards(element, &mut hit_bytes) {
        let roll = {
            let stream = damage_stream + 0x10;
            let random = &mut *ctx.random;
            damage::hit_roll(
                &a,
                b.records.get(target),
                cmd,
                &hit_bytes,
                i32::from(guard),
                &ctx.debug,
                &mut || random.next(stream),
            )
        };
        if roll == 1 {
            ctx.target_misses += 1;
            hit_kind = 1;
            code = if attacker != target || cmd.u8_at(damage::command::CLASS) & 3 == 2 { 1 } else { 0x11 };
            missed = 1;
        } else if roll == 2 {
            // A command only for the fallen on one who has not: nothing (and no counter).
            ctx.target_misses += 1;
            code = 0;
            missed = 1;
            counter_check = false;
        } else {
            ctx.landed += 1;
            asked = u32::from(cmd.u8_at(0x23));
            marks = asked;
            let piercing = hit_bytes.u8_at(0x14);
            let draw_value = |random: &mut RngStreams| random.next(damage_stream);
            if power != 0 {
                if cmd.u8_at(0x23) & 1 != 0 {
                    damage::physical_marks(
                        b.records.get_mut(target),
                        cmd,
                        &mut counts.cleared,
                        &mut hit_bytes,
                    );
                    let random = &mut *ctx.random;
                    let (mut d, used) = damage::formula(
                        &a,
                        b.records.get(target),
                        Some(cmd),
                        formula,
                        power,
                        piercing,
                        Against::Hp,
                        random_on,
                        &mut || draw_value(random),
                        ctx.paid_gil,
                        None,
                    );
                    if let Some((d, m)) = used {
                        defence = d;
                        magic_defence = m;
                    }
                    d = damage::shielded(b.records.get_mut(target), &mut marks, d);
                    d = damage::halved_by_hit(cmd, &mut marks, &mut hit_kind, &hit_bytes, d);
                    {
                        let random = &mut *ctx.random;
                        d = damage::critical(
                            &a,
                            b.records.get(target),
                            cmd,
                            &mut marks,
                            d,
                            ctx.debug.always_critical,
                            &mut || random.next(damage_stream),
                        );
                    }
                    d = damage::first_command_boost(&a, d);
                    let mut attacker_rec = b.records.get(attacker).to_vec();
                    damage::command_boost(&mut attacker_rec, cmd, id, &mut d);
                    b.records.get_mut(attacker).copy_from_slice(&attacker_rec);
                    d = damage::item_healing_boost(&a, cmd, id, formula, d);
                    d = damage::ability_percents(
                        &percents_of(ctx, attacker),
                        &percents_of(ctx, target),
                        cmd,
                        d,
                    );
                    d = damage::percent_immunity(
                        b.records.get(target),
                        formula,
                        &mut asked,
                        1,
                        &mut nullified,
                        d,
                    );
                    d = damage::drain_turn(&a, cmd, &hit_bytes, d);
                    d = damage::element_damage(b.records.get(target), element, d);
                    d = damage::armour(&a, b.records.get(target), cmd, &hit_bytes, &mut armoured, d);
                    d = damage::guarded(b.records.get_mut(target), cmd, &mut marks, &hit_bytes, d);
                    d = damage::attacker_halved(&a, cmd, d);
                    d = damage::damage_immunity(b.records.get(target), cmd, &mut asked, 1, &mut nullified, d);
                    results[0] = damage::timed_bonus(&a, d);
                }
                if marks & 2 != 0 {
                    let random = &mut *ctx.random;
                    let (mut d, _) = damage::formula(
                        &a,
                        b.records.get(target),
                        Some(cmd),
                        formula,
                        power,
                        piercing,
                        Against::Mp,
                        random_on,
                        &mut || draw_value(random),
                        ctx.paid_gil,
                        None,
                    );
                    let mut attacker_rec = b.records.get(attacker).to_vec();
                    damage::command_boost(&mut attacker_rec, cmd, id, &mut d);
                    b.records.get_mut(attacker).copy_from_slice(&attacker_rec);
                    d = damage::item_healing_boost(&a, cmd, id, formula, d);
                    let mp = b.records.get(target).i32_at(r::START_MP);
                    if d > 0 && mp < d {
                        d = mp;
                    }
                    results[1] = damage::drain_turn(&a, cmd, &hit_bytes, d);
                }
                if marks & 4 != 0 {
                    marks &= !4;
                    let random = &mut *ctx.random;
                    let (d, _) = damage::formula(
                        &a,
                        b.records.get(target),
                        Some(cmd),
                        formula,
                        power,
                        piercing,
                        Against::Wait,
                        random_on,
                        &mut || draw_value(random),
                        ctx.paid_gil,
                        None,
                    );
                    results[2] = damage::drain_turn(&a, cmd, &hit_bytes, d);
                }
            }
            let with_delay = damage::delay(ctx.tables, b.records.get(target), cmd, marks, &mut results[2]);
            status_flags = damage::delay_cancelled(
                &hit_bytes,
                &mut asked,
                4,
                with_delay,
                &mut nullified,
                &mut results[2],
            );
            let status_before = hit_bytes.u16_at(0x14);
            let mut delayed = false;
            if !ctx.debug.no_status {
                let mut t = b.records.get(target).to_vec();
                let mut inp = super::status::Inputs {
                    tables: ctx.tables,
                    random: &mut *ctx.random,
                    debug: &ctx.debug,
                    special: ctx.special,
                };
                status_flags = super::status::inflict(
                    &mut inp,
                    attacker,
                    &a,
                    target,
                    &mut t,
                    cmd,
                    &mut hit_bytes,
                    status_flags,
                    &mut results,
                    &mut counts,
                    &mut delayed,
                );
                super::status::inflict_second(
                    &mut inp,
                    attacker,
                    &a,
                    &mut t,
                    cmd,
                    &mut hit_bytes,
                    marks2,
                    &mut counts,
                );
                b.records.get_mut(target).copy_from_slice(&t);
                if hit_bytes.u8_at(0x14) & 4 == 0 {
                    let v = hit_bytes.u8_at(6) | cmd.u8_at(0x5a);
                    hit_bytes.set_u8(6, v);
                }
            }
            // 78ba30: a target with status bit 2 before and after the hit (+0x17 bit 0 clear) takes nothing.
            if hit_bytes.u8_at(0x14) & 4 != 0 && status_before & 4 != 0 && hit_bytes.u8_at(0x17) & 1 == 0 {
                asked = 0;
                results = [0; 3];
                counts.set[6] += 1;
            }
            super::status::delay_check(
                b.records.get(target),
                &mut results,
                &mut counts,
                status_flags,
                delayed,
            );
            // 78c480: a hit that knocks out (bit 0, not before) deals no damage.
            marks = status_flags;
            if status_before & 1 == 0 && hit_bytes.u8_at(0x14) & 1 != 0 {
                results = [0; 3];
                marks &= !7;
            }
            super::status::boosts(b.records.get_mut(target), cmd);
            {
                let mut t = b.records.get(target).to_vec();
                let mut inp = super::status::Inputs {
                    tables: ctx.tables,
                    random: &mut *ctx.random,
                    debug: &ctx.debug,
                    special: ctx.special,
                };
                super::status::bribe(
                    &mut inp,
                    target,
                    &mut t,
                    cmd,
                    &mut hit_bytes,
                    ctx.paid_gil,
                    ctx.language_type,
                    &mut counts,
                );
                b.records.get_mut(target).copy_from_slice(&t);
            }
            asked_kept = asked;
            let mut hit_counts = [nullified, missed];
            code = super::status::result_code(
                attacker,
                target,
                b.records.get(target),
                cmd.u16_at(damage::command::CLASS) & 3,
                armoured,
                defence,
                magic_defence,
                &results,
                &counts,
                hit_bytes.u8_at(0x14),
                hit_bytes.u8_at(7),
                marks,
                &mut hit_counts,
            );
            [nullified, missed] = hit_counts;
        }
    } else {
        marks = u32::from(cmd.u8_at(0x23));
        nullified = 1;
        hit_kind = 2;
        let mut hit_counts = [nullified, missed];
        code = super::status::result_code(
            attacker,
            target,
            b.records.get(target),
            cmd.u16_at(damage::command::CLASS) & 3,
            false,
            0,
            0,
            &results,
            &counts,
            0,
            hit_bytes.u8_at(7),
            marks,
            &mut hit_counts,
        );
        [nullified, missed] = hit_counts;
        counter_check = guard != 0;
    }
    if counter_check {
        let t = b.records.get(target);
        if damage::guard_kind(attacker, &a, target, t, cmd, ctx.guards_on) != 0
            && super::status::provokes(cmd)
        {
            b.records.get_mut(target).set_u8(r::COUNTER_MARK, 1);
        }
    }
    let _ = asked;
    // The caps: 9999 (99999 with the attacker's ability word 2 bit 11), the command's +0x20 bit 7 99999, bit 6
    // 9999; limit flag 8 lifts a small HP result to ±9999.
    let class_word = cmd.u16_at(damage::command::CLASS);
    let mut cap = if a.u16_at(0x6be) & 0x800 != 0 { 99999 } else { 9999 };
    if class_word as u8 & 0x80 != 0 {
        cap = 99999;
    } else if class_word & 0x40 != 0 {
        cap = 9999;
    }
    if a.u8_at(0x640) & 8 != 0 && marks & 1 != 0 {
        if (results[0] as u32).wrapping_sub(1) < 0x270e {
            results[0] = 9999;
        } else if (results[0] as u32).wrapping_add(0x270e) < 0x270e {
            results[0] = -9999;
        }
    }
    let rec = b.records.get_mut(target);
    rec[hit..hit + HIT_SIZE].copy_from_slice(&hit_bytes);
    for (k, value) in results.iter().enumerate() {
        let v = (*value).clamp(-cap, cap);
        ctx.drained[k] = ctx.drained[k].wrapping_sub(v);
        rec.set_i32(hit + 0x20 + 4 * k, v);
        let total = rec.i32_at(0xd34 + 4 * k).wrapping_add(v);
        rec.set_i32(0xd34 + 4 * k, total);
        let at = [r::START_HP, r::START_MP, r::START_WAIT][k];
        let left = rec.i32_at(at) - v;
        rec.set_i32(at, left.max(0));
    }
    if overkill - rec.i32_at(hit + 0x20) < 1 {
        marks |= 0x80;
    }
    rec.set_u8(hit, code);
    // 78c640: 2 nullified (and not missed), 1 missed with nothing asked.
    let outcome = if missed == 0 && nullified != 0 { 2 } else { u8::from(asked_kept == 0 && missed != 0) };
    rec.set_u8(hit + 1, outcome);
    rec.set_u16(hit + 0x18, marks as u16);
    rec.set_u16(hit + 0x1a, status_flags as u16);
    rec.set_u8(hit + 2, asked_kept as u8);
    rec.set_u8(hit + 3, hit_kind as u8);
    rec.set_u8(hit + 4, counts.set[7] as u8);
    let applied = [rec.i32_at(hit + 0x20), rec.i32_at(hit + 0x24), rec.i32_at(hit + 0x28)];
    let hp = applied[0];
    // The formula's plain value (no variance, no piercing) for the overdrive charge.
    let mut none = || 0u32;
    let (plain, _) = damage::formula(
        &a,
        b.records.get(target),
        Some(cmd),
        formula,
        power,
        0,
        Against::Hp,
        false,
        &mut none,
        ctx.paid_gil,
        None,
    );
    b.records.get_mut(target).set_i32(hit + 0x1c, plain);
    // 78bf50: the attacker did something to the target (+0x715): a result its way, or a status changed.
    let heals = cmd.u8_at(damage::command::CLASS) & 0x10 != 0;
    let did = if heals { applied.iter().any(|&v| v < 0) } else { applied.iter().any(|&v| v >= 1) };
    if did || counts.set[4] != 0 {
        b.records.get_mut(attacker).set_u8(0x715, 1);
    }
    if counts.cleared[3] != 0 {
        b.records.get_mut(attacker).set_u8(0xdea, 7);
    }
    (hp, counts.set[4])
}

/// MsSetDamage's flags (its fifth argument; the target keeps the low seven bits in +0xf5e).
pub mod damage_flags {
    /// The hits wait: nothing is applied (the stolen item's and gil's messages neither).
    pub const HELD: u32 = 8;
    /// The target's damage motion is not picked.
    pub const NO_MOTION: u32 = 2;
    /// The hit's sound is not played.
    pub const NO_SOUND: u32 = 0x10;
    /// The damage motion of results 5, 6 and 8 is drawn (stream 9).
    pub const DRAWN_MOTION: u32 = 0x20;
    /// A finished buffer is let go (its attacker 0xff) instead of the motion's reset (7ac600): the effect's end.
    pub const RELEASE: u32 = 0x400;
}

/// MsGivePay: gil goes off what the party holds when there is that much (MsSetGIL keeps it in 0..=999 999 999).
/// A negative amount is gil gained. Returns whether it was paid.
pub fn pay_gil(save: &mut [u8], amount: i32) -> bool {
    let gil = save.i32_at(crate::items::offset::GIL);
    let paid = gil.wrapping_sub(amount) >= 0;
    let v = if paid { gil.wrapping_sub(amount) } else { gil };
    save.set_i32(crate::items::offset::GIL, v.clamp(0, crate::items::MAX_GIL));
    paid
}

/// MsSetDamage: the next hit of each buffer of `target` that `attacker`'s command (`index`) filled. Unless
/// `flags` holds it: the stolen item's and gil's messages (the gil is gained), the overdrive given (Entrust)
/// and the Ronso Rage learned, then the hit itself (7b0d50, the HP / MP / CTB results, MsLimitTypeStatusCheck,
/// the statuses and their changes, Auto-Med / Auto-Potion, the weak state), a counterattack (78d8d0). A buffer
/// done asks for the target's reaction (entry 3, by the attacker) once, then is reset (7ac600) or let go. A
/// target out of hits may fall (78c740); else its damage motion is picked. Returns bit 0 hits left, bit 1 a hit
/// applied.
#[allow(clippy::too_many_arguments)]
pub fn set_damage(
    b: &mut Battle,
    attacker: usize,
    index: u8,
    target: usize,
    flags: u32,
    random: &mut RngStreams,
    save: &mut [u8],
) -> u32 {
    let mut result = 0;
    let mut motion_hit = None;
    for k in 0..2 {
        let buffer = BUFFERS + k * BUFFER_SIZE;
        let rec = b.records.get(target);
        if usize::from(rec.u8_at(buffer + 2)) != attacker || rec.u8_at(buffer + 3) != index {
            continue;
        }
        let rec = b.records.get_mut(target);
        rec.set_u8(r::DAMAGE_FLAGS, (flags & 0x7f) as u8);
        rec.set_u8(r::LAST_ATTACKER, attacker as u8);
        if flags & damage_flags::HELD == 0 {
            if rec.u8_at(buffer + 7) != 0 {
                rec.set_u8(buffer + 7, 0);
                let (count, item) = (rec.u16_at(buffer + 8) as i16, rec.u16_at(buffer + 10));
                super::notices::cue(
                    b,
                    super::notices::Notice::Stolen { item, count: i32::from(count) },
                    0x1b,
                    0x23,
                );
                if b.records.get(target).u16_at(buffer + 8) as i16 > 0 {
                    // (79ed00: the look by the hit's +1.)
                    let other = b.records.get(target).u8_at(buffer + 1) != 0;
                    super::display::stolen_look(b, target as u8, 9 + u32::from(other));
                    super::sounds::reg_play_on(b, target as u8, 0x41);
                }
                let rec = b.records.get_mut(target);
                let v = rec.u8_at(buffer + 5) | 1;
                rec.set_u8(buffer + 5, v);
            }
            let rec = b.records.get_mut(target);
            if rec.u8_at(buffer + 0xc) != 0 {
                rec.set_u8(buffer + 0xc, 0);
                let gil = rec.i32_at(buffer + 0x10);
                super::notices::cue(b, super::notices::Notice::Gil(gil), 0x1b, 0x23);
                if gil > 0 {
                    pay_gil(save, -gil);
                    // (79ed20.)
                    let other = b.records.get(target).u8_at(buffer + 1) != 0;
                    super::display::stolen_look(b, target as u8, 0x4c + u32::from(other));
                    super::sounds::reg_play_on(b, target as u8, 0x41);
                }
                let rec = b.records.get_mut(target);
                let v = rec.u8_at(buffer + 5) | 1;
                rec.set_u8(buffer + 5, v);
            }
        }
        let given = b.records.get(target).u8_at(buffer + 4);
        if given != 0 {
            if given & 1 != 0 {
                // Entrust: the attacker's overdrive goes to the target (up to its maximum).
                let charge = b.records.get(attacker).u8_at(r::OVERDRIVE);
                b.records.get_mut(attacker).set_u8(r::OVERDRIVE, 0);
                let rec = b.records.get_mut(target);
                let v = r::clamp(
                    i32::from(rec.u8_at(r::OVERDRIVE)) + i32::from(charge),
                    0,
                    i32::from(rec.u8_at(r::OVERDRIVE_MAX)),
                );
                rec.set_u8(r::OVERDRIVE, v as u8);
            }
            if given & 2 != 0 {
                ronso_rage(b, save, target, usize::from(b.records.get(target).u8_at(buffer + 0x17)));
            }
            b.records.get_mut(target).set_u8(buffer + 4, 0);
        }
        let (applied, total) = {
            let rec = b.records.get(target);
            (rec.u8_at(buffer), rec.u8_at(buffer + 1))
        };
        if applied < total {
            let hit = buffer + FIRST_HIT + usize::from(applied) * HIT_SIZE;
            if flags & damage_flags::HELD == 0 {
                result |= 2;
                apply_hit(b, attacker, target, buffer, hit, save);
            }
            if b.records.get(target).u8_at(r::COUNTER_MARK) != 0 {
                counterattack(b, save, attacker, target);
            }
            let rec = b.records.get_mut(target);
            if flags & damage_flags::NO_MOTION == 0 && (rec.u8_at(hit) != 1 || rec.u8_at(buffer + 5) & 4 == 0)
            {
                let v = rec.u8_at(buffer + 5) | 4;
                rec.set_u8(buffer + 5, v);
                motion_hit = Some(hit);
            }
            if flags & damage_flags::NO_SOUND == 0 {
                // The target's status display (79eff0), then the hit's status looks by the statuses it gave
                // (79ee20, the hit's +0x18).
                super::display::status_display(b, target);
                let given = u32::from(b.records.get(target).u16_at(hit + 0x18));
                if super::display::hit_status_looks(b, target as u8, given) != 0 {
                    b.globals.looked_at = Some(target as u8);
                }
            }
        }
        let rec = b.records.get(target);
        if rec.u8_at(buffer) < rec.u8_at(buffer + 1) {
            result |= 1;
        } else {
            let done = rec.u8_at(buffer + 5);
            if done & 1 != 0 && done & 2 == 0 {
                let rec = b.records.get_mut(target);
                rec.set_u8(0x6dd, 0);
                rec.set_u8(buffer + 5, done | 2);
                // MsActionRequest: the target's reaction (its entry 3, by the attacker).
                b.reactions.push(super::commands::Reaction::Action {
                    slot: target as u8,
                    by: attacker as u8,
                    entry: super::commands::action::COUNTER,
                    kind: 1,
                });
            }
            let rec = b.records.get_mut(target);
            if flags & damage_flags::RELEASE == 0 {
                // 7ac600: the motion's kept values back.
                for i in 0..3 {
                    let v = rec.u8_at(0x509 + i);
                    rec.set_u8(0x4fc + i, v);
                }
            } else {
                rec.set_u8(buffer + 2, 0xff);
            }
        }
    }
    if result & 1 == 0 && falls(b, attacker, target, random, save, u8::from(attacker != target)) {
        return result;
    }
    let Some(hit) = motion_hit else { return result };
    let mut motion = i32::from(b.records.get(target).u8_at(hit) as i8);
    if flags & damage_flags::DRAWN_MOTION != 0 {
        match motion {
            5 | 8 => motion = (random.next(9) & 3) as i32 + 0xd,
            6 => motion = (random.next(9) & 1) as i32 + 0xf,
            _ => {}
        }
    }
    super::moves::queue_damage_motion(b, target, motion, u8::from(attacker != target));
    result
}

/// MsSetDamage's hit: 7b0d50, the HP / MP / CTB results, MsLimitTypeStatusCheck, the statuses after it and
/// what their changes start, Auto-Med and Auto-Potion, the weak state (78d7f0); the buffer counts it.
fn apply_hit(b: &mut Battle, attacker: usize, target: usize, buffer: usize, hit: usize, save: &mut [u8]) {
    let (hp, plain, counted) = {
        let rec = b.records.get(target);
        (rec.i32_at(hit + 0x20), rec.i32_at(hit + 0x1c), rec.u8_at(buffer + 6) != 0)
    };
    let (missed, shown) = {
        let rec = b.records.get(target);
        (rec.u8_at(hit + 1), u32::from(rec.u8_at(hit + 2)))
    };
    match missed {
        1 => super::numbers::register(b, target, super::numbers::Of::Miss, 0, 0, shown, 0x81),
        2 => super::numbers::register(b, target, super::numbers::Of::Guard, 0, 0, shown, 0x81),
        _ => {}
    }
    super::overdrive::on_hit(b, save, attacker, target, hp, plain, counted);
    let kinds = b.records.get(target).u16_at(hit + 0x18);
    let mut hp_lost = 0;
    if kinds & 1 != 0 {
        b.hit_log.push((attacker as u8, target as u8, hp));
        let how = super::turn_status::ShownAs {
            other: b.records.get(target).i32_at(hit + 0x24),
            shown,
            mode: 0x81,
        };
        super::turn_status::change_hp(b, target, hp, how);
        let rec = b.records.get_mut(target);
        let kept = rec.i32_at(0xf60) - hp;
        rec.set_i32(0xf60, kept);
        hp_lost += hp;
    }
    if shown & 2 != 0 && kinds & 2 != 0 {
        let v = b.records.get(target).i32_at(hit + 0x24);
        super::numbers::register(b, target, super::numbers::Of::Mp, v, hp, shown, 0x81);
    }
    if shown & 4 != 0 && kinds & 4 != 0 {
        let v = b.records.get(target).i32_at(hit + 0x28);
        super::numbers::register(b, target, super::numbers::Of::Wait, v, v, shown, 0x81);
    }
    let rec = b.records.get_mut(target);
    if kinds & 2 != 0 {
        let v = rec.i32_at(hit + 0x24);
        super::turn_status::change_mp(rec, v);
    }
    if kinds & 4 != 0 {
        let w = r::clamp(i32::from(rec.u8_at(r::CTB)) + rec.i32_at(hit + 0x28), 0, 0xff);
        rec.set_u8(r::CTB, w as u8);
    }
    let (class80, hit_kind) = (rec.u8_at(hit + 4), rec.u8_at(hit + 3));
    super::overdrive::on_status(b, save, attacker, target, class80, hit_kind);
    let special = b.special();
    let rec = b.records.get_mut(target);
    let (before, regen_before, second_before) =
        (rec.u16_at(r::STATUS), rec.u8_at(r::STATUS_COUNTERS + 0xa), rec.u8_at(0x617));
    let counters_before = (rec.u8_at(0x60a), rec.u8_at(0x609));
    let status = rec.u16_at(hit + 0x14);
    rec.set_u16(r::STATUS, status);
    for i in 0..0xd {
        let v = rec.u8_at(hit + 7 + i);
        rec.set_u8(r::STATUS_COUNTERS + i, v);
    }
    let v = rec.u16_at(hit + 0x16);
    rec.set_u16(r::STATUS2, v);
    let limit = rec.u8_at(hit + 6);
    super::turn_status::limit_flags(rec, Some(limit));
    if rec.u8_at(r::STATUS_COUNTERS + 0xa) != 0 && regen_before == 0 {
        rec.set_u8(r::TICKS, 0);
    }
    let falling = (rec.u16_at(r::STATUS) >> 2 & 1) as u8;
    rec.set_u8(r::FALLING, falling);
    let now = rec.u16_at(r::STATUS);
    if (now ^ before) & 1 != 0 && super::turn_status::alive_change(rec, special) {
        super::turn_status::alive_body(b, target);
    }
    if (now ^ before) >> 2 & 1 != 0 {
        petrify_change(b, target);
    }
    if (b.records.get(target).u8_at(0x617) ^ second_before) & 1 != 0 {
        status2_bit8_change(b, target);
    }
    if (now ^ before) >> 11 & 1 != 0 {
        super::turn_status::defense_ends(b, target);
    }
    let rec = b.records.get_mut(target);
    let v = rec.u8_at(buffer + 5) | 1;
    rec.set_u8(buffer + 5, v);
    let words = rec.u16_at(r::ABILITY_WORDS);
    if words & 0x800 != 0 {
        let was = (before, counters_before.0, counters_before.1);
        super::party::auto_med(b, save, target as u8, attacker as u8, was);
    }
    if hp_lost > 0 && words & 0x400 != 0 {
        super::party::auto_potion(b, save, target as u8, attacker as u8);
    }
    let rec = b.records.get_mut(target);
    super::setup::weak_state(rec, special);
    let n = rec.u8_at(buffer) + 1;
    rec.set_u8(buffer, n);
}

/// MsSetDamage's Ronso Rage: Kimahri (slot 3) hit by his own Lancet on `source` learns the command its monster
/// record teaches (+6) if he has not yet (MsSetSaveCommand), its message cued, and his overdrive fills.
fn ronso_rage(b: &mut Battle, save: &mut [u8], slot: usize, source: usize) {
    if slot != 3 || !r::is_monster_slot(source) || b.monster_file(source).is_none() {
        return;
    }
    let command = u32::from(b.records.rewards.u16_at(source * r::REWARD_SIZE + 6));
    if command == 0 || crate::stats::has_command(save, 3, command) {
        return;
    }
    crate::stats::set_command(save, 3, command, true);
    if let Some(t) = b.tables.clone() {
        super::command_lists::set_up(b, &t, save, 3);
    }
    super::notices::cue(b, super::notices::Notice::Learned { slot: 3, command: command as u16 }, 0x1e, 0x32);
    let rec = b.records.get_mut(3);
    let full = rec.u8_at(r::OVERDRIVE_MAX);
    rec.set_u8(r::OVERDRIVE, full);
    log::trace!("battle: the all-Ronso-Rages achievement (0x19) is not kept");
}

/// 78d8d0: a target marked to counter (+0x6dc) that can act cuts in with its counter command (+0x6c6) on the
/// attacker (the attacker's +0x6dd: its hits come from its motion, +0x446 = 1); the mark goes.
fn counterattack(b: &mut Battle, save: &mut [u8], attacker: usize, target: usize) {
    if can_act(b.records.get(target), true, true, true) {
        let motion = b.records.get(attacker).u8_at(r::HIT_MODE) == 1;
        b.records.get_mut(attacker).set_u8(0x6dd, u8::from(motion));
        let mut record = [0u8; 0x48];
        record[0] = target as u8;
        record.set_u16(8, b.records.get(target).u16_at(r::FIRST_COMMAND));
        record.set_u16(10, 0xff);
        record.set_u32(0x10, 1 << (attacker & 0x1f));
        record[3] = 1;
        super::party::insert_battle_command(b, save, &record, 0, 1, attacker as u8);
    }
    b.records.get_mut(target).set_u8(r::COUNTER_MARK, 0);
}

/// 78ee80: whether `target` still has hits of `attacker`'s command `index` to take.
pub fn hits_left(b: &Battle, attacker: usize, index: u8, target: usize) -> bool {
    let rec = b.records.get(target);
    (0..2).any(|k| {
        let buffer = BUFFERS + k * BUFFER_SIZE;
        usize::from(rec.u8_at(buffer + 2)) == attacker
            && rec.u8_at(buffer + 3) == index
            && rec.u8_at(buffer) < rec.u8_at(buffer + 1)
    })
}

/// MsGetDamageResult: the next hit (or the last) of `attacker`'s current command on `target`: its result
/// code (+0), its status flags (+0x1a) and +2, and how many of the two buffers still have hits.
pub fn damage_result(b: &Battle, attacker: usize, target: usize) -> (i32, u32, u32, u32) {
    let (mut code, mut kinds, mut second, mut left) = (0, 0, 0, 0);
    if attacker >= r::FULL_SLOTS || target >= r::FULL_SLOTS {
        return (code, kinds, second, left);
    }
    let index = super::commands::chr_command(b, attacker as u8)[2];
    let rec = b.records.get(target);
    for k in 0..2 {
        let buffer = BUFFERS + k * BUFFER_SIZE;
        if usize::from(rec.u8_at(buffer + 2)) != attacker || rec.u8_at(buffer + 3) != index {
            continue;
        }
        let (applied, total) = (rec.u8_at(buffer), rec.u8_at(buffer + 1));
        let n = if applied < total {
            if k == 0 {
                left = 1;
            } else {
                left += 1;
            }
            applied
        } else {
            if k == 0 {
                left = 0;
            }
            total.wrapping_sub(1)
        };
        let hit = buffer + FIRST_HIT + usize::from(n) * HIT_SIZE;
        kinds = u32::from(rec.u16_at(hit + 0x1a));
        code = i32::from(rec.u8_at(hit) as i8);
        second = u32::from(rec.u8_at(hit + 2));
    }
    (code, kinds, second, left)
}

/// 7b74d0: a motion signal `signal` the scripts send for `slot` (a part's go to the slot +0x14 names, with
/// +0x12 set): its bit in the record's signals (+0x39c); 0 (counted in +0x429) and 9 MsCallChrSignal, 1
/// MsGetChrMotionInfo, 2 the targets' damage motion ends (7b7650), 3–8 their damage motions (7b77c0). Each acts
/// only while the record's command takes its hits from its motion (+0x446 1, or 4).
pub fn motion_signal(b: &mut Battle, slot: usize, signal: i32, random: &mut RngStreams, save: &mut [u8]) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    let mut slot = slot;
    if b.records.get(slot).u8_at(r::IS_PART) != 0 {
        slot = usize::from(b.records.get(slot).u8_at(r::FILE_SLOT));
        if slot >= r::FULL_SLOTS {
            return;
        }
    }
    let rec = b.records.get_mut(slot);
    let v = rec.u32_at(r::MOTION_SIGNALS) | 1 << (signal & 0x1f);
    rec.set_u32(r::MOTION_SIGNALS, v);
    let mode = rec.u8_at(r::HIT_MODE);
    let from_motion = mode == 1 || mode == 4;
    let first = |b: &Battle| {
        let m = super::natives::select(b, slot as u8, -0x10, false, true);
        (0..r::FULL_SLOTS).find(|&t| m >> t & 1 != 0).unwrap_or(0xff)
    };
    match signal {
        0 | 9 => {
            if signal == 0 {
                let n = rec.u8_at(r::HIT_SIGNALS).wrapping_add(1);
                rec.set_u8(r::HIT_SIGNALS, n);
            }
            // MsCallChrSignal.
            if !from_motion {
                return;
            }
            let (code, flags, _, left) = damage_result(b, slot, first(b));
            let rec = b.records.get(slot);
            if left != 0 && !matches!(code, 0 | 1 | 0x11) && rec.u8_at(r::PLAYS_HIT_SOUND) != 0 {
                // (The command's own sound over the hit's: 1, 2 for code 4, 0 for code 6.)
                let own = i32::from(rec.u16_at(0xe1a) as i16);
                let n = match code {
                    _ if own >= 0 => own,
                    4 => 2,
                    6 => 0,
                    _ => 1,
                };
                if n != 0xff {
                    super::sounds::chr_play(b, slot, n);
                }
            }
            let rec = b.records.get(slot);
            if left != 0 && flags & 7 != 0 && rec.u8_at(r::SHOWS_HIT_LOOK) != 0 && rec.u8_at(r::HIT_LOOK) != 0
            {
                // A critical's look (MsEtCriticalEffect), then the hit look of the body's own ET data
                // (MsSetHitEffect).
                let look = u32::from(rec.u8_at(r::HIT_LOOK));
                if flags & 0x100 != 0 {
                    super::display::critical(b, slot as u8);
                }
                super::display::hit_effect(b, slot as u8, 0, look);
            }
            if signal == 0 {
                if mode == 1 {
                    set_damage_all(b, slot as u8, -5, 0, random, save);
                }
            } else {
                let rec = b.records.get_mut(slot);
                rec.set_u8(r::PLAYS_HIT_SOUND, 0);
                rec.set_u8(r::SHOWS_HIT_LOOK, 0);
            }
        }
        1 => {
            // MsGetChrMotionInfo: a miss lands (held) at this signal; else the targets' bodies collide again.
            if !from_motion {
                return;
            }
            let (code, _, _, left) = damage_result(b, slot, first(b));
            if left != 0 && (code == 1 || code == 0x11) {
                let n = if b.records.get(slot).u8_at(0x44a) == 0 { 3 } else { 0x1f };
                super::sounds::chr_play(b, slot, n);
                set_damage_all(b, slot as u8, -5, !2, random, save);
            } else {
                // MsSetChrMoveFlagAll(+0xdc0): body hit part 2 off for every target.
                let mask = b.records.get(slot).u32_at(0xdc0);
                for t in (0..r::FULL_SLOTS).filter(|&t| mask >> t & 1 != 0) {
                    super::bodies::set_body_hit(b, t, 2, 0);
                }
            }
        }
        2 => {
            // 7b7650 → MsActAddCom: every slot's damage motion is over (+0x425).
            if from_motion {
                let m = super::natives::select(b, slot as u8, -5, true, true);
                for t in (0..r::FULL_SLOTS).filter(|&t| m >> t & 1 != 0) {
                    b.records.get_mut(t).set_u8(r::IN_DAMAGE_MOTION, 0);
                }
            }
        }
        // 7b77c0: a hit that is not a miss shows the targets' damage motion (MsSetDamageMotion).
        3..=8 if from_motion => {
            let (code, _, _, _) = damage_result(b, slot, first(b));
            if code < 0 || (code > 1 && code != 0x11) {
                let motion = [5, 6, 0xd, 0xe, 0xf, 0x10][(signal - 3) as usize];
                super::moves::set_damage_motion(b, slot, -5, motion);
            }
        }
        _ => {}
    }
}

/// 78d980: `attacker`'s current command lands its next hit on the slots `target` names (MsSetDamage with
/// `flags`). With none left anywhere while it is at its last command, a command that ends the turn at its
/// hits (+0xde9, with its input +0xde4) ends it: a record that falls at its own command (+0x6ca) falls, then
/// MsDeleteInputCue. Returns how many slots still have hits.
pub fn set_damage_all(
    b: &mut Battle,
    attacker: u8,
    target: i32,
    flags: u32,
    random: &mut RngStreams,
    save: &mut [u8],
) -> i32 {
    let slot = usize::from(attacker);
    if slot >= r::FULL_SLOTS {
        return 0;
    }
    let command = super::commands::chr_command(b, attacker);
    let index = command[2];
    let slots = super::natives::select(b, attacker, target, true, true);
    b.globals.looked_at = None;
    let mut left = 0;
    for t in 0..r::FULL_SLOTS {
        let more = if slots >> t & 1 == 0 {
            hits_left(b, slot, index, t)
        } else {
            set_damage(b, slot, index, t, flags, random, save) & 1 != 0
        };
        left += i32::from(more);
    }
    let rec = b.records.get(slot);
    if left == 0
        && rec.u8_at(r::TURN_ENDS_AT_HITS) != 0
        && rec.u8_at(r::INPUT_INDEX) != 0xff
        && command[3] <= index.wrapping_add(1)
    {
        // (The sound of the last one whose status looks changed.)
        if let Some(t) = b.globals.looked_at {
            super::sounds::reg_play(b, t, 0x3a);
        }
        let rec = b.records.get(slot);
        if rec.u8_at(r::FALLS_AT_COMMAND) != 0 {
            let rec = b.records.get_mut(slot);
            let v = rec.u8_at(r::DAMAGE_FLAGS) | 4;
            rec.set_u8(r::DAMAGE_FLAGS, v);
            let v = rec.u16_at(r::STATUS2) | 0x100;
            rec.set_u16(r::STATUS2, v);
            rec.set_i32(r::HP, 0);
            status2_bit8_change(b, slot);
            falls(b, slot, slot, random, save, 1);
            b.records.get_mut(slot).set_u8(r::FALLS_AT_COMMAND, 0);
        }
        b.records.get_mut(slot).set_u8(r::TURN_ENDS_AT_HITS, 0);
        b.globals.settle_frames = 6;
        b.reactions.push(super::commands::Reaction::TurnEnd { slot: attacker });
    }
    left
}

/// 78c740: a record in the battle at 0 HP (or with status word 2 bit 8) that has not fallen falls: its look and
/// killer, the save's kill and death counts, a monster's killed bit and rewards, its statuses cleared, its
/// queued turns and commands but the current one dropped, its death action (entry 4) asked for, the overdrive
/// kill modes, MsSetDeath.
pub fn falls(
    b: &mut Battle,
    attacker: usize,
    target: usize,
    random: &mut RngStreams,
    save: &mut [u8],
    mode: u8,
) -> bool {
    let rec = b.records.get(target);
    let kind = if rec.u16_at(r::STATUS2) >> 8 & 1 != 0 {
        2
    } else if rec.i32_at(r::HP) < 1 {
        1
    } else {
        0
    };
    if rec.u8_at(r::IN_BATTLE) == 0 || kind == 0 || rec.u8_at(r::DEATH_STATE) != 0 {
        return false;
    }
    let status2 = rec.u16_at(r::STATUS2);
    let special = b.special();
    let rec = b.records.get_mut(target);
    let mut look = rec.u8_at(0x701);
    if look == 0 && kind == 2 {
        look = 1;
    }
    rec.set_u8(0x702, kind);
    rec.set_u8(0x700, look);
    rec.set_u8(0xdee, attacker as u8);
    if rec.u8_at(r::ESCAPED) != 0 && rec.u8_at(r::FALLING) != 0 {
        rec.set_u8(0xdcf, 1);
    }
    b.records.get_mut(attacker).set_u8(0x6dd, 0);
    if r::is_monster_slot(target) {
        let rec = b.records.get_mut(target);
        // 790be0: the monster's killed bit (save +0x444c).
        let id = usize::from(rec.u16_at(r::CHARACTER) & 0xfff);
        let at = MONSTERS_KILLED + (id >> 4) * 2;
        let v = save.u16_at(at) | 1 << (id & 0xf);
        save.set_u16(at, v);
        if rec.u8_at(0xdd0) != 0 {
            let index = rec.u16_at(0x6d6);
            let caught = super::end::capture(save, index);
            b.records.get_mut(target).set_u8(0xdd0, u8::from(caught));
        }
        let rec = b.records.get_mut(target);
        let v = rec.u8_at(0xdd0);
        rec.set_u8(0xdd1, v);
        b.globals.monsters_fallen = b.globals.monsters_fallen.wrapping_add(1);
        save_add_info(b, save, attacker, 1);
        let rec = b.records.get_mut(target);
        if rec.i32_at(0xf60) < 1 {
            rec.set_u8(0xf5f, 1);
            super::numbers::register(b, target, super::numbers::Of::Overkill, -1, -1, 0, 0x81);
        }
    } else {
        b.records.get_mut(target).set_u8(0xdd0, 0);
    }
    save_add_info(b, save, target, 2);
    b.records.get_mut(target).set_u8(r::DEATH_STATE, 1);
    // 78d4e0: whoever it held under status bit 10 (+0x5c4) is let go.
    for s in 0..r::FULL_SLOTS {
        let o = b.records.get_mut(s);
        if o.u16_at(r::STATUS) & 0x400 != 0 && usize::from(o.u8_at(0x5c4)) == target {
            let v = o.u16_at(r::STATUS) & 0xfbff;
            o.set_u16(r::STATUS, v);
        }
    }
    super::turn_status::link_ends(b, target);
    clear_status(b.records.get_mut(target), 0);
    let rec = b.records.get_mut(target);
    if rec.u8_at(r::ROM_FLAGS) >> 2 & 1 != 0 {
        rec.set_u8(r::OVERDRIVE, 0);
    }
    let status = rec.u16_at(r::STATUS) | r::STATUS_KO;
    rec.set_u16(r::STATUS, status);
    if rec.u8_at(0x6d0) != 0 {
        // MsActChangeCommand: its current command runs no further commands.
        let current = usize::from(rec.u8_at(r::COMMAND_INDEX));
        if let Some(c) = b.commands.cue.get_mut(current) {
            c[3] = c[2].wrapping_add(1);
        }
    }
    super::commands::drop_inputs(b, target as u8, true);
    super::commands::drop_commands(b, target as u8);
    let rec = b.records.get_mut(target);
    if rec.u8_at(0x3f5) != 0 {
        rec.set_u8(r::ACTIVE, 0);
    }
    b.reactions.push(super::commands::Reaction::Action {
        slot: target as u8,
        by: attacker as u8,
        entry: super::commands::action::FALLEN,
        kind: 1,
    });
    // 7990d0 (only a monster has a rewards record, +0xf88).
    if r::is_monster_slot(target) {
        super::end::monster_rewards(b, attacker, target, status2, random, save);
    }
    if kind == 1 {
        // 7b2910: Auto-Life (second word bit 9 as it fell) raises it with 0x311f, else Auto-Phoenix may.
        if status2 & 0x200 != 0 {
            super::party::auto_life(b, save, target as u8, attacker as u8);
        } else {
            b.records.get_mut(target).set_u8(0x5ca, 0);
            super::party::auto_phoenix(b, save, target as u8, attacker as u8);
        }
    }
    super::overdrive::on_kill(b, save, attacker, target);
    let fell = set_death(b, target, mode);
    super::setup::weak_state(b.records.get_mut(target), special);
    // 7871f0: an aeon of the party falling (or the last of the three sisters) turns Auto Battle off (its tip
    // 0x37d).
    if fell && b.globals.auto_battle && b.records.get(target).u8_at(r::PARTY_FLAGS) == 0x11 {
        let sisters_gone =
            (0xf..0x12).contains(&target) && (0xf..0x12).all(|s| b.records.get(s).u32_at(0x5d0) == 0);
        if (8..0xf).contains(&target) || sisters_gone {
            b.globals.auto_battle_refused = true;
        }
    }
    true
}

/// Save image: the monsters killed (one bit each by number).
const MONSTERS_KILLED: usize = 0x444c;

/// MsSaveAddInfoData: a character's or aeon's count in its save record (0 battles +0x50, 1 kills +0x54, 2
/// falls +0x58, 3 overdrives +0x5c), not in a battle of kind 2.
pub fn save_add_info(b: &Battle, save: &mut [u8], slot: usize, kind: usize) {
    if slot >= r::PARTY_SLOTS || b.globals.battle_kind == 2 {
        return;
    }
    let at = super::setup::save::RECORDS + slot * super::setup::save::RECORD_SIZE + 0x50 + 4 * kind;
    let v = r::clamp(save.i32_at(at).wrapping_add(1), 0, 999_999_999);
    save.set_i32(at, v);
}

/// MsClearStatus: every status, counter, second-word status and boost off, the limit flags 0 (their maximums
/// back), the knocked-out bit set to `ko`.
pub fn clear_status(rec: &mut [u8], ko: u16) {
    rec.set_u16(r::STATUS, 0);
    rec[r::STATUS_COUNTERS..r::STATUS_COUNTERS + 13].fill(0);
    rec.set_u16(r::STATUS2, 0);
    rec[r::BOOST_PHYSICAL..r::BOOST_PHYSICAL + 6].fill(0);
    super::turn_status::limit_flags(rec, Some(0));
    let v = rec.u16_at(r::STATUS) ^ ((rec.u16_at(r::STATUS) ^ ko) & 1);
    rec.set_u16(r::STATUS, v);
}

/// MsSetDeath (78dc30)(slot, mode): a record just fallen (death state 1) that may fall now (MsSetChrWeak: none
/// with +0xf5e bits 1 / 2, an aeon (+0x3f9) away from its place, or one with entries in the input or command
/// cue) falls: +0x436, the last fallen (DAT c9e3), its effect hold let go, back to its place (MsResetChrPos),
/// MsSetDeathProcess (death state 2, its height +0xf70, event 0x3f, +0x50e / +0x41c cleared, body hit part 3
/// off), its head target none and its look off. Kind 1 (+0x449) not escaped ends at once (MsDeathTerminate),
/// kind 6 with its fall's look; the others not escaped show their look (+0x3f5, or 2 captured: +0xdd0) and play
/// 8 (0x40 captured); escaped and falling the stone queue (7a2780) and 0x3a; else 0x39 (7ab360 with the wait,
/// `mode`). Whether it fell.
pub fn set_death(b: &mut Battle, slot: usize, mode: u8) -> bool {
    let rec = b.records.get(slot);
    if rec.u8_at(r::DEATH_STATE) != 1 {
        return false;
    }
    let flags = rec.u8_at(r::DAMAGE_FLAGS);
    let mut may = flags & 4 == 0 && flags & 2 == 0;
    if rec.u8_at(0x3f9) != 0 {
        may &= rec.u8_at(0x508) == 0;
    }
    let s8 = slot as u8;
    let in_inputs = b.turns.input_cue.iter().any(|e| e.slot == s8 && e.extra & 0xf0 != 0x40);
    let current = rec.u8_at(r::COMMAND_INDEX);
    let in_commands = b
        .commands
        .cue
        .iter()
        .enumerate()
        .any(|(i, c)| c[0] == s8 && usize::from(current) != i && c[7] & 0xf0 != 0x40);
    if in_inputs || in_commands || !may {
        return false;
    }
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x436, 1);
    b.globals.last_fallen = s8;
    super::effects::reset_motion_disable(b.records.get_mut(slot));
    super::moves::reset_chr_place(b, slot);
    // MsSetDeathProcess.
    let y = super::places::chr_place(b, slot)[1];
    let rec = b.records.get_mut(slot);
    rec.set_u8(r::DEATH_STATE, 2);
    rec.set_f32(0xf70, y);
    b.motion_requests.push(super::moves::Deferred::Event { slot: s8, entry: 0x3f });
    b.records.get_mut(slot).set_u16(0x50e, 0);
    super::bodies::set_body_hit(b, slot, 3, 0);
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x41c, 0);
    rec.set_u8(0x438, 0xff);
    if let Some(body) = b.bodies.get_mut(slot) {
        crate::chr::elements::look_start(&mut body.chr, false);
    }
    let rec = b.records.get(slot);
    let (kind, escaped, falling) = (rec.u8_at(0x449), rec.u8_at(r::ESCAPED) != 0, rec.u8_at(r::FALLING) != 0);
    let look = u32::from(rec.u8_at(0x3f5));
    let captured = rec.u8_at(0xdd0) != 0;
    let motion = |b: &mut Battle, motion: i32| {
        let q = super::moves::MotionRequest { slot: s8, motion, wait: true, command_wait: 0, mode };
        b.motion_requests.push(super::moves::Deferred::Motion(q));
    };
    match kind {
        1 if !escaped => {
            death_terminate(b, slot);
            return true;
        }
        1 => {}
        6 => {
            super::display::stone(b, s8, look);
            death_terminate(b, slot);
            return true;
        }
        _ if !escaped => {
            if captured {
                super::display::stone(b, s8, 2);
                motion(b, 0x40);
            } else {
                super::display::stone(b, s8, look);
                motion(b, 8);
            }
            return true;
        }
        _ if falling => {
            stone_queue(b, s8);
            motion(b, 0x3a);
            return true;
        }
        _ => {}
    }
    motion(b, 0x39);
    true
}

/// 7a2780: a slot joins the stone queue (DAT c950, its count ca0b, at most 0x1f) unless it is in it or broken
/// already (DAT c90c). Whether it joined.
fn stone_queue(b: &mut Battle, slot: u8) -> bool {
    let g = &mut b.globals;
    if g.stones_broken >> (slot & 0x1f) & 1 != 0 {
        return false;
    }
    if g.stone_queue.contains(&slot) {
        return false;
    }
    if g.stone_queue.len() < 0x1f {
        g.stone_queue.push(slot);
    }
    true
}

/// 78e150: petrification changed on a record with a body: on, its sound (0x59), its push weight −1, those
/// bound to it lose status bit 10 (78d4e0) and with no HP left status word 2 bit 8; off, MsSetEternalRelife
/// (+0x3b: status word 2 bit 9), its weight back (+0x4dc) and its auto-statuses again.
fn petrify_change(b: &mut Battle, slot: usize) -> bool {
    if b.bodies.get(slot).is_none() {
        return false;
    }
    if b.records.get(slot).u16_at(r::STATUS) & 4 != 0 {
        super::sounds::reg_play(b, slot as u8, 0x59);
        if let Some(body) = b.bodies.get_mut(slot) {
            body.chr.set_f32(crate::chr::PUSH_WEIGHT, -1.0);
        }
        for s in 0..r::FULL_SLOTS {
            let rec = b.records.get_mut(s);
            if rec.u16_at(r::STATUS) & 0x400 != 0 && usize::from(rec.u8_at(0x5c4)) == slot {
                let v = rec.u16_at(r::STATUS) & 0xfbff;
                rec.set_u16(r::STATUS, v);
            }
        }
        let rec = b.records.get_mut(slot);
        if rec.i32_at(r::HP) < 1 {
            let v = rec.u16_at(r::STATUS2) | 0x100;
            rec.set_u16(r::STATUS2, v);
        }
        return true;
    }
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x3b) != 0 {
        let v = rec.u16_at(r::STATUS2) | 0x200;
        rec.set_u16(r::STATUS2, v);
    }
    let w = rec.f32_at(r::WEIGHT);
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_f32(crate::chr::PUSH_WEIGHT, w);
    }
    let rec = b.records.get_mut(slot);
    super::turn_status::reset_auto_status(rec);
    super::setup::set_auto_status(rec);
    false
}

/// 7891b0: status word 2 bit 8 changed: set, the record leaves the battle (MsSetEscapeFlag 1); cleared, it
/// stands again (MsRelife(…, 1)).
fn status2_bit8_change(b: &mut Battle, slot: usize) {
    if b.records.get(slot).u8_at(0x617) & 1 == 0 {
        let special = b.special();
        super::turn_status::relife(b.records.get_mut(slot), true, special);
        super::turn_status::relife_body(b, slot);
    } else {
        super::party::set_escaped(b, slot, true);
    }
}

/// MsDeathTerminate (78cca0): the fall ends: +0x436 off unless +0x3f7, +0x3f4 on; the display update (79eff0);
/// the bind effects reset (788e60).
pub fn death_terminate(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x3f7) == 0 {
        rec.set_u8(0x436, 0);
    }
    rec.set_u8(0x3f4, 1);
    super::display::status_display(b, slot);
    b.et_calls.push(crate::et::status::EtCall::ResetBindEffect(slot as u8));
}

/// MsCheckUseCommand: the MP a command costs the record (+0x25; none with +0x6ce): halved (rounded up) with
/// ability word bit 14, 1 with bit 15, doubled by the command boost (78c580), none with limit flag 4.
pub fn mp_cost(rec: &[u8], cmd: &[u8]) -> i32 {
    let mut cost = if rec.u8_at(0x6ce) == 0 { u32::from(cmd.u8_at(0x25)) } else { 0 };
    let words = rec.u16_at(r::ABILITY_WORDS);
    let halved = words & 0x4000 != 0;
    let (mut divisor, mut round) = (if halved { 2 } else { 1 }, u32::from(halved));
    if words & 0x8000 != 0 && cost != 0 {
        cost = 1;
        divisor = 1;
        round = 0;
    }
    let boosted = rec.u8_at(r::ABILITY_WORDS) & 0x40 != 0 && matches!(cmd.u8_at(0x17), 1 | 2);
    let factor = if boosted {
        round = 0;
        2
    } else {
        1
    };
    if rec.u8_at(0x640) & 4 != 0 { 0 } else { ((round + factor * cost) / divisor) as i32 }
}

/// 78c690(slot, cmd, extra): the MP the command costs the record (MsCheckUseCommand; none, nor `extra`, for a
/// monster or with the scripts' free switch, DAT a901), or −1 when it cannot use it: an overdrive command (+0x26)
/// needs a full charge and status word 2 bit 10 clear (unless the switch DAT a90c), a +0x1c bit 0x20000 one no
/// second status counter, and the cost and `extra` must be held.
pub fn mp_check(b: &Battle, slot: usize, cmd: &[u8], extra: i32) -> i32 {
    let rec = b.records.get(slot);
    let charged = cmd.u8_at(0x26) == 0
        || (rec.u8_at(r::OVERDRIVE_MAX) <= rec.u8_at(r::OVERDRIVE) && rec.u16_at(r::STATUS2) & 0x400 == 0)
        || b.globals.script_switches[5];
    if !charged
        || (cmd.u32_at(damage::command::FLAGS) & 0x2_0000 != 0 && rec.u8_at(r::STATUS_COUNTERS + 1) != 0)
    {
        return -1;
    }
    let (mut cost, mut extra) = (mp_cost(rec, cmd), extra);
    if r::is_monster_slot(slot) || b.globals.script_switches[4] {
        cost = 0;
        extra = 0;
    }
    if extra.wrapping_add(cost) <= rec.i32_at(r::MP) { cost } else { -1 }
}

/// MsCalcMagic: whether the record can pay for its command (MP via 78c690, monsters free; the overdrive cost
/// +0x26 against its charge); keeps the costs at +0x6cc / +0x6cd for the turn's end.
pub fn can_pay(tables: &BattleTables, b: &mut Battle, record: &[u8], index: usize) -> bool {
    let slot = usize::from(record.u8_at(0));
    let ids = &record[8 + index * 0x10..12 + index * 0x10];
    let Some((cmd, _)) = command_record(tables, ids) else { return false };
    let rec = b.records.get(slot);
    let od_cost = cmd.u8_at(0x26);
    let _ = rec;
    let mp = mp_check(b, slot, &cmd, 0);
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x5c0, u8::from(od_cost != 0));
    if mp >= 0 && mp <= rec.i32_at(r::MP) && od_cost <= rec.u8_at(r::OVERDRIVE) {
        rec.set_u8(0x6cc, mp as u8);
        rec.set_u8(0x6cd, od_cost);
        return true;
    }
    false
}

/// What [`parse_targets`] made of a command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub goes_on: bool,
    /// Targets too far for it.
    pub out_of_reach: u32,
    /// The records whose motion 0x1c it asks for (7ab360).
    pub covers: Vec<u8>,
}

/// MsParseCommand: the command's targets in its reach (799690 against each target's +0x4ff) and standing
/// (or any, with +0x1a bit 6); each remembers the attacker, the record it stands for (+0x422) is to play motion 0x1c,
/// and, standing and able to act, it turns its head to the attacker (with +0x1c bit 27 it looks ahead again).
pub fn parse_targets(tables: &BattleTables, b: &mut Battle, record: &mut [u8], index: usize) -> Parsed {
    let slot = usize::from(record.u8_at(0));
    let at = index * 0x10;
    let ids: Vec<u8> = record[8 + at..12 + at].to_vec();
    let Some((cmd, _)) = command_record(tables, &ids) else {
        record.set_u32(0x10 + at, 0);
        b.globals.command_targets = 0;
        return Parsed::default();
    };
    let mut parsed = Parsed::default();
    let looks_ahead = cmd.u32_at(damage::command::FLAGS) >> 27 & 1 != 0;
    let targets = record.u32_at(0x10 + at);
    let flags = cmd.u16_at(0x1a);
    let reach = if flags & 0x200 != 0 && matches!(slot, 4 | 8 | 0xd) { 3 } else { flags >> 7 & 3 };
    let mut kept = 0u32;
    for s in 0..r::FULL_SLOTS {
        if targets >> s & 1 == 0 {
            continue;
        }
        let rec = b.records.get(s);
        if i32::from(reach) < i32::from(rec.u8_at(0x4ff) as i8) && s != slot {
            parsed.out_of_reach += 1;
            continue;
        }
        if flags >> 6 & 1 != 0 || rec.u8_at(r::DEATH_STATE) == 0 {
            kept |= 1 << s;
            let rec = b.records.get_mut(s);
            rec.set_u8(r::LAST_ATTACKER, slot as u8);
            parsed.covers.push(rec.u8_at(0x422));
            if s != slot
                && rec.u8_at(r::DEATH_STATE) == 0
                && super::script_calls::auto_command_status(rec, true, true, true)
            {
                if looks_ahead {
                    super::effects::head_target_reset(b, s);
                } else {
                    super::places::head_target(b, s, 1u32.wrapping_shl(slot as u32));
                }
            }
        }
    }
    parsed.goes_on = if cmd.u8_at(0x2b) != 0
        || cmd.u32_at(damage::command::FLAGS) & 0x200 != 0
        || cmd.u8_at(0x21) & 1 != 0
    {
        kept != 0
    } else {
        true
    };
    record.set_u32(0x10 + at, kept);
    b.globals.command_targets = kept;
    parsed
}
