//! The windows' text: its codes, what a macro stands for, how wide and high it is, and how many elements it shows.

use aerugo_formats::ftc::Ftc;

use super::Tables;
use crate::ffx2::kernel::Table;

/// The codes a page ends at (0, 1 and 2) are below this one, a line's end.
pub const LINE_END: u8 = 3;
const DASH: u8 = 0x47;
/// A space: measured, not drawn.
pub const SPACE: u8 = 0x3a;
/// The macro between a speaker's name and the line.
pub const SEPARATOR: [u8; 2] = [0x12, 0x50];
/// What a message with nothing in it shows.
const EMPTY_TEXT: [u8; 2] = [0x12, 0x51];
/// A placeholder nobody set.
const UNSET: [u8; 3] = [0x3b; 3];
/// The special text at the table's end in languages other than Japanese ("Message error").
const NO_SPECIAL: &[u8] =
    &[0x5c, 0x74, 0x82, 0x82, 0x70, 0x76, 0x74, 0x3a, 0x74, 0x81, 0x81, 0x7e, 0x81, 0x3b];

/// The text flags that set how glyphs look: outlined, and slanted.
pub const OUTLINED: u16 = 0x400;
pub const SLANTED: u16 = 0x1000;

/// What an element of a text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The text's, a page's or a line's end.
    End,
    /// A code that changes how what follows is shown.
    Control,
    /// A code another text stands for.
    Macro,
    Icon,
    Glyph,
}

pub fn kind(byte: u8) -> Kind {
    match byte {
        0..=3 => Kind::End,
        7..=0xa | 0xc..=0xe | 0x10 => Kind::Control,
        0xb => Kind::Icon,
        0x12..=0x25 => Kind::Macro,
        _ => Kind::Glyph,
    }
}

/// The byte of a text at a place (0 past its end).
pub fn at(text: &[u8], i: usize) -> u8 {
    text.get(i).copied().unwrap_or(0)
}

/// Where the element after the one at `i` starts; a text's end stays where it is.
pub fn next(text: &[u8], i: usize) -> usize {
    match at(text, i) {
        0 => i,
        4 if at(text, i + 1) < 0x30 => i + 3,
        1..=3 | 5 => i + 1,
        4 | 6..=0x2f => i + 2,
        DASH => i + text[i..].iter().take_while(|&&b| b == DASH).count(),
        _ => i + 1,
    }
}

/// Where the page that starts at `i` ends (its 0, 1 or 2).
pub fn page_end(text: &[u8], mut i: usize) -> usize {
    while at(text, i) >= LINE_END {
        i = next(text, i);
    }
    i
}

/// How many pages a text has.
pub fn pages(text: &[u8]) -> i16 {
    let (mut i, mut n) = (0, 1);
    while at(text, i) != 0 {
        if matches!(at(text, i), 1 | 2) {
            n += 1;
        }
        i = next(text, i);
    }
    n
}

/// A glyph's index in the font, and whether the font is the Western one (the others are not loaded).
fn glyph_index(text: &[u8], i: usize) -> Option<u32> {
    match at(text, i) {
        b @ 0x30.. => Some(u32::from(b) - 0x30),
        b @ 0x2c..=0x2f => Some(u32::from(at(text, i + 1)) + u32::from(b) * 0xd0 - 0x2320),
        _ => None,
    }
}

/// How large a window writes: the glyphs' scale, and what a line has under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub scale: [f32; 2],
    pub gap: f32,
}

impl Size {
    /// The large size is the subtitles' (and only outlined text has it).
    pub fn of(large: bool, flags: u16) -> Size {
        let outlined = flags & 0xc00 == OUTLINED;
        if outlined && large {
            return Size { scale: [0.69, 0.9], gap: -2.0 };
        }
        Size { scale: [0.57, 0.78], gap: if outlined { 3.0 } else { 2.0 } }
    }

    /// An empty line's height, and any glyph's.
    pub fn line(&self) -> f32 {
        let glyphs = (f64::from(self.scale[1]) * 18.0) as f32;
        glyphs + self.gap
    }
}

