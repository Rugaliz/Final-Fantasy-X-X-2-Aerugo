//! The remembered cursor: each character's last command, offered again the next time (the save's setting).

use super::targets::mode;
use super::{Battle, command};

/// One remembered window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Kept {
    /// The window's targets byte (+0x52): it was a targets window.
    targets_window: bool,
    chosen: usize,
    cursors: [i16; 4],
    picks: [u16; 4],
    command: u16,
    targets: u32,
    side: i16,
    mode: i16,
}

/// Windows remembered for a character, and characters.
const DEPTH: usize = 10;
const SLOTS: usize = 0x12;

/// What is remembered, by slot.
#[derive(Debug, Clone, Default)]
pub(super) struct Memory {
    slots: Vec<Option<[Kept; DEPTH]>>,
}

/// Remember the command just finished (a switch is not).
pub(super) fn keep(b: &mut Battle) {
    let m = &mut b.menu;
    let Some(slot) = m.slot.map(usize::from).filter(|&s| s < SLOTS) else { return };
    let second = m.windows.get(1).map_or(0xffff, |w| w.command);
    if matches!(second, 0xffff | 0xfffe | command::SWITCH) {
        return;
    }
    m.memory.slots.resize(SLOTS, None);
    let mut kept = m.memory.slots[slot].unwrap_or_default();
    for (k, w) in kept.iter_mut().zip(m.windows.iter().take(m.current.map_or(0, |c| c + 1))) {
        k.targets_window = w.targets.is_some();
        k.chosen = w.chosen;
        for i in 0..w.chosen.min(4) {
            k.cursors[i] = w.cursors[i];
            k.picks[i] = w.picks[i];
        }
        k.command = w.command;
        k.targets = w.targets.unwrap_or(0);
        k.side = w.target_side;
        k.mode = w.target_mode;
    }
    m.memory.slots[slot] = Some(kept);
}

/// The window just opened takes what is remembered of it, when it opened for the same command.
pub(super) fn recall(b: &mut Battle, slot: u8) {
    let m = &mut b.menu;
    let Some(i) = m.current.filter(|&i| i < DEPTH) else { return };
    let Some(Some(kept)) = m.memory.slots.get(usize::from(slot)) else { return };
    let k = kept[i];
    let second = m.windows.get(1).map_or(0, |w| w.command);
    let w = &mut m.windows[i];
    if matches!(second, 0xffff | 0xfffe) || w.command != k.command {
        return;
    }
    if w.targets.is_none() {
        let pick = k.picks[w.chosen.min(3)];
        match w.entries.iter().position(|&e| e == pick) {
            Some(at) => {
                let at = at as i16;
                let total = w.entries.len() as i16;
                if let Some(c) = w.cursors.get_mut(w.chosen) {
                    *c = at;
                }
                if let Some(p) = w.picks.get_mut(w.chosen) {
                    *p = pick;
                }
                w.top = (at / w.columns - 1) * w.columns;
                if total < w.rows * w.columns {
                    w.top = 0;
                } else {
                    if at < w.columns {
                        w.top = 0;
                    }
                    let lines = (total - 1 + w.columns) / w.columns;
                    if (lines - 1) * w.columns - 1 < at {
                        w.top = (lines - w.rows) * w.columns;
                    }
                }
                w.cursor = at;
                // 899ac0 also gives the window the kept record's targets byte (+0x52); the same command opens the
                // same kind of window, so it stays a list window.
                if k.targets_window {
                    log::error!(
                        "GAP: a list window recalled from a kept targets window (899ac0 turns it into one): not ported"
                    );
                }
            }
            None => {
                w.top = 0;
                w.cursor = 0;
            }
        }
        return;
    }
    if k.targets == 0 {
        return;
    }
    let t = &mut m.targets;
    let list = if k.side == 0 { &t.party } else { &t.enemies };
    match k.mode {
        mode::SINGLE => {
            let Some(at) = list.iter().position(|&c| c == k.targets) else { return };
            t.index = at as i16;
            t.chosen = list[at];
            t.front = (0..0x1c).rfind(|&s| t.chosen >> s & 1 != 0);
        }
        mode::GROUP => {
            let Some(at) = list.iter().position(|&c| c & k.targets != 0) else { return };
            t.index = at as i16;
            t.chosen = list[at];
            t.front = None;
        }
        mode::SIDE => {
            t.index = 0;
            t.chosen = list.first().copied().unwrap_or(0);
            t.front = None;
        }
        _ => return,
    }
    t.side = k.side;
}
