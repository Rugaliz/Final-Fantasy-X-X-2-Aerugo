//! The remaster's loading screen (LoadingScreen__update, 6e50a0).
//!
//! A map change asks for it. It stays clear for 1.5 seconds, fades in, holds, then fades out once nothing
//! asks for it. The twenty animation frames and the two meshes (ld00–ld19 over loadingbg) are not drawn.

/// The screen's state while a scene is opening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadingScreen {
    /// Drawn this frame (the blocking load sets this).
    pub drawing: bool,
    /// Asked for (native 025f, or a map change).
    pub asked: bool,
    /// Animation time, capped at 0.05 seconds a step.
    pub anim_time: f32,
    /// How long it has been shown.
    pub shown: f32,
    /// Which of the twenty frames, every 0.04 seconds.
    pub frame: u32,
    /// 0 waiting, 1 fading in, 2 held, 3 fading out.
    pub state: u8,
    pub alpha: f32,
}

impl Default for LoadingScreen {
    fn default() -> Self {
        Self { drawing: false, asked: false, anim_time: 0.0, shown: 0.0, frame: 0, state: 0, alpha: 0.0 }
    }
}

impl LoadingScreen {
    /// A map change activates it (graphicActivateLoadingScreen).
    pub fn activate(&mut self) {
        self.asked = true;
    }

    /// One step. `dt` is the frame's seconds.
    pub fn update(&mut self, dt: f32) {
        self.anim_time += dt.min(0.05);
        self.shown += dt;
        self.frame = (self.anim_time / 0.04) as u32 % 20;
        match self.state {
            0 => {
                self.alpha = 0.0;
                if !self.drawing && !self.asked {
                    *self = Self::default();
                    return;
                }
                if self.shown > 1.5 {
                    self.state = 1;
                }
            }
            1 => {
                self.alpha = (self.alpha + 0.8 * dt).min(0.8);
                if self.alpha >= 0.8 {
                    self.state = 2;
                } else if !self.drawing && !self.asked {
                    self.state = 3;
                }
            }
            2 => {
                if !self.drawing && !self.asked {
                    self.state = 3;
                }
            }
            _ => {
                self.alpha -= 0.8 * dt;
                if self.alpha < 0.0 {
                    *self = Self::default();
                }
            }
        }
    }

    /// Whether the original draws it: a flag is set, or the fade-out has begun.
    pub fn visible(&self) -> bool {
        self.drawing || self.asked || self.state > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_clear_for_a_second_and_a_half_then_fades_in() {
        let mut s = LoadingScreen::default();
        s.activate();
        s.update(1.5);
        assert_eq!(s.state, 0);
        assert_eq!(s.alpha, 0.0);
        s.update(0.01);
        assert_eq!(s.state, 1);
        s.update(1.0);
        assert_eq!(s.state, 2);
        assert!((s.alpha - 0.8).abs() < 1e-5);
    }

    #[test]
    fn letting_go_fades_it_out() {
        let mut s = LoadingScreen::default();
        s.activate();
        s.update(1.6);
        s.update(1.0);
        assert_eq!(s.state, 2);
        s.asked = false;
        s.update(0.0);
        assert_eq!(s.state, 3);
        s.update(1.1);
        assert_eq!(s.state, 0);
        assert!(!s.visible());
    }

    #[test]
    fn the_animation_frame_steps_every_fortieth_of_a_second() {
        let mut s = LoadingScreen::default();
        s.activate();
        s.update(0.04);
        assert_eq!(s.frame, 1);
        for _ in 0..19 {
            s.update(0.04);
        }
        assert_eq!(s.frame, 0);
    }
}