/// What goes after every glyph: 0.7 of a unit in whole pixels of the 1920 wide screen (Western languages).
fn spacing() -> f64 {
    let pixels = (f64::from(0.7f32) * f64::from(super::SCREEN[0]) / 512.0 + 0.5).trunc();
    pixels / f64::from(super::SCREEN[0]) * 512.0
}

/// A glyph as it is drawn: its cell in the font and its own width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub index: u32,
    pub width: f32,
    /// How many times a dash goes on.
    pub times: u32,
}

/// The glyph at `i` (none for a code the Western font has nothing for).
pub fn glyph(font: &Ftc, text: &[u8], i: usize) -> Option<Glyph> {
    let index = glyph_index(text, i)?;
    let times = if at(text, i) == DASH { (next(text, i) - i) as u32 } else { 1 };
    Some(Glyph { index, width: font.width(index).unwrap_or(0.0), times })
}

/// How far a glyph moves the text on.
pub fn advance(font: &Ftc, text: &[u8], i: usize, size: Size) -> f32 {
    let width = glyph(font, text, i).map_or(0.0, |g| g.width * g.times as f32);
    (spacing() + f64::from(size.scale[0] * width)) as f32
}

/// How wide a button's or a menu's icon is, by its number.
fn icon_width(icon: u8) -> f32 {
    match icon {
        0x40 => 32.0,
        0x20..=0x3b => 8.0,
        0x41..=0x4f if (icon & 0xf).is_multiple_of(3) => 15.0,
        0x41..=0x4f => 8.73,
        _ => 0.0,
    }
}

/// A unit of the spaces and places a text names.
pub const UNIT: f64 = 0.569_999_992_847_442_6;

/// A space the text names in units of its own.
pub fn units(n: u8) -> f32 {
    (f64::from(n) * UNIT) as f32
}

/// How far an icon moves the text on.
pub fn icon_advance(icon: u8) -> f32 {
    match icon {
        0..=0x4f => 1.0 + icon_width(icon),
        0x60..=0x86 => 10.7,
        0x88 => 37.48,
        0x89 | 0x8a => 13.125,
        _ => 0.0,
    }
}

/// The values a window's placeholders show: each slot's type and value.
pub type Slots = [(u8, i32); 32];

/// Where macros take their texts from.
#[derive(Debug, Clone, Copy)]
pub struct Macros<'a> {
    pub tables: &'a Tables,
    /// The save image (the characters' names).
    pub image: &'a [u8],
    pub slots: &'a Slots,
}

/// Where the save image keeps the characters' names, a name's room and how many there are.
pub const NAMES: usize = 0xcaec;
pub const NAME_ROOM: usize = 0x28;
pub const NAME_COUNT: usize = 0x17;

/// The characters in the save image, one's size, which of them are creatures; the bits of the people and spheres the
/// player knows by name, of the key items, and of the monsters seen and known.
const CHARACTERS: usize = 0x81b0;
const CHARACTER_SIZE: usize = 0x80;
const CREATURES: std::ops::RangeInclusive<usize> = 0xf..=0x16;
const NAMES_KNOWN: usize = 0x10c;
const KEY_ITEMS: usize = 0x8120;
const MONSTERS_SEEN: usize = 0x8020;
const MONSTERS_KNOWN: usize = 0x80a0;
/// The menus' text for what the player does not know.
const NOT_KNOWN: usize = 0x1033;
/// A blank as wide as a digit.
const BLANK: u8 = 0xfe;

/// A number (none is under 0) at least this many digits wide.
fn number(value: i32, digits: usize) -> Vec<u8> {
    let blank = |b: u8| if b == b' ' { BLANK } else { b };
    format!("{:>digits$}", value.max(0)).bytes().map(blank).collect()
}

/// The text of an entry of a table of four-byte entries, each starting with its text's offset.
fn entry(table: &[u8], i: usize) -> Option<Vec<u8>> {
    let o = table.get(i * 4..i * 4 + 2)?;
    let from = usize::from(u16::from_le_bytes([o[0], o[1]]));
    Some(table.get(from..)?.iter().copied().take_while(|&b| b != 0).collect())
}

