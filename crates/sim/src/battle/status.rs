//! The statuses a hit sets and clears (78e630's status steps): MsCalcDamage (the status word's twelve bits and
//! the thirteen counters, each by the command's chance against the target's resistance), 78b4e0 (the second
//! word's sixteen), the delay check (78c180), the boosts (78d730), Bribe (78bdd0), the counter flag (78c1d0),
//! the hit's result code (78c270) and what the hit record keeps of them.
//!
//! The hit record (from +6): +6 the limit flags, +7..+0x13 the counters, +0x14 the status word, +0x16 the second.

use super::BattleTables;
use super::damage::DebugSwitches;
use super::records::{self as r, Fields, clamp};
use crate::field::rng_streams::RngStreams;
use crate::traced_tables::{COUNTER_STATUSES, FLAG_STATUSES, SECOND_STATUSES};

/// What the status steps counted (78e630's local_54): `set` +8.., `cleared` +0... Index 0 / 1 / 2 / 7 by the
/// status's class (none, 0x40, 0x20, 0x80); `set` 4 every change, 5 immune, 6 missed; `cleared` 3 the fallen
/// raised.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub set: [i32; 8],
    pub cleared: [i32; 8],
}

impl Counts {
    fn by_class(&mut self, class: u8, set: i32, cleared: i32, with_0x20: bool) {
        let k = if class & 0x40 == 0 { 0 } else { 1 };
        self.set[k] += set;
        self.cleared[k] += cleared;
        if with_0x20 && class & 0x20 != 0 {
            self.set[2] += set;
            self.cleared[2] += cleared;
        }
        if class & 0x80 != 0 {
            self.set[7] += set;
            self.cleared[7] += cleared;
        }
    }
}

/// How one status went.
enum Outcome {
    Done,
    Immune,
    Missed,
}

/// What the status steps read beside the records.
#[allow(missing_debug_implementations)]
pub struct Inputs<'a> {
    pub tables: &'a BattleTables,
    pub random: &'a mut RngStreams,
    pub debug: &'a DebugSwitches,
    /// The formation's special flag (DAT c9ce).
    pub special: bool,
}

