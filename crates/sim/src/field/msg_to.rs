//! Message windows as the original's message module runs them: per window a frame (its open and close steps by
//! frame type), a text (pages revealed character by character) and a choice record, stepped once a frame after
//! the event step; the event side's window state follows the frame each frame, and a press while a window waits
//! sets the system block's advance bit.
//!
//! Frame states: 0 none, 1 opening, 2 shown, 3 closing, 4 closed. Frame type 0 grows from its left edge by
//! 0x2aa / 0x1000 of its width a frame and shrinks the same way; types 1 and 2 open at once and close after their
//! countdown. The text's handler follows the frame's state: it reveals once the frame is shown.
//!
//! A page runs up to the next byte below 3 (0 the end, 1 and 2 page breaks). Its count: glyphs, {0b:xx} and
//! {09:c0+n} one each. The reveal adds speed × the rate (30, or 25 for language types 2–6) to an accumulator a
//! frame and shows one character per 30 (the 25 divisor belongs to a game-language switch that is 0 in a release
//! build); the speed is the value native 0259 sets (2 at start). The draw pass applies the text's
//! codes as they are reached: {09:30} reveals the page at once (each drawn glyph shows the next), {09:3n} sets the
//! rate n, {09:c0+n} waits n frames.

use super::{FieldState, Window};
use crate::ffx2::window;
use aerugo_formats::Game;

/// Frame handlers by state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FrameStep {
    #[default]
    None,
    Open,
    Shown,
    Close,
    Closed,
}

/// The window's frame object (the original's 0x7c record).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Frame {
    /// +0: the frame is up.
    pub on: bool,
    /// +4 frame type, +6 the open fraction (of 0x1000), +8 state, +0xc the close countdown, +0x10 the width.
    pub kind: u16,
    pub t: i16,
    pub state: i16,
    pub count: i16,
    pub width: i16,
    /// Left edge, the right edge drawn and the one it grows to (+0x28, +0x50, +0x30).
    pub x0: f32,
    pub x1: f32,
    pub target_x1: f32,
    pub step: FrameStep,
}

/// Text handlers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextStep {
    #[default]
    None,
    Init,
    Reveal,
    Auto,
    Closing,
    Closed,
}

/// What a text's markers are for (+0x1c).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Entry {
    #[default]
    None,
    /// 1: choices (the hand).
    Choice,
    /// 2: a number's digits (the box), as the page's layout finds them (8b8880).
    Number,
}

/// A window's input handler (+0xfc).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Input {
    /// 8b64a0: confirm turns the page.
    #[default]
    Page,
    /// 8b64e0.
    Choice,
    /// 8b62b0.
    Number,
}

/// The page as its layout goes through it (8b9a60, once when the page is set up): its macros as their texts and
/// where those lie, each number's digits (their place and count), and every line centred (+0xe).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub bytes: Vec<u8>,
    pub macros: Vec<std::ops::Range<usize>>,
    pub numbers: Vec<(std::ops::Range<usize>, i8)>,
    pub centred: bool,
}

/// The window's text object (the original's 0x130 record).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Text {
    pub on: bool,
    /// +0x2c the phase (1 revealing, 2 page shown, 3 closing, 4 closed) and +0x2e the state the waits read (1
    /// revealing, 2 page shown with more to come, 3 all shown).
    pub phase: u16,
    pub state: u16,
    /// The page: byte offsets of its first byte and of the byte below 3 that ends it.
    pub start: usize,
    pub end: Option<usize>,
    /// +0xa0 shown, +0xa4 shown at the last draw, +0xa8 the page's count, +0xac the rate, +0xb0 the
    /// accumulator, +0xb4 frames to wait.
    pub shown: i32,
    pub drawn_shown: i32,
    pub count: i32,
    pub rate: i32,
    pub acc: i32,
    pub wait: i32,
    pub step: TextStep,
    /// +0x11c: the handler the next page resumes with.
    pub resume: TextStep,
    /// +0x12: pages go on by themselves (flags 0x400).
    pub auto_next: bool,
    /// +0x1e: the text has markers {10:xx} (_TOGetMessageWH: a number's on any page, the choices' on a page shown).
    pub choices: bool,
    /// +0x1c what the markers are for, +0xfc what the window's input does.
    pub entry: Entry,
    pub input: Input,
    /// +8 the text type (flags & 0xf), +0x1a the size type, +0xc (flags 0x1000, or the settings' bit 8 clear) and
    /// +0x10 (flags 0x4000): together with the settings' subtitle bit they decide whether a dialogue is drawn.
    pub kind: u16,
    pub size: u16,
    pub flag_c: bool,
    pub forced: bool,
    /// Left out of this frame's draw (a dialogue subtitle with subtitles off).
    pub hidden: bool,
    /// The dialogue layouts (text types 2 and 3): +0x22 the speaker's name shows (TOSetMessageAuto), +0x24 the
    /// count of the page's first line (the name), +0x28 that and the separator's when there is a name (where the
    /// page's reveal starts), +2 the page has nothing but the name (8b5dc0 then leaves the text undrawn).
    pub names: bool,
    pub name_count: i32,
    pub lead: i32,
    pub name_only: bool,
}

/// The window's choice record (the original's 0x138 record): +1 state (2 chosen), +2 highlighted, +3 the one
/// cancel picks, +4 / +5 the first and the count, +6 picks wanted, +7 picks made, +0x18 the picks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub state: u8,
    pub highlighted: i8,
    pub cancel: i8,
    pub first: i8,
    pub count: i8,
    pub wanted: u8,
    pub picks: Vec<i8>,
}

/// The message module's part of a window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct To {
    /// +0: open; +6: the active window (input goes to it).
    pub open: bool,
    pub active: bool,
    pub frame: Frame,
    pub text: Text,
    pub choice: Choice,
    /// The shown page's layout, for a text with markers.
    pub layout: Option<Layout>,
}

/// The menu pad's repeat: per button the time held and whether it fired, at 30 frames a second.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuPad {
    pub last_held: u32,
    pub time: [f32; 16],
    pub fired: [u8; 16],
    /// This frame: pressed, and pressed or repeating.
    pub pressed: u32,
    pub repeat: u32,
}

const FRAME_TIME: f32 = 1.0 / 30.0;

/// The save image's settings word.
const SETTINGS: usize = 0x3d0c;

/// Left plus right insets by frame type (the frame types' inset table).
const FRAME_INSETS: [i16; 9] = [40, 64, 32, 0, 32, 32, 32, 32, 32];

impl MenuPad {
    fn frame(&mut self, held: u32, stick: [f32; 2]) {
        // 8b7cd0: the pad's own word while a direction button is held, else its other buttons with the stick, near its
        // end (under 0x18 or over 0xe8 of 0–255), as the directions.
        let mut held = held & 0xffff;
        if held & 0xf000 == 0 {
            let axis = |v: f32| (128.0 + v * 128.0).clamp(0.0, 255.0) as i32;
            let (x, y) = (axis(stick[0]), axis(-stick[1]));
            for (on, bit) in [(y < 0x18, 0x1000), (0xe8 < y, 0x4000), (x < 0x18, 0x8000), (0xe8 < x, 0x2000)]
            {
                if on {
                    held |= bit;
                }
            }
        }
        let pressed = (held ^ self.last_held) & held;
        let mut repeat = 0;
        for i in 0..16 {
            let bit = 1u32 << i;
            if bit == 0x800 || bit == 0x100 {
                continue;
            }
            if pressed & bit != 0 && self.fired[i] == 0 {
                repeat |= bit;
            }
            if held & bit == 0 {
                self.fired[i] = 0;
                self.time[i] = 0.0;
            } else {
                self.fired[i] = self.fired[i].wrapping_add(1);
                self.time[i] += FRAME_TIME;
            }
            if self.time[i] > 0.233_333_32 {
                repeat |= bit;
                self.fired[i] = 4;
                self.time[i] = f32::from_bits(0x3e08_8888);
            }
        }
        self.last_held = held;
        self.pressed = pressed;
        self.repeat = repeat;
    }

    /// FFX-2's: the stick counts as a direction a little sooner, and a button held repeats by the frames counted, the
    /// seventh after its press and then every third.
    fn frame_ffx2(&mut self, held: u32, stick: [f32; 2]) {
        let mut held = held & 0xffff;
        if held & 0xf000 == 0 {
            let axis = |v: f32| (128.0 + v * 128.0).clamp(0.0, 255.0) as i32;
            let (x, y) = (axis(stick[0]), axis(-stick[1]));
            for (on, bit) in
                [(y <= 0x20, 0x1000), (0xe0 <= y, 0x4000), (x <= 0x20, 0x8000), (0xe0 <= x, 0x2000)]
            {
                if on {
                    held |= bit;
                }
            }
        }
        (self.pressed, self.repeat) = (held & !self.last_held, 0);
        for (i, count) in self.fired.iter_mut().enumerate() {
            let bit = 1u32 << i;
            if matches!(bit, 0x800 | 0x100) {
                continue;
            }
            if self.pressed & bit == 0 {
                *count = count.wrapping_add(1);
            } else if *count == 0 {
                self.repeat |= bit;
            }
            if held & bit == 0 {
                *count = 0;
            }
            if *count == 7 {
                self.repeat |= bit;
                *count = 4;
            }
        }
        self.last_held = held;
    }
}

/// Element kinds of the text stream: 1 end or page break, 2 a code with an argument byte, 3 a macro, 4
/// anything else (a glyph).
fn kind(b: u8) -> u8 {
    match b {
        0..=3 => 1,
        7..=0xb | 0xd | 0xe | 0x10 => 2,
        0x12..=0x23 => 3,
        _ => 4,
    }
}

