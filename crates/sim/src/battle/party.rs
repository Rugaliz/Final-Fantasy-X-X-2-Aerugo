//! The party's own commands' effects (MsInsertCommandCue's: Switch, Escape, Flee, Weapon, Armor) and what the
//! end of a command does with them (MsMagicEffectEnd's +0xdea), MsExchangeChr, MsSetEscapeFlag.

use super::Battle;
use super::records::{self as r, Fields};
use crate::field::rng_streams::RngStreams;

/// What the end of a command does (+0xdea).
pub mod after {
    pub const ESCAPE: u8 = 4;
    pub const FLEE: u8 = 5;
    pub const SWITCHED_OUT: u8 = 6;
    pub const RAISED: u8 = 7;
}

/// MsSetEscapeFlag: escaped (off the field) or back.
pub fn set_escaped(b: &mut Battle, slot: usize, escaped: bool) {
    let rec = b.records.get_mut(slot);
    rec.set_u8(r::ESCAPED, u8::from(escaped));
    rec.set_u8(r::ACTIVE, u8::from(!escaped));
    if !escaped {
        super::natives::set_visible(b, slot, 1, 1);
    }
}

/// 78a780: whether an escape works: the battle's rule (DAT c9ff: 1 never, 2 always; 7xxx native, 0 otherwise)
/// and a roll on the slot's damage stream above 190 of 256 fails it.
fn escape_works(b: &Battle, slot: usize, random: &mut RngStreams) -> bool {
    let rule = b.globals.escape_rule;
    let roll = random.next(super::setup::damage_stream(&b.records, slot));
    !(rule == 1 || (roll & 0xff > 0xbe && rule != 2))
}

/// 7b1090: an escape counts toward overdrive mode 0xc.
fn escape_counts(b: &mut Battle, save: &mut [u8], slot: usize) {
    super::overdrive::count_mode(b, save, slot, 0xc, false);
    if b.records.get(slot).u8_at(r::OVERDRIVE_MODE) == 0xc {
        super::overdrive::charge(b, save, slot, 10);
    }
}

/// MsInsertCommandCue, the command's own effect for the party's special commands (`id`, the chosen `second`
/// id): Switch (0x3002) exchanges the two; Escape (0x3003) rolls; Weapon / Armor (0x3004 / 0x3005) mark the
/// change (7ad940); Flee (0x3018) the whole front line. (The motions and cameras the commands pick: commands.rs
/// `special_motion`.)
pub fn command_effect(
    b: &mut Battle,
    save: &mut [u8],
    slot: usize,
    id: u32,
    second: u16,
    random: &mut RngStreams,
) {
    match id & 0xffff {
        0x3002 => {
            b.globals.positions_wait = true;
            b.records.get_mut(slot).set_u8(r::AFTER_COMMAND, after::SWITCHED_OUT);
            exchange(b, slot as u8, second as u8, 0, false);
        }
        0x3003 => {
            if escape_works(b, slot, random) {
                escape_counts(b, save, slot);
                let rec = b.records.get_mut(slot);
                rec.set_u8(0x41c, 0);
                let v = rec.u16_at(r::STATUS) & 0xfff7;
                rec.set_u16(r::STATUS, v);
                rec.set_u8(r::AFTER_COMMAND, after::ESCAPE);
                // MsGetDirMode: +0x49c the heading from its place (7956e0) to its escaping place.
                let to = super::places::escape_place(b, slot);
                let here = super::places::chr_place(b, slot);
                let h = super::places::polar(to, Some(here)).0;
                b.records.get_mut(slot).set_f32(0x49c, super::natives::near_angle(0.0, h));
            }
        }
        0x3004 | 0x3005 => {
            let rec = b.records.get_mut(slot);
            if rec.u8_at(r::EFFECT_STATE) == 0 {
                rec.set_u8(r::EQUIP_KIND, ((id & 0xffff) - 0x3004) as u8);
                rec.set_u8(r::EFFECT_STATE, 8);
                rec.set_u16(r::EQUIP_NEW, second & 0xfff);
            }
        }
        0x3117 | 0x3118 => {
            // A summon owes no end camera (DAT c023).
            b.globals.camera_end_owed = false;
            summon(b, save, slot as u8, second as u8);
        }
        0x3018 => {
            b.globals.positions_wait = true;
            let rec = b.records.get_mut(slot);
            let v = rec.u16_at(r::STATUS) & 0xfff7;
            rec.set_u16(r::STATUS, v);
            rec.set_u8(r::AFTER_COMMAND, after::FLEE);
            // 7ada60: the front line counts the escape.
            for i in 0..7 {
                let s = b.front_line[i];
                if s == 0xff {
                    continue;
                }
                let s = usize::from(s);
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41c, 0);
                if rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(r::DEATH_STATE) == 0 && rec.u8_at(r::FALLING) == 0 {
                    escape_counts(b, save, s);
                    let rec = b.records.get_mut(s);
                    let v = rec.u8_at(0x4fd).wrapping_add(3);
                    rec.set_u8(0x4fd, v);
                    // The flee motion (7ab360(s, 0x12, wait, 1, 1)), then 7ac650: the places kept (+0x509..).
                    let q = super::moves::MotionRequest {
                        slot: s as u8,
                        motion: 0x12,
                        wait: true,
                        command_wait: 1,
                        mode: 1,
                    };
                    b.motion_requests.push(super::moves::Deferred::Motion(q));
                    let rec = b.records.get_mut(s);
                    for i in 0..3 {
                        let v = rec.u8_at(0x4fc + i);
                        rec.set_u8(0x509 + i, v);
                    }
                }
            }
        }
        _ => {}
    }
}

