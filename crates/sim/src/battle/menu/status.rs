//! The status window: the rows of those on the field, their numbers running to what they are.

use super::{Battle, Fields, r, windows};

/// A number on its way to its value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gauge {
    to: i32,
    pub shown: i32,
    step: i32,
    frames: i8,
}

/// Frames a number runs.
const FRAMES: i8 = 10;

impl Gauge {
    fn at(v: i32) -> Gauge {
        Gauge { to: v, shown: v, step: 0, frames: 0 }
    }

    fn run(&mut self, v: i32) {
        if v != self.to {
            self.step = (v - self.to) / i32::from(FRAMES);
            self.frames = FRAMES;
            self.to = v;
        }
        if self.frames < 1 {
            self.shown = v;
            self.step = 0;
            self.frames = 0;
        } else {
            self.shown += self.step;
            self.frames -= 1;
        }
    }
}

/// A row of the status window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusRow {
    pub slot: u8,
    pub hp: Gauge,
    pub mp: Gauge,
    /// How weak the shown HP is (0 well, 3 none left).
    pub weak: u8,
    /// The overdrive gauge (of [`OVERDRIVE_FULL`]) as it is and as shown.
    overdrive: i32,
    pub overdrive_shown: i32,
}

/// The full overdrive gauge's length (the menu script's).
pub fn overdrive_full(b: &Battle) -> i32 {
    let script = b.tables.as_ref().and_then(|t| t.menu_script.as_ref());
    script.and_then(|s| s.numbers::<4>("dum9")).map_or(0, |v| i32::from(v[2]))
}

/// The status window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusWindow {
    pub rows: [Option<StatusRow>; 3],
    /// What its rows show: 0 HP, 1 MP, 2 statuses, 3 all of it.
    pub kind: u8,
}

/// A frame of the status window.
pub(super) fn step(b: &mut Battle) {
    let full = overdrive_full(b);
    // (While a command that shows nothing of its own is in front, the rows stay at what they are.)
    let mut held = false;
    let mut kind = 3;
    if b.menu.slot.is_some()
        && let Some(t) = b.tables.as_ref()
    {
        let shows = super::command_bytes(t, b.menu.command()).u8_at(0x22);
        if shows & 1 != 0 {
            kind = shows >> 1 & 3;
            held = kind != b.menu.status.kind;
        } else {
            held = true;
        }
    }
    let list = windows::status_list(b);
    let slots = [0, 1, 2].map(|i| list.get(i).copied());
    let mut status = std::mem::take(&mut b.menu.status);
    if held || (0..3).any(|i| status.rows[i].map(|row| row.slot) != slots[i]) {
        status.rows = slots.map(|slot| {
            let slot = slot?;
            let rec = b.records.get(usize::from(slot));
            let overdrive = overdrive_of(rec, full);
            Some(StatusRow {
                slot,
                hp: Gauge::at(rec.i32_at(r::HP)),
                mp: Gauge::at(rec.i32_at(r::MP)),
                weak: 0,
                overdrive,
                overdrive_shown: overdrive,
            })
        });
    }
    status.kind = kind;
    for row in status.rows.iter_mut().flatten() {
        let rec = b.records.get(usize::from(row.slot));
        row.hp.run(rec.i32_at(r::HP));
        row.weak = crate::battle::setup::weak_level(row.hp.shown, rec.i32_at(r::MAX_HP));
        row.mp.run(rec.i32_at(r::MP));
        row.overdrive = overdrive_of(rec, full);
        if row.overdrive_shown < row.overdrive {
            row.overdrive_shown += 6;
        }
        if row.overdrive < row.overdrive_shown {
            row.overdrive_shown = row.overdrive;
        }
    }
    b.menu.status = status;
}

/// The overdrive gauge's length for a record.
fn overdrive_of(rec: &[u8], full: i32) -> i32 {
    let most = i32::from(rec.u8_at(r::OVERDRIVE_MAX));
    if most < 1 { 0 } else { i32::from(rec.u8_at(r::OVERDRIVE)) * full / most }
}