impl Macros<'_> {
    /// The text a macro stands for; what is not known yet by its reason.
    pub fn text(&self, code: u8, argument: u8) -> Result<Vec<u8>, String> {
        let missing = || Err(format!("the text macro {{{code:02x}:{argument:02x}}}"));
        let i = usize::from(argument.wrapping_sub(0x30));
        // A section of the macro dictionary (its offsets by section at the file's start).
        let dictionary = |section: usize, i: usize| {
            let d = &self.tables.macros;
            let o = d
                .get(section * 4..section * 4 + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
            (o != 0).then(|| d.get(o..).and_then(|t| entry(t, i))).flatten()
        };
        let kernel = &self.tables.kernel;
        let name = |t: &Table, id: usize| t.name(id & 0xfff).unwrap_or_default().to_vec();
        match code {
            0x12 if argument < 0x50 => match self.slots.get(i) {
                Some((0xff, _)) | None => Ok(UNSET.to_vec()),
                Some(&(kind, value)) => self.value(kind, value),
            },
            0x12 if argument < 0xe0 => {
                let special = &self.tables.special;
                let i = usize::from(argument) - 0x50;
                let end = special.get(i * 4..i * 4 + 2) == Some(&[10, 0]);
                if end { Ok(NO_SPECIAL.to_vec()) } else { entry(special, i).map_or_else(missing, Ok) }
            }
            0x13 if i < NAME_COUNT => {
                let name = self.image.get(NAMES + i * NAME_ROOM..).unwrap_or_default();
                Ok(name.iter().copied().take(NAME_ROOM - 2).take_while(|&b| b != 0).collect())
            }
            0x19..=0x1b => dictionary(usize::from(code) - 0x13, i).map_or_else(missing, Ok),
            0x16 => Ok(name(&kernel.items, i)),
            0x17 => Ok(name(&kernel.accessories, i)),
            0x23 => Ok(name(&kernel.key_items, i)),
            0x1c | 0x1d => dictionary(9, i + usize::from(code - 0x1c) * 0xd0).map_or_else(missing, Ok),
            0x22 if self.name_known(i) => dictionary(15, i).map_or_else(missing, Ok),
            0x22 => Ok(name(&kernel.menu, NOT_KNOWN)),
            0x24 => dictionary(6, i + 0xcf).map_or_else(missing, Ok),
            0x1e | 0x1f => dictionary(11, i + usize::from(code - 0x1e) * 0xd0).map_or_else(missing, Ok),
            0x20 | 0x21 => dictionary(13, i + usize::from(code - 0x20) * 0xd0).map_or_else(missing, Ok),
            0x14 | 0x15 | 0x18 => Ok(Vec::new()),
            _ => missing(),
        }
    }

    /// What a placeholder shows of the value a script gave it.
    fn value(&self, kind: u8, value: i32) -> Result<Vec<u8>, String> {
        let kernel = &self.tables.kernel;
        let name = |t: &Table, id: i32| Ok(t.name((id & 0xfff) as usize).unwrap_or_default().to_vec());
        match kind {
            // (2 was to have a comma after every three digits; the original's test for it never holds.)
            1 | 2 => Ok(number(value, 0)),
            // (A dictionary's code: its values go on in the codes after it.)
            0x13..=0x23 => {
                let code = (value / 0xd0 + i32::from(kind)) as u8;
                self.text(code, (value % 0xd0 + 0x30) as u8)
            }
            0x2b..=0x32 => Ok(number(value, usize::from(kind) - 0x2a)),
            0x33 => name(&kernel.items, value),
            0x36 => name(&kernel.abilities, value),
            0x35 => match value >> 12 {
                0 => self.text(0x13, (value & 0xfff) as u8 + 0x30),
                1 => Ok(Vec::new()),
                2 => name(&kernel.items, value),
                7 => name(&kernel.key_items, value),
                8 => name(&kernel.abilities, value),
                9 => name(&kernel.accessories, value),
                _ => Err(format!("the name of a thing won, {value:#x}")),
            },
            // The creature of a kind that is with the party, by its name.
            0x38 => {
                let kind_of = |i: usize| {
                    let c = self.image.get(CHARACTERS + i * CHARACTER_SIZE..)?;
                    (*c.get(0x2c)? & 1 != 0)
                        .then(|| i32::from(u16::from_le_bytes([c[0x78], c[0x79]])) & 0xfff)
                };
                match CREATURES.into_iter().find(|&i| kind_of(i) == Some(value & 0xfff)) {
                    Some(i) => self.text(0x13, i as u8 + 0x30),
                    None => Ok(UNSET.to_vec()),
                }
            }
            0 => Err(format!("a text by its place in memory ({value:#x})")),
            _ => Ok(Vec::new()),
        }
    }

    fn bit(&self, at: usize, bit: usize) -> bool {
        self.image.get(at + bit / 8).is_some_and(|b| b & 1 << (bit % 8) != 0)
    }

    /// Whether a name of the dictionary's fifteenth section (people, spheres) is one the player knows.
    fn name_known(&self, i: usize) -> bool {
        match i {
            0..0x31 => self.bit(NAMES_KNOWN, i),
            // (The key items that tell of the others.)
            _ => {
                let item = if i > 0x3f { i + 0x6fc0 } else { i + 0x6ff3 } & 0xfff;
                item < 0x80 && self.bit(KEY_ITEMS, item)
            }
        }
    }

    /// A macro's text as it is drawn, with the colour it brings: a monster's name shows only once it was seen, in a
    /// colour of its own when it is known.
    pub fn drawn_text(&self, code: u8, argument: u8) -> (Vec<u8>, Option<u8>) {
        let text = || self.text(code, argument).unwrap_or_default();
        if !matches!(code, 0x1c | 0x1d) {
            return (text(), None);
        }
        let i = usize::from(argument.wrapping_sub(0x30)) + usize::from(code - 0x1c) * 0xd0;
        let marked = |at| i < 0x200 && self.bit(at, i);
        if marked(MONSTERS_KNOWN) {
            (text(), Some(0x50))
        } else if marked(MONSTERS_SEEN) {
            (text(), Some(0))
        } else {
            (self.tables.kernel.menu.name(NOT_KNOWN & 0xfff).unwrap_or_default().to_vec(), Some(1))
        }
    }

    fn text_at(&self, text: &[u8], i: usize) -> Vec<u8> {
        self.text(at(text, i), at(text, i + 1)).unwrap_or_default()
    }

    /// How many elements a macro's text shows.
    fn macro_count(&self, text: &[u8], i: usize) -> i32 {
        let t = self.text_at(text, i);
        let (mut i, mut n) = (0, 0);
        while at(&t, i) != 0 {
            if kind(t[i]) == Kind::Macro {
                n += self.macro_count(&t, i);
            }
            if t[i] > 0x25 || matches!(t[i], 4 | 6) {
                n += 1;
            }
            i = next(&t, i);
        }
        n
    }

    /// How many elements a text shows from `i` to the first byte of at most `last`.
    pub fn count(&self, text: &[u8], mut i: usize, last: u8) -> i32 {
        let mut n = 0;
        while at(text, i) > last {
            n += match kind(text[i]) {
                Kind::Control if text[i] == 9 && at(text, i + 1) >= 0xc0 => 1,
                Kind::Control | Kind::End => 0,
                Kind::Macro => self.macro_count(text, i),
                Kind::Icon | Kind::Glyph => 1,
            };
            i = next(text, i);
        }
        n
    }

    /// How wide and high the text of the macro at `i` is.
    pub fn macro_size(&self, text: &[u8], i: usize, size: Size) -> [f32; 2] {
        let t = self.text_at(text, i);
        let (mut i, mut w, mut h) = (0, 0.0f32, 0.0f32);
        while at(&t, i) != 0 {
            let argument = at(&t, i + 1);
            match kind(t[i]) {
                Kind::Macro => {
                    let [mw, mh] = self.macro_size(&t, i, size);
                    (w, h) = (w + mw, h.max(mh));
                }
                Kind::Icon => {
                    w += match argument {
                        0..=0x4f => icon_width(argument),
                        0x60..=0x86 => 9.7,
                        0x88 => 31.04,
                        0x89 | 0x8a => 14.55,
                        _ => 0.0,
                    };
                }
                _ if t[i] == 7 && (0xe0..0xf0).contains(&argument) => {
                    w = (f64::from(w) + f64::from(argument - 0xe0) * UNIT) as f32;
                }
                _ => {
                    w += advance(&self.tables.font, &t, i, size);
                    h = h.max(size.line());
                }
            }
            i = next(&t, i);
        }
        [w, h]
    }
}

