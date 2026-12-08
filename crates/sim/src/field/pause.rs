//! The pause (Start): AtelCtrl's request (873620, in the event step), the menu start it becomes (821750, then
//! 820750 → TOMenuOpen → TkMenuStart: a 0x1000000 mode only marks the pause asked, 8aae00), and the pause's own
//! frames (8ab340, from PhyreScene's update): the sound effects paused, the pause movie shown, sixteen frames down,
//! held until Start, sixteen frames back, then the game goes on. While it pauses the main loop skips the field
//! (Sg_MainLoop with [1340828]). Trace: re/spec/pause.md.

use super::FieldState;
use crate::workers::{holds, message, play, state};

/// The menu mode AtelCtrl asks for (its low bit set when the game pauses itself, never on PC).
pub const MODE: u32 = 0x4100_0000;
/// TkMenuStart's mark of a pause.
const PAUSE_BIT: u32 = 0x0100_0000;
/// Start in the pad words.
pub const START: u32 = 0x800;
/// AtelCtrl's wait after a refusal before Start counts again.
const COOLDOWN: i32 = 0xc;
/// The pause's level: it starts high, runs down to the bottom and waits there, then back up.
const LEVEL_TOP: i32 = 0x80;
const LEVEL_BOTTOM: i32 = 0x40;
const LEVEL_STEP: i32 = 4;
/// The sound commands of the pause (821cc0 → iMusicTempoDirect): the voice layer's state word, the sound
/// effects' pause.
const SOUND_VOICE_STATE: u32 = 0x08;
const SOUND_EFFECTS_PAUSE: u32 = 0x3a;

