//! What an event leaves the player to do, for a host that runs a scene to its end unseen (Aerugo's own).

use super::{Event, msg_to};

/// Who has the next move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    /// The player walks.
    Free,
    /// A scene runs (or the game is between two).
    Scene,
    /// The game asks the player: a choice, a number, a menu, a battle, or a game of its own.
    #[default]
    Asks,
}

/// The events before a game starts (the memory card check, the attract demo, the title).
const BEFORE_A_GAME: [&str; 3] = ["memochek", "loopdemo", "test20"];
/// Scripts that are a game of their own (the Jecht Shot, a chocobo's race, a pushed stone) read the directions or the stick
/// all the time: for this many steps after it they still are one. (Presses alone nearly every scene reads.)
const READ_LATELY: u64 = 10;

impl Event {
    pub fn flow(&self) -> Flow {
        let st = &self.state;
        let asked = st.windows.iter().any(|w| matches!(w.atel_state, 1 | 2) && w.mode & 0x62 != 0);
        // (Blitzball is played with the player's control off.)
        let own_game = self.name.contains("bltz") || BEFORE_A_GAME.contains(&self.name.as_str());
        let reason = [
            (st.battle.is_some(), "a battle"),
            (st.menu.is_some(), "a menu"),
            (asked || msg_to::waiting(st) == 2, "a choice"),
            (own_game, "a game of its own"),
            (!st.user_control && self.is_steered(), "the directions"),
        ];
        if let Some((_, reason)) = reason.iter().find(|r| r.0) {
            log::trace!("the player is asked: {reason}");
            Flow::Asks
        } else if st.user_control {
            Flow::Free
        } else {
            Flow::Scene
        }
    }

    fn is_steered(&self) -> bool {
        let asked = self.state.steering_read.get();
        asked > 0 && self.state.ticks_run < asked + READ_LATELY
    }

    /// The buttons that take the scene on, when it waits for them: a message's, or those a script waits for.
    pub fn awaits_press(&self) -> Option<u32> {
        let (at, buttons) = self.state.press_awaited;
        if at > 0 && self.state.ticks_run <= at + 1 {
            return Some(buttons);
        }
        self.state.windows.iter().any(|w| w.atel_state == 2).then_some(0x20)
    }

    /// Whether a script read the presses in the last step.
    pub fn reads_presses(&self) -> bool {
        let read = self.state.presses_read.get();
        read > 0 && self.state.ticks_run <= read + 1
    }

    /// A movie plays.
    pub fn movie_plays(&self) -> bool {
        self.state.movie.as_ref().is_some_and(|m| m.playing)
    }
}
