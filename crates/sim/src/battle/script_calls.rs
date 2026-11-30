//! More of the battle natives (group 7): the record bytes and switches the scripts set and read, the target
//! sets, the reels' command table, the move splines, the item and stat counters and the look counters, with
//! the helpers they share (MsGetChrInfo's users, 78cd30, 7a9fc0, MsCheckStartEffect, 7acc90, 7ac940).

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::{NativeCall, Value};

use super::Battle;
use super::natives::{call, has_record, own_slot, select, select_first};
use super::places::{self, Vec4};
use super::records::{self as r, Fields};

/// The slots a target expression names for the worker's record (btl_select_chrs(slot, target, 0, 1)).
fn targets(b: &Battle, slot: u8, target: i32) -> u32 {
    select(b, slot, target, false, true)
}

fn int(v: i32) -> Value {
    Value::Int(v)
}

/// The worker's record's slot as the original's signed byte test (`*slot != -1`) takes it.
fn own(b: &Battle, c: &NativeCall<'_>) -> Option<u8> {
    let s = own_slot(b, c);
    (s != 0xff).then_some(s)
}

/// btl_set_targets (796430): the record's targets (+0xdc0); how many.
pub fn set_targets(b: &mut Battle, slot: u8, m: u32) -> i32 {
    if !has_record(usize::from(slot)) {
        return 0;
    }
    b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, m);
    (m & 0x7fff_ffff).count_ones() as i32
}

/// MsCheckStartEffect (7a92c0)(slot, targets): how many of the targets are away from their places (+0x508, not
/// the record itself) or falling (+0x436); each notes the record as the one waiting (DAT ca08, ca09 0xff).
pub fn check_start_effect(b: &mut Battle, slot: u8, m: u32) -> i32 {
    let mut n = 0;
    for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
        let rec = b.records.get(s);
        if (usize::from(slot) != s && rec.u8_at(0x508) != 0) || rec.u8_at(0x436) != 0 {
            b.globals.waiting_slot = slot;
            b.globals.waiting_motion = 0xff;
            n += 1;
        }
    }
    n
}

/// 7a9fc0(slot, kind): how far the record's place is from its targets' `kind` (MsGetTargetInfo), less both
/// widths; 0 when its targets are none or itself (796d70).
pub fn reach_distance(b: &Battle, slot: usize, kind: u32) -> f32 {
    let here = places::chr_place(b, slot);
    if !places::targets_apart(b, slot) {
        return 0.0;
    }
    let (there, width, _) = places::target_info(b, slot, kind);
    let len = places::length(places::sub(here, there));
    (f64::from(len) - (f64::from(places::width(b, slot)) + f64::from(width))) as f32
}

/// 78cd30(slot, command, what): a value of a command's record for the record: 0 its +0x28 (a record's own
/// +0x5c1 when the command has +0x1c bit 0x40000), 1 +0x20 & 3, 2–4 +0x23's bits 0–2, 5–9 bits 4–0 of +0x2d
/// (with the record's +0x5d9 for those commands), 10 the target kind (+0x1a bits 2–3); 0 for others or an id
/// with no record.
pub fn command_value(b: &Battle, slot: usize, id: u32, what: i32) -> i32 {
    let Some(cmd) = super::party::any_command(b, id) else { return 0 };
    let rec = b.records.get(slot);
    let (first, bits) = if cmd.u32_at(0x1c) & 0x40000 == 0 {
        (cmd.u8_at(0x28), cmd.u8_at(0x2d))
    } else {
        (rec.u8_at(0x5c1), rec.u8_at(0x5d9) | cmd.u8_at(0x2d))
    };
    let bits = i32::from(bits);
    match what {
        0 => i32::from(first),
        1 => i32::from(cmd.u16_at(0x20) & 3),
        2 => i32::from(cmd.u8_at(0x23) & 1),
        3 => i32::from(cmd.u8_at(0x23) & 2),
        4 => i32::from(cmd.u8_at(0x23) & 4),
        5..=9 => bits >> (9 - what) & 1,
        10 => i32::from(cmd.u16_at(0x1a) >> 2 & 3),
        _ => 0,
    }
}

/// The record's last attacker's current command (MsGetChrCommand of the attacker's own slot, +0xc), whose
/// chosen command ids lie at +8 + n · 0x10.
fn attacker_command(b: &Battle, slot: usize) -> (u8, super::commands::CommandRecord) {
    let attacker = b.records.get(slot).u8_at(r::LAST_ATTACKER);
    let arec = b.records.get(usize::from(attacker));
    let own_slot = arec.u8_at(0xc);
    (attacker, super::commands::chr_command(b, own_slot))
}

/// 7acc90(slot): while an action request runs, the command id the record's last attacker chose (MsGetCommand
/// over its two ids); for the reels' commands 0x3074–0x3077 the reel result's command (DAT be80 + n · 4, +2)
/// when it has one. 0 outside a request.
pub fn attacker_command_id(b: &Battle, slot: usize) -> u32 {
    if b.commands.action_kind.is_none() {
        return 0;
    }
    let (_, cmd) = attacker_command(b, slot);
    let n = usize::from(cmd[2]);
    let Some(tables) = b.tables.as_ref() else { return 0 };
    let id = super::hits::command_record(tables, &cmd[8 + n * 0x10..0xc + n * 0x10]).map_or(0, |(_, id)| id);
    match id {
        0x3074..=0x3077 => {
            let entry = b.globals.reel_results[(id - 0x3074) as usize];
            match u16::from_le_bytes([entry[2], entry[3]]) {
                0 => id,
                v => u32::from(v),
            }
        }
        _ => id,
    }
}

/// 7ac940(slot, id, targets): while an action request runs, the record's last attacker's current command (in
/// the cue, MsActChangeCommand; none outside it) takes `id` as its chosen command (its second id 0xff) and the
/// targets, unless the attacker's cue kind (+0xdf0) is 3.
pub fn change_attacker_command(b: &mut Battle, slot: usize, id: u16, m: u32) {
    if b.commands.action_kind.is_none() {
        return;
    }
    let attacker = usize::from(b.records.get(slot).u8_at(r::LAST_ATTACKER));
    let arec = b.records.get(attacker);
    if arec.u8_at(0xdf0) == 3 {
        return;
    }
    let own_slot = usize::from(arec.u8_at(0xc));
    let at = b.records.get(own_slot).u8_at(r::COMMAND_INDEX);
    let Some(cmd) = b.commands.cue.get_mut(usize::from(at)) else { return };
    let n = usize::from(cmd[2]);
    cmd.set_u16(8 + n * 0x10, id);
    cmd.set_u16(10 + n * 0x10, 0xff);
    cmd.set_u32((n + 1) * 0x10, m);
}

/// MsMoveSplineRegist (7ab0b0)(spline, slot, kind, point): a point added to one of the three move splines (32
/// at most): the given one, else the move point of `kind` for the record (7a9ac0) written there.
pub fn spline_add(b: &mut Battle, spline: usize, slot: usize, kind: u8, point: Option<Vec4>) {
    if spline >= 3 || b.globals.spline_counts[spline] >= 0x20 {
        return;
    }
    b.globals.spline_counts[spline] += 1;
    let n = b.globals.spline_counts[spline] as usize;
    if let Some(p) = point {
        b.globals.splines[spline][n] = p;
    }
    // 7a9ac0 writes no point for kinds 0, 7 and 0x10.
    if !matches!(kind & 0x7f, 0 | 7 | 0x10) {
        let (p, _) = places::move_point(b, slot, kind);
        b.globals.splines[spline][n] = p;
    }
}

/// 7ab010(spline, slot, frames, speed, turn): the record moves along a spline (move kind 7, +0x454 the spline,
/// +0x45a its frames, +0x46c its speed (0 with its facing fixed, +0x41b), +0x42a its turn) from its facing as
/// it is (+0x490); the spline's count goes to its head (+0 of its points).
pub fn spline_move(b: &mut Battle, spline: usize, slot: usize, frames: u16, speed: f32, turn: u8) {
    if spline >= 3 || b.globals.spline_counts[spline] < 1 {
        return;
    }
    let count = b.globals.spline_counts[spline];
    b.globals.splines[spline][0][0] = f32::from_bits(count as u32);
    let facing = places::facing(b, slot);
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x415, 7);
    rec.set_u8(0x417, 0);
    rec.set_u16(0x452, 0);
    rec.set_u16(0x45a, frames);
    rec.set_u16(0x454, spline as u16);
    let speed = if rec.u8_at(0x41b) != 0 { 0.0 } else { speed };
    rec.set_u8(0x42a, turn);
    rec.set_f32(0x46c, speed);
    if let Some(f) = facing {
        rec.set_f32(0x490, f);
    }
}

/// 7c25e0(a, b, wb, wa): the point between `a` and `b`, `b` weighted by `wb` and `a` by `wa` (over their sum);
/// w is a's. Each value the original stores is single.
fn weighted(a: Vec4, b: Vec4, wb: f32, wa: f32) -> Vec4 {
    let d = |x: f32| f64::from(x);
    let k = (1.0 / d((d(wa) + d(wb)) as f32)) as f32;
    let e = [(d(b[0]) * d(wb)) as f32, (d(b[1]) * d(wb)) as f32, (d(wb) * d(b[2])) as f32];
    [
        (d(k) * (d(e[0]) + d(a[0]) * d(wa))) as f32,
        ((d(e[1]) + d(a[1]) * d(wa)) * d(k)) as f32,
        (d(k) * (d(e[2]) + d(wa) * d(a[2]))) as f32,
        a[3],
    ]
}

/// MsGetMoveTargetPos (7c45e0)(a, b, len): the vector from `b` to `a` cut to `len` (none when they meet); w is
/// a's.
fn toward(a: Vec4, b: Vec4, len: f32) -> Vec4 {
    let d = |x: f32| f64::from(x);
    let v = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let (y2, z2) = ((d(v[1]) * d(v[1])) as f32, (d(v[2]) * d(v[2])) as f32);
    let sq = (d((d(z2) + d(y2)) as f32) + d(v[0]) * d(v[0])) as f32;
    let k = if sq.abs() == 0.0 { 0.0 } else { (1.0 / d(sq).sqrt()) as f32 };
    [
        (d(len) * d(k) * d(v[0])) as f32,
        (d(v[1]) * d(k) * d(len)) as f32,
        (d(len) * d(k) * d(v[2])) as f32,
        a[3],
    ]
}

/// 7b78c0(slot): the ball spline (spline 2) from the ball's start (+0x390): +0x420 2 / 3, the ball comes back
/// to its thrower's (+0x14) hand (option point 0xb) in a rising arc of 7 points (3 once 8 frames or fewer are
/// left); 0 / 1, it flies to the thrower's first target (where it will be, 7a9ac0 0xc, plus the targets' option
/// point 0x10; on a miss, result 1, it stops short by the move's distance and drops to the target's ground) or,
/// thrown at the thrower itself with +0x420 0, 40 ahead of it at its ground, in a falling arc of 7 points.
pub(super) fn ball_spline(b: &mut Battle, slot: usize) {
    let lead = usize::from(b.records.get(slot).u8_at(0x14));
    b.globals.spline_counts[2] = 0;
    let lead_targets = b.records.get(lead).u32_at(r::TARGETS);
    let first = (0..r::FULL_SLOTS).find(|&t| lead_targets >> t & 1 != 0);
    let result = first.map_or(0, |t| super::hits::damage_result(b, lead, t).0);
    let rec = b.records.get(slot);
    let start = [rec.f32_at(0x390), rec.f32_at(0x394), rec.f32_at(0x398), rec.f32_at(0x39c)];
    let state = rec.u8_at(0x420);
    let add = |b: &mut Battle, p: Vec4| spline_add(b, 2, 0, 0, Some(p));
    match state {
        0 | 1 => {}
        2 | 3 => {
            add(b, start);
            add(b, start);
            let hand =
                if b.bodies.get(lead).is_some() { places::option_point(b, lead, 0xb) } else { [0.0; 4] };
            let frames = b.records.get(slot).u16_at(0x45a);
            let mut step = 1.1f32;
            let mut rise = (-1 - i32::from(frames / 3)) as f32;
            let fall = (f64::from(-rise) * 0.25) as f32;
            let (mut t, mut lift) = (0.0f32, 0.0f32);
            for _ in 0..7 {
                t += step;
                lift += rise;
                rise += fall;
                let rest = 10.0 - t;
                let mut p = weighted(start, hand, t, rest);
                p[1] += lift;
                add(b, p);
                step = (f64::from(step) - 0.001) as f32;
            }
            add(b, hand);
            add(b, hand);
            let rec = b.records.get_mut(slot);
            if i32::from(rec.u16_at(0x45a)) - i32::from(rec.u16_at(0x452)) < 8 {
                rec.set_u8(0x420, 3);
            }
            return;
        }
        _ => return,
    }
    let special = b.special();
    let mut ground_of = None;
    let mut target;
    if first == Some(lead) && state == 0 {
        target = places::chr_place(b, lead);
        let facing = places::facing(b, lead).unwrap_or(0.0);
        target = places::add(target, places::from_polar(None, facing, 0.0, 40.0));
        if !special {
            ground_of = Some(lead);
        }
    } else {
        let (p, short) = places::move_point(b, slot, 0xc);
        target = places::add(p, b.globals.ball_target);
        if result == 1 {
            target = places::add(target, toward(start, target, short));
            if !special {
                ground_of = Some(first.unwrap_or(0xff));
            }
        }
    }
    if let Some(g) = ground_of {
        target[1] = match b.bodies.get(g) {
            Some(body) if has_record(g) => body.chr.f32(crate::chr::GROUND),
            _ => 0.0,
        };
    }
    add(b, start);
    add(b, start);
    let mut step = 1.3f32;
    let mut t = 0.0f32;
    for k in (1..=7).rev() {
        t += step;
        let rest = 10.0 - t;
        let mut p = weighted(start, target, t, rest);
        let y = p[1];
        p[1] = ((f64::from(start[1] - y) * f64::from(k as f32)) * 0.03125 + f64::from(y)) as f32;
        add(b, p);
        step = (f64::from(step) - 0.001) as f32;
    }
    add(b, target);
    add(b, target);
}