/// Bytes an element takes.
fn step_len(bytes: &[u8]) -> usize {
    match bytes.first() {
        None | Some(0) => 0,
        Some(4) => {
            if bytes.get(1).is_some_and(|&b| b < 0x30) {
                3
            } else {
                2
            }
        }
        Some(6..=0x0b | 0x0d | 0x0e | 0x10 | 0x12..=0x2f) => 2,
        Some(_) => 1,
    }
}

/// The page from `start`: its end (the next byte below 3) and its count; `macro_len` gives the
/// length of a macro element's text (code, argument), `None` when Aerugo does not resolve it (reported).
pub fn page(bytes: &[u8], start: usize, macro_len: &dyn Fn(u8, u8) -> Option<i32>) -> (Option<usize>, i32) {
    count_to(bytes, start, 2, macro_len)
}

/// 8b80b0 / 8b8140: the count from `start` up to the first byte of `last` or less, and where that is.
fn count_to(
    bytes: &[u8],
    start: usize,
    last: u8,
    macro_len: &dyn Fn(u8, u8) -> Option<i32>,
) -> (Option<usize>, i32) {
    let mut at = start;
    let mut count = 0;
    loop {
        let Some(&b) = bytes.get(at) else { return (None, count) };
        if b <= last {
            return (Some(at), count);
        }
        match kind(b) {
            2 => {
                let arg = bytes.get(at + 1).copied().unwrap_or(0);
                // The number entry's digits {10:50–5f} count as their text (8b80b0 → the macro length).
                if b == 0x10 && (0x50..0x60).contains(&arg) {
                    count += macro_len(b, arg).unwrap_or(0);
                }
                if b == 0xb || (b == 9 && arg > 0xbf) {
                    count += 1;
                }
            }
            3 => {
                let arg = bytes.get(at + 1).copied().unwrap_or(0);
                count += macro_len(b, arg).unwrap_or(0);
            }
            4 => count += 1,
            _ => {}
        }
        at += step_len(&bytes[at..]).max(1);
    }
}

/// The dialogue layouts' rate (8ded00): 25 while the game-language switch [1865f00] is on, else 30; the switch
/// is 0 in a release build.
const DIALOGUE_RATE: i32 = 0x1e;

/// Text types 2 and 3: the dialogue layouts (their own handlers: 8ded00 init, 8ded60 reveal, 8dee00 draw, 8de250
/// size, 8de5d0 page).
pub fn is_dialogue(kind: u16) -> bool {
    matches!(kind, 2 | 3)
}

/// The rate per character for the language type: 30 or 25; other types leave it (0).
fn language_rate(language_type: Option<u32>, rate: i32) -> i32 {
    match language_type {
        Some(0 | 1 | 0x10..=0x12) => 0x1e,
        Some(2..=6) => 0x19,
        _ => rate,
    }
}

/// A macro's text length (8b6b00, its own macros already texts): its characters up to the NUL; codes do not count.
fn text_len(bytes: &[u8]) -> i32 {
    let (mut at, mut count) = (0, 0);
    while let Some(&b) = bytes.get(at).filter(|&&b| b != 0) {
        count += i32::from(b > 0x25 || b == 4);
        at += step_len(&bytes[at..]).max(1);
    }
    count
}

/// TOIntToMes (8b8290) mode 0: the value (0 when negative) as "%d"; longer than `digits`: value % 10^digits
/// (table c5a044: 1, 10, … 10^8); shorter: padded in front (Japanese ']' — the English-name option,
/// MsGetSaveConfigEnglish, is always off —, language types 9 and 10 ':', the others 0xfe); then the last `digits`
/// characters are copied, so the text is always `digits` long (0 digits: the empty text).
fn int_to_text(value: i32, digits: u32, language_type: Option<u32>) -> Vec<u8> {
    let v = value.max(0);
    let mut s = v.to_string().into_bytes();
    if s.len() > digits as usize {
        s = (v % 10i32.pow(digits)).to_string().into_bytes();
    }
    let pad = match language_type {
        Some(0) => 0x5d,
        Some(9 | 10) => 0x3a,
        _ => 0xfe,
    };
    let mut out = vec![pad; (digits as usize).saturating_sub(s.len())];
    let keep = s.len().min(digits as usize);
    out.extend_from_slice(&s[s.len() - keep..]);
    out
}

/// TOIntToMes (8b8290) mode 1 (the number entry's {10:50+n}): the value capped at 10^digits − 1 (negative → 0),
/// "%d" padded in front with '0' to `digits`; also what the original writes back as the number.
fn number_text(value: i32, digits: u32) -> (Vec<u8>, i32) {
    let top = 10i32.pow(digits) - 1;
    let v = if value > top { top } else { value.max(0) };
    let s = v.to_string().into_bytes();
    let mut out = vec![b'0'; (digits as usize).saturating_sub(s.len())];
    out.extend(s);
    (out, v)
}

/// c5a040: what a value slot with no type (0xff), and a '7' reward that is not one thing, show: its bytes
/// 3b 3b 3b ("!!!" in the Western character sets).
const UNSET_TEXT: [u8; 3] = [0x3b; 3];

/// Where MsGetSaveWeapon's record (7abbd0) lies for an id: 0xff none, 0x7xxx the battle's reward buffer
/// (2310ea0 + 0xfe, slot & 0xfff, past 7 → 0), 0xbxxx the '7' reward buffer (2310ce0 + 0xfe, the same), else the
/// save image's equipment (slot & 0xfff, past 199 → 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeaponRecord {
    None,
    BattleReward(usize),
    WakkaReward(usize),
    Save(usize),
}

fn weapon_record(id: i32) -> WeaponRecord {
    if id == 0xff {
        return WeaponRecord::None;
    }
    let slot = (id & 0xfff) as usize;
    match id >> 12 {
        7 => WeaponRecord::BattleReward(if slot > 7 { 0 } else { slot }),
        0xb => WeaponRecord::WakkaReward(if slot > 7 { 0 } else { slot }),
        _ => WeaponRecord::Save(if slot > 199 { 0 } else { slot }),
    }
}

/// The tables 79a4b0 picks by an id's kind (id >> 12) for type '5'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandText {
    /// 0: MsGetComData (the battle record's name, +0x540).
    BattleName,
    /// 2 kernel_item, 3 kernel_command, 4 kernel_monmagic1, 6 kernel_monmagic2, 8 kernel_a_ability: the record's
    /// first text.
    Item,
    Command,
    MonsterMagic1,
    MonsterMagic2,
    Ability,
    /// 5, 7, 0xb: MsGetSaveWeapon(id).
    Weapon,
    /// 10: MsImportantName (the key item's name by the text variant).
    KeyItem,
    /// 1, 9 and 0xc up: 79a4b0 leaves the text offset unset (the stack's leftover).
    Unset,
}

fn command_text(id: i32) -> CommandText {
    match id >> 12 {
        0 => CommandText::BattleName,
        2 => CommandText::Item,
        3 => CommandText::Command,
        4 => CommandText::MonsterMagic1,
        6 => CommandText::MonsterMagic2,
        8 => CommandText::Ability,
        5 | 7 | 0xb => CommandText::Weapon,
        10 => CommandText::KeyItem,
        _ => CommandText::Unset,
    }
}

/// Type '7' (MsChangeWeaponWakka 798ff0): treasure `value` taken into a cleared reward buffer (MsBtlGetInit(…,
/// 0xb), MsFieldItemGet: an item with an id and a count, a key item, a piece of equipment, or gil count × 100);
/// unless exactly one thing came (items + key items + equipment + gil above 0), the unset text; else the gil as
/// TOIntToMes(gil, 0 digits) — the empty text —, the item's name (8b8db0), the key item's (MsImportantName) or the
/// equipment's (MsGetSaveWeapon(0xb000): the buffer's first record).
#[derive(Debug, Clone, PartialEq, Eq)]
enum WakkaReward {
    Unset,
    Gil(i32),
    Item(u16),
    KeyItem(u16),
    Equipment(u16, u8),
}

fn wakka_reward(got: &crate::items::Treasure) -> WakkaReward {
    use crate::items::Treasure;
    match got {
        Treasure::Gil(g) if *g > 0 => WakkaReward::Gil(*g),
        Treasure::Item(id, n) if *id != 0 && *n > 0 => WakkaReward::Item(*id),
        Treasure::KeyItem(id) => WakkaReward::KeyItem(*id),
        Treasure::Equipment(e) => WakkaReward::Equipment(u16::from_le_bytes([e[0], e[1]]), e[4]),
        _ => WakkaReward::Unset,
    }
}

/// A text from `bytes` up to its NUL.
fn to_nul(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&b| b != 0).collect()
}