/// MsCalcDamage (78ae00): for each of the 25 statuses the command has a chance of (+0x2e on; with flag +0x1c
/// bit 18 at least the attacker's weapon chances +0x5de), against the target's resistance (+0x641): the
/// status word's bits (0–11) set or cleared in the hit's +0x14 and the counters (12–24) set to the command's
/// turns (+0x47 on; the weapon's +0x5f7) or lessened in its +7... Rolls on the attacker's stream 2
/// (MsCalcDamageCommand). Returns `marks` with the immune bits and the delay mark (4); `delayed` is set when
/// bit 11 lands (its delay result is the attacker's next turn).
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub fn inflict(
    inp: &mut Inputs<'_>,
    attacker_slot: usize,
    a: &[u8],
    target_slot: usize,
    t: &mut [u8],
    cmd: &[u8],
    hit: &mut [u8],
    marks: u32,
    results: &mut [i32; 3],
    counts: &mut Counts,
    delayed: &mut bool,
) -> u32 {
    let mut marks = marks;
    let weapon = cmd.u32_at(0x1c) >> 18 & 1 != 0;
    let curing = cmd.u8_at(0x20) & 0x20 != 0;
    let stream = super::setup::damage_stream_of(a, attacker_slot) + 0x20;
    let mut bit: u32 = 1;
    for i in 0..0x19usize {
        let mut chance = cmd.u8_at(0x2e + i);
        if weapon {
            chance = chance.max(a.u8_at(r::ABILITY_SUMS + i));
        }
        if chance != 0 {
            let counter = i >= 12;
            let j = i.wrapping_sub(12);
            let resist = t.u8_at(r::RESISTANCES + i);
            let mut pair = u32::from(resist) << 8 | u32::from(chance);
            let counter_bit = bit >> 12;
            let mut missed_bit = 0u32;
            let mut lands = false;
            if curing {
                lands = true;
            } else if !counter && bit & 0x800 != 0 {
                let roll = inp.random.next(stream) as i32;
                if roll % 100 < i32::from(resist) {
                    lands = true;
                } else if resist == 0 {
                    pair = 0xff00;
                }
            } else {
                let roll = inp.random.next(stream) as i32;
                if i == 0 && hit.u8_at(0x14) & 2 != 0 {
                    pair = 0xfe00 | u32::from(chance);
                }
                if pair as u8 == 0xff {
                    lands = true;
                } else {
                    let against = (pair >> 8) as u8;
                    if against != 0xff
                        && (pair as u8 == 0xfe
                            || roll % 0x65 < (pair & 0xff) as i32 - i32::from(against)
                            || inp.debug.never_miss)
                    {
                        lands = true;
                    }
                }
            }
            let against = (pair >> 8) as u8;
            let (mut class, mut set, mut cleared) = (0u8, 0, 0);
            let outcome = if !lands || inp.debug.always_miss {
                if counter {
                    missed_bit = counter_bit;
                }
                if against == 0xff {
                    if !counter {
                        if bit & 4 != 0 {
                            marks |= 0x4000;
                        }
                        if bit & 2 != 0 {
                            marks |= 0x2000;
                        }
                    } else {
                        for (b, m) in [(1, 0x200), (2, 0x400), (4, 0x800)] {
                            if counter_bit & b != 0 {
                                marks |= m;
                            }
                        }
                    }
                    Outcome::Immune
                } else {
                    Outcome::Missed
                }
            } else if !counter {
                class = FLAG_STATUSES[i][3];
                let word = hit.u16_at(0x14);
                let b16 = bit as u16;
                if !curing {
                    if word & 4 == 0 && b16 & t.u16_at(r::STATUS) == 0 {
                        let guarded = t.u16_at(r::AUTO_STATUSES) & 0xf00 != 0;
                        if bit & 1 != 0 {
                            // Knocked out; two commands mark how (+0x701: 3 / 4).
                            match a.u16_at(r::COMMAND_ID) {
                                0x30e2 => t.set_u8(0x701, 3),
                                0x3120 => t.set_u8(0x701, 4),
                                _ => {}
                            }
                            hit.set_u16(0x14, hit.u16_at(0x14) | b16);
                            set = 1;
                            Outcome::Done
                        } else if bit & 0x100 != 0 {
                            if guarded {
                                Outcome::Missed
                            } else {
                                hit.set_u16(0x14, (b16 | word) & 0xf1ff);
                                set = 1;
                                Outcome::Done
                            }
                        } else if bit & 0x400 != 0 {
                            if guarded {
                                Outcome::Missed
                            } else {
                                hit.set_u16(0x14, (b16 | word) & 0xf4ff);
                                t.set_u8(0x5c4, attacker_slot as u8);
                                set = 1;
                                Outcome::Done
                            }
                        } else if bit & 0x800 != 0 {
                            let open = hit.u8_at(0x12) != 0xff && hit.u8_at(0x13) != 0xff;
                            if guarded || !open {
                                Outcome::Missed
                            } else {
                                set = 1;
                                *delayed = true;
                                if against != 0 {
                                    let v = (u32::from(against) * 7 / 10) as u8;
                                    t.set_u8(r::RESISTANCES + i, v.max(1));
                                }
                                hit.set_u16(0x14, hit.u16_at(0x14) | b16);
                                marks |= 4;
                                t.set_u8(0x5c5, attacker_slot as u8);
                                let wait = super::setup::turn_wait(inp.tables, a, a.u8_at(r::TURN_MARK));
                                results[2] =
                                    i32::from(wait) + i32::from(a.u8_at(r::CTB)) - i32::from(t.u8_at(r::CTB));
                                hit.set_u16(0x14, hit.u16_at(0x14) & 0xf8ff);
                                hit.set_u16(0x12, 0);
                                Outcome::Done
                            }
                        } else if bit & 0x200 != 0 {
                            if guarded {
                                Outcome::Missed
                            } else {
                                hit.set_u16(0x14, (b16 | word) & 0xf2ff);
                                set = 1;
                                Outcome::Done
                            }
                        } else {
                            set = 1;
                            if bit & 4 == 0 {
                                hit.set_u16(0x14, b16 | word);
                            } else {
                                // Petrified: nothing else stays; a monster (or anyone in a special battle) is
                                // knocked out with it.
                                hit.set_u16(0x14, b16);
                                hit[7..0x14].fill(0);
                                hit.set_u16(0x16, hit.u16_at(0x16) & 0x813f);
                                let monster = r::is_monster_slot(usize::from(t.u8_at(r::SLOT)));
                                if monster || inp.special {
                                    hit.set_u16(0x14, hit.u16_at(0x14) | 1);
                                    hit.set_u16(0x16, hit.u16_at(0x16) | 0x100);
                                }
                            }
                            Outcome::Done
                        }
                    } else {
                        Outcome::Missed
                    }
                } else if word & 4 == 0 || bit & 4 != 0 {
                    if i == 0 && word & 2 != 0 {
                        // Raising one under bit 1 knocks it out instead (unless its flags +0x5b8 bit 2).
                        if t.u8_at(r::FLAGS) & 4 != 0 {
                            Outcome::Immune
                        } else {
                            hit.set_u16(0x14, b16 | word);
                            set = 1;
                            Outcome::Done
                        }
                    } else if b16 & word == 0 || b16 & t.u16_at(r::AUTO_STATUSES) != 0 {
                        Outcome::Missed
                    } else {
                        cleared = 1;
                        hit.set_u16(0x14, !b16 & word);
                        if bit & 1 != 0 {
                            counts.cleared[3] += 1;
                        }
                        Outcome::Done
                    }
                } else {
                    Outcome::Missed
                }
            } else {
                let mut amount = u32::from(cmd.u8_at(0x47 + j));
                if weapon {
                    amount = amount.max(u32::from(a.u8_at(r::ABILITY_SUMS2 + j)));
                }
                class = COUNTER_STATUSES[j][3];
                if hit.u8_at(0x14) & 4 != 0 {
                    missed_bit = counter_bit;
                    Outcome::Missed
                } else if !curing {
                    if attacker_slot == target_slot && amount < 0xfd && class & 4 != 0 {
                        amount += 1;
                    }
                    let open =
                        hit.u8_at(0x12) != 0xff && hit.u8_at(0x13) != 0xff && hit.u16_at(0x14) & 0x800 == 0;
                    let v = amount as u8;
                    if t.u8_at(r::STATUS_COUNTERS + j) != 0 || (counter_bit & 0x1800 != 0 && !open) {
                        missed_bit = counter_bit;
                        Outcome::Missed
                    } else {
                        hit.set_u8(7 + j, v);
                        if counter_bit & 1 != 0 {
                            hit.set_u16(0x16, hit.u16_at(0x16) & 0xf7ff);
                        } else if counter_bit & 0x800 != 0 {
                            hit.set_u8(0x13, 0);
                            hit.set_u16(0x14, hit.u16_at(0x14) & 0xf7ff);
                        } else if counter_bit & 0x1000 != 0 {
                            hit.set_u8(0x12, 0);
                            hit.set_u16(0x14, hit.u16_at(0x14) & 0xf7ff);
                        }
                        set = 1;
                        Outcome::Done
                    }
                } else {
                    let now = hit.u8_at(7 + j);
                    if now == 0 || now == 0xff {
                        missed_bit = counter_bit;
                        Outcome::Missed
                    } else {
                        cleared = 1;
                        hit.set_u8(7 + j, clamp(i32::from(now) - amount as i32, 0, 0xff) as u8);
                        Outcome::Done
                    }
                }
            };
            match outcome {
                Outcome::Done => counts.set[4] += 1,
                Outcome::Immune => counts.set[5] += 1,
                Outcome::Missed => counts.set[6] += 1,
            }
            counts.by_class(class, set, cleared, true);
            if missed_bit & 0x1800 != 0 {
                results[2] = 0;
            }
        }
        bit = bit.rotate_left(1);
    }
    marks
}

