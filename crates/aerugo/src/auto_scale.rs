//! The automatic 3D resolution: as fine as the graphics card can draw 60 times a second, and never under half. The card's
//! own time for a picture decides (the processor's does not depend on the resolution), and it changes seldom: each change makes
//! the picture's buffers anew.

/// The sizes gone through, in percent of the window's.
const STEPS: [u32; 6] = [50, 60, 70, 80, 90, 100];
/// The time between two looks, and how many good ones in a row it takes to go up again.
const LOOK_EVERY: f32 = 0.5;
const GOOD_LOOKS: u32 = 6;
/// The part of a picture's time the card may fill before it goes down, and may fill after a change.
const TOO_MUCH: f32 = 0.92;
const ROOM: f32 = 0.78;

#[derive(Debug, Clone)]
pub struct AutoScale {
    scale: u32,
    times: Vec<f32>,
    since: f32,
    good: u32,
}

impl Default for AutoScale {
    fn default() -> Self {
        AutoScale { scale: 100, times: Vec::new(), since: 0.0, good: 0 }
    }
}

impl AutoScale {
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// A picture was drawn: the card's time for it (ms), the time since the last (s) and the pictures a second to reach.
    pub fn picture(&mut self, card_ms: f32, seconds: f32, rate: f32) {
        self.times.push(card_ms);
        self.since += seconds;
        if self.since < LOOK_EVERY || self.times.len() < 5 {
            return;
        }
        // (The middle one: a scene's first pictures and a stray slow one say nothing.)
        self.times.sort_by(f32::total_cmp);
        let ms = self.times[self.times.len() / 2];
        self.times.clear();
        self.since = 0.0;
        let budget = 1000.0 / rate.max(1.0);
        // (What does not depend on the resolution counts as if it did: then the next look goes on.)
        let at = |scale: u32| ms * (scale as f32 / self.scale as f32).powi(2);
        if ms > budget * TOO_MUCH {
            self.good = 0;
            let fits = STEPS.into_iter().rev().find(|&s| s < self.scale && at(s) <= budget * ROOM);
            self.scale = fits.unwrap_or(STEPS[0]);
            return;
        }
        let next = STEPS.into_iter().find(|&s| s > self.scale);
        if next.is_some_and(|s| at(s) <= budget * ROOM) {
            self.good += 1;
            if self.good >= GOOD_LOOKS {
                self.good = 0;
                self.scale = next.unwrap_or(self.scale);
            }
        } else {
            self.good = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` at 60 pictures a second on a card that takes `full` ms at the full size.
    fn play(a: &mut AutoScale, full: f32, seconds: f32) -> Vec<u32> {
        let mut seen = vec![a.scale()];
        for _ in 0..(seconds * 60.0) as u32 {
            let ms = full * (a.scale() as f32 / 100.0).powi(2) + 0.5;
            a.picture(ms, 1.0 / 60.0, 60.0);
            if seen.last() != Some(&a.scale()) {
                seen.push(a.scale());
            }
        }
        seen
    }

    #[test]
    fn it_finds_a_size_that_fits_and_stays() {
        for full in [2.0, 10.0, 16.0, 22.0, 30.0, 40.0] {
            let mut a = AutoScale::default();
            play(&mut a, full, 20.0);
            let ms = full * (a.scale() as f32 / 100.0).powi(2) + 0.5;
            assert!(ms <= 1000.0 / 60.0, "{full} ms: {ms} at {}", a.scale());
            // Nothing goes to and fro once it has settled.
            assert_eq!(play(&mut a, full, 60.0).len(), 1, "{full} ms");
        }
        assert_eq!(play(&mut AutoScale::default(), 2.0, 5.0), [100]);
        // Hopeless: the least there is.
        let mut a = AutoScale::default();
        play(&mut a, 200.0, 10.0);
        assert_eq!(a.scale(), 50);
    }

    #[test]
    fn it_comes_back_after_a_heavy_scene() {
        let mut a = AutoScale::default();
        play(&mut a, 30.0, 5.0);
        assert!(a.scale() < 80);
        play(&mut a, 5.0, 40.0);
        assert_eq!(a.scale(), 100);
    }
}
