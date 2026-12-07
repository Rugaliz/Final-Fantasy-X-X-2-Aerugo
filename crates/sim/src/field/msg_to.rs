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
    /// +0x1e: the text has choices.
    pub choices: bool,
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
        let mut held = held & 0xfff;
        // The stick past a quarter of its travel reads as the d-pad.
        if stick[1] > 0.5 {
            held |= 0x1000;
        }
        if stick[1] < -0.5 {
            held |= 0x4000;
        }
        if stick[0] < -0.5 {
            held |= 0x8000;
        }
        if stick[0] > 0.5 {
            held |= 0x2000;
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
                if b == 0x10 && (0x50..0x60).contains(&arg) {
                    log::error!("GAP: message name element {{10:{arg:02x}}} (its length) is not ported");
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

/// A macro's text length (kind 3): its bytes up to the NUL, page leads and the extension prefix not
/// counted (they start two-byte characters).
fn text_len(bytes: &[u8]) -> i32 {
    bytes.iter().take_while(|&&b| b != 0).filter(|&&b| !matches!(b, 0x04 | 0x2C..=0x2F)).count() as i32
}

/// TOIntToMes (8b8290) without a cap: the value (0 when negative) as `digits` digits: its last `digits` when it
/// has more, padded in front when it has fewer (Japanese ']' — the English-name option, MsGetSaveConfigEnglish,
/// is always off —, language types 9 and 10 ':', the others 0xfe).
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
    out.extend(s);
    out
}

/// A text from `bytes` up to its NUL.
fn to_nul(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&b| b != 0).collect()
}

/// TOGetChangeMacroAddress: the text macro element {code:arg} of window `w` stands for (without its
/// NUL), or what Aerugo does not resolve yet.
/// - {13:30+n}: n ≤ 0x13 the save's name n (TOGetSaveChrName), else MsGetComData (not ported).
/// - {12:30+n} below 0x50: value slot n by its active type: 0xff nothing (the static empty text), 0 the
///   text at the value's address, 1 the value as "%d", 2 the same with an 'F' before every group of three digits
///   after the first; 0x13–0x23 the macro {type + value / 0xd0 : value % 0xd0 + 0x30} (the original keeps the
///   new type and value in the slot, which gives the same text the next time); '+'–'2' the value as 1–8 digits
///   (TOIntToMes, padded); '3'–'7' are not ported.
/// - {16:30+n} / {17:30+n}: item n's name (kernel_item, field 0); {23:30+n}: key item n's name (field
///   variant · 4).
/// - {19:30+n}–{22:30+n}: the macro dictionary's tables 6–15 (the code − 0x13, the first dictionary: the
///   original's dictionary choice is always 0), entry n·2 plus the text's dictionary variant.
/// - {12:50+}: the special-code dictionary's entry (the text's dictionary variant + (arg − 0x50)·2).
/// - The rest ({14}/{15}/{18}): not ported.
pub fn macro_text(g: &FieldState, image: &[u8], w: usize, code: u8, arg: u8) -> Result<Vec<u8>, String> {
    // The text's dictionary variant (the text object's +0x20): setting a window's text clears it and nothing
    // else writes it.
    const DICTIONARY_VARIANT: i32 = 0;
    let n = arg.wrapping_sub(0x30);
    let variant = crate::items::text_variant(image);
    let item_text = |table: &aerugo_formats::KernelTable, field: usize| {
        crate::items::ItemTables::text_bytes(table, u16::from(n), field).map(to_nul)
    };
    match code {
        0x13 if n <= 0x13 => {
            let at = super::NAMES + usize::from(n) * super::NAME_SLOT;
            Ok(to_nul(image.get(at..at + super::NAME_SLOT).unwrap_or_default()))
        }
        0x13 => Err(format!("name {{13:{arg:02x}}} is a battle command's (MsGetComData)")),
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
                0xff => Ok(Vec::new()),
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
                t => Err(format!("value {{12:{arg:02x}}} of type {t:#x} is not ported")),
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

/// The current page of window `w` with every macro element replaced by its text (what the draw shows and the
/// reveal counts); macros Aerugo does not resolve are left out.
pub fn page_bytes(g: &FieldState, image: &[u8], w: usize) -> Vec<u8> {
    page_expanded(g, image, w).0
}

/// [`page_bytes`] and where each macro's text lies in it.
pub fn page_expanded(g: &FieldState, image: &[u8], w: usize) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
    let bytes = bytes_of(g, w);
    let t = &g.windows[w].to.text;
    let end = t.end.unwrap_or(bytes.len()).min(bytes.len());
    expand(g, image, w, &bytes, t.start.min(end), end)
}

/// `bytes[from..end]` with its macros as their texts, and where each lies in the result.
fn expand(
    g: &FieldState,
    image: &[u8],
    w: usize,
    bytes: &[u8],
    from: usize,
    end: usize,
) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
    let mut at = from;
    let (mut out, mut macros) = (Vec::new(), Vec::new());
    while at < end {
        let len = step_len(&bytes[at..]).max(1).min(end - at);
        if kind(bytes[at]) == 3 {
            if let Ok(text) = macro_text(g, image, w, bytes[at], bytes.get(at + 1).copied().unwrap_or(0)) {
                let start = out.len();
                out.extend(text);
                macros.push(start..out.len());
            }
        } else {
            out.extend_from_slice(&bytes[at..at + len]);
        }
        at += len;
    }
    (out, macros)
}