/// The item counts of the inventory (save +0x3ecc ids, +0x40cc counts).
fn item_slot(save: &[u8], id: u32) -> Option<usize> {
    use crate::items::offset;
    (0..crate::items::ITEM_SLOTS).find(|&i| {
        u32::from(save.u16_at(offset::ITEM_IDS + i * 2)) == id && save.u8_at(offset::ITEM_COUNTS + i) != 0
    })
}

/// 7904b0(id): how many of an item the party holds (less the one the command running takes, DAT c948; never
/// below 0).
fn item_count(b: &Battle, save: &[u8], id: u32) -> i32 {
    let Some(i) = item_slot(save, id) else { return 0 };
    let mut n = i32::from(save.u8_at(crate::items::offset::ITEM_COUNTS + i));
    if id == u32::from(b.globals.item_in_use) {
        n -= 1;
    }
    n.max(0)
}

/// 7a8ad0(n, chance): whether a roll passes: always with a negative chance; with no forced number (DAT
/// 1136410) or `n` 0, a roll of stream 0x12 below the chance; else whether `n` is the forced number.
fn roll_passes(b: &mut Battle, n: u32, chance: i32) -> bool {
    if chance < 0 {
        return true;
    }
    if n == 0 || b.globals.forced_roll == 0 {
        let roll = b.random.next(0x12);
        return ((roll & 0xff) as i32) < chance;
    }
    n == b.globals.forced_roll
}

/// 7a8b40(slot, id, side): the record's targets for a command (799790 over its reach); none when it cannot pay
/// (78c690).
fn command_targets(b: &mut Battle, slot: u8, id: u32, side: i32) -> u32 {
    let m = super::party::reach_targets(b, slot, id, side);
    b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, m);
    let Some(cmd) = super::party::any_command(b, id) else { return 0 };
    if super::hits::mp_check(b, usize::from(slot), &cmd, 0) < 0 { 0 } else { m }
}

/// 7a8f60(slot, id, target, stat, _, mode): of the target's slots those the stat filter keeps (stream 4, one
/// picked), widened to the command's own target kind (MsGetSameTarget), as the record's targets; the one
/// picked.
fn filtered_targets(
    b: &mut Battle,
    save: &[u8],
    slot: u8,
    id: u32,
    target: i32,
    stat: i32,
    mode: u32,
) -> i32 {
    let all = targets(b, slot, target);
    let mut random = std::mem::take(&mut b.random);
    let (kept, picked) = super::natives::filter_by_stat(
        b,
        slot,
        target,
        stat,
        4,
        mode,
        false,
        true,
        Some(&mut random),
        Some(save),
    );
    b.random = random;
    let m = same_target(b, slot, all, kept, id);
    set_targets(b, slot, m);
    i32::from(picked)
}

/// MsGetSameTarget (799a10)(slot, all, kept, id): by the command's target kind (+0x1a bits 2–3): 1 the kept
/// slots and those of `all` in the first kept one's group, 2 all of them, 3 the record itself, else the kept.
fn same_target(b: &Battle, slot: u8, all: u32, kept: u32, id: u32) -> u32 {
    let Some(cmd) = super::party::any_command(b, id) else { return kept };
    match cmd.u16_at(0x1a) >> 2 & 3 {
        1 => {
            let group =
                (0..r::FULL_SLOTS).find(|&s| kept >> s & 1 != 0).map(|s| super::party::chr_group(b, s));
            (0..r::FULL_SLOTS)
                .filter(|&s| all >> s & 1 != 0 && Some(super::party::chr_group(b, s)) == group)
                .fold(kept, |m, s| m | 1 << s)
        }
        2 => all,
        3 => 1 << (slot & 0x1f),
        _ => kept,
    }
}

/// The angle in degrees of a turn (MsNearRag from 0, × 180 / π as the original's doubles).
fn degrees(a: f32) -> f32 {
    let a = super::natives::near_angle(0.0, a);
    ((f64::from(a) * 180.0) / 3.141_592_741_012_573_2) as f32
}

/// __ftol2.
fn ftol(v: f64) -> i32 {
    v.trunc() as i64 as i32
}

/// 70ca / MsRegSEplay2 (7a0140)(slot, sound): a battle sound that may repeat; its id with bit 31 (0 for none).
pub(super) fn reg_sound_again(b: &mut Battle, sound: u32) -> u32 {
    if sound == 0 {
        return 0;
    }
    super::natives::gap_once(b, "sounds (7a0a30: SndSepPlay and the 3D sound list) are not played");
    sound | 0x8000_0000
}

