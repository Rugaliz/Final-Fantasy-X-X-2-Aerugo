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

/// Frames a status of the list stays.
const STATUS_FRAMES: i16 = 0x14;

/// A row of the status window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusRow {
    pub slot: u8,
    pub hp: Gauge,
    pub mp: Gauge,
    /// How weak the shown HP is (0 well, 3 none left).
    pub weak: u8,
    /// The overdrive gauge (of [`OVERDRIVE_FULL`]) as it is and as shown.
    overdrive: i32,
    pub overdrive_shown: i32,
    /// The statuses it had when the row was set up (menu_txt ids), the one shown and the frames it stays.
    pub statuses: Vec<u16>,
    pub status_at: usize,
    status_wait: i16,
}

/// 898260: a record's statuses as texts: the status word's bits 0..10 (0x1006 on) and bit 11 only while the
/// cause byte +0x5c6 is 0xff (79afc0), its counters (13 bytes at +0x608: 0x1012 on), the second word's bits
/// 0..14 (0x1020 on).
fn statuses(rec: &[u8]) -> Vec<u16> {
    let first = rec.u16_at(r::STATUS);
    let on = |i: &u16| first >> i & 1 != 0 && (*i != 11 || rec.u8_at(0x5c6) == 0xff);
    let mut list: Vec<u16> = (0..12).filter(on).map(|i| 0x1006 + i).collect();
    list.extend((0..13).filter(|&i| rec.u8_at(0x608 + i) != 0).map(|i| 0x1012 + i as u16));
    let second = rec.u16_at(0x616);
    list.extend((0..15).filter(|i| second >> i & 1 != 0).map(|i| 0x1020 + i));
    list
}

/// The list's clock, which its draw runs (896450 kind 2): the next status every 0x15 frames drawn.
pub fn draw_step(b: &mut Battle) {
    if b.menu.status.kind != 2 || !b.globals.menu_on {
        return;
    }
    for row in b.menu.status.rows.iter_mut().flatten() {
        row.draw_step();
    }
}

impl StatusRow {
    fn draw_step(&mut self) {
        if self.statuses.is_empty() {
            return;
        }
        self.status_wait -= 1;
        if self.status_wait < 0 {
            self.status_wait = STATUS_FRAMES;
            self.status_at = (self.status_at + 1) % self.statuses.len();
        }
    }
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
    if held || (0..3).any(|i| status.rows[i].as_ref().map(|row| row.slot) != slots[i]) {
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
                statuses: statuses(rec),
                status_at: 0,
                status_wait: STATUS_FRAMES,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 898260 on a record: bits 0 and 11 of the word (11 for its cause only), counters 2 and 12, bits 0 and 14 of
    /// the second word.
    #[test]
    fn statuses_as_texts() {
        let mut rec = vec![0u8; 0xf90];
        rec[0x606..0x608].copy_from_slice(&0x0801u16.to_le_bytes());
        rec[0x60a] = 3;
        rec[0x614] = 1;
        rec[0x616..0x618].copy_from_slice(&0x4001u16.to_le_bytes());
        assert_eq!(statuses(&rec), [0x1006, 0x1014, 0x101e, 0x1020, 0x102e]);
        rec[0x5c6] = 0xff;
        assert_eq!(statuses(&rec), [0x1006, 0x1011, 0x1014, 0x101e, 0x1020, 0x102e]);
    }

    /// 896450's clock: 0x14 frames set at the row's set-up, one read before it is taken off.
    #[test]
    fn a_status_stays_21_frames() {
        let mut row =
            StatusRow { statuses: vec![0x1006, 0x1012], status_wait: STATUS_FRAMES, ..StatusRow::default() };
        let shown: Vec<usize> = (0..64)
            .map(|_| {
                row.draw_step();
                row.status_at
            })
            .collect();
        assert_eq!(shown.iter().position(|&k| k == 1), Some(20));
        assert_eq!(shown[20..].iter().position(|&k| k == 0), Some(21));
    }
}