/// The whole message of window `w` with its macros as their texts (what the size handlers measure).
pub fn text_bytes(g: &FieldState, image: &[u8], w: usize) -> Vec<u8> {
    text_expanded(g, image, w).0
}

/// [`text_bytes`] and where each macro's text lies in it.
pub fn text_expanded(g: &FieldState, image: &[u8], w: usize) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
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
    // A choice text's records: one per {10:xx} marker on the page (not {10:ff}, not the name markers
    // 0x50–0x5f); the first is 0.
    if t.choices {
        let (start, end) = (t.start, t.end.unwrap_or(bytes.len()).min(bytes.len()));
        let mut at = start;
        let mut n = 0i8;
        while at < end {
            if bytes[at] == 0x10
                && bytes.get(at + 1).is_some_and(|&a| a != 0xff && !(0x50..0x60).contains(&a))
            {
                n += 1;
            }
            at += step_len(&bytes[at..]).max(1);
        }
        let c = &mut g.windows[w].to.choice;
        c.first = 0;
        c.count = n;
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
    // Choices without the number entry.
    if win.mode & 2 != 0 && win.mode & 0x40 == 0 {
        to.text.choices = true;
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
    new_page(g, w, image);
}

/// msg_close: unless closed or closing, the event side's state 3 and the frame and text close.
pub fn close(g: &mut FieldState, w: usize) {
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
/// byte 3 bit 4 = not (control on and byte 1 bit 2 clear). (The block's +0x1ea countdown that clears byte 3 bit 7
/// is not set by any ported native.)
pub fn status(g: &mut FieldState) {
    let mut active = 0;
    let mut choice_up = false;
    for (i, w) in g.windows.iter_mut().enumerate() {
        w.atel_state = if w.to.frame.state == 4 { 0 } else { w.to.frame.state };
        if w.atel_state != 0 && w.mode & 2 != 0 {
            choice_up = true;
        }
        if w.atel_state == 2 && w.mode & 0x32 != 0 {
            active = i;
        }
    }
    if g.workers.sys.script_mode == 0 {
        use crate::workers::{holds, message, set_flag, state};
        let s = &mut g.workers.sys;
        if (s.message & message::MESSAGE_UP != 0) != choice_up {
            let up = choice_up && s.message & message::WINDOWS_HOLD_CONTROL != 0;
            set_flag(&mut s.message, message::MESSAGE_UP, up);
            g.control_recheck();
        }
        let s = &mut g.workers.sys;
        let no_control = s.message & message::MESSAGE_UP != 0 || s.state & state::CONTROL_ON == 0;
        set_flag(&mut s.holds, holds::NO_CONTROL, no_control);
    }
    for (i, w) in g.windows.iter_mut().enumerate() {
        w.to.active = i == active;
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
    if !g.windows[w].to.text.choices {
        if pressed & 0x20 != 0 {
            next_page(g, w, image);
        }
        return;
    }
    if let Some(e) = g.windows[w].number.as_mut() {
        // The number entry.
        e.step(repeat, pressed);
        g.windows[w].to.choice.state = e.state;
        return;
    }
    let c = &mut g.windows[w].to.choice;
    let before = c.highlighted;
    if pressed & 0x40 != 0 {
        c.highlighted = c.cancel;
        return;
    }
    if pressed & 0x20 != 0 {
        c.picks.push(before);
        if c.picks.len() == usize::from(c.wanted) {
            c.state = 2;
        }
        return;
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
}

/// The draw pass's effects on the reveal (TODrawMessageWindow → the text draw → TOSetDrawInfo): the page's
/// elements up to the shown count; at speed 0 each drawn glyph shows the next.
pub fn draw_pass(g: &mut FieldState, image: &[u8]) {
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
                2 if b == 0xb => drawn += 1,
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
            2 if b == 0xb => drawn += 1,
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
    use super::int_to_text;

    #[test]
    fn numbers_are_padded_or_cut_to_their_digits() {
        assert_eq!(int_to_text(7, 2, Some(1)), vec![0xfe, b'7']);
        assert_eq!(int_to_text(7, 2, Some(0)), vec![0x5d, b'7']);
        assert_eq!(int_to_text(1234, 2, Some(1)), b"34".to_vec());
        assert_eq!(int_to_text(-5, 1, Some(1)), b"0".to_vec());
    }
}
