//! The screen effect channels: five timed effects the scripts start (fades to and from black and white, a
//! colour fade, a colour filter, motion blur and the accumulation trail), stepped once a frame. Each frame the
//! running channels hand the remaster's screen fade their colour, alpha and blend flags (one fade pass each, in
//! channel order); the motion blur and accumulation switches go to the post-processing.
//!
//! Channel bytes as the original keeps them: mode, red, green, blue, then four shorts: frames left, value, target,
//! step. A channel runs while its bit of the active mask is set; it stops when its frames left reach 0.

/// One channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Channel {
    pub mode: u8,
    pub rgb: [u8; 3],
    pub count: i16,
    pub value: i16,
    pub target: i16,
    pub step: i16,
}

/// One fade pass handed to the remaster this frame: colour (0–1), alpha (the original's scale: 1 = 127/127,
/// white fades go up to 255/127) and the blend flags (0 normal, 0x10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FadePass {
    pub rgb: [f32; 3],
    pub alpha: f32,
    pub flags: u32,
}

/// The five channels: 0 accumulation alpha, 1 motion blur, 2 colour fade, 3 colour filter, 4 black and white
/// fades.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScreenFx {
    /// Bit i: channel i is running.
    pub active: u32,
    pub channels: [Channel; 5],
    /// The motion blur is on, at this strength (value / 128).
    pub motion_blur: Option<f32>,
    /// It was (re)started: the next frame is only kept, not blended (MotionBlur's +0x59), and whether the frame at
    /// hand is such a one.
    pub motion_blur_start: bool,
    pub motion_blur_skip: bool,
    /// The accumulation trail draws from the current frame (4019: [12ffae4]). The original reads it in the
    /// accumulation channel's step (82c0c0 mode 0: with it, or on the 512 wide screen every frame outside the
    /// pause has, the film mode's ratio is kept) and clears it each frame (82ce90): nothing needs it here.
    pub accumulation_current: bool,
    /// The accumulation alpha the trail last took (401a).
    pub accumulation_alpha: Option<i16>,
    /// The post manager's accumulation flags as the scripts and the frames leave them: a capture of the frame
    /// asked for (4019: Sg_AccSetCurrent; taken by the next frame drawn), and the blend on (from 4019 until,
    /// after a frame's blend, the alpha channel's count is 0).
    pub accumulation_capture: bool,
    pub accumulation_on: bool,
    /// The captures so far (a drawn frame that has not seen this number yet copies itself to the history).
    pub accumulation_captures: u32,
    /// This frame's blend of the history over the picture: the alpha channel's value / 128, while on.
    pub accumulation_blend: Option<f32>,
    /// This frame's fade passes.
    pub passes: Vec<FadePass>,
    /// The scene is 0x102 (an immediate accumulation alpha then also zeroes the step).
    pub mode_0x102: bool,
    /// The film mode's side of the channels.
    pub film: FilmFade,
}

/// The fade the remaster's film overlay follows (82c0c0 with the film mode on, [12fb8f0]): the channels that
/// fade the picture keep how far the overlay is faded with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilmFade {
    /// The film mode is on ([12fb8f0]).
    pub on: bool,
    /// The mode of the channel that last moved the overlay (DAT c496d0); none: −1.
    pub mode: i32,
    /// A fade has set the ratio ([12ffae8]).
    pub seen: bool,
    /// The accumulation's count ran out once: its ratio runs the other way ([12ffaec]).
    pub reversed: bool,
    /// The accumulation's count when it took the overlay ([12ffaf0]).
    pub from: i32,
    /// How far the overlay is faded ([12ffaf4]).
    pub ratio: f32,
}

impl Default for FilmFade {
    fn default() -> FilmFade {
        FilmFade { on: false, mode: -1, seen: false, reversed: false, from: 0, ratio: 0.0 }
    }
}

impl FilmFade {
    /// 822410: the mode off and its fade forgotten (the accumulation's count stays).
    pub fn reset(&mut self) {
        *self = FilmFade { from: self.from, ..FilmFade::default() };
    }
}

impl ScreenFx {
    /// Fade in from (`fade_in`) or out to black, or white (`white`), over `frames` (4004–4007).
    pub fn fade(&mut self, frames: i16, fade_in: bool, white: bool) {
        self.active |= 0x10;
        let ch = &mut self.channels[4];
        ch.mode = if fade_in { u8::from(white) * 2 + 2 } else { u8::from(white) * 2 + 3 };
        ch.count = frames;
        ch.value = frames;
        ch.target = -1;
        ch.rgb = [0xFF, 0xFF, 0xFF];
    }

    /// A colour fade from the colour to clear over `frames` (4003).
    pub fn colour_fade(&mut self, frames: i16, rgb: [u8; 3]) {
        self.active |= 4;
        let ch = &mut self.channels[2];
        ch.count = frames;
        ch.value = frames;
        ch.rgb = rgb;
        ch.mode = 6;
    }

