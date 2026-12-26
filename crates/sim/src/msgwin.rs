//! Message windows on the 2D layer: text measured and placed as the PS2 text module does, the window frame,
//! the text with its shadow, and the choice cursor, drawn into a [`Canvas`].
//!
//! Text metrics snap to the font screen: graphicFontGetScreenWH (640db0) is a constant 1920 × 1080, whatever the
//! window, so the measures (8b9330 and its caches 18716a8–b8), the glyph steps, frame type 1's widescreen scale and
//! the safe area (TOSwapRenewMessage) are those of a 1920 × 1080 screen ([`Metrics::font_screen`]).

use aerugo_formats::ftc::{self, Ftc};

use crate::ui2d::{Canvas, Corner, Image, hd_to_ps2_x, hd_to_ps2_y};

/// Frame insets (left, top, right, bottom) by frame type (the script's window type, native 0066).
const INSETS: [[i32; 4]; 8] = [
    [20, 10, 20, 10],
    [32, 12, 32, 12],
    [16, 8, 16, 8],
    [0, 0, 0, 0],
    [16, 8, 16, 8],
    [16, 8, 16, 8],
    [16, 8, 16, 8],
    [16, 8, 16, 8],
];

/// Text colours (font tint bottom/top, shadow tint bottom/top; 0xRRGGBBAA) by colour index.
const FONT_TINT: [(u32, u32); 8] = [
    (0x9d9d_9dff, 0xffff_ffff),
    (0x6666_66ff, 0x8c8c_8cff),
    (0xff7e_00ff, 0xffd8_00ff),
    (0x9d14_0dff, 0xff43_24ff),
    (0x9d9d_9dff, 0xffff_ffff),
    (0x0000_00ff, 0x3333_33ff),
    (0xdc3d_b1ff, 0xff8b_e0ff),
    (0x00c1_d8ff, 0x39ec_f7ff),
];
const SHADOW_TINT: [(u32, u32); 8] = [
    (0x1a1a_1aff, 0x1a1a_1aff),
    (0x1a1a_1aff, 0x1a1a_1aff),
    (0xcccc_ccff, 0xcccc_ccff),
    (0x0041_0fff, 0xf200_00ff),
    (0x162b_79ff, 0x162b_79ff),
    (0x3908_08ff, 0x3908_08ff),
    (0x2108_7dff, 0x2108_7dff),
    (0x0071_88ff, 0x0071_88ff),
];

/// The page set (shadow pages or not) and tint of colour `index` for a font (`shadow` false) or shadow pass.
pub(crate) fn tint(index: u8, shadow: bool) -> (bool, (u32, u32)) {
    let wrapped = usize::from(index & 7);
    if shadow || index > 7 { (true, SHADOW_TINT[wrapped]) } else { (false, FONT_TINT[wrapped]) }
}

/// Line height of the text layout.
const LINE: f32 = 16.0;
/// Glyph scale of ordinary windows (text types other than 1 and 3).
const GLYPH_SCALE: f32 = 0.78;

/// Text metrics for one output size.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Render pixels per PS2 unit across and down.
    k: f32,
    ky: f32,
    /// Space after every glyph.
    pub(crate) spacing: f32,
    /// Glyph rows sit this far below the pen (1 for the Western languages).
    pub(crate) y_offset: f32,
    /// The screen size the layout is made for.
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Windows may stand past the screen's left and right edges (8af850: in events 0x5e and 0x12e while magic 0x281,
    /// the Jecht Shot's effect, is loaded: its words go out to the marks at the sides of the wide screen).
    pub past_sides: bool,
    /// Frame type 1's texts are not fitted to the wide screen ([1327100], [133c948], [1340824]: [`event_keeps_texts`], a
    /// battle, the main menu).
    pub texts_kept: bool,
}

impl Metrics {
    /// The font screen's metrics (graphicFontGetScreenWH: 1920 × 1080).
    pub fn font_screen() -> Metrics {
        Metrics::new(1920, 1080)
    }

    /// Metrics for a `width` × `height` output, for the Western languages.
    pub fn new(width: u32, height: u32) -> Metrics {
        let k = (width as f32) * (1.0 / 512.0);
        let ky = height as f32 / 416.0;
        let spacing = round(k * 0.7) / k;
        Metrics {
            k,
            ky,
            spacing,
            y_offset: 1.0,
            width: width as f32,
            height: height as f32,
            past_sides: false,
            texts_kept: false,
        }
    }

    /// The pen snapped to whole render pixels.
    pub(crate) fn snap(&self, x: f32) -> f32 {
        round(x * self.k) / self.k
    }

    /// How far a glyph of `width` texels moves the pen.
    pub(crate) fn advance(&self, width: f32, scale: f32) -> f32 {
        round(width * scale * self.ky) / self.k + self.spacing
    }

    /// Frame type 1 windows are laid out for the PS2's 4:3 screen and drawn into the widescreen: their measured
    /// advances grow by the screen's aspect over the PS2 frame's, and their text starts at a mapped x.
    pub(crate) fn widescreen_scale(&self) -> f32 {
        if self.texts_kept {
            return 1.0;
        }
        (self.width / self.height) / 1.230_769_3
    }

    fn widescreen_x(&self, x: f32) -> f32 {
        if self.texts_kept {
            return x;
        }
        let fit = self.height / 416.0;
        (self.width - fit * 512.0) / (self.k + self.k) + x * (fit / self.k)
    }
}

/// How a window's text is laid out, from its flags (native 009D): the text type (low nibble; 2 and 3 are the
/// dialogue layouts) and the size type (0x2000, with 0x8000: 1 or 3 draw glyphs full size with an outline), and
/// the full sizes' scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextKind {
    pub text_type: u16,
    pub size_type: u16,
    /// [c5d784]: the glyph scale of size types 1 and 3 (the measure 8b9330, the draws 8fc870 / 8fce90) and their
    /// dialogue line step (8dee00: 16 × it). The event's load sets it (873105): 0.9 when the event's name has
    /// "bltz" in it, else 1 ([`event_text_scale`]); the movie subtitles' draw sets 0.8 (6dac50), not ported.
    pub full_scale: f32,
}

/// [1327100] as the event's load sets it (873063): a Blitzball match, the airship's second hall and the events 17, 5d
/// and 123 keep their dialogue texts where the PS2 has them on its own 512 units, stretched with the screen.
pub fn event_keeps_texts(event_name: &str, event: u16) -> bool {
    event_name.contains("bltz") || event_name.contains("hiku2") || matches!(event, 0x17 | 0x5d | 0x123)
}

/// [c5d784] as the event's load sets it (873105, strstr of the event's name).
pub fn event_text_scale(event_name: &str) -> f32 {
    if event_name.contains("bltz") { f32::from_bits(0x3f66_6666) } else { 1.0 }
}

impl TextKind {
    pub fn from_flags(flags: u16) -> TextKind {
        let text_type = flags & 0xf;
        let wide = if flags & 0x8000 != 0 { 3 } else { 1 };
        let size_type = if text_type == 3 || flags & 0x2000 != 0 { wide } else { 0 };
        TextKind { text_type, size_type, full_scale: 1.0 }
    }

    /// The same with the event's full-size scale.
    pub fn with_full_scale(self, full_scale: f32) -> TextKind {
        TextKind { full_scale, ..self }
    }

    fn full_size(self) -> bool {
        matches!(self.size_type, 1 | 3)
    }

    pub(crate) fn scale(self) -> f32 {
        if self.full_size() { self.full_scale } else { GLYPH_SCALE }
    }

    /// Line advance: 16 (the dialogue layouts at the full sizes: 16 × the full-size scale), or 12.48 in the
    /// dialogue layouts at the small size.
    fn line(self) -> f32 {
        match (self.text_type >= 2, self.full_size()) {
            (true, true) => LINE * self.full_scale,
            (true, false) => 12.48,
            _ => LINE,
        }
    }
}

/// trunc(v + 0.5), as the original converts to whole pixels.
fn round(v: f32) -> f32 {
    (f64::from(v) + 0.5).trunc() as f32
}

/// A glyph of the base font: its index in the font, and how many bytes it took.
pub(crate) fn glyph(bytes: &[u8]) -> Option<(u32, usize)> {
    match *bytes.first()? {
        b @ 0x2c..=0x2f => {
            Some((u32::from(b - 0x2b) * 0xd0 + u32::from(bytes.get(1)?.checked_sub(0x30)?), 2))
        }
        b @ 0x30.. => Some((u32::from(b - 0x30), 1)),
        _ => None,
    }
}