/// Register these natives.
pub fn register(n: &mut Natives<Battle>) {
    register_more(n);
    // 7004(rate): the facing turn's rate MsCalcChrDir reads (DAT bde4, 0.5 at the start).
    n.register(
        0x7004,
        call(|b, c| {
            b.globals.chr_dir_rate = c.stack.pop_float();
            int(0)
        }),
    );
    // 7011(on): the battle's effect switch (DAT a8fc; MsEffectStart and MsEffectFree keep it).
    n.register(
        0x7011,
        call(|b, c| {
            b.globals.effect_switch = (c.stack.pop_int() & 1) as u8;
            int(0)
        }),
    );
    // 7013(speed): the worker's body's speed (chr +0x154, 82b840).
    n.register(
        0x7013,
        call(|b, c| {
            let v = c.stack.pop_float();
            if let Some(s) = own(b, c)
                && let Some(body) = b.bodies.get_mut(usize::from(s))
            {
                body.chr.set_f32(0x154, v);
            }
            int(0)
        }),
    );
    // 7017(n, thread): a look of the worker's body's own ET data (MsSetChrEffect kind 7), counted at +0xe12.
    n.register(
        0x7017,
        call(|b, c| {
            let thread = c.stack.pop_int() as u32;
            let effect = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            if super::display::chr_effect(b, slot, effect, 7, thread) != 0 {
                let rec = b.records.get_mut(usize::from(slot));
                rec.set_u8(0xe12, rec.u8_at(0xe12).wrapping_add(1));
            }
            int(0)
        }),
    );
    // 7019: the command the worker's last attacker chose (7acc90); 0 without a record.
    n.register(
        0x7019,
        call(|b, c| match own(b, c) {
            None => int(0),
            Some(s) => int(attacker_command_id(b, usize::from(s)) as i32),
        }),
    );
    // 701a(command, what): a value of the command for the worker's record (78cd30).
    n.register(
        0x701A,
        call(|b, c| {
            let what = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            int(command_value(b, usize::from(slot), id, what))
        }),
    );
    // 701b(target, command): the worker's last attacker's command becomes `command` on the target (7ac940).
    n.register(
        0x701B,
        call(|b, c| {
            let id = c.stack.pop_int() as u16;
            let target = c.stack.pop_int();
            if let Some(s) = own(b, c) {
                let m = targets(b, s, target);
                change_attacker_command(b, usize::from(s), id, m);
            }
            int(0)
        }),
    );
    // 701c(v) / 701f(v): the worker's record's +0x420 / +0x3f1.
    n.register(
        0x701C,
        call(|b, c| {
            let v = c.stack.pop_int() as u8;
            if let Some(s) = own(b, c) {
                b.records.get_mut(usize::from(s)).set_u8(0x420, v);
            }
            int(0)
        }),
    );
    n.register(
        0x701F,
        call(|b, c| {
            let v = c.stack.pop_int() as u8;
            if let Some(s) = own(b, c) {
                b.records.get_mut(usize::from(s)).set_u8(0x3f1, v);
            }
            int(0)
        }),
    );
    // 7020: how many of the worker's targets keep its effect waiting (MsCheckStartEffect).
    n.register(
        0x7020,
        call(|b, c| match own(b, c) {
            None => int(0),
            Some(s) => {
                let m = b.records.get(usize::from(s)).u32_at(r::TARGETS);
                int(check_start_effect(b, s, m))
            }
        }),
    );
    // 7023(target): the slots' mean distance to their targets less the widths (7a9fc0 kind 1), whole.
    n.register(
        0x7023,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            let (mut sum, mut count) = (0.0f32, 0);
            for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                sum = (f64::from(reach_distance(b, s, 1)) + f64::from(sum)) as f32;
                count += 1;
            }
            let v = if count > 0 { f64::from(sum) / f64::from(count) } else { f64::from(sum) };
            int(ftol(v))
        }),
    );
    // 7025(target, stat, _, mode): the worker's targets by the stat filter (stream 4); the one picked.
    n.register(
        0x7025,
        call(|b, c| {
            let mode = c.stack.pop_int() as u32;
            let _unused = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let mut random = std::mem::take(&mut b.random);
            let save = &c.memory.global[0][..];
            let (m, picked) = super::natives::filter_by_stat(
                b,
                slot,
                target,
                stat,
                4,
                mode,
                false,
                true,
                Some(&mut random),
                Some(save),
            );
            b.random = random;
            set_targets(b, slot, m);
            int(i32::from(picked))
        }),
    );
    // 7035: the battle's end result (DAT c9f1).
    n.register(0x7035, call(|b, _| int(i32::from(b.globals.end_result))));
    // 7039: the worker's record's fall ends (MsDeathTerminate) and the move-away state clears (7a8f20).
    n.register(
        0x7039,
        call(|b, c| {
            if let Some(s) = own(b, c) {
                super::hits::death_terminate(b, usize::from(s));
            }
            b.globals.away_state = [0; 10];
            int(0)
        }),
    );
    // 703a(n): the worker's record's +0x3fc (n rounded as a float to a whole number).
    n.register(
        0x703A,
        call(|b, c| {
            let v = c.stack.pop_int();
            if let Some(s) = own(b, c) {
                let k = (v as f32).round_ties_even() as i32 as u16;
                b.records.get_mut(usize::from(s)).set_u16(0x3fc, k);
            }
            int(0)
        }),
    );
    // 7045(target): the first slot's distance to its targets (7a9fc0 kind 0xc) ÷ 2.5, whole.
    n.register(
        0x7045,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            let d = reach_distance(b, first as u8 as usize, 0xc);
            int(ftol(f64::from((f64::from(d) / 2.5) as f32)))
        }),
    );
    // 7046(spline): a move spline starts over (MsMoveSplineSet).
    n.register(
        0x7046,
        call(|b, c| {
            let spline = c.stack.pop_int() as u32 as usize;
            if spline < 3 {
                b.globals.spline_counts[spline] = 0;
            }
            int(0)
        }),
    );
    // 7047(spline, kind): the move point of `kind` for the worker's record added to the spline.
    n.register(
        0x7047,
        call(|b, c| {
            let kind = c.stack.pop_int() as u8;
            let spline = c.stack.pop_int() as u32 as usize;
            let slot = own_slot(b, c);
            spline_add(b, spline, usize::from(slot), kind, None);
            int(0)
        }),
    );
    // 7048(spline, x, y, z): a point added to the spline (with slot 0's move point of kind 0 written over it, as
    // MsMoveSplineRegist does).
    n.register(
        0x7048,
        call(|b, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            let spline = c.stack.pop_int() as u32 as usize;
            spline_add(b, spline, 0, 0, Some([x, y, z, 0.0]));
            int(0)
        }),
    );
    // 7049(spline, frames, speed, turn): the worker's record moves along the spline (7ab010).
    n.register(
        0x7049,
        call(|b, c| {
            let turn = c.stack.pop_int() as u8;
            let speed = c.stack.pop_float();
            let frames = c.stack.pop_int() as u16;
            let spline = c.stack.pop_int() as u32 as usize;
            let slot = own_slot(b, c);
            spline_move(b, spline, usize::from(slot), frames, speed, turn);
            int(0)
        }),
    );
    // 704d: nothing.
    n.register(0x704D, call(|_, _| int(0)));
    // 704e(look): the worker's record's fall looks (+0x3f5, +0x3f6).
    n.register(
        0x704E,
        call(|b, c| {
            let v = c.stack.pop_int() as u8;
            if let Some(s) = own(b, c) {
                let rec = b.records.get_mut(usize::from(s));
                rec.set_u8(0x3f5, v);
                rec.set_u8(0x3f6, v);
            }
            int(0)
        }),
    );
    // 704f(target, v): +0xddd of every slot the target names.
    n.register(
        0x704F,
        call(|b, c| {
            let v = c.stack.pop_int() as u8;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                b.records.get_mut(s).set_u8(0xddd, v);
            }
            int(0)
        }),
    );
    // 7051 / 7063: wait while the worker's record's normal (+0xe12) / hit (+0xe13) looks play.
    n.register(
        0x7051,
        Native { init: None, wait: Some(|b, c| look_wait(b, own_slot(b, c), 0xe12)), result: None },
    );
    n.register(
        0x7063,
        Native { init: None, wait: Some(|b, c| look_wait(b, own_slot(b, c), 0xe13)), result: None },
    );
    // 7053(lower): 7a9150 with only the lowering popped here (the rest of its arguments come from the stack
    // below, as 7052's timed move takes them).
    n.register(
        0x7053,
        call(|b, c| {
            let lower = c.stack.pop_float();
            super::natives::timed_move_with(b, c, lower);
            int(0)
        }),
    );
    // 705a(target, command) / 7117(target, command): an action script names the command (7ac9c0; 7117 first
    // stands the record back up with +0x3f9, 7aa100); 1.
    n.register(
        0x705A,
        call(|b, c| {
            let id = c.stack.pop_int() as u16;
            let target = c.stack.pop_int();
            let Some(s) = own(b, c) else { return int(0) };
            let m = targets(b, s, target);
            super::commands::script_command_with(b, s, id, m, true, -1);
            int(1)
        }),
    );
    n.register(
        0x7117,
        call(|b, c| {
            let id = c.stack.pop_int() as u16;
            let target = c.stack.pop_int();
            let Some(s) = own(b, c) else { return int(0) };
            if b.records.get(usize::from(s)).u8_at(0x3f9) != 0 {
                super::moves::place_check(b, usize::from(s));
            }
            let m = targets(b, s, target);
            super::commands::script_command_with(b, s, id, m, true, 0x40);
            int(1)
        }),
    );
    // 705b(target): the first slot's camera width (794a70); 705c(target): its camera height (chr +0x4f4 ×
    // +0x3a4).
    n.register(
        0x705B,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first < 0 {
                return Value::Float(0.0);
            }
            Value::Float(places::chr_info(b, first as usize, 0xb, 0, 0.0).0[0])
        }),
    );
    n.register(
        0x705C,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first < 0 {
                return Value::Float(0.0);
            }
            let s = first as usize;
            match b.bodies.get(s) {
                Some(body) => Value::Float(body.chr.f32(0x4f4) * b.records.get(s).f32_at(0x3a4)),
                None => Value::Float(0.0),
            }
        }),
    );
    // 705f(v) / 70b1(v): debug prints.
    n.register(
        0x705F,
        call(|b, c| {
            let v = c.stack.pop_float();
            log::debug!("battle script ***** {v} : c{:02} *****", own_slot(b, c));
            int(0)
        }),
    );
    n.register(
        0x70B1,
        call(|b, c| {
            let v = c.stack.pop_int();
            log::debug!("battle script ##### {v} : {v:x} : c{:02} #####", own_slot(b, c));
            int(0)
        }),
    );
    // 7061: the worker's record's status looks end (79f110).
    n.register(
        0x7061,
        call(|b, c| {
            if let Some(s) = own(b, c) {
                super::display::clear_status_looks(b, usize::from(s));
            }
            int(0)
        }),
    );
    // 7062(n, thread): the worker's body's own hit look (MsSetHitEffect); whether it started.
    n.register(
        0x7062,
        call(|b, c| {
            let thread = c.stack.pop_int() as u32;
            let effect = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            int(i32::from(super::display::hit_effect(b, slot, effect, thread)))
        }),
    );
    // 7069(target, stat, _, mode): of the target's slots for slot 0, the one the stat filter picks (stream 7).
    n.register(
        0x7069,
        call(|b, c| {
            let mode = c.stack.pop_int() as u32;
            let _unused = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let mut random = std::mem::take(&mut b.random);
            let save = &c.memory.global[0][..];
            let (_, picked) = super::natives::filter_by_stat(
                b,
                0,
                target,
                stat,
                7,
                mode,
                false,
                true,
                Some(&mut random),
                Some(save),
            );
            b.random = random;
            int(i32::from(picked))
        }),
    );
    // 706a(target): 0 when the first slot targets itself alone, else −1.
    n.register(
        0x706A,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 && 1u32 << (first & 0x1f) == b.records.get(first as usize).u32_at(r::TARGETS) {
                return int(0);
            }
            int(-1)
        }),
    );
    // 706b(target, part, hidden): a part of the first slot's model hidden or shown (Ch_ModelSetHide).
    n.register(
        0x706B,
        call(|b, c| {
            let hidden = c.stack.pop_int() & 1;
            let part = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 {
                model_set_hide(b, first as usize, part, hidden);
            }
            int(0)
        }),
    );
    // 7077(target, kind): the first slot's distance to the move point (7a9a40) ÷ 20 + 4, at most 20, whole.
    n.register(
        0x7077,
        call(|b, c| {
            let kind = c.stack.pop_int() as u8;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            let mut d = 0.0f32;
            if first != 0xff {
                d = super::natives::move_point_distance(b, first as u8 as usize, kind);
            }
            let v = (f64::from(d) / 20.0 + 4.0) as f32;
            int(ftol(f64::from(if v > 20.0 { 20.0 } else { v })))
        }),
    );
    // 7078(target, command, what): 78cd30 for the first slot.
    n.register(
        0x7078,
        call(|b, c| {
            let what = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            int(command_value(b, first as u8 as usize, id, what))
        }),
    );
    // 707c: wait while the worker's record's (or, for one not a lead, +0x11, its lead's +0x14) shout plays
    // (+0xf2c) or is still to (+0xf2e).
    n.register(
        0x707C,
        Native {
            init: None,
            wait: Some(|b, c| {
                let Some(s) = own(b, c) else { return 5 };
                let mut rec = b.records.get(usize::from(s));
                if rec.u8_at(0x11) == 0 {
                    rec = b.records.get(usize::from(rec.u8_at(0x14)));
                }
                if rec.u8_at(0xf2c) != 0 {
                    return 5;
                }
                if rec.u8_at(0xf2e) != 0 { 0 } else { 5 }
            }),
            result: None,
        },
    );
    // 707d(which, on): a battle switch (DAT a8f8..a923): 0 every item at 99 (7849d0), 10 every character's
    // overdrive full and gil at most (784ae0, 7849c0), 0xb a slot's equipment made over (7abbd0, 7ab910), 0x15
    // every command learned (MsDebugFullCommand), 0x16 the party joined (784b60), 0x19 a byte; the rest on/off.
    // Returns `on`.
    n.register(
        0x707D,
        call(|b, c| {
            let v = c.stack.pop_int();
            let on = v & 1 != 0;
            let which = c.stack.pop_int();
            match which {
                0 => full_items(b, &mut c.memory.global[0]),
                1 | 3..=9 | 0xc..=0x14 | 0x17 | 0x18 => b.globals.script_switches[which as usize] = on,
                2 => {
                    b.globals.script_switches[2] = on;
                    b.globals.script_switches[1] = on;
                }
                10 => {
                    // 784ae0: every save record's +0x3b 0x62; 7849c0: the gil at most.
                    let save = &mut c.memory.global[0];
                    for k in 0..0x12 {
                        save.set_u8(0x55cc + k * 0x94 + 0x3b, 0x62);
                    }
                    save.set_u32(crate::items::offset::GIL, 999_999_999);
                }
                // 0xb: the first character's weapon (save +0x55cc + 0x2d) copied into every free equipment slot
                // (7ab910: in use +2, +6 0xff).
                0xb => {
                    use crate::items::{EQUIPMENT_SIZE, offset};
                    let save = &mut c.memory.global[0];
                    let id = usize::from(save.u8_at(0x55cc + 0x2d));
                    if id != 0xff {
                        let number = if id > 199 { 0 } else { id };
                        let at = offset::EQUIPMENT + number * EQUIPMENT_SIZE;
                        let mut e = [0u8; EQUIPMENT_SIZE];
                        e.copy_from_slice(&save[at..at + EQUIPMENT_SIZE]);
                        for k in 0..crate::items::EQUIPMENT_SLOTS {
                            let slot = offset::EQUIPMENT + k * EQUIPMENT_SIZE;
                            if save.u8_at(slot + 2) == 0 {
                                save[slot..slot + EQUIPMENT_SIZE].copy_from_slice(&e);
                                save.set_u8(slot + 2, 1);
                                save.set_u8(slot + 6, 0xff);
                            }
                        }
                    }
                }
                // MsDebugFullCommand: every save record but 7 (0–0x11) learns ply_save record 0x12's six command
                // words (0x13's for the aeons), the shared words their first 0x83 bits; then each record's
                // commands are set up again (MsSetRamChrAbility; the battle runs).
                0x15 => match b.tables.clone() {
                    Some(tables) => {
                        let save = &mut c.memory.global[0];
                        for k in (0..0x12usize).filter(|&k| k != 7) {
                            let full = super::kernel_record(&tables.ply_save, 0x12 + u32::from(k > 7))
                                .map(|r| r.bytes.to_vec())
                                .unwrap_or_default();
                            let at = super::setup::save::RECORDS + k * super::setup::save::RECORD_SIZE + 0x3e;
                            for i in 0..6 {
                                let v = save.u16_at(at + 2 * i) | full.u16_at(0x3e + 2 * i);
                                save.set_u16(at + 2 * i, v);
                            }
                        }
                        for bit in 0..0x83usize {
                            let at = super::setup::save::SHARED_COMMANDS + bit / 8;
                            let v = save.u8_at(at) | 1 << (bit % 8);
                            save.set_u8(at, v);
                        }
                        for s in 0..r::FULL_SLOTS {
                            super::command_lists::set_up(b, &tables, save, s);
                        }
                    }
                    None => {
                        log::error!("GAP: battle 707d 0x15 (MsDebugFullCommand) without the kernel tables")
                    }
                },
                // 784b60: the aeons (slots 8–0x11) join the save's party (7869b0(…, 1)).
                0x16 => {
                    for k in 8..0x12u8 {
                        super::setup::party_join(&mut b.globals, &mut c.memory.global[0], k, 1);
                    }
                }
                0x19 => b.globals.switch_byte = v as u8,
                _ => {}
            }
            int(v)
        }),
    );
    // 707e(which): a battle switch as 707d set it (2: both of its switches).
    n.register(
        0x707E,
        call(|b, c| {
            let which = c.stack.pop_int();
            let sw = &b.globals.script_switches;
            int(match which {
                1 | 3..=9 | 0xc..=0x14 | 0x17 | 0x18 => i32::from(sw[which as usize]),
                2 => i32::from(sw[1] && sw[2]),
                0x19 => i32::from(b.globals.switch_byte),
                _ => 0,
            })
        }),
    );
    // 7081: wait for the shout state (DAT c022) to be 1.
    n.register(
        0x7081,
        Native {
            init: None,
            wait: Some(|b, _| if b.globals.shout_state == 1 { 5 } else { 0 }),
            result: None,
        },
    );
    // 708d: the record whose command the cue last read (DAT c9e2, −1 none).
    n.register(0x708D, call(|b, _| int(i32::from(b.globals.last_read as i8))));
    // 7091(to, from): the first `to` slot takes the `from` slot's 0x28 bytes at +0x540 and its +0xdd5.
    n.register(
        0x7091,
        call(|b, c| {
            let from = c.stack.pop_int();
            let to = c.stack.pop_int();
            let slot = own_slot(b, c);
            let to = select_first(b, slot, to) as u8 as usize;
            let from = select_first(b, slot, from) as u8 as usize;
            let mut bytes = [0u8; 0x28];
            bytes.copy_from_slice(&b.records.get(from)[0x540..0x568]);
            let k = b.records.get(from).u8_at(0xdd5);
            let rec = b.records.get_mut(to);
            rec[0x540..0x568].copy_from_slice(&bytes);
            rec.set_u8(0xdd5, k);
            int(0)
        }),
    );
    // 709a: 1 unless the worker's record is the one whose poison bites (DAT c9e4).
    n.register(
        0x709A,
        call(|b, c| {
            let s = own_slot(b, c);
            int(i32::from(s == 0xff || b.globals.poisoned != s))
        }),
    );
    // 709b(target): the first slot's place's height (7956e0's y).
    n.register(
        0x709B,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            Value::Float(places::chr_place(b, first as u8 as usize)[1])
        }),
    );
    // 709c(a, b) / 70c2(a, b): the heading (709c: pitch) from the first's battle place to the second's
    // (MsVectorRect2Polar), in degrees.
    n.register(0x709C, call(|b, c| Value::Float(place_angle(b, c, false))));
    n.register(0x70C2, call(|b, c| Value::Float(place_angle(b, c, true))));
    // 709d: wait while the worker's record's +0x425 is set (5 without a record).
    n.register(
        0x709D,
        Native {
            init: None,
            wait: Some(|b, c| match own(b, c) {
                Some(s) if b.records.get(usize::from(s)).u8_at(0x425) != 0 => 0,
                _ => 5,
            }),
            result: None,
        },
    );
    // 709f(target): the first slot's target facing (MsGetChrTargetDir from 0) less its facing, in degrees.
    n.register(
        0x709F,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            let dir = places::chr_info(b, s, 7, 0, 0.0).0[0];
            let facing = places::facing(b, s).unwrap_or(0.0);
            Value::Float(degrees(dir - facing))
        }),
    );
    // 70a8(target, stat, v): a float stat of the first slot (btl_set_chr_fstat).
    n.register(
        0x70A8,
        call(|b, c| {
            let v = c.stack.pop_float();
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target) as u8;
            super::natives::set_float_stat(b, first, stat, v);
            int(0)
        }),
    );
    // 70a7(target, stat): a float stat of the first slot (btl_get_chr_fstat).
    n.register(
        0x70A7,
        call(|b, c| {
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target) as u8;
            Value::Float(super::natives::get_float_stat(b, first, stat))
        }),
    );
    // 70ad: whether any equipment held (save +0x449c, 22 bytes each: +2 set) has +3 bit 3 without bit 1.
    n.register(
        0x70AD,
        call(|_, c| {
            let save = &c.memory.global[0];
            let any = (0..crate::items::EQUIPMENT_SLOTS).any(|i| {
                let at = crate::items::offset::EQUIPMENT + i * crate::items::EQUIPMENT_SIZE;
                let flags = save.u8_at(at + 3);
                save.u8_at(at + 2) != 0 && flags & 8 != 0 && flags & 2 == 0
            });
            int(i32::from(any))
        }),
    );
    // 70af: whether the formation's first byte (DAT a9c0) is set outside a special formation (7986a0).
    n.register(0x70AF, call(|b, _| int(i32::from(b.system_motions()))));
    // 70cf: the formation's second byte (signed).
    n.register(0x70CF, call(|b, _| int(i32::from(b.formation_byte(1) as i8))));
    // 70b0(target): how many frames the first slot's run to its targets takes (7a9fc0 kind 0xc over its run
    // speeds); 70b6(target): that distance over its top speed.
    n.register(
        0x70B0,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            int(run_frames(b, s) as i32)
        }),
    );
    n.register(
        0x70B6,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            let top = top_speed(b, usize::from(slot));
            let d = reach_distance(b, s, 0xc);
            int(ftol(f64::from((f64::from(d) / f64::from(top)) as f32)))
        }),
    );
    // 70b3(id): the battle voice's id (MsVoiceSetID, DAT c8f0).
    n.register(
        0x70B3,
        call(|b, c| {
            b.globals.voice_id = c.stack.pop_int() as u32;
            int(0)
        }),
    );
    // 70b4: the worker's weapons fade out over 8 frames (+0xf65 8; their looks end, 79ea90; MsBtlWeaponFadeOut).
    n.register(
        0x70B4,
        call(|b, c| {
            if let Some(s) = own(b, c) {
                let rec = b.records.get_mut(usize::from(s));
                rec.set_u8(0xf65, 8);
                super::display::clear_weapon_looks(b, usize::from(s));
                log::error!(
                    "GAP: battle weapon fade-out (MsBtlWeaponFadeOut: the weapon models) is not drawn"
                );
            }
            int(0)
        }),
    );
    // 70b9(target) / 70ba(target): the slots' mean camera width (0xb) / camera height (10).
    n.register(
        0x70B9,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            Value::Float(places::average_info(b, 0xb, m, 0).0[0])
        }),
    );
    n.register(
        0x70BA,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            Value::Float(places::average_info(b, 10, m, 0).0[0])
        }),
    );
    // 70bb(frames): the worker's record waits in place (move kind 0x10) for `frames`.
    n.register(
        0x70BB,
        call(|b, c| {
            let frames = c.stack.pop_int() as u16;
            if let Some(s) = own(b, c) {
                let rec = b.records.get_mut(usize::from(s));
                rec.set_u8(0x415, 0x10);
                rec.set_u8(0x417, 0);
                rec.set_u16(0x452, 0);
                rec.set_u16(0x45a, frames);
            }
            int(0)
        }),
    );
    // 70bc(target) / 70bd(target): wait while the first slot's normal (+0xe12) / hit (+0xe13) looks play.
    n.register(
        0x70BC,
        Native {
            init: Some(|b, c| {
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                c.scratch[0] = select_first(b, slot, target);
            }),
            wait: Some(|b, c| look_wait(b, c.scratch[0] as u8, 0xe12)),
            result: None,
        },
    );
    n.register(
        0x70BD,
        Native {
            init: Some(|b, c| {
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                c.scratch[0] = select_first(b, slot, target);
            }),
            wait: Some(|b, c| look_wait(b, c.scratch[0] as u8, 0xe13)),
            result: None,
        },
    );
    // 70be(target): the first slot's facing in degrees; 70c3(target): its target facing (from 0) in degrees.
    n.register(
        0x70BE,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            Value::Float(degrees(places::facing(b, s).unwrap_or(0.0)))
        }),
    );
    n.register(
        0x70C3,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            Value::Float(degrees(places::chr_info(b, s, 7, 0, 0.0).0[0]))
        }),
    );
    // 70bf(scale): the worker's record's hang scale (+0x3ac) and its body's (chr +0x1b4).
    n.register(
        0x70BF,
        call(|b, c| {
            let v = c.stack.pop_float();
            if let Some(s) = own(b, c) {
                let s = usize::from(s);
                b.records.get_mut(s).set_f32(0x3ac, v);
                if let Some(body) = b.bodies.get_mut(s) {
                    body.chr.set_f32(0x1b4, v);
                }
            }
            int(0)
        }),
    );
    // 70c0(target): the first slot's battle height (MsGetChrBtlPosHeight).
    n.register(
        0x70C0,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            Value::Float(battle_height(b, s))
        }),
    );
    // 70c1(a, b): the ground distance between the two targets' mean places (7c3030), whole.
    n.register(
        0x70C1,
        call(|b, c| {
            let slot = own_slot(b, c);
            let first = c.stack.pop_int();
            let m1 = targets(b, slot, first);
            let second = c.stack.pop_int();
            let m2 = targets(b, slot, second);
            let (p, _) = places::average_info(b, 1, m1, -1);
            let (q, _) = places::average_info(b, 1, m2, -1);
            int(ftol(f64::from(places::ground_distance(p, q))))
        }),
    );
    // 70c4(target): whether either of the first slot's equipment (+0x592, +0x593) has +3 bit 3.
    n.register(
        0x70C4,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            let save = &c.memory.global[0];
            let any = (0..2).any(|k| {
                let e = b.records.get(s).u8_at(0x592 + k);
                super::setup::equipment(save, e).is_some_and(|rec| rec.u8_at(3) & 8 != 0)
            });
            int(i32::from(any))
        }),
    );
    // 70c5: whether the commands wait for the places (DAT c9f5).
    n.register(0x70C5, call(|b, _| int(i32::from(b.globals.positions_wait))));
    // 70c7(n): the effect camera's buffer word `n` as a float (MsEffectGetCameraBufFloat; 0 past 16).
    n.register(
        0x70C7,
        call(|b, c| {
            let i = c.stack.pop_int() as u32 as usize;
            Value::Float(b.globals.camera_buf.get(i).map_or(0.0, |&v| f32::from_bits(v as u32)))
        }),
    );
    // 70cc(target) / 70cd(target) / 70ce(target): the worker's record's targets set to / added / taken out;
    // the slots named.
    n.register(0x70CC, call(|b, c| int(own_targets(b, c, |_, m| m) as i32)));
    n.register(0x70CD, call(|b, c| int(own_targets(b, c, |t, m| t | m) as i32)));
    n.register(0x70CE, call(|b, c| int(own_targets(b, c, |t, m| t & !m) as i32)));
    // 70d0(on): the target display switch (DAT c9de; MsSetBtlTarget reads it, MsMagicEffectEnd clears it).
    n.register(
        0x70D0,
        call(|b, c| {
            b.globals.target_display = c.stack.pop_int() & 1 != 0;
            int(0)
        }),
    );
    // 70d1(target) / 70d2(target): the first slot's normal (+0xe12) / hit (+0xe13) look count.
    n.register(0x70D1, call(|b, c| first_byte(b, c, 0xe12)));
    n.register(0x70D2, call(|b, c| first_byte(b, c, 0xe13)));
    // 70d3(target, n, thread): a look of the first slot's body's own ET data (kind 7), counted at +0xe12.
    n.register(
        0x70D3,
        call(|b, c| {
            let thread = c.stack.pop_int() as u32;
            let effect = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8;
            if super::display::chr_effect(b, s, effect, 7, thread) != 0 {
                let rec = b.records.get_mut(usize::from(s));
                rec.set_u8(0xe12, rec.u8_at(0xe12).wrapping_add(1));
            }
            int(0)
        }),
    );
    // 70d4(target, n, thread): the first slot's body's own hit look (MsSetHitEffect).
    n.register(
        0x70D4,
        call(|b, c| {
            let thread = c.stack.pop_int() as u32;
            let effect = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8;
            int(i32::from(super::display::hit_effect(b, s, effect, thread)))
        }),
    );
    // 70d5(target): the first slot as the worker's record's +0x6d1.
    n.register(
        0x70D5,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target);
            b.records.get_mut(usize::from(slot)).set_u8(0x6d1, s as u8);
            int(s)
        }),
    );
    // 70d7(target, motion): the first slot's damage motion (78ca20; another's as hit by the worker) when the
    // record it carries (+0x422) has not fallen.
    n.register(
        0x70D7,
        call(|b, c| {
            let motion = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            let carried = b.records.get(s).u8_at(0x422) as i8;
            if b.records.get(carried as u8 as usize).u8_at(r::DEATH_STATE) == 0 {
                let mode = u8::from(usize::from(slot) != s);
                for q in super::moves::damage_motion(b, s, motion, mode) {
                    super::bodies::request_motion_native(
                        b,
                        c.effects,
                        c.worker,
                        q.slot,
                        q.motion,
                        q.wait,
                        q.command_wait,
                        q.mode,
                    );
                }
            }
            int(0)
        }),
    );
    // 70d8(on) / 70db: the battle's hide switch (DAT ca06; 788dd0 reads it); 70d9: model part 1 of slot 0xd
    // hidden by it.
    n.register(
        0x70D8,
        call(|b, c| {
            b.globals.hide_switch = c.stack.pop_int() & 1 != 0;
            int(0)
        }),
    );
    n.register(0x70DB, call(|b, _| int(i32::from(b.globals.hide_switch))));
    n.register(
        0x70D9,
        call(|b, _| {
            let on = i32::from(b.globals.hide_switch);
            if b.bodies.get(0xd).is_some() {
                model_set_hide(b, 0xd, 1, on);
            }
            int(on)
        }),
    );
    // 70da: the battle's monster count rule (DAT c9dc, 783020 sets it).
    n.register(0x70DA, call(|b, _| int(i32::from(b.globals.monster_rule as i8))));
    // 70dd(n): the battle's frame limit (DAT c8fc; MsBattleProcess counts it down).
    n.register(
        0x70DD,
        call(|b, c| {
            b.globals.frame_limit = c.stack.pop_int();
            int(0)
        }),
    );
    // 70df(label): whether the battle runs and its area (DAT a9f0's first half word) is the label's.
    n.register(
        0x70DF,
        call(|b, c| {
            let label = c.stack.pop_int();
            int(i32::from(i32::from(b.area_id as i16) == label >> 16))
        }),
    );
    // 70e0 / 70e1: whether the worker's last attacker is not a counter's (+0xdf1) and (70e0) can act
    // (MsAutoCommandStatusCheck(…, 0, 0, 1)).
    n.register(0x70E0, call(|b, c| int(i32::from(attacker_free(b, c, true)))));
    n.register(0x70E1, call(|b, c| int(i32::from(attacker_free(b, c, false)))));
    // 70e4(target, by): the damage limit the second slot's hit on the first has (MsGetDamageLimit).
    n.register(
        0x70E4,
        call(|b, c| {
            let by = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target) as u8;
            let by = select_first(b, slot, by) as u8;
            int(super::effects::damage_limit(b, t, by))
        }),
    );
    // 70e7(command): the worker's record's targets for the command (7996d0, its own side rule).
    n.register(
        0x70E7,
        call(|b, c| {
            let id = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            let ids = [id as u8, (id >> 8) as u8, 0xff, 0xff];
            let Some((_, id)) = b.tables.as_ref().and_then(|t| super::hits::command_record(t, &ids)) else {
                b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, 0);
                return int(0);
            };
            let mut random = std::mem::take(&mut b.random);
            let m = super::party::retarget(b, slot, id, None, &mut random);
            b.random = random;
            b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, m);
            int(m as i32)
        }),
    );
    // 70e8: the party's gil; 70e9 / 70ea(v): the save's battle word (+0x3da8).
    n.register(0x70E8, call(|_, c| int(c.memory.global[0].u32_at(crate::items::offset::GIL) as i32)));
    n.register(0x70E9, call(|_, c| int(c.memory.global[0].u32_at(crate::items::offset::BATTLE_WORD) as i32)));
    n.register(
        0x70EA,
        call(|_, c| {
            let v = c.stack.pop_int();
            c.memory.global[0].set_u32(crate::items::offset::BATTLE_WORD, v as u32);
            int(v)
        }),
    );
    // 70eb: a draw of stream 0x11.
    n.register(0x70EB, call(|b, _| int(b.random.next(0x11) as i32)));
    // 70ec(item): how many of the item the party holds (7904b0).
    n.register(
        0x70EC,
        call(|b, c| {
            let id = c.stack.pop_int() as u32;
            int(item_count(b, &c.memory.global[0], id))
        }),
    );
    // 70ed(item, n): the item's count changed (790550: 0..99; −1 for not an item or no room).
    n.register(
        0x70ED,
        call(|b, c| {
            let n = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            if id & 0xffff_f000 != 0x2000 || n == 0 {
                return int(-1);
            }
            let save = &mut c.memory.global[0];
            let changed = super::inventory::save_item_use(b, save, id as u16, n);
            int(if changed { 0 } else { -1 })
        }),
    );
    // 70ee(a, b): the overdrive command by a + b: 0x30de below 0x20, 0x30df below 0x30, 0x30e0 below 0x3f,
    // 0x30e1 to 0x4f, else 0x30e2.
    n.register(
        0x70EE,
        call(|_, c| {
            let a = c.stack.pop_int();
            let v = c.stack.pop_int().wrapping_add(a);
            int(match v {
                ..0x20 => 0x30de,
                0x20..0x30 => 0x30df,
                0x30..0x3f => 0x30e0,
                0x3f..=0x4f => 0x30e1,
                _ => 0x30e2,
            })
        }),
    );
    // 70f3(n, chance): whether a roll passes (7a8ad0).
    n.register(
        0x70F3,
        call(|b, c| {
            let chance = c.stack.pop_int();
            let n = c.stack.pop_int() as u32;
            int(i32::from(roll_passes(b, n, chance)))
        }),
    );
    // 70f4(command, side): the worker's targets for the command (7a8b40).
    n.register(
        0x70F4,
        call(|b, c| {
            let side = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            int(command_targets(b, slot, id, side) as i32)
        }),
    );
    // 70f5(target, command): whether the first slot can pay for the command (78c690).
    n.register(
        0x70F5,
        call(|b, c| {
            let id = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8;
            let Some(cmd) = super::party::any_command(b, id) else { return int(-1) };
            int(super::hits::mp_check(b, usize::from(s), &cmd, 0))
        }),
    );
    // 70f6: the numbers list (DAT 11363ec / ed, 16 words) empties; 70f7(v) adds to it; 70f8 reads the next.
    n.register(
        0x70F6,
        call(|b, _| {
            b.globals.numbers_count = 0;
            b.globals.numbers_read = 0;
            int(0)
        }),
    );
    n.register(
        0x70F7,
        call(|b, c| {
            let v = c.stack.pop_int() as u16;
            if b.globals.numbers_count < 0x10 {
                b.globals.numbers[usize::from(b.globals.numbers_count)] = v;
                b.globals.numbers_count += 1;
            }
            int(0)
        }),
    );
    n.register(
        0x70F8,
        call(|b, _| {
            if b.globals.numbers_read < b.globals.numbers_count {
                let v = b.globals.numbers[usize::from(b.globals.numbers_read)];
                b.globals.numbers_read += 1;
                return int(i32::from(v));
            }
            int(0)
        }),
    );
    // 70f9(command, target, stat, _, mode): the worker's targets for the command by the stat filter
    // (7a8f60); the one picked.
    n.register(
        0x70F9,
        call(|b, c| {
            let mode = c.stack.pop_int() as u32;
            let _unused = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            let save = c.memory.global[0].clone();
            int(filtered_targets(b, &save, slot, id, target, stat, mode))
        }),
    );
    // 70fa(n) / 70fc: the forced roll number (DAT 1136410; 7a8ad0 and 70fd read it).
    n.register(
        0x70FA,
        call(|b, c| {
            b.globals.forced_roll = c.stack.pop_int() as u32;
            int(0)
        }),
    );
    n.register(0x70FC, call(|b, _| int(i32::from(b.globals.forced_roll as u16))));
    // 70fb(command, side, stat, mode, chance): with targets for the command (7a8b40), a roll that passes for
    // the command's id (7a8ad0) and one the stat filter picks of the record's targets (7a8f60 over −0x10), that
    // one; else 0xff.
    n.register(
        0x70FB,
        call(|b, c| {
            let chance = c.stack.pop_int();
            let mode = c.stack.pop_int() as u32;
            let stat = c.stack.pop_int();
            let side = c.stack.pop_int();
            let id = c.stack.pop_int() as u32;
            let slot = own_slot(b, c);
            if command_targets(b, slot, id, side) == 0 || !roll_passes(b, id, chance) {
                return int(0xff);
            }
            let save = c.memory.global[0].clone();
            int(filtered_targets(b, &save, slot, id, -0x10, stat, mode))
        }),
    );
    // 70fd(a, b) / 70fe(a, b, c, d): the worker's record's display rule (+0x714 1, +0x726..+0x729); 70fd only
    // without a forced roll; 70fd returns the slot.
    n.register(
        0x70FD,
        call(|b, c| {
            let slot = own_slot(b, c);
            let first = c.stack.pop_int() as u8;
            let second = c.stack.pop_int() as u8;
            if b.globals.forced_roll == 0 {
                let rec = b.records.get_mut(usize::from(slot));
                rec.set_u16(0x714, 1);
                rec.set_u8(0x726, first);
                rec.set_u8(0x728, second);
                rec.set_u8(0x727, first);
                rec.set_u8(0x729, second);
            }
            int(i32::from(slot))
        }),
    );
    n.register(
        0x70FE,
        call(|b, c| {
            let slot = own_slot(b, c);
            let v1 = c.stack.pop_int() as u8;
            let v2 = c.stack.pop_int() as u8;
            let v3 = c.stack.pop_int() as u8;
            let v4 = c.stack.pop_int() as u8;
            let rec = b.records.get_mut(usize::from(slot));
            rec.set_u16(0x714, 1);
            rec.set_u8(0x726, v1);
            rec.set_u8(0x727, v3);
            rec.set_u8(0x729, v4);
            rec.set_u8(0x728, v2);
            int(0)
        }),
    );
    // 70ff: the worker's record's targets kept for the counter rule (DAT c8d0, 7ae2e0 reads it).
    n.register(
        0x70FF,
        call(|b, c| {
            let slot = own_slot(b, c);
            b.globals.kept_targets = b.records.get(usize::from(slot)).u32_at(r::TARGETS);
            int(b.globals.kept_targets as i32)
        }),
    );
    // 7100(target): whether any of the slots runs a motion script (+0x432, 7a8be0).
    n.register(
        0x7100,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            int(i32::from((0..r::FULL_SLOTS).any(|s| m >> s & 1 != 0 && b.records.get(s).u8_at(0x432) != 0)))
        }),
    );
    // 7101: the battle config's switch (DAT a905, the config screen's).
    n.register(0x7101, call(|b, _| int(i32::from(b.globals.config_switch as i8))));
    // 7103(target, x, y, z): the first slot's body looks at a point (Ch neck mode 3, chr +0x40d / +0x4c0).
    n.register(
        0x7103,
        call(|b, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            if let Some(body) = b.bodies.get_mut(s) {
                look_at(&mut body.chr, [x, y, z, 0.0]);
            }
            int(0)
        }),
    );
    // 7104(a, b, c): a command buffer entry (MsComBufRegist, 8 at most; whether it was added).
    n.register(
        0x7104,
        call(|b, c| {
            let v3 = c.stack.pop_int() as u16;
            let v2 = c.stack.pop_int() as u16;
            let v1 = c.stack.pop_int() as u16;
            if b.globals.command_buf.len() < 8 {
                b.globals.command_buf.push([v1, v2, v3]);
                return int(1);
            }
            int(0)
        }),
    );
    // 7105: wait until the worker's record's +0xe17 (a kind-0xf look) is set.
    n.register(
        0x7105,
        Native {
            init: None,
            wait: Some(
                |b, c| if b.records.get(usize::from(own_slot(b, c))).u8_at(0xe17) != 0 { 5 } else { 0 },
            ),
            result: None,
        },
    );
    // 7106(target, command): whether the first slot has the command (chr_has_command).
    n.register(
        0x7106,
        call(|b, c| {
            let id = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            int(i32::from(has_command(b, &c.memory.global[0], s, id)))
        }),
    );
    // 7109(target, now, height): each slot with a body takes the height (+0x538) and +0x407; with `now` its
    // gravity mode 0 (796070), +0x505 and +0x50c 0; +0x43d off. How many slots.
    n.register(
        0x7109,
        call(|b, c| {
            let height = c.stack.pop_float();
            let now = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = targets(b, slot, target);
            let mut count = 0;
            for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                count += 1;
                if b.bodies.get(s).is_none() {
                    continue;
                }
                b.records.get_mut(s).set_u8(0x407, 1);
                if now != 0 {
                    super::natives::set_gravity_mode(b, s, 0);
                    let rec = b.records.get_mut(s);
                    rec.set_u8(0x505, 1);
                    rec.set_u8(0x50c, 0);
                }
                let rec = b.records.get_mut(s);
                rec.set_u8(0x43d, 0);
                rec.set_f32(0x538, height);
            }
            int(count)
        }),
    );
    // 710a: the party stepped out of the way (DAT ca10), as it was; 710b waits until it has.
    n.register(
        0x710A,
        call(|b, _| {
            let was = b.globals.party_away;
            b.globals.party_away = true;
            int(i32::from(was))
        }),
    );
    n.register(
        0x710B,
        Native { init: None, wait: Some(|b, _| if b.globals.party_away { 5 } else { 0 }), result: None },
    );
    // 710c: the stone moves left (DAT ca0d) one fewer for a worker with a record.
    n.register(
        0x710C,
        call(|b, c| {
            if own(b, c).is_some() && b.globals.stone_moves > 0 {
                b.globals.stone_moves -= 1;
            }
            int(i32::from(b.globals.stone_moves))
        }),
    );
    // 710d: the worker's record's +0x411 off.
    n.register(
        0x710D,
        call(|b, c| {
            if let Some(s) = own(b, c) {
                b.records.get_mut(usize::from(s)).set_u8(0x411, 0);
            }
            int(0)
        }),
    );
    // 710e / 710f: the first reel result's first / second byte (MsActReCommand), 0 with none.
    n.register(0x710E, call(|b, _| int(reel_byte(b, 0))));
    n.register(0x710F, call(|b, _| int(reel_byte(b, 1))));
    // 7112(mode, _, frames, slow): the worker's record turns (795eb0 with delay 1, no other record).
    n.register(
        0x7112,
        call(|b, c| {
            let slow = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let _unused = c.stack.pop_float();
            let mode = c.stack.pop_int() as u8;
            let slot = own_slot(b, c);
            super::moves::turn(b, usize::from(slot), mode, 1, 0xff, frames, slow);
            int(0)
        }),
    );
    // 7115: the worker's record faces away (+0x42b 0xc) when it turns at all (+0x42e).
    n.register(
        0x7115,
        call(|b, c| {
            let s = usize::from(own_slot(b, c));
            if has_record(s) && b.records.get(s).u8_at(0x42e) != 0 {
                b.records.get_mut(s).set_u8(0x42b, 0xc);
            }
            int(0)
        }),
    );
    // 7116: the worker's record's guard look (MsEffectSetGuard).
    n.register(
        0x7116,
        call(|b, c| {
            let s = own_slot(b, c);
            int(effect_set_guard(b, s))
        }),
    );
    // 7119(on): the scripts' guard switch (DAT ca12).
    n.register(
        0x7119,
        call(|b, c| {
            b.globals.guards_on = c.stack.pop_int() != 0;
            int(0)
        }),
    );
    // 711a(target, x, y, z): the first slot's body's cloth wind (Ch_WindSet, 824c90).
    n.register(
        0x711A,
        call(|b, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            if b.bodies.get(s).is_some() {
                log::error!("GAP: battle a body's cloth wind ({x}, {y}, {z}; Ch_WindSet) is the renderer's");
            }
            int(0)
        }),
    );
    // 711c(n): the end's voice (DAT c94e, 0x29e at the start; MsVoiceStanby reads it).
    n.register(
        0x711C,
        call(|b, c| {
            b.globals.end_voice = c.stack.pop_int() as u16;
            int(0)
        }),
    );
    // 711d(v): the worker's body's +0x17c (830cb0).
    n.register(
        0x711D,
        call(|b, c| {
            let s = own_slot(b, c);
            let v = c.stack.pop_float();
            if s != 0xff
                && let Some(body) = b.bodies.get_mut(usize::from(s))
            {
                body.chr.set_f32(0x17c, v);
            }
            int(0)
        }),
    );
    // 711e: the end rule's count (DAT ca15; MsInsertCommandCue counts, MsMagicEffectEnd clears).
    n.register(0x711E, call(|b, _| int(i32::from(b.globals.end_rule as i8))));
    // 7122(target): the first slot's model shown (834770); the slot.
    n.register(
        0x7122,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target);
            if b.bodies.get(s as u8 as usize).is_some() {
                log::trace!("battle: slot {s:#x}'s model shown (834770) is the renderer's");
            }
            int(s)
        }),
    );
    // 7126(slot): the record and its two weapons drawn again (+0x3e); the slot (0xff for a negative one).
    n.register(
        0x7126,
        call(|b, c| {
            let s = c.stack.pop_int();
            if s < 0 {
                return int(0xff);
            }
            b.records.get_mut(s as usize).set_u8(0x3e, 1);
            for k in 0..2 {
                let w = weapon_slot(s as u32, k);
                b.records.get_mut(w).set_u8(0x3e, 1);
            }
            int(s)
        }),
    );
    // 7127(slot, on): part 2 of the shown state of monster slot + 0x14 (MsSetMonVisible); that slot.
    n.register(
        0x7127,
        call(|b, c| {
            let on = c.stack.pop_int() as u8;
            let s = c.stack.pop_int();
            let slot = (s + 0x14) as u32 as usize;
            super::natives::set_visible(b, slot, 2, on);
            int(slot as i32)
        }),
    );
}