/// 78b4e0: a petrified target may shatter (the command's +0x2c of 101: knocked out, mark 0x100); then each
/// second-word status `marks2` asks for (the command's +0x54, or with flag bit 18 the attacker's ability word
/// +0x604 with it) set or cleared in the hit's +0x16, unless the target resists it (+0x65a) or has it, or
/// an auto-status keeps it.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub fn inflict_second(
    inp: &mut Inputs<'_>,
    attacker_slot: usize,
    a: &[u8],
    t: &mut [u8],
    cmd: &[u8],
    hit: &mut [u8],
    marks2: u32,
    counts: &mut Counts,
) {
    let mut marks2 = marks2;
    let stream = super::setup::damage_stream_of(a, attacker_slot) + 0x20;
    if hit.u8_at(0x14) & 4 != 0 {
        let roll = inp.random.next(stream) as i32;
        if roll % 0x65 < i32::from(cmd.u8_at(0x2c)) {
            marks2 |= 0x100;
            hit.set_u16(0x14, hit.u16_at(0x14) | 1);
        }
    }
    let curing = cmd.u8_at(0x20) & 0x20 != 0;
    for i in 0..16 {
        let bit = 1u32 << i;
        if marks2 & bit == 0 {
            continue;
        }
        let b16 = bit as u16;
        let class = SECOND_STATUSES[i][3];
        let (mut set, mut cleared) = (0, 0);
        let word = hit.u16_at(0x14);
        let open = !inp.debug.always_miss && (word & 4 == 0 || marks2 & 0x100 != 0 || marks2 & 0x3f != 0);
        let outcome = if !open {
            Outcome::Missed
        } else if !curing {
            if b16 & t.u16_at(r::RESIST_WORD) != 0 {
                Outcome::Immune
            } else if (b16 & t.u16_at(r::STATUS2) != 0 && bit & 1 == 0)
                || (t.u8_at(r::AUTO_STATUSES2) & 0x3e != 0 && b16 as u8 & 0x3e != 0)
            {
                Outcome::Missed
            } else {
                set = 1;
                let second = hit.u16_at(0x16);
                // Bits 1–5 exclude one another.
                let kept = match bit {
                    2 => second & 0xffc3,
                    4 => second & 0xffc5,
                    8 => second & 0xffc9,
                    0x10 => second & 0xffd1,
                    0x20 => second & 0xffe1,
                    _ => second,
                };
                if bit == 0x4000 {
                    let v = t.u8_at(0x5c9);
                    t.set_u8(0x5c8, v);
                } else if bit == 0x100 {
                    hit.set_u16(0x14, word & 0xf7ff);
                } else if bit == 0x200
                    && a.u8_at(r::ABILITY_WORDS) & 0x40 != 0
                    && matches!(cmd.u8_at(0x17), 1 | 2)
                {
                    t.set_u8(0x5ca, 1);
                }
                hit.set_u16(0x16, kept | b16);
                Outcome::Done
            }
        } else if b16 & hit.u16_at(0x16) == 0 || b16 & t.u16_at(r::AUTO_STATUSES2) != 0 {
            Outcome::Missed
        } else {
            if bit == 0x200 {
                t.set_u8(0x5ca, 0);
            }
            hit.set_u16(0x16, hit.u16_at(0x16) & !b16);
            cleared = 1;
            Outcome::Done
        };
        match outcome {
            Outcome::Done => counts.set[4] += 1,
            Outcome::Immune => counts.set[5] += 1,
            Outcome::Missed => counts.set[6] += 1,
        }
        counts.by_class(class, set, cleared, false);
    }
}

