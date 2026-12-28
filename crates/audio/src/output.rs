//! What is done to the finished mix for the way it is heard (Aerugo's own settings; plain stereo is the game's): the two
//! sides brought together for headphones, a stereo mix spread over five speakers, and the night mode's smaller range.

use std::collections::VecDeque;

/// The most channels an output has: front left and right, centre, bass, back left and right (SDL's order for 5.1).
pub const CHANNELS: usize = 6;
pub type Frame = [f32; CHANNELS];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Output {
    #[default]
    Stereo,
    Headphones,
    Surround,
}

/// A first-order low pass.
#[derive(Debug, Clone, Copy)]
struct LowPass {
    share: f32,
    value: f32,
}

impl LowPass {
    fn new(cutoff: f32, rate: u32) -> LowPass {
        LowPass { share: 1.0 - (-std::f32::consts::TAU * cutoff / rate as f32).exp(), value: 0.0 }
    }

    fn next(&mut self, v: f32) -> f32 {
        self.value += (v - self.value) * self.share;
        self.value
    }
}

/// A delay of whole frames.
#[derive(Debug, Clone)]
struct Delay(VecDeque<[f32; 2]>);

impl Delay {
    fn new(seconds: f32, rate: u32) -> Delay {
        Delay(std::iter::repeat_n([0.0; 2], (seconds * rate as f32).round() as usize).collect())
    }

    fn next(&mut self, v: [f32; 2]) -> [f32; 2] {
        self.0.push_back(v);
        self.0.pop_front().unwrap_or(v)
    }
}

/// Speakers are heard by both ears, headphones by one each: what is hard on one side sounds as if it were in that ear. So a
/// part of each side's lower half goes to the other ear, as much later as sound takes around the head, and is taken from its
/// own: what is in the middle stays as it is.
#[derive(Debug, Clone)]
struct Crossfeed {
    low: [LowPass; 2],
    delay: Delay,
}

const CROSS: f32 = 0.3;

impl Crossfeed {
    fn new(rate: u32) -> Crossfeed {
        Crossfeed { low: [LowPass::new(700.0, rate); 2], delay: Delay::new(0.0003, rate) }
    }

    fn next(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        let low = [self.low[0].next(l), self.low[1].next(r)];
        let late = self.delay.next(low);
        [l + CROSS * (late[1] - low[0]), r + CROSS * (late[0] - low[1])]
    }
}

/// The night mode: what is loud is taken down and what is quiet brought up, by the level of the last moments. Of 30 dB, 10
/// are left.
#[derive(Debug, Clone)]
struct Night {
    attack: f32,
    release: f32,
    level: f32,
    /// How far it is on (it glides when switched).
    on: f32,
    glide: f32,
}

const NIGHT_FROM: f32 = -30.0;
const NIGHT_RAISE: f32 = 12.0;
const NIGHT_KEEP: f32 = 1.0 / 3.0;

impl Night {
    fn new(rate: u32) -> Night {
        let share = |seconds: f32| 1.0 - (-1.0 / (seconds * rate as f32)).exp();
        Night { attack: share(0.01), release: share(0.4), level: 0.0, on: 0.0, glide: share(0.05) }
    }

    fn gain(&mut self, frame: &Frame, on: bool) -> f32 {
        let power = frame.iter().map(|v| v * v).sum::<f32>();
        let share = if power > self.level { self.attack } else { self.release };
        self.level += (power - self.level) * share;
        let target = if on { 1.0 } else { 0.0 };
        self.on += (target - self.on) * self.glide;
        if self.on < 0.001 && !on {
            self.on = 0.0;
            return 1.0;
        }
        let level = 10.0 * self.level.max(1e-9).log10();
        let change = NIGHT_RAISE - (level - NIGHT_FROM).max(0.0) * (1.0 - NIGHT_KEEP);
        10f32.powf(change * self.on / 20.0)
    }
}

/// The steps in their order, with what they remember.
#[derive(Debug, Clone)]
pub struct Shaping {
    crossfeed: Crossfeed,
    back: Delay,
    night: Night,
}

