//! The turn list: the order the next turns come in (with what the command in front would do to it), and the list
//! on the screen moving from one order to another.

use super::{Battle, Fields, r};
use crate::battle::{damage, hits, setup, turns};

/// A coming turn: who, and the wait until it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Turn {
    pub slot: u8,
    pub wait: u16,
}

/// Turns worked out, and shown.
const TURNS: usize = 32;
pub const ROWS: usize = 16;

/// The waits as the prediction changes them.
struct Waits {
    wait: [Option<i32>; r::FULL_SLOTS],
    haste: [u8; r::FULL_SLOTS],
    slow: [u8; r::FULL_SLOTS],
}

/// The next turns' order (the menu's command in front taken to have been done).
pub fn predict(b: &Battle) -> Vec<Turn> {
    let mut turns = vec![Turn { slot: 0xff, wait: 0 }; TURNS];
    let Some(tables) = b.tables.as_ref() else { return turns };
    let mut w = Waits { wait: [None; r::FULL_SLOTS], haste: [0; r::FULL_SLOTS], slow: [0; r::FULL_SLOTS] };
    for s in 0..r::FULL_SLOTS {
        let rec = b.records.get(s);
        w.haste[s] = rec.u8_at(r::HALVES_WAIT);
        w.slow[s] = rec.u8_at(r::DOUBLES_WAIT);
        if rec.u8_at(r::ACTIVE) != 0
            && rec.u8_at(r::TAKES_TURNS) != 0
            && rec.u8_at(r::DEATH_STATE) == 0
            && rec.u16_at(r::STATUS) & 4 == 0
        {
            w.wait[s] = Some(i32::from(rec.u8_at(r::CTB)));
        }
    }
    let mut n = 0;
    if b.menu.has_pending {
        let slot = usize::from(b.menu.pending[0]);
        if let Some(wait) = w.wait.get(slot).copied().flatten() {
            let rank = hits::command_rank(tables, b, &b.menu.pending);
            turns[0] = Turn { slot: slot as u8, wait: wait as u16 };
            effects(b, rank, &mut w);
            take_turn(b, slot, rank, &mut w);
            n = 1;
        }
    }
    let mut ready: Vec<u8> = Vec::new();
    while n < TURNS {
        if ready.is_empty() {
            let Some(next) = w.wait.iter().flatten().copied().min() else { break };
            ready = (0..r::FULL_SLOTS).filter(|&s| w.wait[s] == Some(next)).map(|s| s as u8).collect();
            turns::in_turn_order(b, &mut ready);
            ready.reverse();
        }
        let Some(slot) = ready.pop() else { break };
        turns[n] = Turn { slot, wait: w.wait[usize::from(slot)].unwrap_or(0) as u16 };
        take_turn(b, usize::from(slot), 3, &mut w);
        n += 1;
    }
    turns
}

/// A record's turn is taken: its wait grows by a command of the rank, its haste and slow run down by one.
fn take_turn(b: &Battle, slot: usize, rank: u8, w: &mut Waits) {
    let Some(tables) = b.tables.as_ref() else { return };
    let wait = setup::turn_wait_with(tables, b.records.get(slot), rank, w.haste[slot], w.slow[slot]);
    if let Some(v) = &mut w.wait[slot] {
        *v += i32::from(wait);
    }
    for c in [&mut w.haste[slot], &mut w.slow[slot]] {
        if *c != 0 && *c < 0xfe {
            *c -= 1;
        }
    }
}

