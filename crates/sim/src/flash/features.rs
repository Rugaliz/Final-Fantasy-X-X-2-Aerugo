//! The special features' movies: the icon panel's icons (flash/speed_2 … autobattle_disable.swf, each 43 × 43 at
//! the top left: [`crate::special_features::ICONS`]; speed_2 / speed_4's OnEnable / OnDisable show LogoNormal or
//! LogoDisable) and the tip box (flash/box.swf, box_ch, box_kr: TipSystem::CreateInstance 6e85f0 at 0, 675,
//! 942 × 45; its MainTimeline: OnPlay(0, text) sets the text field and the background's width (resizeBg: the text's
//! width and 120) and the frames the text stays (text width / 30); frame 17 loops to FullDisplayStart while they last,
//! frame 30 calls Hide (6e8760: the menu hidden)). The box ticks only while it shows (Iggy's tick of hidden menus
//! is not traced; the box's own frames only make sense from its first). Trace: re/spec/escmenu.md.

use std::sync::Arc;

use aerugo_formats::swf::{ColorTransform, Matrix};

use super::{Movie, Node, text_field};
use crate::ui2d::Canvas;

/// The movies' folder in the game data.
pub const DIR: &str = "ffx_data/gamedata/ps3data/flash";

/// The tip box's movie by the language type (6e85f0: 9 and 10 their own).
pub fn box_path(language_type: u32) -> String {
    let suffix = match language_type {
        9 => "_ch",
        10 => "_kr",
        _ => "",
    };
    format!("{DIR}/box{suffix}.swf")
}

/// CreateIggyUi720p's rectangle (of 1280 × 720) as the parent matrix of a movie's stage.
fn place(movie: &Movie, rect: [f32; 4]) -> Matrix {
    let s = &movie.swf.stage;
    let (w, h) = ((s.x_max - s.x_min) as f32, (s.y_max - s.y_min) as f32);
    let (sx, sy) = (rect[2] / 1280.0, rect[3] / 720.0);
    let (x0, y0) = (s.x_min as f32, s.y_min as f32);
    Matrix {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: x0 + rect[0] / 1280.0 * w - x0 * sx,
        ty: y0 + rect[1] / 720.0 * h - y0 * sy,
    }
}

/// A movie whose main timeline loops (the icons).
#[derive(Debug, Clone)]
pub struct IconView {
    movie: Arc<Movie>,
    root: Node,
    rect: [f32; 4],
    clock: f64,
}

/// The movie's frames due in `ms` more milliseconds (its frame rate; the time left kept).
fn ticks(clock: &mut f64, ms: f64, movie: &Movie) -> u32 {
    let every = 1000.0 / f64::from(movie.swf.frame_rate.max(1.0));
    *clock += ms;
    let mut n = 0;
    while *clock >= every && n < 8 {
        *clock -= every;
        n += 1;
    }
    if n == 8 {
        *clock = 0.0;
    }
    n
}

impl IconView {
    pub fn new(movie: Arc<Movie>, rect: [f32; 4]) -> IconView {
        let mut root = Node::empty("root");
        root.enter_root_frame(&movie, 0);
        IconView { movie, root, rect, clock: 0.0 }
    }

    /// OnEnable / OnDisable (the speed icons'; the others have no such callback).
    pub fn set_enabled(&mut self, on: bool) {
        if let Some(n) = self.root.child_mut("LogoNormal") {
            n.visible = on;
        }
        if let Some(n) = self.root.child_mut("LogoDisable") {
            n.visible = !on;
        }
    }

    /// `ms` milliseconds on: the movie's frames at its frame rate (Iggy's tick).
    pub fn advance_ms(&mut self, ms: f64) {
        for _ in 0..ticks(&mut self.clock, ms, &self.movie) {
            self.advance();
        }
    }