/// TOGetChangeMacroAddress (8b6660): the text macro element {code:arg} of window `w` stands for (without its
/// NUL), or what Aerugo does not resolve yet. A NULL text (the original's callers count and draw nothing) is the
/// empty text here.
/// - {10:50+n} (n ≤ 7): the window's number entry (its choice record's +0xc) as n + 1 digits (TOIntToMes mode 1,
///   which writes the capped number back); {10:58}–{10:5f}: NULL.
/// - {13:30+n}: n ≤ 0x13 the save's name n (TOGetSaveChrName), else MsGetComData (a battle record's name).
/// - {12:30+n} below 0x50: value slot n by its active type: 0xff the unset text (c5a040), 0 the text at the
///   value's address, 1 the value as "%d", 2 the same with an 'F' before every group of three digits after the
///   first (8b6210); '3' item name (8b8db0), '4' MsGetSaveWeapon (8b8dd0), '5' a command id's name (8b8d70 →
///   79a4b0), '6' auto-ability name (8b8d90), '7' a treasure reward (MsChangeWeaponWakka); 0x13–0x23 the macro
///   {type + value / 0xd0 : value % 0xd0 + 0x30} (the original keeps the new type and value in the slot, which
///   gives the same text the next time); '+'–'2' the value as 1–8 digits (TOIntToMes, padded). Any other type
///   gives the macro itself back, which its callers take as a macro again without end (an error here).
/// - {14} / {15} / {18}: the macro itself back (the same endless loop; no text uses them).
/// - {16:30+n} / {17:30+n}: item n's name (kernel_item, field 0); {23:30+n}: key item n's name (field
///   variant · 4).
/// - {19:30+n}–{22:30+n}: the macro dictionary's tables 6–15 (the code − 0x13, the first dictionary: the
///   original's dictionary choice is always 0), entry n·2 plus the text's dictionary variant.
/// - {12:50+}: the special-code dictionary's entry (the text's dictionary variant + (arg − 0x50)·2).
///
/// The text's own macros (a player's name in the match's dictionary is the save's name) are given as their texts: the
/// draw (8b5960), the count (8b6b00) and the measure (8b9650) all go into them.
pub fn macro_text(g: &FieldState, image: &[u8], w: usize, code: u8, arg: u8) -> Result<Vec<u8>, String> {
    let text = macro_own_text(g, image, w, code, arg)?;
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let len = step_len(&text[at..]).max(1).min(text.len() - at);
        if kind(text[at]) == 3 {
            let inner = text.get(at + 1).copied().unwrap_or(0);
            if (text[at], inner) == (code, arg) {
                return Err(format!(
                    "macro {{{code:02x}:{arg:02x}}} holds itself (the original's draw does not end)"
                ));
            }
            out.extend(macro_text(g, image, w, text[at], inner)?);
        } else {
            out.extend_from_slice(&text[at..at + len]);
        }
        at += len;
    }
    Ok(out)
}

/// The text a macro stands for, as TOGetChangeMacroAddress gives it.
fn macro_own_text(g: &FieldState, image: &[u8], w: usize, code: u8, arg: u8) -> Result<Vec<u8>, String> {
    // The text's dictionary variant (the text object's +0x20): setting a window's text clears it and nothing
    // else writes it.
    const DICTIONARY_VARIANT: i32 = 0;
    let n = arg.wrapping_sub(0x30);
    let variant = crate::items::text_variant(image);
    let item_text = |table: &aerugo_formats::KernelTable, field: usize| {
        crate::items::ItemTables::text_bytes(table, u16::from(n), field).map(to_nul)
    };
    match code {
        0x10 if (0x50..0x58).contains(&arg) => {
            let Some(entry) = g.windows[w].number else {
                return Err(format!("number {{10:{arg:02x}}}: the window has no number entry record"));
            };
            // The capped number goes back into the entry where the text is counted or drawn
            // (`write_back_numbers`).
            Ok(number_text(entry.value, u32::from(arg - 0x4f)).0)
        }
        0x10 if (0x58..0x60).contains(&arg) => Ok(Vec::new()),
        0x13 if n <= 0x13 => {
            let at = super::NAMES + usize::from(n) * super::NAME_SLOT;
            Ok(to_nul(image.get(at..at + super::NAME_SLOT).unwrap_or_default()))
        }
        0x13 => Err(format!("name {{13:{arg:02x}}} is a battle record's (MsGetComData)")),
        0x14 | 0x15 | 0x18 => Err(format!(
            "macro {{{code:02x}:{arg:02x}}}: the original gives the macro itself back (its callers loop without end)"
        )),
        0x12 if arg >= 0x50 => g
            .texts
            .special_code(DICTIONARY_VARIANT, arg)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| format!("special code {{12:{arg:02x}}}: no spcodedic.bin entry")),
        0x12 if arg < 0x50 => {
            let slot = usize::from(n);
            if slot >= 0x20 {
                return Err(format!("value {{12:{arg:02x}}} is past the window's 32 slots"));
            }
            let win = &g.windows[w];
            let ty = win.value_types.get(slot).copied().unwrap_or(0xff);
            let value = win.values.get(slot).map_or(-1, |v| v.1);
            match ty {
                0xff => Ok(UNSET_TEXT.to_vec()),
                0 if (super::text_space::SAVE..super::text_space::SAVE + 0x0100_0000)
                    .contains(&(value as u32)) =>
                {
                    let at = (value as u32 - super::text_space::SAVE) as usize;
                    Ok(to_nul(image.get(at..).unwrap_or_default()))
                }
                0 => g.texts.bytes_at(value as u32).map(to_nul).ok_or_else(|| {
                    format!("value {{12:{arg:02x}}}: text address {value:#x} is not in Aerugo's text space")
                }),
                1 | 2 => {
                    let digits = value.to_string().into_bytes();
                    let mut out = Vec::new();
                    for (i, &d) in digits.iter().enumerate() {
                        let left = digits.len() - i;
                        if ty == 2 && i > 0 && left % 3 == 0 {
                            out.push(b'F');
                        }
                        out.push(d);
                    }
                    Ok(out)
                }
                b'3' => item_name_text(g, value),
                b'4' => weapon_name_text(g, image, value),
                b'5' => command_name_text(g, image, value),
                b'6' => g
                    .items
                    .as_ref()
                    .and_then(|t| {
                        crate::items::ItemTables::text_bytes(&t.abilities, (value & 0xfff) as u16, 0)
                    })
                    .map(to_nul)
                    .ok_or_else(|| format!("auto-ability name {value:#x}: no a_ability table or record")),
                b'7' => {
                    let Some(t) = g.items.as_ref() else {
                        return Err(format!("reward {value:#x}: no treasure table"));
                    };
                    match wakka_reward(&t.treasure(value as u16)) {
                        WakkaReward::Unset => Ok(UNSET_TEXT.to_vec()),
                        WakkaReward::Gil(gil) => Ok(int_to_text(gil, 0, g.language_type)),
                        WakkaReward::Item(id) => item_name_text(g, i32::from(id)),
                        WakkaReward::KeyItem(id) => key_item_name_text(g, image, i32::from(id)),
                        WakkaReward::Equipment(name, owner) => {
                            Ok(t.equipment_name_text(name, owner, variant))
                        }
                    }
                }
                0x13..=0x23 | 0x2b..=0x32 => {
                    let (mut t, mut value) = (ty, value);
                    let mut out = Err(format!("value {{12:{arg:02x}}} of type {ty:#x}: no text"));
                    if (0x13..=0x23).contains(&t) {
                        t = t.wrapping_add((value / 0xd0) as u8);
                        value %= 0xd0;
                        out = macro_text(g, image, w, t, (value as u8).wrapping_add(0x30));
                    }
                    if (0x2b..=0x32).contains(&t) {
                        out = Ok(int_to_text(value, u32::from(t - 0x2a), g.language_type));
                    }
                    out
                }
                t => Err(format!(
                    "value {{12:{arg:02x}}} of type {t:#x}: the original gives the macro itself back (its callers \
                     loop without end)"
                )),
            }
        }
        0x16 | 0x17 => g
            .items
            .as_ref()
            .and_then(|t| item_text(&t.items, 0))
            .ok_or_else(|| format!("item name {{{code:02x}:{arg:02x}}}: no item table")),
        0x23 => g
            .items
            .as_ref()
            .and_then(|t| item_text(&t.key_items, if variant { 4 } else { 0 }))
            .ok_or_else(|| format!("key item name {{23:{arg:02x}}}: no key item table")),
        0x19..=0x22 => g
            .texts
            .macro_text(i32::from(code), DICTIONARY_VARIANT + i32::from(n) * 2)
            .and_then(|at| g.texts.bytes_at(at))
            .map(to_nul)
            .ok_or_else(|| {
                format!("dictionary macro {{{code:02x}:{arg:02x}}}: no such dictionary table or entry")
            }),
        _ => Err(format!("macro {{{code:02x}:{arg:02x}}} is not ported")),
    }
}

/// 8b8db0: item `id`'s name (kernel_item(id & 0xfff), the record's first text).
fn item_name_text(g: &FieldState, id: i32) -> Result<Vec<u8>, String> {
    g.items
        .as_ref()
        .and_then(|t| crate::items::ItemTables::text_bytes(&t.items, (id & 0xfff) as u16, 0))
        .map(to_nul)
        .ok_or_else(|| format!("item name {id:#x}: no item table or record"))
}

/// MsImportantName (790860): key item `id`'s name (kernel_rec(id & 0xfff), field variant · 4).
fn key_item_name_text(g: &FieldState, image: &[u8], id: i32) -> Result<Vec<u8>, String> {
    let field = if crate::items::text_variant(image) { 4 } else { 0 };
    g.items
        .as_ref()
        .and_then(|t| crate::items::ItemTables::text_bytes(&t.key_items, (id & 0xfff) as u16, field))
        .map(to_nul)
        .ok_or_else(|| format!("key item name {id:#x}: no key item table or record"))
}

/// MsGetSaveWeapon (7abdf0): the name of the equipment record for `id` (equip_name of its name +0 and owner +4,
/// by the text variant); no record: NULL.
fn weapon_name_text(g: &FieldState, image: &[u8], id: i32) -> Result<Vec<u8>, String> {
    let slot = match weapon_record(id) {
        WeaponRecord::None => return Ok(Vec::new()),
        WeaponRecord::Save(slot) => slot,
        // (2310ea0: the results' buffer; an empty record past what it holds.)
        WeaponRecord::BattleReward(n) => {
            let won = g.battle_earned.as_ref().and_then(|e| e.spoils.equipment.get(n));
            let rec = won.copied().unwrap_or([0; crate::items::EQUIPMENT_SIZE]);
            let t =
                g.items.as_ref().ok_or_else(|| format!("equipment name {id:#x}: no equipment name table"))?;
            let name = u16::from_le_bytes([rec[0], rec[1]]);
            return Ok(t.equipment_name_text(name, rec[4], crate::items::text_variant(image)));
        }
        WeaponRecord::WakkaReward(_) => {
            return Err(format!("equipment name {id:#x}: the '7' reward buffer (2310ce0) is not kept"));
        }
    };
    let t = g.items.as_ref().ok_or_else(|| format!("equipment name {id:#x}: no equipment name table"))?;
    let at = crate::items::offset::EQUIPMENT + slot * crate::items::EQUIPMENT_SIZE;
    let rec = image.get(at..at + crate::items::EQUIPMENT_SIZE).unwrap_or(&[0; crate::items::EQUIPMENT_SIZE]);
    let name = u16::from_le_bytes([rec[0], rec[1]]);
    Ok(t.equipment_name_text(name, rec[4], crate::items::text_variant(image)))
}

