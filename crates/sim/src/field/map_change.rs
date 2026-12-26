//! Map changes the scripts ask for (0011 / 00ab with the save's fade, 010b / 010c without).
//!
//! The request only stands while the system block's byte 0 has bit 7 (the block's setup sets it; a request
//! clears it, 00be sets it again). It turns the player's control off, moves the save's map and entrance to the
//! previous ones and the target's into their place (a negative target returns to the place the save keeps at
//! +0xb8), turns bit 7 off and bit 1 of the +0x210 word on, starts the positional sounds' fade out (−1/15 a
//! frame) and sets the frames to wait: 0011 the save's +0x12 frames with a fade to black (+0x11 = 0) or white
//! (1); 010b none (30 on map 0x109). Each frame before the scripts the wait counts down, then one more frame
//! when there was a wait, then the next scene is set up (the remaster shows its loading screen first, except
//! for scenes 0x17, 0x15c and 0x10c at story 0x1a9).

use aerugo_script::vm::NativeCall;

use super::FieldState;
use crate::rules::Rules;

/// The map the original's map change treats as the software reset (the title). Of the game's events only the developers'
/// test01 and scene6 ask for it.
const RESET_TARGET: i32 = 399;
/// The title's event, in both games.
const TITLE: u16 = 0x17;

/// A map change under way: the frames left and the one extra frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapChange {
    pub frames: i32,
    pub extra: i32,
}

/// The scene the map change sets up next: the save's map and entrance, and whether the remaster's loading
/// screen comes up for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextScene {
    pub map: i32,
    pub entrance: i32,
    pub loading_screen: bool,
}

