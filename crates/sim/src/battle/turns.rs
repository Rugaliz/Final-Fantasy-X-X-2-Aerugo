//! The turn order as the battle frame runs it (790fb0): while nobody waits for a command, every CTB tick takes
//! one off each active record's wait; whoever reaches 0 is ready, the ready are sorted (characters by agility,
//! highest first, then by slot; monsters after them by slot) and the first joins the input cue (7b2430), which
//! holds the turn order until its command is chosen and run (792a90, MsBtlReadManage).

use super::Battle;
use super::records::{self as r, Fields};

/// Status word bit 2: the record's wait does not run (and it takes no turn).
const STATUS_WAIT_HELD: u16 = 4;
/// The input cue's size (DAT 112aa80, 8 bytes an entry).
const INPUT_CUE_SIZE: usize = 0x3e;

/// One input cue entry (7b2430's arguments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputCueEntry {
    pub slot: u8,
    /// +1, +2 and +4 of the entry (7b2430's fourth, third and second arguments).
    pub kind: u8,
    pub turn: u8,
    pub extra: u8,
    /// +3: its command choice has started (792a90).
    pub started: bool,
}

/// The turn state the frame keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turns {
    /// The input cue (DAT bde0 entries at 112aa80).
    pub input_cue: Vec<InputCueEntry>,
    /// Frames since the last tick (DAT bde2) and frames a tick takes (DAT bde3, 1 from MsBattleInit).
    pub frames: u8,
    pub frames_per_tick: u8,
    /// The turn order is held (DAT a8e1).
    pub held: bool,
    /// The debug switch "CTB Same Order" (DAT a8fb): waits stop at 1.
    pub same_order: bool,
    /// The turns taken so far (for the host), in order.
    pub history: Vec<u8>,
}

impl Default for Turns {
    fn default() -> Self {
        Turns {
            input_cue: Vec::new(),
            frames: 0,
            frames_per_tick: 1,
            held: false,
            same_order: false,
            history: Vec::new(),
        }
    }
}

/// 0078f000: the ready list's sort key.
fn turn_key(b: &Battle, slot: usize) -> i32 {
    if r::is_monster_slot(slot) {
        slot as i32 + 0x10000
    } else {
        (0xff - i32::from(b.records.get(slot).u8_at(r::AGILITY))) * 0x100 + slot as i32
    }
}

/// Whether a record's wait runs: on the field, not fallen, not held by its status, not already in the cue.
fn waits(rec: &[u8]) -> bool {
    rec.u8_at(r::IN_CUE) == 0
        && rec.u8_at(r::ACTIVE) != 0
        && rec.u8_at(r::DEATH_STATE) == 0
        && rec.u16_at(r::STATUS) & STATUS_WAIT_HELD == 0
}

/// 0078d3e0: those ready in the order their turns come, a selection sort on the key (the first of equal keys
/// stays first).
pub(crate) fn in_turn_order(b: &Battle, ready: &mut [u8]) {
    for i in 0..ready.len().saturating_sub(1) {
        let mut best = i;
        for k in i + 1..ready.len() {
            if turn_key(b, usize::from(ready[k])) < turn_key(b, usize::from(ready[best])) {
                best = k;
            }
        }
        ready.swap(i, best);
    }
}

/// The commands whose title holds the turn order (790fb0).
const HELD_BY_TITLE: [u32; 6] = [0x312c, 0x4125, 0x3022, 0x3108, 0x403c, 0x60bd];

/// 790fb0: one frame of the turn order. Returns the slot that joined the input cue, if any.
pub fn frame(b: &mut Battle, save: &mut [u8]) -> Option<u8> {
    // 790c10: the wait for the places (c9f5) ends once they settle (792170; with no motions, at once), then
    // 795c40 clears each raised record's marker and refreshes its calc-norm 2.
    if b.globals.positions_wait {
        b.globals.positions_wait = false;
        super::bodies::settle_raised(b);
    }
    // 790c10: the settle wait counts down every battle frame, whatever the battle's phase (the end's check waits
    // on it too).
    b.globals.settle_frames = b.globals.settle_frames.saturating_sub(1);
    // 790fb0 runs only while the battle runs (a8e0 1).
    if b.globals.end_state != super::end_flow::phase::RUNNING {
        return None;
    }
    // 791190: nothing while the frame is held (a settle wait, a battle event, a stone, ...); 790fb0 itself
    // waits while the turn order is held or inputs wait.
    if !super::end_flow::frame_free(b) || b.turns.held || !b.turns.input_cue.is_empty() {
        return None;
    }
    // The ready (DAT 11333c0): the records whose wait is over and that take turns.
    let mut ready: Vec<u8> = (0..r::FULL_SLOTS)
        .filter(|&s| {
            let rec = b.records.get(s);
            waits(rec) && rec.u8_at(r::CTB) == 0 && rec.u8_at(r::TAKES_TURNS) != 0
        })
        .map(|s| s as u8)
        .collect();
    // With one ready, the turn order holds while the title (DAT c9d1, a signed byte) is up for magic 0x1ad (the
    // module's id, MagicFile_GetMagicId 9da3b0) or the commands of [`HELD_BY_TITLE`] (DAT c8d8).
    if !ready.is_empty()
        && (b.magic_file == Some(0x1ad) || HELD_BY_TITLE.contains(&b.globals.command_id))
        && b.notices.title_left() as i8 > 0
    {
        return None;
    }
    if ready.is_empty() {
        b.turns.frames = b.turns.frames.wrapping_add(1);
        if b.turns.frames >= b.turns.frames_per_tick {
            b.turns.frames = 0;
            tick(b);
        }
        return None;
    }
    in_turn_order(b, &mut ready);
    let slot = ready[0];
    if join_input_cue(b, slot, 0, 1, 0) {
        super::overdrive::on_turn(b, save, usize::from(slot));
        b.turns.history.push(slot);
        return Some(slot);
    }
    None
}

