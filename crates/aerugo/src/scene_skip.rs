//! Skipping scenes (Aerugo's own): the game's scripts run to the scene's end out of sight and hearing, until the player has
//! a move again. Nothing of the scene is left out, so the story, the party and everyone's places are as if it had been
//! watched.

use aerugo_sim::field::skip::Flow;

/// Steps of the game (30 a second).
const FREE_AGAIN: u32 = 15;
const SCENE_FOR_SURE: u32 = 12;
const JUST_PRESSED: u32 = 10;
/// A skip gives up after this much of the game (a scene that waits for something it cannot give).
const LONGEST: u32 = 30 * 60 * 40;
/// Seconds cancel is held to skip a scene, and how long the line about it stays.
pub const HOLD: f32 = 0.8;
const HINT: f32 = 3.0;

/// Whether a scene is being skipped, and what is known for starting one by itself.
#[derive(Debug, Default)]
pub struct SceneSkip {
    running: bool,
    /// Steps since the player has control, since a scene runs, and in this skip.
    free: u32,
    scene: u32,
    skipped: u32,
    /// Steps since a button that talks was pressed, if one was.
    pressed: Option<u32>,
    /// The scene began with the player's press (a conversation): it is not skipped by itself.
    talked: bool,
    /// Seconds cancel has been held in a scene, and the line about it is still shown.
    held: f32,
    hint: f32,
    /// The hold was used: the button is let go before another counts.
    used: bool,
}

impl SceneSkip {
    pub fn running(&self) -> bool {
        self.running
    }

    /// The player asks for it.
    pub fn start(&mut self) {
        self.running = true;
        (self.free, self.skipped) = (0, 0);
    }

    /// A frame of `dt` seconds in which a scene is watched, with cancel `held` or not. The line about holding it stays away
    /// until cancel is pressed: who only talks and reads never sees it.
    pub fn watch(&mut self, flow: Flow, held: bool, dt: f32) {
        let again = held && !self.used;
        self.used &= held;
        if self.running && again {
            // (Pressed anew: the rest is watched.)
            self.used = true;
            self.stop();
            return;
        }
        if flow != Flow::Scene || self.running {
            (self.held, self.hint) = (0.0, 0.0);
            // (Held from before the scene, to walk slowly: it does not count in it.)
            self.used = held;
            return;
        }
        self.hint = if held && !self.used { HINT } else { (self.hint - dt).max(0.0) };
        self.held = if held && !self.used { self.held + dt } else { 0.0 };
        if self.held >= HOLD {
            self.used = true;
            self.start();
        }
    }

    /// How far the hold is (0 to 1) while the line about it is to be shown.
    pub fn hint(&self) -> Option<f32> {
        (self.hint > 0.0 && !self.running).then_some((self.held / HOLD).min(1.0))
    }

    pub fn stop(&mut self) {
        self.running = false;
        // (Not again by itself in the same scene.)
        self.talked = true;
    }