/// Bytes a text element takes (control codes and macros two, page-prefixed glyphs two, others one).
pub(crate) fn step(bytes: &[u8]) -> usize {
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

/// An Al Bhed text's letters (a text whose flags carry 0x4000: its +0x10): 906780 swaps each letter not yet known
/// for its Al Bhed one, from the albheddic table (new_<lang>pc/menu/albheddic.bin, read to 18763e8: four bytes a
/// letter, +1 the Al Bhed letter, +2 the letter's bit in the known word), the known word being the save's primers
/// (+0x3d10; [18763e0], which can force none or all, is set only by the remaster's debug tweak screen).
#[derive(Debug, Clone, Copy)]
pub struct AlBhed<'a> {
    pub table: &'a [u8],
    pub known: u32,
    /// The remaster's language type (0 Japanese: its own letter range; 9 and 10 Korean / Chinese).
    pub language_type: Option<u32>,
    /// Where the bytes hold a macro's text (start..end): macros are drawn and measured as they are
    /// (TODrawChangeMacro2, 8b6a30), in colour 0x56.
    pub macros: &'a [std::ops::Range<usize>],
}

/// What 906780 made of a glyph: not a letter (0), a letter shown in Al Bhed (1), a known letter (2; also anything
/// once all 26 are known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlBhedGlyph {
    Other,
    Translated,
    Known,
}

impl AlBhed<'_> {
    /// Whether byte `at` is in a macro's text.
    fn in_macro(&self, at: usize) -> bool {
        self.macros.iter().any(|r| r.contains(&at))
    }

    /// 906780 on the glyph at `bytes`: the bytes to draw and what it was. The draws give 0x60 to Other and
    /// Translated, 0x56 to Known.
    pub fn glyph(&self, bytes: &[u8]) -> (Vec<u8>, AlBhedGlyph) {
        let b = bytes.first().copied().unwrap_or(0);
        let end = if self.known == 0x3ff_ffff { AlBhedGlyph::Known } else { AlBhedGlyph::Other };
        let letter = |k: usize| match (self.table.get(4 * k + 1), self.table.get(4 * k + 2)) {
            (Some(&sub), Some(&bit)) if self.known & (1 << (bit & 31)) == 0 => {
                (vec![sub], AlBhedGlyph::Translated)
            }
            _ => (vec![b], AlBhedGlyph::Known),
        };
        match self.language_type.unwrap_or(0) {
            0 => {
                if b > 0xae {
                    return (vec![b], AlBhedGlyph::Other);
                }
                if (0x5f..0xaf).contains(&b) {
                    return letter(usize::from(b - 0x5f));
                }
                let out = if b < 0x30 { vec![b, bytes.get(1).copied().unwrap_or(0)] } else { vec![b] };
                (out, end)
            }
            9 | 10 => {
                static KR: std::sync::Once = std::sync::Once::new();
                KR.call_once(|| {
                    log::error!("GAP: Korean / Chinese Al Bhed letters (906780's two-byte path, 9066f0) are not ported")
                });
                (bytes[..step(bytes).max(1).min(bytes.len())].to_vec(), AlBhedGlyph::Other)
            }
            _ => {
                if (0x50..0x6a).contains(&b) || (0x70..0x8a).contains(&b) {
                    return letter(usize::from(b - 0x50));
                }
                (vec![b], end)
            }
        }
    }
}

/// Where a text's macros' texts and its number entries' digits lie in its bytes: the measures go through them on
/// their own.
#[derive(Debug, Clone, Copy, Default)]
pub struct Places<'a> {
    pub macros: &'a [std::ops::Range<usize>],
    pub numbers: &'a [std::ops::Range<usize>],
}

impl Places<'_> {
    const NONE: Places<'static> = Places { macros: &[], numbers: &[] };
}

/// 8b6a30: a macro's text measured: its glyphs and {07:e1–ef} steps.
fn macro_width(bytes: &[u8], font: &Ftc, m: &Metrics, kind: TextKind, wide: f32) -> f32 {
    let (mut w, mut i) = (0.0, 0);
    while i < bytes.len() {
        w += match (bytes[i], bytes.get(i + 1)) {
            (0x07, Some(&p @ 0xe1..0xf0)) => f32::from(p - 0xe0),
            _ => glyph(&bytes[i..])
                .map_or(0.0, |(index, _)| m.advance(font.width(index).unwrap_or(0.0), kind.scale()) * wide),
        };
        i += step(&bytes[i..]).max(1);
    }
    w
}

