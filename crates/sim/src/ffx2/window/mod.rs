//! FFX-2's message windows: opening, revealing, turning pages and closing (`mod`), the texts' codes and sizes
//! ([`text`]), where a window goes ([`place`]) and what is drawn of it ([`draw`]).
//!
//! The script side's record ([`crate::field::Window`]) is the two games' own; what the window module keeps is here,
//! and what the shared natives and the talk checks ask of it (its frame's state, its text's) is put back on that
//! record after every step.

use std::sync::Arc;

use aerugo_formats::ftc::Ftc;
use aerugo_vfs::{Language, Vfs};

pub mod draw;
pub mod place;
pub mod text;

use crate::field::{FieldState, Window};
use text::{Macros, Setting, Size, Slots, Until};

/// The screen the module lays its texts out for.
pub const SCREEN: [f32; 2] = [1920.0, 1080.0];

/// The save image's settings word and two of its bits.
pub const SETTINGS: usize = 0x77d0;
const SHOWS_NAMES: u32 = 0x20;
const SHOWS_SUBTITLES: u32 = 0x200;

/// A window's text flags: the large size; the next page comes by itself.
const FLAG_LARGE: u32 = 8;
const FLAG_GOES_ON: u32 = 0x10;
const FLAG_AL_BHED: u32 = 0x20;
const FLAG_FADES: u32 = 0x40;

/// Elements shown per 30 frames of the text's clock (it runs [`crate::field::Globals::reveal_speed`] a step).
const REVEAL_RATE: i32 = 30;
/// A frame's growth a step, and its whole size.
const GROWTH: i16 = 0x2aa;
const WHOLE: i16 = 0x1000;
/// A text's full opacity.
const OPAQUE: u8 = 0x80;

/// The files the windows read.
#[derive(Debug, Clone, PartialEq)]
pub struct Tables {
    pub font: Ftc,
    /// The macro dictionary and the special codes' texts.
    pub macros: Vec<u8>,
    pub special: Vec<u8>,
    /// The windows' four corner colours, and the colours of the three waves that run over them.
    pub corners: [u32; 4],
    pub waves: [u32; 3],
    /// The remaster's language type.
    pub language: u32,
}

impl Tables {
    /// Reads them; what does not read is said, and there are no windows without all of them.
    pub fn read(vfs: &Vfs, lang: Language) -> Option<Tables> {
        let master = "ffx_ps2/ffx2/master";
        let read = |path: String, localized: bool| {
            let data = if localized { vfs.read_localized(&path, lang) } else { vfs.read(&path) };
            data.map_err(|e| log::error!("GAP: {path} does not read, there are no message windows: {e}")).ok()
        };
        let font = read(format!("{master}/{}pc/menu/base.ftc", lang.master_code()), false)?;
        let font = Ftc::parse(&font).map_err(|e| log::error!("GAP: FFX-2's font: {e:?}")).ok()?;
        let macros = read(format!("{master}/jppc/menu/macrodic.dcp"), true)?;
        // (Every language reads these two from the Japanese folder.)
        let special = read(format!("{master}/jppc/menu/spcodedic.bin"), false)?;
        let colours = read(format!("{master}/jppc/menu/menutb.bin"), false)?;
        let word =
            |at: usize| colours.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let colour = |id: usize| word(word(0x20) as usize + (id - 5000) * 4);
        Some(Tables {
            font,
            macros,
            special,
            corners: [0x138d, 0x138e, 0x138f, 0x1390].map(colour),
            waves: [0x1391, 0x1392, 0x1393].map(colour),
            language: crate::field::language_type(lang).unwrap_or(1),
        })
    }
}

/// What a window does this step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Start,
    Opening,
    Shown,
    NextPage,
    Revealing,
    Waiting,
    TextLeaves,
    Closing,
    End,
}