/// The equipment change, once the character has put the old piece away (its effect's state 9): the new piece is
/// worn (in the save and the record), the stats are asked for again, and a piece of another model is read; the
/// effect goes on (state 10) once that is in.
pub fn equipment_change(b: &mut Battle, save: &mut [u8], slot: usize) {
    let rec = b.records.get(slot);
    let kind = usize::from(rec.u8_at(r::EQUIP_KIND) & 1);
    let new = usize::from(rec.u16_at(r::EQUIP_NEW) & 0xfff);
    let model = |piece: u8| super::bodies::equipment_model(save, piece);
    let (before, after) = (model(rec.u8_at(r::WEAPON + kind)), model(new as u8));
    crate::stats::equip(save, slot as u8, kind as i32, new as u32);
    let rec = b.records.get_mut(slot);
    rec.set_u8(r::WEAPON + kind, new as u8);
    rec.set_u8(r::EFFECT_STATE, 10);
    rec.set_u32(0xf8c, 0);
    b.save_param_requests.push(slot);
    if before == after {
        b.records.get_mut(slot).set_u8(0xdfd, 0);
        super::bodies::weapon_fade_in(b, slot, kind, 8);
        return;
    }
    b.records.get_mut(slot).set_u8(0xdfd, 1);
    let w = super::bodies::weapon_slot(slot, kind);
    if b.bodies.slots.get_mut(w).and_then(Option::take).is_some() {
        b.et_calls.push(crate::et::status::EtCall::Dispose(w as u8));
    }
    if kind == 0 {
        super::effects::weapon_free(b, slot);
    }
    b.records.get_mut(w).set_u32(4, u32::from(after));
    super::bodies::cue_weapons(b, save, slot, 1 << kind);
    if kind == 0 && b.read_cue.len() < 0x20 {
        let s = slot as u8;
        b.read_cue.push(super::ReadCueEntry { kind: 3, slot: s, other: s, file: 0, process: 9 });
    }
}

/// MsExchangeChr: `out` leaves the field for `into` (mode 0 a switch; above 0 an aeon called, below 0 one
/// returning): `out` off the field with its inputs dropped and its links ended, the front line and the
/// reserve order exchanged; `into` on the field in `out`'s place, its first turn put in right after `out`'s.
pub fn exchange(b: &mut Battle, out: u8, into: u8, mode: i32, started: bool) {
    let out_present = out != 0xff && b.records.get(usize::from(out)).u8_at(r::IN_BATTLE) != 0;
    if out_present {
        let o = usize::from(out);
        super::effects::weapon_free(b, o);
        let rec = b.records.get_mut(o);
        for (to, from) in [(0x501, 0x50a), (0x500, 0x509), (0x502, 0x50b)] {
            let v = rec.u8_at(from);
            rec.set_u8(to, v);
        }
        if rec.u8_at(r::ESCAPED) == 0 {
            rec.set_u8(r::ACTIVE, 0);
            rec.set_u8(0xdf8, 1);
            rec.set_u8(0x41c, 0);
            for s in 0..r::FULL_SLOTS {
                let h = b.records.get_mut(s);
                if h.u16_at(r::STATUS) & 0x400 != 0 && usize::from(h.u8_at(0x5c4)) == o {
                    let v = h.u16_at(r::STATUS) & 0xfbff;
                    h.set_u16(r::STATUS, v);
                }
            }
            super::turn_status::link_ends(b, o);
            super::commands::drop_inputs(b, out, true);
            let rec = b.records.get_mut(o);
            let motion = if mode < 1 {
                let v = rec.u8_at(0x4fd).wrapping_add(3);
                rec.set_u8(0x4fd, v);
                rec.set_u8(0x436, 0);
                0x12
            } else {
                // An aeon called: the summoner steps back (no push, 7968e0(−1)) to its place by the aeon (kind
                // 0xc, the aeon's set and slot), its facing mode (MsSetDirThetaMode), the aeon's battle facing.
                rec.set_u8(0xdcb, 1);
                rec.set_u8(0x1a, 1);
                super::bodies::set_push_weight(b, o, -1);
                b.globals.called_aeon = into;
                b.globals.summoner = out;
                let a = b.records.get(usize::from(into)).to_vec();
                let rec = b.records.get_mut(o);
                rec.set_u8(0x4fc, a.u8_at(0x4fc));
                rec.set_u8(0x4fd, 0xc);
                rec.set_u8(0x4fe, into);
                super::places::set_dir_theta_mode(b, o);
                if into != 0xff {
                    let k = (a.u8_at(0x511) as i8) as isize;
                    let at = (0x514 + 4 * k).max(0) as usize;
                    b.records.get_mut(o).set_u32(0x518, a.u32_at(at));
                }
                3
            };
            // Its motion (7ab360 with a wait, command wait 1, mode 1), then 7ac650: its places kept.
            let q = super::moves::MotionRequest { slot: out, motion, wait: true, command_wait: 1, mode: 1 };
            b.motion_requests.push(super::moves::Deferred::Motion(q));
            let rec = b.records.get_mut(o);
            for i in 0..3 {
                let v = rec.u8_at(0x4fc + i);
                rec.set_u8(0x509 + i, v);
            }
        }
        if let Some(f) = b.front_line.iter_mut().find(|s| **s == out) {
            *f = into;
        }
        if let Some(f) = b.reserve_order.iter_mut().take(0x11).find(|s| **s == into) {
            *f = out;
        }
    }
    if into == 0xff || b.records.get(usize::from(into)).u8_at(r::IN_BATTLE) == 0 {
        return;
    }
    let i = usize::from(into);
    if b.records.get(i).u8_at(r::ESCAPED) == 0 {
        if mode < 1 && out_present {
            let o = b.records.get(usize::from(out)).to_vec();
            let rec = b.records.get_mut(i);
            rec.set_u8(0x4fc, o.u8_at(0x500));
            rec.set_u8(0x4fd, o.u8_at(0x501));
            rec.set_u8(0x4fe, o.u8_at(0x502));
            rec.set_u8(0x4ff, o.u8_at(0x4ff));
            rec.set_u32(0x514, o.u32_at(0x514));
            rec.set_u32(0x518, o.u32_at(0x518));
            rec.set_u8(0x3f8, o.u8_at(0x3f8));
            rec.set_u8(r::CTB, 0);
        }
        // 7ac650: its places kept.
        let rec = b.records.get_mut(i);
        for k in 0..3 {
            let v = rec.u8_at(0x4fc + k);
            rec.set_u8(0x509 + k, v);
        }
        rec.set_u8(r::ACTIVE, 1);
        rec.set_u8(0xdf8, 0);
        if mode < 1 {
            if i < r::PARTY_SLOTS {
                b.spoils.appeared[i] = true;
            }
            let rec = b.records.get_mut(i);
            if mode < 0 {
                rec.set_u8(0xdcb, 0);
                rec.set_u8(0x1a, 0);
                super::bodies::set_body_hit(b, i, 3, 1);
                super::places::set_dir_theta_mode(b, i);
                super::display::status_display(b, i);
            } else {
                rec.set_u8(0x3d, 1);
            }
        } else {
            // 7b06e0: after a Grand Summon (DAT ca03) the aeon keeps its charge for later (+0x5be) and comes in
            // full (+0x5bc = +0x5bd), marked (+0x5bf).
            if b.globals.grand_summon {
                let kept = rec.u8_at(0x5bc);
                rec.set_u8(0x5be, kept);
                let all = rec.u8_at(r::OVERDRIVE_MAX);
                rec.set_u8(0x5bc, all);
                rec.set_u8(0x5bf, 1);
            }
            rec.set_u8(0x1e, 0);
            rec.set_u8(0x43d, 4);
        }
    } else {
        let rec = b.records.get_mut(i);
        for k in 0..3 {
            let v = rec.u8_at(0x4fc + k);
            rec.set_u8(0x509 + k, v);
        }
    }
    // The newcomer's reads (7ad3f0): its weapons (3), its chr data (0, its model +4) and its motion file (2, +8)
    // ending in its read process (none returning, 6 switched in, 8 an aeon called, 10 escaped).
    let process = if b.records.get(i).u8_at(r::ESCAPED) != 0 {
        10
    } else if mode < 0 {
        0
    } else if mode == 0 {
        6
    } else {
        8
    };
    let rec = b.records.get(i);
    let (model, motions) = (rec.u32_at(r::MODEL) as u16, rec.u32_at(r::BATTLE_MODEL) as u16);
    for (kind, file, process) in [(3, 0, 0), (0, model, 0), (2, motions, process)] {
        if b.read_cue.len() < 0x20 {
            b.read_cue.push(super::ReadCueEntry { kind, slot: into, other: into, file, process });
        }
    }
    // MsBtlReadCueRegistWeapon(the newcomer, both pieces).
    if b.read_cue.len() < 0x20 {
        b.read_cue.push(super::ReadCueEntry {
            kind: super::ReadCueEntry::WEAPONS,
            slot: into,
            other: 3,
            file: 0,
            process: 0,
        });
    }
    if out != 0xff && mode >= 0 {
        b.records.get_mut(i).set_u8(0x716, 1);
        super::turns::insert_input(b, into, 0, 1, 0, out, started);
    }
}