/// How far a measure goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    LineEnd,
    PageEnd,
}

/// What a measure takes from its window: how large it writes, whether the text leans, and the width of the name before
/// its lines (places on a line are counted from its start).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setting {
    pub size: Size,
    pub slanted: bool,
    pub lead: i16,
}

/// The marks a measure is to find: the width of their page, and each one's argument and place.
#[derive(Debug, Clone, Default)]
pub struct MarkFinder {
    pub page_width: f32,
    pub found: Vec<(u8, [f32; 2])>,
}

/// Measures a text from `i`: its width, its height and where it stopped. The first line of a text without any line
/// end (`one_line`) loses its first element, as the original's does: what it measures and where it goes on are off by
/// that element.
pub fn measure(
    m: &Macros<'_>,
    text: &[u8],
    i: usize,
    setting: Setting,
    until: Until,
    one_line: bool,
) -> ([f32; 2], usize) {
    measure_and_find(m, text, i, setting, until, one_line, None)
}

/// [`measure`], and the marks on the way.
pub fn measure_and_find(
    m: &Macros<'_>,
    text: &[u8],
    mut i: usize,
    setting: Setting,
    until: Until,
    one_line: bool,
    mut marks: Option<&mut MarkFinder>,
) -> ([f32; 2], usize) {
    let (size, mut slanted) = (setting.size, setting.slanted);
    let (mut line, mut widest, mut line_height) = (0.0f32, 0.0f32, 0.0f32);
    let (mut height, mut total) = (0.0f32, [0.0f32; 2]);
    let mut go_on = true;
    let mut first = one_line;
    loop {
        if std::mem::take(&mut first) {
            go_on &= until != Until::LineEnd;
            height += line_height + 1.0;
            total[1] = total[1].max(height);
            if at(text, i) < LINE_END {
                height = 0.0;
            }
        }
        let byte = at(text, i);
        let mut step = 0.0;
        match kind(byte) {
            Kind::End => {
                widest = widest.max(std::mem::take(&mut line));
                if until == Until::PageEnd && byte == LINE_END && i > 0 && text[i - 1] == LINE_END {
                    line_height = size.line();
                }
                height += line_height + 1.0;
                match byte {
                    0 => go_on = false,
                    LINE_END => go_on &= until != Until::LineEnd,
                    _ => go_on &= until != Until::PageEnd,
                }
                total = [total[0].max(widest), total[1].max(height)];
                if byte < LINE_END {
                    height = 0.0;
                }
            }
            Kind::Control => {
                let argument = at(text, i + 1);
                match (byte, argument) {
                    (7, 0xe0..=0xef) => step = units(argument - 0xe0),
                    (7, 0x40..=0xbd) => {
                        let place = i32::from(setting.lead) + (i32::from(argument) - 0x40) * 4;
                        line = (f64::from(place) * UNIT) as f32;
                    }
                    // (In the middle or at the right end: only the marks' places need it.)
                    (7, 0x31 | 0x32) => {
                        if let Some(f) = &marks {
                            let rest = measure(m, text, i + 2, setting, Until::LineEnd, false).0[0];
                            let room = f64::from(f.page_width) - f64::from(rest);
                            let part = if argument == 0x31 { 0.5 } else { 1.0 };
                            line = (room * part + f64::from(setting.lead)) as f32;
                        }
                    }
                    (0x10, 0..0x50 | 0x57..) => {
                        if let Some(f) = &mut marks {
                            f.found.push((argument, [line, height]));
                        }
                    }
                    (0xe, 0x40) => slanted = true,
                    (0xe, 0x41) => step = if std::mem::take(&mut slanted) && line > 0.0 { 2.0 } else { 0.0 },
                    _ => {}
                }
            }
            Kind::Macro => {
                let [w, h] = m.macro_size(text, i, size);
                (step, line_height) = (w, line_height.max(h));
            }
            Kind::Icon => {
                step = icon_advance(at(text, i + 1));
                if line_height < 20.0 {
                    line_height = 15.6;
                }
            }
            Kind::Glyph => {
                if byte != 5 {
                    (step, line_height) =
                        (advance(&m.tables.font, text, i, size), line_height.max(size.line()));
                }
            }
        }
        line += step;
        i = next(text, i);
        if !go_on {
            return ([total[0], total[1] - 1.0], i);
        }
    }
}

