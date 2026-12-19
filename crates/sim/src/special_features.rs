//! The remaster's special features (the scene update 657140's part): Turbo (6f7470, SpdCtrl_ScaleElapsedTime
//! 6f7340), Auto Battle (6f7580, 786f50), Supercharge (6f76c0), Encounter (6f75c0) and Hide HUD (0x80000), their
//! keys (6315c0's slot bits), the icon panel's seven icons (6f7700 / 6f7970 / 6f7900) and the tips they show
//! (CloudUI_PlaceNm::ChangeId 6e8770: the box movie's OnPlay). What the features change elsewhere reads this
//! state: the step speed and the sound's mute (Turbo), the walking encounters (Encounter), the battle's turns
//! (Supercharge, Auto Battle). Trace: re/spec/escmenu.md ("Special features in the game").

/// The keys' bits (the pad word's high half: [`crate::button_icons`]).
pub mod key {
    pub const TURBO: u32 = 0x10000;
    pub const AUTO_BATTLE: u32 = 0x20000;
    pub const HIDE_HUD: u32 = 0x80000;
    pub const SUPERCHARGE: u32 = 0x200000;
    pub const ENCOUNTER: u32 = 0x400000;
    pub const ALL: u32 = TURBO | AUTO_BATTLE | HIDE_HUD | SUPERCHARGE | ENCOUNTER;
}

/// An icon's side on the 1280 × 720 screen.
pub const ICON_SIZE: f32 = 43.0;

/// The icon panel's icons (6f7700: their movies, flash/<name>.swf, and places).
pub const ICONS: [(&str, u8); 7] = [
    ("speed_2", 0),
    ("speed_4", 0),
    ("invincible", 1),
    ("enemy_0", 2),
    ("enemy_1", 2),
    ("autobattle", 3),
    ("autobattle_disable", 3),
];
/// An icon's rectangle on the 720p screen (6f7970: x = place · 53 + 10, y 10, 43 × 43).
pub fn icon_rect(place: u8) -> [f32; 4] {
    [f32::from(place) * 53.0 + 10.0, 10.0, ICON_SIZE, ICON_SIZE]
}

/// Turbo's speeds by its state (c38e1c).
pub const TURBO_SPEEDS: [f32; 3] = [1.0, 2.0, 4.0];

/// The events with no Turbo (6f6fa0's table b4bf74), and the one with none outside battle at story 0x71c–0x721.
const NO_TURBO_EVENTS: [i32; 3] = [0x3e, 0x163, 0x181];
const NO_TURBO_EVENT_STORY: (i32, std::ops::RangeInclusive<u16>) = (0x118, 0x71c..=0x721);
/// The events where the features are reset and left alone (657140: the title's and the ending's).
const RESET_EVENTS: [i32; 3] = [0x17, 0x15c, 0x15d];
/// The magic files a battle plays without Turbo (6f6ff0; not while the battle menu is up: [23cc08c] and the
/// command window shown, [c58ef8] 1 through 89b590).
fn turbo_free_magic(id: u32) -> bool {
    matches!(
        id,
        0x15b | 0x186..=0x18d | 0x19b..=0x19e | 0x1a9 | 0x1b7..=0x1bd | 0x1bf..=0x1c2 | 0x1eb..=0x1ef | 500 | 0x2b9 | 0x2ba
    )
}

/// The tips' LocKit lines.
pub mod tip {
    pub const TURBO_2: u16 = 0x2fd;
    pub const TURBO_4: u16 = 0x2fe;
    pub const TURBO_OFF: u16 = 0x2ff;
    pub const AUTO_ON: u16 = 0x37f;
    pub const AUTO_OFF: u16 = 0x380;
    pub const AUTO_NOT_HERE: u16 = 0x37d;
    pub const SUPERCHARGE_ON: u16 = 0x2f6;
    pub const SUPERCHARGE_OFF: u16 = 0x2f7;
    pub const ENCOUNTER: [u16; 3] = [0x2fa, 0x2f9, 0x2fb];
    pub const HUD: [u16; 2] = [0x2f0, 0x2f1];
}

