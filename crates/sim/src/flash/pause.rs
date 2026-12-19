//! The pause screen (flash/pausemenu.swf): the word "pause" ("pausa") over the paused game. Its ActionScript
//! (Main, mainscreen, pauseIcon_3) hand-ported; the game's side (when it shows and hides) is the field's pause.
//! Trace: re/spec/pause.md.

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::{FrameAction, Movie, Node};
use crate::ui2d::Canvas;

/// The movie's path in the game data (all languages).
pub const PATH: &str = "ffx_data/gamedata/ps3data/flash/pausemenu.swf";

/// FFEscMenu::initializePageLanguage (6f3240, the pause menu's showPause): "pausa" for language types 3 and 5
/// (Spanish, Italian), else "pause".
pub fn word(language_type: u32) -> &'static str {
    if matches!(language_type, 3 | 5) { "pausa" } else { "pause" }
}

/// The pause movie: its screen and whether the game has it on (IggyMenu's visibility, a28ef0).
#[derive(Debug, Clone)]
pub struct PauseView {
    movie: Arc<Movie>,
    pub root: Node,
    pub shown: bool,
}

/// mainscreen's and pauseIcon_3's frame scripts.
fn scripts(n: &mut Node) {
    if n.name == "pauseIcon" {
        n.actions = vec![(4, FrameAction::Stop), (9, FrameAction::Stop)];
    }
    for c in &mut n.children {
        scripts(c);
    }
}

impl PauseView {
    /// The movie as the game makes it at boot (6f3130): playing, hidden.
    pub fn new(movie: Arc<Movie>) -> PauseView {
        let mut root = Node::empty("root");
        root.enter_root_frame(&movie, 0);
        for screen in &mut root.children {
            screen.actions = vec![(14, FrameAction::Stop), (34, FrameAction::Stop)];
            scripts(screen);
        }
        PauseView { movie, root, shown: false }
    }

    /// showPause(label): the icon to its label, the screen from "_start"; the menu shown.
    pub fn show(&mut self, label: &str) {
        let m = self.movie.clone();
        self.shown = true;
        for screen in &mut self.root.children {
            if let Some(icon) = screen.child_mut("pauseIcon")
                && !icon.goto_label(&m, label, true)
            {
                log::error!("GAP: the pause icon has no label {label}");
            }
            screen.goto_label(&m, "_start", true);
        }
    }

    /// hidePause: the screen from "_hide" (the game turns the menu off when its pause ends).
    pub fn hide(&mut self) {
        let m = self.movie.clone();
        for screen in &mut self.root.children {
            screen.goto_label(&m, "_hide", true);
        }
    }

    /// A frame of the movie (Iggy runs it shown or not).
    pub fn advance(&mut self) {
        let m = self.movie.clone();
        for c in &mut self.root.children {
            c.advance(&m);
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        if self.shown {
            canvas.frame_fills_window = true;
            self.root.draw(&self.movie, canvas, &Matrix::IDENTITY, &ColorTransform::IDENTITY);
            canvas.finish();
            canvas.frame_fills_window = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_shows_its_word_and_hides() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(PATH).unwrap()).unwrap();
        let mut p = PauseView::new(Movie::new(PATH, swf));
        for _ in 0..40 {
            p.advance();
        }
        assert!(!p.shown);
        p.show(word(5));
        for _ in 0..40 {
            p.advance();
        }
        let screen = &p.root.children[0];
        assert_eq!(screen.frame, 14);
        // The Italian word: the icon stopped on its label's last frame.
        assert_eq!(screen.child("pauseIcon").unwrap().frame, 9);
        p.hide();
        for _ in 0..40 {
            p.advance();
        }
        let screen = &p.root.children[0];
        assert_eq!(screen.frame, 34);
        assert_eq!(screen.child("pauseIcon").unwrap().frame, 9);
    }
}
