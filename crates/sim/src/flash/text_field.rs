//! Flash text fields (DefineEditText) drawn with their embedded fonts (DefineFont3): one line of the field's text
//! in the format its HTML or its own settings give (font, size, colour), laid out by the font's advances from the
//! field's left edge (its 2-pixel gutter and margin) on the font's baseline. The screens that use them set plain
//! text (`text = …`); kerning pairs, other alignments than left and wrapped lines are said once when asked for.

use aerugo_formats::swf::{Character, ColorTransform, EditText, Fill, Font, Matrix};

use super::{Movie, Node, draw_fill, gap_once};
use crate::ui2d::Canvas;

/// A DefineFont3 glyph's units: 1024 to the em, ×20.
const EM: f32 = 1024.0 * 20.0;
/// TextField's gutter (pixels, twips).
const GUTTER: f32 = 2.0 * 20.0;

/// The format the field's text is drawn in.
struct Format {
    font: Option<u16>,
    /// Twips.
    size: f32,
    color: [u8; 4],
}

fn format(t: &EditText) -> Format {
    let mut f = Format { font: t.font, size: f32::from(t.height), color: t.color.unwrap_or([0, 0, 0, 0xff]) };
    if t.html
        && let Some(html) = &t.initial
        && let Some(tag) =
            html.find("<font").map(|i| &html[i..html[i..].find('>').map_or(html.len(), |e| i + e)])
    {
        let attr = |name: &str| {
            let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
            Some(&tag[at..at + tag[at..].find('"')?])
        };
        if let Some(px) = attr("size").and_then(|v| v.parse::<f32>().ok()) {
            f.size = px * 20.0;
        }
        if let Some(c) = attr("color").and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok()) {
            f.color = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xff];
        }
    }
    f
}

/// The field's initial text without its HTML.
fn plain(t: &EditText) -> String {
    let Some(s) = &t.initial else { return String::new() };
    if !t.html {
        return s.clone();
    }
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn edit_text<'a>(movie: &'a Movie, n: &Node) -> Option<&'a EditText> {
    match movie.swf.characters.get(&n.character?)? {
        Character::EditText(t) => Some(t),
        _ => None,
    }
}

fn font(movie: &Movie, id: Option<u16>) -> Option<&Font> {
    match movie.swf.characters.get(&id?)? {
        Character::Font(f) => Some(f),
        _ => None,
    }
}

/// The text the field shows (a script's, else its initial text).
pub fn text(movie: &Movie, n: &Node) -> String {
    match (&n.text, edit_text(movie, n)) {
        (Some(t), _) => t.clone(),
        (None, Some(t)) => plain(t),
        _ => String::new(),
    }
}

/// The field's rectangle (twips), when the node is a text field.
pub fn bounds(movie: &Movie, n: &Node) -> Option<[f32; 4]> {
    let r = edit_text(movie, n)?.bounds;
    Some([r.x_min as f32, r.y_min as f32, r.x_max as f32, r.y_max as f32])
}

/// textWidth (pixels): the text's advances at the format's size.
pub fn text_width(movie: &Movie, n: &Node) -> f32 {
    let Some(t) = edit_text(movie, n) else { return 0.0 };
    let f = format(t);
    let Some(fnt) = font(movie, f.font) else { return 0.0 };
    let scale = f.size / EM;
    text(movie, n)
        .chars()
        .filter_map(|c| glyph(fnt, c))
        .map(|g| f32::from(fnt.advances[g]) * scale)
        .sum::<f32>()
        / 20.0
}

fn glyph(f: &Font, c: char) -> Option<usize> {
    let code = u16::try_from(u32::from(c)).ok()?;
    f.codes.iter().position(|&k| k == code).filter(|&g| g < f.advances.len().max(f.glyphs.len()))
}

/// The field drawn: `m` its matrix to the stage (its own included), `c` its colour.
pub(super) fn draw(movie: &Movie, n: &Node, canvas: &mut Canvas, m: &Matrix, c: &ColorTransform) {
    let Some(t) = edit_text(movie, n) else { return };
    let f = format(t);
    let Some(fnt) = font(movie, f.font) else {
        gap_once("Flash text field without an embedded DefineFont3 font is not drawn");
        return;
    };
    if t.align != 0 {
        gap_once("Flash text field alignment other than left is not drawn as such (drawn left)");
    }
    if t.multiline || t.word_wrap {
        gap_once("Flash text field lines (multiline / word wrap) are not laid out (one line drawn)");
    }
    let scale = f.size / EM;
    let mut x = t.bounds.x_min as f32 + GUTTER + f32::from(t.left_margin);
    let baseline = t.bounds.y_min as f32 + GUTTER + f32::from(fnt.ascent) * scale;
    let fill = Fill::Solid(f.color);
    for ch in text(movie, n).chars() {
        let Some(g) = glyph(fnt, ch) else {
            gap_once(&format!("Flash font {} has no glyph for {ch:?}", fnt.name));
            continue;
        };
        if let Some(shape) = fnt.glyphs.get(g) {
            let gm = m.then(&Matrix { a: scale, b: 0.0, c: 0.0, d: scale, tx: x, ty: baseline });
            let mut order: Vec<usize> = Vec::new();
            for p in &shape.polygons {
                if !order.contains(&p.fill) {
                    order.push(p.fill);
                }
            }
            for k in order {
                let outlines: Vec<&[[f32; 2]]> =
                    shape.polygons.iter().filter(|p| p.fill == k).map(|p| p.points.as_slice()).collect();
                // (A font is a character of its own: its glyphs' fills are numbered through.)
                draw_fill(
                    movie,
                    canvas,
                    &gm,
                    c,
                    Some(&fill),
                    &outlines,
                    f.font.map(|font| (font, g << 8 | k)),
                );
            }
        }
        x += f32::from(fnt.advances.get(g).copied().unwrap_or(0)) * scale;
    }
}