    /// `steps` of the game went by, after which `flow` holds; `pressed`: the player pressed a button that talks.
    /// `automatic`: scenes are skipped by themselves.
    pub fn observe(&mut self, flow: Flow, steps: u32, pressed: bool, automatic: bool) {
        self.pressed = if pressed { Some(0) } else { self.pressed.map(|n| n.saturating_add(steps)) };
        match flow {
            Flow::Free => {
                (self.scene, self.talked) = (0, false);
                self.free += steps;
                if self.free >= FREE_AGAIN {
                    self.running = false;
                }
            }
            Flow::Scene => {
                if self.scene == 0 {
                    self.talked = self.pressed.is_some_and(|n| n <= JUST_PRESSED);
                }
                self.free = 0;
                self.scene += steps;
                if automatic && !self.talked && !self.running && self.scene >= SCENE_FOR_SURE {
                    self.start();
                }
            }
            // (A choice in a scene: the scene goes on after it as it was.)
            Flow::Asks => {
                self.running = false;
                self.free = 0;
                self.scene = self.scene.max(1);
            }
        }
        if self.running {
            self.skipped += steps;
            if self.skipped > LONGEST {
                log::warn!("the scene does not come to an end: skipping stops");
                self.stop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_is_skipped_to_its_end() {
        let mut s = SceneSkip::default();
        s.start();
        for flow in [Flow::Scene, Flow::Free, Flow::Scene] {
            s.observe(flow, 10, false, false);
            assert!(s.running());
        }
        s.observe(Flow::Free, 14, false, false);
        assert!(s.running());
        s.observe(Flow::Free, 1, false, false);
        assert!(!s.running());
    }

    #[test]
    fn cancel_is_held_once_for_one_scene() {
        let mut s = SceneSkip::default();
        // Held while walking and into the scene: that is no wish to skip it, and nothing is said.
        s.watch(Flow::Free, true, 5.0);
        s.watch(Flow::Scene, true, 5.0);
        assert!(!s.running() && s.hint().is_none());
        // Nor is anything said until cancel is pressed; then for a while.
        s.watch(Flow::Scene, false, 0.1);
        assert!(s.hint().is_none());
        s.watch(Flow::Scene, true, HOLD * 0.1);
        assert!(s.hint().is_some_and(|far| far > 0.0));
        s.watch(Flow::Scene, false, 0.1);
        assert_eq!(s.hint(), Some(0.0));
        s.watch(Flow::Scene, false, HINT);
        assert!(s.hint().is_none());
        s.watch(Flow::Scene, true, HOLD * 0.6);
        assert!(!s.running());
        s.watch(Flow::Scene, true, HOLD * 0.6);
        assert!(s.running());
        // Still held at the next scene: not that one too.
        s.observe(Flow::Asks, 1, false, false);
        s.watch(Flow::Scene, true, 5.0);
        assert!(!s.running());
        s.watch(Flow::Scene, false, 0.1);
        s.watch(Flow::Scene, true, HOLD);
        assert!(s.running());
    }

    #[test]
    fn cancel_ends_a_skip() {
        let mut s = SceneSkip::default();
        s.watch(Flow::Scene, true, HOLD);
        s.watch(Flow::Scene, true, 0.1);
        assert!(s.running());
        s.watch(Flow::Scene, false, 0.1);
        s.watch(Flow::Scene, true, 0.1);
        assert!(!s.running());
        s.watch(Flow::Scene, true, 5.0);
        assert!(!s.running());
    }

    #[test]
    fn a_choice_or_a_battle_stops_it() {
        let mut s = SceneSkip::default();
        s.start();
        s.observe(Flow::Asks, 1, false, true);
        assert!(!s.running());
        // It goes on by itself after the choice, not by itself when it was asked for.
        s.observe(Flow::Scene, 20, true, true);
        assert!(s.running());
        let mut s = SceneSkip::default();
        s.start();
        s.observe(Flow::Asks, 1, false, false);
        s.observe(Flow::Scene, 20, false, false);
        assert!(!s.running());
    }

    #[test]
    fn by_itself_but_not_a_conversation() {
        let mut s = SceneSkip::default();
        s.observe(Flow::Free, 100, false, true);
        s.observe(Flow::Scene, 11, false, true);
        assert!(!s.running());
        s.observe(Flow::Scene, 1, false, true);
        assert!(s.running());
        let mut s = SceneSkip::default();
        s.observe(Flow::Free, 100, true, true);
        s.observe(Flow::Scene, 1, false, true);
        s.observe(Flow::Scene, 500, false, true);
        assert!(!s.running());
        // The next one is.
        s.observe(Flow::Free, 60, false, true);
        s.observe(Flow::Scene, 12, false, true);
        assert!(s.running());
        // Stopped by hand: the rest is watched.
        s.stop();
        s.observe(Flow::Scene, 100, false, true);
        assert!(!s.running());
    }
}