/// What the game reads for the features this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Game {
    /// The event ([12fbc40]) and the story progress.
    pub event: i32,
    pub story: u16,
    /// A battle runs (MsBattleCheck / MsBattleGetStatus 1) and its id (7816b0: the area's field id << 16 + the
    /// formation), the magic file it plays (6f6ff0; none: −1).
    pub battle: bool,
    pub battle_id: u32,
    pub battle_magic: Option<u32>,
    /// The battle menu is up with its command window shown ([23cc08c], [c58ef8] 1).
    pub battle_menu: bool,
    /// The player has control (the system block's +0 bit 1: 822460).
    pub player_control: bool,
    /// A movie plays ([112a008]), the save / load screen is up ([ce7310]), a menu runs ([1340824]), the Sphere
    /// Grid is up ([ccc838]), an overdrive's input is on ([c5a068] 0).
    pub movie: bool,
    pub save_screen: bool,
    pub menu: bool,
    pub sphere_grid: bool,
    pub overdrive_input: bool,
    /// The box movie (the tips) and the icon panel were made, Iggy runs.
    pub tips_up: bool,
}

/// What the features ask of the host.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// A tip (CloudUI_PlaceNm::ChangeId: the box's OnPlay with the LocKit line).
    Tip(u16),
    /// Sg_SetMuteSound(on): sound effects paused (67a380, command 0x3a) and the voice muted (67a570(on, 2)).
    Mute(bool),
    /// An icon's movie told OnEnable / OnDisable (Turbo's while it runs or not).
    IconEnabled(usize, bool),
}

/// The features' state (the original's globals).
#[derive(Debug, Clone, PartialEq)]
pub struct SpecialFeatures {
    /// [ce82bc]: Turbo may run (SpdCtrl_Init in the reset events), its state 0 off / 1 ×2 / 2 ×4 ([ce82b4]), it
    /// speeds the game now ([ce82b8]), in battle ([ce82bd] → [1133354]), its icon told ([ce82c0]).
    pub spd_ctrl: bool,
    pub turbo: u8,
    pub turbo_running: bool,
    pub turbo_battle: bool,
    turbo_icon: Option<usize>,
    /// [133d6e0], [12fb7cc], [c421d8] (0 none, 1 normal, 2 more), +0x10dcc (the HUD shown).
    pub auto_battle: bool,
    pub supercharge: bool,
    pub encounter: u8,
    pub hud: bool,
    /// The icon panel's menus made, and their shown flag (+0x3f).
    pub icons: [bool; 7],
    pub icons_shown: bool,
    /// Sg_SetMuteSound's own state ([12fb8ec]).
    muted: bool,
    pub asks: Vec<Ask>,
}

impl Default for SpecialFeatures {
    fn default() -> Self {
        SpecialFeatures {
            spd_ctrl: false,
            turbo: 0,
            turbo_running: false,
            turbo_battle: false,
            turbo_icon: None,
            auto_battle: false,
            supercharge: false,
            encounter: 1,
            hud: true,
            icons: [false; 7],
            icons_shown: true,
            muted: false,
            asks: Vec::new(),
        }
    }
}

impl SpecialFeatures {
    /// Sg_SetMuteSound: only a change does anything.
    fn set_mute(&mut self, on: bool) {
        if self.muted != on {
            self.muted = on;
            self.asks.push(Ask::Mute(on));
        }
    }

    fn show_icon(&mut self, k: usize) {
        self.icons[k] = true;
    }

    fn hide_icon(&mut self, k: usize) {
        self.icons[k] = false;
    }

    /// ChangeId: the tip shown (false without the box movie).
    fn tip(&mut self, game: &Game, line: u16) -> bool {
        if game.tips_up {
            self.asks.push(Ask::Tip(line));
        }
        game.tips_up
    }

    /// What the boot's events (the memory check 0x15c, the title 0x17) leave: the original always passes them
    /// before a game, Aerugo's launcher may load a save straight away.
    pub fn boot(&mut self) {
        self.frame(0, &Game { event: RESET_EVENTS[0], ..Game::default() });
    }

