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
        if let Some(rec) = table.and_then(|t| t.record(id & 0xfff)) {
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
    /// The save image (the affection 7845e0 keeps).
    pub save: &'a mut [u8],
}

fn percents_of(ctx: &Context<'_>, slot: usize) -> [u8; 4] {
    ctx.percents.get(slot).copied().unwrap_or([0; 4])
}

/// MsCalcCommand for the record's command `index`: its rank, the hit list (78ba70: +0x2b hits for each target,
/// cover), then a damage buffer on every target filled hit by hit. Returns whether it ran.
pub fn calculate(ctx: &mut Context<'_>, b: &mut Battle, record: &mut [u8], index: usize) -> bool {
    let attacker = usize::from(record.u8_at(0));
    let at = index * 0x10;
    let ids: Vec<u8> = record[8 + at..12 + at].to_vec();
    let Some((cmd, id)) = command_record(ctx.tables, &ids) else { return false };
    b.records.get_mut(attacker).set_u16(0xf5c, id as u16);
    let rank = command_rank(ctx.tables, b, record);
    b.records.get_mut(attacker).set_u8(r::TURN_MARK, rank);
    if usize::from(record.u8_at(3)) <= index {
        return false;
    }
    if cmd.u32_at(damage::command::FLAGS) & 0x100 != 0 {
        log::error!("GAP: battle draining commands (MsCalcDrainResult) are not ported");
    }
    if cmd.u32_at(damage::command::FLAGS) & 0x8000 != 0 {
        log::error!("GAP: battle random-target commands (btl_filter_by_stat in 78ba70) are not ported");
    }
    // 78ba70: hits per target, physical cover.
    let mut targets = record.u32_at(0x10 + at);
    let hits_each = cmd.u8_at(0x2b);
    let mut hits = [0u8; r::FULL_SLOTS];
    let mut total = record.i32_at(0x14 + at);
    for (s, h) in hits.iter_mut().enumerate() {
        if targets >> s & 1 != 0 {
            *h = hits_each;
            total += i32::from(hits_each);
        }
    }
    if cmd.u8_at(damage::command::CLASS) & 3 == 1 && cmd.u8_at(0x1a) & 0xc == 0 {
        let mut covered = 0u32;
        for s in 0..r::FULL_SLOTS {
            if targets >> s & 1 == 0 {
                continue;
            }
            let to = if s == attacker { s } else { cover(b, attacker, s) };
            covered |= 1 << to;
            if to != s {
                hits[to] += hits[s];
                hits[s] = 0;
                let rec = b.records.get_mut(to);
                rec.set_u8(0x6d3, attacker as u8);
                rec.set_u8(0x6d4, s as u8);
                b.records.get_mut(s).set_u8(0x6dd, 0);
            }
        }
        targets = covered;
    }
    let mut hit_targets = 0u32;
    if cmd.u32_at(damage::command::FLAGS) >> 7 & 1 != 0 {
        for s in 0..r::FULL_SLOTS {
            let rec = b.records.get(s);
            if targets >> s & 1 != 0
                && (rec.u8_at(r::STATUS_COUNTERS + 5) != 0 || rec.u8_at(0x62c) & 0x20 != 0)
            {
                log::error!("GAP: battle reflection (78ba70) is not ported");
            }
        }
    }
    for s in 0..r::FULL_SLOTS {
        if targets >> s & 1 != 0 {
            hit_targets |= 1 << s;
            b.records.get_mut(s).set_u8(r::LAST_ATTACKER, attacker as u8);
        }
    }
    b.globals.command_targets = hit_targets;
    record.set_u32(0x10 + at, hit_targets);
    record.set_i32(0x14 + at, total);
    for (target, &count) in hits.iter().enumerate() {
        if hit_targets >> target & 1 == 0 {
            continue;
        }
        let Some(buffer) = free_buffer(b.records.get_mut(target)) else { continue };
        let keep = b.records.get(target).u32_at(r::OVERKILL_OR_BASE);
        b.records.get_mut(target).set_u32(0xf60, keep);
        calculate_target(ctx, b, attacker, target, &cmd, id, buffer, count);
        let rec = b.records.get_mut(target);
        rec.set_u8(buffer + 0x14, cmd.u8_at(0x58));
        rec.set_u8(buffer + 2, attacker as u8);
        rec.set_u8(buffer + 3, index as u8);
        if cmd.u32_at(damage::command::FLAGS) & 0x200_0000 != 0 && rec.u8_at(r::FALLING) == 0 {
            let v = rec.u8_at(buffer + 4) | 1;
            rec.set_u8(buffer + 4, v);
        }
        if cmd.u8_at(0x1f) & 1 != 0 {
            rec.set_u8(buffer + 6, 1);
        }
        if cmd.u32_at(damage::command::FLAGS) & 0x200 != 0 || cmd.u8_at(0x21) & 1 != 0 {
            log::error!("GAP: battle steal / item commands (78b760, 78b920) are not ported");
        }
    }
    true
}