/// MsMagicEffectEnd's end of a command, by +0xdea: an escape (4) takes the record off the field, a flee (5)
/// everyone in the party, a switch (6) frees the one switched out (MsBtlChrFree(slot, 0xc));
/// 7 waits for the places to settle (DAT c9f5). Then +0xde9 / +0xdea, +0xf5e, +0xe0f, +0xe1a are reset.
pub fn command_end(scripts: &mut super::scripts::BattleScripts, b: &mut Battle, slot: usize) {
    match b.records.get(slot).u8_at(r::AFTER_COMMAND) {
        after::ESCAPE => set_escaped(b, slot, true),
        after::FLEE => {
            for s in 0..r::PARTY_SLOTS {
                set_escaped(b, s, true);
            }
        }
        after::SWITCHED_OUT => super::bodies::free(scripts, b, slot, 0xc),
        after::RAISED => b.globals.positions_wait = true,
        2 => return_summon(scripts, b, false),
        3 => return_summon(scripts, b, true),
        1 => {
            // DAT ca10 cleared, MsSetChrPosAfterSummon(the summoner), the aeon's motion entry 0xc (7a07b0).
            b.globals.party_away = false;
            b.globals.aeon_entering = false;
            let summoner = b.globals.summoner;
            if usize::from(summoner) < r::FULL_SLOTS {
                positions_after_summon(b, usize::from(summoner));
            }
            let aeon = b.globals.called_aeon;
            b.motion_requests.push(super::moves::Deferred::Entry { slot: aeon, entry: 0xc });
        }
        _ => {}
    }
    let rec = b.records.get_mut(slot);
    rec.set_u16(r::TURN_ENDS_AT_HITS, 0);
    rec.set_u8(r::DAMAGE_FLAGS, 0);
    rec.set_u8(0xe0f, 1);
    rec.set_u16(r::HIT_SOUND, 0xffff);
    if rec.u32_at(0x4ac) & 0x1_0000 != 0 {
        // 7968e0(1): the record's push weight back.
        super::bodies::set_push_weight(b, slot, 1);
    }
    let rec = b.records.get_mut(slot);
    if rec.u8_at(r::EFFECT_STATE) != 0 {
        // MsEffectFree.
        rec.set_u8(r::EFFECT_STATE, 0);
    }
}