/// _TOGetMessageWH (8b9650) over `bytes` (their end reads as the text's end): the widest line, the height (16 a
/// line, the tallest page, plus 2) and the offset past where it stopped. `stop` is the flags' low nibble: 0 runs
/// to the end, 3 stops past the first line break (03), any other stops at the first page break. Size type 3 lines
/// are 5 wider once they have something ({0e:40} turns that on, {0e:41} adds the 5 and turns it off); a button
/// is its width and 1 (1.5 at the full sizes). `wide`: frame type 1's glyph scale (the WH sets DAT_018663ec for
/// such windows and clears it when it returns). `places` (its texts from the offset on): a macro's text is measured on
/// its own, and a number's digits by a WH of their own (its line's 5 with it), after which the rest goes without the
/// wide scale.
#[allow(clippy::too_many_arguments)]
fn message_wh(
    bytes: &[u8],
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    wide: f32,
    stop: u16,
    al_bhed: Option<(&AlBhed<'_>, usize)>,
    places: (Places<'_>, usize),
) -> (f32, i32, usize) {
    let (all, mut wide) = (wide, wide);
    let mut wider = kind.size_type == 3;
    let (mut widest, mut line, mut tallest, mut height) = (0f32, 0f32, 0i32, LINE as i32);
    let mut i = 0;
    loop {
        let b = bytes.get(i).copied().unwrap_or(0);
        let here = |list: &[std::ops::Range<usize>]| {
            let r = list.iter().find(|r| r.start == places.1 + i && !r.is_empty())?;
            Some((r.end - places.1).min(bytes.len()))
        };
        if let Some(end) = here(places.0.numbers) {
            line += message_wh(&bytes[i..end], font, m, kind, all, 0, None, (Places::NONE, 0)).0;
            wide = 1.0;
            i = end;
            continue;
        }
        if let Some(end) = here(places.0.macros).filter(|&end| bytes[i..end].iter().all(|&b| b > 3)) {
            line += macro_width(&bytes[i..end], font, m, kind, wide);
            i = end;
            continue;
        }
        match b {
            0..=3 => {
                if wider && line > 0.0 {
                    line += 5.0;
                }
                widest = widest.max(line);
                line = 0.0;
                let done = match b {
                    0 => {
                        tallest = tallest.max(height);
                        true
                    }
                    1 | 2 => {
                        tallest = tallest.max(height);
                        height = LINE as i32;
                        stop != 0
                    }
                    _ => {
                        height += LINE as i32;
                        let past = stop == 3 && tallest < height;
                        if past {
                            tallest = height;
                        }
                        past
                    }
                };
                if done {
                    let next = if b == 0 { i } else { i + 1 };
                    return (widest, tallest + 2, next.min(bytes.len()));
                }
            }
            0x07 => match bytes.get(i + 1) {
                Some(&p @ 0x40..0xc0) => line = f32::from(p) * 4.0 - 256.0,
                Some(&p @ 0xe1..0xf0) => line += f32::from(p - 0xe0),
                _ => {}
            },
            0x0e => match bytes.get(i + 1) {
                Some(0x40) => wider = true,
                Some(0x41) if wider && line > 0.0 => {
                    line += 5.0;
                    wider = false;
                }
                _ => {}
            },
            0x0b => line += button_advance(bytes.get(i + 1)) + if kind.full_size() { 0.5 } else { 0.0 },
            _ => {
                // An Al Bhed text is measured by the letters it shows (not its macros').
                let shown = match al_bhed {
                    Some((ab, origin)) if !ab.in_macro(origin + i) => Some(ab.glyph(&bytes[i..]).0),
                    _ => None,
                };
                if let Some((index, _)) = glyph(shown.as_deref().unwrap_or(&bytes[i..])) {
                    line += m.advance(font.width(index).unwrap_or(0.0), kind.scale()) * wide;
                }
            }
        }
        i += step(&bytes[i..]).max(1);
    }
}

/// _TOGetMessageWH(window, text, &w, &h, 0, 0) as the battle's draws call it (size type 0, no stop; the wide
/// scale off: DAT_018663ec is cleared while the battle menu draws, [133c948]): the widest line.
pub(crate) fn plain_width(bytes: &[u8], font: &Ftc, m: &Metrics) -> f32 {
    let kind = TextKind { text_type: 0, size_type: 0, full_scale: 1.0 };
    message_wh(bytes, font, m, kind, 1.0, 0, None, (Places::NONE, 0)).0
}

/// Frame type 1's glyph scale in the measures.
fn wide_of(m: &Metrics, frame_type: usize) -> f32 {
    if frame_type == 1 { m.widescreen_scale() } else { 1.0 }
}

/// The text's size (8de210, the text types 0 and 1): the widest line of the whole text (whole units) and its
/// tallest page.
pub fn measure(
    bytes: &[u8],
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    frame_type: usize,
    al_bhed: Option<&AlBhed<'_>>,
    places: Places<'_>,
) -> (i32, i32) {
    let (w, h, _) =
        message_wh(bytes, font, m, kind, wide_of(m, frame_type), 0, al_bhed.map(|a| (a, 0)), (places, 0));
    (w as i32, h)
}

/// A page's size (8de370): its widest line and its height.
pub fn measure_page(
    bytes: &[u8],
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    frame_type: usize,
    al_bhed: Option<&AlBhed<'_>>,
    places: Places<'_>,
) -> (i32, i32) {
    let (w, h, _) =
        message_wh(bytes, font, m, kind, wide_of(m, frame_type), 1, al_bhed.map(|a| (a, 0)), (places, 0));
    (w as i32, h)
}

/// The dialogue layouts' speaker line (text types 2 and 3, the handlers 8de250 / 8de5d0 / 8dee00): each page's
/// first line is the speaker's name, drawn before the page's first line of text with a separator, or left out.
#[derive(Debug, Clone, Copy)]
pub struct Dialogue<'a> {
    /// The name shows (the text's +0x22, TOSetMessageAuto: the settings' names option, or the Japanese
    /// versions' per-message switch).
    pub names: bool,
    /// The separator ({12:50}: spcodedic.bin's first entry; ":" — the game reads jppc's copy in every language
    /// but Korean and Chinese).
    pub separator: &'a [u8],
    /// The remaster's language type: a space before the separator in type 2 (French), after it in types 1–5
    /// (8df4f0).
    pub language_type: Option<u32>,
    /// The event (0xd4 and 0x15b have their own line steps and macro places).
    pub event: u16,
    /// The page's macros (their places in the page's bytes) when they are placed by line: events 0xd4 / 0x15b's
    /// windows at (−0x1e, 0xb4) / (−200, 0xb4) ([`blitz_macro_places`]).
    pub macro_places: Option<&'a [std::ops::Range<usize>]>,
}

/// Whether a dialogue window's macros are placed by line (8dee00 case 3): event 0x15b's window at (−200, 0xb4),
/// event 0xd4's at (−0x1e, 0xb4).
pub fn blitz_macro_places(event: u16, x: i32, y: i32) -> bool {
    match event {
        0x15b => (x, y) == (-200, 0xb4),
        0xd4 => (x, y) == (-0x1e, 0xb4),
        _ => false,
    }
}

/// graphicUiRemapX2 / Y2 (6447e0 / 644820): a 1920 × 1080 place on the 512 × 416 screen (in the x87's width).
fn remap_x2(v: f32) -> f64 {
    f64::from(v) * 512.0 / 1920.0
}

fn remap_y2(v: f32) -> f64 {
    f64::from(v) * 416.0 / 1080.0
}

/// 8dee00 case 3 in those windows: before a macro on line `line` (0 the speaker's) the pen moves (and stays moved
/// for what follows): up 5 on line 1, down 10 and right 45 on line 7, down 3 and right 45 on line 8, down 3 on the
/// others; then left 20. On lines 2 and 7 a macro left of x 760 (of 1920) is put right of a column, or centred on
/// one when narrower than it (`width` its text's, 8b6a30), and goes down a row; one past 760 goes up a row.
fn blitz_macro_place(x: &mut f32, y: &mut f32, line: usize, width: f32) {
    match line {
        1 => *y -= 5.0,
        7 => {
            *y += 10.0;
            *x += 45.0;
        }
        8 => {
            *y += 3.0;
            *x += 45.0;
        }
        _ => *y += 3.0,
    }
    *x -= 20.0;
    if line != 2 && line != 7 {
        return;
    }
    let (column, right, centre, row) =
        if line == 2 { (120.0, 412.0, 292.0, 60.0) } else { (108.0, 540.0, 432.0, 50.0) };
    if remap_x2(760.0) <= f64::from(*x) {
        *y = (f64::from(*y) - remap_y2(row)) as f32;
        return;
    }
    let w = f64::from(width);
    *x = if remap_x2(column) <= w { remap_x2(right) - w } else { remap_x2(centre) - w * 0.5 } as f32;
    *y = (remap_y2(row) + f64::from(*y)) as f32;
}

impl Dialogue<'_> {
    /// 8df4f0: the space (glyph 0x3a's width, 8dfe20, whole units) before (`after` false) or after the
    /// separator, or 0.
    fn gap(&self, after: bool, font: &Ftc, m: &Metrics, kind: TextKind) -> f32 {
        let t = self.language_type.unwrap_or(0);
        let on = if after { (1..=5).contains(&t) } else { t == 2 };
        if !on {
            return 0.0;
        }
        let index = glyph(&[0x3a]).map_or(0, |g| g.0);
        m.advance(font.width(index).unwrap_or(0.0), kind.scale()).trunc()
    }

    /// 8b6a30 over the separator: its glyphs and {07:e1-ef} steps (measured outside the WH: unscaled).
    fn separator_width(&self, font: &Ftc, m: &Metrics, kind: TextKind) -> f32 {
        let (mut w, mut i) = (0.0, 0);
        while let Some(&b) = self.separator.get(i) {
            if b == 0 {
                break;
            }
            match (b, self.separator.get(i + 1)) {
                (0x07, Some(&p @ 0xe1..0xf0)) => w += f32::from(p - 0xe0),
                _ => {
                    if let Some((index, _)) = glyph(&self.separator[i..]) {
                        w += m.advance(font.width(index).unwrap_or(0.0), kind.scale());
                    }
                }
            }
            i += step(&self.separator[i..]).max(1);
        }
        w
    }
}

/// The dialogue text's size (8de250): by pairs of lines from the start, the first measured as a name (with the
/// separator after it while names show, whole units) and the second as text; the widest pair (whole units) and the
/// tallest text line.
pub fn measure_dialogue(
    bytes: &[u8],
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    frame_type: usize,
    d: &Dialogue<'_>,
    al_bhed: Option<&AlBhed<'_>>,
    places: Places<'_>,
) -> (i32, i32) {
    let wide = wide_of(m, frame_type);
    let (mut w, mut h, mut at) = (0i32, 0i32, 0usize);
    loop {
        let (name, _, next) =
            message_wh(&bytes[at..], font, m, kind, wide, 3, al_bhed.map(|a| (a, at)), (places, at));
        at += next;
        let lead = if d.names {
            (if name > 0.0 { name + d.separator_width(font, m, kind) } else { name }) as i32
        } else {
            0
        };
        let (text, text_h, next) =
            message_wh(&bytes[at..], font, m, kind, wide, 3, al_bhed.map(|a| (a, at)), (places, at));
        at += next;
        let sum = f64::from(text) + f64::from(lead);
        if f64::from(w) < sum {
            w = sum as i32;
        }
        h = h.max(text_h);
        if bytes.get(at).is_none_or(|&b| b == 0) {
            return (w, h);
        }
    }
}

/// A dialogue page's size (8de5d0): its name line (with the separator while names show) and its first line of
/// text side by side (the text whole units first), and that line's height.
pub fn measure_dialogue_page(
    bytes: &[u8],
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    frame_type: usize,
    d: &Dialogue<'_>,
    al_bhed: Option<&AlBhed<'_>>,
    places: Places<'_>,
) -> (i32, i32) {
    let wide = wide_of(m, frame_type);
    let (name, _, next) = message_wh(bytes, font, m, kind, wide, 3, al_bhed.map(|a| (a, 0)), (places, 0));
    let (text, h, _) =
        message_wh(&bytes[next..], font, m, kind, wide, 3, al_bhed.map(|a| (a, next)), (places, next));
    if !d.names {
        return (text as i32, h);
    }
    let lead = if name > 0.0 { name + d.separator_width(font, m, kind) } else { name };
    (((text as i32) as f32 + lead) as i32, h)
}

/// The scale message windows draw their buttons at (TOSetDrawInfo: 0.65).
const BUTTON_SCALE: f32 = 0.65;

/// How far a button moves the pen in a message window (_TOGetMessageWH / TOSetDrawInfo: its width and 1).
fn button_advance(code: Option<&u8>) -> f32 {
    code.and_then(|&c| crate::button_icons::advance(c, BUTTON_SCALE)).map_or(0.0, |a| a + 1.0)
}