/// The wait for a record's look counter (+0xe12 normal, +0xe13 hit) to empty.
fn look_wait(b: &Battle, slot: u8, at: usize) -> u32 {
    if b.records.get(usize::from(slot)).u8_at(at) != 0 { 0 } else { 5 }
}

/// A byte of the first slot the popped target names.
fn first_byte(b: &mut Battle, c: &mut NativeCall<'_>, at: usize) -> Value {
    let target = c.stack.pop_int();
    let slot = own_slot(b, c);
    let s = select_first(b, slot, target) as u8 as usize;
    int(i32::from(b.records.get(s).u8_at(at)))
}

/// The worker's record's targets changed by `f` from the popped target's slots; the slots named.
fn own_targets(b: &mut Battle, c: &mut NativeCall<'_>, f: fn(u32, u32) -> u32) -> u32 {
    let target = c.stack.pop_int();
    let slot = own_slot(b, c);
    let m = targets(b, slot, target);
    let rec = b.records.get_mut(usize::from(slot));
    let t = rec.u32_at(r::TARGETS);
    rec.set_u32(r::TARGETS, f(t, m));
    m
}

/// 709c / 70c2: the heading (`heading`) or pitch from the first target's mean battle place to the second's
/// (MsVectorRect2Polar), in degrees (MsNearRag from 0, × 180 / π).
fn place_angle(b: &mut Battle, c: &mut NativeCall<'_>, heading: bool) -> f32 {
    let slot = own_slot(b, c);
    let second = c.stack.pop_int();
    let first = c.stack.pop_int();
    let (p, _) = places::average_info(b, 5, targets(b, slot, first), 0);
    let (q, _) = places::average_info(b, 5, targets(b, slot, second), 0);
    let (h, pitch, _) = places::polar(q, Some(p));
    degrees(if heading { h } else { pitch })
}