/// 7adf90: `summoner` calls `aeon`: who was on the field is kept (+0xdc9) and the party as it is (to return
/// to), the rest of the front line leaves, then the aeon (the Magus Sisters all three) comes in for the
/// summoner (MsExchangeChr's summon branch); the monsters face it (MsDefenseEndProcess).
pub fn summon(b: &mut Battle, save: &mut [u8], summoner: u8, aeon: u8) {
    b.globals.aeon_out = true;
    for s in 0..r::PARTY_SLOTS {
        let rec = b.records.get_mut(s);
        let v = rec.u8_at(r::ACTIVE);
        rec.set_u8(0xdc9, v);
    }
    let mut reserve = [0xffu8; 0x11];
    reserve.copy_from_slice(&b.reserve_order[..0x11]);
    b.called_from = (b.front_line, reserve);
    for i in 0..7 {
        let s = b.front_line[i];
        if s != summoner && s != 0xff {
            exchange(b, s, 0xff, 0, false);
        }
    }
    b.records.get_mut(usize::from(aeon)).set_u8(0x6d1, summoner);
    if (0xf..=0x11).contains(&aeon) {
        exchange(b, summoner, aeon, 1, false);
        for s in 0xf..0x12u8 {
            // (The three are the front line's first places.)
            b.front_line[usize::from(s - 0xf)] = s;
            if s != aeon {
                b.records.get_mut(usize::from(s)).set_u8(0x6d1, summoner);
                exchange(b, 0xff, s, 1, false);
            }
        }
    } else {
        exchange(b, summoner, aeon, 1, false);
    }
    defense_end(b);
    entrance(b, save, aeon, summoner, 0);
}

/// MsReturnSummon: the aeons go (their overdrives back from the call, MsUseChrMpLimit; with `raise` a fallen
/// one stands first; off the field, their inputs dropped, freed), the party as it was comes back (7aeec0,
/// 7adf10: the summoner as it stands, the others run in like ones switched in), the monsters face again.
pub fn return_summon(scripts: &mut super::scripts::BattleScripts, b: &mut Battle, raise: bool) {
    if b.globals.called_aeon == 0 {
        return;
    }
    let special = b.special();
    for i in 0..7 {
        let s = b.front_line[i];
        if s == 0xff {
            continue;
        }
        let rec = b.records.get_mut(usize::from(s));
        if rec.u8_at(0x5bf) != 0 {
            rec.set_u8(0x5bf, 0);
            let v = rec.u8_at(0x5be);
            rec.set_u8(r::OVERDRIVE, v);
        }
        if raise && rec.i32_at(r::HP) < 1 {
            super::turn_status::relife(rec, false, special);
            super::turn_status::relife_body(b, usize::from(s));
        }
        // 7ae0a0.
        b.records.get_mut(usize::from(s)).set_u8(r::ACTIVE, 0);
        super::commands::drop_inputs(b, s, false);
        if b.globals.poisoned == s {
            b.globals.poisoned = 0xff;
        }
        if b.bodies.get(usize::from(s)).is_some() {
            super::bodies::free(scripts, b, usize::from(s), 7);
        }
    }
    restore_called_from(b);
    let summoner = b.globals.summoner;
    for i in 0..7 {
        let s = b.front_line[i];
        if s == 0xff {
            continue;
        }
        let rec = b.records.get_mut(usize::from(s));
        for (to, from) in [(0x4fc, 0x500), (0x4fd, 0x501), (0x4fe, 0x502)] {
            let v = rec.u8_at(from);
            rec.set_u8(to, v);
        }
        exchange(b, 0xff, s, if s == summoner { -1 } else { 0 }, false);
    }
    defense_end(b);
    b.globals.positions_wait = true;
    b.globals.called_aeon = 0;
    b.globals.summoner = 0xff;
}

/// 7aeec0: with an aeon out (DAT c9e7, cleared) the front line and the reserve order kept at the call come back.
pub fn restore_called_from(b: &mut Battle) {
    if b.globals.aeon_out {
        b.globals.aeon_out = false;
        let (front, reserve) = b.called_from;
        b.front_line = front;
        b.reserve_order[..0x11].copy_from_slice(&reserve);
    }
}

/// MsDefenseEndProcess: the monsters on the field, standing, face the party again: their facing mode
/// (MsSetDirThetaMode), +0x41c, with an aeon out (DAT c9e7 as it began) +0x518 toward the field's centres
/// (MsCalcChrDir), then motion 0 (7ab360 mode 1, no wait).
fn defense_end(b: &mut Battle) {
    let aeon_out = b.globals.aeon_out;
    for s in r::FIRST_MONSTER..0x1c {
        let rec = b.records.get(s);
        if rec.u8_at(r::IN_BATTLE) != 0
            && rec.u8_at(r::ESCAPED) == 0
            && (rec.u8_at(r::ACTIVE) != 0 || rec.u8_at(r::COUNTS_AS_ACTIVE) != 0)
            && rec.u8_at(r::DEATH_STATE) == 0
            && rec.u8_at(0x512) == 0
        {
            super::places::set_dir_theta_mode(b, s);
            b.records.get_mut(s).set_u8(0x41c, 1);
            if aeon_out {
                let f = super::places::calc_chr_dir(b, s);
                b.records.get_mut(s).set_f32(0x518, f);
            }
            let q = super::moves::MotionRequest {
                slot: s as u8,
                motion: 0,
                wait: false,
                command_wait: 0,
                mode: 1,
            };
            b.motion_requests.push(super::moves::Deferred::Motion(q));
        }
    }
}

/// 7af060: an aeon's effect for its entrance (`mode` 0: the full one, or the short one once the full one was seen
/// (chr_knows_command: its Summon Aeon command, 0x3100), unless the save asks for full ones, +0x3d0c bit 11), its
/// return with a raise (1) or its dismissal (2); with the music bit and what the command's end does (1, 3, 2).
fn entrance_effect(save: &[u8], aeon: usize, mode: u8) -> (u16, u8, u8) {
    let Some(e) = crate::traced_tables::AEON_ENTRANCES.get(aeon.wrapping_sub(8)) else { return (0, 0, 0) };
    let at = |k: usize| (u16::from_le_bytes([e[4 * k], e[4 * k + 1]]), e[4 * k + 2]);
    match mode {
        0 => {
            let full = save.u32_at(SAVE_OPTIONS) & 0x800 != 0;
            let seen = super::effects::knows_command(save, aeon, 0x3100);
            let k = usize::from(!full && seen);
            let (v, m) = at(k);
            (v, m, 1)
        }
        1 => {
            let (v, m) = at(2);
            (v, m, 3)
        }
        _ => {
            let (v, m) = at(3);
            (v, m, 2)
        }
    }
}