/// 78c180: with the delay mark, a target with flags +0x5b9 bit 0 takes no delay unless bit 11 landed (immune);
/// else a delay counts as a change.
pub fn delay_check(t: &[u8], results: &mut [i32; 3], counts: &mut Counts, marks: u32, delayed: bool) {
    if marks & 4 == 0 {
        return;
    }
    if t.u8_at(0x5b9) & 1 != 0 && !delayed {
        counts.set[5] += 1;
        results[2] = 0;
        return;
    }
    if results[2] != 0 {
        counts.set[4] += 1;
    }
}

/// 78d730: the boosts (+0x65e..+0x663) the command's +0x56 bits name rise by its +0x59 (at least 1), up to 5.
pub fn boosts(t: &mut [u8], cmd: &[u8]) {
    let bits = cmd.u16_at(0x56);
    let step = i32::from(cmd.u8_at(0x59).max(1));
    for i in 0..6 {
        if bits >> i & 1 != 0 {
            let v = clamp(i32::from(t.u8_at(r::BOOST_PHYSICAL + i)) + step, 0, 5);
            t.set_u8(r::BOOST_PHYSICAL + i, v as u8);
        }
    }
}

/// 78bdd0: Bribe (command flag +0x1c bit 31): the chance is (gil paid so far + paid now)·256 / the target's
/// maximum HP / 20 − 64 of 256 (the target's stream 2); one monster (0x10ef) in language type 0xb needs 157000
/// first and gains 18000. A target with flags bit 10 or the hit's +7 set is immune. Bribed: +0x701 = 2, the
/// chance kept at +0x708, the hit's +0x16 bit 8. The gil paid adds up at +0x704. Returns whether it worked.
#[allow(clippy::too_many_arguments)]
pub fn bribe(
    inp: &mut Inputs<'_>,
    target_slot: usize,
    t: &mut [u8],
    cmd: &[u8],
    hit: &mut [u8],
    paid: i32,
    language_type: Option<u32>,
    counts: &mut Counts,
) -> bool {
    if cmd.u32_at(0x1c) & 0x8000_0000 == 0 {
        return false;
    }
    let max_hp = t.u32_at(r::MAX_HP);
    let gil = (t.i32_at(0x704).wrapping_add(paid)).wrapping_mul(0x100) as u32;
    let chance = (gil.checked_div(max_hp).unwrap_or(0) / 0x14) as i32 - 0x40;
    let stream = super::setup::damage_stream_of(t, target_slot) + 0x20;
    let roll = inp.random.next(stream);
    if language_type.unwrap_or(0) == 0xb && t.u16_at(r::CHARACTER) == 0x10ef {
        if paid + t.i32_at(0x704) < 0x26548 {
            counts.set[6] += 1;
            return false;
        }
        t.set_i32(0x704, t.i32_at(0x704) + 18000);
    }
    let mut bribed = false;
    if t.u16_at(r::FLAGS) & 0x400 == 0 && hit.u8_at(7) == 0 {
        if ((roll & 0xff) as i32) < chance && paid > 0 || inp.debug.never_miss {
            t.set_u8(0x701, 2);
            t.set_i32(0x708, chance);
            hit.set_u16(0x16, hit.u16_at(0x16) | 0x100);
            bribed = true;
            counts.set[4] += 1;
        } else {
            counts.set[6] += 1;
        }
    } else {
        counts.set[5] += 1;
    }
    t.set_i32(0x704, clamp(t.i32_at(0x704).wrapping_add(paid), 0, 999_999_999));
    bribed
}