/// MsGetChrBtlPosHeight (794990): the record's battle height (+0x534) when it stands (+0x608 clear, not fallen
/// or +0xde7) or with +0x50d; else 0.
fn battle_height(b: &Battle, s: usize) -> f32 {
    if !has_record(s) {
        return 0.0;
    }
    let rec = b.records.get(s);
    let stands = rec.u8_at(0x608) == 0 && (rec.u8_at(r::DEATH_STATE) == 0 || rec.u8_at(0xde7) != 0);
    if stands || rec.u8_at(0x50d) != 0 { rec.f32_at(0x534) } else { 0.0 }
}

/// 7a88e0: the record's top run speed (+0x4d4; doubled for slot 0x1d's kind while its lead has +0x3fb).
fn top_speed(b: &Battle, s: usize) -> f32 {
    let rec = b.records.get(s);
    let v = rec.f32_at(0x4d4);
    if rec.u8_at(0xc) == 0x1d && b.records.get(usize::from(rec.u8_at(0x14))).u8_at(0x3fb) != 0 {
        return v + v;
    }
    v
}

/// 70b0: the frames a run to the targets takes: the record's start frames (+0x40e, cut by the share of its
/// frames +0x3fc of +0x400 run), then for a run motion (MsGetMotionType bits 0–1) one more per stretch of
/// its speed (from +0x4cc, +0x4d0 more each, at most the top speed) until the distance less +0x4bc is covered.
fn run_frames(b: &Battle, s: usize) -> u32 {
    let d = reach_distance(b, s, 0xc);
    let rec = b.records.get(s);
    let mut n = u32::from(rec.u8_at(0x40e));
    let (done, total) = (u32::from(rec.u16_at(0x3fc)), u32::from(rec.u16_at(0x400)));
    if done < total {
        n = ((u64::from(done) * u64::from(n)) / u64::from(total)) as u32;
    }
    let kind = rec.u32_at(0x4ac) | if rec.u8_at(0x3fb) != 0 { 8 } else { 0 };
    if kind & 3 != 0 {
        let mut left = d - rec.f32_at(0x4bc);
        let mut speed = rec.f32_at(0x4cc);
        let top = top_speed(b, s);
        while left > 0.0 {
            speed += rec.f32_at(0x4d0);
            if top < speed {
                speed = top;
            }
            n += 1;
            left -= speed;
        }
    }
    n
}