/// The save's option bits (+0x3d0c).
const SAVE_OPTIONS: usize = 0x3d0c;

/// 7ae1a0: the aeon's entrance (`mode` 0), return with a raise (1) or dismissal (2), as its command 0x3100 on
/// `by`: the kernel record patched (its effect +0x10 / +0x12, the fallen as targets +0x1a bit 6, +0x1c bit 27
/// and the music bit 30, its motion +0x15: 0x11, 2, 0x16), an input right after `by`'s (started) and the
/// command after `by`'s current one, its end kind in +6; the entrance swaps the party lists while it plays
/// (7ade10).
pub fn entrance(b: &mut Battle, save: &mut [u8], aeon: u8, by: u8, mode: u8) {
    let (effect, music, end_kind) = entrance_effect(save, usize::from(aeon), mode);
    b.records.get_mut(usize::from(aeon)).set_u8(0xdf2, 0);
    if let Some(t) = b.tables.as_mut()
        && let Some(k) = std::sync::Arc::make_mut(t).command.record_bytes_mut(0x100)
    {
        let v = k.u16_at(0x1a) | 0x40;
        k.set_u16(0x1a, v);
        let f = k.u32_at(0x1c);
        let f = ((u32::from(music) << 30 ^ f) & 0x4000_0000 ^ f) | 0x800_0000;
        k.set_u32(0x1c, f);
        k.set_u16(0x10, effect);
        k.set_u16(0x12, effect);
        k.set_u8(0x15, [0x11, 2, 0x16][usize::from(mode.min(2))]);
    }
    let mut priority = 0u8;
    if mode == 0 {
        swap_party(b);
        b.globals.aeon_entering = true;
    } else if mode == 2 && b.records.get(usize::from(aeon)).u8_at(0x3f9) != 0 {
        priority = 0x40;
    }
    let mut record = [0u8; super::commands::COMMAND_SIZE];
    record[3] = 1;
    record.set_u16(8, 0x3100);
    record.set_u32(0x10, 1 << (by & 0x1f));
    super::turns::insert_input(b, aeon, priority, 0, 1, by, true);
    super::commands::insert_command(b, save, aeon, &record, end_kind, priority, 1, 0, by);
}

/// 7ade10: the front line, the reserve order and who is on the field (+0xdc8 / +0xdc9) traded with the ones
/// kept at the call.
pub fn swap_party(b: &mut Battle) {
    let (front, reserve) = b.called_from;
    let mut kept = [0xffu8; 0x11];
    kept.copy_from_slice(&b.reserve_order[..0x11]);
    b.called_from = (b.front_line, kept);
    b.front_line = front;
    b.reserve_order[..0x11].copy_from_slice(&reserve);
    for s in 0..r::PARTY_SLOTS {
        let rec = b.records.get_mut(s);
        let (a, k) = (rec.u8_at(r::ACTIVE), rec.u8_at(0xdc9));
        rec.set_u8(r::ACTIVE, k);
        rec.set_u8(0xdc9, a);
    }
}

/// MsSetChrPosAfterSummon (7ac6a0, the entrance's end, +0xdea 1)(aeon): each of the front line faces back
/// (msSetEndDir), its waiting states cleared (+0x508, +0x6df, +0x42e, +0x415), set at its battle place
/// (MsSetChrPosReset) facing its battle facing (MsSetBtlPosReset), shown (MsSetChrVisibleAppear) with its status
/// display (79eff0); the summoner: body hit part 3 off, faces back, kind 0xd (+0x4fd) and its places kept
/// (7ac650), its sound faded (7a00d0, the sound layer's), its push weight back (7968e0(1)); with no aeon (+4 one
/// of 0x3001–0x3004, 0x3006–0x300b) in the front line it plays motion 1, else it turns back (+0x41c) at its
/// battle place and plays motion 0 (7ab360 with the wait, mode 1).
fn positions_after_summon(b: &mut Battle, summoner: usize) {
    let mut no_aeon = true;
    for i in 0..7 {
        let s = b.front_line[i];
        if s == 0xff {
            continue;
        }
        let s = usize::from(s);
        end_dir(b, s);
        if matches!(b.records.get(s).u32_at(4), 0x3001..=0x3004 | 0x3006..=0x300b) {
            no_aeon = false;
        }
        let rec = b.records.get_mut(s);
        for at in [0x508, 0x6df, 0x42e, 0x415] {
            rec.set_u8(at, 0);
        }
        let p = super::places::battle_place(b, s);
        super::places::reset_body_place(b, s, p);
        let f = super::places::battle_facing(b.records.get(s));
        super::places::set_facing(b, s, f);
        super::natives::set_visible(b, s, 1, 1);
        super::display::status_display(b, s);
    }
    super::bodies::set_body_hit(b, summoner, 3, 0);
    end_dir(b, summoner);
    let rec = b.records.get_mut(summoner);
    rec.set_u8(0x4fd, 0xd);
    for k in 0..3 {
        let v = rec.u8_at(0x4fc + k);
        rec.set_u8(0x509 + k, v);
    }
    let sound = b.records.get(summoner).u16_at(0xf76);
    super::sounds::reg_fade(b, u32::from(sound), 0x14);
    super::bodies::set_push_weight(b, summoner, 1);
    let motion = if no_aeon {
        1
    } else {
        b.records.get_mut(summoner).set_u8(0x41c, 1);
        let p = super::places::battle_place(b, summoner);
        super::places::reset_body_place(b, summoner, p);
        0
    };
    let q =
        super::moves::MotionRequest { slot: summoner as u8, motion, wait: true, command_wait: 0, mode: 1 };
    b.motion_requests.push(super::moves::Deferred::Motion(q));
}

