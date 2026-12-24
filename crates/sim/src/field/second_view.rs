//! The characters seen by a second camera, laid over the picture (PhyreScene::RenderMF152Related 653230): Anima's two summonings show
//! the summoner that way while the aeon comes. The remaster draws the characters alone from there, before black, and lays that over the
//! finished frame.

/// How much of the picture under it is left at the least, and how fast it goes there and back.
const LEAST: f32 = 0.45;
const GOES: f32 = 0.05;
const COMES_BACK: f32 = 0.01;

#[derive(Debug, Clone, PartialEq)]
pub struct SecondView {
    /// Screen slot 1 is on.
    pub on: bool,
    pub eye: [f32; 3],
    pub focus: [f32; 3],
    /// How much of the picture under it is left (PhyreScene +0x4f0), and whether that grows again (+0x4f4).
    left: f32,
    back: bool,
}

impl Default for SecondView {
    fn default() -> SecondView {
        SecondView { on: false, eye: [0.0; 3], focus: [0.0; 3], left: 1.0, back: false }
    }
}

impl SecondView {
    /// One drawn frame.
    pub fn step(&mut self) {
        if !self.on {
            self.back = false;
            return;
        }
        if !self.back {
            self.left -= GOES;
        }
        if self.left < LEAST {
            self.back = true;
        }
        if self.back {
            self.left += COMES_BACK;
        }
        self.left = self.left.min(1.0);
    }

    /// The eye, the focus and how strongly the view lies over the picture, while it is on.
    pub fn shown(&self) -> Option<([f32; 3], [f32; 3], f32)> {
        self.on.then_some((self.eye, self.focus, 1.0 - self.left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_fast_and_goes_slowly() {
        let mut v = SecondView { on: true, ..SecondView::default() };
        let seen: Vec<f32> = (0..80)
            .map(|_| {
                v.step();
                v.shown().unwrap().2
            })
            .collect();
        let most = seen.iter().copied().fold(0.0, f32::max);
        let at = seen.iter().position(|&w| w == most).unwrap();
        assert!((0.5..0.6).contains(&most) && (10..=12).contains(&at), "{most} at {at}");
        assert_eq!(seen[79], 0.0);
        v.on = false;
        v.step();
        assert_eq!(v.shown(), None);
    }
}
