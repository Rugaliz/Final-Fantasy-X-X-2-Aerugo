//! The battle's notices: the line at the top of the screen that tells of something (first strikes, what was
//! stolen or learned), one after another from a cue, and the title of the command being done.

use super::Battle;
use super::records::Fields;

/// Notices the cue holds.
const CUE: usize = 4;
/// Frames a title stays at least when it is let go early.
const TITLE_LEAST: i32 = 0x2d;

/// What a notice tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Preemptive,
    Ambushed,
    /// An item and how many (one 1; none to steal 0; the theft failed −1).
    Stolen {
        item: u16,
        count: i32,
    },
    /// A battle text about a record.
    About {
        slot: u8,
        text: u32,
    },
    /// A command learned.
    Learned {
        slot: u8,
        command: u16,
    },
    /// An overdrive mode learned.
    Mode {
        slot: u8,
        mode: u32,
    },
    /// Gil stolen (none −1 and below, all gone 0).
    Gil(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    notice: Notice,
    /// Frames it is up, and of those how many must be left for confirm not to put it away.
    frames: i8,
    least: i8,
}

/// The notices' state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notices {
    cue: Vec<Entry>,
    /// The line up, its frames left and the frames from which confirm ends it.
    pub line: Option<Vec<u8>>,
    frames: i8,
    least: i8,
    /// The command's title, its frames left and its frames in all.
    pub title: Option<Vec<u8>>,
    title_frames: i32,
    title_all: i32,
    /// Who strikes first has been told.
    first_told: bool,
}

impl Notices {
    /// A notice is up or waits (the turns and the next command wait for it).
    pub fn any(&self) -> bool {
        !self.cue.is_empty()
    }

    /// The title's frames left (DAT c9d1).
    pub fn title_left(&self) -> i32 {
        self.title_frames
    }

    /// The title's frames in all (DAT c9d2).
    pub fn title_all(&self) -> i32 {
        self.title_all
    }
}

/// Put a notice into the cue (the title goes away). Whether it had room.
pub fn cue(b: &mut Battle, notice: Notice, least: i8, frames: i8) -> bool {
    if b.notices.cue.len() >= CUE {
        return false;
    }
    drop_title(b);
    b.notices.cue.push(Entry { notice, frames, least });
    true
}

/// The title goes away.
pub fn drop_title(b: &mut Battle) {
    b.notices.title = None;
    b.notices.title_frames = 0;
    b.notices.title_all = 0;
}

/// The title goes away, once it has been up its least.
pub fn let_title_go(b: &mut Battle) {
    let n = &mut b.notices;
    if n.title_all - TITLE_LEAST < n.title_frames {
        n.title_frames += TITLE_LEAST - n.title_all;
        return;
    }
    drop_title(b);
}

/// A command's name as the title, for `frames`, when it is one that has a title.
pub fn open_title(b: &mut Battle, id: u16, frames: i32) {
    let Some(tables) = b.tables.as_ref() else { return };
    let Some((table, n)) = super::menu::command_kernel(tables, id) else { return };
    let Some(k) = super::kernel_record(table, n) else { return };
    if k.bytes.u16_at(0x1c) & 4 == 0 {
        return;
    }
    let name = table.text(&k, 0).unwrap_or_default().to_vec();
    b.notices.title = Some(name);
    b.notices.title_frames = frames;
    b.notices.title_all = frames;
}

/// A frame of the title.
pub fn title_frame(b: &mut Battle) {
    if b.notices.title_frames > 0 {
        b.notices.title_frames -= 1;
        if b.notices.title_frames < 1 {
            drop_title(b);
        }
    }
}

/// A frame of the notices; `confirm` goes down.
pub fn frame(b: &mut Battle, confirm: bool) {
    b.notices.frames = (b.notices.frames - 1).max(0);
    while let Some(&head) = b.notices.cue.first() {
        if b.notices.line.is_none() {
            if matches!(head.notice, Notice::Learned { .. } | Notice::Mode { .. }) {
                super::sounds::reg_play(b, 0xff, 0x39);
            }
            b.notices.line = Some(text(b, head.notice));
            b.notices.frames = head.frames;
            b.notices.least = head.least;
            continue;
        }
        let n = &b.notices;
        if (!confirm || n.least <= n.frames) && n.frames != 0 {
            break;
        }
        let n = &mut b.notices;
        n.line = None;
        n.frames = 0;
        n.least = 0;
        n.cue.remove(0);
    }
}

/// A notice's line: the battle's text with its values in.
fn text(b: &Battle, notice: Notice) -> Vec<u8> {
    let Some(tables) = b.tables.as_ref() else { return Vec::new() };
    let of = |id| tables.rom_text(&tables.battle_text, id);
    let name = |slot: u8| super::menu::view::record_name(b, usize::from(slot));
    let number = |v: i32| crate::menu_text::digits(v);
    let command = |id: u16| super::menu::view::command_name(tables, id);
    match notice {
        Notice::Preemptive => of(0x3002),
        Notice::Ambushed => of(0x3003),
        Notice::Stolen { item, count } => {
            let id = match count {
                -1 => 0x3007,
                0 => 0x3008,
                1 => 0x3005,
                _ => 0x3006,
            };
            with_values(&of(id), &[command(item), number(count)])
        }
        Notice::About { slot, text } => with_values(&of(text), &[name(slot)]),
        Notice::Learned { slot, command: id } => with_values(&of(0x300d), &[name(slot), command(id)]),
        Notice::Mode { slot, mode } => {
            let mode = tables.rom_text(&tables.menu_text, mode + 0x1033);
            with_values(&of(0x300f), &[name(slot), mode])
        }
        Notice::Gil(gil) => {
            let id = match gil {
                0 => 0x3019,
                g if g > 0 => 0x3018,
                _ => 0x301a,
            };
            with_values(&of(id), &[number(gil)])
        }
    }
}

/// A text with its value placeholders ({12:30} the first…) filled in.
fn with_values(text: &[u8], values: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        match (text[i], text.get(i + 1)) {
            (0x12, Some(&n)) => {
                if let Some(v) = values.get(usize::from(n.wrapping_sub(0x30))) {
                    out.extend(v);
                }
                i += 2;
            }
            (0x06..=0x0b | 0x0d | 0x0e | 0x10 | 0x13..=0x2f, Some(&n)) => {
                out.extend([text[i], n]);
                i += 2;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The notice of who strikes first, as the battle starts (once).
pub fn first_strike(b: &mut Battle) {
    if std::mem::replace(&mut b.notices.first_told, true) {
        return;
    }
    /// The one battle whose ambush is told longer.
    const LONG_AMBUSH: u32 = 0x01e6_0046;
    match b.first_attack {
        1 => {
            cue(b, Notice::Preemptive, 0x11, 0x19);
        }
        2 => {
            let frames = if b.label() == LONG_AMBUSH { 100 } else { 0x19 };
            cue(b, Notice::Ambushed, 0x11, frames);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_into_their_places() {
        let text = [0x09, 0x30, 0x50, 0x12, 0x30, 0x3a, 0x12, 0x31];
        assert_eq!(with_values(&text, &[vec![1], vec![2, 3]]), vec![0x09, 0x30, 0x50, 1, 0x3a, 2, 3]);
    }
}
