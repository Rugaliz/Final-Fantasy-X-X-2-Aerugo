//! The autosave's prompt (flash/chocobo.swf): a running chocobo at the screen's lower right. The game makes it at
//! each autosave (PhyreScene::showAutoSavingPrompt 66f480: CreateIggyUi720p at 1220, 660, 50 × 50 of a 1280 × 720
//! screen; one made before is let go) and lets it go when a scene starts or ends (PhyreScene::initScene, 65b820).
//! Its one script (MainTimeline.frame70) stops the main timeline. Trace: re/spec/autosave.md.

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::{Movie, Node};
use crate::ui2d::Canvas;

/// The movie's path in the game data.
pub const PATH: &str = "ffx_data/gamedata/ps3data/flash/chocobo.swf";

/// MainTimeline's frame script (addFrameScript(69, frame70): stop).
const STOP_FRAME: usize = 69;
/// CreateIggyUi720p's rectangle (of 1280 × 720).
const PLACE: [f32; 4] = [1220.0, 660.0, 50.0, 50.0];
/// The part of the screen's width the prompt takes (what its movie is made for: [`Movie::placed`]).
pub const SCREEN_SHARE: f32 = PLACE[2] / 1280.0;

/// The prompt while it is up.
#[derive(Debug, Clone)]
pub struct AutoSavingView {
    movie: Arc<Movie>,
    root: Node,
    frame: usize,
}

impl AutoSavingView {
    /// The movie at its first frame.
    pub fn new(movie: Arc<Movie>) -> AutoSavingView {
        let mut root = Node::empty("root");
        root.enter_root_frame(&movie, 0);
        AutoSavingView { movie, root, frame: 0 }
    }

    /// A frame: the clips play on; the main timeline goes on until its stop.
    pub fn advance(&mut self) {
        let m = self.movie.clone();
        for c in &mut self.root.children {
            c.advance(&m);
        }
        if self.frame < STOP_FRAME {
            self.frame += 1;
            self.root.enter_root_frame(&m, self.frame);
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        // IggyMenu::CreateIggyUi's rectangle: the stage fit into it (the stage itself spans the screen).
        let s = &self.movie.swf.stage;
        let (w, h) = ((s.x_max - s.x_min) as f32, (s.y_max - s.y_min) as f32);
        let (sx, sy) = (PLACE[2] / 1280.0, PLACE[3] / 720.0);
        let (x0, y0) = (s.x_min as f32, s.y_min as f32);
        let m = Matrix {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: x0 + PLACE[0] / 1280.0 * w - x0 * sx,
            ty: y0 + PLACE[1] / 720.0 * h - y0 * sy,
        };
        self.root.draw(&self.movie, canvas, &m, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chocobo_runs_and_the_timeline_stops() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(PATH).unwrap()).unwrap();
        let mut v = AutoSavingView::new(Movie::placed(PATH, swf, SCREEN_SHARE));
        for _ in 0..200 {
            v.advance();
        }
        assert_eq!(v.frame, STOP_FRAME);
    }
}