    pub fn advance(&mut self) {
        let m = self.movie.clone();
        for c in &mut self.root.children {
            c.advance(&m);
        }
        let frames = m.swf.root.frames.len();
        if frames > 1 {
            let next = (self.root.frame + 1) % frames;
            if next == 0 {
                self.root.goto_root(&m, 0);
            } else {
                self.root.enter_root_frame(&m, next);
            }
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        let m = place(&self.movie, self.rect);
        self.root.draw(&self.movie, canvas, &m, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}

/// The tip box.
#[derive(Debug, Clone)]
pub struct TipBox {
    movie: Arc<Movie>,
    root: Node,
    /// Its IggyMenu shown (a28ef0), fullDisplayFrames.
    pub shown: bool,
    full_display_frames: i32,
    clock: f64,
}

/// The box's rectangle (6e85f0) and its frame scripts (frames 17 and 30, from 1).
const BOX_RECT: [f32; 4] = [0.0, 675.0, 942.0, 45.0];
/// The parts of the screen's width the icons and the box take (what their movies are made for: [`Movie::placed`]).
pub const ICON_SHARE: f32 = crate::special_features::ICON_SIZE / 1280.0;
pub const BOX_SHARE: f32 = BOX_RECT[2] / 1280.0;
const LOOP_FRAME: usize = 16;
const HIDE_FRAME: usize = 29;

impl TipBox {
    pub fn new(movie: Arc<Movie>) -> TipBox {
        let mut root = Node::empty("root");
        root.enter_root_frame(&movie, 0);
        TipBox { movie, root, shown: false, full_display_frames: 0, clock: 0.0 }
    }

    /// CloudUI_PlaceNm::ChangeId: shown, then OnPlay(0, text).
    pub fn play(&mut self, text: &str) {
        self.shown = true;
        let m = self.movie.clone();
        let Some(field) = self.root.path_mut("textboxmc.textbox") else {
            log::error!("GAP: the tip box movie has no textboxmc.textbox");
            return;
        };
        field.text = Some(text.to_owned());
        let width = text_field::text_width(&m, field);
        // bg.resizeBg(textWidth): its background and underline that wide plus 120.
        for path in ["bg.bgbg.bgbgbg", "bg.bgbg.bgbgbgunderline"] {
            if let Some(n) = self.root.path_mut(path) {
                n.set_width(&m, width.trunc() + 120.0);
            }
        }
        self.full_display_frames = (width.trunc() / 30.0) as i32;
    }

    /// `ms` milliseconds on while shown (the movie's frame rate).
    pub fn advance_ms(&mut self, ms: f64) {
        if !self.shown {
            self.clock = 0.0;
            return;
        }
        for _ in 0..ticks(&mut self.clock, ms, &self.movie) {
            self.advance();
        }
    }

    /// A frame while shown: the clips play on, the main timeline goes on (its scripts).
    pub fn advance(&mut self) {
        if !self.shown {
            return;
        }
        let m = self.movie.clone();
        for c in &mut self.root.children {
            c.advance(&m);
        }
        let frames = m.swf.root.frames.len().max(1);
        let next = (self.root.frame + 1) % frames;
        if next == 0 {
            self.root.goto_root(&m, 0);
        } else {
            self.root.enter_root_frame(&m, next);
        }
        match self.root.frame {
            LOOP_FRAME => {
                self.full_display_frames -= 1;
                if self.full_display_frames > 0
                    && let Some(f) = m.swf.root.label("FullDisplayStart")
                {
                    self.root.goto_root(&m, f);
                }
            }
            HIDE_FRAME => self.shown = false,
            _ => {}
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        if !self.shown {
            return;
        }
        let m = place(&self.movie, BOX_RECT);
        self.root.draw(&self.movie, canvas, &m, &ColorTransform::IDENTITY);
        canvas.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_box_shows_its_text_then_hides() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = box_path(1);
        let swf = aerugo_formats::swf::Swf::parse(&vfs.read(&path).unwrap()).unwrap();
        let movie = Movie::new(&path, swf);
        let mut b = TipBox::new(movie.clone());
        b.play("Turbo x2");
        let field = b.root.path("textboxmc.textbox").unwrap();
        assert!(text_field::text_width(&movie, field) > 50.0);
        let draws = |b: &TipBox| {
            let mut c = Canvas::new();
            b.draw(&mut c);
            !c.draws.is_empty()
        };
        // See-through on its first frame: it fades in, stays and fades out.
        assert!(!draws(&b));
        let (mut frames, mut seen) = (0, 0);
        while b.shown && frames < 400 {
            b.advance();
            frames += 1;
            seen += i32::from(draws(&b));
        }
        assert!(!b.shown && frames > 20, "{frames}");
        assert!(seen > 20 && seen >= frames - 4, "{seen} of {frames}");
    }
}