    /// The scene update's part (657140), `pressed` the keys' bits newly down.
    pub fn frame(&mut self, pressed: u32, game: &Game) {
        if RESET_EVENTS.contains(&game.event) {
            self.spd_ctrl_init();
            self.supercharge = false;
            self.encounter = 1;
            self.auto_battle = false;
            self.hud = true;
            self.icons = [false; 7];
            self.icons_shown = true;
            return;
        }
        self.turbo_keys(pressed, game);
        // Auto Battle.
        if pressed & key::AUTO_BATTLE != 0 {
            self.auto_battle = !self.auto_battle;
            if self.auto_battle {
                self.show_icon(5);
                self.tip(game, tip::AUTO_ON);
            } else {
                self.hide_icon(5);
                self.tip(game, tip::AUTO_OFF);
            }
        }
        if !auto_battle_allowed(game) && self.auto_battle {
            self.hide_icon(5);
            self.auto_battle = false;
            self.tip(game, tip::AUTO_NOT_HERE);
        } else if !self.auto_battle {
            self.hide_icon(5);
        }
        // Supercharge (taken only when its tip shows).
        if pressed & key::SUPERCHARGE != 0 {
            let on = !self.supercharge;
            if self.tip(game, if on { tip::SUPERCHARGE_ON } else { tip::SUPERCHARGE_OFF }) {
                self.supercharge = on;
            }
        }
        if self.supercharge {
            self.show_icon(2);
        } else {
            self.hide_icon(2);
        }
        // Encounter: none, normal, more (taken only when its tip shows).
        if pressed & key::ENCOUNTER != 0 {
            let next = (self.encounter + 1) % 3;
            if self.tip(game, tip::ENCOUNTER[usize::from(next)]) {
                self.encounter = next;
            }
        }
        match self.encounter {
            0 => {
                self.hide_icon(4);
                self.show_icon(3);
            }
            1 => {
                self.hide_icon(3);
                self.hide_icon(4);
            }
            _ => {
                self.hide_icon(3);
                self.show_icon(4);
            }
        }
        // Hide HUD: the icon panel's menus hidden or shown.
        if pressed & key::HIDE_HUD != 0 {
            self.hud = !self.hud;
            self.tip(game, tip::HUD[usize::from(self.hud)]);
            self.icons_shown = self.hud;
        }
    }

    /// 7871f0 (the battle menu could not take Attack): Auto Battle off in battle, its tip.
    pub fn auto_battle_refused(&mut self, game: &Game) {
        if self.auto_battle && game.battle {
            self.auto_battle = false;
            self.tip(game, tip::AUTO_NOT_HERE);
        }
    }

    /// SpdCtrl_Init (the reset events).
    fn spd_ctrl_init(&mut self) {
        self.turbo_icon = None;
        self.turbo_running = false;
        self.turbo = 0;
        self.set_mute(false);
        self.spd_ctrl = true;
    }

    /// 6f7470: the Turbo key cycles off, ×2, ×4 (its icon, its tip; the icon told it is off unless Turbo runs),
    /// then the battle's Turbo flag follows (in battle with Turbo on).
    fn turbo_keys(&mut self, pressed: u32, game: &Game) {
        if !self.spd_ctrl {
            return;
        }
        if pressed & key::TURBO != 0 && game.tips_up {
            self.turbo = (self.turbo + 1) % 3;
            self.hide_icon(0);
            self.hide_icon(1);
            self.turbo_icon = None;
            let line = match self.turbo {
                1 => {
                    self.show_icon(0);
                    self.turbo_icon = Some(0);
                    tip::TURBO_2
                }
                2 => {
                    self.show_icon(1);
                    self.turbo_icon = Some(1);
                    tip::TURBO_4
                }
                _ => tip::TURBO_OFF,
            };
            self.tip(game, line);
            if !self.turbo_running
                && let Some(k) = self.turbo_icon
            {
                self.asks.push(Ask::IconEnabled(k, false));
            }
        }
        self.turbo_battle = game.battle && self.turbo != 0;
    }