/// msSetEndDir (793260): the record faces back: +0x49c its battle facing + π.
pub(super) fn end_dir(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    let f = (f64::from(super::places::battle_facing(rec)) + f64::from(std::f32::consts::PI)) as f32;
    rec.set_f32(0x49c, f);
}

/// MsCheckCommandCue2: no command of the slot with this priority (`priority` & 0xf0, +7) is queued.
fn no_queued(b: &Battle, slot: u8, priority: u8) -> bool {
    !b.commands.cue.iter().any(|c| c[0] == slot && c[7] & 0xf0 == priority & 0xf0)
}

/// MsInsertBtlCommand: a command that cuts in: its input after `after`'s (7b2300, started) and the command
/// after `after`'s current one (7b0a30, `priority` in +7, `kind` in +1); without room the input goes again.
pub fn insert_battle_command(
    b: &mut Battle,
    save: &mut [u8],
    record: &[u8; 0x48],
    priority: u8,
    kind: u8,
    after: u8,
) {
    let slot = record[0];
    if usize::from(slot) >= r::FULL_SLOTS || kind > 1 {
        return;
    }
    if super::turns::insert_input(b, slot, priority, 0, kind, after, true)
        && !super::commands::insert_command(b, save, slot, record, 0, priority, kind, 0, after)
    {
        let current = b.records.get(usize::from(slot)).u8_at(r::INPUT_INDEX);
        super::commands::delete_input(b, Some(save), slot, usize::from(current), false, false);
    }
}

/// 7b26d0: `user` uses `item` (Item, 0x3001) on `target`, cutting in after `after`.
fn auto_item(b: &mut Battle, save: &mut [u8], user: u8, target: u8, after: u8, item: u16, priority: u8) {
    let mut record = [0u8; 0x48];
    record[0] = user;
    record[3] = 1;
    record.set_u16(8, 0x3001);
    record.set_u16(10, item);
    record.set_u32(0x10, 1 << (target & 0x1f));
    insert_battle_command(b, save, &record, priority, 1, after);
}

/// 7b2740 for Auto-Life: the fallen record's command 0x311f on itself, cutting in after its killer.
pub fn auto_life(b: &mut Battle, save: &mut [u8], slot: u8, killer: u8) {
    let mut record = [0u8; 0x48];
    record[0] = slot;
    record[3] = 1;
    record.set_u16(8, 0x311f);
    record.set_u16(10, 0xff);
    record.set_u32(0x10, 1 << (slot & 0x1f));
    insert_battle_command(b, save, &record, 0x40, 1, killer);
}

/// MsAutoPhenixProcess: a fallen character (with a Phoenix Down held) or monster is raised by the first of
/// its side standing, able to act, with Auto-Phoenix (ability word bit 12), using a Phoenix Down (0x2006).
pub fn auto_phoenix(b: &mut Battle, save: &mut [u8], fallen: u8, killer: u8) -> bool {
    let (first, end) = if r::is_monster_slot(usize::from(fallen)) {
        (r::FIRST_MONSTER, 0x1c)
    } else {
        if crate::items::item_count(save, 0x2006) < 1 {
            return false;
        }
        (0, 0x14)
    };
    let Some(user) = (first..end).find(|&s| {
        let rec = b.records.get(s);
        rec.u8_at(r::DEATH_STATE) == 0
            && rec.u16_at(r::ABILITY_WORDS) & 0x1000 != 0
            && super::hits::can_act(rec, true, true, true)
    }) else {
        return false;
    };
    auto_item(b, save, user as u8, fallen, killer, 0x2006, 0x30);
    true
}

/// MsAutoCureProcess (Auto-Med, ability word bit 11): statuses the hit newly set (poison 8, zombie 2, the
/// counters +0x60a and +0x609), not auto ones, are cured by the record itself if it can act: two or more with
/// a Remedy (0x200f), else Antidote (0x200a), Holy Water (0x200e), Eye Drops (0x200c), Echo Screen (0x200d), or
/// a Remedy for any of them; none queued yet with priority 0x10.
pub fn auto_med(b: &mut Battle, save: &mut [u8], slot: u8, attacker: u8, before: (u16, u8, u8)) {
    if !no_queued(b, slot, 0x10) {
        return;
    }
    let rec = b.records.get(usize::from(slot));
    let (status, auto, auto_counters) =
        (rec.u16_at(r::STATUS), rec.u8_at(r::AUTO_STATUSES), rec.u8_at(r::AUTO_COUNTERS));
    let poison = status & 8 != 0 && before.0 >> 3 & 1 == 0 && auto & 8 == 0;
    let zombie = status & 2 != 0 && before.0 >> 1 & 1 == 0 && auto & 2 == 0;
    let dark = rec.u8_at(0x60a) != 0 && before.1 == 0 && auto_counters & 4 == 0;
    let silence = rec.u8_at(0x609) != 0 && before.2 == 0 && auto_counters & 2 == 0;
    let n = [poison, zombie, dark, silence].iter().filter(|&&v| v).count();
    if n == 0 || !super::hits::can_act(rec, true, true, true) {
        return;
    }
    let held = |id: u16| crate::items::item_count(save, id) >= 1;
    let (item, k) = if n >= 2 && held(0x200f) {
        (0x200f, 5)
    } else if poison && held(0x200a) {
        (0x200a, 1)
    } else if zombie && held(0x200e) {
        (0x200e, 2)
    } else if dark && held(0x200c) {
        (0x200c, 3)
    } else if silence && held(0x200d) {
        (0x200d, 4)
    } else if held(0x200f) {
        (0x200f, 5)
    } else {
        return;
    };
    auto_item(b, save, slot, slot, attacker, item, k + 0x10);
}