/// What the pause tells its movie (the host's pause screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// showPause(word), the movie on.
    Show(&'static str),
    /// hidePause.
    Hide,
    /// The movie off (the pause is over).
    Off,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pause {
    /// AtelCtrl: Start seen and waiting for the gates ([1327138]), and the frames before it may count
    /// ([132713c]).
    pub start_pending: bool,
    pub cooldown: i32,
    /// A pause the game asked for itself ([1330873]; its source, the sound error status, is never set on PC).
    pub self_asked: bool,
    /// The menu asked for (821750's [12fbc38]), taken at the end of the main loop's frame.
    pub requested: Option<u32>,
    /// [1340850] the pause asked, [134084c] begun, [1340828] pausing (the field held).
    pub asked: bool,
    pub begun: bool,
    pub pausing: bool,
    /// [1340838] the level and [134083c] its step.
    pub level: i32,
    pub step: i32,
    /// [12fb8ec]: the sound's pause state (0 on, 2 paused).
    pub sound: u8,
    /// The movie's calls this frame, for the host.
    pub calls: Vec<Call>,
}

/// What AtelCtrl reads besides the pause's own state.
#[derive(Debug, Clone, Copy)]
pub struct Gates {
    /// The pad's new presses and the buttons held ([13270d0], [13270c0]).
    pub pressed: u32,
    pub held: u32,
    /// A battle running or asked for (780c90).
    pub battle: bool,
    /// The event effect loader is idle (8633a0 gives 5 only for state 0).
    pub effect_idle: bool,
    /// The field script has a full worker (86c510: header +0x36 actors less the +0x14, +0x16 and +0x1c ones).
    pub full_workers: bool,
    /// The scene is read (76ed10: the host steps the field only once its event is open).
    pub not_loading: bool,
}

/// AtelCtrl's pause part: Start (alone, newly pressed) asks for the pause when the field lets the player act.
pub fn ctrl(g: &mut FieldState, gates: Gates) {
    // [1326b80] (86c200): the event effect loader's request (1 a load asked, 4 done), 3 while a menu is up, 6 after.
    let field_state = g.effects.request;
    let s = &mut g.workers.sys;
    let p = &mut g.pause;
    s.play &= !play::MENU_OPENED;
    let mut cooldown = p.cooldown;
    if cooldown != 0 {
        cooldown -= 1;
        p.cooldown = cooldown;
    }
    let mut asked_by_game = false;
    fn refuse(p: &mut Pause, wait: i32) {
        p.start_pending = false;
        p.cooldown = wait;
    }
    let on = s.state & state::ON != 0;
    if !on {
        cooldown = COOLDOWN;
        refuse(p, COOLDOWN);
    }
    if gates.pressed & 0xfff == START && gates.held & 0xfff == START && cooldown == 0 {
        p.start_pending = true;
    }
    let counting = s.state & state::COUNT_FRAMES != 0;
    if !counting {
        refuse(p, COOLDOWN);
    }
    // (76f060, a PC stub, gives 0.)
    let mut ok = on && counting;
    if gates.battle || s.holds & holds::BATTLE_END != 0 {
        refuse(p, COOLDOWN);
        ok = false;
    }
    if !gates.effect_idle {
        refuse(p, COOLDOWN);
        ok = false;
    }
    if s.holds & holds::BATTLE_MUSIC != 0 || s.message & message::MESSAGE_UP != 0 {
        refuse(p, COOLDOWN);
        ok = false;
    }
    if !gates.full_workers {
        refuse(p, 0);
        ok = false;
    }
    if (1..=3).contains(&field_state) {
        refuse(p, COOLDOWN);
        ok = false;
    }
    let play_word = s.play;
    if play_word & play::SAVE_CHECKED == 0 {
        refuse(p, COOLDOWN);
        ok = false;
    }
    if play_word & play::MENU_ALLOWED == 0 {
        refuse(p, 0);
        ok = false;
    }
    if play_word & play::MAP_CHANGE_ASKED == 0 {
        // (777e80, the sound error's pause, is never set on PC: no pause the game asks for itself.)
        let sound_error = false;
        if ok && !p.start_pending && !p.self_asked && sound_error {
            asked_by_game = true;
            p.start_pending = true;
            p.self_asked = true;
        }
    } else {
        refuse(p, COOLDOWN);
        ok = false;
    }
    let development = s.development_mode != 0;
    if gates.not_loading {
        // (No request: Start stays pending and the wait as it is.)
        if !(ok && !development) || !p.start_pending {
            return;
        }
        p.requested = Some(MODE | u32::from(asked_by_game));
        s.play |= play::MENU_OPENED;
    }
    p.cooldown = COOLDOWN;
    p.start_pending = false;
}

/// The main loop's menu request at the end of its frame (820750 → TOMenuOpen → TkMenuStart): a pause's mode marks
/// the pause asked. (TOMenuOpen's gate [c5a084] is never written at run time and stays 1; a battle running
/// refuses.)
pub fn take_request(g: &mut FieldState, battle: bool) {
    let Some(mode) = g.pause.requested.take() else { return };
    if battle {
        return;
    }
    if mode & PAUSE_BIT != 0 {
        g.pause.asked = true;
    }
}

/// The pause's frame (8ab340), while it is asked; `start`: Start newly pressed (the PC input's own word).
pub fn frame(g: &mut FieldState, start: bool) {
    let language = g.language_type.unwrap_or(0);
    if g.workers.sys.play & play::SAVE_CHECKED == 0 {
        return;
    }
    if !g.pause.begun {
        // 8ab3d0: the free camera switched on (640e20 → 6803a0: it takes the scene's view). That is how the
        // main loop holds: while it is on 6411e0 gives 2 and Sg_MainLoop only sets the distortion's flag (642f80)
        // and returns, which the pause's hold here is. Whether anything moves that camera in the release is not
        // traced (its other reader is the Esc menu's cursor clip, FFEscMenu::update). The sound pauses, the movie
        // shows its word.
        sound_pause(g, true);
        let p = &mut g.pause;
        p.calls.push(Call::Show(crate::flash::pause::word(language)));
        p.begun = true;
        p.pausing = true;
        p.level = LEVEL_TOP;
        p.step = -LEVEL_STEP;
    }
    let p = &mut g.pause;
    if p.level == LEVEL_BOTTOM && start {
        p.calls.push(Call::Hide);
        p.level = LEVEL_BOTTOM;
        p.step = LEVEL_STEP;
    }
    p.level += p.step;
    if p.level < LEVEL_BOTTOM {
        p.level = LEVEL_BOTTOM;
    } else if p.level >= LEVEL_TOP {
        // 8ab2d0: over (the paused time is not counted: the host's play time stops with the field).
        p.begun = false;
        p.asked = false;
        p.pausing = false;
        sound_pause(g, false);
        g.pause.calls.push(Call::Off);
    }
}

/// 821cc0: the sound pauses (or goes on), once per change and only while the pause has not begun.
fn sound_pause(g: &mut FieldState, on: bool) {
    let p = &mut g.pause;
    let from = if on { 0 } else { 2 };
    if p.sound != from || p.begun {
        return;
    }
    p.sound = if on { 2 } else { 0 };
    let arg = i32::from(on);
    g.sound.cmd(SOUND_VOICE_STATE, [arg, 0, 0, 0]);
    g.sound.cmd(SOUND_EFFECTS_PAUSE, [arg, 0, 0, 0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paused_field() -> FieldState {
        let mut g = FieldState::default();
        g.workers.sys.play = play::SAVE_CHECKED | play::MENU_ALLOWED;
        g.workers.sys.state = state::ON | state::COUNT_FRAMES;
        g
    }

    fn gates(pressed: u32) -> Gates {
        Gates {
            pressed,
            held: pressed,
            battle: false,
            effect_idle: true,
            full_workers: true,
            not_loading: true,
        }
    }

    #[test]
    fn start_pauses_and_start_again_resumes() {
        let mut g = paused_field();
        ctrl(&mut g, gates(START));
        assert_eq!(g.pause.requested, Some(MODE));
        take_request(&mut g, false);
        assert!(g.pause.asked);
        frame(&mut g, false);
        assert_eq!(g.pause.calls, vec![Call::Show("pause")]);
        assert!(g.pause.pausing);
        assert_eq!(g.sound.cmds.len(), 2);
        // Down to the bottom in sixteen frames; Start before that is not taken.
        for _ in 0..15 {
            frame(&mut g, true);
        }
        assert_eq!(g.pause.level, LEVEL_BOTTOM);
        assert_eq!(g.pause.calls.len(), 1);
        frame(&mut g, true);
        assert_eq!(g.pause.calls[1], Call::Hide);
        for _ in 0..15 {
            frame(&mut g, false);
        }
        assert!(!g.pause.pausing && !g.pause.asked);
        assert_eq!(g.pause.calls[2], Call::Off);
        assert_eq!(g.sound.cmds.len(), 4);
    }

    #[test]
    fn start_with_another_button_or_a_message_up_does_not_pause() {
        let mut g = paused_field();
        ctrl(&mut g, gates(START | 0x20));
        assert_eq!(g.pause.requested, None);
        g.workers.sys.message |= message::MESSAGE_UP;
        ctrl(&mut g, gates(START));
        assert_eq!(g.pause.requested, None);
    }

    #[test]
    fn no_pause_while_an_effect_loads_or_a_menu_is_up() {
        for (state, pauses) in [(1, false), (2, false), (3, false), (4, true), (6, true), (0, true)] {
            let mut g = paused_field();
            g.effects.request = state;
            ctrl(&mut g, gates(START));
            assert_eq!(g.pause.requested.is_some(), pauses, "field state {state}");
        }
    }
}