/// What the command does to its targets' waits: delays, haste and slow, a wait of its own.
fn effects(b: &Battle, rank: u8, w: &mut Waits) {
    let Some(tables) = b.tables.as_ref() else { return };
    let pending = &b.menu.pending;
    let user = b.records.get(usize::from(pending[0]));
    for set in 0..usize::from(pending[3]) {
        let at = 8 + set * 0x10;
        let Some((cmd, _)) = pending.get(at..at + 4).and_then(|ids| hits::command_record(tables, ids)) else {
            continue;
        };
        // (A command that strikes with the weapon takes its formula, power and added statuses.)
        let weapon = cmd.u32_at(0x1c) & 0x4_0000 != 0;
        let (formula, power) = if weapon {
            (user.u8_at(r::WEAPON_FORMULA), user.u8_at(r::WEAPON_POWER))
        } else {
            (cmd.u8_at(0x28), cmd.u8_at(0x2a))
        };
        let given = |chance: usize, of_weapon: usize, turns: usize, weapon_turns: usize| -> u8 {
            if cmd.u8_at(chance) == 0 && !(weapon && user.u8_at(of_weapon) != 0) {
                return 0;
            }
            let own = cmd.u8_at(turns);
            if weapon { own.max(user.u8_at(weapon_turns)) } else { own }
        };
        let targets = pending.as_slice().u32_at(0x10 + set * 0x10);
        for s in (0..r::FULL_SLOTS).filter(|s| targets >> s & 1 != 0) {
            let Some(mut wait) = w.wait[s] else { continue };
            let rec = b.records.get(s);
            let haste = given(0x45, 0x5f5, 0x52, 0x602);
            let slow = given(0x46, 0x5f6, 0x53, 0x603);
            let delay = match cmd.u32_at(0x1c) {
                f if f & 0x4000 != 0 => 2,
                f if f & 0x2000 != 0 => 1,
                _ => 0,
            };
            if delay != 0 {
                let ticks = i32::from(setup::ctb_record(tables, rec.u8_at(r::AGILITY)).u8_at(0));
                wait += ticks * 3 * delay / 2;
            }
            if cmd.u8_at(0x39) != 0 || (weapon && user.u8_at(0x5e9) != 0) {
                let turn = setup::turn_wait(tables, user, rank);
                wait = i32::from(turn) + i32::from(user.u8_at(r::CTB));
                w.haste[s] = 0;
                w.slow[s] = 0;
            }
            let kept = wait;
            if cmd.u8_at(0x23) & 4 != 0 {
                let mut target = rec.to_vec();
                target.set_u32(r::START_WAIT, u32::from(rec.u8_at(r::CTB)));
                let status = rec.u16_at(r::STATUS) as u8;
                let (d, _) = damage::formula(
                    user,
                    &target,
                    Some(&cmd),
                    formula,
                    i32::from(power),
                    status,
                    damage::Against::Wait,
                    false,
                    &mut || 0,
                    0,
                    None,
                );
                wait = (wait + d).max(0);
            }
            let cures = cmd.u8_at(0x20) & 0x20 != 0;
            if haste != 0 {
                if cures {
                    if w.haste[s] == 0xff {
                        wait = kept;
                    } else {
                        w.haste[s] = w.haste[s].saturating_sub(haste);
                    }
                } else if w.haste[s] == 0 {
                    w.haste[s] = haste;
                    w.slow[s] = 0;
                } else {
                    wait = kept;
                }
            }
            if slow != 0 {
                if cures {
                    if w.slow[s] == 0xff {
                        wait = kept;
                    } else {
                        w.slow[s] = w.slow[s].saturating_sub(slow);
                    }
                } else if w.slow[s] == 0 {
                    w.slow[s] = slow;
                    w.haste[s] = 0;
                } else {
                    wait = kept;
                }
            }
            w.wait[s] = Some(wait);
        }
    }
}

/// How a row moves: out to the side (the chosen) or in place, then to its place, then back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Still,
    SlideOut,
    MoveOut,
    SlideIn,
    Wait,
    Move,
    Settle,
}

/// A row of the list on the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Row {
    pub slot: u8,
    /// The wait as shown, and as it is (it runs to it).
    pub shown: i32,
    wait: i32,
    place: i8,
    place_before: i8,
    frame: i8,
    /// Its offset aside, and down the list (the list's units: 22 a row).
    pub x: i16,
    pub y: i16,
    pub motion: Motion,
}

/// A row's height in the list's units.
pub const ROW: i16 = 0x16;
const SLIDE_OUT: [i16; 4] = [4, 7, 11, 16];
const SLIDE_IN: [i16; 4] = [-16, -11, -7, -4];

/// The turn list on the screen: its rows (the first sixteen shown, then those on their way out).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnList {
    pub rows: Vec<Option<Row>>,
    /// How far it is scrolled: rows, the units shown, and where they go.
    pub scroll: i8,
    pub offset: i16,
    offset_to: i16,
    /// The slots whose rows are marked.
    pub marked: u32,
}

impl TurnList {
    pub fn new(order: &[Turn]) -> TurnList {
        let rows = (0..TURNS)
            .map(|i| {
                let t = order.get(i).filter(|_| i < ROWS)?;
                Some(Row {
                    slot: t.slot,
                    shown: i32::from(t.wait),
                    wait: i32::from(t.wait),
                    place: i as i8,
                    place_before: i as i8,
                    y: i as i16 * ROW,
                    ..Row::default()
                })
            })
            .collect();
        TurnList { rows, ..TurnList::default() }
    }