/// A message as it comes to its window: its text, and what its opening finds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Examined {
    pub text: Vec<u8>,
    pub size: [f32; 2],
    pub pages: i16,
    /// The message has next to nothing in it: the window says so instead, in the middle of the screen.
    pub empty: bool,
}

/// Whether a text's last page has no line end at all.
fn has_one_line(text: &[u8]) -> bool {
    let (mut i, mut lines) = (0, 0);
    loop {
        match at(text, i) {
            LINE_END => lines += 1,
            0..LINE_END if lines == 0 => return true,
            0 => return false,
            1 | 2 => lines = 0,
            _ => {}
        }
        i = next(text, i);
    }
}

/// Measures the whole message: its widest page (the speaker's name before it when names are shown) and its highest.
pub fn examine(m: &Macros<'_>, text: &[u8], size: Size, slanted: bool, names: bool) -> Examined {
    let mut one_line = has_one_line(text);
    if one_line && text.len() < 3 {
        // (It has no text flags any more.)
        return Examined {
            text: EMPTY_TEXT.to_vec(),
            size: m.macro_size(&EMPTY_TEXT, 0, Size::of(false, 0)),
            pages: 1,
            empty: true,
        };
    }
    let setting = Setting { size, slanted, lead: 0 };
    let (mut whole, mut lead, mut i) = ([0.0f32; 2], 0.0, 0);
    while at(text, i) != 0 {
        let ([mut name, _], after) = measure(m, text, i, setting, Until::LineEnd, one_line);
        if name > 0.0 {
            name += m.macro_size(&SEPARATOR, 0, size)[0];
        }
        if names {
            lead = name;
        }
        let ([w, h], end) = measure(m, text, after, setting, Until::PageEnd, one_line);
        whole = [whole[0].max(w + lead), whole[1].max(h)];
        i = end;
        one_line = false;
    }
    Examined { text: text.to_vec(), size: whole, pages: pages(text), empty: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_have_their_lengths() {
        // A character, a line end, a control code, a dash that goes on, a code of three bytes and one of two.
        let text = [0x50, 3, 9, 0x30, DASH, DASH, 4, 0x20, 0x31, 4, 0x31, 0x60, 0];
        let mut at_each = vec![0];
        while at(&text, *at_each.last().unwrap()) != 0 {
            at_each.push(next(&text, *at_each.last().unwrap()));
        }
        assert_eq!(at_each, [0, 1, 2, 4, 6, 9, 11, 12]);
        assert_eq!(next(&text, 12), 12, "the end stays");
    }

    #[test]
    fn pages_end_at_1_and_2() {
        let text = [0x50, 3, 0x51, 1, 0x52, 2, 0x53, 0];
        assert_eq!((pages(&text), page_end(&text, 0), page_end(&text, 4)), (3, 3, 5));
        assert!(!has_one_line(&[0x50, 3, 0x51, 0]) && has_one_line(&[0x50, 0]));
    }
}
