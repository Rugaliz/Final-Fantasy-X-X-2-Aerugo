//! The remaster's special features on the game screen: their state ([`SpecialFeatures`], the original's globals:
//! kept across maps), their icons and tip box (the movies of [`aerugo_sim::flash::features`]), Turbo's speed and
//! mute. Trace: re/spec/escmenu.md ("Special features in the game").

use std::sync::Arc;

use aerugo_sim::flash::Movie;
use aerugo_sim::flash::features::{BOX_SHARE, DIR, ICON_SHARE, IconView, TipBox, box_path};
use aerugo_sim::special_features::{Ask, Game, ICONS, SpecialFeatures, icon_rect};
use aerugo_sim::ui2d::Canvas;
use aerugo_vfs::Vfs;

#[derive(Debug, Default)]
pub struct Features {
    pub state: SpecialFeatures,
    /// The icon movies read once (by icon), the icons made (6f7970: made when shown, freed when hidden).
    movies: Vec<Option<Arc<Movie>>>,
    icons: Vec<Option<IconView>>,
    tip: Option<TipBox>,
    loaded: bool,
}

fn read(vfs: &Vfs, path: &str, screen_share: f32) -> Option<Arc<Movie>> {
    match vfs
        .read(path)
        .map_err(|e| e.to_string())
        .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
    {
        Ok(swf) => Some(Movie::placed(path, swf, screen_share)),
        Err(e) => {
            log::error!("GAP: the special features' movie {path} did not read: {e}");
            None
        }
    }
}

impl Features {
    /// The movies (the icon panel 6f77f0, the tip box 6e8690, made with the game).
    pub fn load(&mut self, vfs: &Vfs, language_type: u32) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.state.boot();
        self.movies =
            ICONS.iter().map(|(name, _)| read(vfs, &format!("{DIR}/{name}.swf"), ICON_SHARE)).collect();
        self.icons = vec![None; ICONS.len()];
        self.tip = read(vfs, &box_path(language_type), BOX_SHARE).map(TipBox::new);
    }

    /// Whether the tip box was made (ChangeId's answer).
    pub fn tips_up(&self) -> bool {
        self.tip.is_some()
    }

    /// The scene update's part: the keys newly pressed, then the icons made or freed as the state has them.
    pub fn frame(&mut self, pressed: u32, game: &Game) {
        self.state.frame(pressed, game);
        self.sync_icons();
    }

    fn sync_icons(&mut self) {
        for (k, &(_, place)) in ICONS.iter().enumerate() {
            match (self.state.icons[k], self.icons[k].is_some()) {
                (true, false) => {
                    self.icons[k] = self.movies[k].clone().map(|m| IconView::new(m, icon_rect(place)));
                }
                (false, true) => self.icons[k] = None,
                _ => {}
            }
        }
    }

    /// What the features asked this frame, the box's and icons' parts done here; the rest (the mute) returned.
    /// `text` gives a LocKit line.
    pub fn take_asks(&mut self, text: impl Fn(usize) -> String) -> Vec<bool> {
        let mut mutes = Vec::new();
        for a in std::mem::take(&mut self.state.asks) {
            match a {
                Ask::Tip(line) => {
                    if let Some(t) = &mut self.tip {
                        t.play(&text(usize::from(line)));
                    }
                }
                Ask::IconEnabled(k, on) => {
                    if let Some(Some(v)) = self.icons.get_mut(k) {
                        v.set_enabled(on);
                    }
                }
                Ask::Mute(on) => mutes.push(on),
            }
        }
        mutes
    }

    /// The movies' frames, `ms` milliseconds on (Iggy's tick at each movie's frame rate).
    pub fn advance(&mut self, ms: f64) {
        for v in self.icons.iter_mut().flatten() {
            v.advance_ms(ms);
        }
        if let Some(t) = &mut self.tip {
            t.advance_ms(ms);
        }
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        if self.state.icons_shown {
            for v in self.icons.iter().flatten() {
                v.draw(canvas);
            }
        }
        if let Some(t) = &self.tip {
            t.draw(canvas);
        }
    }
}