    /// The order it goes to; `marked` the command's targets.
    pub fn set(&mut self, order: &[Turn], marked: u32) {
        self.marked = marked;
        if self.rows.len() < TURNS || order.len() < TURNS {
            return;
        }
        if (0..ROWS).all(|i| self.rows[i].is_some_and(|row| row.slot == order[i].slot)) {
            return;
        }
        for (i, row) in self.rows.iter_mut().enumerate().take(ROWS) {
            if let Some(row) = row {
                row.shown = row.wait;
                row.x = 0;
                row.y = i as i16 * ROW;
                row.frame = 0;
                row.motion = Motion::Still;
            }
        }
        self.rows[ROWS..].fill(None);
        let motion = |slot: u8| if marked >> (slot & 31) & 1 == 0 { Motion::Wait } else { Motion::SlideOut };
        let mut next: Vec<Option<Row>> = vec![None; TURNS];
        // Each row goes to the first place its record takes that no row has taken yet.
        for i in 0..ROWS {
            let Some(mut row) = self.rows[i] else { continue };
            let Some(to) = (0..ROWS).find(|&k| next[k].is_none() && order[k].slot == row.slot) else {
                continue;
            };
            row.place_before = row.place;
            row.place = to as i8;
            row.wait = i32::from(order[to].wait);
            row.motion = if to == i { Motion::Still } else { motion(row.slot) };
            next[to] = Some(row);
            self.rows[i] = None;
        }
        // The rows left over go out below.
        let mut out = ROWS;
        for (slot, turn) in self.rows.iter_mut().zip(order).take(ROWS) {
            let Some(mut row) = slot.take() else { continue };
            row.place_before = row.place;
            row.place = out as i8;
            row.wait = i32::from(turn.wait);
            row.motion = motion(row.slot);
            next[out] = Some(row);
            out += 1;
        }
        // The places left over get new rows, coming in from below.
        let mut from = ROWS as i8;
        for i in 0..ROWS {
            if next[i].is_some() {
                continue;
            }
            let slot = order[i].slot;
            let wait = i32::from(order[i].wait);
            next[i] = Some(Row {
                slot,
                shown: wait,
                wait,
                place: i as i8,
                place_before: from,
                frame: 0,
                x: 0,
                y: i16::from(from) * ROW,
                motion: motion(slot),
            });
            from += 1;
        }
        self.rows = next;
    }

    /// A frame: the rows move and their waits run.
    pub fn step(&mut self) {
        for slot in &mut self.rows {
            let Some(row) = slot else { continue };
            let step = row.frame.clamp(0, 3) as usize;
            let way = (i16::from(row.place) - i16::from(row.place_before)) * ROW / 4;
            match row.motion {
                Motion::Still => {}
                Motion::SlideOut => {
                    row.x += SLIDE_OUT[step];
                    next_motion(row, Motion::MoveOut);
                }
                Motion::MoveOut => {
                    row.y += way;
                    if next_motion(row, Motion::SlideIn) {
                        row.y = i16::from(row.place) * ROW;
                    }
                }
                Motion::SlideIn => {
                    row.x += SLIDE_IN[step];
                    if next_motion(row, Motion::Still) && row.place >= ROWS as i8 {
                        *slot = None;
                        continue;
                    }
                }
                Motion::Wait => {
                    next_motion(row, Motion::Move);
                }
                Motion::Move => {
                    row.y += way;
                    if next_motion(row, Motion::Settle) {
                        row.y = i16::from(row.place) * ROW;
                    }
                }
                Motion::Settle => {
                    if next_motion(row, Motion::Still) && row.place >= ROWS as i8 {
                        *slot = None;
                        continue;
                    }
                }
            }
            if let Some(row) = slot {
                if row.shown > row.wait {
                    row.shown = (row.shown - 3).max(row.wait);
                } else if row.shown < row.wait {
                    row.shown = (row.shown + 3).min(row.wait);
                }
            }
        }
        if self.offset < self.offset_to {
            self.offset = (self.offset + 11).min(self.offset_to);
        } else if self.offset > self.offset_to {
            self.offset = (self.offset - 11).max(self.offset_to);
        }
    }
}

/// A frame of a four-frame motion; true as it ends (the next one begins).
fn next_motion(row: &mut Row, next: Motion) -> bool {
    row.frame += 1;
    if row.frame > 3 {
        row.frame = 0;
        row.motion = next;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(slots: &[u8]) -> Vec<Turn> {
        (0..TURNS).map(|i| Turn { slot: slots[i % slots.len()], wait: i as u16 }).collect()
    }

    #[test]
    fn rows_reach_their_new_places() {
        let mut list = TurnList::new(&order(&[0, 1, 0x14]));
        let to = order(&[1, 0, 0x14]);
        list.set(&to, 0);
        for _ in 0..12 {
            list.step();
        }
        for i in 0..ROWS {
            let row = list.rows[i].unwrap();
            assert_eq!((row.slot, row.y, row.x), (to[i].slot, i as i16 * ROW, 0));
        }
        assert!(list.rows[ROWS..].iter().all(Option::is_none));
    }
}
