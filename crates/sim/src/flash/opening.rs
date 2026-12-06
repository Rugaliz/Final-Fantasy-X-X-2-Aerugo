//! The opening screen (flash/OpeningScreen.swf) the game plays at boot before the title: its main timeline, a
//! picture faded in and out, then the autosave notice with its turning icon. Its ActionScript (MainTimeline,
//! SpecialTextLeft_2, BitmapTextField) hand-ported. Trace: re/spec/opening.md.

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::text::{Align, TextField, set_text};
use super::{Movie, Node};
use crate::ui2d::Canvas;

/// The movie's path in the game data (PhyreScene::beginRenderOpeningScreen, all languages).
pub const PATH: &str = "ffx_data/gamedata/ps3data/flash/openingscreen.swf";

/// MainTimeline's frame scripts (addFrameScript, from 0): the notice's words, then Finish.
const NOTICE_FRAME: usize = 155;
const FINISH_FRAME: usize = 262;
/// The stage's size (the scripts' own numbers).
const STAGE_W: f32 = 1920.0;
const STAGE_H: f32 = 1080.0;
/// BitmapTextField's default size, SpecialTextLeft_2's (its frame script).
const FONT_SIZE: f32 = 22.0;
const NOTICE_FONT_SIZE: f32 = 30.0;
const NOTICE_FIELD_WIDTH: f32 = 500.0;
/// The icon below the notice (MainTimeline.frame156).
const ICON_GAP: f32 = 50.0;

/// getFontBitmapSuffix (6e9510): the glyphs' suffix by the language type.
pub fn font_suffix(language_type: u32) -> &'static str {
    match language_type {
        9 => "_kr",
        10 => "_ch",
        _ => "_s",
    }
}

/// The opening screen while it plays.
#[derive(Debug, Clone)]
pub struct OpeningView {
    movie: Arc<Movie>,
    /// The main timeline's display list and frame (from 0).
    pub root: Node,
    pub frame: usize,
    /// getLocByStr("Loc_Texture_Saveload_Attention_Before_Game"): LocKit 0x1f9, its "@el@"s line breaks.
    notice: String,
    suffix: &'static str,
    /// Finish called (its frame is still drawn: the boot loop ends after it).
    pub finished: bool,
}

impl OpeningView {
    /// The movie at its first frame.
    pub fn new(movie: Arc<Movie>, notice: String, language_type: u32) -> OpeningView {
        let mut root = Node::empty("root");
        root.enter_root_frame(&movie, 0);
        OpeningView { movie, root, frame: 0, notice, suffix: font_suffix(language_type), finished: false }
    }

    /// A frame of the movie: the clips placed play on, the main timeline enters its next frame and its scripts
    /// run (the main timeline's first, then those of clips it just placed, as Flash orders them).
    pub fn advance(&mut self) {
        if self.finished {
            return;
        }
        let m = self.movie.clone();
        for c in &mut self.root.children {
            c.advance(&m);
        }
        self.frame += 1;
        self.root.enter_root_frame(&m, self.frame);
        match self.frame {
            NOTICE_FRAME => self.notice_scripts(),
            FINISH_FRAME => self.finished = true,
            _ => {}
        }
    }

    /// MainTimeline.frame156, then SpecialTextLeft_2.frame1 of the notice just placed.
    fn notice_scripts(&mut self) {
        let m = self.movie.clone();
        let Some(autosave) = self.root.child_mut("autosave") else {
            log::error!("GAP: the opening's autosave clip is not on its frame {}", NOTICE_FRAME + 1);
            return;
        };
        let Some(text1) = autosave.child_mut("text1") else {
            log::error!("GAP: the opening's notice field text1 is missing");
            return;
        };
        let Some(field) = text1.child_mut("textField") else {
            log::error!("GAP: the opening's notice has no textField");
            return;
        };
        // BitmapTextField's own width at first: its frame's.
        let frame_width = field.child("textFrame").map_or(0.0, |f| f.width(&m));
        let mut f = TextField {
            align: Align::Center,
            font_size: FONT_SIZE,
            width: frame_width,
            need_scroll: false,
            suffix: self.suffix,
            lone_glyph_centred: false,
            whole_measures: true,
        };
        // align = "center" (no glyphs yet: only the field moves left by half its width).
        super::text::align(&m, field, &f);
        // width = 1920: its frame takes it too.
        f.width = STAGE_W;
        if let Some(frame) = field.child_mut("textFrame") {
            frame.set_width(&m, STAGE_W);
        }
        set_text(&m, field, &f, &self.notice);
        text1.set_x(STAGE_W / 2.0);
        let (text_y, text_h) = (text1.y(), text1.height(&m));
        if let Some(cho) = autosave.child_mut("cho") {
            cho.set_x((STAGE_W - cho.width(&m)) / 2.0);
            cho.set_y(text_y + text_h + ICON_GAP);
        }
        let h = autosave.height(&m);
        autosave.set_y((STAGE_H - h) / 2.0);
        // SpecialTextLeft_2.frame1: fontSize = 30 lays the text out again, width = 500 sets only the field's
        // width and its frame's.
        let Some(field) = autosave.path_mut("text1.textField") else { return };
        f.font_size = NOTICE_FONT_SIZE;
        set_text(&m, field, &f, &self.notice);
        if let Some(frame) = field.child_mut("textFrame") {
            frame.set_width(&m, NOTICE_FIELD_WIDTH);
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        self.root.draw(&self.movie, canvas, &Matrix::IDENTITY, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opening_plays_to_finish_with_its_notice_centred() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(PATH).unwrap()).unwrap();
        let movie = Movie::new(PATH, swf);
        let lines = crate::main_menu::tables::lockit(&vfs, aerugo_vfs::Language::English);
        let notice = super::super::line_breaks(&String::from_utf8_lossy(&lines[0x1f9]));
        let first_line = notice.split('\n').next().unwrap().chars().filter(|&c| c != ' ').count();
        let mut o = OpeningView::new(movie.clone(), notice.clone(), 1);
        // The icon below the text, in the middle, on the frame the script places it (it changes as it runs).
        while o.frame < NOTICE_FRAME {
            o.advance();
        }
        {
            let autosave = o.root.child("autosave").unwrap();
            let cho = autosave.child("cho").unwrap();
            assert!((cho.x() - (STAGE_W - cho.width(&movie)) / 2.0).abs() < 0.01);
            assert!(cho.y() > autosave.child("text1").unwrap().y());
        }
        let mut frames = NOTICE_FRAME;
        while !o.finished {
            o.advance();
            frames += 1;
            assert!(frames < 1000);
        }
        assert_eq!(frames, FINISH_FRAME);
        let autosave = o.root.child("autosave").unwrap();
        let text1 = autosave.child("text1").unwrap();
        assert_eq!(text1.x(), STAGE_W / 2.0);
        // Two lines of glyphs at size 30, each centred in 1920 from the field's left edge (−960).
        let root = text1.path("textField.textRoot").unwrap();
        let glyphs: Vec<&Node> =
            root.children.iter().filter(|c| c.depth >= super::super::DYNAMIC_DEPTH).collect();
        assert_eq!(glyphs.len(), notice.chars().filter(|&c| c != ' ' && c != '\n').count());
        assert_eq!(text1.child("textField").unwrap().x(), -STAGE_W / 2.0);
        let last = glyphs[first_line - 1];
        let first_line_end = last.x() + last.width(&movie);
        // (As much room left of the first line as right of it.)
        assert!((glyphs[0].x() - (STAGE_W - first_line_end)).abs() < 1.0);
    }
}