/// 8b80b0's count over `bytes` (macros already their texts): glyphs, buttons and {09:c0+} waits one each.
fn line_count(bytes: &[u8]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < bytes.len() {
        match bytes[i] {
            0x0b => n += 1,
            0x09 if bytes.get(i + 1).is_some_and(|&a| a > 0xbf) => n += 1,
            _ if glyph(&bytes[i..]).is_some() => n += 1,
            _ => {}
        }
        i += step(&bytes[i..]).max(1);
    }
    n
}

/// The width of the text from `bytes` to the end of its line (how centred and right-aligned lines are placed).
fn line_width(bytes: &[u8], font: &Ftc, m: &Metrics, kind: TextKind, wide: f32) -> f32 {
    let end = bytes.iter().position(|&b| b <= 3).unwrap_or(bytes.len());
    let mut width = 0.0;
    let mut i = 0;
    while i < end {
        match bytes[i] {
            0x07 => match bytes.get(i + 1) {
                Some(&p @ 0x40..0xc0) => width = f32::from(p) * 4.0 - 256.0,
                Some(&p @ 0xe1..0xf0) => width += f32::from(p - 0xe0),
                _ => {}
            },
            0x0b => width += button_advance(bytes.get(i + 1)),
            _ => {
                if let Some((index, _)) = glyph(&bytes[i..]) {
                    width += m.advance(font.width(index).unwrap_or(0.0), kind.scale()) * wide;
                }
            }
        }
        i += step(&bytes[i..]).max(1);
    }
    width
}

/// Where a window sits: its frame and text rectangles (x, y, width, height in PS2 units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub frame: [f32; 4],
    pub text: [f32; 4],
}

/// Place a window whose text measures `text_w` × `text_h` at the script's position: `align` 1 bottom, 2 right,
/// 3 bottom right, 4 centre, else top left; kept on the 512 × 416 screen. The text rectangle is the text's own
/// (a page as big as the whole text: [`place_page`]).
pub fn place(
    m: &Metrics,
    frame_type: usize,
    align: i32,
    x: i32,
    y: i32,
    text_w: i32,
    text_h: i32,
) -> Placement {
    place_page(m, frame_type, align, x, y, (text_w, text_h), (text_w, text_h))
}

/// Place a window (see [`place`]) by the whole text's size, and its current page's text rectangle in it (8de370 /
/// 8de5d0 → 8b8d10): the page's size, centred in the text's with the halves rounded toward zero; frame type 1 maps
/// its x into the widescreen (8b8430).
pub fn place_page(
    m: &Metrics,
    frame_type: usize,
    align: i32,
    x: i32,
    y: i32,
    (text_w, text_h): (i32, i32),
    (page_w, page_h): (i32, i32),
) -> Placement {
    let [l, t, r, b] = INSETS[frame_type.min(7)];
    let mut w = text_w + l + r;
    let h = (text_h + t + b).clamp(4, 416);
    let (mut x, mut y) = (x, y);
    match align {
        1 => y -= h,
        2 => x -= w,
        3 => {
            x -= w;
            y -= h;
        }
        4 => {
            x -= w / 2;
            y -= h / 2;
        }
        _ => {}
    }
    w = w.min(512);
    if !m.past_sides {
        x = x.clamp(0, 512 - w);
    }
    y = y.min(412 - h).max(4);
    // On screens 720 tall and more the window also stays inside a safe area (TOSwapRenewMessage 8afbb0; frame
    // type 1 measures it from its text, the others from the frame). Frame type 1's horizontal check is in screen
    // pixels: [`safe_x_type1`].
    if m.height >= 720.0 {
        let (ins_l, ins_t) = if frame_type == 1 { (l, t) } else { (0, 0) };
        if ((y + ins_t) as f32) < 31.199_995 {
            y = (31.199_995 - ins_t as f32) as i32;
        } else if ((y + h - ins_t) as f32) > 384.800_02 {
            y = (384.800_02 - h as f32 + ins_t as f32) as i32;
        }
        if frame_type == 1 {
            x = safe_x_type1(m.width, m.height, x, w, ins_l);
        } else {
            if ((x + ins_l) as f32) < 38.399_994 {
                x = (38.399_994 - ins_l as f32) as i32;
            } else if ((x + w - ins_l) as f32) > 473.6 {
                x = (473.6 - w as f32 + ins_l as f32) as i32;
            }
        }
    }
    let (fx, fy, fw, fh) = (x as f32, y as f32, w as f32, h as f32);
    let text_x = (((text_w - page_w) / 2) as f32 + fx + l as f32).trunc();
    let text_y = (((text_h - page_h) / 2) as f32 + fy + t as f32).trunc();
    let text_x = if frame_type == 1 { m.widescreen_x(text_x) } else { text_x };
    Placement { frame: [fx, fy, fw, fh], text: [text_x, text_y, page_w as f32, page_h as f32] }
}

/// TOSwapRenewMessage (8afbb0), frame type 1: the text's edges in screen pixels (the 512 × 416 picture fitted to
/// the height, centred) stay within 7.5% of the width of each side; a text past one is set 10 units inside it.
/// The x87 sums run wide; the scale and the side offset are stored as floats.
fn safe_x_type1(width: f32, height: f32, x: i32, w: i32, inset: i32) -> i32 {
    let (sw, sh) = (width as f64, height as f64);
    let scale = (sh / 416.0) as f32 as f64;
    let side = (sw * (1.0 - 1.230_769_276_618_957_5 / (sw / sh)) * 0.5) as f32 as f64;
    let left = sw * 0.149_999_976_158_142_1 * 0.5;
    if ((x + inset) as f32 as f64) * scale + side - 1.0 < left {
        return ((left - side) / scale - inset as f64 + 10.0) as i32;
    }
    let right = sw * 1.850_000_023_841_858 * 0.5;
    if ((x + w - inset) as f32 as f64) * scale + side + 1.0 > right {
        return ((right - side) / scale - w as f64 + inset as f64 - 10.0) as i32;
    }
    x
}

/// The event of the title.
pub const TITLE_EVENT: u16 = 0x17;

/// The title's New Game / Load choice: the words are part of the title picture and the window's own text is only
/// spaces, so the original places this one window apart (its event, and the script's position).
pub fn is_title_choice(event: u16, x: i32, y: i32) -> bool {
    event == TITLE_EVENT && (x, y) == (455, 199)
}

/// The title choice's text goes to a fixed place, a unit above the window's (`spanish`: further left, its words are
/// longer).
pub fn place_title_choice(p: &mut Placement, spanish: bool) {
    p.text[0] = if spanish { 340.0 } else { 352.0 };
    p.text[1] -= 1.0;
}

/// How much further down each choice of the title stands than its line.
const TITLE_CHOICE_STEP: f32 = 21.5;

/// A marker's record (+0x3c / +0x3e + 8k), in whole units: x from the text's left, y its line's bottom (16 a line,
/// whatever the text's line step).
pub type Record = (i16, i16);

/// 8b65e0: a button's width in the layout: by its code, and twice the full-size scale, whole units.
fn layout_button(code: u8, full_scale: f32) -> f32 {
    let w = match code {
        0x30..=0x33 => 18.0,
        0x34..=0x37 => 20.0,
        0x38 | 0x39 => 42.0,
        0x40..=0x4f => 14.0,
        0x60 => 55.0,
        _ => 0.0,
    };
    (w + f64::from(full_scale) * 2.0).trunc() as f32
}