/// One CTB tick: every waiting record's wait goes down by one; at 0 it is marked (+0xde8 = 3) and a record that
/// takes no turns starts over at a full turn.
fn tick(b: &mut Battle) {
    let same_order = b.turns.same_order;
    for s in 0..r::FULL_SLOTS {
        let rec = b.records.get_mut(s);
        if !waits(rec) {
            continue;
        }
        let ticks = rec.u8_at(r::TICKS);
        if ticks != 0xff {
            rec.set_u8(r::TICKS, ticks.wrapping_add(1));
        }
        let mut wait = i32::from(rec.u8_at(r::CTB)) - 1;
        if wait < 1 {
            wait = 0;
            rec.set_u8(r::TURN_MARK, 3);
            if rec.u8_at(r::TAKES_TURNS) == 0 {
                wait = i32::from(rec.u8_at(r::CTB_TURN));
            }
        } else if same_order {
            wait = 1;
        }
        rec.set_u8(r::CTB, wait as u8);
    }
}

/// 7b2300: a record's input put into the cue right after `after`'s current one (or before the first not
/// started), and with a priority (`extra` & 0xf0) after the entries of a priority not above it; a turn (kind 0)
/// starts from no wait.
pub fn insert_input(
    b: &mut Battle,
    slot: u8,
    extra: u8,
    turn: u8,
    kind: u8,
    after: u8,
    started: bool,
) -> bool {
    let n = b.turns.input_cue.len();
    if n > 0x3d {
        return false;
    }
    let mut at = None;
    if usize::from(after) < r::FULL_SLOTS {
        let current = b.records.get(usize::from(after)).u8_at(r::INPUT_INDEX);
        if current != 0xff && b.turns.input_cue.get(usize::from(current)).is_some_and(|e| e.slot == after) {
            at = Some(usize::from(current) + 1);
        }
    }
    let mut at = at.unwrap_or_else(|| b.turns.input_cue.iter().position(|e| !e.started).unwrap_or(0));
    if extra & 0xf0 != 0 {
        let mut k = at;
        while k < n {
            let e = b.turns.input_cue[k].extra;
            if e & 0xf0 == 0 || extra < e {
                break;
            }
            k += 1;
        }
        at = k;
    }
    let at = at.min(n);
    let rec = b.records.get_mut(usize::from(slot));
    let c = rec.u8_at(r::IN_CUE).wrapping_add(1);
    rec.set_u8(r::IN_CUE, c);
    if kind == 0 {
        rec.set_u8(r::CTB, 0);
    }
    b.turns.input_cue.insert(at, InputCueEntry { slot, kind, turn, extra, started });
    true
}

/// 7b2020 (MsBtlReadManage, as a record's command starts): the cue's head, when it is the record's and started, is its
/// current input (+0xde4) if it has none: a turn that cut in is started as it joins and has no index until then. Without
/// one its last hit could not end the turn.
pub fn current_input(b: &mut Battle, slot: u8) {
    let heads = b.turns.input_cue.first().is_some_and(|e| e.started && e.slot == slot);
    let rec = b.records.get_mut(usize::from(slot));
    if heads && rec.u8_at(r::INPUT_INDEX) == 0xff {
        rec.set_u8(r::INPUT_INDEX, 0);
    }
}

/// 7b2430: a record joins the input cue.
pub fn join_input_cue(b: &mut Battle, slot: u8, extra: u8, turn: u8, kind: u8) -> bool {
    if b.turns.input_cue.len() >= INPUT_CUE_SIZE {
        return false;
    }
    let rec = b.records.get_mut(usize::from(slot));
    let n = rec.u8_at(r::IN_CUE).wrapping_add(1);
    rec.set_u8(r::IN_CUE, n);
    b.turns.input_cue.push(InputCueEntry { slot, kind, turn, extra, started: false });
    true
}