/// 8b8d70 → 79a4b0: a command id's name, from the table its kind picks.
fn command_name_text(g: &FieldState, image: &[u8], id: i32) -> Result<Vec<u8>, String> {
    let first_text = |table: Option<&aerugo_formats::KernelTable>| {
        table
            .and_then(|t| crate::items::ItemTables::text_bytes(t, (id & 0xfff) as u16, 0))
            .map(to_nul)
            .ok_or_else(|| format!("command name {id:#x}: no table or record"))
    };
    let t = g.items.as_deref();
    match command_text(id) {
        CommandText::Item => item_name_text(g, id),
        CommandText::Command => first_text(t.map(|t| &t.commands)),
        CommandText::MonsterMagic1 => first_text(t.map(|t| &t.monster_magic1)),
        CommandText::MonsterMagic2 => first_text(t.map(|t| &t.monster_magic2)),
        CommandText::Ability => first_text(t.map(|t| &t.abilities)),
        CommandText::Weapon => weapon_name_text(g, image, id),
        CommandText::KeyItem => key_item_name_text(g, image, id),
        CommandText::BattleName => Err(format!("command name {id:#x} is a battle record's (MsGetComData)")),
        CommandText::Unset => {
            Err(format!("command name {id:#x}: 79a4b0 leaves its text unset for this kind"))
        }
    }
}

/// The current page of window `w` with every macro element replaced by its text (what the draw shows and the
/// reveal counts); macros Aerugo does not resolve are left out.
pub fn page_bytes(g: &FieldState, image: &[u8], w: usize) -> Vec<u8> {
    page_expanded(g, image, w).0
}

/// A text with its macros as their texts, where each macro's lies in it, and each number entry's digits.
pub type Expanded = (Vec<u8>, Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>);

/// [`page_bytes`] and where its macros' texts and its numbers' digits lie in it.
pub fn page_expanded(g: &FieldState, image: &[u8], w: usize) -> Expanded {
    let bytes = bytes_of(g, w);
    let t = &g.windows[w].to.text;
    let end = t.end.unwrap_or(bytes.len()).min(bytes.len());
    expand(g, image, w, &bytes, t.start.min(end), end)
}

/// `bytes[from..end]` with its macros as their texts, and where each lies in the result.
fn expand(g: &FieldState, image: &[u8], w: usize, bytes: &[u8], from: usize, end: usize) -> Expanded {
    let (out, macros, numbers) = expand_marked(g, image, w, bytes, from, end);
    (out, macros, numbers.into_iter().map(|(r, _)| r).collect())
}

/// [`expand`], and where each number entry's digits ({10:50–57}) lie in the result, with their count.
#[allow(clippy::type_complexity)]
fn expand_marked(
    g: &FieldState,
    image: &[u8],
    w: usize,
    bytes: &[u8],
    from: usize,
    end: usize,
) -> (Vec<u8>, Vec<std::ops::Range<usize>>, Vec<(std::ops::Range<usize>, i8)>) {
    let mut at = from;
    let (mut out, mut macros, mut numbers) = (Vec::new(), Vec::new(), Vec::new());
    while at < end {
        let len = step_len(&bytes[at..]).max(1).min(end - at);
        // Macros, and the number entry's digits {10:50–57} (8dea40 draws them as a macro, TODrawChangeMacro2).
        let number = bytes[at] == 0x10 && bytes.get(at + 1).is_some_and(|a| (0x50..0x58).contains(a));
        if kind(bytes[at]) == 3 || number {
            if let Ok(text) = macro_text(g, image, w, bytes[at], bytes.get(at + 1).copied().unwrap_or(0)) {
                let start = out.len();
                out.extend(text);
                macros.push(start..out.len());
                if number {
                    numbers.push((start..out.len(), bytes[at + 1] as i8 - 0x4f));
                }
            }
        } else {
            out.extend_from_slice(&bytes[at..at + len]);
        }
        at += len;
    }
    (out, macros, numbers)
}

/// The formatter's {10:50+n} writes the number it formats, capped at n + 1 digits (TOIntToMes mode 1), back
/// into the entry (+0xc, 8b6660). Its callers that do so walk `bytes[from..end]`: the page count (8b80b0) and the
/// generic text draw (8dea40, through TODrawChangeMacro2); the size measure (_TOGetMessageWH) and the choice
/// layout (8b9a60) format it without writing back, and the dialogue layouts' draw (8dee00) has no {10:5x} case.
fn write_back_numbers(g: &mut FieldState, w: usize, bytes: &[u8], from: usize, end: usize) {
    let Some(entry) = g.windows[w].number.as_mut() else { return };
    let mut at = from;
    while at < end.min(bytes.len()) {
        if bytes[at] == 0x10
            && let Some(&arg @ 0x50..0x58) = bytes.get(at + 1)
        {
            entry.value = number_text(entry.value, u32::from(arg - 0x4f)).1;
        }
        at += step_len(&bytes[at..]).max(1);
    }
}

/// The generic text draw's walk (8dea40) over the page: while any glyph is shown it goes on, element by element,
/// until as many are drawn as shown, so a {10:50+n} is formatted (and its number written back) once the glyphs
/// before it are drawn.
fn draw_write_back(g: &mut FieldState, w: usize, image: &[u8]) {
    let t = &g.windows[w].to.text;
    if g.windows[w].number.is_none() || !t.on || is_dialogue(t.kind) || t.shown <= 0 {
        return;
    }
    let bytes = bytes_of(g, w);
    let end = t.end.unwrap_or(bytes.len()).min(bytes.len());
    let (mut at, shown, mut drawn) = (t.start.min(end), t.shown, 0);
    while at < end {
        let len = step_len(&bytes[at..]).max(1).min(end - at);
        let macro_len = |code, arg| macro_text(g, image, w, code, arg).ok().map(|text| text_len(&text));
        drawn += count_to(&bytes[..at + len], at, 0, &macro_len).1;
        write_back_numbers(g, w, &bytes, at, at + len);
        at += len;
        if drawn >= shown {
            break;
        }
    }
}

/// The number entry's digit box (8b5fb0, drawn under the text when the window's entry kind +0x1c is 2): the digits
/// (TOIntToMes(+0xc, +5 digits, mode 1)) and the digit picked; its place is the layout's ([`Layout`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberCursor {
    pub digits: Vec<u8>,
    pub cursor: usize,
}

/// The number entry's box of window `w` this frame: TODrawMessage (8b5dc0) draws it while the text has markers
/// (+0x1e) and the frame is shown (906c20 = 2), and 8b5fb0 only while the entry runs (+1 = 1).
pub fn number_cursor(g: &FieldState, w: usize) -> Option<NumberCursor> {
    let win = &g.windows[w];
    let entry = win.number?;
    let text = &win.to.text;
    if text.entry != Entry::Number || !text.choices || win.to.frame.state != 2 || entry.state != 1 {
        return None;
    }
    let digits = number_text(entry.value, u32::try_from(entry.digits).unwrap_or(0)).0;
    Some(NumberCursor { digits, cursor: usize::try_from(entry.cursor).unwrap_or(0) })
}

/// 8b5fb0's start: once the page is shown (+0x2c = 2) a record not yet running (+1 = 0) runs (1). Called where
/// TODrawMessage calls it: the text has markers, for choices or a number, and the frame is shown.
fn start_entry(g: &mut FieldState, w: usize) {
    let to = &mut g.windows[w].to;
    if !to.text.choices || to.frame.state != 2 || to.text.phase != 2 {
        return;
    }
    match to.text.entry {
        Entry::None => {}
        Entry::Choice if to.choice.state == 0 => to.choice.state = 1,
        Entry::Choice => {}
        Entry::Number => {
            if let Some(e) = g.windows[w].number.as_mut().filter(|e| e.state == 0) {
                e.state = 1;
            }
        }
    }
}

/// A text's markers {10:xx} from `from` to `end`: their arguments.
fn markers(bytes: &[u8], from: usize, end: usize) -> Vec<u8> {
    let (mut at, mut found) = (from, Vec::new());
    while at < end.min(bytes.len()) {
        if bytes[at] == 0x10 {
            found.extend(bytes.get(at + 1));
        }
        at += step_len(&bytes[at..]).max(1);
    }
    found
}

/// The records of a page's markers (8b9a60, and 8b8880 for a number): the first is 0, their count one for each
/// {10:xx} (not {10:ff}); a {10:50+n} starts the count over at n + 1 digits, makes the entry a number's, not yet
/// running, and keeps its cursors within the digits. Their places are found with the font ([`Layout`]).
fn lay_out(g: &mut FieldState, w: usize, image: &[u8], bytes: &[u8]) {
    let t = &g.windows[w].to.text;
    let (start, end) = (t.start, t.end.unwrap_or(bytes.len()).min(bytes.len()));
    // +0xe: set by the measures at a {07:38}, cleared by a dialogue's page with a name.
    let mut at = 0;
    let mut centred = false;
    while at < bytes.len() {
        centred |= bytes[at..].starts_with(&[0x07, 0x38]);
        at += step_len(&bytes[at..]).max(1);
    }
    centred &= !is_dialogue(t.kind) || t.lead <= 0;
    let (page, macros, numbers) = expand_marked(g, image, w, bytes, start.min(end), end);
    let win = &mut g.windows[w];
    let mut count = 0i8;
    for arg in markers(bytes, start, end) {
        match arg {
            0xff => {}
            0x50..0x60 => {
                count = arg as i8 - 0x4f;
                win.to.text.entry = Entry::Number;
                if let Some(e) = win.number.as_mut() {
                    e.lay_out(count);
                }
            }
            _ => count += 1,
        }
    }
    if let Some(e) = win.number.as_mut() {
        (e.first, e.digits) = (0, count);
    }
    (win.to.choice.first, win.to.choice.count) = (0, count);
    win.to.layout = Some(Layout { bytes: page, macros, numbers, centred });
}