/// 8b9a60 (and 8b8880 for a number): the records of a page whose text is `width` wide, in the window's text size: a
/// choice {10:30+k} sets record k, a number the records of its digits from 0 on.
/// Glyphs take their plain widths, the measures of lines and digits those of the window's frame type.
pub fn records(
    page: &crate::field::msg_to::Layout,
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    frame_type: usize,
    width: f32,
    al_bhed: Option<&AlBhed<'_>>,
) -> Vec<Record> {
    let mut out: Vec<Record> = Vec::new();
    let mut set = |k: usize, at: Record| {
        if out.len() <= k {
            out.resize(k + 1, (0, 0));
        }
        out[k] = at;
    };
    let wide = wide_of(m, frame_type);
    let al_bhed = al_bhed.map(|a| AlBhed { macros: &page.macros, ..*a });
    let digits: Vec<_> = page.numbers.iter().map(|(r, _)| r.clone()).collect();
    let places = Places { macros: &page.macros, numbers: &digits };
    let rest_of_line = |from: usize| {
        let from = from.min(page.bytes.len());
        message_wh(
            &page.bytes[from..],
            font,
            m,
            kind,
            wide,
            3,
            al_bhed.as_ref().map(|a| (a, from)),
            (places, from),
        )
        .0
    };
    let centred = |from: usize| (f64::from(width - rest_of_line(from)) * 0.5) as f32;
    let glyph_width = |bytes: &[u8]| {
        glyph(bytes).map_or(0.0, |(index, _)| m.advance(font.width(index).unwrap_or(0.0), kind.scale()))
    };
    let (mut x, mut line, mut i) = (0f32, 0x10i16, 0);
    while let Some(&b) = page.bytes.get(i) {
        let arg = page.bytes.get(i + 1).copied().unwrap_or(0);
        if let Some((digits, count)) = page.numbers.iter().find(|(r, _)| r.start == i && !r.is_empty()) {
            let w =
                message_wh(&page.bytes[digits.clone()], font, m, kind, wide, 0, None, (Places::NONE, 0)).0;
            let (left, each) = (x as i32, w as i32 / i32::from(*count).max(1));
            for k in 0..i32::from(*count) {
                set(k as usize, ((left + k * each) as i16, line));
            }
            x += w;
            i = digits.end;
            continue;
        }
        if let Some(text) = page.macros.iter().find(|r| r.start == i && !r.is_empty()) {
            x += macro_width(&page.bytes[text.clone()], font, m, kind, 1.0);
            i = text.end;
            continue;
        }
        match (b, arg) {
            (0..=3, _) => {
                x = if page.centred { centred(i + 1) } else { 0.0 };
                line = if b == 3 { line + 0x10 } else { 0x10 };
            }
            (0x07, 0x31 | 0x38) => x = centred(i + 2),
            (0x07, 0x40..0xc0) => x = f32::from(arg) * 4.0 - 256.0,
            (0x07, 0xe1..0xf0) => x += f32::from(arg - 0xe0),
            (0x0b, _) => x += layout_button(arg, kind.full_scale),
            (0x10, 0x30..0x50) => set(usize::from(arg - 0x30), (x as i16, line)),
            _ => {
                let shown = al_bhed.as_ref().map(|a| a.glyph(&page.bytes[i..]).0).filter(|_| b >= 0x2c);
                x += glyph_width(shown.as_deref().unwrap_or(&page.bytes[i..]));
            }
        }
        i += step(&page.bytes[i..]).max(1);
    }
    out
}

/// What a window draws this frame.
#[derive(Debug)]
pub struct WindowDraw<'a> {
    pub bytes: &'a [u8],
    pub placement: Placement,
    pub frame_type: usize,
    pub kind: TextKind,
    /// Glyphs revealed so far.
    pub shown: usize,
    /// The highlighted choice, for choice windows.
    pub choice: Option<usize>,
    /// The title's choice (see [`is_title_choice`]).
    pub title_choice: bool,
    /// Seconds of the graphics clock (the cursor sways with it).
    pub time: f32,
    /// The frame is up, and how far frame type 0 has opened (of 0x1000: its right edge is the left one plus
    /// width · t / 0x1000).
    pub frame_on: bool,
    pub frame_t: i16,
    /// The dialogue layouts' speaker line (text types 2 and 3).
    pub dialogue: Option<Dialogue<'a>>,
    /// An Al Bhed text's letters (its macros' places in `bytes`).
    pub al_bhed: Option<AlBhed<'a>>,
    /// The number entry's digit box, while the entry runs.
    pub number: Option<crate::field::msg_to::NumberCursor>,
    /// The page's marker records ([`records`]).
    pub records: Vec<Record>,
}

/// One glyph of a window's text at the pen (`x`, `y`): its shadow (full sizes: an outline of ten) and its face, in
/// colour byte `color` (low nibble the font's, high nibble the shadow's).
#[allow(clippy::too_many_arguments)]
fn draw_glyph(
    c: &mut Canvas,
    font: &Ftc,
    m: &Metrics,
    kind: TextKind,
    x: f32,
    y: f32,
    index: u32,
    color: u8,
    img_w: f32,
    img_h: f32,
    outline_div: f32,
    outline: &[(f32, f32); 10],
) {
    let scale = kind.scale();
    let width = font.width(index).unwrap_or(0.0);
    let (page, cx, cy) = ftc::cell(index);
    let (cx, cy) = (cx as f32, cy as f32);
    let corner = |px: f32, py: f32, u: f32, v: f32| Corner { x: px, y: py, u, v, rgba: [0x80; 4] };
    let a = corner(x, y + scale * m.y_offset, cx / img_w, cy / img_h);
    let z =
        corner(x + width * scale, y + (18.0 + m.y_offset) * scale, (cx + width) / img_w, (cy + 18.0) / img_h);
    // Colours 8 and up draw from the shadow pages with the shadow tints.
    let (font_shadowed, font_tint) = tint(color & 0xf, false);
    let (_, shadow_tint) = tint(color >> 4, true);
    let shadow = Image::Font { page, shadow: true };
    if kind.full_size() {
        for &(dx, dy) in outline {
            c.glyph(a, z, shadow.clone(), [dx / outline_div, dy / outline_div], shadow_tint, 0);
        }
    } else {
        c.glyph(a, z, shadow, [2.0, 2.0], shadow_tint, 0);
    }
    let face = Image::Font { page, shadow: font_shadowed };
    c.glyph(a, z, face, [0.0, 0.0], font_tint, 1);
}

/// Draw a window: its frame (frame type 0), its revealed text and the choice cursor.
pub fn draw(
    c: &mut Canvas,
    font: &Ftc,
    m: &Metrics,
    w: &WindowDraw<'_>,
    language_jp: bool,
    icons: crate::button_icons::ButtonIcons,
) {
    let [fx, fy, fw, fh] = w.placement.frame;
    let fw = (fw as i32 * i32::from(w.frame_t) / 0x1000) as f32;
    c.set_scissor(0.0, 0.0, 512.0, 416.0);
    if w.frame_type == 0 && w.frame_on {
        let y = if language_jp { fy } else { fy - 1.0 };
        c.plate_10(fx + 4.0, y, fw - 8.0, fh, false);
    }
    let [tx, ty, _, _] = w.placement.text;
    let wide = if w.frame_type == 1 { m.widescreen_scale() } else { 1.0 };
    // The number entry's box goes under the text (TODrawMessage 8b5dc0 draws it first; 8b5fb0): at the digits'
    // first record past the digits before the picked one, as wide as the picked one (both measured at text size 0), 14
    // high, its bottom 1 above the line's.
    if let Some(n) = &w.number
        && let Some(&(rx, ry)) = w.records.first()
    {
        let size0 = TextKind { text_type: 0, size_type: 0, full_scale: 1.0 };
        let width = |k: usize| {
            message_wh(&n.digits[..k.min(n.digits.len())], font, m, size0, wide, 0, None, (Places::NONE, 0)).0
        };
        let (before, through) = (width(n.cursor), width(n.cursor + 1));
        let (x, y) = (f32::from(rx) + tx + before, f32::from(ry) + ty);
        c.column_box([x, y - 15.0, through - before, 14.0], 0x8000_8080, 0x8000_8080);
    }
    draw_text(c, font, m, w, language_jp, icons);
    c.finish();
    if let Some(k) = w.choice
        && let Some(&(cx, cy)) = w.records.get(k)
    {
        // (The title's: at the text's left, each further down than its line.)
        let (cx, cy) = if w.title_choice {
            (0.0, (f32::from(cy) + k as f32 * TITLE_CHOICE_STEP).trunc())
        } else {
            (f32::from(cx), f32::from(cy))
        };
        let (x, y) = (tx + cx, ty + cy - 2.0 - 12.0);
        let x = x - hd_to_ps2_x(68.0) + 3.0 * (w.time * 8.0).cos();
        let y = y - hd_to_ps2_y(5.0);
        c.image_box(
            Image::Meswin,
            x,
            y,
            hd_to_ps2_x(68.0),
            hd_to_ps2_y(45.0),
            [1.0 / 1024.0, 779.0 / 1024.0, 69.0 / 1024.0, 824.0 / 1024.0],
            0x8080_8080,
            0x8080_8080,
        );
        c.finish();
    }
}