/// 70e0 / 70e1: the worker's last attacker is not a counter's (+0xdf1 clear); with `can_act` it can act too
/// (MsAutoCommandStatusCheck(record, 0, 0, 1) of the worker's record).
fn attacker_free(b: &Battle, c: &NativeCall<'_>, can_act: bool) -> bool {
    let Some(s) = own(b, c) else { return false };
    let rec = b.records.get(usize::from(s));
    let attacker = rec.u8_at(r::LAST_ATTACKER);
    if attacker == 0xff {
        return false;
    }
    let arec = b.records.get(usize::from(attacker as i8 as u8));
    if can_act && !auto_command_status(rec, false, false, true) {
        return false;
    }
    arec.u8_at(r::CUE_KIND) == 0
}

/// MsAutoCommandStatusCheck (7b24a0)(record, on_field, a, b): the record can act: not falling, not confused
/// or berserk (status 0x300), not +0x608, no +0x617 bit 0; on the field with `on_field`; not under status bit
/// 10 with `a`, nor bit 11 with `b`.
pub fn auto_command_status(rec: &[u8], on_field: bool, a: bool, b: bool) -> bool {
    let status = rec.u16_at(r::STATUS);
    rec.u8_at(r::FALLING) == 0
        && status & 0x300 == 0
        && rec.u8_at(0x608) == 0
        && rec.u8_at(0x617) & 1 == 0
        && (!on_field || rec.u8_at(r::ACTIVE) != 0)
        && (!a || status & 0x400 == 0)
        && (!b || status & 0x800 == 0)
}

/// MsActReCommand's table (DAT be80, four entries of four bytes): the first entry with a first byte, its byte
/// `k`; 0 with none.
fn reel_byte(b: &Battle, k: usize) -> i32 {
    b.globals.reel_results.iter().find(|e| e[0] != 0).map_or(0, |e| i32::from(e[k] as i8))
}

/// 8350a0: the body's neck looks at a point (mode 3 at chr +0x40d, the point at +0x4c0) and its look starts
/// over (834f60).
fn look_at(chr: &mut crate::chr::Chr, p: Vec4) {
    chr.set_u8(0x40d, 3);
    for (k, v) in p.into_iter().enumerate() {
        chr.set_f32(0x4c0 + k as u32 * 4, v);
    }
    crate::chr::elements::look_start(chr, true);
}

/// Ch_ModelSetHide (82aea0) on a battle body: part `part`'s hide bit; parts past the model's count are refused.
pub(crate) fn model_set_hide(b: &mut Battle, slot: usize, part: i32, hidden: i32) {
    let Some(body) = b.bodies.get_mut(slot) else { return };
    if part < 0 || part as usize >= body.data.parts {
        log::warn!("battle: Ch_ModelSetHide(slot {slot:#x}, part {part}) over the model's parts");
        return;
    }
    if body.part_hidden.len() < body.data.parts {
        body.part_hidden.resize(body.data.parts, false);
    }
    body.part_hidden[part as usize] = hidden & 1 != 0;
}

/// MsGetWeapon (795b10): the weapon record of slot `s`'s weapon `k` (slots 0x1f + s, and 0x1f more for the
/// second).
pub fn weapon_slot(s: u32, k: usize) -> usize {
    let s = (s & 0xff) as usize;
    if s > 0x1e {
        return 0x5d;
    }
    r::FULL_SLOTS + s + if k != 0 { 0x1f } else { 0 }
}