/// Where a window's text is: nothing yet, revealing, a page shown whole, the last page shown whole, gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextState {
    #[default]
    None = 0,
    Revealing = 1,
    PageShown = 2,
    LastShown = 3,
    Gone = 5,
}

/// A window of the module.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub on: bool,
    /// The settings can hide it (an outlined line of the large size: a subtitle).
    pub subtitle: bool,
    pub phase: Phase,
    /// The window the player's buttons go to.
    pub active: bool,
    pub align: i32,
    /// Its corner, its centre and its size.
    pub at: [f32; 2],
    pub centre: [f32; 2],
    pub size: [f32; 2],
    /// Without a frame (type 1), or with one; the frame's state (1 opening, 2 shown, 3 closing, 4 closed) and how
    /// open it is.
    pub frameless: bool,
    pub frame_state: i16,
    pub open: i16,
    flags: u32,
    /// How the text's glyphs look now (a colour's code changes it).
    style: u16,
    /// Whether the outline changes the text's size: a colour's code that turns it on leaves the size as it was, and
    /// the module (all its windows) remembers the last one drawn.
    outline_counts: bool,
    pub text: Arc<[u8]>,
    pub text_state: TextState,
    pub text_size: [f32; 2],
    /// Where the page's text starts.
    text_at: [f32; 2],
    page_size: [f32; 2],
    pages: i16,
    page: i16,
    page_start: usize,
    page_end: Option<usize>,
    /// The name's width before the lines, and its elements (which show at once).
    lead: i16,
    names: i32,
    fades: bool,
    fade_steps: [u8; 2],
    alpha: u8,
    /// The colour the page starts in and the one it goes on in.
    start_colour: u8,
    colour: u8,
    /// Elements shown, all of the page's, drawn; the page's rate and the one set by the last draw.
    pub shown: i32,
    pub count: i32,
    drawn: i32,
    previous_shown: i32,
    page_rate: i32,
    rate: i32,
    clock: i32,
    hold: i32,
    /// The four blinks: each runs to its length, on for the first half.
    blinks: [i16; 4],
    /// The blink the text is in.
    blink: Option<u8>,
    /// The script's numbers for its place, its open mode, and what keeps it out of the others' way.
    script_at: [i32; 2],
    mode: u8,
    marks: place::Marks,
    slots: Slots,
}

/// The blinks' lengths.
const BLINKS: [i16; 4] = [0x18, 0x24, 0x30, 0x40];

impl Default for Record {
    fn default() -> Record {
        Record {
            on: false,
            subtitle: false,
            phase: Phase::Start,
            active: false,
            align: 0,
            at: [0.0; 2],
            centre: [0.0; 2],
            size: [0.0; 2],
            frameless: false,
            frame_state: 0,
            open: 0,
            flags: 0,
            style: 0,
            outline_counts: true,
            text: Arc::default(),
            text_state: TextState::None,
            text_size: [0.0; 2],
            text_at: [0.0; 2],
            page_size: [0.0; 2],
            pages: 0,
            page: 0,
            page_start: 0,
            page_end: None,
            lead: 0,
            names: 0,
            fades: false,
            fade_steps: [0; 2],
            alpha: 0,
            start_colour: 0,
            colour: 0,
            shown: 0,
            count: 0,
            drawn: 0,
            previous_shown: 0,
            page_rate: 0,
            rate: 0,
            clock: 0,
            hold: 0,
            blinks: [0; 4],
            blink: None,
            script_at: [99_999; 2],
            mode: 0,
            marks: place::Marks::default(),
            slots: [(0xff, -1); 32],
        }
    }
}

impl Record {
    /// Whether the text is of the large size (only outlined text takes it).
    fn large(&self) -> bool {
        let subtitle = self.align == 4
            && self.frameless
            && (0xf5..0x10a).contains(&self.script_at[0])
            && self.script_at[1] >= 0x17c;
        self.flags & FLAG_LARGE != 0 || subtitle && self.style & 0xc00 == text::OUTLINED
    }