    /// A colour filter at strength `value` (0 turns it off at the next frame): mode 7 (4008) or 8 (4009).
    pub fn filter(&mut self, rgb: [u8; 3], value: i16, mode: u8) {
        self.active |= 8;
        let ch = &mut self.channels[3];
        ch.mode = 7;
        if value == 0 {
            ch.count = 0;
        } else {
            ch.rgb = rgb;
            ch.value = value;
            ch.count = 1;
        }
        if mode == 8 {
            ch.mode = 8;
        }
    }

    /// Turn the colour filter off at the next frame (400c).
    pub fn filter_off(&mut self) {
        self.channels[3].count = 0;
    }

    /// Motion blur at `value` / 128, or off (400a).
    pub fn blur(&mut self, value: i16) {
        self.active |= 2;
        let ch = &mut self.channels[1];
        ch.mode = 1;
        if value == 0 {
            ch.count = 0;
            ch.value = 0;
            self.motion_blur = None;
        } else {
            ch.count = 1;
            ch.value = value;
            self.motion_blur = Some(f32::from(value) * 0.0078125);
            self.motion_blur_start = true;
        }
    }

    /// The accumulation alpha moves to `alpha` over `frames` (at once when 0) (401a).
    pub fn accumulation(&mut self, alpha: i16, frames: i16) {
        let scene_0x102 = self.mode_0x102;
        self.active |= 1;
        let ch = &mut self.channels[0];
        ch.mode = 0;
        ch.count = frames;
        if frames == 0 {
            ch.value = alpha;
            if scene_0x102 {
                ch.step = 0;
            }
        } else {
            let d = (i32::from(ch.value) - i32::from(alpha)).abs();
            ch.step = ((d / i32::from(frames)) as i16).max(1);
            ch.target = alpha;
        }
        if ch.value != 0 && ch.count == 0 {
            ch.count = 1;
        }
        self.accumulation_alpha = Some(ch.value);
    }

    /// Clear every channel.
    pub fn clear(&mut self) {
        self.channels = Default::default();
        self.active = 0;
    }

    /// Sg_AccSetCurrent (4019): the frame is captured and the blend goes on.
    pub fn accumulation_set_current(&mut self) {
        self.accumulation_current = true;
        self.accumulation_capture = true;
        self.accumulation_on = true;
    }

    /// One frame: the channels stepped with the fade passes for this frame, then the accumulation as the
    /// frame's render takes it (PhyreScene's frame: the capture when asked for; while on, the history blended
    /// at the alpha's value / 128, and off after it once the alpha's count is 0).
    pub fn frame(&mut self) {
        self.step_channels();
        self.motion_blur_skip = std::mem::take(&mut self.motion_blur_start);
        if !self.passes.is_empty() || self.motion_blur.is_some() {
            log::trace!(
                "screen: passes {:?} motion blur {:?}",
                self.passes.iter().map(|p| (p.rgb, p.alpha, p.flags)).collect::<Vec<_>>(),
                self.motion_blur
            );
        }
        if std::mem::take(&mut self.accumulation_capture) {
            self.accumulation_captures = self.accumulation_captures.wrapping_add(1);
        }
        self.accumulation_blend =
            self.accumulation_on.then(|| f32::from(self.channels[0].value) * 0.007_812_5);
        if self.accumulation_on && self.channels[0].count == 0 {
            self.accumulation_on = false;
        }
        if self.accumulation_blend.is_some() || self.accumulation_on {
            log::trace!(
                "screen: accumulation capture {} blend {:?} (value {}, count {}, on {})",
                self.accumulation_captures,
                self.accumulation_blend,
                self.channels[0].value,
                self.channels[0].count,
                self.accumulation_on
            );
        }
    }

