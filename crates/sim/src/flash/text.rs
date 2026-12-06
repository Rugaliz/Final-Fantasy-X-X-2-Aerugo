//! BitmapTextField, the screens' text: a glyph clip per character from the movie's library ("<code><suffix>"),
//! laid out and aligned by its ActionScript, hand-ported. The movies carry their own copies, which differ a
//! little (the suffix's source, centring a lone glyph); [`TextField`] says which.

use super::{DYNAMIC_DEPTH, Movie, Node};

/// A glyph's scale a point of font size (_scale).
const GLYPH_SCALE: f32 = 0.0185;

/// A BitmapTextField's settings (its node holds textRoot and textFrame).
#[derive(Debug, Clone, PartialEq)]
pub struct TextField {
    pub align: Align,
    pub font_size: f32,
    /// The `width` its scripts set (_width): the wrap and the centring.
    pub width: f32,
    pub need_scroll: bool,
    /// After the character code in a glyph's class name ("_s"; the opening asks the game, getFontBitmapSuffix).
    pub suffix: &'static str,
    /// The save screen's copy: a text of one glyph is centred too (the opening's leaves it at 0).
    pub lone_glyph_centred: bool,
    /// The widest and tallest glyphs (the space and the line) kept in whole pixels (int); the Esc menu's copy
    /// keeps them as they are (Number).
    pub whole_measures: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// BitmapTextField.text: each character's glyph class, the space a third of the widest, the line the tallest,
/// lines wrapped at the width (unless it scrolls), then the alignment.
pub fn set_text(movie: &Movie, node: &mut Node, f: &TextField, text: &str) {
    let scale = GLYPH_SCALE * f.font_size;
    let glyph = |ch: char| -> Option<Node> {
        let mut g = Node::of_class(movie, &format!("{}{}", ch as u32, f.suffix))?;
        g.set_scale(scale, scale);
        Some(g)
    };
    let measure = |v: f32| if f.whole_measures { v.trunc() } else { v };
    let mut widest = 0f32;
    let mut tallest = 0f32;
    for ch in text.chars().filter(|&c| c != ' ' && c != '\n') {
        if let Some(g) = glyph(ch) {
            widest = widest.max(measure(g.width(movie)));
            tallest = tallest.max(measure(g.height(movie)));
        }
    }
    let space = measure(widest / 3.0);
    let line = tallest;
    let mut placed: Vec<Node> = Vec::new();
    let mut word: Vec<usize> = Vec::new();
    let (mut x, mut y) = (0f32, 0f32);
    for ch in text.chars() {
        if ch == ' ' {
            x += space;
            word.clear();
        } else if ch == '\n' {
            x = 0.0;
            y += line;
            word.clear();
        } else if let Some(mut g) = glyph(ch) {
            let w = g.width(movie);
            g.set_x(x);
            g.set_y(y);
            placed.push(g);
            word.push(placed.len() - 1);
            if x + w > f.width && !f.need_scroll {
                // The word goes down a line (unless it starts the line), its letters as they fit.
                x = 0.0;
                if placed[word[0]].x() != 0.0 {
                    y += line;
                }
                let letters = word.clone();
                for &k in &letters {
                    let lw = placed[k].width(movie);
                    if x + lw > f.width {
                        x = 0.0;
                        y += line;
                        placed[k].set_x(x);
                        placed[k].set_y(y);
                        word = vec![k];
                        x += lw;
                        break;
                    }
                    placed[k].set_x(x);
                    placed[k].set_y(y);
                    x += lw;
                }
            } else {
                x += w;
            }
        } else {
            x += space;
            word.clear();
        }
    }
    let Some(root) = node.child_mut("textRoot") else {
        log::error!("GAP: a BitmapTextField without its textRoot");
        return;
    };
    root.children.retain(|c| c.depth < DYNAMIC_DEPTH);
    for g in placed {
        root.add_child(g);
    }
    align(movie, node, f);
}

/// BitmapTextField.realizeAlign.
pub fn align(movie: &Movie, node: &mut Node, f: &TextField) {
    let frame_w = node.child("textFrame").map_or(f.width, |t| t.width(movie));
    let Some(root) = node.child_mut("textRoot") else { return };
    match f.align {
        Align::Center => {
            // Each line's shift (by its y, whole pixels): half of what the width leaves after the line's last
            // glyph; a line's first glyph sets it to 0, so a line of one glyph stays where it is.
            let glyphs: Vec<usize> =
                (0..root.children.len()).filter(|&k| root.children[k].depth >= DYNAMIC_DEPTH).collect();
            let lone = glyphs.len() == 1;
            let mut shift: Vec<(i32, f32)> = Vec::new();
            let mut set = |key: i32, v: f32| match shift.iter_mut().find(|e| e.0 == key) {
                Some(e) => e.1 = v,
                None => shift.push((key, v)),
            };
            let mut key: Option<i32> = None;
            for &k in &glyphs {
                let g = &root.children[k];
                let y = g.y() as i32;
                let centred = (f.width - (g.x() + g.width(movie))) / 2.0;
                if key != Some(y) {
                    key = Some(y);
                    set(y, 0.0);
                } else {
                    set(y, centred);
                }
                if lone && f.lone_glyph_centred {
                    set(y, centred);
                }
            }
            for &k in &glyphs {
                let g = &mut root.children[k];
                let by = shift.iter().find(|e| e.0 == g.y() as i32).map_or(0.0, |e| e.1);
                g.set_x(g.x() + by);
            }
            node.set_x(-f.width / 2.0);
        }
        Align::Right => {
            let w = root.width(movie);
            root.set_x(frame_w - w);
        }
        Align::Left => {
            root.set_x(0.0);
            root.set_alpha(1.0);
        }
    }
}