    /// Whether a blink shows its text now (the first half of each).
    fn blink_on(&self, blink: u8) -> bool {
        let i = usize::from(blink);
        i < 4 && self.blinks[i] < BLINKS[i] / 2
    }

    /// What the text is measured with.
    fn setting(&self) -> Setting {
        Setting { size: self.glyph_size(), slanted: self.style & text::SLANTED != 0, lead: self.lead }
    }

    fn glyph_size(&self) -> Size {
        Size::of(self.large(), if self.outline_counts { self.style } else { 0 })
    }
}

/// The module's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Windows {
    pub tables: Option<Arc<Tables>>,
    pub records: [Record; 8],
    pub waves: draw::Waves,
    /// What the last draw made.
    pub drawn: Arc<Vec<draw::Piece>>,
}

/// The rules single events have for their windows (where they go, how wide they are, their glyphs' and lines' size),
/// none of them ported.
const EVENTS_WITH_RULES: &[u16] = &[
    0x21, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2c, 0x3a, 0x51, 0x60, 0x62, 0x64, 0x6a, 0x77, 0x7f, 0x8d, 0x91,
    0x9a, 0x9b, 0xa3, 0xaa, 0xb0, 0xb6, 0xbc, 0xbd, 0xbf, 0xd4, 0xe1, 0xe4, 0xea, 0xfc, 0xfe, 0xff, 0x103,
    0x11a, 0x11d, 0x129, 0x12a, 0x12b, 0x12c, 0x12d, 0x12e, 0x12f, 0x130, 0x131, 0x151, 0x152, 0x153, 0x154,
    0x155, 0x156, 0x15f, 0x160, 0x165, 0x180, 0x18f, 0x192, 0x193, 0x25a, 0x28d, 0x28e, 0x290, 0x291, 0x292,
];

/// Whether an event's windows have rules of their own.
pub fn has_rules(event: Option<u16>) -> bool {
    event.is_some_and(|e| {
        EVENTS_WITH_RULES.contains(&e) || (0x195..0x1ef).contains(&e) || (0x23f..0x248).contains(&e)
    })
}