    /// The channels stepped, with the fade passes for this frame.
    fn step_channels(&mut self) {
        self.passes.clear();
        if self.active == 0 {
            return;
        }
        let mut reset_accumulation = false;
        for i in 0..5 {
            let bit = 1u32 << i;
            if self.active & bit == 0 {
                continue;
            }
            let ch = &mut self.channels[i];
            if ch.count == 0 {
                self.active &= !bit;
                continue;
            }
            let rgb = ch.rgb.map(|v| f32::from(v) * 0.00390625);
            let count = i32::from(ch.count);
            let value = i32::from(ch.value);
            let pass = |alpha: f32, flags: u32| FadePass { rgb, alpha, flags };
            match ch.mode {
                0 => {
                    ch.count -= 1;
                    if ch.target != ch.value {
                        if ch.value < ch.target {
                            ch.value = ch.value.wrapping_add(ch.step);
                            if ch.target < ch.value {
                                ch.value = ch.target;
                            }
                        } else {
                            ch.value = ch.value.wrapping_sub(ch.step);
                            if ch.value < ch.target {
                                ch.value = ch.target;
                            }
                        }
                    }
                    if ch.value != 0 && ch.count == 0 {
                        ch.count = 1;
                    }
                    self.accumulation_alpha = Some(ch.value);
                    // (Only on a frame Sg_AccSetCurrent ran, or with the 512 wide screen every frame has
                    // outside the pause: [23cbbe4] from the table c494ac by [12fb8fb].)
                    let film = &mut self.film;
                    if film.on {
                        if film.mode == -1 {
                            film.from = i32::from(ch.count);
                        }
                        film.seen = true;
                        if ch.count < 2 {
                            film.reversed = true;
                            film.mode = -1;
                        } else {
                            film.mode = i32::from(ch.mode);
                            let part = f32::from(ch.count) / film.from as f32;
                            film.ratio = if film.reversed { 1.0 - part } else { part };
                        }
                    }
                }
                2 => {
                    ch.count -= 1;
                    let a = 1.0 - (0x7F - (i32::from(ch.count) * 0x7F) / value) as f32 / 127.0;
                    self.passes.push(FadePass { rgb: [0.0; 3], alpha: a, flags: 0 });
                    reset_accumulation = true;
                }
                3 => {
                    ch.count -= 1;
                    let a = if ch.count == 0 {
                        ch.count = 1;
                        0
                    } else {
                        (i32::from(ch.count) * 0x7F) / value
                    };
                    self.passes.push(FadePass { rgb: [0.0; 3], alpha: 1.0 - a as f32 / 127.0, flags: 0 });
                }
                4 => {
                    let a = (count * 0xFF) / value;
                    self.passes.push(pass(a as f32 / 127.0, 0));
                    if self.film.on {
                        self.film.ratio = a as f32 / 255.0;
                        self.film.mode = if ch.count < 3 { -1 } else { i32::from(ch.mode) };
                        self.film.seen = true;
                    }
                    ch.count -= 1;
                }
                5 => {
                    ch.count -= 1;
                    let a = if ch.count == 0 {
                        ch.count = 1;
                        0xFF
                    } else {
                        0xFF - (i32::from(ch.count) * 0xFF) / value
                    };
                    self.passes.push(pass(a as f32 / 127.0, 0));
                    if self.film.on {
                        self.film.mode = i32::from(ch.mode);
                        self.film.ratio = a as f32 / 255.0;
                    }
                }
                6 => {
                    self.passes.push(pass(((count * 0x7F) / value) as f32 / 127.0, 0));
                    ch.count -= 1;
                }
                7 => {
                    // (With the film mode on the channel's value is cleared first.)
                    if self.film.on {
                        ch.value = 0;
                    }
                    self.passes.push(pass(f32::from(ch.value) / 127.0, 0));
                }
                8 => self.passes.push(pass(value as f32 / 127.0, 0x10)),
                _ => {}
            }
            if std::mem::take(&mut reset_accumulation) {
                self.accumulation(0, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_out_to_black_goes_dark_and_holds() {
        let mut fx = ScreenFx::default();
        fx.fade(4, false, false);
        let mut alphas = vec![];
        for _ in 0..6 {
            fx.frame();
            alphas.push(fx.passes.first().map(|p| p.alpha));
        }
        // Count 3, 2, 1 → 0x7f·count/4 → 95, 63, 31; then held black.
        let expect = [1.0 - 95.0 / 127.0, 1.0 - 63.0 / 127.0, 1.0 - 31.0 / 127.0, 1.0, 1.0, 1.0];
        for (a, e) in alphas.iter().zip(expect) {
            assert!((a.unwrap() - e).abs() < 1e-6, "{alphas:?}");
        }
    }

    #[test]
    fn a_fade_in_from_black_clears_and_stops() {
        let mut fx = ScreenFx::default();
        fx.fade(2, true, false);
        fx.frame();
        assert!((fx.passes[0].alpha - (1.0 - (0x7F - 0x3F) as f32 / 127.0)).abs() < 1e-6);
        fx.frame();
        assert_eq!(fx.passes[0].alpha, 0.0);
        fx.frame();
        assert!(fx.passes.is_empty());
        assert_eq!(fx.active & 0x10, 0);
    }

    #[test]
    fn a_filter_holds_until_turned_off() {
        let mut fx = ScreenFx::default();
        fx.filter([0x80, 0x40, 0], 64, 7);
        for _ in 0..3 {
            fx.frame();
            assert_eq!(fx.passes, [FadePass { rgb: [0.5, 0.25, 0.0], alpha: 64.0 / 127.0, flags: 0 }]);
        }
        fx.filter_off();
        fx.frame();
        assert!(fx.passes.is_empty());
    }
}
