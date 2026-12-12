//! The Libra window: Scan's page about its target (the scan text, its name, HP / MP, strength and magic, the
//! element rows, the statuses it cannot take), opened and closed by the Scan effect (magic_0020's SDK calls 0x5d8 /
//! 0x5dc / 0x5d4 / 0x5d0) and closed by the player. Trace: re/spec/libra-window.md (891a30 / 895390 / 89a160 /
//! ToDrawLibraWin 89bc80 / _TOBtlDrawLibraLeft 89bf70 / 89c7d0).

use crate::battle::Battle;
use crate::battle::records::Fields;

/// The window's state (DAT 133f6a8: 0 none, 1 opened, 2 sliding in, 3 / 4 shown and waiting for the confirm
/// button, 5 closed by the player, 6..8 winding down after the effect's close), its target (f6aa), the slide's
/// frames left (f702), the status texts (menu_txt ids, f6b2..; f6b0 their count), the one shown (f6ae) and its
/// frames left (f6ac).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Libra {
    pub state: u16,
    pub target: u8,
    pub slide: i32,
    pub statuses: Vec<u16>,
    pub status_at: usize,
    pub status_wait: i16,
}

/// 0x5d8 (897dc0): the window's places read from the battle script's layout (dum28 .. dum30; not drawn by
/// this window's draw) and its state cleared.
pub fn reset(b: &mut Battle) {
    b.menu.libra = Libra::default();
}

/// 0x5dc (898bd0): the window opened on `target` (state 1) and set up (89a160).
pub fn open(b: &mut Battle, target: u8) {
    b.menu.libra.state = 1;
    set_up(b, target);
    report_gaps(b, target);
}

/// MsGetMenuChrInfo(target, 2) (78f7c0), the text 89c7d0 draws: a monster's scan text (+0x190) unless its
/// +0xf75 names a text of the battle's own table (DAT 112a9b8: none here, not ported); a party member's ply_rom
/// second text.
pub fn scan_text(b: &Battle, target: u8) -> Option<Vec<u8>> {
    use crate::battle::records as r;
    let t = usize::from(target);
    let rec = b.records.get(t);
    if rec.u8_at(0xf75) != 0xff {
        return None;
    }
    if r::is_monster_slot(t) {
        let raw = rec.get(r::SCAN_TEXT..r::SCAN_TEXT + r::SCAN_TEXT_SIZE).unwrap_or_default();
        return Some(raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())].to_vec());
    }
    let tables = b.tables.as_ref()?;
    crate::battle::kernel_record(&tables.ply_rom, t as u32)
        .and_then(|k| tables.ply_rom.text(&k, 8))
        .map(<[u8]>::to_vec)
}

/// What the window's draw cannot show of this target, said once as it opens: a scan text from the battle's own
/// table, and macros in the text (89c7d0 draws it through window 0, 9016b0's first argument, so its codes
/// 0x12..0x23, class 3 of 8df610, are drawn by 8e9ca0).
fn report_gaps(b: &Battle, target: u8) {
    let Some(scan) = scan_text(b, target) else {
        log::error!(
            "GAP: the Libra window: a scan text from the table at DAT 112a9b8 (+0xf75) is not ported"
        );
        return;
    };
    let mut i = 0;
    while i < scan.len() {
        if (0x12..=0x23).contains(&scan[i]) {
            log::error!(
                "GAP: the Libra window: a macro ({:02x}) in the scan text (8e9ca0) is not drawn",
                scan[i]
            );
            return;
        }
        i += crate::msgwin::step(&scan[i..]).max(1);
    }
}

/// 0x5d4 (897770): the window's state.
pub fn state(b: &Battle) -> u16 {
    b.menu.libra.state
}

/// 0x5d0 (890ec0): the effect closes the window (state 6).
pub fn close(b: &mut Battle) {
    b.menu.libra.state = 6;
}

/// 89a160: the statuses the target cannot take as texts: its first status resistances (+0x641, 11 bytes: 0xff
/// → 0x1006 + i; the twelfth: 0 → 0x1011), its counter resistances (+0x64d, 13 bytes: 0xff → 0x1012 + i), its
/// second word's immunities (+0x65a bits 0..14 but 9 → 0x1020 + i). The cycle starts at the first with 0x14
/// frames.
fn set_up(b: &mut Battle, target: u8) {
    let rec = b.records.get(usize::from(target));
    let mut list = Vec::new();
    for i in 0..12u16 {
        let v = rec.u8_at(0x641 + usize::from(i));
        if i == 11 {
            if v == 0 {
                list.push(0x1011);
            }
        } else if v == 0xff {
            list.push(0x1006 + i);
        }
    }
    list.extend((0..13u16).filter(|&i| rec.u8_at(0x64d + usize::from(i)) == 0xff).map(|i| 0x1012 + i));
    let word = rec.u16_at(0x65a);
    list.extend((0..15u16).filter(|&i| i != 9 && word >> i & 1 != 0).map(|i| 0x1020 + i));
    let l = &mut b.menu.libra;
    l.target = target;
    l.status_at = 0;
    l.status_wait = 0x14;
    l.statuses = list;
}

/// 891a30 (each battle frame in 89ae20): 1 → 2 with the slide's 0x14 frames; 3, 6 and 7 step on; 4 waits for the
/// confirm button (taken as pressed under Auto Battle) and clicks; 8 ends the window.
pub fn frame(b: &mut Battle) {
    let l = &mut b.menu.libra;
    match l.state {
        1 => {
            l.slide = 0x14;
            l.state += 1;
        }
        3 | 6 | 7 => l.state += 1,
        4 => {
            let pressed = if b.globals.auto_battle { super::pad::CONFIRM } else { b.menu.pad.pressed };
            if pressed & super::pad::CONFIRM != 0 {
                b.menu.click(1);
                b.menu.libra.state += 1;
            }
        }
        8 => l.state = 0,
        _ => {}
    }
}

/// 895390's state work (each drawn frame): state 2 slides in (ToDrawLibraWin's count down, state 3 at its end);
/// in states 3..6 the status shown changes every 0x14 frames (_TOBtlDrawLibraLeft).
pub fn draw_step(b: &mut Battle) {
    let l = &mut b.menu.libra;
    match l.state {
        2 => {
            if l.slide == 0 {
                l.state = 3;
            } else {
                l.slide -= 1;
            }
        }
        3..=6 if !l.statuses.is_empty() => {
            if l.status_wait == 0 {
                l.status_wait = 0x14;
                l.status_at += 1;
                if l.status_at == l.statuses.len() {
                    l.status_at = 0;
                }
            } else {
                l.status_wait -= 1;
            }
        }
        _ => {}
    }
}