/// The settings word of the save image.
fn settings(image: &[u8]) -> u32 {
    image.get(SETTINGS..SETTINGS + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The mode a window opens with: without choices or digits in its message, not one that takes them.
fn open_mode(win: &mut Window, mut mode: u32) -> u8 {
    if mode & 2 == 0 {
        return mode as u8;
    }
    let (digits, choices) = ((win.entry_counts & 0xf) as u8, (win.entry_counts >> 8) as u8);
    if digits == 0 {
        win.number_cursor = 0;
        mode &= !0x40;
    } else {
        win.number_cursor = win.number_cursor.min(digits - 1);
        win.number_start_cursor = win.number_start_cursor.min(digits - 1);
    }
    if choices == 0 {
        mode &= !2;
        win.first_choice = 0;
        win.cancel_choice = 0;
    } else {
        win.first_choice = win.first_choice.min(choices - 1);
        win.cancel_choice = win.cancel_choice.min(choices - 1);
    }
    mode as u8
}

/// Opens a window on the text, the place and the flags its script gave it.
pub fn open(g: &mut FieldState, w: usize, image: &[u8], mode: u32) {
    let Some(tables) = g.ffx2_windows.tables.clone() else { return };
    let win = &mut g.windows[w];
    win.atel_state = 1;
    win.mode = open_mode(win, mode);
    let mode = win.mode;
    for (bit, what) in [
        (0x80, "a voice's bubble: it is placed as any other"),
        (0x40, "a number entry: its digits do not come"),
        (2, "choices: they are drawn as lines, and none can be picked"),
    ] {
        if mode & bit != 0 {
            log::error!("GAP: message window {w} opens with {what}");
        }
    }
    let flags = win.flags | win.extra_text_flags;
    if flags & FLAG_AL_BHED != 0 {
        log::error!("GAP: message window {w}'s Al Bhed text is written in plain letters");
    }
    let bytes = win.message.and_then(|m| g.messages.get(m)).map(|m| m.bytes.clone()).unwrap_or_default();
    // (The slots' values are the script's; their types come into force as the window opens.)
    let mut slots: Slots = [(0xff, -1); 32];
    for (slot, (i, &(kind, value))) in slots.iter_mut().zip(win.values.iter().enumerate()) {
        let kind = if kind == 0xff { win.value_types.get(i).copied().unwrap_or(0xff) } else { kind };
        *slot = (kind, value);
    }
    let mut r = Record {
        on: true,
        active: true,
        frame_state: 1,
        align: win.align,
        frameless: win.style == Some(1),
        flags: flags & 0x3ff,
        style: (flags & 0xfc00) as u16,
        script_at: [win.x, win.y],
        mode,
        slots,
        ..Record::default()
    };
    r.subtitle = r.frameless && flags & 0x400 != 0 && r.large() && flags & 0x24 == 0;
    if flags & FLAG_FADES != 0 {
        (r.fades, r.fade_steps) = (true, [8; 2]);
    }
    let macros = Macros { tables: &tables, image, slots: &slots };
    report_text(&macros, &bytes);
    let names = settings(image) & SHOWS_NAMES != 0;
    let examined = text::examine(&macros, &bytes, r.glyph_size(), r.style & text::SLANTED != 0, names);
    if bytes.windows(2).any(|p| p[0] == 0xc && (0x40..0x50).contains(&p[1])) {
        r.fades = true;
    }
    r.text = examined.text.into();
    r.text_size = examined.size;
    r.pages = examined.pages;
    if examined.empty {
        r.style = 0;
    }
    let records = &mut g.ffx2_windows.records;
    for other in records.iter_mut() {
        (other.active, other.outline_counts) = (false, true);
    }
    records[w] = r;
    place::place(records, w, examined.empty, g.event_number);
    place::take_twin_size(records, w, g.event_number);
    put_back(g);
}

/// Says what of a text cannot be written yet.
fn report_text(m: &Macros<'_>, bytes: &[u8]) {
    let mut i = 0;
    while text::at(bytes, i) != 0 {
        let argument = text::at(bytes, i + 1);
        match text::kind(bytes[i]) {
            text::Kind::Macro => {
                if let Err(what) = m.text(bytes[i], argument) {
                    log::error!("GAP: a message window's text goes without {what}");
                }
            }
            text::Kind::Icon => log::error!("GAP: a message window's icon {argument:#x} is not drawn"),
            text::Kind::Glyph if text::glyph(&m.tables.font, bytes, i).is_none() => {
                log::error!(
                    "GAP: a message window's character {:02x} is of a font that is not read",
                    bytes[i]
                );
            }
            _ => {}
        }
        i = text::next(bytes, i);
    }
}

/// Asks a window to close: its text leaves, then its frame.
pub fn close(g: &mut FieldState, w: usize) {
    let win = &mut g.windows[w];
    if matches!(win.atel_state, 0 | 3) {
        return;
    }
    win.atel_state = 3;
    close_now(g, w);
}

/// A window that is on goes on to its closing.
pub fn close_now(g: &mut FieldState, w: usize) {
    let r = &mut g.ffx2_windows.records[w];
    if r.on {
        r.phase = Phase::TextLeaves;
    }
}

/// The window the player's buttons go to.
pub fn activate(g: &mut FieldState, w: usize) {
    for (i, r) in g.ffx2_windows.records.iter_mut().enumerate() {
        r.active = i == w;
    }
}

/// The step of all windows. `pressed` are the buttons that went down.
pub fn step(g: &mut FieldState, pressed: u32, image: &[u8]) {
    let clock = g.globals.reveal_speed[0];
    let Some(tables) = g.ffx2_windows.tables.clone() else { return };
    g.ffx2_windows.waves.step();
    let names = settings(image) & SHOWS_NAMES != 0;
    for r in g.ffx2_windows.records.iter_mut().filter(|r| r.on) {
        let slots = r.slots;
        let m = Macros { tables: &tables, image, slots: &slots };
        while r.phase_step(&m, names, pressed, clock) {}
    }
    put_back(g);
}

/// The buttons that turn a page.
const CONFIRM: u32 = 0x20;

impl Record {
    /// A phase's step; true when the next phase has its step too.
    fn phase_step(&mut self, m: &Macros<'_>, names: bool, pressed: u32, clock: f32) -> bool {
        let go = |r: &mut Record, phase| {
            r.phase = phase;
            true
        };
        match self.phase {
            Phase::Start => {
                self.open = 0;
                self.start_text();
                go(self, Phase::Opening)
            }
            Phase::Opening => {
                if self.frameless {
                    self.frame_state = 2;
                } else {
                    self.open = self.open.saturating_add(GROWTH);
                    if self.open >= WHOLE {
                        (self.open, self.frame_state) = (WHOLE, 2);
                    }
                }
                self.frame_state == 2 && go(self, Phase::Shown)
            }
            Phase::Shown => go(self, Phase::NextPage),
            Phase::NextPage => {
                self.next_page(m, names);
                go(self, Phase::Revealing)
            }
            Phase::Revealing => {
                self.reveal(m, clock);
                matches!(self.text_state, TextState::PageShown | TextState::LastShown)
                    && go(self, Phase::Waiting)
            }
            Phase::Waiting => {
                for (t, length) in self.blinks.iter_mut().zip(BLINKS) {
                    *t = (*t + 1) % length;
                }
                if self.flags & FLAG_GOES_ON != 0 || self.active && pressed & CONFIRM != 0 {
                    self.phase = Phase::NextPage;
                }
                false
            }
            Phase::TextLeaves => {
                self.text_leaves();
                self.text_state == TextState::Gone && go(self, Phase::Closing)
            }
            Phase::Closing => {
                if self.frameless {
                    self.frame_state = 4;
                } else {
                    (self.open, self.frame_state) = (self.open - GROWTH, 3);
                    if self.open <= 0 {
                        (self.open, self.alpha, self.frame_state) = (0, 0, 4);
                    }
                }
                if self.frame_state == 4 {
                    self.phase = Phase::End;
                }
                false
            }
            Phase::End => {
                self.on = false;
                (self.frame_state, self.text_state) = (0, TextState::None);
                self.script_at = [99_999; 2];
                self.marks = place::Marks::default();
                false
            }
        }
    }

    fn start_text(&mut self) {
        (self.page_rate, self.rate) = (REVEAL_RATE, REVEAL_RATE);
        (self.shown, self.previous_shown, self.clock, self.hold) = (0, 0, 0, 0);
        self.alpha = if self.fades { 0 } else { OPAQUE };
        if !self.fades {
            self.fade_steps = [OPAQUE; 2];
        }
    }

    /// The next page, when there is one: its name and its sizes, and all of its elements still to show.
    fn next_page(&mut self, m: &Macros<'_>, names: bool) {
        if self.pages <= self.page {
            return;
        }
        self.page += 1;
        self.text_state = TextState::Revealing;
        if let Some(end) = self.page_end {
            self.page_start = end + 1;
        }
        let end = text::page_end(&self.text, self.page_start);
        self.page_end = Some(end);
        self.start_colour = self.colour;
        self.page_rate = self.rate;
        self.names = m.count(&self.text, self.page_start, text::LINE_END);
        if self.names > 0 {
            self.names += m.count(&text::SEPARATOR, 0, 0);
        }
        let size = self.glyph_size();
        let ([mut name, _], after) =
            text::measure(m, &self.text, self.page_start, self.setting(), Until::LineEnd, false);
        if self.names > 0 {
            name += m.macro_size(&text::SEPARATOR, 0, size)[0];
        }
        self.lead = if names && self.names > 0 { name as i16 } else { 0 };
        self.page_size = text::measure(m, &self.text, after, self.setting(), Until::PageEnd, false).0;
        self.shown = self.names + i32::from(self.page_rate == 0);
        self.previous_shown = 0;
        self.count_page(m);
    }

    fn count_page(&mut self, m: &Macros<'_>) {
        self.count = m.count(&self.text, self.page_start, 1);
        if self.names > 0 {
            self.count += m.count(&m.text(text::SEPARATOR[0], text::SEPARATOR[1]).unwrap_or_default(), 0, 1);
        }
    }

    /// Some more of the page; once all is shown (and nothing holds it) the page is.
    fn reveal(&mut self, m: &Macros<'_>, clock: f32) {
        if self.fades {
            self.alpha = self.alpha.saturating_add(self.fade_steps[0]).min(OPAQUE);
        }
        self.count_page(m);
        self.shown = if self.count < self.shown { self.count } else { self.shown.max(0) };
        if self.count <= self.shown && self.alpha == OPAQUE && self.hold == 0 {
            let last = self.page_end.is_some_and(|e| text::at(&self.text, e) == 0);
            self.text_state = if last { TextState::LastShown } else { TextState::PageShown };
        }
        if self.hold != 0 {
            self.hold -= 1;
        } else {
            self.clock = (self.rate as f32 * clock + self.clock as f32) as i32;
            if self.clock >= REVEAL_RATE {
                self.shown += self.clock / REVEAL_RATE;
                self.clock %= REVEAL_RATE;
            }
        }
        self.shown = if self.shown <= self.count { self.shown.max(0) } else { self.count };
    }

    fn text_leaves(&mut self) {
        if self.text_state != TextState::Gone && self.fades {
            self.alpha = self.alpha.saturating_sub(self.fade_steps[1]);
            if self.alpha != 0 {
                return;
            }
        }
        self.text_state = TextState::Gone;
    }
}

/// The script side's record gets what it is asked for: the frame's and the text's state, and that there is a window.
fn put_back(g: &mut FieldState) {
    for (win, r) in g.windows.iter_mut().zip(&g.ffx2_windows.records) {
        let (frame, text) = (&mut win.to.frame, &mut win.to.text);
        (frame.on, frame.state) = (r.on, r.frame_state);
        (text.on, text.state) = (r.on, r.text_state as u16);
        (text.shown, text.count) = (r.shown, r.count);
    }
}

/// The draw of all windows that are on: what it draws, and what the texts' own codes do as they come up.
pub fn draw_pass(g: &mut FieldState, image: &[u8]) {
    let Some(tables) = g.ffx2_windows.tables.clone() else { return };
    let settings = settings(image);
    let names = settings & SHOWS_NAMES != 0;
    let (mut pieces, mut last) = (Vec::new(), None);
    let windows = &mut g.ffx2_windows;
    let waves = windows.waves;
    let limit = place::scene_limit(&windows.records, &g.event_path);
    for (w, r) in windows.records.iter_mut().enumerate().filter(|(_, r)| r.on) {
        if r.subtitle && settings & SHOWS_SUBTITLES == 0 {
            continue;
        }
        let clip = (!r.frameless).then(|| draw::frame(r, &tables, &waves, &mut pieces));
        if w > 0
            && let Some(limit) = limit
            && r.centre[1] < limit
        {
            r.centre[1] = limit + 30.0;
        }
        let slots = r.slots;
        let m = Macros { tables: &tables, image, slots: &slots };
        draw::text(r, &m, names, clip, &mut pieces);
        last = Some(r.outline_counts);
    }
    if let Some(counts) = last {
        windows.records.iter_mut().for_each(|r| r.outline_counts = counts);
    }
    windows.drawn = Arc::new(pieces);
    put_back(g);
}