/// MsEffectSetGuard (79e510): a record under Sentinel (+0x616 bit 0x40, look 0x48) or Shield (bit 0x2000, look
/// 0x4a) plays the guard sound (0x77, MsRegSEplay) and the hit look; 0.
fn effect_set_guard(b: &mut Battle, slot: u8) -> i32 {
    if !has_record(usize::from(slot)) {
        return 0;
    }
    let flags = b.records.get(usize::from(slot)).u16_at(0x616);
    let mut look = None;
    if flags & 0x40 != 0 {
        look = Some(0x48);
    }
    if flags & 0x2000 != 0 {
        look = Some(0x4a);
    }
    if let Some(thread) = look {
        super::natives::reg_sound(b, slot, 0x77);
        super::display::reg_hit(b, slot, 0, thread);
    }
    0
}

/// chr_has_command (785020)(slot, id): a character's command learned: ids below 0x3060 in the character's own
/// bits (save +0x560a + slot · 0x94), the rest in the shared bits (+0x3d6c); only 0x3nnn ids.
fn has_command(_b: &Battle, save: &[u8], slot: usize, id: u32) -> bool {
    if id & 0xffff_f000 != 0x3000 {
        return false;
    }
    if id < 0x3060 {
        let at = 0x560a + slot * 0x94 + (((id & 0xfff) as usize) >> 4) * 2;
        save.u16_at(at) >> (id & 0xf) & 1 != 0
    } else {
        let v = (id - 0x60) & 0xfff;
        save.u16_at(0x3d6c + (v as usize >> 4) * 2) >> (v & 0xf) & 1 != 0
    }
}

/// 7849d0 (707d 0): every item at 99 (ids 0x2000 + n into their own slot n; language type 0xb has ten of 0x2000
/// in slot 0x65), then the main menu's item list.
fn full_items(b: &mut Battle, save: &mut [u8]) {
    use crate::items::offset;
    for n in 0..crate::items::ITEM_SLOTS {
        save.set_u16(offset::ITEM_IDS + n * 2, 0x2000 + n as u16);
        save.set_u8(offset::ITEM_COUNTS + n, 99);
    }
    // Language type 0xb has no item 0x2065: that slot holds ten of 0x2000 instead.
    if b.language_type == Some(0xb) {
        save.set_u16(offset::ITEM_IDS + 0x65 * 2, 0x2000);
        save.set_u8(offset::ITEM_COUNTS + 0x65, 10);
    }
    // Then TkMenuItemRefresh(0), the main menu's list (the battle's own lists are not rebuilt here).
    super::natives::gap_once(b, "the main menu's item list (TkMenuItemRefresh, DAT 1597370) is not rebuilt");
}

/// The natives that reach the sound, text and weapon layers, the motion requests and the ball spline.
fn register_more(n: &mut Natives<Battle>) {
    // 7002(label, flag): the field's scripted battle; in a battle (DAT a8e0 not 0) nothing; the worker yields.
    n.register(
        0x7002,
        Native {
            init: Some(|_, c| {
                let _flag = c.stack.pop_int();
                let _label = c.stack.pop_int();
            }),
            wait: Some(|_, _| 1),
            result: None,
        },
    );
    // 7052(target, carrier, point): the first slot is carried by the second at its option point (+0x43f,
    // +0x441): body hit part 0 off (msSetChrBodyHit), its body at the point (796ea0, 796150); the carrier
    // carries one more (+0x440).
    n.register(
        0x7052,
        call(|b, c| {
            let point = c.stack.pop_int() as u8;
            let carrier = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target);
            let k = select_first(b, slot, carrier);
            if t >= 0 && k >= 0 {
                let (t, k) = (t as usize, k as usize);
                let rec = b.records.get_mut(t);
                rec.set_u8(0x43f, k as u8);
                rec.set_u8(0x441, point);
                super::bodies::set_body_hit(b, t, 0, 0);
                let p = places::body_place(b, t);
                places::set_body_place(b, t, p);
                let rec = b.records.get_mut(k);
                rec.set_u8(0x440, rec.u8_at(0x440).wrapping_add(1));
            }
            int(0)
        }),
    );
    // 7054(target, from, point): the first slot starts over at the second's option point (8354f0; in a
    // special battle through MsTransSpPos), MsSetChrPosReset.
    n.register(
        0x7054,
        call(|b, c| {
            let point = c.stack.pop_int() as u32 as usize;
            let from = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target);
            let f = select_first(b, slot, from);
            if t >= 0 && f >= 0 {
                let mut p = [0.0; 4];
                if b.bodies.get(f as usize).is_some() {
                    p = places::option_point(b, f as usize, point);
                }
                places::trans_special(b, &mut p);
                places::reset_body_place(b, t as usize, p);
            }
            int(0)
        }),
    );
    // 7056(mode): the special battle's mode (79de60: DAT a8e6; 1 also its simulation set up).
    n.register(
        0x7056,
        call(|b, c| {
            let mode = c.stack.pop_int();
            b.globals.special_mode = match mode {
                1..=3 => mode as u8,
                _ => 0,
            };
            // Modes 2 / 3: a fresh block (its matrix not yet set: the allocator's memory, taken as zeros).
            b.globals.special_matrix = matches!(mode, 2 | 3).then_some([0.0; 16]);
            if mode == 1 {
                log::error!("GAP: battle special battle 1's simulation (Yn_PSimTest, MsBattleSpecialInit) is not ported");
            }
            int(0)
        }),
    );
    // 7066: the stream stops (887b50(0), SndStopStream).
    n.register(
        0x7066,
        call(|b, _| {
            super::natives::gap_once(
                b,
                "streams (SndStopStream, the shout and voice streams) are not played",
            );
            int(0)
        }),
    );
    // 706c(target, n): the first slot's lead's shout sound `n` (+0xeac + n · 4, with +0xf2c), once in a row
    // (DAT c8e0; 7a0a30 kind 3).
    n.register(
        0x706C,
        call(|b, c| {
            let k = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target);
            if t >= 0 {
                let lead = b.records.get(t as usize).u8_at(0x14);
                let lrec = b.records.get(usize::from(lead));
                if lrec.u8_at(0xf2c) != 0 && k < 0x20 {
                    let v = lrec.u32_at(0xeac + k as usize * 4);
                    if v != 0 && b.globals.last_shout != v {
                        super::natives::gap_once(
                            b,
                            "sounds (7a0a30: SndSepPlay and the 3D sound list) are not played",
                        );
                        b.globals.last_shout = v;
                    }
                }
            }
            int(0)
        }),
    );
    // 706d(target, n): a shout stream (MsSoundStreamPlay) once the stream layer is ready; none in a special
    // formation or outside the battle's running phases.
    n.register(
        0x706D,
        Native {
            init: Some(|_, c| {
                c.scratch[0] = c.stack.pop_int();
                c.scratch[1] = c.stack.pop_int();
            }),
            wait: Some(|b, _| {
                super::natives::gap_once(
                    b,
                    "streams (SndStopStream, the shout and voice streams) are not played",
                );
                5
            }),
            result: Some(|b, c| {
                if b.special() {
                    return int(1);
                }
                let slot = own_slot(b, c);
                let _t = select_first(b, slot, c.scratch[1]);
                int(0)
            }),
        },
    );
    // 7073(k) / 7074(k): the worker's weapon `k` attached to / taken off its body (793330, MsDetachWeapon);
    // 7123(k): Lulu's (slot 5); 7125: Wakka's first when the worker is slot 4.
    // 7073(k) / 7074(k): this record takes its weapon `k` back in its hand (793330) / lets it go
    // (MsDetachWeapon); 7123(k): slot 5 takes its back; 7125: slot 4, when it is this record, its weapon.
    n.register(
        0x7073,
        call(|b, c| {
            let k = c.stack.pop_int();
            let s = usize::from(own_slot(b, c));
            super::bodies::attach_weapon(b, s, usize::from(k != 0));
            int(0)
        }),
    );
    n.register(
        0x7074,
        call(|b, c| {
            let k = c.stack.pop_int();
            let s = usize::from(own_slot(b, c));
            super::bodies::detach_weapon(b, s, usize::from(k != 0));
            int(0)
        }),
    );
    n.register(
        0x7123,
        call(|b, c| {
            let k = c.stack.pop_int();
            super::bodies::attach_weapon(b, 5, usize::from(k != 0));
            int(0)
        }),
    );
    n.register(
        0x7125,
        call(|b, c| {
            if own_slot(b, c) == 4 {
                super::bodies::attach_weapon(b, 4, 0);
            }
            int(0)
        }),
    );
    // 7075(target, motion, wait): each slot's weapon record (MsGetWeaponSpecial: slots 4, 5, 0xe have 0x1c,
    // 0x1d, 0x1e) runs the motion script (7ab360 mode 1); when one is this worker it yields (7a8700).
    n.register(
        0x7075,
        Native {
            init: Some(|b, c| {
                let wait = c.stack.pop_int();
                let motion = c.stack.pop_int();
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                let m = targets(b, slot, target);
                let mut own = false;
                for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                    let special = match s {
                        4 => 0x1c,
                        5 => 0x1d,
                        0xe => 0x1e,
                        _ => continue,
                    };
                    let id = b.records.get(special).u8_at(0xc);
                    own |= super::bodies::request_motion_native(
                        b,
                        c.effects,
                        c.worker,
                        id,
                        motion,
                        wait != 0,
                        0,
                        1,
                    );
                }
                c.scratch[0] = i32::from(own);
            }),
            wait: Some(|_, c| if c.scratch[0] == 0 { 5 } else { 1 }),
            result: None,
        },
    );
    // 7076(frames, speed, turn): the worker's ball flies along the ball spline (MsSetBallSplineInit, 7b78c0;
    // +0x45a the frames, the move along spline 2, 7ab010).
    n.register(
        0x7076,
        call(|b, c| {
            let turn = c.stack.pop_int() as u8;
            let speed = c.stack.pop_float();
            let frames = c.stack.pop_int() as u16;
            let slot = own_slot(b, c);
            let s = usize::from(slot);
            // MsSetBallSplineInit: the ball's start (+0x390) and its targets' option point 0x10 (DAT 1136ac4).
            let start = places::chr_place(b, s);
            for (k, v) in start.iter().take(3).enumerate() {
                b.records.get_mut(s).set_f32(0x390 + k * 4, *v);
            }
            let m = b.records.get(s).u32_at(r::TARGETS);
            b.globals.ball_target = places::average_info(b, 0xd, m, 0x10).0;
            let rec = b.records.get_mut(s);
            rec.set_u16(0x45a, frames);
            rec.set_u16(0x452, 0);
            ball_spline(b, s);
            spline_move(b, 2, s, frames, speed, turn);
            b.records.get_mut(s).set_u16(0x452, 1);
            int(0)
        }),
    );
    // 7088(target, sound) / 70ca / 70cb: a sound on the first slot (MsRegSEplay once in a row, MsRegSEplay2
    // again and again, MsRegSEplay3 unless the slot's +0x613); the id with bit 31.
    n.register(
        0x7088,
        call(|b, c| {
            let sound = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target);
            if t < 0 {
                return int(0);
            }
            int(super::natives::reg_sound(b, t as u8, sound) as i32)
        }),
    );
    n.register(
        0x70CA,
        call(|b, c| {
            let sound = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            if select_first(b, slot, target) < 0 {
                return int(0);
            }
            int(reg_sound_again(b, sound) as i32)
        }),
    );
    n.register(
        0x70CB,
        call(|b, c| {
            let sound = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target);
            if t < 0 || b.records.get(t as usize).u8_at(0x613) != 0 {
                return int(0);
            }
            int(super::natives::reg_sound(b, t as u8, sound) as i32)
        }),
    );
    // 7089(target, sound, frames): a sound's fade (MsRegSEfade); −1 for a sound, 0 for none.
    n.register(
        0x7089,
        call(|b, c| {
            let _frames = c.stack.pop_int();
            let sound = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            if select_first(b, slot, target) < 0 || sound == 0 {
                return int(0);
            }
            super::natives::gap_once(b, "sounds (7a0a30: SndSepPlay and the 3D sound list) are not played");
            int(-1)
        }),
    );
    // 70c8(target, n): the first slot's own sound `n` (MsChrSEplay2: by the slot's sound table, 79fda0).
    n.register(
        0x70C8,
        call(|b, c| {
            let n = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target);
            if s < 0 {
                return int(0);
            }
            // 79fda0: the sound MsChrSEplay2 picks, played on the slot (7a0a30 kind 3).
            let id = chr_sound(b, s as usize, n);
            if id != 0 {
                super::natives::gap_once(
                    b,
                    "sounds (7a0a30: SndSepPlay and the 3D sound list) are not played",
                );
            }
            int(id as i32)
        }),
    );
    // 708a(label): the label's area's encounter weights reset (MsBattleLabelExe, MsInitBattleEncount); 708b(label)
    // the formation's weight (+1's high nibble); 708c(label, w) sets it (0–15, MsInitBattleEncount(area, 1)) and
    // gives the old one. The field's table changes with it.
    n.register(
        0x708A,
        call(|b, c| {
            let label = c.stack.pop_int() as u32;
            if let Some(t) = b.encounters.as_mut()
                && let Some(e) = t.label(label)
            {
                std::sync::Arc::make_mut(t).reset_weights(e.area);
            }
            b.field_calls.push(super::FieldCall::EncounterReset(label));
            int(0)
        }),
    );
    n.register(
        0x708B,
        call(|b, c| {
            let label = c.stack.pop_int() as u32;
            let w = b.encounters.as_ref().and_then(|t| {
                let e = t.label(label)?;
                Some(t.areas[e.area].groups[e.group].formations[e.formation].1)
            });
            int(i32::from(w.unwrap_or(0)))
        }),
    );
    n.register(
        0x708C,
        call(|b, c| {
            let v = c.stack.pop_int();
            let label = c.stack.pop_int() as u32;
            let Some(t) = b.encounters.as_mut() else { return int(0) };
            let Some(e) = t.label(label) else { return int(0) };
            let w = v.clamp(0, 0xf) as u8;
            let f = &mut std::sync::Arc::make_mut(t).areas[e.area].groups[e.group].formations[e.formation];
            let old = f.1;
            f.1 = w;
            b.field_calls.push(super::FieldCall::EncounterWeight(label, w));
            int(i32::from(old))
        }),
    );
    // 7092(target): the first slot's height above its ground (its body's ground less its place's y) × 100.
    n.register(
        0x7092,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            let y = places::chr_place(b, s)[1];
            let ground = match b.bodies.get(s) {
                Some(body) if has_record(s) => body.chr.f32(crate::chr::GROUND),
                _ => 0.0,
            };
            int(ftol(f64::from((ground - y) as f32) * 100.0))
        }),
    );
    // 7097(n): a battle event entry the worker waits for (7981e0 level 2: space 0x3e below 8, 0x3f for 8–0x17,
    // system_01's too with 7986a0; DAT a8e4 1 while it runs); yields when it is this worker (7a8700).
    n.register(
        0x7097,
        Native {
            init: Some(|b, c| {
                let entry = c.stack.pop_int();
                c.scratch[0] = 0;
                if b.globals.event_running != 0 {
                    return;
                }
                b.globals.event_running = 1;
                let asked = battle_event_request(b, c, entry);
                match asked {
                    Some(w) => c.scratch[0] = i32::from(w == c.worker),
                    None => b.globals.event_running = 0,
                }
            }),
            wait: Some(|_, c| if c.scratch[0] == 0 { 5 } else { 1 }),
            result: None,
        },
    );
    // 70a2(n): the registered motions (battle/mot/regmot.mgrp, set 0x2e file 0: motion group (2, 0, 0)) read
    // when they are not in (MsRegMotionRead; DAT c9cf once in, set by the read's end), then waited on: the first
    // poll with them in clears 11363e8, the next one ends. 70a4 (79cca0): c9cf cleared and the file let go.
    n.register(
        0x70A2,
        Native {
            init: Some(|b, c| {
                let _n = c.stack.pop_int();
                b.globals.reg_motion_wait = true;
                if b.bodies.groups.has((2, 0, 0)) {
                    b.globals.reg_motion_in = true;
                } else {
                    b.globals.reg_motion_in = false;
                    b.field_calls.push(super::FieldCall::RegMotionRead);
                }
            }),
            wait: Some(|b, _| {
                if b.globals.reg_motion_in {
                    if !b.globals.reg_motion_wait {
                        return 5;
                    }
                    b.globals.reg_motion_wait = false;
                }
                0
            }),
            result: None,
        },
    );
    n.register(
        0x70A4,
        call(|b, _| {
            b.globals.reg_motion_in = false;
            b.field_calls.push(super::FieldCall::RegMotionFree);
            int(0)
        }),
    );
    // 70d6(target, by, command): the command's damage formula from `target` on `by` (789bf0 with the command's
    // formula +0x28, power +0x2a and +0x23 as what it is against; no variance).
    n.register(
        0x70D6,
        call(|b, c| {
            let id = c.stack.pop_int() as u32;
            let by = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let t = select_first(b, slot, target) as u8 as usize;
            let a = select_first(b, slot, by) as u8 as usize;
            let Some(cmd) = super::party::any_command(b, id) else {
                log::error!(
                    "battle: 70d6 with command {id:#x} of no table: the original reads address 0 here"
                );
                return int(0);
            };
            let against = match cmd.u8_at(0x23) {
                1 => super::damage::Against::Hp,
                2 => super::damage::Against::Mp,
                4 => super::damage::Against::Wait,
                _ => super::damage::Against::Other,
            };
            let (attacker, defender) = (b.records.get(t).to_vec(), b.records.get(a).to_vec());
            let mut none = || 0u32;
            let (d, _) = super::damage::formula(
                &attacker,
                &defender,
                Some(&cmd),
                cmd.u8_at(0x28),
                i32::from(cmd.u8_at(0x2a)),
                0,
                against,
                false,
                &mut none,
                b.globals.paid_gil,
                None,
            );
            int(d)
        }),
    );
    // 70e3(n): the battle's script buffer (DAT be98, n bytes, once; 7b7eb0 hands it to the effects).
    n.register(
        0x70E3,
        call(|b, c| {
            let size = c.stack.pop_int();
            if b.globals.script_buffer.is_none() {
                b.globals.script_buffer = Some(vec![0; size.max(0) as usize]);
            }
            int(0)
        }),
    );
    // 70b7(window, text): a battle message as an Al Bhed subtitle (TODrawAMES_EVJIMAKU_ALBHED).
    n.register(
        0x70B7,
        call(|b, c| {
            let text = c.stack.pop_int().max(0) as usize;
            let window = super::natives::message_window(c.stack.pop_int());
            b.message_calls.push(super::MessageCall::Subtitle { window, text, al_bhed: true });
            b.message_states[window] = 1;
            int(0)
        }),
    );
    // 7121(window, n) / 711f(window, n, a, b, c) / 7124(n) / 7120(n, _): the battle's message
    // windows from its texts (DAT a9b8 / a998; TODrawAMES…, MsSystemMessageOpen).
    n.register(
        0x7121,
        call(|b, c| {
            let _n = c.stack.pop_int();
            let _window = c.stack.pop_int();
            super::natives::gap_once(b, "the system's message windows (7121, 711f) are not drawn");
            int(0)
        }),
    );
    n.register(
        0x711F,
        call(|b, c| {
            for _ in 0..5 {
                c.stack.pop_int();
            }
            super::natives::gap_once(
                b,
                "message windows (89b140, 89b290, MsSystemMessageOpen) are not drawn",
            );
            int(0)
        }),
    );
    n.register(
        0x7124,
        call(|b, c| {
            let v = c.stack.pop_int();
            super::natives::gap_once(
                b,
                "message windows (89b140, 89b290, MsSystemMessageOpen) are not drawn",
            );
            int(v)
        }),
    );
    n.register(
        0x7120,
        call(|b, c| {
            let _ = c.stack.pop_int();
            let _ = c.stack.pop_int();
            super::natives::gap_once(
                b,
                "message windows (89b140, 89b290, MsSystemMessageOpen) are not drawn",
            );
            int(0)
        }),
    );
    // 70dc(target, n): the first slot's name (+0x540, 0x28 bytes) from the battle's text entry `n` (DAT a9b8).
    n.register(
        0x70DC,
        call(|b, c| {
            let n = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let s = select_first(b, slot, target) as u8 as usize;
            // The entry's text (+0x540, 0x28 bytes) by the save's text variant (MsGetSaveConfigHiragana).
            let variant = i32::from(c.memory.global[0].u8_at(crate::items::offset::TEXT_VARIANT) >> 3 & 1);
            if let Some(t) = b.texts.as_ref() {
                if s >= r::FULL_SLOTS {
                    log::error!(
                        "battle: 70dc for no record ({target}): the original writes past the records"
                    );
                    return int(0);
                }
                let at = usize::from(t.u16_at(((variant + n * 2) * 4) as usize));
                let text: Vec<u8> = (0..0x28).map(|k| t.get(at + k).copied().unwrap_or(0)).collect();
                b.records.get_mut(s)[0x540..0x568].copy_from_slice(&text);
            }
            int(0)
        }),
    );
}