/// MsGetChrStatInfo: an ally covering the target (status word 2 bits 0x3000; the highest HP, doubled with
/// 0x2000).
fn cover(b: &Battle, attacker: usize, target: usize) -> usize {
    let (first, end) =
        if r::is_monster_slot(target) { (r::FIRST_MONSTER, 0x1c) } else { (0, r::PARTY_SLOTS) };
    let mut best: Option<(i32, usize)> = None;
    for s in first..end {
        let rec = b.records.get(s);
        if s == attacker || s == target || rec.u8_at(r::ACTIVE) == 0 {
            continue;
        }
        if rec.u16_at(r::STATUS2) & 0x3000 == 0 || rec.u8_at(r::DEATH_STATE) != 0 {
            continue;
        }
        log::error!("GAP: battle cover by slot {s:#x} (MsAutoCommandStatusCheck, 7845e0) is not ported");
        let mut hp = rec.i32_at(r::HP);
        if rec.u16_at(r::STATUS2) & 0x2000 != 0 {
            hp *= 2;
        }
        if best.is_none_or(|(h, _)| hp > h) {
            best = Some((hp, s));
        }
    }
    best.map_or(target, |(_, s)| s)
}

/// 789740: the target's HP / MP / CTB at the calculation, then `hits` hits after the buffer's.
#[allow(clippy::too_many_arguments)]
fn calculate_target(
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
        // 7845e0: Tidus healing a party member raises its affection (save +0x2c, a u32 each), hurting it lowers it.
        let delta: u32 = if sum < 0 { 1 } else { u32::MAX };
        if (target as u32).wrapping_sub(1) < 7 {
            let at = AFFECTION + 4 * target;
            let v = ctx.save.u32_at(at).wrapping_add(delta);
            if v < 0xfff_ffff {
                ctx.save.set_u32(at, v);
            }
        }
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
            hit_kind = 1;
            code = if attacker != target || cmd.u8_at(damage::command::CLASS) & 3 == 2 { 1 } else { 0x11 };
            missed = 1;
        } else if roll == 2 {
            // A command only for the fallen on one who has not: nothing (and no counter).
            code = 0;
            missed = 1;
            counter_check = false;
        } else {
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
            b.records.get_mut(target).set_u8(0x6dc, 1);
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

/// MsSetDamage, the HP part: the next hit of every buffer the attacker's command filled is applied (HP, then
/// the status words it carries), the falling flag follows status bit 2, and the target falls at 0 HP
/// (78c740). Returns whether hits are left.
pub fn apply_next_hit(
    b: &mut Battle,
    attacker: usize,
    index: u8,
    target: usize,
    random: &mut RngStreams,
    save: &mut [u8],
) -> bool {
    let mut left = false;
    let mut b_log = Vec::new();
    let mut reacted = false;
    for k in 0..2 {
        let buffer = BUFFERS + k * BUFFER_SIZE;
        let rec = b.records.get(target);
        if usize::from(rec.u8_at(buffer + 2)) != attacker || rec.u8_at(buffer + 3) != index {
            continue;
        }
        let (applied, total) = (rec.u8_at(buffer), rec.u8_at(buffer + 1));
        if applied < total {
            let hit = buffer + FIRST_HIT + usize::from(applied) * HIT_SIZE;
            let (hp, plain, counted) = {
                let rec = b.records.get(target);
                (rec.i32_at(hit + 0x20), rec.i32_at(hit + 0x1c), rec.u8_at(buffer + 6) != 0)
            };
            super::overdrive::on_hit(b, save, attacker, target, hp, plain, counted);
            b.records.get_mut(target).set_u8(r::LAST_ATTACKER, attacker as u8);
            let kinds = b.records.get(target).u16_at(hit + 0x18);
            let mut hp_lost = 0;
            if kinds & 1 != 0 {
                let dmg = b.records.get(target).i32_at(hit + 0x20);
                b_log.push((attacker as u8, target as u8, dmg));
                super::turn_status::change_hp(b, target, dmg);
                let rec = b.records.get_mut(target);
                let kept = rec.i32_at(0xf60) - dmg;
                rec.set_i32(0xf60, kept);
                hp_lost += dmg;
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
            let status = rec.u16_at(hit + 0x14);
            rec.set_u16(r::STATUS, status);
            for i in 0..0xd {
                let v = rec.u8_at(hit + 7 + i);
                rec.set_u8(r::STATUS_COUNTERS + i, v);
            }
            let v = rec.u16_at(hit + 0x16);
            rec.set_u16(r::STATUS2, v);
            let flags = rec.u8_at(hit + 6);
            super::turn_status::limit_flags(rec, Some(flags));
            if rec.u8_at(r::STATUS_COUNTERS + 0xa) != 0 && regen_before == 0 {
                rec.set_u8(r::TICKS, 0);
            }
            let falling = (rec.u16_at(r::STATUS) >> 2 & 1) as u8;
            rec.set_u8(r::FALLING, falling);
            let now = rec.u16_at(r::STATUS);
            if (now ^ before) & 1 != 0 {
                super::turn_status::alive_change(rec, special);
            }
            if (now ^ before) >> 2 & 1 != 0 {
                log::error!("GAP: battle petrification's change (78e150) is not ported");
            }
            if (rec.u8_at(0x617) ^ second_before) & 1 != 0 {
                log::error!("GAP: battle status word 2 bit 8's change (7891b0) is not ported");
            }
            if (now ^ before) >> 11 & 1 != 0 {
                super::turn_status::defense_ends(b, target);
            }
            let rec = b.records.get_mut(target);
            if rec.u16_at(r::ABILITY_WORDS) & 0x800 != 0 {
                log::error!("GAP: battle Auto-Med (MsAutoCureProcess) is not ported");
            }
            if hp_lost > 0 && rec.u16_at(r::ABILITY_WORDS) & 0x400 != 0 {
                log::error!("GAP: battle Auto-Potion (MsAutoPotionProcess) is not ported");
            }
            super::setup::weak_state(rec, special);
            rec.set_u8(buffer, applied + 1);
            reacted = true;
            log::trace!(
                "battle: the hit's numbers, sounds and motions (MsNumberRegist, 79eff0, 78ca20) are not shown"
            );
        }
        let rec = b.records.get(target);
        if rec.u8_at(buffer) < rec.u8_at(buffer + 1) {
            left = true;
        } else {
            if reacted {
                // The target's reaction (its action entry 3, by the attacker).
                b.records.get_mut(target).set_u8(0x6dd, 0);
                b.reactions.push((target as u8, attacker as u8, super::commands::action::COUNTER, 1));
            }
            // The buffer is done (7ac600 frees it).
            b.records.get_mut(target).set_u8(buffer + 2, 0xff);
        }
    }
    b.hit_log.extend(b_log);
    if !left {
        falls(b, attacker, target, random, save);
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
            log::error!("GAP: battle captures (FullCaptureMonster) are not ported");
        }
        let v = rec.u8_at(0xdd0);
        rec.set_u8(0xdd1, v);
        b.globals.monsters_fallen = b.globals.monsters_fallen.wrapping_add(1);
        save_add_info(b, save, attacker, 1);
        let rec = b.records.get_mut(target);
        if rec.i32_at(0xf60) < 1 {
            rec.set_u8(0xf5f, 1);
            log::trace!("battle: the overkill's number (MsNumberRegist 5) is not shown");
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
    super::commands::drop_inputs(b, target as u8);
    super::commands::drop_commands(b, target as u8);
    let rec = b.records.get_mut(target);
    if rec.u8_at(0x3f5) != 0 {
        rec.set_u8(r::ACTIVE, 0);
    }
    b.reactions.push((target as u8, attacker as u8, super::commands::action::FALLEN, 1));
    // 7990d0 (only a monster has a rewards record, +0xf88).
    if r::is_monster_slot(target) {
        super::end::monster_rewards(b, attacker, target, status2, random);
    }
    if kind == 1 {
        if status2 & 0x200 != 0 {
            log::error!("GAP: battle Auto-Life (7b2740's command 0x311f) is not ported");
        } else {
            b.records.get_mut(target).set_u8(0x5ca, 0);
            log::trace!("battle: Auto-Phoenix (MsAutoPhenixProcess) is not ported");
        }
    }
    super::overdrive::on_kill(b, save, attacker, target);
    set_death(b, target);
    super::setup::weak_state(b.records.get_mut(target), special);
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

/// MsSetDeath, the record part: a record just fallen (death state 1) whose turn is not queued shows it falls
/// (+0x436), is the last fallen; kinds 1 and 6 (+0x449) end at once (MsDeathTerminate: +0x3f4, +0x436 off
/// unless +0x3f7). The motions and the look (MsStoneProcess) are not ported.
fn set_death(b: &mut Battle, slot: usize) {
    let rec = b.records.get(slot);
    let queued = rec.u8_at(r::IN_CUE) != 0 || rec.u8_at(r::IN_COMMAND_CUE) != 0;
    let flags = rec.u8_at(0xf5e);
    let may = flags & 4 == 0 && flags & 2 == 0 && !(rec.u8_at(0x3f9) != 0 && rec.u8_at(0x508) != 0);
    if rec.u8_at(r::DEATH_STATE) != 1 || !may || queued {
        return;
    }
    b.globals.last_fallen = slot as u8;
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x436, 1);
    rec.set_u8(0x438, 0xff);
    let kind = rec.u8_at(0x449);
    if (kind == 1 && rec.u8_at(r::ESCAPED) == 0) || kind == 6 {
        if rec.u8_at(0x3f7) == 0 {
            rec.set_u8(0x436, 0);
        }
        rec.set_u8(0x3f4, 1);
    }
    // The fall motion would clear +0x436 when it ends; with no motions it ends at once.
    if kind != 1 && kind != 6 {
        b.records.get_mut(slot).set_u8(0x436, 0);
    }
    log::trace!("battle: slot {slot:#x}'s fall motion and look (MsSetDeath) are not shown");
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

/// MsCalcMagic: whether the record can pay for its command (MP via 78c690, monsters free; the overdrive cost
/// +0x26 against its charge); keeps the costs at +0x6cc / +0x6cd for the turn's end.
pub fn can_pay(tables: &BattleTables, b: &mut Battle, record: &[u8], index: usize) -> bool {
    let slot = usize::from(record.u8_at(0));
    let ids = &record[8 + index * 0x10..12 + index * 0x10];
    let Some((cmd, _)) = command_record(tables, ids) else { return false };
    let rec = b.records.get(slot);
    let od_cost = cmd.u8_at(0x26);
    // 78c690: an overdrive command needs a full charge (status word 2 bit 10 clear); +0x1c bit 0x20000 not
    // under the second status counter.
    let usable = (od_cost == 0
        || (rec.u8_at(r::OVERDRIVE_MAX) <= rec.u8_at(r::OVERDRIVE) && rec.u16_at(r::STATUS2) & 0x400 == 0))
        && (cmd.u32_at(damage::command::FLAGS) & 0x2_0000 == 0 || rec.u8_at(r::STATUS_COUNTERS + 1) == 0);
    let mp = if !usable {
        -1
    } else {
        let cost = if r::is_monster_slot(slot) { 0 } else { mp_cost(rec, &cmd) };
        if cost <= rec.i32_at(r::MP) { cost } else { -1 }
    };
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x5c0, u8::from(od_cost != 0));
    if mp >= 0 && mp <= rec.i32_at(r::MP) && od_cost <= rec.u8_at(r::OVERDRIVE) {
        rec.set_u8(0x6cc, mp as u8);
        rec.set_u8(0x6cd, od_cost);
        return true;
    }
    false
}

/// MsParseCommand: the command's targets in its reach (799690 against each target's +0x4ff) and standing
/// (or any, with +0x1a bit 6); each remembers the attacker. Returns whether the command goes on.
pub fn parse_targets(tables: &BattleTables, b: &mut Battle, record: &mut [u8], index: usize) -> bool {
    let slot = usize::from(record.u8_at(0));
    let at = index * 0x10;
    let ids: Vec<u8> = record[8 + at..12 + at].to_vec();
    let Some((cmd, _)) = command_record(tables, &ids) else {
        record.set_u32(0x10 + at, 0);
        b.globals.command_targets = 0;
        return false;
    };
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
            continue;
        }
        if flags >> 6 & 1 != 0 || rec.u8_at(r::DEATH_STATE) == 0 {
            kept |= 1 << s;
            b.records.get_mut(s).set_u8(r::LAST_ATTACKER, slot as u8);
        }
    }
    let goes_on = if cmd.u8_at(0x2b) != 0
        || cmd.u32_at(damage::command::FLAGS) & 0x200 != 0
        || cmd.u8_at(0x21) & 1 != 0
    {
        kept != 0
    } else {
        true
    };
    record.set_u32(0x10 + at, kept);
    b.globals.command_targets = kept;
    goes_on
}
