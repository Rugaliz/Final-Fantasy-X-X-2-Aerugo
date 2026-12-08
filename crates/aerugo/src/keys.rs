//! The keyboard as the remaster reads it: its bindings (the settings', the defaults `KEY_BINDINGS` until changed; GameSetting.ini's
//! ffxKeyBinding when it has none), each a key number whose DirectInput scancode the remaster keeps
//! ([`KEY_SCANCODES`] at number − 28), and the pad word bit each binding slot gives (6315c0: slots 0–13, the
//! second keys 49–62 in the same order). The keys are the physical ones SDL reports (not egui's, which the pad's
//! buttons also press for the windows of the app).

use std::collections::HashSet;

use aerugo_platform::sdl3::keyboard::Scancode;
use aerugo_sim::button_icons::{SECOND_KEYS, SLOT_BITS};
use aerugo_sim::traced_tables::KEY_SCANCODES;

/// SDL's scancode of a DirectInput scancode (the ones the remaster's key numbers have).
fn scancode_of_dik(dik: u8) -> Option<Scancode> {
    use Scancode as S;
    Some(match dik {
        0x01 => S::Escape,
        0x02 => S::_1,
        0x03 => S::_2,
        0x04 => S::_3,
        0x05 => S::_4,
        0x06 => S::_5,
        0x07 => S::_6,
        0x08 => S::_7,
        0x09 => S::_8,
        0x0a => S::_9,
        0x0b => S::_0,
        0x0c => S::Minus,
        0x0d => S::Equals,
        0x0e => S::Backspace,
        0x0f => S::Tab,
        0x10 => S::Q,
        0x11 => S::W,
        0x12 => S::E,
        0x13 => S::R,
        0x14 => S::T,
        0x15 => S::Y,
        0x16 => S::U,
        0x17 => S::I,
        0x18 => S::O,
        0x19 => S::P,
        0x1a => S::LeftBracket,
        0x1b => S::RightBracket,
        0x1c => S::Return,
        0x1d => S::LCtrl,
        0x1e => S::A,
        0x1f => S::S,
        0x20 => S::D,
        0x21 => S::F,
        0x22 => S::G,
        0x23 => S::H,
        0x24 => S::J,
        0x25 => S::K,
        0x26 => S::L,
        0x27 => S::Semicolon,
        0x28 => S::Apostrophe,
        0x29 => S::Grave,
        0x2a => S::LShift,
        0x2b => S::Backslash,
        0x2c => S::Z,
        0x2d => S::X,
        0x2e => S::C,
        0x2f => S::V,
        0x30 => S::B,
        0x31 => S::N,
        0x32 => S::M,
        0x33 => S::Comma,
        0x34 => S::Period,
        0x35 => S::Slash,
        0x36 => S::RShift,
        0x37 => S::KpMultiply,
        0x38 => S::LAlt,
        0x39 => S::Space,
        0x3b => S::F1,
        0x3c => S::F2,
        0x3d => S::F3,
        0x3e => S::F4,
        0x3f => S::F5,
        0x40 => S::F6,
        0x41 => S::F7,
        0x42 => S::F8,
        0x43 => S::F9,
        0x44 => S::F10,
        0x47 => S::Kp7,
        0x48 => S::Kp8,
        0x49 => S::Kp9,
        0x4a => S::KpMinus,
        0x4b => S::Kp4,
        0x4c => S::Kp5,
        0x4d => S::Kp6,
        0x4e => S::KpPlus,
        0x4f => S::Kp1,
        0x50 => S::Kp2,
        0x51 => S::Kp3,
        0x52 => S::Kp0,
        0x53 => S::KpPeriod,
        0x57 => S::F11,
        0x58 => S::F12,
        0x9c => S::KpEnter,
        0x9d => S::RCtrl,
        0xb5 => S::KpDivide,
        0xb8 => S::RAlt,
        0xc7 => S::Home,
        0xc8 => S::Up,
        0xc9 => S::PageUp,
        0xcb => S::Left,
        0xcd => S::Right,
        0xcf => S::End,
        0xd0 => S::Down,
        0xd1 => S::PageDown,
        0xd2 => S::Insert,
        0xd3 => S::Delete,
        _ => return None,
    })
}