/// 79e340: whether a command provokes a counter: not one that heals, and either it deals damage (+0x23 bits
/// 0–2) or it carries a status of class 0x80 (a chance, a counter's chance and turns, or a second-word bit).
pub fn provokes(cmd: &[u8]) -> bool {
    if cmd.u8_at(0x20) & 0x10 != 0 {
        return false;
    }
    if cmd.u8_at(0x23) & 7 != 0 {
        return true;
    }
    (0..12).any(|i| cmd.u8_at(0x2e + i) != 0 && FLAG_STATUSES[i][3] & 0x80 != 0)
        || (0..13).any(|j| {
            cmd.u8_at(0x3a + j) != 0 && cmd.u8_at(0x47 + j) != 0 && COUNTER_STATUSES[j][3] & 0x80 != 0
        })
        || (0..16).any(|k| cmd.u16_at(0x54) >> k & 1 != 0 && SECOND_STATUSES[k][3] & 0x80 != 0)
}

/// 78c270: the hit's result code (+0): with no HP / MP result 4 or 5 a physical hit's (by the target's +0x447
/// bit 0), 8 / 0xb / 0xc / 2 by what the statuses did, 0 / 2 healing, 3 magic on +0x447 bit 1, 9 / 10 / 7 a
/// status set / cleared / raised; with one 5, 3 / 4 an armoured hit (6 − that with mark 0x100). Also counts
/// the hit as nullified (`hit_counts[0]`) or missed ([1]) when no status changed.
#[allow(clippy::too_many_arguments)]
pub fn result_code(
    attacker_slot: usize,
    target_slot: usize,
    t: &[u8],
    class: u16,
    armoured: bool,
    defence: i32,
    magic_defence: i32,
    results: &[i32; 3],
    counts: &Counts,
    status_low: u8,
    counter0: u8,
    marks: u32,
    hit_counts: &mut [i32; 2],
) -> u8 {
    let (set, cleared) = (&counts.set, &counts.cleared);
    if set[4] == 0 {
        if set[6] != 0 {
            hit_counts[1] += 1;
        } else if set[5] != 0 {
            hit_counts[0] += 1;
        }
    }
    let (hp, mp) = (results[0], results[1]);
    let (most, least) = (hp.max(mp), hp.min(mp));
    let look = t.u8_at(0x447);
    let kinds = marks & 3;
    if most < 1 {
        if class == 1 && kinds != 0 {
            return (!look & 1) | 4;
        }
        if set[1] != 0 {
            return 8;
        }
        if set[2] != 0 {
            return 0xb;
        }
        if cleared[2] != 0 {
            return 0xc;
        }
        if cleared[3] != 0 {
            return 2;
        }
        if least < 0 {
            return if attacker_slot == target_slot || counter0 != 0 { 0 } else { 2 };
        }
        let mut check = true;
        if class == 2 {
            if kinds == 0 {
                check = false;
            } else if look & 2 != 0 {
                return 3;
            }
        }
        if check && kinds != 0 {
            return 0;
        }
        if results[2] != 0 {
            return 0;
        }
        if cleared[1] == 0 {
            if set[0] != 0 {
                return 9;
            }
            return if cleared[0] != 0 { 10 } else { 0 };
        }
        return if attacker_slot != target_slot && counter0 == 0 { 7 } else { 0 };
    }
    let (mut code, mut armour_look) = (5u8, 0u8);
    let magic_armour = |code: &mut u8, armour_look: &mut u8| {
        if look & 2 != 0 && (status_low as i8) >= 0 {
            *armour_look = 1;
            *code = 3;
        }
    };
    let mut physical = false;
    if !armoured {
        if magic_defence >= 100 && class == 2 {
            magic_armour(&mut code, &mut armour_look);
            physical = true;
        } else if defence >= 100 && class == 1 {
            physical = true;
        }
    } else {
        if class == 2 {
            magic_armour(&mut code, &mut armour_look);
        }
        physical = true;
    }
    if physical && class == 1 && look & 1 != 0 && status_low & 0x40 == 0 {
        code = 4;
        armour_look = 1;
    }
    if marks & 0x100 == 0 { code } else { 6 - armour_look }
}