/// The mix that goes to the back: its two sides less what they have in common, quieter and a little late, so that it
/// surrounds without pulling anything behind the listener.
const BACK: f32 = 0.6;

impl Shaping {
    pub fn new(rate: u32) -> Shaping {
        Shaping { crossfeed: Crossfeed::new(rate), back: Delay::new(0.012, rate), night: Night::new(rate) }
    }

    /// The frame for the speakers, of the stereo mix and of what belongs in the middle (the voices, when there is a centre).
    pub fn next(&mut self, mix: [f32; 2], middle: f32, output: Output, night: bool) -> Frame {
        let mut frame = match output {
            Output::Stereo => [mix[0], mix[1], 0.0, 0.0, 0.0, 0.0],
            Output::Headphones => {
                let [l, r] = self.crossfeed.next(mix);
                [l, r, 0.0, 0.0, 0.0, 0.0]
            }
            Output::Surround => {
                let [l, r] = self.back.next(mix);
                [mix[0], mix[1], middle, 0.0, BACK * (l - 0.5 * r), BACK * (r - 0.5 * l)]
            }
        };
        let gain = self.night.gain(&frame, night);
        if gain != 1.0 {
            frame.iter_mut().for_each(|v| *v *= gain);
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn wave(i: usize, hz: f32) -> f32 {
        (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin()
    }

    /// The loudness (dB) of each channel over the second half of a second of `input`.
    fn levels(output: Output, night: bool, input: impl Fn(usize) -> ([f32; 2], f32)) -> [f32; CHANNELS] {
        let mut s = Shaping::new(RATE);
        let mut sum = [0.0f32; CHANNELS];
        for i in 0..2 * RATE as usize {
            let (mix, middle) = input(i);
            let f = s.next(mix, middle, output, night);
            if i >= RATE as usize {
                (0..CHANNELS).for_each(|c| sum[c] += f[c] * f[c] * 2.0 / RATE as f32);
            }
        }
        sum.map(|v| 10.0 * v.max(1e-12).log10())
    }

    #[test]
    fn stereo_is_untouched() {
        let mut s = Shaping::new(RATE);
        for i in 0..1000 {
            let mix = [wave(i, 300.0), wave(i, 500.0) * 0.3];
            assert_eq!(s.next(mix, 0.0, Output::Stereo, false), [mix[0], mix[1], 0.0, 0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn headphones_keep_the_middle_and_share_the_sides() {
        for hz in [100.0, 400.0, 2000.0] {
            let middle = levels(Output::Headphones, false, |i| ([wave(i, hz); 2], 0.0));
            assert!(middle[0].abs() < 1.5 && middle[1].abs() < 1.5, "{hz} Hz: {middle:?}");
        }
        let side = levels(Output::Headphones, false, |i| ([wave(i, 200.0), 0.0], 0.0));
        assert!(side[0] > -4.0 && (-14.0..-8.0).contains(&side[1]), "{side:?}");
        let high = levels(Output::Headphones, false, |i| ([wave(i, 6000.0), 0.0], 0.0));
        assert!(high[1] < -25.0, "{high:?}");
    }

    #[test]
    fn surround_has_voices_in_the_centre_and_no_dialogue_behind() {
        let f = levels(Output::Surround, false, |i| ([0.0; 2], wave(i, 300.0)));
        assert!(f[2].abs() < 0.1 && f[4] < -60.0 && f[3] < -60.0, "{f:?}");
        let side = levels(Output::Surround, false, |i| ([wave(i, 300.0), 0.0], 0.0));
        assert!(side[4] > side[5] + 5.0, "{side:?}");
    }

    #[test]
    fn the_night_mode_narrows_the_range() {
        let at = |db: f32, night| {
            let a = 10f32.powf(db / 20.0);
            levels(Output::Stereo, night, |i| ([wave(i, 300.0) * a, 0.0], 0.0))[0]
        };
        let (loud, quiet) = (at(0.0, true), at(-30.0, true));
        assert!(loud < -5.0 && quiet > -22.0 && loud > quiet, "{loud} {quiet}");
        assert!((loud - quiet) < 13.0, "{loud} {quiet}");
        assert!((at(-30.0, false) + 30.0).abs() < 0.1);
    }
}