/// MsAutoPotionProcess (Auto-Potion, ability word bit 10, after HP damage): at half its maximum HP or below, a
/// record that can act drinks a Potion, else a Hi-Potion, else an X-Potion; none queued yet with priority 0x20.
pub fn auto_potion(b: &mut Battle, save: &mut [u8], slot: u8, attacker: u8) {
    let rec = b.records.get(usize::from(slot));
    if rec.u32_at(r::MAX_HP) >> 1 < rec.u32_at(r::HP) {
        return;
    }
    if !no_queued(b, slot, 0x20) || !super::hits::can_act(rec, true, true, true) {
        return;
    }
    let held = |id: u16| crate::items::item_count(save, id) >= 1;
    let (item, k) = if held(0x2000) {
        (0x2000, 1)
    } else if held(0x2001) {
        (0x2001, 2)
    } else if held(0x2002) {
        (0x2002, 3)
    } else {
        return;
    };
    auto_item(b, save, slot, slot, attacker, item, k + 0x20);
}

/// Any command id's record (79a4b0 for the ids that have one: items, commands, the monsters' magic).
pub(super) fn any_command(b: &Battle, id: u32) -> Option<Vec<u8>> {
    let t = b.tables.as_ref()?;
    super::hits::command_record(t, &[id as u8, (id >> 8) as u8, 0xff, 0]).map(|(c, _)| c)
}

/// 799610: whether every target the command had is still on the field and targetable, standing (or the command
/// takes the fallen, +0x1a bit 6). (Inverted as the original returns it: true when one is not.)
fn targets_gone(b: &Battle, targets: u32, cmd: &[u8]) -> bool {
    let (mut n, mut ok) = (0, 0);
    for s in 0..r::FULL_SLOTS {
        if targets >> s & 1 == 0 {
            continue;
        }
        n += 1;
        let rec = b.records.get(s);
        if rec.u8_at(r::ACTIVE) != 0
            && rec.u8_at(r::TARGETABLE) != 0
            && (rec.u8_at(r::DEATH_STATE) == 0 || cmd.u16_at(0x1a) >> 6 & 1 != 0)
        {
            ok += 1;
        }
    }
    n < 1 || ok < n
}

/// 7995c0: whether the first target is on the user's side (true with none).
fn own_side(slot: u8, targets: u32) -> bool {
    (0..r::FULL_SLOTS)
        .find(|&s| targets >> s & 1 != 0)
        .is_none_or(|s| r::is_monster_slot(s) == r::is_monster_slot(usize::from(slot)))
}

/// MsGetChrGroup: the record's group (+0x504 & 7; 0 past the records).
pub(crate) fn chr_group(b: &Battle, s: usize) -> u8 {
    if s < r::FULL_SLOTS { b.records.get(s).u8_at(0x504) & 7 } else { 0 }
}

/// 799790(slot, id, side): the slots the command can reach (MsGetCommandTarget2) on a side: negative, the
/// command's own (+0x1a bit 1 clear: the user's); with 0x200 the low byte as the target expression; else 0 the
/// other side, 1 the user's (swapped for a monster). With 0x100 the user itself is left out.
pub(super) fn reach_targets(b: &Battle, slot: u8, id: u32, side: i32) -> u32 {
    let Some(cmd) = any_command(b, id) else { return 0 };
    let mut side = side;
    let target = if side < 0 {
        side = i32::from(!cmd.u8_at(0x1a) >> 1 & 1);
        None
    } else if side & 0x200 != 0 {
        Some(side & 0xff)
    } else {
        None
    };
    let target = target.unwrap_or_else(|| {
        let own = side as u8 != 0;
        let monster = r::is_monster_slot(usize::from(slot));
        i32::from(if monster { !own } else { own }) - 0xf
    });
    let m = super::hits::reachable(b, usize::from(slot), target, &cmd, id);
    if side >= 0 && side & 0x100 != 0 { m & !(1 << (slot & 0x1f)) } else { m }
}

/// MsGetCommandTarget: one group (+0x504 & 7) of `targets` drawn (stream 5), all of it.
fn random_group(b: &Battle, targets: u32, random: &mut RngStreams) -> u32 {
    let group = |s: usize| if s < r::FULL_SLOTS { b.records.get(s).u8_at(0x504) & 7 } else { 0 };
    let mut counts = [0u8; 8];
    for s in 0..r::FULL_SLOTS {
        if targets >> s & 1 != 0 {
            counts[usize::from(group(s))] += 1;
        }
    }
    let n = counts.iter().filter(|&&c| c != 0).count() as i32;
    if n == 0 {
        return 0;
    }
    let pick = random.next(5) as i32 % n;
    let mut seen = 0;
    let Some(g) = (0..8).find(|&g| {
        if counts[g] != 0 {
            seen += 1;
            pick < seen
        } else {
            false
        }
    }) else {
        return 0;
    };
    (0..r::FULL_SLOTS)
        .filter(|&s| targets >> s & 1 != 0 && usize::from(group(s)) == g)
        .fold(0, |m, s| m | 1 << s)
}

/// 7996d0: new targets for a command (`own`: on the user's side; `None` the command's +0x1a bit 1 decides): those
/// it can reach there (MsGetCommandTarget2), then by +0x1a bits 2–3: 0 one drawn (stream 4), 1 a group, 3 the
/// user itself, 2 all of them.
pub(super) fn retarget(b: &mut Battle, slot: u8, id: u32, own: Option<bool>, random: &mut RngStreams) -> u32 {
    let Some(cmd) = any_command(b, id) else { return 0 };
    let own = own.unwrap_or(!cmd.u8_at(0x1a) >> 1 & 1 != 0);
    let monster = r::is_monster_slot(usize::from(slot));
    let side = i32::from(if monster { !own } else { own }) - 0xf;
    let mask = super::hits::reachable(b, usize::from(slot), side, &cmd, id);
    match cmd.u16_at(0x1a) >> 2 & 3 {
        0 => {
            if mask == 0 {
                return 0;
            }
            let (_, pick) = super::natives::filter_by_stat(
                b,
                slot,
                mask as i32,
                0x5c,
                4,
                0,
                true,
                true,
                Some(random),
                None,
            );
            1 << (pick & 0x1f)
        }
        1 => random_group(b, mask, random),
        3 => 1 << (slot & 0x1f),
        _ => mask,
    }
}