/// MsChrSEplay2 (79fe80)(slot, n): the slot's sound `n` (0–0x20; 6 only for a record with +0x40f that has not
/// fallen) from its table (CHR_SOUNDS: the party's below 8, slots 0x14–0x1b their own, else the others'): the
/// low byte plus a step of a four / two step counter (+0x410, flags 0x100 / 0x200) or of DAT c9ce (the
/// formation's +3: bit 0 with 0x400, 8 with 0x800); kind 0x1000 the voice table's (DAT c02c by slot, while DAT
/// c029 says it is read: the sound layer's, never here), 0x2000 the number itself with bit 31, else the lead's
/// own sound list (+0xeac, while +0xf2c: MsRegistSEdata, the sound layer's).
fn chr_sound(b: &mut Battle, slot: usize, n: i32) -> u32 {
    let table = if slot < 8 {
        0
    } else if !(0x14..=0x1b).contains(&slot) {
        1
    } else {
        2
    };
    let rec = b.records.get(slot);
    if n == 6 {
        if rec.u8_at(0x40f) == 0 || rec.u8_at(r::DEATH_STATE) != 0 {
            return 0;
        }
    } else if !(0..=0x20).contains(&n) {
        return 0;
    }
    let v = crate::traced_tables::CHR_SOUNDS[table][n as usize];
    let mut step: u16 = 0;
    if v & 0x100 != 0 {
        let k = i32::from(rec.u8_at(0x410) as i8) % 4;
        step = k as i16 as u16;
        b.records.get_mut(slot).set_u8(0x410, (k + 1) as u8);
    }
    if v & 0x200 != 0 {
        let k = i32::from(b.records.get(slot).u8_at(0x410) as i8) % 2;
        step = k as i16 as u16;
        b.records.get_mut(slot).set_u8(0x410, (k + 1) as u8);
    }
    let special = b.formation_byte(3);
    if v & 0x400 != 0 {
        step = u16::from(special & 1);
    }
    if v & 0x800 != 0 && special != 0 {
        step = 8;
    }
    let k = (v & 0xff).wrapping_add(step);
    match v & 0xf000 {
        0x1000 => 0,
        0x2000 => u32::from(k) | 0x8000_0000,
        _ => {
            let lead = usize::from(b.records.get(slot).u8_at(0x14));
            let l = b.records.get(lead);
            if l.u8_at(0xf2c) != 0 && k < 0x20 { l.u32_at(0xeac + 4 * usize::from(k)) } else { 0 }
        }
    }
}

/// 7981e0(entry, 2, worker): the battle event entry requested from a native (space 0x3e below 8, 0x3f for
/// 8–0x17; system_01's too with 7986a0); the worker that takes it.
fn battle_event_request(b: &mut Battle, c: &mut NativeCall<'_>, entry: i32) -> Option<usize> {
    use super::scripts::Target;
    if !(0..0x18).contains(&entry) {
        return None;
    }
    let e = entry as usize;
    b.globals.event_late = entry >= 8;
    let (owner, targets) = if entry < 8 {
        (Target::BattleScript(1), vec![(Target::BattleScript(1), 0x3e, e)])
    } else if b.system_motions() {
        (
            Target::BattleScript(0),
            vec![(Target::BattleScript(1), 0x3f, e), (Target::BattleScript(0), 0x3f, e)],
        )
    } else {
        (Target::BattleScript(1), vec![(Target::BattleScript(1), 0x3f, e)])
    };
    let space = if entry < 8 { 0x3e } else { 0x3f };
    super::scripts::request_from_native(b, c.effects, owner, space, &targets)
}