    /// SpdCtrl_ScaleElapsedTime (6f7340): the game's speed this frame (Turbo's ×2 / ×4 where it may run, else 1);
    /// its icon told and the sound muted as it starts, the other way as it stops.
    pub fn speed(&mut self, game: &Game) -> f32 {
        if !self.spd_ctrl {
            return 1.0;
        }
        let in_battle = game.battle;
        let event_free = !(NO_TURBO_EVENTS.contains(&game.event)
            || (game.event == NO_TURBO_EVENT_STORY.0
                && !in_battle
                && NO_TURBO_EVENT_STORY.1.contains(&game.story)));
        let may = (game.player_control || in_battle) && !game.movie && event_free;
        let magic = in_battle && game.battle_magic.is_some_and(turbo_free_magic) && !game.battle_menu;
        if !magic
            && may
            && !game.overdrive_input
            && !game.save_screen
            && !game.sphere_grid
            && !game.menu
            && self.turbo != 0
        {
            if !self.turbo_running {
                if let Some(k) = self.turbo_icon {
                    self.asks.push(Ask::IconEnabled(k, true));
                }
                self.set_mute(true);
            }
            self.turbo_running = true;
            return TURBO_SPEEDS[usize::from(self.turbo)];
        }
        if self.turbo_running {
            if let Some(k) = self.turbo_icon {
                self.asks.push(Ask::IconEnabled(k, false));
            }
            self.set_mute(false);
        }
        self.turbo_running = false;
        1.0
    }
}

/// 786f50: Auto Battle may stay on — not at story 0xf, nor in the battles the story holds at these points
/// (story, the battle's id).
fn auto_battle_allowed(game: &Game) -> bool {
    const HELD: [(u16, &[u32]); 18] = [
        (0x37, &[0x220000, 0x220001]),
        (0x4c, &[0x390000]),
        (0xd2, &[0x480032, 0x480033]),
        (0xd8, &[0x460032]),
        (0xd9, &[0x460033]),
        (0x104, &[0x610000]),
        (0x138, &[0x830032]),
        (0x359, &[0xde0000]),
        (0x424, &[0xfe0000]),
        (0x43d, &[0x1050032]),
        (0x5cd, &[0x14c0000]),
        (0x604, &[0x1590000]),
        (0x7f8, &[0x18b0000]),
        (0x8e8, &[0x196000a]),
        (0x9e2, &[0x1e70000]),
        (0xc85, &[0x2470000]),
        (0xce4, &[0x24a0000]),
        (0xd20, &[]),
    ];
    let id = if game.battle { game.battle_id } else { 0 };
    if game.story == 0xf {
        return false;
    }
    match HELD.iter().find(|(s, _)| *s == game.story) {
        // (Story 0xd20: never.)
        Some((0xd20, _)) => false,
        Some((_, ids)) => !ids.contains(&id),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turbo_cycles_and_runs_only_where_it_may() {
        let mut f = SpecialFeatures::default();
        let mut g = Game { event: 0x17, tips_up: true, player_control: true, ..Game::default() };
        f.frame(0, &g);
        assert!(f.spd_ctrl);
        g.event = 0x42;
        f.frame(key::TURBO, &g);
        assert_eq!((f.turbo, f.icons[0]), (1, true));
        assert_eq!(f.speed(&g), 2.0);
        assert!(f.asks.contains(&Ask::Mute(true)));
        g.menu = true;
        assert_eq!(f.speed(&g), 1.0);
        g.menu = false;
        f.frame(key::TURBO, &g);
        assert_eq!(f.speed(&g), 4.0);
        f.frame(key::TURBO, &g);
        assert_eq!((f.turbo, f.icons[0], f.icons[1]), (0, false, false));
        assert!(f.asks.contains(&Ask::Tip(tip::TURBO_OFF)));
    }

    #[test]
    fn encounter_cycles_none_normal_more() {
        let mut f = SpecialFeatures::default();
        let g = Game { event: 0x42, tips_up: true, ..Game::default() };
        f.frame(key::ENCOUNTER, &g);
        assert_eq!((f.encounter, f.icons[4]), (2, true));
        f.frame(key::ENCOUNTER, &g);
        assert_eq!((f.encounter, f.icons[3]), (0, true));
        f.frame(key::ENCOUNTER, &g);
        assert_eq!((f.encounter, f.icons[3], f.icons[4]), (1, false, false));
    }

    #[test]
    fn auto_battle_is_refused_in_held_battles() {
        let mut f = SpecialFeatures::default();
        let mut g = Game { event: 0x42, tips_up: true, story: 0x37, ..Game::default() };
        f.frame(key::AUTO_BATTLE, &g);
        assert!(f.auto_battle);
        g.battle = true;
        g.battle_id = 0x220000;
        f.frame(0, &g);
        assert!(!f.auto_battle);
        assert!(f.asks.contains(&Ask::Tip(tip::AUTO_NOT_HERE)));
    }
}