/// MsSetChrMimic (a character's turn, not an added command): Copycat (0x3028) runs the last copyable command
/// again (DAT be38) with its gil (be94, at most what is held): its items taken (none left: it fails), each
/// command's targets kept, or again if they are gone (the user alone for a self-only one, +0x1a bits 2–3);
/// +0x6de marks the copy. A copyable command (+0x1c bit 28) is kept for it. Returns whether it failed.
pub fn copycat(
    b: &mut Battle,
    save: &mut [u8],
    slot: u8,
    record: &mut [u8; 0x48],
    random: &mut RngStreams,
) -> bool {
    if record[1] != 0 || record[2] != 0 || slot > 7 {
        return false;
    }
    let mut keep = false;
    let mut failed = false;
    for k in 0..2 {
        let id = u32::from(record.u16_at(8 + 2 * k));
        if id == 0x3028 {
            keep = true;
            *record = b.globals.copied_command;
            record[0] = slot;
            let none = record[3] == 0;
            failed = none;
            if super::inventory::use_items(b, save, slot, record, -1) == 0 {
                if !none {
                    for n in 0..usize::from(record[3]) {
                        let at = 8 + 0x10 * n;
                        let mut targets = record.u32_at(at + 8);
                        let ids = [record[at], record[at + 1], record[at + 2], record[at + 3]];
                        let Some((cmd, cid)) =
                            b.tables.as_ref().and_then(|t| super::hits::command_record(t, &ids))
                        else {
                            continue;
                        };
                        if cmd.u8_at(0x1a) & 0xc == 0xc {
                            targets = 1 << slot;
                        }
                        if targets_gone(b, targets, &cmd) {
                            let own = own_side(slot, targets);
                            targets = retarget(b, slot, cid, Some(own), random);
                        }
                        record.set_u32(at + 8, targets);
                    }
                    b.records.get_mut(usize::from(slot)).set_u8(0x6de, 1);
                    let held = save.i32_at(crate::items::offset::GIL);
                    b.globals.paid_gil = b.globals.copied_gil.min(held);
                }
            } else {
                failed = true;
            }
            break;
        }
        if id != 0xff
            && let Some(c) = any_command(b, id)
        {
            keep |= c.u32_at(0x1c) >> 28 & 1 != 0;
        }
    }
    if keep {
        b.globals.copied_command = *record;
        b.globals.copied_gil = b.globals.paid_gil;
    }
    failed
}

/// MsCheckRikkuLimit: a Mix (0x311e) waits for its table (prepare.bin, read at once here) and goes to the
/// Mix states (the cue entry's +4 = 4; +0xdfd, +0x5c0).
pub fn mix_begins(b: &mut Battle, slot: u8, record: &mut [u8; 0x48]) -> bool {
    let at = 8 + 0x10 * usize::from(record[2]);
    let ids = [record[at], record[at + 1], record[at + 2], record[at + 3]];
    let Some((_, id)) = b.tables.as_ref().and_then(|t| super::hits::command_record(t, &ids)) else {
        return false;
    };
    if id != 0x311e {
        return false;
    }
    record[4] = 4;
    let rec = b.records.get_mut(usize::from(slot));
    rec.set_u8(0x5c0, 1);
    // The table's read (7b0500 clears +0xdfd when it is in): the tables are in already.
    rec.set_u8(0xdfd, 0);
    super::places::set_end_dir(b, usize::from(slot));
    true
}

/// 7b0520: the Mix once its table is in: the two items chosen (the record's ids but 0xff / 0x311e / 0x3001)
/// are used up and give prepare.bin's result (by the larger item number, at the smaller); one item alone is used
/// as itself. The record becomes that one command with new targets; a mix that found targets is learned
/// (MsSetSaveCommand). Waits (true) while the table loads, until +0x435 clears once mixed, or with no targets.
pub fn mix(
    b: &mut Battle,
    save: &mut [u8],
    slot: u8,
    record: &mut [u8; 0x48],
    random: &mut RngStreams,
) -> bool {
    let rec = b.records.get(usize::from(slot));
    if rec.u8_at(0xdfd) != 0 {
        return true;
    }
    if rec.u8_at(0x717) != 0 {
        return rec.u8_at(0x435) != 0;
    }
    let mut items = Vec::new();
    for n in 0..usize::from(record[3]) {
        for k in 0..2 {
            let id = record.u16_at(8 + 0x10 * n + 2 * k);
            if id != 0xff && id != 0x311e && id != 0x3001 && items.len() < 2 {
                items.push(id);
            }
        }
    }
    let result = if items.len() > 1 {
        for &i in &items {
            super::inventory::save_item_use(b, save, i, -1);
        }
        let (a, c) = (u32::from(items[0] & 0xfff), u32::from(items[1] & 0xfff));
        let (big, small) = if c < a { (a, c) } else { (c, a) };
        b.tables
            .as_ref()
            .and_then(|t| super::kernel_record(&t.prepare, big).map(|k| k.bytes.u16_at(small as usize * 2)))
            .unwrap_or(0)
    } else {
        let only = items.first().copied().unwrap_or(0xff);
        super::inventory::save_item_use(b, save, only, -1);
        only
    };
    record[3] = 1;
    record.set_u16(8, result);
    record.set_u16(10, 0xff);
    let targets = retarget(b, slot, u32::from(result), None, random);
    record.set_u32(0x10, targets);
    if targets != 0 && items.len() > 1 {
        crate::stats::set_command(save, usize::from(slot), u32::from(result), true);
        if let Some(t) = b.tables.clone() {
            super::command_lists::set_up(b, &t, save, usize::from(slot));
        }
    }
    b.records.get_mut(usize::from(slot)).set_u8(0x717, 1);
    targets == 0
}