fn u16_at(save: &[u8], at: usize) -> u16 {
    save.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn set_u16(save: &mut [u8], at: usize, v: u16) {
    if let Some(b) = save.get_mut(at..at + 2) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

fn byte(save: &[u8], at: usize) -> u8 {
    save.get(at).copied().unwrap_or(0)
}

fn set_byte(save: &mut [u8], at: usize, v: u8) {
    if let Some(b) = save.get_mut(at) {
        *b = v;
    }
}

/// AtelSetPreBgPage (88eaf0): the save's map number (+4) and walk mesh page (+8), those before them at +6 and +0xa
/// (a loaded file's from where it kept them, +0xc6 and +0xca, the first time).
pub fn set_map_and_page(save: &mut [u8], map: u16, page: u16) {
    let (was_map, was_page) = if byte(save, 0x2a) != 0 { (0xc6, 0xca) } else { (4, 8) };
    set_u16(save, 6, u16_at(save, was_map));
    set_u16(save, 0xa, u16_at(save, was_page));
    set_u16(save, 4, map);
    set_byte(save, 0x2a, 0);
    set_u16(save, 8, page);
}

/// Whether the save's event becomes the target: in FFX-2 the title's name stays but for the film player and Last
/// Mission's first event (what comes after the title's own events is a save's business).
fn takes_the_name(rules: &Rules, now: u16, target: u16) -> bool {
    rules.title_keeps_its_name.is_none_or(|l| l.contains(&i32::from(target)) || target != 0 && now != TITLE)
}

/// The save's place words for a change to `target` by `entrance` (TkSetEventJump 88ea60): the map and entrance
/// before it move to +2 / +0xd and the new ones go to +0 / +0xc. Target −1 resumes a loaded file: the map and
/// entrance it was saved for (+0xba, +0xb8, which is then cleared), and the map and entrance before them
/// (+0xc2, +0xce).
pub fn shift_place(save: &mut [u8], rules: &Rules, target: i32, entrance: i8) {
    let (map, entrance) = if target < 0 {
        let back = u16_at(save, 0xb8);
        set_u16(save, 0xb8, 0);
        (u16_at(save, 0xba), back as u8)
    } else {
        (target as u16, entrance as u8)
    };
    set_byte(save, 0xd, byte(save, 0xc));
    set_u16(save, 2, u16_at(save, 0));
    if takes_the_name(rules, u16_at(save, 0), map) {
        set_u16(save, 0, map);
    }
    set_byte(save, 0xc, entrance);
    if target < 0 {
        set_u16(save, 2, u16_at(save, 0xc2));
        set_byte(save, 0xd, byte(save, 0xce));
    }
}

/// The save's map and entrance for the change (the save's place words shifted, as the original's map change does).
fn shift_save(g: &mut FieldState, save: &mut [u8], target: i32, entrance: i8) {
    let rules = g.rules();
    if target == RESET_TARGET && rules.title_keeps_its_name.is_none() {
        log::error!("GAP: map change to the software reset target {RESET_TARGET} (soft reset not ported)");
        g.soft_reset = true;
        return;
    }
    if target == 0x17 {
        // 645310 → 69f000: clear every VFX the remaster's instance list is holding.
        clear_vfx(g);
    }
    shift_place(save, rules, target, entrance);
    g.map_change = Some(MapChange { frames: 0, extra: 0 });
}

/// 69f000: every VFX instance let go. The sim holds those draws on the field and in instance 0.
fn clear_vfx(g: &mut FieldState) {
    g.vfx = std::sync::Arc::new(Vec::new());
    if let Some(e) = g.et.eternal.as_mut() {
        e.render.clear();
        e.render_finals.clear();
    }
}

/// A map change request: `with_fade` for 0011 / 00ab.
pub fn request(g: &mut FieldState, c: &mut NativeCall, target: i32, entrance: i8, with_fade: bool) {
    request_with(g, &mut c.memory.global[0], target, entrance, with_fade);
}

/// The same request with the save at hand (AtelSetEventJump2 86fec0 without the fade, 86ff40 with it).
pub fn request_with(g: &mut FieldState, save: &mut [u8], target: i32, entrance: i8, with_fade: bool) {
    // The original's other gate is its debug switch, off in a release build.
    if g.workers.sys.state & crate::workers::state::MAP_CHANGE_OPEN == 0 {
        return;
    }
    g.control_off();
    shift_save(g, save, target, entrance);
    // A battle asked for but not started is dropped (its keep switch is a debug setting).
    if matches!(g.battle, Some((_, false))) {
        g.battle = None;
        g.battle_bodies_dispose();
        g.battle_state = None;
        g.battle_scripts = None;
    }
    g.workers.sys.state &= !crate::workers::state::MAP_CHANGE_OPEN;
    g.workers.sys.play |= crate::workers::play::MAP_CHANGE_ASKED;
    g.pos_sounds.rate = f32::from_bits(0xbd88_8889);
    let frames = if with_fade {
        let frames = byte(save, 0x12);
        let white = match byte(save, 0x11) {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        if let Some(white) = white {
            g.globals.screen.fade(i16::from(frames), false, white);
        }
        i32::from(frames)
    } else if u16_at(save, 2) == g.rules().slow_to_leave {
        0x1e
    } else {
        0
    };
    if let Some(m) = &mut g.map_change {
        *m = MapChange { frames, extra: frames };
    }
}

/// The frame's check before the scripts: the wait counts down, then the next scene is due.
pub fn frame(g: &mut FieldState, save: &[u8]) -> Option<NextScene> {
    let m = g.map_change.as_mut()?;
    if m.frames >= 1 {
        m.frames -= 1;
        return None;
    }
    if m.extra >= 1 {
        m.extra = 0;
        return None;
    }
    g.map_change = None;
    let map = i32::from(u16_at(save, 0));
    let story = u16_at(save, 0xbec);
    let loading_screen = !(map == 0x17 || map == 0x15c || (map == 0x10c && story == 0x1a9));
    Some(NextScene { map, entrance: i32::from(byte(save, 0xc)), loading_screen })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's Baaj save (bjyt0400, saved at the sphere): +0 63, +0xc 0, +0xb8 4, +0xba 63, +0xc2 63,
    /// +0xce 1. A load's change to target −1 resumes by entrance 4 (the running original stands Tidus there).
    #[test]
    fn a_loaded_file_resumes_where_it_was_saved() {
        let mut save = vec![0u8; 0x100];
        save[0..2].copy_from_slice(&63u16.to_le_bytes());
        save[0xb8] = 4;
        save[0xba..0xbc].copy_from_slice(&63u16.to_le_bytes());
        save[0xc2..0xc4].copy_from_slice(&63u16.to_le_bytes());
        save[0xce] = 1;
        shift_place(&mut save, Rules::of(aerugo_formats::Game::Ffx), -1, 0);
        assert_eq!((u16_at(&save, 0), save[0xc], u16_at(&save, 0xb8)), (63, 4, 0));
        assert_eq!((u16_at(&save, 2), save[0xd]), (63, 1));
    }

    /// FFX-2's title keeps its name in the save on a map change, but for the film player New Game goes to.
    #[test]
    fn the_title_keeps_its_name_in_ffx2() {
        let rules = Rules::of(aerugo_formats::Game::Ffx2);
        let change = |from: u16, to: i32| {
            let mut save = vec![0u8; 0x100];
            save[0..2].copy_from_slice(&from.to_le_bytes());
            shift_place(&mut save, rules, to, 0);
            (u16_at(&save, 0), u16_at(&save, 2))
        };
        assert_eq!(change(0x17, 0x11e), (0x11e, 0x17));
        assert_eq!(change(0x17, 0xb8), (0x17, 0x17));
        assert_eq!(change(0xb8, 0xb9), (0xb9, 0xb8));
    }
}