/// The whole message of window `w` with its macros as their texts (what the size handlers measure).
pub fn text_bytes(g: &FieldState, image: &[u8], w: usize) -> Vec<u8> {
    text_expanded(g, image, w).0
}

/// [`text_bytes`] and where each macro's text lies in it.
pub fn text_expanded(g: &FieldState, image: &[u8], w: usize) -> Expanded {
    let bytes = bytes_of(g, w);
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    expand(g, image, w, &bytes, 0, end)
}

/// The dialogue layouts' separator after the speaker's name: {12:50} (the special codes' first entry).
pub fn separator(g: &FieldState, image: &[u8], w: usize) -> Vec<u8> {
    macro_text(g, image, w, 0x12, 0x50).unwrap_or_else(|e| {
        log::error!("GAP: the subtitles' name separator: {e}");
        Vec::new()
    })
}

/// [c59558]: none until msg_text sets it; TOInit's value then: 0 for the master versions 0 and 3 (Japanese,
/// Korean, Chinese), −1 for the others.
fn subtitle_names(g: &FieldState) -> i8 {
    g.globals.subtitle_names.unwrap_or(if matches!(g.language_region, 0 | 3) { 0 } else { -1 })
}

/// TOSetHideSubtitleFlag (8af6a0, msg_text's first step): unless subtitles and names are both on, and while the
/// switch is not −1, it is 1 when the event has message `message` in its row of the table (b5f730), else 0.
pub fn hide_subtitle_flag(g: &mut FieldState, settings: u32, message: i32) {
    if settings & 0x200 != 0 && settings & 0x20 != 0 {
        return;
    }
    if subtitle_names(g) < 0 {
        return;
    }
    let event = g.scene.map_or(-1, i32::from);
    let named = crate::traced_tables::SUBTITLE_NAME_MESSAGES
        .iter()
        .any(|&(e, messages)| i32::from(e) == event && messages.iter().any(|&m| i32::from(m) == message));
    g.globals.subtitle_names = Some(i8::from(named));
}

fn bytes_of(g: &FieldState, w: usize) -> Vec<u8> {
    g.windows[w].message.and_then(|m| g.messages.get(m)).map(|m| m.bytes.clone()).unwrap_or_default()
}

/// A new page: the page after the current one (or the first), shown from its start (8de370; the dialogue
/// layouts' 8de5d0: the name line comes up at once and the count takes the separator in while names show).
fn new_page(g: &mut FieldState, w: usize, image: &[u8]) {
    let bytes = bytes_of(g, w);
    let t = &mut g.windows[w].to.text;
    if let Some(end) = t.end {
        t.start = end + 1;
    }
    let start = t.start;
    let macro_len = |code, arg| match macro_text(g, image, w, code, arg) {
        Ok(text) => Some(text_len(&text)),
        Err(e) => {
            log::error!("GAP: message {e}");
            None
        }
    };
    let (end, count) = page(&bytes, start, &macro_len);
    write_back_numbers(g, w, &bytes, start, end.unwrap_or(bytes.len()));
    let macro_len = |code, arg| match macro_text(g, image, w, code, arg) {
        Ok(text) => Some(text_len(&text)),
        Err(e) => {
            log::error!("GAP: message {e}");
            None
        }
    };
    let t = &g.windows[w].to.text;
    let dialogue = is_dialogue(t.kind).then(|| {
        let (_, name_count) = count_to(&bytes, start, 3, &macro_len);
        let (_, separator) = count_to(&separator(g, image, w), 0, 0, &macro_len);
        (name_count, separator)
    });
    let t = &mut g.windows[w].to.text;
    t.end = end;
    t.shown = 0;
    t.drawn_shown = 0;
    t.count = count;
    match dialogue {
        Some((name_count, separator)) => {
            t.name_count = name_count;
            t.lead = name_count + if name_count > 0 { separator } else { 0 };
            if t.names && name_count > 0 {
                t.count += separator;
            }
            t.shown = t.lead + i32::from(t.rate == 0);
            // A page with only the name on it.
            if name_count > 0 {
                let event = i32::from(g.scene.unwrap_or(0));
                let eternal_calm = (0..=6).contains(&(event - crate::escmenu::ETERNAL_CALM_FIRST));
                let t = &mut g.windows[w].to.text;
                if t.names {
                    if t.count == t.lead {
                        t.name_only = !eternal_calm;
                    }
                } else if t.count == t.name_count {
                    t.name_only = true;
                }
            }
        }
        None => {
            if t.rate == 0 && bytes.get(t.start).is_some_and(|&b| b != 0) {
                t.shown += 1;
            }
        }
    }
    let t = &mut g.windows[w].to.text;
    t.phase = 1;
    t.state = 1;
    t.step = t.resume;
    // The page's measure finds its markers; a page of such a text is laid out (the dialogue layouts' only with an
    // entry already).
    let end = t.end.unwrap_or(bytes.len());
    t.choices |= markers(&bytes, t.start, end).iter().any(|&a| a != 0xff);
    if t.choices && (!is_dialogue(t.kind) || t.entry != Entry::None) {
        lay_out(g, w, image, &bytes);
    }
}

/// Whether the page is the text's last (the byte after it is the end).
fn last_page(bytes: &[u8], t: &Text) -> bool {
    t.end.is_none_or(|e| bytes.get(e).is_none_or(|&b| b == 0))
}

/// The text's next page when there is one.
fn next_page(g: &mut FieldState, w: usize, image: &[u8]) {
    let bytes = bytes_of(g, w);
    if !last_page(&bytes, &g.windows[w].to.text) {
        new_page(g, w, image);
    }
}