/// A key number's key (none for numbers without a scancode).
fn key_of_number(number: i32) -> Option<Scancode> {
    let dik = *KEY_SCANCODES.get(usize::try_from(number.checked_sub(28)?).ok()?)?;
    scancode_of_dik(dik)
}

/// The key bound to a slot (none when the slot has none): the bindings in use (the settings').
fn bound(slot: usize) -> Option<Scancode> {
    key_of_number(aerugo_sim::button_icons::binding(slot))
}

/// The pad word the pad's buttons held give: each pad slot (14–27, in the keyboard slots' order) bound to a
/// button held sets the slot's bit (6315c0's map).
pub fn pad_buttons(held: u32) -> u32 {
    let mut w = 0;
    for (k, &bit) in SLOT_BITS.iter().enumerate() {
        let n = aerugo_sim::button_icons::binding(PAD_SLOTS + k);
        if (0..32).contains(&n) && held & (1 << n) != 0 {
            w |= u32::from(bit);
        }
    }
    w
}

/// The first pad slot.
pub const PAD_SLOTS: usize = 14;
/// The pad slots of confirm and cancel.
pub const PAD_CONFIRM: usize = 18;
pub const PAD_CANCEL: usize = 19;

/// The key numbers of the keys held (0x1c–0x7f: the ones with a scancode), for the Esc menu's key taking.
pub fn numbers_held(held: &HashSet<Scancode>) -> Vec<u8> {
    (0x1c..0x80).filter(|&n| key_of_number(n).is_some_and(|s| held.contains(&s))).map(|n| n as u8).collect()
}

/// The remaster's own keys' slots and bits (6315c0: Turbo 28, Auto Battle 29, Hide HUD 31, Supercharge 33,
/// Encounter 34; their second keys 63, 64, 66, 68, 69; Free Camera 30 and Freeze Time 32 have no bit).
pub const FEATURE_SLOTS: [(usize, usize, u32); 5] =
    [(28, 63, 0x10000), (29, 64, 0x20000), (31, 66, 0x80000), (33, 68, 0x200000), (34, 69, 0x400000)];

/// The pad word the keys held give (the bound keys' slot bits).
pub fn pad_word(held: &HashSet<Scancode>) -> u32 {
    let mut w = 0;
    for &(first, second, bit) in &FEATURE_SLOTS {
        if [first, second].into_iter().any(|slot| bound(slot).is_some_and(|s| held.contains(&s))) {
            w |= bit;
        }
    }
    for (k, &bit) in SLOT_BITS.iter().enumerate() {
        for slot in [k, SECOND_KEYS + k] {
            if bound(slot).is_some_and(|s| held.contains(&s)) {
                w |= u32::from(bit);
            }
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults: the arrows, C confirms (circle), X cancels (cross), V is triangle, Z square, Enter and
    /// Backspace the second confirm and cancel.
    #[test]
    fn default_keys() {
        let word = |keys: &[Scancode]| pad_word(&keys.iter().copied().collect());
        assert_eq!(word(&[Scancode::Up]), 0x1000);
        assert_eq!(word(&[Scancode::C]), 0x20);
        assert_eq!(word(&[Scancode::X]), 0x40);
        assert_eq!(word(&[Scancode::V]), 0x10);
        assert_eq!(word(&[Scancode::Z]), 0x80);
        assert_eq!(word(&[Scancode::Return]), 0x20);
        assert_eq!(word(&[Scancode::Backspace]), 0x40);
        assert_eq!(word(&[Scancode::B, Scancode::N]), 0x900);
        assert_eq!(word(&[Scancode::S, Scancode::D, Scancode::PageUp, Scancode::PageDown]), 0xf);
    }
}