/// The window's text drawn at its pen.
fn draw_text(
    c: &mut Canvas,
    font: &Ftc,
    m: &Metrics,
    w: &WindowDraw<'_>,
    language_jp: bool,
    icons: crate::button_icons::ButtonIcons,
) {
    let [tx, ty, tw, _] = w.placement.text;
    let wide = if w.frame_type == 1 { m.widescreen_scale() } else { 1.0 };
    let scale = w.kind.scale();
    // The outline of full-size text: the glyph on the shadow pages at ten offsets.
    let outline_div = (m.width / 1920.0).max(1.0);
    const OUTLINE: [(f32, f32); 10] = [
        (-2.0, -2.0),
        (0.0, -2.0),
        (2.0, -2.0),
        (-1.0, 0.0),
        (-2.0, 0.0),
        (1.0, 0.0),
        (2.0, 0.0),
        (-2.0, 2.0),
        (0.0, 2.0),
        (2.0, 2.0),
    ];
    let (img_w, img_h) = (f32::from(font.image_w), f32::from(font.image_h));
    let (mut x, mut y) = (tx, ty);
    // Text colour byte: low nibble the font colour, high nibble the shadow colour.
    let mut color = 0u8;
    // {07:38}: every line is centred.
    let mut centre_all = false;
    let mut drawn = 0;
    // The dialogue layouts (8dee00): the line (0 the speaker's) and where lines after it start; whether the
    // speaker's line has anything to count (+0x24, 8b8140 up to the first byte of 3 or less).
    let (mut line, mut indent) = (0usize, tx);
    let named = w.bytes.iter().position(|&b| b <= 3).is_some_and(|end| line_count(&w.bytes[..end]) > 0);
    let mut i = 0;
    while i < w.bytes.len() {
        let b = w.bytes[i];
        // A macro placed by line (not the speaker's line while names are off: 8dee00 skips those).
        if let Some(d) = w.dialogue
            && let Some(places) = d.macro_places
            && (line > 0 || d.names)
        {
            let top =
                |r: &std::ops::Range<usize>| !places.iter().any(|o| o.start < r.start && r.start < o.end);
            for r in places.iter().filter(|r| r.start == i && top(r)) {
                let width = line_width(&w.bytes[r.clone()], font, m, w.kind, wide);
                blitz_macro_place(&mut x, &mut y, line, width);
            }
        }
        // A glyph at the pen: drawn and the pen past it (a dialogue's name is left out while names are off).
        let glyph_at = |c: &mut Canvas, x: &mut f32, y: f32, index: u32, color: u8, line: usize| {
            if w.dialogue.is_some_and(|d| line == 0 && !d.names) {
                return;
            }
            draw_glyph(c, font, m, w.kind, *x, y, index, color, img_w, img_h, outline_div, &OUTLINE);
            *x = m.snap(*x) + m.advance(font.width(index).unwrap_or(0.0), scale);
        };
        match b {
            0 => break,
            1..=3 if w.dialogue.is_some() => {
                let d = w.dialogue.unwrap();
                if line == 0 {
                    // The end of the speaker's line: the separator after the name (gaps by language), and the
                    // text goes on on the same line; later lines start under it.
                    if d.names && named {
                        x += d.gap(false, font, m, w.kind);
                        let mut k = 0;
                        while let Some(&sb) = d.separator.get(k) {
                            if sb == 0 || drawn >= w.shown {
                                break;
                            }
                            match (sb, d.separator.get(k + 1)) {
                                (0x07, Some(&p @ 0xe0..0xf0)) => x += f32::from(p - 0xe0),
                                _ => {
                                    if let Some((index, _)) = glyph(&d.separator[k..]) {
                                        drawn += 1;
                                        glyph_at(c, &mut x, y, index, color, 1);
                                    }
                                }
                            }
                            k += step(&d.separator[k..]).max(1);
                        }
                        x += d.gap(true, font, m, w.kind);
                    }
                    indent = x;
                } else if matches!(d.event, 0xd4 | 0x15b) {
                    y += LINE;
                } else {
                    y += w.kind.line();
                }
                line += 1;
                x = indent;
            }
            1..=3 => {
                x = tx;
                y += w.kind.line();
                if centre_all {
                    x = tx + (tw - line_width(&w.bytes[i + 1..], font, m, w.kind, wide)) * 0.5;
                }
            }
            0x07 => {
                let rest = w.bytes.get(i + 2..).unwrap_or_default();
                match w.bytes.get(i + 1) {
                    Some(&p @ 0xe0..0xf0) => x += f32::from(p - 0xe0),
                    Some(b'1') => x = tx + (tw - line_width(rest, font, m, w.kind, wide)) * 0.5,
                    Some(b'8') => {
                        centre_all = true;
                        x = tx + (tw - line_width(rest, font, m, w.kind, wide)) * 0.5;
                    }
                    Some(b'2') => x = tx + tw - line_width(rest, font, m, w.kind, wide),
                    Some(&p @ 0x40..0xc0) => x = tx + f32::from(p) * 4.0 - 256.0,
                    _ => {}
                }
            }
            0x0a => {
                if let Some(&p) = w.bytes.get(i + 1) {
                    if p & 0xf != 0 {
                        color = color & 0xf0 | ((p & 0xf) - 1);
                    }
                    if p & 0xf0 > 0x3f {
                        color = color & 0xf | ((p & 0xf0) - 0x40);
                    }
                }
            }
            // A button (TOSetDrawInfo, text size 0): its PS2 icon at the pen, 3 lower less half a unit in Japanese
            // text or one and a half in the others, shoulders 2 lower still, at 0.65, swapped for the remaster's
            // pictures; the pen past its width and 1. It counts as one of the characters shown.
            0x0b => match w.bytes.get(i + 1).and_then(|&b| crate::button_icons::advance(b, BUTTON_SCALE)) {
                Some(advance) => {
                    if drawn < w.shown {
                        drawn += 1;
                        let code = w.bytes[i + 1];
                        let shoulder = if (0x34..0x38).contains(&code) { 2.0 } else { 0.0 };
                        let at = [x, y + shoulder + 3.0 + if language_jp { -0.5 } else { -1.5 }];
                        for p in icons.text_button(code, at, BUTTON_SCALE) {
                            let [px, py, pw, ph] = p.rect;
                            let image = crate::menu_text::sheet_image(p.sheet);
                            c.image_box(image, px, py, pw, ph, p.uv, 0x8080_8080, 0x8080_8080);
                        }
                        x += advance + 1.0;
                    }
                }
                None => log::error!("GAP: a button icon in a message window ({:02x?})", w.bytes.get(i + 1)),
            },
            // (The markers' places are the layout's: [`records`].)
            0x10 => {}
            _ => {
                // An Al Bhed text (8dee00 / 8dea40 case 4): a dialogue's name line keeps its letters in colour 0;
                // a macro's text keeps them, from its start in 0x56; other letters go through 906780, in 0x60 (in
                // Al Bhed, or not a letter) or 0x56 (known).
                let mut shown: Option<Vec<u8>> = None;
                if let Some(ab) = &w.al_bhed {
                    let name_line = w.dialogue.is_some() && line == 0;
                    if ab.in_macro(i) {
                        if !name_line && ab.macros.iter().any(|r| r.start == i) {
                            color = 0x56;
                        }
                    } else if name_line {
                        color = 0;
                    } else {
                        let (out, kind) = ab.glyph(&w.bytes[i..]);
                        color = if kind == AlBhedGlyph::Known { 0x56 } else { 0x60 };
                        shown = Some(out);
                    }
                }
                if let Some((index, _)) = glyph(shown.as_deref().unwrap_or(&w.bytes[i..]))
                    && drawn < w.shown
                {
                    drawn += 1;
                    glyph_at(c, &mut x, y, index, color, line);
                }
            }
        }
        i += step(&w.bytes[i..]).max(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matchs_texts_are_kept() {
        assert!(
            event_keeps_texts("bltz0200", 347)
                && event_keeps_texts("hiku2100", 1)
                && event_keeps_texts("x", 0x5d)
        );
        assert!(!event_keeps_texts("mihn0200", 58));
        let m = Metrics::new(1920, 1080);
        let kept = Metrics { texts_kept: true, ..m };
        assert!(m.widescreen_scale() > 1.4 && m.widescreen_x(100.0) > 140.0);
        assert_eq!((kept.widescreen_scale(), kept.widescreen_x(100.0)), (1.0, 100.0));
    }

    #[test]
    fn blitz_macro_places_match_the_original() {
        // re/tools/emu/blitz_macro_places.py (8dee00 run offline, both events alike): the pen at (100, 300), the
        // speaker's line empty, then a macro starting each of lines 1..9 (line steps of 16, the pen back at 100).
        let common = |l7: f32, l2: f32| {
            [
                (80.0, 295.0),
                (l2, 337.111_114_501_953_1),
                (80.0, 356.111_114_501_953_1),
                (80.0, 375.111_114_501_953_1),
                (80.0, 394.111_114_501_953_1),
                (80.0, 413.111_114_501_953_1),
                (l7, 458.370_361_328_125),
                (125.0, 477.370_361_328_125),
                (80.0, 496.370_361_328_125),
            ]
        };
        for (width, expect) in [
            (20.0, common(105.199_996_948_242_19, 67.866_668_701_171_88)),
            (40.0, common(104.0, 69.866_668_701_171_88)),
        ] {
            let mut y = 300.0f32;
            for (k, &(ex, ey)) in expect.iter().enumerate() {
                let line = k + 1;
                if line > 1 {
                    y += LINE;
                }
                let mut x = 100.0f32;
                blitz_macro_place(&mut x, &mut y, line, width);
                assert_eq!((x, y), (ex, ey), "width {width} line {line}");
            }
        }
    }

    /// A font whose glyph `i` is `w(i)` quarter texels wide.
    fn font() -> Ftc {
        Ftc { slot: 4, image_w: 128, image_h: 234, widths: (0..230u32).map(|i| 28 + (i % 9) as u8).collect() }
    }

    /// A page without macros.
    fn page_of(text: &[u8]) -> crate::field::msg_to::Layout {
        crate::field::msg_to::Layout { bytes: text.to_vec(), ..Default::default() }
    }

    #[test]
    fn save_choice_layout() {
        // "Save" / "Cancel" as choices 0 and 1, shown at once.
        let text = [
            0x09, 0x30, 0x10, 0x30, 0x62, 0x70, 0x85, 0x74, 0x03, 0x10, 0x31, 0x52, 0x70, 0x7d, 0x72, 0x74,
            0x7b,
        ];
        let f = font();
        let m = Metrics::new(1920, 1080);
        let (w, h) = measure(&text, &f, &m, TextKind::from_flags(0), 0, None, Places::NONE);
        assert_eq!(h, 34);
        let expect: f32 = [0x52u8, 0x70, 0x7d, 0x72, 0x74, 0x7b]
            .iter()
            .map(|&b| m.advance(f.width(u32::from(b - 0x30)).unwrap(), GLYPH_SCALE))
            .sum();
        assert_eq!(w, expect as i32);
        // Centred on (256, 224) in a frame-type-0 window: insets 20/10 each side.
        let p = place(&m, 0, 4, 256, 224, 22, 34);
        assert_eq!(p.frame, [225.0, 197.0, 62.0, 54.0]);
        assert_eq!(p.text, [245.0, 207.0, 22.0, 34.0]);
        let mut c = Canvas::new();
        draw(
            &mut c,
            &f,
            &m,
            &WindowDraw {
                bytes: &text,
                placement: p,
                frame_type: 0,
                kind: TextKind::from_flags(0),
                shown: 99,
                choice: Some(1),
                title_choice: false,
                frame_on: true,
                frame_t: 0x1000,
                time: 0.0,
                dialogue: None,
                al_bhed: None,
                number: None,
                records: records(&page_of(&text), &f, &m, TextKind::from_flags(0), 0, p.text[2], None),
            },
            false,
            Default::default(),
        );
        // Plate (4 draws), glyphs grouped by pass and page, then the cursor.
        assert_eq!(c.draws.len(), 4 + 4 + 1);
        let glyphs: usize = c.draws[4..8].iter().map(|d| d.quads.len()).sum();
        assert_eq!(glyphs, 2 * 10);
        // Cursor at the second choice: its line, 68 HD units left of the text, swaying by 3 at time 0.
        let q = c.draws[8].quads[0];
        let x = 245.0 - hd_to_ps2_x(68.0) + 3.0;
        assert!((q[3].pos[0] - (x * 3.75 - 960.0)).abs() < 1e-3);
        let y = 207.0 + 32.0 - 14.0 - hd_to_ps2_y(5.0);
        assert!((q[3].pos[1] - (y * crate::ui2d::SCALE_Y - 540.0)).abs() < 1e-3);
    }

    #[test]
    fn number_entry_box_under_the_picked_digit() {
        // "12" (the number entry's digits, a macro's text at 0) with the second digit picked.
        let text = *b"12";
        let f = font();
        let m = Metrics::new(1920, 1080);
        let p = place(&m, 3, 0, 100, 100, 40, 18);
        let [tx, ty, _, _] = p.text;
        let mut c = Canvas::new();
        let page = crate::field::msg_to::Layout {
            bytes: text.to_vec(),
            numbers: vec![(0..2, 2)],
            macros: vec![0..2],
            centred: false,
        };
        let records = records(&page, &f, &m, TextKind::from_flags(0), 3, 40.0, None);
        let one = m.advance(f.width(1).unwrap(), GLYPH_SCALE) + m.advance(f.width(2).unwrap(), GLYPH_SCALE);
        assert_eq!(records, [(0, 16), (one as i16 / 2, 16)]);
        let number = crate::field::msg_to::NumberCursor { digits: text.to_vec(), cursor: 1 };
        draw(
            &mut c,
            &f,
            &m,
            &WindowDraw {
                bytes: &text,
                placement: p,
                frame_type: 3,
                kind: TextKind::from_flags(0),
                shown: 99,
                choice: None,
                title_choice: false,
                frame_on: true,
                frame_t: 0x1000,
                time: 0.0,
                dialogue: None,
                al_bhed: None,
                number: Some(number),
                records,
            },
            false,
            Default::default(),
        );
        // The box first (under the glyphs): past "1", as wide as "2", 14 high from 15 above the line's bottom.
        let q = c.draws[0].quads[0];
        let one = m.advance(f.width(1).unwrap(), GLYPH_SCALE);
        let two = m.advance(f.width(2).unwrap(), GLYPH_SCALE);
        let hx = |x: f32| x * crate::ui2d::SCALE_X - 960.0;
        let hy = |y: f32| y * crate::ui2d::SCALE_Y - 540.0;
        assert!((q[3].pos[0] - hx(tx + one)).abs() < 1e-3);
        assert!((q[1].pos[0] - hx(tx + one + two)).abs() < 1e-3);
        assert!((q[3].pos[1] - hy(ty + LINE - 15.0)).abs() < 1e-3);
        assert!((q[1].pos[1] - hy(ty + LINE - 1.0)).abs() < 1e-3);
        assert!(c.draws.len() > 1);
    }

    #[test]
    fn placement_alignments_and_clamps() {
        // Below 720 lines only the PS2 frame's bounds apply.
        let m = Metrics::new(640, 480);
        assert_eq!(place(&m, 2, 2, 300, 100, 40, 18).frame, [228.0, 100.0, 72.0, 34.0]);
        assert_eq!(place(&m, 2, 3, 300, 100, 40, 18).frame, [228.0, 66.0, 72.0, 34.0]);
        assert_eq!(place(&m, 2, 0, 500, 410, 40, 18).frame, [440.0, 378.0, 72.0, 34.0]);
        assert_eq!(place(&m, 3, 0, -5, 0, 40, 18).frame, [0.0, 4.0, 40.0, 18.0]);
        // The Jecht Shot's words (swin0200: x −100 left, 612 right) stay past the sides.
        let wide = Metrics { past_sides: true, ..m };
        assert_eq!(place(&wide, 2, 0, -100, 48, 40, 18).frame[0], -100.0);
        assert_eq!(place(&wide, 2, 2, 612, 80, 40, 18).frame[0], 540.0);
        // At 1080 lines the safe area pulls them in.
        let m = Metrics::new(1920, 1080);
        assert_eq!(place(&m, 2, 0, 500, 410, 40, 18).frame, [401.0, 350.0, 72.0, 34.0]);
        assert_eq!(place(&m, 3, 0, -5, 0, 40, 18).frame, [38.0, 31.0, 40.0, 18.0]);
    }

    /// The Zanarkand fans' subtitle (frame type 1, centred at 256, 448): measured 202 × 18, the frame pulled up
    /// into the safe area, the text start mapped into the widescreen.
    #[test]
    fn subtitle_placement() {
        let m = Metrics::new(1920, 1080);
        let p = place(&m, 1, 4, 256, 448, 202, 18);
        assert_eq!(p.frame, [123.0, 354.0, 266.0, 42.0]);
        assert!((p.text[0] - 186.077).abs() < 1e-3, "{}", p.text[0]);
        assert_eq!(&p.text[1..], &[366.0, 202.0, 18.0]);
    }

    /// The title's cursor stands at the picture's words, the second 37 lines under the first.
    #[test]
    fn title_choice_cursor() {
        let mut text = vec![0x09, 0x30];
        for k in 0..2 {
            text.extend([0x10, 0x30 + k]);
            text.extend([0x3a; 13]);
            text.extend([0x10, 0xff, 0x03]);
        }
        let f = font();
        let m = Metrics::new(1920, 1080);
        let kind = TextKind::from_flags(0x2000);
        let (w, h) = measure(&text, &f, &m, kind, 1, None, Places::NONE);
        let mut p = place(&m, 1, 2, 455, 199, w, h);
        place_title_choice(&mut p, false);
        assert_eq!(p.text[..2], [352.0, 210.0]);
        for (k, line) in [(0, 16.0), (1, 53.0)] {
            let mut c = Canvas::new();
            let window = WindowDraw {
                bytes: &text,
                placement: p,
                frame_type: 1,
                kind,
                shown: 0,
                choice: Some(k),
                title_choice: true,
                time: 0.0,
                frame_on: true,
                frame_t: 0x1000,
                dialogue: None,
                al_bhed: None,
                number: None,
                records: records(&page_of(&text), &f, &m, kind, 1, p.text[2], None),
            };
            draw(&mut c, &f, &m, &window, false, Default::default());
            let q = c.draws.last().unwrap().quads[0];
            let x = 352.0 - hd_to_ps2_x(68.0) + 3.0;
            let y = 210.0 + line - 14.0 - hd_to_ps2_y(5.0);
            assert!((q[3].pos[0] - (x * 3.75 - 960.0)).abs() < 1e-3);
            assert!((q[3].pos[1] - (y * crate::ui2d::SCALE_Y - 540.0)).abs() < 1e-3);
        }
    }

    #[test]
    fn reveal_limits_glyphs() {
        let text = [0x62, 0x70, 0x85, 0x74];
        let f = font();
        let m = Metrics::new(1920, 1080);
        let p = place(&m, 0, 0, 100, 100, 20, 18);
        let mut c = Canvas::new();
        draw(
            &mut c,
            &f,
            &m,
            &WindowDraw {
                bytes: &text,
                placement: p,
                frame_type: 3,
                kind: TextKind::from_flags(0),
                shown: 2,
                choice: None,
                title_choice: false,
                frame_on: true,
                frame_t: 0x1000,
                time: 0.0,
                dialogue: None,
                al_bhed: None,
                number: None,
                records: Vec::new(),
            },
            false,
            Default::default(),
        );
        let glyphs: usize = c.draws.iter().map(|d| d.quads.len()).sum();
        assert_eq!(glyphs, 2 * 2);
    }

    /// A button in a message window: the keyboard's picture (C for circle) 9 × 12 at the pen, 3 − 1.5 lower;
    /// the next glyph 10 further on; the text one button wider (the measure counts it too); one shown
    /// character.
    #[test]
    fn button_in_a_window() {
        let text = [0x62, 0x0b, 0x31, 0x62];
        let f = font();
        let m = Metrics::new(1920, 1080);
        let kind = TextKind::from_flags(0);
        let (with, _) = measure(&text, &f, &m, kind, 3, None, Places::NONE);
        let (without, _) = measure(&[0x62, 0x62], &f, &m, kind, 3, None, Places::NONE);
        assert_eq!(with - without, 10);
        let p = place(&m, 0, 0, 100, 100, with, 18);
        let mut c = Canvas::new();
        let window = WindowDraw {
            bytes: &text,
            placement: p,
            frame_type: 3,
            kind,
            shown: 2,
            choice: None,
            title_choice: false,
            frame_on: true,
            frame_t: 0x1000,
            time: 0.0,
            dialogue: None,
            al_bhed: None,
            number: None,
            records: Vec::new(),
        };
        draw(&mut c, &f, &m, &window, false, Default::default());
        let keys: Vec<_> = c.draws.iter().filter(|d| d.image == Some(Image::KeyboardIcon)).collect();
        assert_eq!(keys.len(), 1);
        let q = keys[0].quads[0];
        let [tx, ty] = [p.text[0], p.text[1]];
        let x0 = tx + m.advance(f.width(0x32).unwrap_or(0.0), kind.scale());
        assert!((q[0].pos[0] - (x0 * 3.75 - 960.0)).abs() < 0.5, "{:?} {x0}", q[0].pos);
        let top = q.iter().map(|v| v.pos[1]).fold(f32::MAX, f32::min);
        assert!((top - ((ty + 1.5) * crate::ui2d::SCALE_Y - 540.0)).abs() < 0.5, "{top} {ty}");
    }

    /// A subtitle with the speaker's name (text type 2, size type 1, frame type 1): "Tidus" then {03} and the
    /// line. With names on the line follows the name, ":" and a space on the same line, the window
    /// sized for all of it and the page centred in it; with names off the name is counted but not drawn and the
    /// line starts at the text's left.
    #[test]
    fn subtitle_speaker_line() {
        let name = [0x63u8, 0x78, 0x73, 0x84, 0x82];
        let words = [0x57u8, 0x74, 0x88];
        let mut text = name.to_vec();
        text.push(0x03);
        text.extend(words);
        let separator = [0x4au8];
        let f = font();
        let m = Metrics::new(1920, 1080);
        let kind = TextKind::from_flags(0x2002);
        let width = |bytes: &[u8], wide: f32| -> f32 {
            bytes.iter().map(|&b| m.advance(f.width(u32::from(b - 0x30)).unwrap(), kind.scale()) * wide).sum()
        };
        let wide = m.widescreen_scale();
        let d = Dialogue {
            names: true,
            separator: &separator,
            language_type: Some(1),
            event: 0,
            macro_places: None,
        };
        let sep = width(&[0x4a], 1.0);
        let (w, h) = measure_dialogue(&text, &f, &m, kind, 1, &d, None, Places::NONE);
        let expect = (width(&words, wide) as f64 + f64::from((width(&name, wide) + sep) as i32)) as i32;
        assert_eq!((w, h), (expect, 18));
        let (pw, ph) = measure_dialogue_page(&text, &f, &m, kind, 1, &d, None, Places::NONE);
        assert_eq!((pw, ph), ((width(&words, wide) as i32 as f32 + width(&name, wide) + sep) as i32, 18));
        let p = place_page(&m, 1, 4, 256, 448, (w, h), (pw, ph));
        let draw_with = |d: Dialogue<'_>| {
            let mut c = Canvas::new();
            let window = WindowDraw {
                bytes: &text,
                placement: p,
                frame_type: 1,
                kind,
                shown: 99,
                choice: None,
                title_choice: false,
                time: 0.0,
                frame_on: true,
                frame_t: 0x1000,
                dialogue: Some(d),
                al_bhed: None,
                number: None,
                records: Vec::new(),
            };
            draw(&mut c, &f, &m, &window, false, Default::default());
            // The face pass's glyph quads: their left edges and tops.
            c.draws
                .iter()
                .filter(|d| matches!(d.image, Some(Image::Font { shadow: false, .. })))
                .flat_map(|d| d.quads.iter())
                .map(|q| {
                    let x = q.iter().map(|v| v.pos[0]).fold(f32::MAX, f32::min);
                    let y = q.iter().map(|v| v.pos[1]).fold(f32::MAX, f32::min);
                    (x, y)
                })
                .collect::<Vec<_>>()
        };
        let on = draw_with(d);
        assert_eq!(on.len(), name.len() + 1 + words.len());
        // One line: every glyph at the same top.
        assert!(on.iter().all(|g| (g.1 - on[0].1).abs() < 1e-3), "{on:?}");
        let off = draw_with(Dialogue { names: false, ..d });
        assert_eq!(off.len(), words.len());
        assert!((off[0].0 - on[0].0).abs() < 1e-3 && (off[0].1 - on[0].1).abs() < 1e-3);
    }

    /// 906780 (Western): a letter whose primer is not known shows its Al Bhed letter, a known one stays (Known),
    /// anything else stays (Other, or Known once all 26 are known).
    #[test]
    fn al_bhed_letters() {
        // A → Y (bit 0), B → P (bit 1), a → y (bit 0).
        let mut table = vec![0u8; 240];
        table[..8].copy_from_slice(&[0x50, 0x68, 0, 0, 0x51, 0x5f, 1, 0]);
        table[4 * 0x20..4 * 0x20 + 4].copy_from_slice(&[0x70, 0x88, 0, 0]);
        let ab = |known| AlBhed { table: &table, known, language_type: Some(1), macros: &[] };
        assert_eq!(ab(0).glyph(&[0x50]), (vec![0x68], AlBhedGlyph::Translated));
        assert_eq!(ab(0).glyph(&[0x70]), (vec![0x88], AlBhedGlyph::Translated));
        assert_eq!(ab(1).glyph(&[0x50]), (vec![0x50], AlBhedGlyph::Known));
        assert_eq!(ab(1).glyph(&[0x51]), (vec![0x5f], AlBhedGlyph::Translated));
        assert_eq!(ab(0).glyph(&[0x3a]), (vec![0x3a], AlBhedGlyph::Other));
        assert_eq!(ab(0x3ff_ffff).glyph(&[0x3a]), (vec![0x3a], AlBhedGlyph::Known));
    }
}