/// Open the window's message module part (the message module's part of native 006a): `mode` is the atel record's mode
/// byte, `choices` its choice count.
pub fn open(g: &mut FieldState, w: usize, image: &[u8]) {
    let language_type = g.language_type;
    let win = &mut g.windows[w];
    let kind = u16::from(win.style.unwrap_or(0));
    let flags = win.flags | win.extra_text_flags;
    // The value slots' staged types become the active ones.
    win.value_types = (0..0x20).map(|k| win.values.get(k).map_or(0xff, |v| v.0)).collect();
    win.to = To::default();
    let to = &mut win.to;
    to.frame.kind = kind;
    // Text flags: the text type, 0x4000, the size type (0x2000; with 0x8000 3, else 1; type 3: 3 with
    // 0x8000, else 1), 0x1000 (or the settings' bit 8 clear), 0x400 pages go on by themselves.
    let settings =
        image.get(SETTINGS..SETTINGS + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    to.text.kind = (flags & 0xf) as u16;
    to.text.forced = flags & 0x4000 != 0;
    to.text.size = if flags & 0x2000 != 0 { if flags & 0x8000 != 0 { 3 } else { 1 } } else { 0 };
    if to.text.kind == 3 {
        to.text.size = if flags & 0x8000 != 0 { 3 } else { 1 };
    }
    to.text.flag_c = flags & 0x1000 != 0 || settings & 0x100 == 0;
    to.text.auto_next = flags & 0x400 != 0;
    // The number entry (8af730), else choices (8b0020).
    if win.mode & 0x40 != 0 {
        to.text.input = Input::Number;
    } else if win.mode & 2 != 0 {
        (to.text.input, to.text.entry) = (Input::Choice, Entry::Choice);
        to.choice.highlighted = win.first_choice as i8;
        to.choice.cancel = win.cancel_choice as i8;
        to.choice.wanted = 1;
    }
    to.open = true;
    for x in &mut g.windows {
        x.to.active = false;
    }
    g.windows[w].to.active = true;
    // The frame opens: its init handler, then the open step.
    // The frame's width only decides on which step frame type 0 is fully open or closed: the 7th and the 6th for
    // every width a window can have (its insets alone are 40, the screen 512); the frame is measured here as its
    // insets.
    let f = &mut g.windows[w].to.frame;
    f.on = true;
    f.x0 = 0.0;
    f.width = FRAME_INSETS[usize::from(kind).min(8)];
    f.target_x1 = f32::from(f.width);
    match f.kind {
        0 => {
            f.t = 0;
            f.x1 = f.x0;
        }
        1 | 2 => {
            f.count = 0;
            f.x1 = f.target_x1;
        }
        k => log::error!("GAP: message frame type {k} (its open and close steps) is not ported"),
    }
    f.state = 1;
    f.step = FrameStep::Open;
    // The text opens: init, then its first page.
    // TOSetMessageAuto: the speaker's name shows with the settings' names option (MsGetSaveConfigCreditName: bit
    // 5) or the subtitle switch.
    let names = settings & 0x20 != 0 || subtitle_names(g) == 1;
    let t = &mut g.windows[w].to.text;
    t.names = names;
    t.on = true;
    t.phase = 0;
    t.shown = 0;
    t.wait = 0;
    t.rate = if is_dialogue(t.kind) { DIALOGUE_RATE } else { language_rate(language_type, t.rate) };
    t.state = 1;
    t.step = TextStep::None;
    t.resume = TextStep::None;
    t.start = 0;
    t.end = None;
    // The whole text's measure (8de210, flag 0x100) sees a number's markers alone.
    let bytes = bytes_of(g, w);
    g.windows[w].to.text.choices = markers(&bytes, 0, bytes.len()).iter().any(|a| (0x50..0x60).contains(a));
    new_page(g, w, image);
}

/// msg_close: unless closed or closing, the event side's state 3 and the frame and text close.
pub fn close(g: &mut FieldState, w: usize) {
    if g.game == Some(Game::Ffx2) {
        return window::close(g, w);
    }
    let win = &mut g.windows[w];
    if matches!(win.atel_state, 0 | 3) {
        return;
    }
    win.atel_state = 3;
    let f = &mut win.to.frame;
    if f.on {
        f.state = 3;
        f.step = FrameStep::Close;
    }
    let t = &mut win.to.text;
    if t.on {
        t.phase = 3;
        t.step = TextStep::Closing;
    }
}

/// The frame's and the text's closing, whatever the script side's state (906ba0 / 8b5810: each that is on goes to
/// its state 3 and that handler).
pub fn close_frame_and_text(g: &mut FieldState, w: usize) {
    if g.game == Some(Game::Ffx2) {
        return window::close_now(g, w);
    }
    let to = &mut g.windows[w].to;
    if to.frame.on {
        to.frame.state = 3;
        to.frame.step = FrameStep::Close;
    }
    if to.text.on {
        to.text.phase = 3;
        to.text.step = TextStep::Closing;
    }
}

/// The confirm button in the pressed word (the other talk button is 0x80, which only starts talks).
const CONFIRM: u32 = 0x20;

/// The press check before the block's workers: confirm while a window waits for a press sets the advance bit
/// for the frame.
pub fn press(g: &mut FieldState, pressed: u32) {
    use crate::workers::state;
    g.workers.sys.state &= !(state::ADVANCE_PRESSED | state::CLEARED_EACH_FRAME);
    if pressed & CONFIRM != 0 && waiting(g) == 1 {
        g.workers.sys.state |= state::ADVANCE_PRESSED;
    }
}

/// A window opening or shown that waits for a press (1), or that takes choices (2).
pub fn waiting(g: &FieldState) -> u8 {
    for w in &g.windows {
        if matches!(w.atel_state, 1 | 2) {
            if w.mode & 0x22 != 0 {
                return 2;
            }
            if w.entry_counts != 0 || w.mode & 0x10 != 0 {
                return 1;
            }
        }
    }
    0
}

/// The window part of AtelUpdateWindowStatus (after the workers): the event side's state follows the frame (4
/// reads as 0); the last shown window that takes input (mode 0x32) becomes the active one (window 0 when none).
///
/// The user control part: a window up with mode bit 1 (choices) is "a choice is up"; unless the script mode word
/// (+0x1a) is set, byte 1 bit 2 follows it (when byte 1 bit 3 allows; else it is cleared) and when it changes the
/// control is checked again (UcOff, then UcOn unless blocked when the kept byte 0 had 0x22; byte 0 bit 1 kept);
/// byte 3 bit 4 = not (control on and byte 1 bit 2 clear). The block's +0x1ea countdown, set as a battle's return
/// has its bodies back, clears byte 3 bit 7 at its end, and control is checked again then too.
pub fn status(g: &mut FieldState) {
    let mut active = 0;
    let mut choice_up = false;
    // (In three of FFX-2's scenes a choice leaves the player's control alone.)
    let holds = g.game != Some(Game::Ffx2) || !matches!(g.event_number, Some(0x15f | 0x22a | 0x28d));
    for (i, w) in g.windows.iter_mut().enumerate() {
        w.atel_state = if w.to.frame.state == 4 { 0 } else { w.to.frame.state };
        if w.atel_state != 0 && w.mode & 2 != 0 && holds {
            choice_up = true;
        }
        if w.atel_state == 2 && w.mode & 0x32 != 0 {
            active = i;
        }
    }
    if g.workers.sys.script_mode == 0 {
        use crate::workers::{holds, message, set_flag, state};
        let back = g.control_wait_step();
        let s = &mut g.workers.sys;
        let changed = (s.message & message::MESSAGE_UP != 0) != choice_up;
        if changed {
            let up = choice_up && s.message & message::WINDOWS_HOLD_CONTROL != 0;
            set_flag(&mut s.message, message::MESSAGE_UP, up);
        }
        if changed || back {
            g.control_recheck();
        }
        let s = &mut g.workers.sys;
        let no_control = s.message & message::MESSAGE_UP != 0 || s.state & state::CONTROL_ON == 0;
        set_flag(&mut s.holds, holds::NO_CONTROL, no_control);
    }
    for (i, w) in g.windows.iter_mut().enumerate() {
        w.to.active = i == active;
    }
    if g.game == Some(Game::Ffx2) {
        window::activate(g, active);
    }
}

/// One frame step: returns whether the state changed (the text then takes the state's handler).
fn frame_step(f: &mut Frame) -> bool {
    let grow = |f: &mut Frame| {
        let v = i32::from(f.width) * i32::from(f.t);
        f.x1 = (v / 0x1000) as f32 + f.x0;
    };
    match (f.kind, f.step) {
        (0, FrameStep::Open) => {
            f.t = (f.t + 0x2aa).min(0x1000);
            grow(f);
            if f.target_x1 > f.x1 {
                return false;
            }
            f.state = 2;
            f.step = FrameStep::Shown;
            true
        }
        (0, FrameStep::Close) => {
            f.t = (f.t - 0x2aa).max(0);
            grow(f);
            if f.x1 <= f.x0 {
                f.state = 4;
                f.step = FrameStep::Closed;
                return true;
            }
            false
        }
        (0, FrameStep::Closed) => {
            f.on = false;
            f.state = 0;
            f.step = FrameStep::None;
            true
        }
        (_, FrameStep::Open) => {
            f.state = 2;
            f.step = FrameStep::Shown;
            true
        }
        (_, FrameStep::Close) => {
            f.count -= 1;
            if f.count < 1 {
                f.state = 4;
                f.step = FrameStep::Closed;
                return true;
            }
            false
        }
        (_, FrameStep::Closed) => {
            f.on = false;
            f.step = FrameStep::None;
            true
        }
        _ => false,
    }
}

/// The text's handler for a frame state (the text handler table: 2 reveal, 3 closing, 4 closed; 0 the init
/// again, 1 none).
fn text_handler(state: i16) -> TextStep {
    match state {
        0 => TextStep::Init,
        2 => TextStep::Reveal,
        3 => TextStep::Closing,
        4 => TextStep::Closed,
        _ => TextStep::None,
    }
}

/// The reveal's step.
fn advance(t: &mut Text, speed: f32) {
    if t.wait != 0 {
        t.wait -= 1;
        return;
    }
    t.acc = (f64::from(t.rate as f32 * speed) + f64::from(t.acc)) as i32;
    if t.acc >= 0x1e {
        t.shown += t.acc / 0x1e;
        t.acc %= 0x1e;
    }
}

/// The message module's frame: the menu pad, then each open window's frame and text steps and the active
/// window's input.
pub fn step(g: &mut FieldState, held: u32, image: &[u8]) {
    if g.game == Some(Game::Ffx2) {
        let stick = g.input.stick;
        g.menu_pad.frame_ffx2(held, stick);
        let MenuPad { pressed, repeat, .. } = g.menu_pad;
        return window::step(g, pressed, repeat, image);
    }
    let stick = g.input.stick;
    g.menu_pad.frame(held, stick);
    let speed = g.globals.reveal_speed[0];
    for w in 0..g.windows.len() {
        if !g.windows[w].to.open {
            continue;
        }
        let changed = g.windows[w].to.frame.on && frame_step(&mut g.windows[w].to.frame);
        text_step(g, w, speed, image);
        if changed {
            let h = text_handler(g.windows[w].to.frame.state);
            let t = &mut g.windows[w].to.text;
            if t.on && h != TextStep::None {
                t.step = h;
            }
        }
        if g.windows[w].to.active {
            input(g, w, image);
        }
        // What the window's draw (TODrawMessage 8b5dc0) changes: the entry's start (8b5fb0) and the
        // number the text draw writes back.
        start_entry(g, w);
        draw_write_back(g, w, image);
    }
}

fn text_step(g: &mut FieldState, w: usize, speed: f32, image: &[u8]) {
    if !g.windows[w].to.text.on {
        return;
    }
    match g.windows[w].to.text.step {
        TextStep::Reveal => {
            let bytes = bytes_of(g, w);
            let t = &mut g.windows[w].to.text;
            t.shown = t.shown.clamp(0, t.count);
            if t.shown >= t.count && (t.wait == 0 || !is_dialogue(t.kind)) {
                t.phase = 2;
                t.state = if last_page(&bytes, t) { 3 } else { 2 };
                t.step = TextStep::Auto;
                t.resume = TextStep::Reveal;
            }
            advance(t, speed);
            t.shown = t.shown.clamp(0, t.count);
        }
        TextStep::Auto => {
            if g.windows[w].to.text.auto_next {
                next_page(g, w, image);
            }
        }
        TextStep::Closing => g.windows[w].to.text.phase = 4,
        TextStep::Closed => {
            let t = &mut g.windows[w].to.text;
            t.on = false;
            t.phase = 0;
            t.state = 0;
        }
        TextStep::Init => {
            let language_type = g.language_type;
            let t = &mut g.windows[w].to.text;
            t.shown = 0;
            t.wait = 0;
            if is_dialogue(t.kind) {
                t.acc = 0;
                t.rate = DIALOGUE_RATE;
            } else {
                t.rate = language_rate(language_type, t.rate);
            }
            t.state = 1;
            t.step = TextStep::None;
        }
        TextStep::None => {}
    }
}

/// The active window's input (once its page is shown): plain text goes to the next page on confirm
///; choices move, cancel and pick.
fn input(g: &mut FieldState, w: usize, image: &[u8]) {
    if g.windows[w].to.text.phase != 2 {
        return;
    }
    let (pressed, repeat) = (g.menu_pad.pressed, g.menu_pad.repeat);
    match g.windows[w].to.text.input {
        Input::Page => {
            if pressed & 0x20 != 0 {
                next_page(g, w, image);
            }
        }
        // (Its digit box is drawn by the message window's draw, `number_cursor`.)
        Input::Number => {
            if let Some(e) = g.windows[w].number.as_mut() {
                e.step(repeat, pressed);
                for bit in [0x2000, 0x8000, 0x1000, 0x4000] {
                    if repeat & bit != 0 {
                        click(g, CLICK);
                    }
                }
                for (bit, sound) in [(0x40, CLICK_CANCEL), (0x20, CLICK)] {
                    if pressed & bit != 0 {
                        click(g, sound);
                    }
                }
            }
        }
        Input::Choice => {
            if let Some(sound) = choose(&mut g.windows[w].to.choice, pressed, repeat) {
                click(g, sound);
            }
        }
    }
}

/// SndPlayClick's sounds.
const CLICK: i32 = 1;
const CLICK_CANCEL: i32 = 4;

/// SndPlayClick (886ba0; silent in a battle the player does not command).
pub(crate) fn click(g: &mut FieldState, sound: i32) {
    if !g.battle_state.as_ref().is_some_and(|b| b.globals.auto_battle) {
        g.sound.play_simple_pub(sound, 0x3f, 0x7f);
    }
}

/// 8b64e0: a frame of a choice record's input; the click it makes.
fn choose(c: &mut Choice, pressed: u32, repeat: u32) -> Option<i32> {
    let before = c.highlighted;
    if pressed & 0x40 != 0 {
        c.highlighted = c.cancel;
        return (before != c.cancel).then_some(CLICK_CANCEL);
    }
    if pressed & 0x20 != 0 {
        c.picks.push(before);
        if c.picks.len() == usize::from(c.wanted) {
            c.state = 2;
        }
        return Some(CLICK);
    }
    if repeat & 0x6000 != 0 {
        c.highlighted += 1;
    }
    if repeat & 0x9000 != 0 {
        c.highlighted -= 1;
    }
    if c.count <= c.highlighted {
        c.highlighted = c.first;
    }
    if c.highlighted < c.first {
        c.highlighted = c.count - 1;
    }
    (c.highlighted != before).then_some(CLICK)
}

/// The draw pass's effects on the reveal (TODrawMessageWindow → the text draw → TOSetDrawInfo): the page's
/// elements up to the shown count; at speed 0 each drawn glyph shows the next.
pub fn draw_pass(g: &mut FieldState, image: &[u8]) {
    if g.game == Some(Game::Ffx2) {
        return window::draw_pass(g, image);
    }
    let settings =
        image.get(SETTINGS..SETTINGS + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    for w in 0..g.windows.len() {
        let t = &mut g.windows[w].to.text;
        // TODrawMessageWindow leaves out dialogue subtitles (text type 2, size type 1 or 3, not forced) while the
        // settings' subtitle bit (0x200) is clear.
        t.hidden = settings & 0x200 == 0 && t.kind == 2 && matches!(t.size, 1 | 3) && !t.forced && !t.flag_c;
        let win = &g.windows[w];
        if !win.to.text.on || win.to.text.hidden || win.to.text.shown <= 0 || win.to.text.name_only {
            continue;
        }
        if is_dialogue(win.to.text.kind) {
            dialogue_draw_pass(g, image, w);
            continue;
        }
        // The page as drawn: its macros as their texts (TOSetDrawInfo reads them through TOGetChangeMacroAddress).
        let bytes = page_bytes(g, image, w);
        let t = &mut g.windows[w].to.text;
        let mut at = 0;
        let mut drawn = 0;
        while drawn < t.shown {
            let Some(&b) = bytes.get(at) else { break };
            if b < 3 {
                break;
            }
            let arg = bytes.get(at + 1).copied().unwrap_or(0);
            match kind(b) {
                4 => {
                    drawn += 1;
                    if t.wait == 0 && t.rate == 0 && t.shown < t.count {
                        t.shown += 1;
                    }
                }
                2 if b == 9 && arg > 0xbf => {
                    if t.shown != t.drawn_shown && drawn + 1 == t.shown {
                        t.wait = i32::from(arg) - 0xc0;
                    }
                    drawn += 1;
                }
                2 if b == 9 => {
                    if drawn >= t.drawn_shown {
                        t.rate = if arg == 0x30 { 0 } else { i32::from(arg) - 0x30 };
                    }
                }
                // (A button counts, and shows the next at rate 0, as a glyph does.)
                2 if b == 0xb => {
                    drawn += 1;
                    if t.rate == 0 && t.shown < t.count {
                        t.shown += 1;
                    }
                }
                _ => {}
            }
            at += step_len(&bytes[at..]).max(1);
        }
        t.drawn_shown = t.shown;
    }
}

/// The dialogue layouts' draw (8dee00) as it runs the reveal: the page's elements while fewer than the shown
/// count are counted. A glyph counts one; at speed 0 each shows the next. A macro's text counts by its glyphs
/// (TODrawChangeMacro2), on the name line while names are off by its length alone (_TODrawMovieMessageWaitNamesp,
/// none shown). The name line's end puts the separator's glyphs in while names show. {09:3n} sets the rate past
/// what the last draw showed; {09:c0+n} past it waits n frames and the shown count stops there.
fn dialogue_draw_pass(g: &mut FieldState, image: &[u8], w: usize) {
    let bytes = bytes_of(g, w);
    let separator = separator(g, image, w);
    let t = &g.windows[w].to.text;
    let end = t.end.unwrap_or(bytes.len()).min(bytes.len());
    let (mut at, mut line, mut drawn) = (t.start.min(end), 0, 0);
    let mut macros: Vec<(usize, Vec<u8>)> = Vec::new();
    while at < end {
        if kind(bytes[at]) == 3 {
            let arg = bytes.get(at + 1).copied().unwrap_or(0);
            macros.push((at, macro_text(g, image, w, bytes[at], arg).unwrap_or_default()));
        }
        at += step_len(&bytes[at..]).max(1);
    }
    let t = &mut g.windows[w].to.text;
    let reveal = |t: &mut Text| {
        if t.wait == 0 && t.rate == 0 && t.shown < t.count {
            t.shown += 1;
        }
    };
    // TODrawChangeMacro2 over a text: every element but {07} counts while the shown count allows.
    let macro_pass = |t: &mut Text, text: &[u8], drawn: &mut i32| {
        let mut k = 0;
        while let Some(&b) = text.get(k) {
            if b == 0 || *drawn >= t.shown {
                break;
            }
            if b != 7 && kind(b) != 3 {
                *drawn += 1;
                reveal(t);
            }
            k += step_len(&text[k..]).max(1);
        }
    };
    at = t.start.min(end);
    while drawn < t.shown && at < end {
        let b = bytes[at];
        let arg = bytes.get(at + 1).copied().unwrap_or(0);
        match kind(b) {
            1 => {
                if b < 3 {
                    break;
                }
                if line == 0 && t.names && t.name_count > 0 {
                    macro_pass(t, &separator, &mut drawn);
                }
                line += 1;
            }
            2 if b == 9 && arg < 0xc0 => {
                if drawn >= t.drawn_shown {
                    t.rate = if arg == 0x30 { 0 } else { i32::from(arg) - 0x30 };
                }
            }
            2 if b == 9 => {
                if drawn >= t.drawn_shown {
                    t.wait = i32::from(arg) - 0xc0;
                    drawn += 1;
                    t.shown = drawn;
                } else {
                    drawn += 1;
                }
            }
            2 if b == 0xb => {
                drawn += 1;
                if t.rate == 0 && t.shown < t.count {
                    t.shown += 1;
                }
            }
            3 => {
                let text = macros.iter().find(|m| m.0 == at).map(|m| m.1.as_slice()).unwrap_or_default();
                if line == 0 && !t.names {
                    drawn += text_len(text);
                } else {
                    macro_pass(t, text, &mut drawn);
                }
            }
            4 => {
                drawn += 1;
                reveal(t);
            }
            _ => {}
        }
        at += step_len(&bytes[at..]).max(1);
    }
    t.drawn_shown = t.shown;
}

impl Window {
    /// The text state the waits read.
    pub fn text_state(&self) -> u16 {
        self.to.text.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::Treasure;

    #[test]
    fn numbers_are_padded_or_cut_to_their_digits() {
        assert_eq!(int_to_text(7, 2, Some(1)), vec![0xfe, b'7']);
        assert_eq!(int_to_text(7, 2, Some(0)), vec![0x5d, b'7']);
        assert_eq!(int_to_text(1234, 2, Some(1)), b"34".to_vec());
        assert_eq!(int_to_text(-5, 1, Some(1)), b"0".to_vec());
        // No digits: the last 0 characters, the empty text ('7' gil rewards).
        assert_eq!(int_to_text(1500, 0, Some(1)), Vec::<u8>::new());
    }

    #[test]
    fn number_entry_digits_are_capped_and_zero_padded() {
        assert_eq!(number_text(7, 2), (b"07".to_vec(), 7));
        assert_eq!(number_text(1234, 2), (b"99".to_vec(), 99));
        assert_eq!(number_text(-3, 3), (b"000".to_vec(), 0));
        assert_eq!(number_text(500, 8), (b"00000500".to_vec(), 500));
    }

    fn window_with(slot_type: u8, value: i32) -> FieldState {
        let mut g = FieldState::default();
        g.windows[0].values = vec![(slot_type, value); 0x20];
        g.windows[0].value_types = vec![slot_type; 0x20];
        g
    }

    #[test]
    fn unset_slots_show_the_static_text() {
        let g = window_with(0xff, -1);
        assert_eq!(macro_text(&g, &[], 0, 0x12, 0x30), Ok(vec![0x3b, 0x3b, 0x3b]));
    }

    #[test]
    fn unhandled_types_and_codes_are_errors() {
        for ty in [3u8, 0x12, 0x24, 0x2a, 0x38, 0xfe] {
            assert!(macro_text(&window_with(ty, 0), &[], 0, 0x12, 0x30).is_err(), "type {ty:#x}");
        }
        for code in [0x14u8, 0x15, 0x18] {
            assert!(macro_text(&FieldState::default(), &[], 0, code, 0x30).is_err());
        }
    }

    #[test]
    fn number_entry_macros_read_the_entry() {
        let mut g = FieldState::default();
        assert!(macro_text(&g, &[], 0, 0x10, 0x51).is_err());
        g.windows[0].number = Some(crate::field::NumberEntry::new(0, 0, 42));
        assert_eq!(macro_text(&g, &[], 0, 0x10, 0x51), Ok(b"42".to_vec()));
        assert_eq!(macro_text(&g, &[], 0, 0x10, 0x53), Ok(b"0042".to_vec()));
        assert_eq!(macro_text(&g, &[], 0, 0x10, 0x5a), Ok(Vec::new()));
        // Counted as their text (8b80b0).
        let bytes = [0x10, 0x51, b'a', 0];
        let len = |c, a| macro_text(&g, &[], 0, c, a).ok().map(|t| text_len(&t));
        assert_eq!(page(&bytes, 0, &len), (Some(3), 3));
        // Drawn as their text, as a macro.
        assert_eq!(expand(&g, &[], 0, &bytes, 0, 3), (b"42a".to_vec(), vec![0..2], vec![0..2]));
    }

    /// A window showing "{10:51} gil" with a two-digit entry holding `value`, its page shown and its frame up.
    fn number_window(value: i32) -> FieldState {
        let mut g = FieldState::default();
        g.messages.push(crate::field::Message { bytes: vec![0x10, 0x51, b'g', 0], ..Default::default() });
        let win = &mut g.windows[0];
        win.message = Some(0);
        win.number = Some(crate::field::NumberEntry::new(1, 0, value));
        win.number.as_mut().unwrap().lay_out(2);
        let t = &mut win.to.text;
        (t.entry, t.input) = (Entry::Number, Input::Number);
        (t.on, t.choices, t.phase, t.start, t.end, t.shown) = (true, true, 2, 0, Some(3), 3);
        win.to.frame.state = 2;
        g
    }

    #[test]
    fn number_entry_writes_the_capped_number_back() {
        // 8b80b0 / 8dea40 through the formatter: 1234 at two digits is 99 from then on.
        let mut g = number_window(1234);
        let bytes = bytes_of(&g, 0);
        write_back_numbers(&mut g, 0, &bytes, 0, 3);
        assert_eq!(g.windows[0].number.unwrap().value, 99);
        // Negative: 0. The start (+0x10) is kept, so cancel brings the uncapped number back.
        let mut g = number_window(-5);
        draw_write_back(&mut g, 0, &[]);
        assert_eq!(g.windows[0].number.unwrap().value, 0);
        assert_eq!(g.windows[0].number.unwrap().start, -5);
        // The draw stops once as many glyphs are drawn as shown: with none shown it formats nothing.
        let mut g = number_window(1234);
        g.windows[0].to.text.shown = 0;
        draw_write_back(&mut g, 0, &[]);
        assert_eq!(g.windows[0].number.unwrap().value, 1234);
        // The dialogue layouts' draw (8dee00) has no {10:5x} case.
        let mut g = number_window(1234);
        g.windows[0].to.text.kind = 2;
        draw_write_back(&mut g, 0, &[]);
        assert_eq!(g.windows[0].number.unwrap().value, 1234);
    }

    /// slik0400's "Lend {10:56} gil" (its word 0x01c7: seven digits), as 0139 opens it: the page's layout finds the
    /// digits, the entry runs once the page is shown, and confirm ends it.
    #[test]
    fn a_number_window_takes_its_number() {
        let mut g = FieldState::default();
        let bytes = vec![0x09, 0x30, 0x5b, 0x03, 0x10, 0x56, 0x76, 0];
        g.messages.push(crate::field::Message { bytes, word: 0x01c7, ..Default::default() });
        let win = &mut g.windows[0];
        (win.message, win.style, win.entry_counts) = (Some(0), Some(0), 0x01c7);
        (win.number_cursor, win.number_start_cursor, win.number_value) = (9, 4, 100);
        crate::field::msg_open(&mut g, &[], 0, 0x42);
        let text = g.windows[0].to.text;
        assert_eq!((text.entry, text.input, text.choices), (Entry::Number, Input::Number, true));
        let e = g.windows[0].number.unwrap();
        assert_eq!((e.digits, e.cursor, e.start_cursor, e.state), (7, 6, 4, 0));
        let layout = g.windows[0].to.layout.clone().unwrap();
        assert_eq!((layout.bytes.len(), layout.numbers), (12, vec![(4..11, 7)]));
        let (mut started, mut running) = (None, false);
        for k in 0..40 {
            status(&mut g);
            step(&mut g, 0, &[]);
            draw_pass(&mut g, &[]);
            running = number_cursor(&g, 0).is_some();
            if running {
                started.get_or_insert(k);
            }
        }
        assert!(running && started.is_some_and(|k| k >= 7));
        step(&mut g, 0x20, &[]);
        assert_eq!(g.windows[0].number.unwrap().state, 2);
    }

    /// Buttons at rate 0 show what follows them, as glyphs do (slik0400's "{0b:41}{0b:44}{0b:48}{0b:42}: …").
    #[test]
    fn buttons_show_the_next_at_rate_0() {
        let mut g = FieldState::default();
        let bytes = vec![0x09, 0x30, 0x0b, 0x41, 0x0b, 0x44, 0x0b, 0x48, 0x4a, 0x62, 0];
        g.messages.push(crate::field::Message { bytes, ..Default::default() });
        (g.windows[0].message, g.windows[0].style) = (Some(0), Some(0));
        crate::field::msg_open(&mut g, &[], 0, 0);
        for _ in 0..12 {
            status(&mut g);
            step(&mut g, 0, &[]);
            draw_pass(&mut g, &[]);
        }
        assert_eq!((g.windows[0].to.text.shown, g.windows[0].to.text.count), (5, 5));
    }

    #[test]
    fn number_entry_box_while_it_runs() {
        let mut g = number_window(42);
        // Not running yet (+1 = 0): no box; the draw starts it once the page is shown.
        assert_eq!(number_cursor(&g, 0), None);
        start_entry(&mut g, 0);
        assert_eq!(g.windows[0].number.unwrap().state, 1);
        assert_eq!(number_cursor(&g, 0), Some(NumberCursor { digits: b"42".to_vec(), cursor: 1 }));
        // Confirmed (2): gone.
        g.windows[0].number.as_mut().unwrap().state = 2;
        assert_eq!(number_cursor(&g, 0), None);
        // A page not shown yet does not start it.
        let mut g = number_window(42);
        g.windows[0].to.text.phase = 1;
        start_entry(&mut g, 0);
        assert_eq!(g.windows[0].number.unwrap().state, 0);
    }

    #[test]
    fn save_weapon_records_by_id() {
        assert_eq!(weapon_record(0xff), WeaponRecord::None);
        assert_eq!(weapon_record(3), WeaponRecord::Save(3));
        assert_eq!(weapon_record(250), WeaponRecord::Save(0));
        assert_eq!(weapon_record(0x7002), WeaponRecord::BattleReward(2));
        assert_eq!(weapon_record(0x7009), WeaponRecord::BattleReward(0));
        assert_eq!(weapon_record(0xb000), WeaponRecord::WakkaReward(0));
        // No record: NULL, nothing shown.
        assert_eq!(macro_text(&window_with(b'4', 0xff), &[], 0, 0x12, 0x30), Ok(Vec::new()));
    }

    #[test]
    fn command_ids_pick_their_table() {
        assert_eq!(command_text(0x0003), CommandText::BattleName);
        assert_eq!(command_text(0x2001), CommandText::Item);
        assert_eq!(command_text(0x3010), CommandText::Command);
        assert_eq!(command_text(0x4001), CommandText::MonsterMagic1);
        assert_eq!(command_text(0x6001), CommandText::MonsterMagic2);
        assert_eq!(command_text(0x8001), CommandText::Ability);
        for id in [0x5000, 0x7000, 0xb000] {
            assert_eq!(command_text(id), CommandText::Weapon);
        }
        assert_eq!(command_text(0xa001), CommandText::KeyItem);
        for id in [0x1000, 0x9000, 0xc000] {
            assert_eq!(command_text(id), CommandText::Unset);
        }
    }

    #[test]
    fn wakka_rewards_show_one_thing() {
        assert_eq!(wakka_reward(&Treasure::Gil(0)), WakkaReward::Unset);
        assert_eq!(wakka_reward(&Treasure::Gil(300)), WakkaReward::Gil(300));
        assert_eq!(wakka_reward(&Treasure::Item(0, 3)), WakkaReward::Unset);
        assert_eq!(wakka_reward(&Treasure::Item(0x2001, 0)), WakkaReward::Unset);
        assert_eq!(wakka_reward(&Treasure::Item(0x2001, 2)), WakkaReward::Item(0x2001));
        assert_eq!(wakka_reward(&Treasure::KeyItem(0xa004)), WakkaReward::KeyItem(0xa004));
        let mut e = [0u8; crate::items::EQUIPMENT_SIZE];
        e[0] = 0x34;
        e[1] = 0x12;
        e[4] = 4;
        assert_eq!(wakka_reward(&Treasure::Equipment(e)), WakkaReward::Equipment(0x1234, 4));
    }
}
