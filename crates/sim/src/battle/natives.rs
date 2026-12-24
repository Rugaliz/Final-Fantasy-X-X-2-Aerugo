//! The battle natives (group 7) and what they share: the combatant a worker stands for (worker +0xc0, set by
//! MsAtelChrInit), the target expressions (btl_select_chrs), and the stat accessors (btl_get_chr_stat /
//! btl_set_chr_stat).
//!
//! Stat ids not ported yet report a GAP once each; the accessors' other branches follow the original.

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::{NativeCall, Value};

use super::Battle;
use super::records::{self as r, Fields, clamp};

/// Battle state the natives read and write beside the records.
#[derive(Debug, Clone, PartialEq)]
pub struct BattleGlobals {
    /// A hit was reflected in this command (DAT c9fa; 78ba70 sets it, MsMagicEffectEnd clears it).
    pub reflected: bool,
    /// The battle's end result a script set (DAT c9f1, 7034; 7928d0 gives it over its own), and the battle's
    /// state moved from running to ending by it (DAT a8e0 1 → 2: no new turns or commands).
    pub end_result: u8,
    /// The combatant acting now (DAT c9e0, 0xff none).
    pub actor: u8,
    /// The chosen command's targets (DAT c8c8, one bit per slot).
    pub command_targets: u32,
    /// A combatant chosen for the battle's display (DAT c9df, 0xff none).
    pub chosen: u8,
    /// Use each record's second command (DAT ca00, 1 at the start; 70b8 sets it).
    pub second_command_on: bool,
    /// A bit native 7001 keeps (DAT bded; nothing in the battle code reads it: unread).
    pub unread_script_flag: bool,
    /// znkd09_00: once slot 0x14's stat 0x57 is set to 4, its HP is set to 100 whenever a script sets it (DAT
    /// 1136ac0, the remaster's own rule).
    pub tanker_hp_rule: bool,
    /// A battle event the scripts run (DAT a8e4: 2 from 703c, 1 from 7097; 703d ends it): the turn order,
    /// the command choice and the end wait for it.
    pub event_running: u8,
    /// The battle's special camera on (DAT c9fc; 1 at the start, 70a0).
    pub special_camera_on: bool,
    /// MsBattleSpecialCameraPause: the special camera paused (DAT a8e7), whether the value before the first
    /// pause is kept (a8e8) and that value (a8e9; 79dd90 puts it back).
    pub special_camera_paused: u8,
    pub pause_kept: bool,
    pub pause_before: u8,
    /// The effect cameras' handles (DAT 112c22c, 8; 7877d0 opens them, MsEffectCameraEnd frees them).
    pub effect_cameras: [u32; 8],
    /// A command started and its end's camera event (797bc0 entry 0x1c) is still owed (DAT c023; MsBtlReadManage
    /// sets it, MsMagicEffectEnd or MsEffectCameraEnd(0) runs it).
    pub camera_end_owed: bool,
    /// The scene's focus switch (Sg_EnFocus, DAT 130076c): MsScreenFocusResetAll turns it off.
    pub scene_focus: bool,
    /// Sg_SetFocus (82ce20): the focus channels' values (DAT 1300758) and their bits (DAT 1300768; a value sets
    /// its bit and the scene's focus on, 0 clears bit 0).
    pub focus: [i32; 4],
    pub focus_bits: u32,
    /// The switches native 707d sets by its first argument (1 DAT a8f9, 2 a8f8 and a8f9, 3 a8fa, 4 a901, 5 a90c,
    /// 6..9 a908..a90b, 12 a8f8, 13 a90d, 14 a90e, …): index by that argument.
    pub script_switches: [bool; 0x20],
    /// A visibility part 3 changed (DAT c9fe, 7967a0): 795c70 clears it and runs 7967c0(1).
    pub visibility_refresh_owed: bool,
    /// Battle frames since the last command's end (DAT c900: MsBattleProcess counts, MsMagicEffectEnd clears;
    /// 70f0 reads).
    pub command_frames: i32,
    /// A script keeps the end camera for the battle's end (DAT ca13, 711b): MsMagicEffectEnd then runs it even
    /// when the battle is over.
    pub end_camera_kept: bool,
    /// The end camera waits for the command cue to empty (DAT ca16): the next MsBtlReadManage asks for it.
    pub end_camera_deferred: bool,
    /// The hits' status looks on (DAT c8f8: 79ebe0 counts, MsEffectTerminate counts back; 791690 waits on it).
    pub hit_looks: u32,
    /// The encounter effect's id (DAT c024, MsEtEffectEncount; MsEffectTerminate of kind 10 clears it).
    pub encounter_effect: u32,
    /// The kind-0xf falls' looks still on (DAT ca0c; 7a1c00 counts, MsEffectTerminate counts back).
    pub fall_looks: u8,
    /// The event effect's state (DAT 1133364; MsEffectTerminate of kind 0x80 sets 6).
    pub event_effect_state: u8,
    /// The last record to fall (DAT c9e3, MsSetDeath; 70ae).
    pub last_fallen: u8,
    /// A voice the scripts played turns target 5 to 0 for 7110 / 7111 (DAT 11363bc).
    pub voice_rule: bool,
    /// The sound layer's voice stream plays (SndGetStreamState, as the host last reported it), and what the
    /// scripts asked of the voice layer this frame (for the host: 887570 stands a voice by, 887630 starts
    /// the one standing by).
    pub voice_stream: bool,
    pub voice_requests: Vec<VoiceRequest>,
    /// A mode the battle menu's targeting reads (DAT c9cd, 89d390; 7099).
    pub menu_target_mode: u8,
    /// The party stepped out of an effect's way (DAT ca10: 7b7e20 and 710a set it, MsMagicEffectEnd's summon end
    /// clears it; 710b waits on it).
    pub party_away: bool,
    /// The battle's own map centre (DAT 112a8d0, with DAT c9fd; native 70a5), else the map's (as float bits).
    pub map_centre: Option<[u32; 4]>,
    /// The effect camera's buffer (DAT 1136b18, 16 words; effect API 0x82c writes it, 70c6 reads it).
    pub camera_buf: [i32; 16],
    /// Its numbers (DAT 1136ad8, 16; effect API 0x614 writes them, 70c7 reads them).
    pub camera_floats: [f32; 16],
    /// The battle menu on (7070 / 7071).
    pub menu_on: bool,
    /// The scripts' guard switch (DAT ca12; 1 at the start).
    pub guards_on: bool,
    /// The number of the last text the scripts named (DAT c250).
    pub system_text: i32,
    /// Monsters fallen in this battle (DAT c9eb).
    pub monsters_fallen: u8,
    /// The battle's kind (DAT c9e5; 0 at the start, 7113 sets 1, 7114 sets 2): any but 0 counts no overdrive
    /// modes; 2 also leaves the 0x3002 command flag on, the battle count alone and some item uses.
    pub battle_kind: u8,
    /// The character who stepped back for an aeon (DAT c9e9, MsExchangeChr; 0xff none).
    pub summoner: u8,
    /// An aeon is out (DAT c9e7, 7adf90; the party as it was kept in [`super::Battle::called_from`]) and which
    /// (DAT c9e8, 0 none).
    pub aeon_out: bool,
    pub called_aeon: u8,
    /// An aeon's entrance plays (the party lists traded, 7ade10, until its effect starts).
    pub aeon_entering: bool,
    /// An aeon whose party falls does not return (DAT ca11, 7118).
    pub aeon_stays: bool,
    /// The gil the command pays (DAT be90: the menu's amount, 792d60; 0 at each turn's head and turn end), and
    /// the last command a character ran that Copycat can copy (DAT be38) with its gil (be94).
    pub paid_gil: i32,
    pub copied_command: [u8; 0x48],
    pub copied_gil: i32,
    /// The battle's escape rule (DAT c9ff, 70a6): 1 escapes fail, 2 they always work, else a roll.
    pub escape_rule: u8,
    /// The commands wait for the records' places to settle (DAT c9f5; 792170 with no motions settles at once).
    pub positions_wait: bool,
    /// The record whose poison bites when its command ends (DAT c9e4, MsDeleteInputCue; 0xff none).
    pub poisoned: u8,
    /// The command starting is a Grand Summon (DAT ca03, 7b03e0): the aeon comes in fully charged (7b06e0).
    pub grand_summon: bool,
    /// The targets of the command whose effect plays (DAT c8d4: MsInsertCommandCue, 0 at its end).
    pub effect_targets: u32,
    /// The id of the command running (DAT c8d8, MsInsertCommandCue).
    pub command_id: u32,
    /// Frames the turn order waits after a turn ended at its hits (DAT c9d0: 6 from 78d980, one off a frame).
    pub settle_frames: u8,
    /// Battle 0x159/0: slot 0x14 has been hit, so slot 0x15 cannot fall (DAT c421ec, kept by 78e230).
    pub first_monster_hit: bool,
    /// Something was learned to announce (DAT c02b: an overdrive mode's count reached, or Tidus's technique,
    /// DAT c94a, 0 none).
    pub mode_learned: bool,
    pub learned_command: u16,
    /// The command choice's GAP has been reported.
    pub choice_reported: bool,
    /// The facing turn's rate MsCalcChrDir reads (DAT bde4: 0.5 at the start, 7004).
    pub chr_dir_rate: f32,
    /// The battle's effect switch (DAT a8fc, 7011; MsEffectStart and MsEffectFree keep it).
    pub effect_switch: u8,
    /// The record an effect waits on and its motion (DAT ca08 / ca09; MsCheckStartEffect, 7878a0).
    pub waiting_slot: u8,
    pub waiting_motion: u8,
    /// The reels' results (DAT be80, four of four bytes: MsActReCommand; MsSetReelResult writes them).
    pub reel_results: [[u8; 4]; 4],
    /// The three move splines (DAT 1136418 counts, 1136428 + n · 0x210 the points from +0x10; MsMoveSplineSet,
    /// MsMoveSplineRegist).
    pub spline_counts: [i32; 3],
    pub splines: [[[f32; 4]; 0x21]; 3],
    /// The item the command running takes (DAT c948; 7904b0 counts one fewer of it).
    pub item_in_use: u16,
    /// A number 7a8ad0's rolls pass for (DAT 1136410: 70fa; 0 none).
    pub forced_roll: u32,
    /// The move-away state 7a8f20 clears (DAT 11363c0..11363e4).
    pub away_state: [u32; 10],
    /// The battle has begun to run (DAT c022: 1 from the start's step into the running phase, 783020; 7081 waits
    /// for it, the overdrive modes' learning needs it).
    pub running_started: u8,
    /// The record whose command the cue last read (DAT c9e2, MsBtlReadManage; −1 at the start).
    pub last_read: u8,
    /// The battle voice's id (DAT c8f0, MsVoiceSetID).
    pub voice_id: u32,
    /// The target display switch (DAT c9de: MsSetBtlTarget reads it, MsMagicEffectEnd clears it).
    pub target_display: bool,
    /// The battle's hide switch (DAT ca06, 70d8; 788dd0 reads it).
    pub hide_switch: bool,
    /// The battle's monster rule (DAT c9dc, 783020).
    pub monster_rule: u8,
    /// The battle's frame limit (DAT c8fc, −1 at the start; MsBattleProcess counts it down).
    pub frame_limit: i32,
    /// The targets 70ff keeps (DAT c8d0; 7ae2e0 reads them).
    pub kept_targets: u32,
    /// The battle config's switch (DAT a905, the config screen's).
    pub config_switch: u8,
    /// The command buffer (DAT 1136070 count, 1136074 + n · 6; MsComBufRegist, 8 at most).
    pub command_buf: Vec<[u16; 3]>,
    /// The stone moves left (DAT ca0d: MsStoneMove counts up, 710c down).
    pub stone_moves: i8,
    /// The end's voice (DAT c94e, 0x29e at the start; MsVoiceStanby reads it).
    pub end_voice: u16,
    /// The end rule's count (DAT ca15: MsInsertCommandCue counts the commands with +0x6d0, MsMagicEffectEnd
    /// clears).
    pub end_rule: u8,
    /// Battle 0x209/0's end struck (DAT 11334c4: 78e230 sets it when a 24000 / 48000 HP monster falls while one
    /// such command runs; MsBtlReadManage then drops the next command's calculation and clears it).
    pub end_struck: bool,
    /// A cover answered the command (DAT c9fb: 1 set by the calculation's cover, 2 once its moves are over;
    /// 7af800 clears it).
    pub threat: u8,
    /// The stone queue (DAT c950, its count ca0b: 7a2780 from MsSetDeath; 7a2690 breaks them in order) and the
    /// slots broken (DAT c90c).
    pub stone_queue: Vec<u8>,
    pub stones_broken: u32,
    /// Between commands (DAT ca0a: MsMagicEffectEnd sets it, MsBtlReadManage clears it).
    pub between_commands: bool,
    /// Tidus's overdrive use paid where the save was not at hand (MsLimitTidusLearn to run).
    pub tidus_learn_pending: bool,
    /// The effect switch as it was when a program started (DAT a8fd).
    pub effect_switch_kept: u8,
    /// The event effects' counter (DAT 1133358).
    pub event_effect_counter: u16,
    /// The pad as the battle's frame read it (DAT c904, 888d70) and the frame before (c908).
    pub pad: u32,
    pub pad_last: u32,
    /// The effect switch as the cameras last took it (DAT 11334c8, −1 at the start: 792200).
    pub camera_switch_applied: i32,
    /// An aeon's return waits for the front line's falls (DAT ca14: MsEffectStart's state 1 sets it).
    pub return_wait: bool,
    /// A record on the field holds its turn (DAT c9ea, 7af2b0 each frame).
    pub regen_hold: bool,
    /// The battle's phase (DAT a8e0: see end_flow::phase), its end's kind for the host (a8e3), the end's
    /// frame counts (c9ec counted down; c9ee the music fade's; c9ed counted down, c9f0 the fade's), the end's
    /// music (c94c), a victory (c9f2), the end waiting for the motions (c9f3), a game over (c9f4), its event
    /// effect (c9ef), the sounds faded (ca02) and the standing record that held the end (ca08).
    pub end_state: u8,
    /// The frames the battle's transition still holds its start (DAT ca64).
    pub start_wait: u8,
    pub end_kind: u8,
    pub end_frames: u8,
    pub end_fade_frames: u8,
    pub end_wait: u8,
    pub end_fade: u8,
    pub end_music: u16,
    pub victory: bool,
    pub end_motions_wait: bool,
    pub game_over: bool,
    pub end_event: i8,
    pub sounds_off: bool,
    /// The last record a hit's status looks came on, of the hits being done.
    pub looked_at: Option<u8>,
    pub end_holder: u8,
    /// The ET instance's own hold (instance 0 header +0x3a, 7fb240), as the effect engine last gave it.
    pub et_hold: bool,
    /// The battle config's DAT a900 (the config screen's; a game over's event effect needs it off).
    pub battle_config_a900: u8,
    /// The battle config's DAT a902 (an event effect read takes none with it on) and a903 (the same for 788c60).
    pub battle_config_a902: u8,
    /// The battle's return mode (DAT 1326b48, the field's 014a: bit 8 no victory, bit 9 the party may lose,
    /// bit 16 no end camera event).
    pub return_mode: u32,
    /// The draining technique's hits returned (DAT ca0e: MsMenuLimitSet; the effects read it with +0xd80).
    pub drain_returns: u8,
    /// The command did not get its calculation (DAT 133d6ec, MsBtlReadManage; the menu reads it).
    pub command_dropped: bool,
    /// The music turned down for the command (DAT ca04: its flags bit 30; MsMagicEffectEnd turns it back up).
    pub music_lowered: bool,
    /// The command choice held while the command runs (DAT ca05: its flags bit 29; 792a90 does nothing).
    pub choice_held: bool,
    /// The remaster's Supercharge is on ([12fb7cc]: the host's special features, copied in each frame).
    pub supercharge: bool,
    /// Auto Battle is on ([133d6e0], copied in each frame), and the battle asked it off (7871f0: Attack refused).
    pub auto_battle: bool,
    pub auto_battle_refused: bool,
    /// The numbers list (DAT 11363f0, 16; 11363ec the count, 11363ed the next to read).
    pub numbers: [u16; 0x10],
    pub numbers_count: u8,
    pub numbers_read: u8,
    /// 707d 0x19's byte (DAT a923).
    pub switch_byte: u8,
    /// The last battle sound asked for (DAT c8e4, MsRegSEplay plays a sound only once in a row).
    pub last_sound: u32,
    /// The last shout sound (DAT c8e0, 706c).
    pub last_shout: u32,
    /// The special battle's mode (DAT a8e6, 79de60: 1–3; 0 none).
    pub special_mode: u8,
    /// Special battles 2 / 3's matrix (DAT 11360a4 +0x7c0: MsBattleSpecial takes slot 0x14's element; its rows
    /// normalised); MsTransSpPos turns places by it with no translation.
    pub special_matrix: Option<crate::chr::elements::Mat>,
    /// Special battle 1's sway block (DAT 11360a4, 79de60 with mode 1).
    pub sea: Option<super::special::Sea>,
    /// The ball spline's target point (DAT 1136ac4, MsSetBallSplineInit).
    pub ball_target: [f32; 4],
    /// 70a2's wait (DAT 11363e8).
    pub reg_motion_wait: bool,
    /// The registered motions are in (DAT c9cf: MsRegMotionRead, its read's end).
    pub reg_motion_in: bool,
    /// The battle's script buffer (DAT be98 / be9c, 70e3).
    pub script_buffer: Option<Vec<u8>>,
    /// The effects' hold switch (DAT c9d6, 788b20; MsEffectStart waits while it is on).
    pub hold_switch: bool,
    /// The battle event running is one of 8–0x17 (DAT a8e5, 7981e0).
    pub event_late: bool,
    /// No joined member has +0x4e bit 1 (DAT a9d7, MsDebugFullMember).
    pub members_free: bool,
    /// The frames ahead a moving target's place is asked for (DAT 1136424: 7a9ac0 0xc, MsSetChrDirTarget 4;
    /// MsGetMoveTargetDist reads it).
    pub move_ahead: std::cell::Cell<i32>,
    /// Gaps already reported once.
    pub gaps: std::collections::BTreeSet<&'static str>,
    /// Stat ids already reported as not ported.
    pub reported: std::collections::BTreeSet<(bool, i32)>,
}

impl Default for BattleGlobals {
    fn default() -> Self {
        BattleGlobals {
            actor: 0xff,
            command_targets: 0,
            chosen: 0xff,
            second_command_on: true,
            unread_script_flag: false,
            tanker_hp_rule: false,
            choice_reported: false,
            battle_kind: 0,
            summoner: 0xff,
            reflected: false,
            end_result: 0,
            poisoned: 0xff,
            grand_summon: false,
            settle_frames: 0,
            command_id: 0,
            effect_targets: 0,
            escape_rule: 0,
            paid_gil: 0,
            copied_command: [0; 0x48],
            copied_gil: 0,
            aeon_out: false,
            called_aeon: 0,
            aeon_stays: false,
            aeon_entering: false,
            positions_wait: false,
            first_monster_hit: false,
            mode_learned: false,
            learned_command: 0,
            system_text: 0,
            monsters_fallen: 0,
            guards_on: true,
            event_running: 0,
            voice_rule: false,
            voice_stream: false,
            voice_requests: Vec::new(),
            menu_on: true,
            menu_target_mode: 0,
            party_away: false,
            map_centre: None,
            camera_buf: [0; 16],
            camera_floats: [0.0; 16],
            special_camera_on: true,
            special_camera_paused: 0,
            pause_kept: false,
            pause_before: 0,
            effect_cameras: [0; 8],
            camera_end_owed: false,
            scene_focus: false,
            focus: [0; 4],
            focus_bits: 0,
            command_frames: 0,
            script_switches: [false; 0x20],
            visibility_refresh_owed: false,
            end_camera_kept: false,
            end_camera_deferred: false,
            hit_looks: 0,
            encounter_effect: 0,
            fall_looks: 0,
            event_effect_state: 0,
            last_fallen: 0,
            chr_dir_rate: 0.5,
            effect_switch: 0,
            waiting_slot: 0,
            waiting_motion: 0,
            reel_results: [[0; 4]; 4],
            spline_counts: [0; 3],
            splines: [[[0.0; 4]; 0x21]; 3],
            item_in_use: 0,
            forced_roll: 0,
            away_state: [0; 10],
            running_started: 0,
            last_read: 0xff,
            voice_id: 0,
            target_display: false,
            hide_switch: false,
            monster_rule: 0,
            frame_limit: -1,
            kept_targets: 0,
            config_switch: 0,
            command_buf: Vec::new(),
            stone_moves: 0,
            end_voice: 0x29e,
            end_rule: 0,
            end_struck: false,
            threat: 0,
            stone_queue: Vec::new(),
            stones_broken: 0,
            between_commands: false,
            tidus_learn_pending: false,
            effect_switch_kept: 0,
            event_effect_counter: 0,
            pad: 0,
            pad_last: 0,
            camera_switch_applied: -1,
            return_wait: false,
            regen_hold: false,
            end_state: 1,
            start_wait: 0,
            end_kind: 0,
            end_frames: 0,
            end_fade_frames: 0,
            end_wait: 0,
            end_fade: 0,
            end_music: 0,
            victory: false,
            end_motions_wait: false,
            game_over: false,
            end_event: 0,
            sounds_off: false,
            looked_at: None,
            end_holder: 0xff,
            et_hold: false,
            battle_config_a900: 0,
            battle_config_a902: 0,
            return_mode: 0x10001,
            drain_returns: 0,
            command_dropped: false,
            music_lowered: false,
            choice_held: false,
            supercharge: false,
            auto_battle: false,
            auto_battle_refused: false,
            numbers: [0; 0x10],
            numbers_count: 0,
            numbers_read: 0,
            switch_byte: 0,
            last_sound: 0,
            last_shout: 0,
            special_mode: 0,
            special_matrix: None,
            sea: None,
            ball_target: [0.0; 4],
            reg_motion_wait: false,
            reg_motion_in: false,
            script_buffer: None,
            hold_switch: false,
            event_late: false,
            members_free: false,
            move_ahead: std::cell::Cell::new(0),
            gaps: Default::default(),
            reported: Default::default(),
        }
    }
}

/// Target expressions the scripts pass (the original's numbering) used by name here.
pub mod target {
    /// The worker's own combatant.
    pub const SELF: i32 = -0xd;
}

/// Stat ids the scripts pass to the stat natives (the original's numbering), where their meaning is traced.
pub mod stat {
    pub const HP: i32 = 0;
    pub const MP: i32 = 1;
    pub const MAX_HP: i32 = 2;
    pub const MAX_MP: i32 = 3;
    /// Counts the targets not fallen.
    pub const NOT_FALLEN: i32 = 4;
    pub const WEAK_STATE: i32 = 8;
    /// Strength, then defence, magic, magic defence, agility, luck, evasion, accuracy (9–0x10).
    pub const STRENGTH: i32 = 9;
    pub const EVASION: i32 = 0xf;
    pub const ACCURACY: i32 = 0x10;
    pub const POISON_PERCENT: i32 = 0x11;
    pub const OVERDRIVE_MODE: i32 = 0x12;
    pub const OVERDRIVE: i32 = 0x13;
    pub const OVERDRIVE_MAX: i32 = 0x14;
    pub const ON_FIELD: i32 = 0x15;
    /// The ply_rom flag bits 0–2 (0x16–0x18; bit 2 an aeon).
    pub const ROM_FLAG0: i32 = 0x16;
    pub const IS_MONSTER: i32 = 0x19;
    pub const CENTER_SET: i32 = 0x1a;
    pub const SCRIPT_VALUE: i32 = 0x1c;
    pub const ORDER: i32 = 0x1d;
    pub const DEATH_LOOK: i32 = 0x4f;
    pub const ATTACK_NORMAL_FRAME: i32 = 0x7c;
    pub const MODEL_KIND: i32 = 0x86;
    pub const CURSOR_POINT: i32 = 0x87;
    pub const MOVE_FLAGS: i32 = 0x9e;
    pub const DIRECTION_RETURN: i32 = 0xa3;
    pub const DIRECTION_FIXED: i32 = 0xa4;
    pub const ROUND_FRAME: i32 = 0xda;
    pub const ROUND_RETURN_FRAME: i32 = 0xdb;
    /// Counts the targets neither fallen nor falling.
    pub const STANDING: i32 = 0xdf;
    pub const IDLE2_CHANCE: i32 = 0xe4;
    pub const ATTACK_INC_SPEED: i32 = 0xe6;
    pub const ATTACK_DEC_SPEED: i32 = 0xe7;
    pub const CTB: i32 = 0xe8;
    pub const BLEND_TYPE: i32 = 0xea;
    pub const SCRIPT_BIT: i32 = 0xfd;
    pub const ATTACK_NEAR_FRAME: i32 = 0x116;
    /// Counts the targets below half their maximum HP.
    pub const BELOW_HALF_HP: i32 = 0x119;
    pub const ATTACK_MOTION_FRAME: i32 = 0x123;
}

/// The combatant slot a worker stands for (0xff none).
pub(super) fn own_slot(b: &Battle, c: &NativeCall<'_>) -> u8 {
    b.worker_slots.get(c.worker).copied().unwrap_or(0xff)
}

/// What a battle script asks of the voice layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceRequest {
    /// 887570: the voice is read and stands by.
    Standby(i32),
    /// 887630: the voice standing by starts.
    Start,
}

/// MsBtlChrNumCheck.
pub(super) fn has_record(slot: usize) -> bool {
    slot < r::FULL_SLOTS
}

/// On the battlefield and not taken out of it (+0xdc8 set, +0xdcd clear).
fn present(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(r::ESCAPED) == 0
}

fn is_aeon(b: &Battle, slot: usize) -> bool {
    b.records.get(slot).u8_at(r::ROM_FLAGS) >> 2 & 1 != 0
}

/// 00795780: knocked out at the start state (+0xdcc).
fn out_of_play(b: &Battle, slot: usize) -> bool {
    has_record(slot) && b.records.get(slot).u8_at(r::DEATH_STATE) != 0
}

/// 00795800: +0xdce.
fn hidden(b: &Battle, slot: usize) -> bool {
    has_record(slot) && b.records.get(slot).u8_at(r::FALLING) != 0
}

fn mask_where(f: impl Fn(usize) -> bool) -> u32 {
    (0..r::FULL_SLOTS).filter(|&s| f(s)).fold(0, |m, s| m | 1 << s)
}

/// btl_select_chrs: the slots (one bit each) a target expression names for `slot`. `with_absent` keeps
/// combatants that are not present for the command target lists.
pub fn select(b: &Battle, slot: u8, target: i32, with_absent_all: bool, with_absent_lists: bool) -> u32 {
    let slot = usize::from(slot);
    let one = |s: usize| if has_record(s) { 1u32 << s } else { 0 };
    if target as u32 & 0xffff_f000 == 0x1000 {
        return mask_where(|s| {
            present(b, s) && u32::from(b.records.get(s).u16_at(r::CHARACTER)) == target as u32
        });
    }
    // (A worker with no record names nothing through its own record.)
    if !has_record(slot) && matches!(target, -0x1a | -0x16 | -0x11 | -0x10) {
        return 0;
    }
    match target {
        -0x1a => b.records.get(slot).u32_at(r::OTHER_TARGETS),
        -0x19 => {
            mask_where(|s| present(b, s) && !r::is_monster_slot(s) && !out_of_play(b, s) && !hidden(b, s))
        }
        -0x18 => mask_where(|s| !r::is_monster_slot(s) && !is_aeon(b, s)),
        -0x17 => mask_where(|s| !r::is_monster_slot(s)),
        -0x16 => one(usize::from(b.records.get(slot).u8_at(r::FILE_SLOT))),
        -0x15 => mask_where(|_| true),
        -0x14 => mask_where(|s| present(b, s) && is_aeon(b, s)),
        -0x13 => mask_where(|s| present(b, s) && !r::is_monster_slot(s) && !is_aeon(b, s)),
        -0x12 => one(usize::from(b.globals.chosen)),
        -0x11 => 1 << (b.records.get(slot).u8_at(r::LAST_ATTACKER) & 0x1f),
        -0x10 => b.records.get(slot).u32_at(r::TARGETS),
        -0xf => mask_where(|s| present(b, s) && r::is_monster_slot(s)),
        -0xe => mask_where(|s| present(b, s) && !r::is_monster_slot(s)),
        -0xd => one(slot),
        -0xc..=-6 => one(usize::from(b.front_line.get((-target - 6) as usize).copied().unwrap_or(0xff))),
        -5 => mask_where(|s| present(b, s) || with_absent_all),
        -4 => mask_where(|s| b.globals.command_targets >> s & 1 != 0 && (present(b, s) || with_absent_lists)),
        // The acting record's current command (MsGetChrCommand): -3 its targets, -2 the actor itself.
        -3 | -2 => {
            let actor = b.globals.actor;
            if actor == 0xff || b.records.get(usize::from(actor)).u8_at(r::COMMAND_RUNNING) == 0 {
                return 0;
            }
            if target == -2 {
                return 1 << (actor & 0x1f);
            }
            let command = super::commands::chr_command(b, actor);
            let targets = command.u32_at(0x10 + usize::from(command[2]) * 0x10);
            mask_where(|s| targets >> s & 1 != 0 && (present(b, s) || with_absent_lists))
        }
        t => one(t as usize),
    }
}

/// btl_get_chr_stat over the slots `target` names: averages for values, counts for yes/no stats. Returns the
/// value the scripts get.
pub fn get_stat(b: &mut Battle, slot: u8, stat: i32, target: i32) -> i32 {
    get_stat_counted(b, slot, stat, target, None).1
}

/// [`get_stat`] with the save image at hand (stat 0x14d reads it).
pub fn get_stat_saved(b: &mut Battle, slot: u8, stat: i32, target: i32, save: &[u8]) -> i32 {
    get_stat_counted(b, slot, stat, target, Some(save)).1
}

/// The record's monster rewards record (+0xf88: a monster's file chunk; none for the party or without a file).
fn rewards_of(b: &Battle, s: usize) -> Option<&[u8]> {
    (r::is_monster_slot(s) && b.monster_file(s).is_some())
        .then(|| &b.records.rewards[s * r::REWARD_SIZE..(s + 1) * r::REWARD_SIZE])
}

/// MsSetChrHeight (7950f0): the body's height (chr +0x4f0) × the record's height scale (+0x3a4); 0 without one.
pub fn chr_height(b: &Battle, s: usize) -> f32 {
    b.bodies.get(s).map_or(0.0, |body| {
        (f64::from(body.chr.f32(0x4f0)) * f64::from(b.records.get(s).f32_at(0x3a4))) as f32
    })
}

/// MsGetChrCamHeight (794a30): chr +0x4f4 × +0x3a4; 794a70: the camera width chr +0x4ec × +0x3a8.
fn chr_cam_height(b: &Battle, s: usize) -> f32 {
    b.bodies.get(s).map_or(0.0, |body| {
        (f64::from(body.chr.f32(0x4f4)) * f64::from(b.records.get(s).f32_at(0x3a4))) as f32
    })
}
fn chr_cam_width(b: &Battle, s: usize) -> f32 {
    b.bodies.get(s).map_or(0.0, |body| {
        (f64::from(body.chr.f32(0x4ec)) * f64::from(b.records.get(s).f32_at(0x3a8))) as f32
    })
}

/// 78cce0: not weak (MsCalcWeakLevel 0), not knocked out, not falling.
fn steady(b: &Battle, s: usize) -> bool {
    let rec = b.records.get(s);
    super::setup::weak_level(rec.i32_at(r::HP), rec.i32_at(r::MAX_HP)) == 0
        && !out_of_play(b, s)
        && falling(b, s) == 0
}

/// 00795800's value: +0xdce (signed).
fn falling(b: &Battle, s: usize) -> i32 {
    if has_record(s) { i32::from(b.records.get(s).u8_at(r::FALLING) as i8) } else { 0 }
}

/// btl_get_chr_stat with its return: (how many averaged values, or the sum when none; the value).
pub fn get_stat_counted(b: &mut Battle, slot: u8, stat: i32, target: i32, save: Option<&[u8]>) -> (i32, i32) {
    let slots = select(b, slot, target, false, true);
    let (mut sum, mut averaged) = (0i32, 0i32);
    for s in (0..r::FULL_SLOTS).filter(|&s| slots >> s & 1 != 0) {
        let rec = b.records.get(s);
        let value = |at: usize| i32::from(rec.u8_at(at));
        match stat {
            stat::HP..=stat::MAX_MP => {
                averaged += 1;
                sum = sum.wrapping_add(rec.i32_at([r::HP, r::MP, r::MAX_HP, r::MAX_MP][stat as usize]));
            }
            stat::NOT_FALLEN => sum += i32::from(!out_of_play(b, s)),
            // 0x5c: one for each slot (a pick among them all alike).
            0x5c => sum += 1,
            5 => sum += i32::from(has_record(s) && rec.u16_at(r::STATUS) >> 3 & 1 != 0),
            6 => sum += i32::from(hidden(b, s)),
            7 => sum += i32::from(has_record(s) && rec.u16_at(r::STATUS) >> 1 & 1 != 0),
            stat::WEAK_STATE => {
                averaged += 1;
                sum += if has_record(s) { value(r::WEAK_STATE) } else { 0 };
            }
            stat::STRENGTH..=stat::ACCURACY => {
                averaged += 1;
                sum += value(r::STATS + (stat - stat::STRENGTH) as usize);
            }
            stat::POISON_PERCENT..=stat::OVERDRIVE_MAX | 0x118 => {
                averaged += 1;
                let at = match stat {
                    stat::POISON_PERCENT => r::POISON_PERCENT,
                    stat::OVERDRIVE_MODE => r::OVERDRIVE_MODE,
                    // 0x118 reads the charge too.
                    stat::OVERDRIVE | 0x118 => r::OVERDRIVE,
                    _ => r::OVERDRIVE_MAX,
                };
                sum += value(at);
            }
            stat::ON_FIELD => sum += i32::from(rec.u8_at(r::ACTIVE) != 0),
            0x16..=0x18 => sum += i32::from(rec.u8_at(r::ROM_FLAGS) >> (stat - stat::ROM_FLAG0) & 1 != 0),
            stat::IS_MONSTER => sum += i32::from(r::is_monster_slot(s)),
            stat::CENTER_SET => sum += i32::from(rec.u8_at(r::CENTER_SET) != 0),
            stat::SCRIPT_VALUE => {
                averaged += 1;
                sum += i32::from(rec.u8_at(r::SCRIPT_VALUE) as i8);
            }
            stat::ORDER => {
                averaged += 1;
                sum += i32::from(rec.u8_at(r::ORDER) as i8);
            }
            // Status word bits 4–7, 8 (byte +0x607 bit 0), 9 and 10.
            0x25..=0x28 => sum += i32::from(rec.u16_at(r::STATUS) >> (stat - 0x21) & 1),
            0x29 => sum += i32::from(rec.u8_at(0x607) & 1),
            0x2a | 0x2b => sum += i32::from(rec.u16_at(r::STATUS) >> (stat - 0x21) & 1),
            // The status counters (+0x608..+0x614): set or not.
            0x2d..=0x39 => sum += i32::from(rec.u8_at(r::STATUS_COUNTERS + (stat - 0x2d) as usize) != 0),
            // The turn and target switches (+0xddd, +0xdd6 takes turns, +0xdd9 may be targeted, +0xdd7) and +0x16.
            0x50 => sum += i32::from(rec.u8_at(0xddd) as i8),
            0x51 => sum += i32::from(rec.u8_at(r::TAKES_TURNS) as i8),
            0x52 => sum += i32::from(rec.u8_at(r::TARGETABLE) as i8),
            0x53 => sum += i32::from(rec.u8_at(0xdd7) as i8),
            0x54 => sum += i32::from(rec.u8_at(0x16) as i8),
            0x5b => sum += i32::from(rec.u8_at(0x420) as i8),
            0x85 => sum += i32::from(rec.u8_at(0x451) as i8),
            0xa6 => sum = sum.wrapping_add(rec.i32_at(0xd34)),
            0xdc => sum += i32::from(rec.u8_at(0x43b) as i8),
            stat::STANDING => sum += i32::from(!out_of_play(b, s) && !hidden(b, s)),
            stat::CTB => sum += i32::from(rec.u8_at(r::CTB)),
            0xf7 => sum += i32::from(rec.u8_at(0x44a) as i8),
            // MsGetMotionType: the move flags, bit 3 with +0x3fb.
            0x9e | 0x124 | 0x125 => {
                let flags = rec.u32_at(r::MOVE_FLAGS) | if rec.u8_at(0x3fb) != 0 { 8 } else { 0 };
                sum = sum.wrapping_add(flags as i32);
            }
            0xa2 => sum += i32::from(rec.u8_at(0x41c)),
            0xa3 => sum += i32::from(rec.u8_at(0x41d)),
            // +0x4b2 in frames at the motion speed (+0x400).
            // 0xda / 0xdb: the ROUND / Return frames (+0x4b0 / +0x4b2) at the motion speed.
            0xda => {
                let (v, speed) = (u64::from(rec.u16_at(0x4b0)), u64::from(rec.u16_at(r::MOTION_SPEED)));
                sum = sum.wrapping_add((v << 8).checked_div(speed).unwrap_or(v) as i32);
            }
            0xdb => {
                let (v, speed) = (u64::from(rec.u16_at(0x4b2)), u64::from(rec.u16_at(r::MOTION_SPEED)));
                sum = sum.wrapping_add((v << 8).checked_div(speed).unwrap_or(v) as i32);
            }
            0xe4 => sum += i32::from(rec.u8_at(0x4b8) as i8),
            stat::ATTACK_INC_SPEED => sum += i32::from(rec.u8_at(r::ATTACK_INC_SPEED)),
            stat::ATTACK_DEC_SPEED => sum += i32::from(rec.u8_at(r::ATTACK_DEC_SPEED)),
            0xe5 => sum += i32::from(rec.u8_at(r::MOTION_VARIANT)),
            0xf8 => {
                sum += i32::from(
                    rec.u8_at(r::ACTIVE) != 0
                        && !out_of_play(b, s)
                        && !hidden(b, s)
                        && rec.u8_at(r::STATUS_COUNTERS) == 0
                        && rec.u8_at(r::STATUS_COUNTERS + 1) == 0,
                )
            }
            0xf9 => {
                sum += i32::from(
                    rec.u8_at(r::ACTIVE) != 0
                        && !out_of_play(b, s)
                        && !hidden(b, s)
                        && rec.u8_at(r::STATUS_COUNTERS) == 0
                        && rec.u8_at(r::STATUS_COUNTERS + 1) == 0
                        && rec.u16_at(r::STATUS) & 0x300 == 0,
                )
            }
            0x101 => sum += i32::from(rec.u8_at(0x5c4)),
            stat::BELOW_HALF_HP => sum += i32::from(rec.u32_at(r::HP) < rec.u32_at(r::MAX_HP) >> 1),
            0x155 => {
                sum += i32::from(
                    rec.u8_at(r::ACTIVE) != 0 && !hidden(b, s) && rec.u16_at(r::STATUS2) >> 8 & 1 == 0,
                )
            }
            // btl_get_chr_stat's other cases (7b2dc0).
            0x57 => {
                if let Some(body) = b.bodies.get(s) {
                    sum = sum.wrapping_add(body.chr.i32(0x408));
                }
            }
            0x78 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x447) & 2)),
            0x81 | 0x83 | 0x8a..=0x8d | 0x10a | 0x13a..=0x149 => {
                if let Some(w) = rewards_of(b, s) {
                    let v = match stat {
                        0x81 => i32::from(w.u16_at(0x24)),
                        0x83 => i32::from(w.u16_at(0x26)),
                        0x8a => i32::from(w.u8_at(8)),
                        0x8b => i32::from(w.u8_at(9)),
                        0x8c => i32::from(w.u8_at(0xb)),
                        0x8d => i32::from(w.u8_at(0xa)),
                        0x10a => i32::from(w.u16_at(6)),
                        0x13a..=0x13d => i32::from(w.u16_at(0xc + (stat - 0x13a) as usize * 2)),
                        0x13e..=0x141 => i32::from(w.u16_at(0x18 + (stat - 0x13e) as usize * 2)),
                        0x142..=0x145 => i32::from(w.u8_at(0x14 + (stat - 0x142) as usize)),
                        _ => i32::from(w.u8_at(0x20 + (stat - 0x146) as usize)),
                    };
                    sum = sum.wrapping_add(v);
                }
            }
            0x82 => {
                if let Some(w) = rewards_of(b, s) {
                    sum = sum.wrapping_add(i32::from(w.u8_at(0x28)));
                }
            }
            0x84 => {
                if let Some(w) = rewards_of(b, s) {
                    sum = sum.wrapping_add(i32::from(w.u8_at(0x29)));
                }
            }
            0xa7 => sum = sum.wrapping_add(rec.i32_at(0xd38)),
            0xa8 => sum = sum.wrapping_add(rec.i32_at(0xd3c)),
            0xae => sum = sum.wrapping_add(i32::from(rec.u8_at(0x17) as i8) ^ 1),
            0xdd => sum = sum.wrapping_add(i32::from(steady(b, s))),
            0xf2 => sum += i32::from(out_of_play(b, s)),
            0xf3 => {
                if out_of_play(b, s) || falling(b, s) == 1 {
                    sum += 1;
                }
            }
            0xf4 => sum += i32::from(super::moves::away_from_place(b, s, rec.u8_at(r::GRAVITY_MODE))),
            0xfe => {
                let status = rec.u16_at(r::STATUS);
                if rec.u8_at(r::ACTIVE) != 0
                    && !out_of_play(b, s)
                    && falling(b, s) == 0
                    && rec.u8_at(r::STATUS_COUNTERS) == 0
                    && rec.u8_at(r::STATUS_COUNTERS + 1) == 0
                    && status & 0x300 == 0
                    && steady(b, s)
                {
                    sum += 1;
                }
            }
            0xff => sum = sum.wrapping_add(i32::from(super::hits::can_act(rec, false, false, true))),
            0x105 => sum = sum.wrapping_add((f64::from(rec.f32_at(0x4e8)) * 100.0).trunc() as i64 as i32),
            0x10c => sum = sum.wrapping_add(rec.i32_at(0x5a4)),
            0x10e => {
                sum =
                    sum.wrapping_add((f64::from(chr_cam_width(b, s)).trunc() as i64 as i32).wrapping_mul(100))
            }
            0x10f => {
                sum = sum
                    .wrapping_add((f64::from(chr_cam_height(b, s)).trunc() as i64 as i32).wrapping_mul(100))
            }
            0x110 => {
                sum = sum.wrapping_add((f64::from(chr_height(b, s)).trunc() as i64 as i32).wrapping_mul(100))
            }
            0x111 => match save {
                Some(save) => {
                    sum = sum.wrapping_add(save.u32_at(crate::items::offset::BATTLE_COUNTER) as i32)
                }
                None => {
                    log::error!("GAP: battle stat 0x111 (the save's counter) read without the save image")
                }
            },
            0x112 => sum = sum.wrapping_add(b.globals.paid_gil),
            0x113 => {
                if let Some(w) = rewards_of(b, s)
                    && sum < i32::from(w.u8_at(0x112))
                {
                    sum = i32::from(w.u8_at(0x112));
                }
            }
            0x11a => {
                let skip = (!(0xf..=0x11).contains(&s))
                    || (rec.u8_at(r::OVERDRIVE) < rec.u8_at(r::OVERDRIVE_MAX)
                        && !b.globals.script_switches[5])
                    || rec.u8_at(r::DEATH_STATE) != 0
                    || rec.u16_at(r::STATUS2) & 0x400 != 0;
                if !skip && super::hits::can_act(rec, true, true, true) {
                    sum += 1;
                }
            }
            0x11b => sum += i32::from(rec.u32_at(r::MAX_HP) <= rec.u32_at(r::HP)),
            0x11c => sum += i32::from(rec.u32_at(r::MAX_HP + 4) <= rec.u32_at(r::HP + 4)),
            0x11d => {
                if rec.u8_at(0x60e) != 0
                    && rec.u8_at(0x60f) != 0
                    && rec.u8_at(0x610) != 0
                    && rec.u8_at(0x611) != 0
                {
                    sum += 1;
                }
            }
            0x11e..=0x120 => {
                let first = [0x60b, 0x60c, 0x613][(stat - 0x11e) as usize];
                if rec.u8_at(first) != 0 || rec.u8_at(0x60d) != 0 {
                    sum += 1;
                }
            }
            0x128 => {
                sum = sum.wrapping_add((f64::from(rec.f32_at(0x4ec)).trunc() as i64 as i32).wrapping_mul(100))
            }
            0x12a => sum += i32::from(!super::places::targets_apart(b, s)),
            0x12b..=0x12d => {
                if let Some(w) = rewards_of(b, s) {
                    sum = i32::from(w.u16_at([2, 4, 0][(stat - 0x12b) as usize]));
                }
            }
            0x14d => match save {
                Some(save) => sum = sum.wrapping_add(i32::from(super::setup::save_joined(save, s))),
                None => log::error!("GAP: battle stat 0x14d (MsGetSavePlyJoin) read without the save image"),
            },
            0x159 => sum = sum.wrapping_add(i32::from(rec.u16_at(0xdde))),
            0x1e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x4ff) as i8)),
            0x1f => {
                averaged += 1;
                sum = sum.wrapping_add(i32::from(rec.u8_at(0x504) as i8));
            }
            0x20 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) & 1),
            0x21 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 1 & 1),
            0x22 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 2 & 1),
            0x23 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 3 & 1),
            0x24 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 4 & 1),
            0x2c => sum = sum.wrapping_add(i32::from(rec.u16_at(0x606)) >> 11 & 1),
            0x3a => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) & 1),
            0x3b => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 1 & 1),
            0x3c => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 2 & 1),
            0x3d => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 3 & 1),
            0x3e => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 4 & 1),
            0x3f => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 7 & 1),
            0x42 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 6 & 1),
            0x43 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 5 & 1),
            0x44 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 9 & 1),
            0x45 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 10 & 1),
            0x46 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 11 & 1),
            0x47 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 12 & 1),
            0x4a => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6bc)) >> 13 & 1),
            0x4c => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6be)) >> 15),
            0x4d => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6c0)) & 1),
            0x4e => sum = sum.wrapping_add(i32::from(rec.u16_at(0x6c0)) >> 1 & 1),
            0x4f => {
                averaged += 1;
                sum = sum.wrapping_add(i32::from(rec.u8_at(0x3f5)));
            }
            0x55 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x509) as i8)),
            0x56 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x50b) as i8)),
            0x58 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x24) as i8)),
            0x59 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x422) as i8)),
            0x5a => sum = sum.wrapping_add(i32::from(rec.u8_at(0x416))),
            0x5d => sum = sum.wrapping_add(i32::from(rec.u8_at(0x412))),
            0x5e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x43e))),
            0x5f => sum = sum.wrapping_add(i32::from(rec.u8_at(0x508) as i8)),
            0x60 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x50d) as i8)),
            0x61 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x50e) as i8)),
            0x62 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5da)) & 1),
            0x63 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5da)) >> 1 & 1),
            0x64 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5da)) >> 2 & 1),
            0x65 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5da)) >> 3 & 1),
            0x66 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5da)) >> 4 & 1),
            0x67 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5db)) & 1),
            0x68 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5db)) >> 1 & 1),
            0x69 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5db)) >> 2 & 1),
            0x6a => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5db)) >> 3 & 1),
            0x6b => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5db)) >> 4 & 1),
            0x6c => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dc)) & 1),
            0x6d => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dc)) >> 1 & 1),
            0x6e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dc)) >> 2 & 1),
            0x6f => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dc)) >> 3 & 1),
            0x70 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dc)) >> 4 & 1),
            0x71 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dd)) & 1),
            0x72 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dd)) >> 1 & 1),
            0x73 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dd)) >> 2 & 1),
            0x74 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dd)) >> 3 & 1),
            0x75 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5dd)) >> 4 & 1),
            0x76 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x426))),
            0x77 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x447)) & 1),
            0x79 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdeb))),
            0x7a => sum = sum.wrapping_add(i32::from(rec.u8_at(0x448) as i8)),
            0x7b => sum = sum.wrapping_add(i32::from(rec.u8_at(0x40a))),
            0x7c => {
                averaged += 1;
                sum = sum.wrapping_add(i32::from(rec.u8_at(0x40c)));
            }
            0x7d => sum = sum.wrapping_add(i32::from(rec.u8_at(0x41e))),
            0x7e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x41f))),
            0x7f | 0x14c => sum = sum.wrapping_add(i32::from(rec.u8_at(0x2d) as i8)),
            0x80 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xe0c))),
            0x86 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x43d) as i8)),
            0x87 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdf9) as i8)),
            0x88 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x719))),
            0x89 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x718))),
            0x8e => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdd2) as i8)),
            0x8f => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) & 1),
            0x90 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 1 & 1),
            0x91 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 2 & 1),
            0x92 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 3 & 1),
            0x93 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 4 & 1),
            0x94 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 5 & 1),
            0x95 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 6 & 1),
            0x96 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 7 & 1),
            0x97 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x617)) & 1),
            0x98 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 9 & 1),
            0x99 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 10 & 1),
            0x9a => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 11 & 1),
            0x9b => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 12 & 1),
            0x9c => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 13 & 1),
            0x9d => sum = sum.wrapping_add(i32::from(rec.u16_at(0x616)) >> 14 & 1),
            0x9f => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5c9))),
            0xa0 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5c8))),
            0xa1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x44e) as i8)),
            0xa4 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x41b))),
            0xa5 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x433) as i8)),
            0xa9 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x423))),
            0xaa => sum = sum.wrapping_add(i32::from(rec.u8_at(0xe0e))),
            0xab => sum = sum.wrapping_add(i32::from(rec.u8_at(0x425))),
            0xac => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdd3) as i8)),
            0xad => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdcd) as i8)),
            0xaf => sum = sum.wrapping_add(i32::from(rec.u8_at(0x641))),
            0xb0 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x642))),
            0xb1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x643))),
            0xb2 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x644))),
            0xb3 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x645))),
            0xb4 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x646))),
            0xb5 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x647))),
            0xb6 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x648))),
            0xb7 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x649))),
            0xb8 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64a))),
            0xb9 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64b))),
            0xba => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64c))),
            0xbb => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64d))),
            0xbc => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64e))),
            0xbd => sum = sum.wrapping_add(i32::from(rec.u8_at(0x64f))),
            0xbe => sum = sum.wrapping_add(i32::from(rec.u8_at(0x650))),
            0xbf => sum = sum.wrapping_add(i32::from(rec.u8_at(0x651))),
            0xc0 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x652))),
            0xc1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x653))),
            0xc2 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x654))),
            0xc3 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x655))),
            0xc4 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x656))),
            0xc5 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x657))),
            0xc6 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x658))),
            0xc7 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x659))),
            0xc8 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) & 1),
            0xc9 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 1 & 1),
            0xca => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 2 & 1),
            0xcb => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 3 & 1),
            0xcc => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 4 & 1),
            0xcd => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 5 & 1),
            0xce => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 6 & 1),
            0xcf => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 7 & 1),
            0xd0 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 9 & 1),
            0xd1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x65b)) & 1),
            0xd2 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 10 & 1),
            0xd3 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 11 & 1),
            0xd4 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 12 & 1),
            0xd5 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 13 & 1),
            0xd6 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x65a)) >> 14 & 1),
            0xd7 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdd8) as i8)),
            0xd8 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x19) as i8)),
            0xd9 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x1b) as i8)),
            0xde => sum = sum.wrapping_add(i32::from(rec.u8_at(0x23))),
            0xe0 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x446))),
            0xe1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdda) as i8)),
            0xe2 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xe10))),
            0xe3 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xe11))),
            0xe9 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x424))),
            0xea => sum = sum.wrapping_add(i32::from(rec.u8_at(0x4bb))),
            0xeb => sum = sum.wrapping_add(i32::from(rec.u8_at(0xf74))),
            0xec => sum = sum.wrapping_add(i32::from(rec.u8_at(0xf75))),
            0xed => sum = sum.wrapping_add(i32::from(rec.u8_at(0x18) as i8)),
            0xee => sum = sum.wrapping_add(i32::from(rec.u8_at(0x21) as i8)),
            0xef => sum = sum.wrapping_add(i32::from(rec.u8_at(0x22) as i8)),
            0xf0 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b9)) & 1),
            0xf1 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x26) as i8)),
            0xf5 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x43c) as i8)),
            0xf6 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6db))),
            0xfa => sum = sum.wrapping_add(i32::from(rec.u8_at(0x44b) as i8)),
            0xfb => sum = sum.wrapping_add(i32::from(rec.u16_at(0x400))),
            0xfc => sum = sum.wrapping_add(i32::from(rec.u8_at(0x405))),
            0xfd => sum = sum.wrapping_add(i32::from(rec.u8_at(0x4b4))),
            0x100 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5cb))),
            0x102 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6ce))),
            0x103 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5c3))),
            0x104 => sum = sum.wrapping_add(i32::from(rec.u16_at(0xe1a) as i16)),
            0x106 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6d1))),
            0x107 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 7 & 1),
            0x108 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 6 & 1),
            0x109 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 5 & 1),
            0x10b => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 9 & 1),
            0x10d => sum = sum.wrapping_add(i32::from(rec.u8_at(0x409))),
            0x114 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6df))),
            0x115 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6e0))),
            0x116 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x40d))),
            0x117 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6e1))),
            0x121 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x44f))),
            0x122 => sum = sum.wrapping_add(i32::from(rec.u16_at(0x5b8)) >> 10 & 1),
            0x123 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x40e))),
            0x126 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x700))),
            0x127 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdca) as i8)),
            0x129 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x3f8))),
            0x12e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b0))),
            0x12f => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b1))),
            0x130 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b2))),
            0x131 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b3))),
            0x132 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b4))),
            0x133 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b5))),
            0x134 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b6))),
            0x135 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x5b7))),
            0x136 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6cc))),
            0x137 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6cd))),
            0x138 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6cf))),
            0x139 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x6d0))),
            0x14a => sum = sum.wrapping_add(i32::from(rec.u8_at(0x3f9))),
            0x14e => sum = sum.wrapping_add(i32::from(rec.u8_at(0x3b))),
            0x14f => sum = sum.wrapping_add(i32::from(rec.u8_at(0x437))),
            0x150 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x1c) as i8)),
            0x151 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xddb) as i8)),
            0x152 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x442))),
            0x153 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x39) as i8)),
            0x154 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x3fb))),
            0x156 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdd1) as i8)),
            0x157 => sum = sum.wrapping_add(i32::from(rec.u8_at(0x506) as i8)),
            0x158 => sum = sum.wrapping_add(i32::from(rec.u8_at(0xdd5) as i8)),
            _ => {}
        }
    }
    if averaged > 0 { (averaged, sum / averaged) } else { (sum, sum) }
}

/// btl_filter_by_stat (7acd40): of `targets` (a target expression, or slot bits with `as_bits`), those whose
/// stat counts (or, with mode bit 0x80, does not); mode 1 keeps the highest value, 2 the lowest, 0 all. With
/// `pick`, one of several is drawn from `stream`. Returns the slots and the one picked.
#[allow(clippy::too_many_arguments)]
pub fn filter_by_stat(
    b: &mut Battle,
    slot: u8,
    targets: i32,
    stat: i32,
    stream: usize,
    mode: u32,
    as_bits: bool,
    pick: bool,
    random: Option<&mut crate::field::rng_streams::RngStreams>,
    save: Option<&[u8]>,
) -> (u32, u8) {
    let mask = if as_bits { targets as u32 } else { select(b, slot, targets, false, true) };
    let invert = mode & 0x80 != 0;
    let mode = mode & 0x7f;
    let (mut kept, mut count, mut best, mut chosen) = (0u32, 0i32, 0i32, 0xffu8);
    let mut last = 0i32;
    for s in 0..r::FULL_SLOTS {
        if mask >> s & 1 == 0 {
            continue;
        }
        let (counted, value) = get_stat_counted(b, slot, stat, s as i32, save);
        last = count;
        if (counted == 0) != invert {
            continue;
        }
        if chosen == 0xff || mode == 0 {
            kept |= 1 << s;
            count += 1;
            best = value;
            chosen = s as u8;
        } else if best != value {
            if (mode == 2 && value < best) || (mode == 1 && best < value) {
                count = 1;
                best = value;
                kept = 1 << s;
                chosen = s as u8;
            }
        } else {
            count += 1;
            kept |= 1 << s;
        }
        last = count;
    }
    if last > 1 && pick {
        if let Some(random) = random {
            let roll = random.next(stream) as i32 % count;
            let mut k = 0;
            for s in 0..r::FULL_SLOTS {
                if kept >> s & 1 != 0 {
                    if roll == k {
                        return (kept, s as u8);
                    }
                    k += 1;
                }
            }
        } else {
            log::error!("GAP: battle random target pick without the random streams");
        }
    }
    (kept, chosen)
}

/// btl_set_chr_stat (7b4b70) on the slots `target` names; returns how many records took it (a stat with no case
/// counts too). After each record's write: the status display (79eff0) when a status changed, the weak state and
/// the auto-statuses again (78d7f0, MsCheckAutoStatus; 2: also 78c740's fall) when the HP or the knocked-out bit
/// did, the parameters again (MsResetAutoStatus, MsSetRamChrParam, MsSetAutoStatus) when a base stat did.
pub fn set_stat(b: &mut Battle, slot: u8, stat: i32, target: i32, value: i32, save: &mut [u8]) -> i32 {
    // sins07_07: stat 0x88 of command 0x60ee goes to the target −5 (7a8970's rule).
    let target = if stat == 0x88 && b.globals.command_id == 0x60ee && b.encounter.name.contains("sins07_07") {
        -5
    } else {
        target
    };
    let mut value = value;
    if !b.encounter.name.contains("znkd09_00") {
        b.globals.tanker_hp_rule = false;
    } else if slot == 0x14 && stat == 0x57 && value == 4 {
        b.globals.tanker_hp_rule = true;
    } else if b.globals.tanker_hp_rule && slot == 0x14 && stat == 0 {
        value = 100;
    }
    let special = b.special();
    // The clamps and the low bit are taken once (0x14b changes the value for the records after, not these).
    let at_least_one = clamp(value, 1, 0xff) as u8;
    let byte = clamp(value, 0, 0xff) as u8;
    let percent = clamp(value, 1, 100) as u8;
    let bit = (value & 1) as u8;
    let slots = select(b, slot, target, false, true);
    let mut taken = 0;
    for s in 0..r::FULL_SLOTS {
        if slots >> s & 1 == 0 {
            continue;
        }
        let (mut display, mut auto, mut params) = (false, 0u8, false);
        match stat {
            0 => {
                auto = 1;
                let rec = b.records.get_mut(s);
                rec.set_i32(r::HP, value);
                let st = rec.u16_at(r::STATUS);
                if st & 1 != 0 && value > 0 {
                    rec.set_u16(r::STATUS, st & 0xfffe);
                }
            }
            4 => {
                let rec = b.records.get_mut(s);
                let st = rec.u16_at(r::STATUS);
                rec.set_u16(r::STATUS, st & !1 | value as u16 & 1);
                auto = 1;
                if super::turn_status::alive_change(b.records.get_mut(s), special) {
                    super::turn_status::alive_body(b, s);
                }
                display = true;
            }
            9 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(r::STATS, at_least_one);
                super::overdrive::damage_image(rec);
            }
            0x29..=0x2c => {
                let k = (stat - 0x21) as u16;
                let rec = b.records.get_mut(s);
                let v = rec.u16_at(r::STATUS) & !(1 << k) | u16::from(bit) << k;
                rec.set_u16(r::STATUS, v);
                display = true;
            }
            0x37 => {
                let rec = b.records.get_mut(s);
                let before = rec.u8_at(0x612);
                rec.set_u8(0x612, value as u8);
                display = true;
                if value != 0 && before == 0 {
                    rec.set_u8(0x6d2, 0);
                }
            }
            0x4c => {
                let rec = b.records.get_mut(s);
                let v = rec.u16_at(0x6be) & 0x7fff | u16::from(bit) << 15;
                rec.set_u16(0x6be, v);
            }
            0x54 => set_visible(b, s, 0, bit),
            0x57 => {
                b.records.get_mut(s).set_i32(0xe2c, value);
                if let Some(body) = b.bodies.get_mut(s) {
                    body.chr.set_i32(0x408, value);
                }
            }
            0x59 | 0x5a => {
                let first = select_first(b, s as u8, value);
                b.records.get_mut(s).set_u8(if stat == 0x59 { 0x422 } else { 0x416 }, first as u8);
            }
            0x61 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x50e, bit);
                rec.set_u8(0x50f, 0);
            }
            0x77 | 0x78 => {
                let m = if stat == 0x77 { 1 } else { 2 };
                let rec = b.records.get_mut(s);
                let v = if bit == 0 { rec.u8_at(0x447) & !m } else { rec.u8_at(0x447) | m };
                rec.set_u8(0x447, v);
            }
            0x7f => super::bodies::set_body_hit(b, s, 0, i32::from(bit)),
            0x81..=0x84 | 0x8a..=0x8d | 0x10a | 0x113 | 0x12b..=0x12d | 0x13a..=0x149 => {
                if r::is_monster_slot(s) && b.monster_file(s).is_some() {
                    let w = b.records.reward_mut(s);
                    match stat {
                        0x81 => w.set_u16(0x24, value as u16),
                        0x82 => w.set_u8(0x28, value as u8),
                        0x83 => w.set_u16(0x26, value as u16),
                        0x84 => w.set_u8(0x29, value as u8),
                        0x8a => w.set_u8(8, value as u8),
                        0x8b => w.set_u8(9, value as u8),
                        0x8c => w.set_u8(0xb, value as u8),
                        0x8d => w.set_u8(0xa, value as u8),
                        0x10a => w.set_u16(6, value as u16),
                        0x113 => w.set_u8(0x112, value as u8),
                        0x12b => w.set_u16(2, value as u16),
                        0x12c => w.set_u16(4, value as u16),
                        0x12d => w.set_u16(0, value as u16),
                        0x13a..=0x13d => w.set_u16(0xc + (stat - 0x13a) as usize * 2, value as u16),
                        0x13e..=0x141 => w.set_u16(0x18 + (stat - 0x13e) as usize * 2, value as u16),
                        0x142..=0x145 => w.set_u8(0x14 + (stat - 0x142) as usize, value as u8),
                        _ => w.set_u8(0x20 + (stat - 0x146) as usize, value as u8),
                    }
                }
            }
            0x97 => {
                let rec = b.records.get_mut(s);
                let v = rec.u16_at(r::STATUS2) & !0x100 | u16::from(bit) << 8;
                rec.set_u16(r::STATUS2, v);
                // 7891b0: back up (MsRelife with its states), or with +0x617 bit 0 escaped.
                if rec.u8_at(0x617) & 1 == 0 {
                    super::turn_status::relife(b.records.get_mut(s), true, special);
                    super::turn_status::relife_body(b, s);
                } else {
                    super::party::set_escaped(b, s, true);
                }
            }
            0xae => set_visible(b, s, 1, bit ^ 1),
            0xd8 => {
                b.globals.visibility_refresh_owed = true;
                set_visible(b, s, 3, bit);
            }
            0xed => set_visible(b, s, 2, bit),
            0xf1 => super::bodies::set_shadow_part_all(b, s, 0, value as u8),
            0xf2 => {
                if bit != 0 {
                    auto = 2;
                    b.records.get_mut(s).set_i32(r::HP, 0);
                }
            }
            0xfb => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x404, bit);
                rec.set_u16(0x402, 0x100);
            }
            0x105 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x44d, 1);
                rec.set_f32(0x4e8, (f64::from(value as f32) / 100.0) as f32);
            }
            0x10e..=0x110 => {
                let (at, scale) = match stat {
                    0x10e => (0x4ec, 0x3a8),
                    0x10f => (0x4f4, 0x3a4),
                    _ => (0x4f0, 0x3a4),
                };
                let k = f64::from(b.records.get(s).f32_at(scale));
                if let Some(body) = b.bodies.get_mut(s) {
                    // Ch_SetThicknessBtlCam / Ch_SetCamHeight / Ch_SetFixHeight.
                    body.chr.set_f32(at, ((f64::from(value as f32) / 100.0) as f32 as f64 / k) as f32);
                }
            }
            0x111 => {
                let at = crate::items::offset::BATTLE_COUNTER;
                let v = clamp((save.u32_at(at) as i32).wrapping_add(value), 0, 0xff);
                save.set_u32(at, v as u32);
            }
            0x112 => b.globals.paid_gil = value,
            0x117 => {
                let rec = b.records.get_mut(s);
                let v = clamp(i32::from(rec.u8_at(0x6e1)).wrapping_add(value), 0, 100);
                rec.set_u8(0x6e1, v as u8);
            }
            0x118 => {
                let rec = b.records.get_mut(s);
                let v = clamp(
                    i32::from(rec.u8_at(r::OVERDRIVE)).wrapping_add(value),
                    0,
                    i32::from(rec.u8_at(r::OVERDRIVE_MAX)),
                );
                rec.set_u8(r::OVERDRIVE, v as u8);
            }
            0x124 | 0x125 => {
                let rec = b.records.get_mut(s);
                let f = rec.i32_at(r::MOVE_FLAGS);
                rec.set_i32(r::MOVE_FLAGS, if stat == 0x124 { f & !value } else { f | value });
            }
            0x128 => b.records.get_mut(s).set_f32(0x4ec, (f64::from(value as f32) / 100.0) as f32),
            0x14b => {
                if bit != 0 {
                    let rec = b.records.get_mut(s);
                    let m = rec.u8_at(0x415);
                    // The value becomes the move's kind for the records after this one too.
                    value = i32::from(m & 0x7f);
                    if value != 7 && value != 0x10 && (m as i8) >= 0 {
                        // msMoveReset.
                        rec.set_u8(0x415, 0);
                        rec.set_u16(0x417, 0);
                    }
                }
            }
            0x14c => {
                let on =
                    if bit == 0 && b.records.get(s).u8_at(r::DEATH_STATE) == 0 { 1 } else { i32::from(bit) };
                super::bodies::set_body_hit(b, s, 3, on);
            }
            0x14d => super::setup::party_join(&mut b.globals, save, s as u8, value),
            0x14e => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x3b, bit);
                // MsSetEternalRelife.
                if rec.u8_at(0x3b) != 0 {
                    let v = rec.u16_at(r::STATUS2) | 0x200;
                    rec.set_u16(r::STATUS2, v);
                }
            }
            0x159 => b.records.get_mut(s).set_u16(0xdde, value as u16),
            0x1 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0x5d4, value);
            }
            0x2 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0x594, value);
            }
            0x3 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0x598, value);
            }
            0x5 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x8 | ((value as u16) << 3) & 0x8;
                    rec.set_u16(0x606, v);
                }
                display = true;
            }
            0x6 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x4 | ((value as u16) << 2) & 0x4;
                    rec.set_u16(0x606, v);
                }
                display = true;
            }
            0x7 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x2 | ((value as u16) << 1) & 0x2;
                    rec.set_u16(0x606, v);
                }
                display = true;
            }
            0x8 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x63d, value as u8);
            }
            0xa => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5a9, at_least_one);
            }
            0xb => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5aa, at_least_one);
            }
            0xc => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5ab, at_least_one);
            }
            0xd => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5ac, at_least_one);
            }
            0xe => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5ad, at_least_one);
            }
            0xf => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5ae, byte);
            }
            0x10 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5af, at_least_one);
            }
            0x11 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5ba, byte);
            }
            0x12 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5bb, percent);
            }
            0x13 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5bc, percent);
            }
            0x14 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5bd, percent);
            }
            0x15 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdc8, bit);
            }
            0x16 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x590) & !0x1 | (value as u8) & 0x1;
                    rec.set_u8(0x590, v);
                }
            }
            0x17 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x590) & !0x2 | ((value as u8) << 1) & 0x2;
                    rec.set_u8(0x590, v);
                }
            }
            0x18 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x590) & !0x4 | ((value as u8) << 2) & 0x4;
                    rec.set_u8(0x590, v);
                }
            }
            0x1a => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x505, bit);
            }
            0x1b => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdec, bit);
            }
            0x1c => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4fc, value as u8);
                rec.set_u8(0x509, value as u8);
                rec.set_u8(0x500, value as u8);
            }
            0x55 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x509, value as u8);
                rec.set_u8(0x500, value as u8);
            }
            0x1d => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4fe, value as u8);
                rec.set_u8(0x50b, value as u8);
                rec.set_u8(0x502, value as u8);
            }
            0x56 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x50b, value as u8);
                rec.set_u8(0x502, value as u8);
            }
            0x1e => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4ff, value as u8);
            }
            0x1f => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x504, value as u8 & 7);
            }
            0x20 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x1 | (bit as u16) & 0x1;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x21 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x2 | ((bit as u16) << 1) & 0x2;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x22 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x4 | ((bit as u16) << 2) & 0x4;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x23 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x8 | ((bit as u16) << 3) & 0x8;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x24 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x10 | ((bit as u16) << 4) & 0x10;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x25 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x10 | ((bit as u16) << 4) & 0x10;
                    rec.set_u16(0x606, v);
                }
            }
            0x26 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x20 | ((bit as u16) << 5) & 0x20;
                    rec.set_u16(0x606, v);
                }
            }
            0x27 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x40 | ((bit as u16) << 6) & 0x40;
                    rec.set_u16(0x606, v);
                }
            }
            0x28 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x606) & !0x80 | ((bit as u16) << 7) & 0x80;
                    rec.set_u16(0x606, v);
                }
            }
            0x2d => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x608, value as u8);
            }
            0x2e => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x609, value as u8);
            }
            0x2f => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60a, value as u8);
            }
            0x30 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60b, value as u8);
            }
            0x31 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60c, value as u8);
            }
            0x32 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60d, value as u8);
            }
            0x33 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60e, value as u8);
            }
            0x34 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x60f, value as u8);
            }
            0x35 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x610, value as u8);
            }
            0x36 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x611, value as u8);
            }
            0x38 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x613, value as u8);
            }
            0x39 => {
                let rec = b.records.get_mut(s);
                display = true;
                rec.set_u8(0x614, value as u8);
            }
            0x3a => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x1 | (bit as u16) & 0x1;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x3b => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x2 | ((bit as u16) << 1) & 0x2;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x3c => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x4 | ((bit as u16) << 2) & 0x4;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x3d => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x8 | ((bit as u16) << 3) & 0x8;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x3e => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x10 | ((bit as u16) << 4) & 0x10;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x3f => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x80 | ((bit as u16) << 7) & 0x80;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x42 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x40 | ((bit as u16) << 6) & 0x40;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x43 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x20 | ((bit as u16) << 5) & 0x20;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x44 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x200 | ((bit as u16) << 9) & 0x200;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x45 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x400 | ((bit as u16) << 10) & 0x400;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x46 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x800 | ((bit as u16) << 11) & 0x800;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x47 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x1000 | ((bit as u16) << 12) & 0x1000;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x4a => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6bc) & !0x2000 | ((bit as u16) << 13) & 0x2000;
                    rec.set_u16(0x6bc, v);
                }
            }
            0x4d => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6c0) & !0x1 | (bit as u16) & 0x1;
                    rec.set_u16(0x6c0, v);
                }
            }
            0x4e => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x6c0) & !0x2 | ((bit as u16) << 1) & 0x2;
                    rec.set_u16(0x6c0, v);
                }
            }
            0x4f => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x3f5, value as u8);
                rec.set_u8(0x3f6, value as u8);
            }
            0x50 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xddd, bit);
            }
            0x51 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd6, bit);
            }
            0x52 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd9, bit);
            }
            0x53 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd7, bit);
            }
            0x58 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x24, bit);
            }
            0x5b => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x420, value as u8);
            }
            0x5d => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x412, bit);
            }
            0x5e => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x43e, bit);
            }
            0x5f => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x508, bit);
            }
            0x60 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x50d, bit);
            }
            0x62 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5da) & !0x1 | bit & 0x1;
                    rec.set_u8(0x5da, v);
                }
            }
            0x63 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5da) & !0x2 | (bit << 1) & 0x2;
                    rec.set_u8(0x5da, v);
                }
            }
            0x64 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5da) & !0x4 | (bit << 2) & 0x4;
                    rec.set_u8(0x5da, v);
                }
            }
            0x65 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5da) & !0x8 | (bit << 3) & 0x8;
                    rec.set_u8(0x5da, v);
                }
            }
            0x66 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5da) & !0x10 | (bit << 4) & 0x10;
                    rec.set_u8(0x5da, v);
                }
            }
            0x67 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5db) & !0x1 | bit & 0x1;
                    rec.set_u8(0x5db, v);
                }
            }
            0x68 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5db) & !0x2 | (bit << 1) & 0x2;
                    rec.set_u8(0x5db, v);
                }
            }
            0x69 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5db) & !0x4 | (bit << 2) & 0x4;
                    rec.set_u8(0x5db, v);
                }
            }
            0x6a => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5db) & !0x8 | (bit << 3) & 0x8;
                    rec.set_u8(0x5db, v);
                }
            }
            0x6b => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5db) & !0x10 | (bit << 4) & 0x10;
                    rec.set_u8(0x5db, v);
                }
            }
            0x6c => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dc) & !0x1 | bit & 0x1;
                    rec.set_u8(0x5dc, v);
                }
            }
            0x6d => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dc) & !0x2 | (bit << 1) & 0x2;
                    rec.set_u8(0x5dc, v);
                }
            }
            0x6e => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dc) & !0x4 | (bit << 2) & 0x4;
                    rec.set_u8(0x5dc, v);
                }
            }
            0x6f => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dc) & !0x8 | (bit << 3) & 0x8;
                    rec.set_u8(0x5dc, v);
                }
            }
            0x70 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dc) & !0x10 | (bit << 4) & 0x10;
                    rec.set_u8(0x5dc, v);
                }
            }
            0x71 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dd) & !0x1 | bit & 0x1;
                    rec.set_u8(0x5dd, v);
                }
            }
            0x72 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dd) & !0x2 | (bit << 1) & 0x2;
                    rec.set_u8(0x5dd, v);
                }
            }
            0x73 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dd) & !0x4 | (bit << 2) & 0x4;
                    rec.set_u8(0x5dd, v);
                }
            }
            0x74 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dd) & !0x8 | (bit << 3) & 0x8;
                    rec.set_u8(0x5dd, v);
                }
            }
            0x75 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u8_at(0x5dd) & !0x10 | (bit << 4) & 0x10;
                    rec.set_u8(0x5dd, v);
                }
            }
            0x76 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x426, bit);
            }
            0x79 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdeb, value as u8);
            }
            0x7a => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x448, bit);
            }
            0x7b => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x40a, bit);
            }
            0x7c => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x40c, value as u8);
            }
            0x7d => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41e, bit);
            }
            0x7e => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41f, bit);
            }
            0x80 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xe0c, value as u8);
            }
            0x85 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x451, value as u8);
            }
            0x86 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x43d, value as u8);
            }
            0x87 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdf9, value as u8);
            }
            0x88 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x719, bit);
            }
            0x89 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x718, bit);
            }
            0x8e => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd2, bit);
            }
            0x8f => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x1 | (bit as u16) & 0x1;
                    rec.set_u16(0x616, v);
                }
            }
            0x90 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x2 | ((bit as u16) << 1) & 0x2;
                    rec.set_u16(0x616, v);
                }
            }
            0x91 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x4 | ((bit as u16) << 2) & 0x4;
                    rec.set_u16(0x616, v);
                }
            }
            0x92 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x8 | ((bit as u16) << 3) & 0x8;
                    rec.set_u16(0x616, v);
                }
            }
            0x93 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x10 | ((bit as u16) << 4) & 0x10;
                    rec.set_u16(0x616, v);
                }
            }
            0x94 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x20 | ((bit as u16) << 5) & 0x20;
                    rec.set_u16(0x616, v);
                }
            }
            0x95 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x40 | ((bit as u16) << 6) & 0x40;
                    rec.set_u16(0x616, v);
                }
            }
            0x96 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x80 | ((bit as u16) << 7) & 0x80;
                    rec.set_u16(0x616, v);
                }
            }
            0x98 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x200 | ((bit as u16) << 9) & 0x200;
                    rec.set_u16(0x616, v);
                }
            }
            0x99 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x400 | ((bit as u16) << 10) & 0x400;
                    rec.set_u16(0x616, v);
                }
            }
            0x9a => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x800 | ((bit as u16) << 11) & 0x800;
                    rec.set_u16(0x616, v);
                }
            }
            0x9b => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x1000 | ((bit as u16) << 12) & 0x1000;
                    rec.set_u16(0x616, v);
                }
            }
            0x9c => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x2000 | ((bit as u16) << 13) & 0x2000;
                    rec.set_u16(0x616, v);
                }
            }
            0x9d => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x616) & !0x4000 | ((bit as u16) << 14) & 0x4000;
                    rec.set_u16(0x616, v);
                }
            }
            0x9e => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0x4ac, value);
            }
            0x9f => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5c9, value as u8);
            }
            0xa0 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5c8, value as u8);
            }
            0xa1 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x44e, value as u8);
            }
            0xa2 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41c, value as u8);
            }
            0xa3 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41d, value as u8);
            }
            0xa4 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x41b, value as u8);
            }
            0xa5 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x433, value as u8);
            }
            0xa6 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0xd34, value);
            }
            0xa7 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0xd38, value);
            }
            0xa8 => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0xd3c, value);
            }
            0xa9 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x423, value as u8);
            }
            0xaa => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xe0e, value as u8);
            }
            0xab => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x425, value as u8);
            }
            0xac => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd3, bit);
            }
            0xad => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdcd, bit);
            }
            0xb0 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x642, value as u8);
            }
            0xb1 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x643, value as u8);
            }
            0xb2 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x644, value as u8);
            }
            0xb3 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x645, value as u8);
            }
            0xb4 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x646, value as u8);
            }
            0xb5 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x647, value as u8);
            }
            0xb6 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x648, value as u8);
            }
            0xb7 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x649, value as u8);
            }
            0xb8 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64a, value as u8);
            }
            0xb9 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64b, value as u8);
            }
            0xba => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64c, value as u8);
            }
            0xbb => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64d, value as u8);
            }
            0xbc => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64e, value as u8);
            }
            0xbd => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x64f, value as u8);
            }
            0xbe => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x650, value as u8);
            }
            0xbf => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x651, value as u8);
            }
            0xc0 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x652, value as u8);
            }
            0xc1 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x653, value as u8);
            }
            0xc2 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x654, value as u8);
            }
            0xc3 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x655, value as u8);
            }
            0xc4 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x656, value as u8);
            }
            0xc5 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x657, value as u8);
            }
            0xc6 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x658, value as u8);
            }
            0xc7 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x659, value as u8);
            }
            0xc8 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x1 | (bit as u16) & 0x1;
                    rec.set_u16(0x65a, v);
                }
            }
            0xc9 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x2 | ((bit as u16) << 1) & 0x2;
                    rec.set_u16(0x65a, v);
                }
            }
            0xca => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x4 | ((bit as u16) << 2) & 0x4;
                    rec.set_u16(0x65a, v);
                }
            }
            0xcb => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x8 | ((bit as u16) << 3) & 0x8;
                    rec.set_u16(0x65a, v);
                }
            }
            0xcc => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x10 | ((bit as u16) << 4) & 0x10;
                    rec.set_u16(0x65a, v);
                }
            }
            0xcd => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x20 | ((bit as u16) << 5) & 0x20;
                    rec.set_u16(0x65a, v);
                }
            }
            0xce => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x40 | ((bit as u16) << 6) & 0x40;
                    rec.set_u16(0x65a, v);
                }
            }
            0xcf => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x80 | ((bit as u16) << 7) & 0x80;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd0 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x200 | ((bit as u16) << 9) & 0x200;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd1 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x100 | ((bit as u16) << 8) & 0x100;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd2 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x400 | ((bit as u16) << 10) & 0x400;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd3 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x800 | ((bit as u16) << 11) & 0x800;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd4 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x1000 | ((bit as u16) << 12) & 0x1000;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd5 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x2000 | ((bit as u16) << 13) & 0x2000;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd6 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x65a) & !0x4000 | ((bit as u16) << 14) & 0x4000;
                    rec.set_u16(0x65a, v);
                }
            }
            0xd7 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd8, bit);
            }
            0xd9 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x1b, bit);
            }
            0xda => {
                let rec = b.records.get_mut(s);
                rec.set_u16(0x4b0, value as u16);
            }
            0xdb => {
                let rec = b.records.get_mut(s);
                rec.set_u16(0x4b2, value as u16);
            }
            0xdc => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x43b, value as u8);
            }
            0xde => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x23, bit);
            }
            0xe0 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x446, value as u8);
            }
            0xe1 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdda, bit);
            }
            0xe2 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xe10, value as u8);
            }
            0xe3 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xe11, value as u8);
            }
            0xe4 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4b8, value as u8);
            }
            0xe5 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x408, value as u8);
            }
            0xe6 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4b9, value as u8);
            }
            0xe7 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4ba, value as u8);
            }
            0xe8 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x65c, value as u8);
            }
            0xe9 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x424, value as u8);
            }
            0xea => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4bb, value as u8);
            }
            0xeb => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xf74, value as u8);
            }
            0xec => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xf75, value as u8);
            }
            0xee => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x21, bit);
            }
            0xef => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x22, bit);
            }
            0xf0 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x100 | ((value as u16) << 8) & 0x100;
                    rec.set_u16(0x5b8, v);
                }
            }
            0xf5 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x43c, value as u8);
            }
            0xf6 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6db, value as u8);
            }
            0xf7 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x44a, value as u8);
            }
            0xfa => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x44b, value as u8);
            }
            0xfc => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x405, bit);
            }
            0xfd => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x4b4, bit);
            }
            0x100 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5cb, bit);
            }
            0x101 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5c4, value as u8);
            }
            0x102 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6ce, bit);
            }
            0x103 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x5c3, value as u8);
            }
            0x104 => {
                let rec = b.records.get_mut(s);
                rec.set_u16(0xe1a, value as u16);
            }
            0x106 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6d1, value as u8);
            }
            0x107 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x80 | ((bit as u16) << 7) & 0x80;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x108 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x40 | ((bit as u16) << 6) & 0x40;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x109 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x20 | ((bit as u16) << 5) & 0x20;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x10b => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x200 | ((bit as u16) << 9) & 0x200;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x10c => {
                let rec = b.records.get_mut(s);
                rec.set_i32(0x5a4, value);
            }
            0x10d => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x409, value as u8);
            }
            0x114 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6df, value as u8);
            }
            0x115 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6e0, value as u8);
            }
            0x116 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x40d, value as u8);
            }
            0x121 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x44f, value as u8);
            }
            0x122 => {
                let rec = b.records.get_mut(s);
                {
                    let v = rec.u16_at(0x5b8) & !0x400 | ((bit as u16) << 10) & 0x400;
                    rec.set_u16(0x5b8, v);
                }
            }
            0x123 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x40e, value as u8);
            }
            0x126 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x700, value as u8);
            }
            0x127 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdca, bit);
            }
            0x129 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x3f8, bit);
            }
            0x12e => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b0, value as u8);
            }
            0x12f => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b1, value as u8);
            }
            0x130 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b2, value as u8);
            }
            0x131 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b3, value as u8);
            }
            0x132 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b4, value as u8);
            }
            0x133 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b5, value as u8);
            }
            0x134 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b6, value as u8);
            }
            0x135 => {
                let rec = b.records.get_mut(s);
                params = true;
                rec.set_u8(0x5b7, value as u8);
            }
            0x136 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6cc, value as u8);
            }
            0x137 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6cd, value as u8);
            }
            0x138 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6cf, bit);
            }
            0x139 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x6d0, bit);
            }
            0x14a => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x3f9, bit);
            }
            0x14f => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x437, bit);
            }
            0x150 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x1c, bit);
            }
            0x151 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xddb, bit);
            }
            0x152 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x442, value as u8);
            }
            0x153 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x39, value as u8);
            }
            0x154 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x3fb, value as u8);
            }
            0x157 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0x506, bit);
            }
            0x158 => {
                let rec = b.records.get_mut(s);
                rec.set_u8(0xdd5, bit);
            }
            _ => {}
        }
        taken += 1;
        if display {
            super::display::status_display(b, s);
        }
        if auto != 0 {
            super::setup::weak_state(b.records.get_mut(s), special);
            super::turn_status::check_auto_status_shown(b, s);
            if auto == 2 {
                let mut random = std::mem::take(&mut b.random);
                super::hits::falls(b, s, s, &mut random, save, 1);
                b.random = random;
            }
        }
        if params {
            super::turn_status::reset_auto_status(b.records.get_mut(s));
            match b.tables.clone() {
                Some(tables) if s < 0x12 => {
                    super::setup::reset_params(b.records.get_mut(s), save, s, &tables)
                }
                _ => log::error!(
                    "GAP: battle MsSetRamChrParam for slot {s:#x} without the tables or a party slot"
                ),
            }
            super::setup::set_auto_status(b.records.get_mut(s));
        }
    }
    taken
}

/// 7a9150: a timed move of the worker's record (lower, extra, short, slow down, speed up, frames, start, kind
/// popped from the top); none with no frames.
fn timed_move(b: &mut Battle, c: &mut NativeCall<'_>, marks: bool) -> Value {
    if timed_move_with(b, c, 0.0) && marks {
        let slot = usize::from(own_slot(b, c));
        b.records.get_mut(slot).set_u8(0x418, 1);
    }
    Value::Int(0)
}

/// 7a9150(…, last): the timed move's arguments popped (lower, extra, short, slow down, speed up, frames, start,
/// kind) and the move set with `last` as its final argument; whether it was (a record and frames).
pub(super) fn timed_move_with(b: &mut Battle, c: &mut NativeCall<'_>, last: f32) -> bool {
    let lower = c.stack.pop_float();
    let extra = c.stack.pop_float();
    let short = c.stack.pop_float();
    let slow = c.stack.pop_int();
    let speed_up = c.stack.pop_int();
    let frames = c.stack.pop_int();
    let start = c.stack.pop_float();
    let kind = c.stack.pop_int();
    let slot = usize::from(own_slot(b, c));
    if !has_record(slot) || frames < 1 {
        return false;
    }
    let other = b.records.get(slot).u8_at(0x416);
    super::moves::set_move(
        b, slot, kind as u8, other, start, frames, speed_up, slow, short, extra, lower, last,
    );
    true
}

/// 7a9a40(slot, kind): how far the record's body is from the move point of `kind`, less the point's own
/// distance.
pub(super) fn move_point_distance(b: &Battle, s: usize, kind: u8) -> f32 {
    let (point, away) = super::places::move_point(b, s, kind);
    let here = super::places::body_place(b, s);
    super::places::length(super::places::sub(here, point)) - away
}

/// 796070: the record's gravity mode (+0x34; its body's height mode); the old one (1 past the records).
pub(super) fn set_gravity_mode(b: &mut Battle, s: usize, mode: i32) -> i32 {
    if s >= r::FULL_SLOTS {
        return 1;
    }
    let old = b.records.get(s).u8_at(r::GRAVITY_MODE) as i8;
    b.records.get_mut(s).set_u8(r::GRAVITY_MODE, mode as u8);
    if let Some(body) = b.bodies.get_mut(s) {
        body.chr.set_u8(crate::chr::HEIGHT_MODE, mode as u8);
    }
    i32::from(old)
}

/// A gap reported once per battle.
pub(super) fn gap_once(b: &mut Battle, what: &'static str) {
    if b.globals.gaps.insert(what) {
        log::error!("GAP: battle {what}");
    }
}

/// A byte of the worker's own record (0 without one).
fn own_byte(b: &Battle, c: &NativeCall<'_>, at: usize) -> Value {
    let slot = usize::from(own_slot(b, c));
    Value::Int(if has_record(slot) { i32::from(b.records.get(slot).u8_at(at)) } else { 0 })
}

/// btl_get_chr_fstat (7b2c90): the record's motion distances and speeds, 9 the model parameter; the start
/// distance, the offset and the model parameter are 10 more when the next hit of its command missed (result 1).
pub(super) fn get_float_stat(b: &Battle, slot: u8, stat: i32) -> f32 {
    let s = usize::from(slot);
    if !has_record(s) {
        return 0.0;
    }
    let rec = b.records.get(s);
    let v = match stat {
        0 => rec.f32_at(r::ATTACK_START_DISTANCE),
        1 => rec.f32_at(r::ATTACK_OFFSET),
        2 => return rec.f32_at(r::BACK_JUMP_DISTANCE),
        3 => return rec.f32_at(r::RUN_SPEED),
        4 => return rec.f32_at(r::RUN_RETURN_SPEED),
        5 => return rec.f32_at(r::RUN_FIRST_SPEED),
        6 => return rec.f32_at(r::RUN_ACCELERATION),
        7 => return rec.f32_at(r::WEIGHT),
        8 => return rec.f32_at(r::ATTACK_HEIGHT),
        9 => rec.f32_at(r::MODEL_PARAMETER),
        _ => return 0.0,
    };
    if stat == 9 {
        return v;
    }
    let m = select(b, slot, -0x10, false, true);
    let first = (0..r::FULL_SLOTS).find(|&t| m >> t & 1 != 0).unwrap_or(0xff);
    if super::hits::damage_result(b, s, first).0 == 1 { v + 10.0 } else { v }
}

/// btl_set_chr_fstat (7b4a90): the record's motion distances and speeds; 9 the model parameter (the model's
/// own copy is not set, 0082b880).
pub(super) fn set_float_stat(b: &mut Battle, slot: u8, stat: i32, v: f32) {
    const AT: [usize; 9] = [
        r::ATTACK_START_DISTANCE,
        r::ATTACK_OFFSET,
        r::BACK_JUMP_DISTANCE,
        r::RUN_SPEED,
        r::RUN_RETURN_SPEED,
        r::RUN_FIRST_SPEED,
        r::RUN_ACCELERATION,
        r::WEIGHT,
        r::ATTACK_HEIGHT,
    ];
    let rec = b.records.get_mut(usize::from(slot));
    match stat {
        0..=8 => rec.set_f32(AT[stat as usize], v),
        9 => {
            rec.set_u8(r::MODEL_PARAMETER_SET, 1);
            rec.set_f32(r::MODEL_PARAMETER, v);
            log::trace!("battle slot {slot:#x}: model float 9 not applied (0082b880)");
        }
        _ => {}
    }
}

/// btl_set_cmd_flag (79b470): a character's use flag (+0xdd4, command id 0x0nnn) or a command's bit in the
/// record's command flags (+0x690, ids 0x3nnn).
pub fn set_command_flag(b: &mut Battle, slot: usize, command: u32, on: bool) {
    match command >> 12 {
        0 => b.records.get_mut((command & 0xfff) as usize).set_u8(r::COMMANDS_ON, u8::from(on)),
        3 => {
            let rec = b.records.get_mut(slot);
            let at = r::COMMAND_FLAGS + ((command & 0xfff) as usize >> 4) * 2;
            let bit = 1u16 << (command & 0xf);
            let v = rec.u16_at(at);
            rec.set_u16(at, if on { v | bit } else { v & !bit });
        }
        _ => {}
    }
}

/// MsNearRag: `to` as the angle nearest `from` (the difference brought into [0, 2π) with the float 2π, then
/// above π taken the other way round), with the original's float steps.
pub fn near_angle(from: f32, to: f32) -> f32 {
    const TURN: f64 = 6.283_185_482_025_146_5;
    const HALF_TURN: f64 = 3.141_592_741_012_573_2;
    let difference = f64::from(to - from) as f32;
    let turns = (f64::from(difference) / TURN).trunc() as i32 as f32;
    let mut rest = (f64::from(difference) - f64::from(turns) * TURN) as f32;
    if rest < 0.0 {
        rest = (f64::from(rest) + TURN) as f32;
    }
    if f64::from(rest) < HALF_TURN {
        (f64::from(from) + f64::from(rest)) as f32
    } else {
        (f64::from(from) - TURN + f64::from(rest)) as f32
    }
}

/// MsSetChrTransparentVisible(slot, from, to, frames, flags): with a body and flags bit 0, the shade alpha
/// (+0x40) `to`, +0x423 cleared, shown (MsSetChrVisibleAppear 1), and so the records it carries (+0x43f, with
/// +0x440); the transparency from `from` over `frames`, its weapons' too.
pub fn transparent_visible(b: &mut Battle, slot: usize, from: f32, to: f32, frames: i32, flags: u32) -> bool {
    if slot >= r::FULL_SLOTS || b.bodies.get(slot).is_none() || flags & 1 == 0 {
        return false;
    }
    b.records.get_mut(slot).set_f32(0x40, to);
    b.records.get_mut(slot).set_u8(0x423, 0);
    set_visible(b, slot, 1, 1);
    super::bodies::set_transparency(b, slot, from, 0);
    super::bodies::set_transparency(b, slot, to, frames);
    for k in 0..2 {
        let w = super::bodies::weapon_slot(slot, k);
        if w < r::SLOTS && b.bodies.get(w).is_some() {
            b.records.get_mut(w).set_f32(0x40, to);
            super::bodies::set_transparency(b, w, from, 0);
            super::bodies::set_transparency(b, w, to, frames);
        }
    }
    if b.records.get(slot).u8_at(0x440) != 0 {
        for s in 0..r::FULL_SLOTS {
            if usize::from(b.records.get(s).u8_at(0x43f)) == slot {
                transparent_visible(b, s, from, to, frames, flags);
            }
        }
    }
    true
}

/// The bodies the spells' cameras hid shown again, once any was hidden (a battle event or camera asked for next
/// shows them first).
pub fn visibility_refresh(b: &mut Battle) {
    if !b.globals.visibility_refresh_owed {
        return;
    }
    for s in 0..r::FULL_SLOTS {
        set_visible(b, s, 3, 1);
    }
}

/// 797080: one of a record's four visibility parts (+0x16 + `part`) set; it shows (+0x15) only with all four
/// (one waiting to, +0x36, then also marks +0x1f; 7fb290 on its model). The record it carries (+0x13) and those that follow it
/// (+0x43f, with +0x440) follow, and its two weapons (with +0x1d).
pub fn set_visible(b: &mut Battle, slot: usize, part: usize, on: u8) {
    let slot = slot & 0xff;
    let has_body = b.bodies.get(slot).is_some();
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x16 + part, on);
    let shown = (0..4).all(|k| rec.u8_at(0x16 + k) != 0);
    rec.set_u8(r::SHOWN, u8::from(shown));
    let pending = shown && rec.u8_at(r::SHOW_PENDING) != 0;
    if pending && has_body {
        rec.set_u8(r::SHOW_PENDING, 0);
        rec.set_u8(0x1f, 1);
        b.et_calls.push(crate::et::status::EtCall::BindEffectsOn(slot as u8));
    }
    // With a body: hidden, it leaves the walk mesh, its normals off and no shadow (part 1); shown, the record's
    // map id (+0x32), normals (+0x33) and shadow; body hit part 1 follows. A show pending on a record with no
    // body skips this.
    if has_body {
        let (map, norm) = (rec.u8_at(r::MAP_ID) as i8, rec.u8_at(0x33) as i8);
        // (The remaster's: this one waits for the camera's cut.)
        let late = !shown && b.late_hide.asked && b.late_hide.before_cut;
        if late {
            b.late_hide.asked = false;
            b.late_hide.bodies.push(slot);
        }
        if let Some(body) = b.bodies.get_mut(slot) {
            // Ch_SetHideBattle, Ch_SetHideEffect.
            if !late {
                super::bodies::set_hide_bits(&mut body.chr, !shown, super::bodies::HIDE_BATTLE);
                super::bodies::set_hide_bits(&mut body.chr, !shown, super::bodies::HIDE_EFFECT);
            }
            super::bodies::set_map_id(&mut body.chr, if shown { i32::from(map) } else { 0 });
            super::bodies::set_calc_norm(&mut body.chr, if shown { i32::from(norm) } else { 0 });
        }
        super::bodies::set_shadow_part(b, slot, 1, if shown { 0xff } else { 0 });
        super::bodies::set_body_hit(b, slot, 1, i32::from(shown));
    }
    let rec = b.records.get(slot);
    let carried = rec.u8_at(0x13);
    let leads = rec.u8_at(0x440) != 0;
    if carried != 0xff {
        set_visible(b, usize::from(carried), part, on);
    }
    if leads {
        for s in 0..r::FULL_SLOTS {
            if usize::from(b.records.get(s).u8_at(0x43f)) == slot {
                set_visible(b, s, part, on);
            }
        }
    }
    super::bodies::weapons_visible(b, slot, shown);
}

fn mouth_auto_talk(b: &mut Battle, c: &mut NativeCall<'_>, on: bool) -> Value {
    let slot = own_slot(b, c);
    let mut target = c.stack.pop_int();
    if b.globals.voice_rule && target == 5 {
        target = 0;
    }
    let m = select(b, slot, target, false, true);
    let first = (0..r::FULL_SLOTS).find(|&s| m >> s & 1 != 0).map_or(-1, |s| s as i32);
    // MsGetChrHandle, then Ch_MouthSetAutoTalk (834770): the body's +0x4d4.
    if let Some(body) = usize::try_from(first).ok().and_then(|s| b.bodies.get_mut(s)) {
        body.chr.set_u8(0x4d4, u8::from(on));
    }
    Value::Int(first)
}

pub(super) fn call(f: fn(&mut Battle, &mut NativeCall<'_>) -> Value) -> Native<Battle> {
    Native { init: None, wait: None, result: Some(f) }
}

/// MsMagicEffectStart (79e8c0) on `slot`: −1, or 0 when the record has none to start.
pub fn magic_effect_start(b: &mut Battle, slot: u8, n: i32) -> i32 {
    let s = usize::from(slot);
    let special = b.special();
    let rec = b.records.get(s);
    if rec.u32_at(0xea0) != 0 || rec.u8_at(0xe0f) == 0 {
        return -1;
    }
    let kind = if n == 0 {
        if !special && rec.u8_at(0x505) == 0 {
            if rec.u8_at(0x5c0) != 0 { 0x34 } else { u32::from(rec.u8_at(0xe10)) }
        } else if rec.u8_at(0x5c0) != 0 {
            0x35
        } else {
            u32::from(rec.u8_at(0xe11))
        }
    } else if special || rec.u8_at(0x505) != 0 {
        0x21
    } else {
        0x20
    };
    if kind == 0 {
        return -1;
    }
    let (sound, other) = match kind {
        0x1e | 0x1f | 0x37 | 0x38 => (0x19u16, None),
        0x20 | 0x21 => (0x1a, Some(usize::from(b.globals.called_aeon))),
        0x34 | 0x35 => (0x3e, None),
        _ => (0, None),
    };
    super::sounds::reg_play(b, slot, u32::from(sound));
    let rec = b.records.get_mut(s);
    let counter = rec.u16_at(0xe24);
    let id = crate::et::status::effect_attribute(counter, 5, slot);
    rec.set_u16(0xe24, counter.wrapping_add(1));
    rec.set_u16(0xf76, sound);
    if let Some(o) = other {
        b.records.get_mut(o).set_u16(0xf76, sound);
    }
    b.et_calls.push(crate::et::status::EtCall::BindEffect {
        file: crate::et::status::EtFile::Battle,
        n: 0,
        thread: kind,
        id,
    });
    b.records.get_mut(s).set_u32(0xea0, id);
    -1
}

/// 70e5 / 70e6: a normal (`HIT` false) or hit look on the first slot the target names.
fn reg_look<const HIT: bool>(b: &mut Battle, c: &mut NativeCall<'_>) -> Value {
    let thread = c.stack.pop_int() as u32;
    let n = c.stack.pop_int() as u32;
    let target = c.stack.pop_int();
    let slot = own_slot(b, c);
    let first = select_first(b, slot, target);
    if first < 0 {
        log::error!("battle: 70e5 / 70e6 target {target} names no record (the original reads none)");
        return Value::Int(0);
    }
    if HIT {
        super::display::reg_hit(b, first as u8, n, thread);
    } else {
        super::display::reg_nom(b, first as u8, n, thread);
    }
    Value::Int(0)
}

/// 7947f0: the first slot a target expression names (−1 none).
pub fn select_first(b: &Battle, slot: u8, target: i32) -> i32 {
    let m = select(b, slot, target, false, true);
    (0..r::FULL_SLOTS as i32).find(|&s| m >> s & 1 != 0).unwrap_or(-1)
}

/// Register the battle natives ported so far.
/// A message window's number as the natives take it.
pub(super) fn message_window(n: i32) -> usize {
    n.clamp(0, 6) as usize
}

/// Whether a message window's text is all shown and confirm goes down.
fn message_read(b: &Battle, window: usize) -> bool {
    b.message_states[window] == 3 && b.message_confirm
}

pub fn register(n: &mut Natives<Battle>) {
    super::script_calls::register(n);
    // 701e(a, b) (7a6870): how many slots both target expressions name (slots 0..0x1e). None of them with magic
    // 0x92 playing (MagicFile_GetMagicId 9da3b0) and its coin set in battle 0x02350000, 0x02360000 or 0x02380000
    // (782970): the coin is dropped (DAT 12fb7e0 = 0).
    n.register(
        0x701e,
        call(|b, c| {
            let second = c.stack.pop_int();
            let first = c.stack.pop_int();
            let slot = own_slot(b, c);
            let (m1, m2) = (select(b, slot, first, false, true), select(b, slot, second, false, true));
            let n = (m1 & m2 & 0x7fff_ffff).count_ones() as i32;
            let label = u32::from(b.area_id) << 16 | u32::from(b.encounter.battle.formation_id);
            if b.magic_file == Some(0x92)
                && b.magic_coin
                && n == 0
                && matches!(label, 0x0235_0000 | 0x0236_0000 | 0x0238_0000)
            {
                b.magic_coin = false;
            }
            Value::Int(n)
        }),
    );
    // 7021(target): the first slot's monster id (+0xe), −1 none.
    n.register(
        0x7021,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            Value::Int(if first < 0 { -1 } else { i32::from(b.records.get(first as usize).u16_at(0xe)) })
        }),
    );
    // 700d(kind, n): MsGetDirDivide: the turn from the body's facing to the move point of `kind` (7a9ac0) as a
    // whole number, ((1 − it) mod 2n) / 2 (none past the point: 0); with +0x44e set a negative n gives nothing.
    n.register(
        0x700d,
        call(|b, c| {
            let n = c.stack.pop_int();
            let kind = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Int(0);
            }
            let s = usize::from(slot);
            let n = if b.records.get(s).u8_at(0x44e) == 0 {
                n.abs()
            } else if n < 0 {
                return Value::Int(0);
            } else {
                n
            };
            let here = super::places::body_place(b, s);
            let (point, _) = super::places::move_point(b, s, kind as u8);
            let facing = super::places::near(0.0, super::places::facing(b, s).unwrap_or(0.0));
            let d = if super::places::distance(point, here) != 0.0 {
                let (to, _, _) = super::places::polar(point, Some(here));
                super::places::near(facing, to) - facing
            } else {
                0.0
            };
            if n == 0 {
                return Value::Int(0);
            }
            Value::Int(((1 - d as i32) % (n * 2)) / 2)
        }),
    );
    // 701d: the record's +0x420.
    n.register(0x701d, call(|b, c| own_byte(b, c, 0x420)));
    // 702e(kind): how far the body is from the move point of `kind`, less the point's own distance (7a9a40).
    n.register(
        0x702e,
        call(|b, c| {
            let kind = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Float(0.0);
            }
            let s = usize::from(slot);
            Value::Float(move_point_distance(b, s, kind as u8))
        }),
    );
    // 7031: the record's motion script runs (+0x432).
    n.register(
        0x7031,
        call(|b, c| {
            let slot = own_slot(b, c);
            if slot != 0xff {
                b.records.get_mut(usize::from(slot)).set_u8(r::MOTION_RUNNING, 1);
            }
            Value::Int(0)
        }),
    );
    // 7034(result): the battle ends with `result` (DAT c9f1; a running battle starts ending, a8e0 2).
    n.register(
        0x7034,
        call(|b, c| {
            b.globals.end_result = c.stack.pop_int() as u8;
            if b.globals.end_state == super::end_flow::phase::RUNNING {
                b.globals.end_state = super::end_flow::phase::CHECK;
            }
            Value::Int(0)
        }),
    );
    // 704a(target): how many of the slots named are on the move (+0x415).
    n.register(
        0x704a,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = select(b, slot, target, false, true);
            Value::Int(
                (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0 && b.records.get(s).u8_at(0x415) != 0).count()
                    as i32,
            )
        }),
    );
    // 704c(target): wait until none of the slots named runs a motion script (+0x432).
    n.register(
        0x704c,
        Native {
            init: Some(|b, c| {
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                let m = select(b, slot, target, false, true);
                c.scratch[0] = m as i32;
            }),
            wait: Some(|b, c| {
                let m = c.scratch[0] as u32;
                let busy = (0..r::FULL_SLOTS)
                    .any(|s| m >> s & 1 != 0 && b.records.get(s).u8_at(r::MOTION_RUNNING) != 0);
                if busy { 0 } else { 5 }
            }),
            result: None,
        },
    );
    // 707f(target): the first slot named back at its battle place and facing (7ab2a0).
    n.register(
        0x707f,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 {
                let s = first as usize;
                let f = super::places::battle_facing(b.records.get(s));
                super::places::set_facing(b, s, f);
                let p = super::places::battle_place(b, s);
                super::places::reset_body_place(b, s, p);
            }
            Value::Int(0)
        }),
    );
    // 7087(target, sound, frames): the fade of the first slot's own sound (MsChrSEfade).
    n.register(
        0x7087,
        call(|b, c| {
            let frames = c.stack.pop_int();
            let sound = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 {
                super::sounds::chr_fade(b, first as usize, sound, frames);
            }
            Value::Int(0)
        }),
    );
    // 70a1(target): the first slot's place: a monster's +0xc, a party member's −6 − its front-line index; 0xff.
    n.register(
        0x70a1,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first < 0 {
                return Value::Int(0xff);
            }
            let s = first as usize;
            if r::is_monster_slot(s) {
                return Value::Int(i32::from(b.records.get(s).u8_at(0xc)));
            }
            // DAT c895.. as 0x12 bytes: the front line, the line kept as an aeon was called (c89c), the reserve.
            let order =
                b.front_line.iter().chain(b.called_from.0.iter()).chain(b.reserve_order.iter()).take(0x12);
            match order.enumerate().find(|&(_, &f)| usize::from(f) == s) {
                Some((i, _)) => Value::Int(-(i as i32) - 6),
                None => Value::Int(0xff),
            }
        }),
    );
    // 70e2(target, v) (7a32a0): the first slot's body (btl_select_first_chr(own, target, 0, 1)), when it has one,
    // gets texture animation request 4 with v (83d040: v's low byte the pattern, the next its flags).
    n.register(
        0x70e2,
        call(|b, c| {
            let v = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 && !super::bodies::set_texture_animation(b, first as usize, 4, v as u32) {
                gap_once(b, "70e2 before the body's face data was looked up");
            }
            Value::Int(0)
        }),
    );
    // 800d(id, v) / 8000(group, on) / 0189(page): the field's map effects' flag, map group and walk mesh page,
    // as the battle stage's (done by the field after the battle's scripts).
    n.register(
        0x800d,
        call(|b, c| {
            let v = c.stack.pop_int();
            let id = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::MapEffectFlag(id, v));
            Value::Int(if v == 0 { 0 } else { v })
        }),
    );
    n.register(
        0x8000,
        call(|b, c| {
            let on = c.stack.pop_int();
            let group = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::MapGroup(group, on));
            Value::Int(group)
        }),
    );
    n.register(
        0x8036,
        call(|b, c| {
            let v = c.stack.pop_int();
            let group = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::MapEffectGroup(group, v));
            Value::Int(v)
        }),
    );
    // 4019(_) / 401a(alpha, frames): the screen accumulation's capture and alpha ramp (82bdf0 / 82bd10, the
    // same calls as the field's); return 0.
    n.register(
        0x4019,
        call(|b, c| {
            c.stack.pop_int();
            b.field_calls.push(super::FieldCall::AccumulationCurrent);
            Value::Int(0)
        }),
    );
    n.register(
        0x401a,
        call(|b, c| {
            let frames = c.stack.pop_int() as i16;
            let alpha = c.stack.pop_int() as i16;
            b.field_calls.push(super::FieldCall::Accumulation(alpha, frames));
            Value::Int(0)
        }),
    );
    n.register(
        0x800c,
        call(|b, c| {
            let on = c.stack.pop_int() != 0;
            b.field_calls.push(super::FieldCall::MapEffectsOn(on));
            Value::Int(i32::from(on))
        }),
    );
    n.register(
        0x400a,
        call(|b, c| {
            let v = c.stack.pop_int() as i16;
            b.field_calls.push(super::FieldCall::MotionBlur(v));
            Value::Int(0)
        }),
    );
    n.register(
        0x4034,
        call(|b, c| {
            let v = c.stack.pop_int() as u8;
            b.field_calls.push(super::FieldCall::MapAlpha(v));
            Value::Float(0.0)
        }),
    );
    for id in [0x8038u16, 0x803a, 0x803c] {
        n.register(
            id,
            match id {
                0x8038 => call(|b, c| {
                    let v = c.stack.pop_float();
                    b.field_calls.push(super::FieldCall::FogNear(v));
                    Value::Int(1)
                }),
                0x803a => call(|b, c| {
                    let v = c.stack.pop_float();
                    b.field_calls.push(super::FieldCall::FogFar(v));
                    Value::Int(1)
                }),
                _ => call(|b, c| {
                    let v = c.stack.pop_float();
                    b.field_calls.push(super::FieldCall::FogLimit(v));
                    Value::Int(1)
                }),
            },
        );
    }
    n.register(
        0x803e,
        call(|b, c| {
            let blue = c.stack.pop_int();
            let green = c.stack.pop_int();
            let red = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::FogColour([red, green, blue]));
            Value::Int(0)
        }),
    );
    // 8037(near, far, limit); 803f(r), 8040(g), 8041(b): the fog, as the field's (their results undefined: 0).
    n.register(
        0x8037,
        call(|b, c| {
            let limit = c.stack.pop_float();
            let far = c.stack.pop_float();
            let near = c.stack.pop_float();
            b.field_calls.push(super::FieldCall::Fog([near, far, limit]));
            Value::Int(1)
        }),
    );
    n.register(0x803f, call(|b, c| fog_channel(b, c, 0)));
    n.register(0x8040, call(|b, c| fog_channel(b, c, 1)));
    n.register(0x8041, call(|b, c| fog_channel(b, c, 2)));
    // 802d: the map's first 2D layer shown, the remaster's 2D layers hidden; returns 1. 4043(a, b): the shadow
    // pair; 4044(a, b, c): takes its arguments and does nothing.
    n.register(
        0x802d,
        call(|b, _| {
            b.field_calls.push(super::FieldCall::FirstLayer);
            Value::Int(1)
        }),
    );
    n.register(
        0x4043,
        call(|b, c| {
            let second = c.stack.pop_int();
            let first = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::ShadowPair([first, second]));
            Value::Int(0)
        }),
    );
    n.register(
        0x4044,
        call(|_, c| {
            for _ in 0..3 {
                c.stack.pop_int();
            }
            Value::Int(0)
        }),
    );
    n.register(0x0130, call(|_, c| crate::field::sys_natives::set_save_counter(c)));
    n.register(
        0x0189,
        call(|b, c| {
            let page = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::PageSwitch(page));
            Value::Int(0)
        }),
    );
    n.register(
        0x4013,
        call(|b, c| {
            let pitch = c.stack.pop_int();
            let yaw = c.stack.pop_int();
            let blue = c.stack.pop_int();
            let green = c.stack.pop_int();
            let red = c.stack.pop_int();
            let light = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::Light { light, rgb: [red, green, blue], yaw, pitch });
            Value::Int(0)
        }),
    );
    n.register(
        0x403B,
        call(|b, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int();
            b.field_calls.push(super::FieldCall::IdEffect(i, v));
            Value::Int(0)
        }),
    );
    // 0002(slot, record, _) (85e920): the worker becomes a camera. 019d(0) first (85ca00): a worker bound to a
    // camera before lets its handle go (MsBindOffCamera 7ba9c0); bind kind 2 (+0xaa; the bind id +0xa8 = slot
    // is read only by a kind-1 unbind, never in a battle); for slot < 4 with no handle, a camera handle (7ba9a0
    // → MsBindCamera: kind 5, slot — 1 for slot 0 on the camera worker —, record). The flags it sets (+0x36 bit 4 = slot is 1; kinds 2, 3, 5, 6: +0x34 bits
    // 13–14 = 2) are read only by the debug displays 87ae60 / 87d820 (no caller): not kept. Returns 0.
    n.register(
        0x0002,
        call(|b, c| {
            c.stack.pop_int();
            let record = c.stack.pop_int();
            let slot = c.stack.pop_int();
            let w = c.worker;
            use crate::field::cam_natives::CamHost;
            if b.worker_binds.len() <= w {
                b.worker_binds.resize(w + 1, 0);
            }
            if b.worker_binds[w] == 2 {
                let h = b.cam_slot(w);
                if h != 0 {
                    b.cam.bind_off(h);
                    b.set_cam_slot(w, 0);
                }
            }
            b.worker_binds[w] = 2;
            if (slot as u32) < 4 && b.cam_slot(w) == 0 {
                let s = if slot == 0 && w as u16 == b.camera_worker { 1 } else { slot as u32 };
                let h = b.cam.get_handle(5, s, record as u32);
                b.set_cam_slot(w, h);
            }
            Value::Int(0)
        }),
    );
    // 704b(target, motion, wait): each slot named runs its motion script (7ab360 mode 1, with the wait); when
    // one of them is this worker it yields (7a8700: 1, else 5).
    n.register(
        0x704b,
        Native {
            init: Some(|b, c| {
                let wait = c.stack.pop_int();
                let motion = c.stack.pop_int();
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                let m = select(b, slot, target, false, true);
                let mut own = false;
                for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                    own |= super::bodies::request_motion_native(
                        b,
                        c.effects,
                        c.worker,
                        s as u8,
                        motion,
                        wait != 0,
                        0,
                        1,
                    );
                }
                c.scratch[0] = i32::from(own);
            }),
            wait: Some(|_, c| if c.scratch[0] == 0 { 5 } else { 1 }),
            result: None,
        },
    );
    // 7050(target): MsBtlReadPlayerModelProcess: each record named is set up again (btl_chr_init, its +0x5c2 /
    // +0x5c3 kept), stands again (MsRelife), its turn length the CTB count × 3 (+0x65c / +0x65d), its shades and
    // hide reset (the renderer's), its status look off and its status display, then its motion script 0x27
    // (mode 1); yields like 704b.
    n.register(
        0x7050,
        Native {
            init: Some(|b, c| {
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                let m = select(b, slot, target, false, true);
                let special = b.special();
                let mut own = false;
                let Some(tables) = b.tables.clone() else { return };
                for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                    let (k2, k3) = (b.records.get(s).u8_at(0x5c2), b.records.get(s).u8_at(0x5c3));
                    if r::is_monster_slot(s) {
                        super::setup::init_monster(b, s, special);
                    } else {
                        let save = c.memory.global[0].clone();
                        super::setup::init_character(&mut b.records, s, &tables, &save);
                        super::setup::finish_character(b, &tables, &save, s, special);
                    }
                    let rec = b.records.get_mut(s);
                    rec.set_u8(0x5c2, k2);
                    rec.set_u8(0x5c3, k3);
                    super::turn_status::relife(rec, true, special);
                    super::turn_status::relife_body(b, s);
                    let rec = b.records.get_mut(s);
                    rec.set_u8(0x43e, 0);
                    let ticks = super::setup::ctb_record(&tables, rec.u8_at(r::AGILITY)).u8_at(0);
                    let rec = b.records.get_mut(s);
                    rec.set_u8(0x65d, ticks.wrapping_mul(3));
                    rec.set_u8(0x65c, ticks.wrapping_mul(3));
                    // Its shade 1, 1, 1 and alpha 1 (chr_set_shade_rgb / _a), no hide effect, its status look off
                    // (7fae90 with the third argument −1), then its status display (79eff0).
                    if b.bodies.get(s).is_some() {
                        if let Some(body) = b.bodies.get_mut(s) {
                            for at in [0x330, 0x33c, 0x348] {
                                super::bodies::move_value(&mut body.chr, at, 1.0, 0);
                            }
                            super::bodies::set_hide_bits(&mut body.chr, false, super::bodies::HIDE_EFFECT);
                        }
                        super::bodies::set_transparency(b, s, 1.0, 0);
                        b.et_calls.push(crate::et::status::EtCall::StatusLookOff(s as u8));
                    }
                    super::display::status_display(b, s);
                    own |= super::bodies::request_motion_native(
                        b, c.effects, c.worker, s as u8, 0x27, false, 0, 1,
                    );
                }
                c.scratch[0] = i32::from(own);
            }),
            wait: Some(|_, c| if c.scratch[0] == 0 { 5 } else { 1 }),
            result: None,
        },
    );
    // 7107(n): the turn from the record's kept facing (+0x490) back to its battle facing (MsGetChrRoundTheta) as
    // a share of π, times n (x87, __ftol2).
    n.register(
        0x7107,
        call(|b, c| {
            let n = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Int(0);
            }
            let rec = b.records.get(usize::from(slot));
            let to = super::moves::round_theta(rec, super::places::battle_facing(rec));
            let d = (f64::from(to) - f64::from(rec.f32_at(0x490))) / 3.141_592_741_012_573_2;
            let v = (d * f64::from(n as f32)) as f32;
            Value::Int(v as i32)
        }),
    );
    // 7108(frames, slow): with +0x41d, the facing turn back to the battle facing after a frame (795eb0 mode 1,
    // delay 1).
    n.register(
        0x7108,
        call(|b, c| {
            let slow = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            if has_record(slot) && b.records.get(slot).u8_at(0x41d) != 0 {
                super::moves::turn(b, slot, 1, 1, 0xff, frames, slow);
            }
            Value::Int(0)
        }),
    );
    // 7096: whether a hit was reflected (DAT c9fa).
    n.register(0x7096, call(|b, _| Value::Int(i32::from(b.globals.reflected))));
    // 70b5: the worker's record's set motion speed forgotten (+0x400 = 0xffff).
    n.register(
        0x70b5,
        call(|b, c| {
            let slot = own_slot(b, c);
            if slot != 0xff {
                b.records.get_mut(usize::from(slot)).set_u16(r::MOTION_SPEED, 0xffff);
            }
            Value::Int(0)
        }),
    );
    // 708f(n): 7a8720(slot, n, 1): the body's facing against its battle facing (MsMoveSpline, MsNearRag twice)
    // as a whole number mod n.
    n.register(
        0x708f,
        call(|b, c| {
            let n = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff || n == 0 {
                return Value::Int(0);
            }
            let s = usize::from(slot);
            let f = super::places::facing(b, s).unwrap_or(0.0);
            let near = super::places::near(0.0, f);
            let d = super::places::near(near, super::places::battle_facing(b.records.get(s)));
            Value::Int((d as i64 % i64::from(n)) as i32)
        }),
    );
    // 7094(a, b, frames): MsSetChrTransparentVisible(slot, b, a, frames, +0x423), with +0x423 bit 0.
    n.register(
        0x7094,
        call(|b, c| {
            let slot = own_slot(b, c);
            let frames = c.stack.pop_int();
            let a = c.stack.pop_float();
            let from = c.stack.pop_float();
            if slot != 0xff && b.bodies.get(usize::from(slot)).is_some() {
                let s = usize::from(slot);
                if b.records.get(s).u8_at(0x423) & 1 != 0 {
                    transparent_visible(b, s, from, a, frames, 1);
                }
            }
            Value::Int(0)
        }),
    );
    // 702f(off): the record no longer away (+0x508); its status effects and weapon effect attributes cleared
    // (79f110 / MsResetWeaponEffectAttribute: those looks ended); with a body and no +0xdce its idle
    // motion at once (82b080, 837d00 with ms_motion_trans 1); hidden (MsSetChrVisibleAppear 0); with `off` off
    // the field (+0xdc8 0).
    n.register(
        0x702f,
        call(|b, c| {
            let off = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                let s = usize::from(slot);
                b.records.get_mut(s).set_u8(0x508, 0);
                super::display::clear_status_looks(b, s);
                super::display::clear_weapon_looks(b, s);
                if b.bodies.get(s).is_some() && b.records.get(s).u8_at(0xdce) == 0 {
                    super::bodies::set_motion_now(b, s, 1);
                }
                set_visible(b, s, 1, 0);
                if off != 0 {
                    b.records.get_mut(s).set_u8(r::ACTIVE, 0);
                }
            }
            Value::Int(0)
        }),
    );
    // 7036(from, to, frames): MsSetChrTransparentVisible(slot, from, to, frames, 1).
    n.register(
        0x7036,
        call(|b, c| {
            let slot = own_slot(b, c);
            let frames = c.stack.pop_int();
            let to = c.stack.pop_float();
            let from = c.stack.pop_float();
            if slot != 0xff {
                transparent_visible(b, usize::from(slot), from, to, frames, 1);
            }
            Value::Int(0)
        }),
    );
    // 7080(on): Auron's model parts swapped (TkChPatchAuron 8720e0 on slot 2's body): on, part 1 hidden and
    // part 2 shown (the arm in the coat); off, part 1 shown and part 2 hidden.
    n.register(
        0x7080,
        call(|b, c| {
            let on = c.stack.pop_int() != 0;
            if b.bodies.get(2).is_some() {
                super::script_calls::model_set_hide(b, 2, 1, i32::from(on));
                super::script_calls::model_set_hide(b, 2, 2, i32::from(!on));
            }
            Value::Int(0)
        }),
    );
    // 707b(target, sound) / 70c9(target, sound): the first slot's own sound (MsChrSEplay3; 70c9 unless +0x613;
    // 707b's sound 9 only once for a slot); its id.
    n.register(
        0x707b,
        call(|b, c| {
            let sound = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first < 0 || sound == 9 && !super::sounds::once(b, first as usize) {
                return Value::Int(0);
            }
            Value::Int(super::sounds::chr_play(b, first as usize, sound) as i32)
        }),
    );
    n.register(
        0x70c9,
        call(|b, c| {
            let sound = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first < 0 || first as usize >= r::FULL_SLOTS || b.records.get(first as usize).u8_at(0x613) != 0
            {
                return Value::Int(0);
            }
            Value::Int(super::sounds::chr_play(b, first as usize, sound) as i32)
        }),
    );
    // 7040(n): MsMagicEffectStart on the worker's slot (none for 0xff): a magic start effect of the battle's ET
    // file unless one runs (+0xea0) or the record takes none (+0xe0f 0): kind 0x34 / 0x35 with +0x5c0, else
    // +0xe10 / +0xe11 by the formation's special flag or +0x505 (none at 0); n ≠ 0 kinds 0x20 / 0x21; its sound
    // (0x19, 0x1a also on the called aeon, 0x3e) into +0xf76, the id (counter +0xe24, kind 5) into +0xea0.
    n.register(
        0x7040,
        call(|b, c| {
            let n = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Int(0);
            }
            Value::Int(magic_effect_start(b, slot, n))
        }),
    );
    // 7082(a, b): MsSetChrEffect(slot, b, 1, a, 1): a bind effect of the body's own ET data (thread a of kind-1
    // entry b), its id from the counter +0xe22 (kind 1). DAT 112a917 is 0: a debug switch only the debug battle config
    // (Ms_Gui_BattleConfigProc 7c6e20) and MsDebugEnvLoad (7cd750) set.
    n.register(
        0x7082,
        call(|b, c| {
            let a = c.stack.pop_int();
            let e = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                let rec = b.records.get_mut(usize::from(slot));
                let counter = rec.u16_at(0xe22);
                rec.set_u16(0xe22, counter.wrapping_add(1));
                let id = crate::et::status::effect_attribute(counter, 1, slot);
                b.et_calls.push(crate::et::status::EtCall::BindEffect {
                    file: crate::et::status::EtFile::Body(slot),
                    n: e as u32,
                    thread: a as u32,
                    id,
                });
            }
            Value::Int(0)
        }),
    );
    // 7083(n, _): with n > 0, +0xe15 and no after-image yet (+0xea8), the body's after-image
    // (op_et_weapon_afterimage).
    n.register(
        0x7083,
        call(|b, c| {
            let n = c.stack.pop_int();
            c.stack.pop_int();
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                let rec = b.records.get(usize::from(slot));
                if n > 0 && rec.u8_at(0xe15) != 0 && rec.u32_at(0xea8) == 0 {
                    b.et_calls.push(crate::et::status::EtCall::WeaponAfterImage(slot));
                }
            }
            Value::Int(0)
        }),
    );
    // 705e: the worker's slot's bind effects reset (788e60).
    n.register(
        0x705e,
        call(|b, c| {
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                b.et_calls.push(crate::et::status::EtCall::ResetBindEffect(slot));
            }
            Value::Int(0)
        }),
    );
    // 70ef(target, signal): MsEffectSendSignal to the first slot the target names.
    n.register(
        0x70ef,
        call(|b, c| {
            let bits = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = select_first(b, slot, target);
            if first >= 0 {
                b.et_calls.push(crate::et::status::EtCall::Signal(first as u8, bits as u32));
            }
            Value::Int(0)
        }),
    );
    // 706e(target, entry): MsSetVoice (7a0720) for each slot named — the slot's voice script (exec space slot
    // + 0x4f, else the shared space 0x4d, 0x4e for a monster; the battle's script first, then system_01's) is
    // asked for its entry; the native yields when the worker asked is its own (7a8700).
    n.register(
        0x706e,
        Native {
            init: Some(|b, c| {
                let entry = c.stack.pop_int();
                let target = c.stack.pop_int();
                let slot = own_slot(b, c);
                let m = select(b, slot, target, false, true);
                let mut own = false;
                if let Ok(entry) = usize::try_from(entry) {
                    for s in (0..r::FULL_SLOTS).filter(|&s| m >> s & 1 != 0) {
                        use super::scripts::Target;
                        let shared = if r::is_monster_slot(s) { 0x4e } else { 0x4d };
                        let targets = [
                            (Target::BattleScript(1), s + 0x4f, entry),
                            (Target::BattleScript(1), shared, entry),
                            (Target::BattleScript(0), s + 0x4f, entry),
                            (Target::BattleScript(0), shared, entry),
                        ];
                        let asked = super::scripts::request_from_native(
                            b,
                            c.effects,
                            Target::BattleScript(0),
                            s + 0x4f,
                            &targets,
                        );
                        own |= asked == Some(c.worker);
                    }
                }
                c.scratch[0] = i32::from(own);
            }),
            wait: Some(|_, c| if c.scratch[0] == 0 { 5 } else { 1 }),
            result: None,
        },
    );
    // 7001(on): a bit the battle keeps (unread).
    n.register(
        0x7001,
        call(|b, c| {
            b.globals.unread_script_flag = c.stack.pop_int() & 1 != 0;
            Value::Int(0)
        }),
    );
    // 7007(motion): the worker's record plays the motion (atel_btl_play_motion); its length at its speed.
    n.register(
        0x7007,
        call(|b, c| {
            let motion = c.stack.pop_int();
            let slot = own_slot(b, c);
            Value::Int(super::bodies::play_motion(b, slot, motion, 0))
        }),
    );
    // 7008: wait for the worker's record's motion to end.
    n.register(
        0x7008,
        Native { init: None, wait: Some(|b, c| super::bodies::motion_wait(b, own_slot(b, c))), result: None },
    );
    // 7016(v): the worker's record's motion script is over (MsTerminateMotion) unless its motions are held;
    // +0x3f2 = v.
    n.register(
        0x7016,
        call(|b, c| {
            let v = c.stack.pop_int();
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) && b.records.get(usize::from(slot)).u8_at(r::MOTIONS_HELD) == 0 {
                let rec = b.records.get_mut(usize::from(slot));
                super::bodies::terminate_motion(rec);
                rec.set_u8(0x3f2, v as u8);
            }
            Value::Int(0)
        }),
    );
    // 7000: the worker's record's command motion is over (+0xdf2).
    n.register(
        0x7000,
        call(|b, c| {
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                b.records.get_mut(usize::from(slot)).set_u8(r::COMMAND_MOTION, 0);
            }
            Value::Int(0)
        }),
    );
    // 70a3(motion): 7007 with the record taken as shown for the call; a motion whose length is not known holds its
    // motions (+0x3f3). Returns whether it was shown.
    n.register(
        0x70A3,
        call(|b, c| {
            let motion = c.stack.pop_int();
            let slot = own_slot(b, c);
            if !has_record(usize::from(slot)) {
                return Value::Int(0);
            }
            let shown = b.records.get(usize::from(slot)).u8_at(r::DISPLAY_READY);
            b.records.get_mut(usize::from(slot)).set_u8(r::DISPLAY_READY, 1);
            super::bodies::play_motion(b, slot, motion, 0);
            let rec = b.records.get_mut(usize::from(slot));
            rec.set_u8(r::DISPLAY_READY, shown);
            if rec.u8_at(r::MOTION_STARTING) != 0 {
                rec.set_u8(r::MOTIONS_HELD, 1);
            }
            Value::Int(i32::from(shown as i8))
        }),
    );
    // 7026(v) / 7027: the record's +0x44f.
    n.register(
        0x7026,
        call(|b, c| {
            let v = c.stack.pop_int();
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                b.records.get_mut(usize::from(slot)).set_u8(0x44f, v as u8);
            }
            Value::Int(0)
        }),
    );
    n.register(0x7027, call(|b, c| own_byte(b, c, 0x44f)));
    // 702a: the record's +0x508 (signed). 7030: its +0x412.
    n.register(
        0x702A,
        call(|b, c| match own_byte(b, c, 0x508) {
            Value::Int(v) => Value::Int(i32::from(v as u8 as i8)),
            v => v,
        }),
    );
    n.register(0x7030, call(|b, c| own_byte(b, c, 0x412)));
    // 705d(_, _): the record is to be shown (+0x36); returns its slot.
    n.register(
        0x705D,
        call(|b, c| {
            c.stack.pop_int();
            c.stack.pop_int();
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                b.records.get_mut(usize::from(slot)).set_u8(r::SHOW_PENDING, 1);
            }
            Value::Int(i32::from(slot))
        }),
    );
    // 7014: the command running's id (DAT c8d8, MsInsertCommandCue).
    n.register(0x7014, call(|b, _| Value::Int(b.globals.command_id as i32)));
    // 70aa(stat) / 70ac(stat): a stat / float stat of the worker's own record.
    n.register(
        0x70AA,
        call(|b, c| {
            let stat = c.stack.pop_int();
            let slot = own_slot(b, c);
            Value::Int(get_stat_saved(b, slot, stat, target::SELF, &c.memory.global[0]))
        }),
    );
    n.register(
        0x70AC,
        call(|b, c| {
            let stat = c.stack.pop_int();
            let slot = own_slot(b, c);
            Value::Float(get_float_stat(b, slot, stat))
        }),
    );
    // 7058(target, motion): 0 when the target's first slot plays that motion, else −1.
    n.register(
        0x7058,
        call(|b, c| {
            let motion = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = select(b, slot, target, false, true);
            if let Some(t) = (0..r::FULL_SLOTS).find(|&s| m >> s & 1 != 0) {
                let rec = b.records.get(t);
                if i32::from(rec.u8_at(r::MOTION_NUMBER)) == super::bodies::motion_number(rec, motion) {
                    return Value::Int(0);
                }
            }
            Value::Int(-1)
        }),
    );
    // 702b: −1 while the record's body plays a motion.
    n.register(
        0x702B,
        call(|b, c| {
            let slot = usize::from(own_slot(b, c));
            let playing = b.bodies.get(slot).is_some_and(|body| body.chr.motion_plays());
            Value::Int(if playing { -1 } else { 0 })
        }),
    );
    // 7012: the record's motion is over (+0x435; +0x432, or an effect in state 2 goes on to 3).
    n.register(
        0x7012,
        call(|b, c| {
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                let rec = b.records.get_mut(usize::from(slot));
                rec.set_u8(0x435, 0);
                if rec.u8_at(r::EFFECT_STATE) == 2 {
                    rec.set_u8(r::EFFECT_STATE, 3);
                } else {
                    rec.set_u8(r::MOTION_RUNNING, 0);
                }
            }
            Value::Int(0)
        }),
    );
    // 7086: the record's command costs are paid now (0078e5a0).
    n.register(
        0x7086,
        call(|b, c| {
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                super::commands::pay_costs(b, Some(&mut c.memory.global[0]), slot);
            }
            Value::Int(0)
        }),
    );
    // 7041: nothing (it only looks the worker's record up).
    n.register(0x7041, call(|_, _| Value::Int(0)));
    // 702d: msMoveReset (+0x415, +0x417).
    n.register(
        0x702D,
        call(|b, c| {
            let slot = own_slot(b, c);
            if has_record(usize::from(slot)) {
                let rec = b.records.get_mut(usize::from(slot));
                rec.set_u8(0x415, 0);
                rec.set_u16(0x417, 0);
            }
            Value::Int(0)
        }),
    );
    // 702c(kind, first, top, gain, heading share, heading gain, pitch share, pitch gain, facing share): the
    // worker's record runs to the point of the kind.
    n.register(
        0x702C,
        call(|b, c| {
            let facing_share = c.stack.pop_float();
            let pitch_gain = c.stack.pop_float();
            let pitch_share = c.stack.pop_float();
            let heading_gain = c.stack.pop_float();
            let heading_share = c.stack.pop_float();
            let gain = c.stack.pop_float();
            let top = c.stack.pop_float();
            let first = c.stack.pop_float();
            let kind = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            if has_record(slot) {
                super::moves::run_to(
                    b,
                    slot,
                    kind as u8,
                    first,
                    top,
                    gain,
                    pitch_share,
                    pitch_gain,
                    heading_share,
                    heading_gain,
                    facing_share,
                );
            }
            Value::Int(0)
        }),
    );
    // 7059(kind): how far the worker's record is on the ground from the point of the kind, less how far short it
    // stops (7a9a40).
    n.register(
        0x7059,
        call(|b, c| {
            let kind = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            if !has_record(slot) {
                return Value::Float(0.0);
            }
            let (point, short) = super::places::move_point(b, slot, kind as u8);
            let mut v = super::places::sub(super::places::body_place(b, slot), point);
            v[1] = 0.0;
            Value::Float(super::places::length(v) - short)
        }),
    );
    // 700c / 7085(kind, start, frames, speed up, slow down, short, extra, lower): a timed move (7a9150 → 7ab540;
    // 7085 also marks +0x418).
    for (id, marks) in [(0x700C, false), (0x7085, true)] {
        n.register(
            id,
            call(if marks { |b, c| timed_move(b, c, true) } else { |b, c| timed_move(b, c, false) }),
        );
    }
    // 7003(frames, slow) / 7006 (with +0x41d) / 7057(mode, _, frames, slow): the worker's record turns its
    // facing (795eb0: 7003 to its targets, 7006 to its battle facing).
    n.register(
        0x7003,
        call(|b, c| {
            let slow = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            super::moves::turn(b, slot, 2, 0, 0xff, frames, slow);
            Value::Int(0)
        }),
    );
    n.register(
        0x7006,
        call(|b, c| {
            let slow = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            if has_record(slot) && b.records.get(slot).u8_at(0x41d) != 0 {
                super::moves::turn(b, slot, 1, 0, 0xff, frames, slow);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x7057,
        call(|b, c| {
            let slow = c.stack.pop_int();
            let frames = c.stack.pop_int();
            c.stack.pop_float();
            let mode = c.stack.pop_int();
            let slot = usize::from(own_slot(b, c));
            super::moves::turn(b, slot, mode as u8, 0, 0xff, frames, slow);
            Value::Int(0)
        }),
    );
    // 706f(motion): 7007 marking +0x40a.
    n.register(
        0x706F,
        call(|b, c| {
            let motion = c.stack.pop_int();
            let slot = own_slot(b, c);
            Value::Int(super::bodies::play_motion(b, slot, motion, 1))
        }),
    );
    // 707a(target): the result code of the next hit on the target's first slot of its own targets (MsGetDamageResult).
    n.register(
        0x707A,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let first = |m: u32| (0..r::FULL_SLOTS).find(|&s| m >> s & 1 != 0).unwrap_or(0xff);
            let t = first(select(b, slot, target, false, true));
            if t == 0xff {
                return Value::Int(0);
            }
            let u = first(select(b, t as u8, -0x10, false, true));
            Value::Int(super::hits::damage_result(b, t, u).0)
        }),
    );
    // 7084: the worker's record's after-image ends (788e30: MsResetAfterImage of +0xea8, the bind's owner
    // +0xb0 bit 15; +0xea8 cleared).
    n.register(
        0x7084,
        call(|b, c| {
            let slot = usize::from(own_slot(b, c));
            let id = b.records.get(slot).u32_at(0xea8);
            if id != 0 {
                b.et_calls.push(crate::et::status::EtCall::BindFlags(id, 0x8000));
                b.records.get_mut(slot).set_u32(0xea8, 0);
            }
            Value::Int(0)
        }),
    );
    // 708e: whether the worker's record is away from its battle place (7aa100 → +0x508); asleep with +0x505 it
    // checks on the ground within 10.
    n.register(
        0x708E,
        call(|b, c| {
            let slot = usize::from(own_slot(b, c));
            if !has_record(slot) {
                return Value::Int(0);
            }
            let rec = b.records.get(slot);
            let asleep = rec.u8_at(r::STATUS_COUNTERS) != 0 && rec.u8_at(0x505) != 0;
            let (kept_range, kept_mode) = (rec.f32_at(0x4f0), rec.u8_at(r::GRAVITY_MODE));
            if asleep {
                let rec = b.records.get_mut(slot);
                rec.set_f32(0x4f0, 10.0);
                rec.set_u8(r::GRAVITY_MODE, 1);
            }
            super::moves::place_check(b, slot);
            if asleep {
                let rec = b.records.get_mut(slot);
                rec.set_f32(0x4f0, kept_range);
                rec.set_u8(r::GRAVITY_MODE, kept_mode);
            }
            Value::Int(i32::from(b.records.get(slot).u8_at(0x508) as i8))
        }),
    );
    // 7093: MsCheckDirectionFlag: the record turns back to its facing (+0x41c, +0x41d) when home (+0x508 clear),
    // no motion running, not +0xde7 and not the poisoned record.
    n.register(
        0x7093,
        call(|b, c| {
            let slot = own_slot(b, c);
            if !has_record(usize::from(slot)) {
                return Value::Int(0);
            }
            let rec = b.records.get(usize::from(slot));
            let turns = rec.u8_at(0x41c) != 0
                && rec.u8_at(0xde7) == 0
                && rec.u8_at(0x508) == 0
                && rec.u8_at(r::MOTION_RUNNING) == 0
                && rec.u8_at(0x41d) != 0
                && b.globals.poisoned != slot;
            Value::Int(i32::from(turns))
        }),
    );
    // 7098: MsCheckDefenseMotion: status word 2 bits 0x2800 or 0x40.
    n.register(
        0x7098,
        call(|b, c| {
            let slot = usize::from(own_slot(b, c));
            if !has_record(slot) {
                return Value::Int(0);
            }
            let w = b.records.get(slot).u16_at(r::STATUS2);
            Value::Int(i32::from(w & 0x2800 != 0 || w & 0x40 != 0))
        }),
    );
    // 7095: the frames the worker's record's move has left (7a9320).
    n.register(
        0x7095,
        call(|b, c| {
            let slot = usize::from(own_slot(b, c));
            if !has_record(slot) {
                return Value::Int(0);
            }
            Value::Int(super::moves::frames_left(b, slot))
        }),
    );
    // 709e(target, signal, _): the first slot the target names sends its motion signal (7b74d0).
    n.register(
        0x709E,
        call(|b, c| {
            let _ = c.stack.pop_int();
            let signal = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let m = select(b, slot, target, false, true);
            if let Some(first) = (0..r::FULL_SLOTS).find(|&s| m >> s & 1 != 0) {
                let mut random = std::mem::take(&mut b.random);
                super::hits::motion_signal(b, first, signal, &mut random, &mut c.memory.global[0]);
                b.random = random;
            }
            Value::Int(0)
        }),
    );
    // 700e(target): the worker's record's command lands its next hit on the target's slots (78d980).
    n.register(
        0x700E,
        call(|b, c| {
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                let mut random = std::mem::take(&mut b.random);
                super::hits::set_damage_all(b, slot, target, 0, &mut random, &mut c.memory.global[0]);
                b.random = random;
            }
            Value::Int(0)
        }),
    );
    // 7005: the formation's special flag.
    n.register(0x7005, call(|b, _| Value::Int(i32::from(b.special()))));
    // 700a(mode, offset): how the record's battle height is found.
    n.register(
        0x700A,
        call(|b, c| {
            let distance = c.stack.pop_float();
            let kind = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                let rec = b.records.get_mut(usize::from(slot));
                rec.set_f32(r::HEIGHT_OFFSET, distance);
                rec.set_u8(r::HEIGHT_MODE, kind as u8);
                super::bodies::height(b, usize::from(slot));
            }
            Value::Int(0)
        }),
    );
    // 7009(on): the worker's record's gravity mode (796070: 0 when on is set, else 1; its body's height mode).
    n.register(
        0x7009,
        call(|b, c| {
            let on = c.stack.pop_int() & 1 != 0;
            let slot = own_slot(b, c);
            if slot != 0xff {
                set_gravity_mode(b, usize::from(slot), i32::from(!on));
            }
            Value::Int(0)
        }),
    );
    // 700f(target, stat): the stat over the target's slots.
    n.register(
        0x700F,
        call(|b, c| {
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            Value::Int(get_stat_saved(b, slot, stat, target, &c.memory.global[0]))
        }),
    );
    // 7018(target, stat, value).
    n.register(
        0x7018,
        call(|b, c| {
            let value = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            if matches!(stat, 0x54 | 0xed) && b.hides_late() {
                b.late_hide.asked = true;
            }
            Value::Int(set_stat(b, slot, stat, target, value, &mut c.memory.global[0]))
        }),
    );
    // 7010(targets, stat, _, mode): the worker's targets: of `targets` the standing (stat 4) and targetable (0x52)
    // ones, then by `stat` and `mode` (btl_filter_by_stat, one picked from stream 4); sets them as the record's
    // targets and returns the one picked.
    n.register(
        0x7010,
        call(|b, c| {
            let mode = c.stack.pop_int() as u32;
            // (Handed to btl_filter_by_stat 7acd40 as its fourth argument, which it never reads.)
            let _unused = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let targets = c.stack.pop_int();
            let slot = own_slot(b, c);
            let save = Some(&c.memory.global[0][..]);
            let (m, _) = filter_by_stat(b, slot, targets, stat::NOT_FALLEN, 5, 0, false, false, None, save);
            let (m, _) = filter_by_stat(b, slot, m as i32, 0x52, 5, 0, true, false, None, save);
            let mut random = std::mem::take(&mut b.random);
            let (m, picked) =
                filter_by_stat(b, slot, m as i32, stat, 4, mode, true, true, Some(&mut random), save);
            b.random = random;
            if has_record(usize::from(slot)) {
                b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, m);
            }
            Value::Int(i32::from(picked))
        }),
    );
    // 7060: the worker's record's status display (79eff0).
    n.register(
        0x7060,
        call(|b, c| {
            let slot = own_slot(b, c);
            if slot != 0xff {
                super::display::status_display(b, usize::from(slot));
            }
            Value::Int(0)
        }),
    );
    // 70e5(target, n, thread) / 70e6(target, n, thread): a normal / hit look of the battle's ET file on the first
    // slot the target names (MsSetRegNomEffect / MsSetRegHitEffect).
    for (id, hit) in [(0x70E5u16, false), (0x70E6, true)] {
        n.register(
            id,
            Native {
                init: None,
                wait: None,
                result: Some(if hit { reg_look::<true> } else { reg_look::<false> }),
            },
        );
    }
    // 7090(v): a critical's look on the worker's record (MsEtCriticalEffect; v unused).
    n.register(
        0x7090,
        call(|b, c| {
            let _ = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                super::display::critical(b, slot);
            }
            Value::Int(0)
        }),
    );
    // 70f0: the battle frames since the last command's end (DAT c900) as a float.
    n.register(0x70F0, Native::result(|b, _| Value::Float(b.globals.command_frames as f32)));
    // 711b(on): the end camera kept for the battle's end (DAT ca13 = on & 1); returns it.
    n.register(
        0x711B,
        call(|b, c| {
            let on = c.stack.pop_int() & 1;
            b.globals.end_camera_kept = on != 0;
            Value::Int(on)
        }),
    );
    // 7015(v): a debug print of its argument (7a4910 pops it, 86df00); nothing else.
    n.register(
        0x7015,
        call(|_, c| {
            let v = c.stack.pop_int();
            log::trace!("battle: script print {v}");
            Value::Int(0)
        }),
    );
    // 703c(n): a battle event from the battle's script (space 0x3e for n < 8, 0x3f for 8–0x17) while none
    // runs; the call ends at once (its wait is done).
    n.register(
        0x703C,
        Native {
            init: Some(|b, c| {
                let n = c.stack.pop_int();
                if b.globals.event_running == 0 {
                    b.globals.event_running = 2;
                    if !super::commands::battle_event(b, n) {
                        b.globals.event_running = 0;
                    }
                }
            }),
            wait: Some(|_, _| aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE),
            result: None,
        },
    );
    // 703d: the battle event is over.
    n.register(
        0x703D,
        call(|b, _| {
            b.globals.event_running = 0;
            Value::Int(0)
        }),
    );
    // 70c6(i): word `i` of the effect camera's buffer (MsEffectGetCameraBuf; 0 past 16).
    n.register(
        0x70C6,
        call(|b, c| {
            let i = c.stack.pop_int();
            Value::Int(
                usize::try_from(i).ok().and_then(|i| b.globals.camera_buf.get(i).copied()).unwrap_or(0),
            )
        }),
    );
    // 70a5(x, y, z): the battle's map centre (w 1).
    n.register(
        0x70A5,
        call(|b, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            b.globals.map_centre = Some([x.to_bits(), y.to_bits(), z.to_bits(), 1.0f32.to_bits()]);
            Value::Int(0)
        }),
    );
    // 70a0(on): the special camera's switch; returns the one before.
    n.register(
        0x70A0,
        call(|b, c| {
            let before = i32::from(b.globals.special_camera_on);
            b.globals.special_camera_on = c.stack.pop_int() & 1 != 0;
            Value::Int(before)
        }),
    );
    // 70ae: the last record to fall.
    n.register(0x70AE, call(|b, _| Value::Int(i32::from(b.globals.last_fallen as i8))));
    // 703e: wait until the battle is idle: a late battle event's mark cleared (DAT a8e5); nothing whose poison
    // bites (c9e4), no settle wait (c9d0), no effect file being read (c9d8), an empty command cue (bde1), no
    // notice up or waiting (c944: 79cfd0 counts up, 79cdf0 down); then no record on the field running a command or motion (+0x508, +0x432,
    // +0xdfb) and none in the battle falling or acting (+0x436, +0xdf0). What it waits on is noted (DAT ca08 /
    // ca09: 0xff / 0xde, else the slot with 0xdf or 0xdd).
    n.register(
        0x703E,
        Native {
            init: None,
            wait: Some(|b, _| {
                if b.globals.event_running != 0 {
                    b.globals.event_late = false;
                }
                if (b.globals.poisoned as i8) >= 0
                    || b.globals.settle_frames != 0
                    || !b.effect_loads.is_empty()
                    || !b.commands.cue.is_empty()
                    || b.notices.any()
                {
                    b.globals.waiting_slot = 0xff;
                    b.globals.waiting_motion = 0xde;
                    return 0;
                }
                for s in 0..r::FULL_SLOTS {
                    let rec = b.records.get(s);
                    let busy_on_field = rec.u8_at(r::ACTIVE) != 0
                        && (rec.u8_at(0x508) != 0 || rec.u8_at(0x432) != 0 || rec.u8_at(0xdfb) != 0);
                    if busy_on_field {
                        b.globals.waiting_slot = s as u8;
                        b.globals.waiting_motion = 0xdf;
                        return 0;
                    }
                    let busy = rec.u8_at(r::IN_BATTLE) != 0
                        && (rec.u8_at(0x436) != 0 || rec.u8_at(r::COMMAND_RUNNING) != 0);
                    if busy {
                        b.globals.waiting_slot = s as u8;
                        b.globals.waiting_motion = 0xdd;
                        return 0;
                    }
                }
                aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
            }),
            result: None,
        },
    );
    // 703f(space + 1, entry): a battle event (797bc0 on space − 1, or 0); requested when the frame next can
    // (the original asks at once and may run it now).
    n.register(
        0x703F,
        Native {
            init: Some(|b, c| {
                let entry = c.stack.pop_int();
                let space = c.stack.pop_int();
                let space = if space - 1 < 0 { 0 } else { space - 1 };
                b.pending_events.push((space as usize, entry as usize, false));
            }),
            wait: Some(|_, _| aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE),
            result: None,
        },
    );
    // 7042(window, text, x, y, align): a battle message (TODrawAMES).
    n.register(
        0x7042,
        call(|b, c| {
            let align = c.stack.pop_int();
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let text = c.stack.pop_int().max(0) as usize;
            let window = message_window(c.stack.pop_int());
            b.message_calls.push(super::MessageCall::Message { window, text, align, x, y });
            b.message_states[window] = 1;
            Value::Int(0)
        }),
    );
    // 7043(window): wait until the window's text is read (confirm on all of it), which closes it.
    n.register(
        0x7043,
        Native {
            init: Some(|_, c| {
                c.scratch[0] = c.stack.pop_int();
            }),
            wait: Some(|b, c| {
                let window = message_window(c.scratch[0]);
                if b.message_states[window] != 0 {
                    if !message_read(b, window) {
                        return 0;
                    }
                    b.message_calls.push(super::MessageCall::Close(window));
                }
                aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
            }),
            result: None,
        },
    );
    // 7044(window): close the message window.
    n.register(
        0x7044,
        call(|b, c| {
            let window = message_window(c.stack.pop_int());
            b.message_calls.push(super::MessageCall::Close(window));
            Value::Int(0)
        }),
    );
    // 7064(voice): a voice stood by (887570) once the battle is in a phase that lets voices (7a8c20: running,
    // the end checked, the end's event, its settle or the result's wait) and the sound layer is idle
    // (msVoiceCheckStanby). 7065: the voice standing by starts (887630), after the same wait.
    fn voice_free(b: &Battle) -> bool {
        use super::end_flow::phase;
        matches!(
            b.globals.end_state,
            phase::RUNNING | phase::CHECK | phase::END_EVENT | phase::SETTLE | phase::RESULT_WAIT
        ) && !b.globals.voice_stream
    }
    n.register(
        0x7064,
        Native {
            init: Some(|_, c| {
                c.scratch[0] = c.stack.pop_int();
            }),
            wait: Some(|b, _| {
                if voice_free(b) {
                    aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
                } else {
                    0
                }
            }),
            result: Some(|b, c| {
                let voice = c.scratch[0];
                if voice >= 0 {
                    b.globals.voice_rule = voice == 0x41fe_f504;
                    b.globals.voice_requests.push(VoiceRequest::Standby(voice));
                }
                Value::Int(0)
            }),
        },
    );
    n.register(
        0x7065,
        Native {
            init: None,
            wait: Some(|b, _| {
                if voice_free(b) {
                    aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
                } else {
                    0
                }
            }),
            result: Some(|b, _| {
                b.globals.voice_requests.push(VoiceRequest::Start);
                Value::Int(0)
            }),
        },
    );
    // 7068: wait while a sound stream or a system message runs (none here).
    n.register(0x7068, Native { init: None, wait: Some(|_, _| aerugo_script::vm::WAIT_DONE), result: None });
    // 7070 / 7071: the battle menu on / off (89bc60; the menu is the host's).
    n.register(
        0x7070,
        call(|b, _| {
            b.globals.menu_on = true;
            Value::Int(0)
        }),
    );
    n.register(
        0x7071,
        call(|b, _| {
            b.globals.menu_on = false;
            Value::Int(0)
        }),
    );
    // 70de: the save's flags word (+0x3d0c) bit 9.
    n.register(
        0x70DE,
        call(|_, c| {
            let save = &c.memory.global[0];
            Value::Int((save.u32_at(0x3d0c) >> 9 & 1) as i32)
        }),
    );
    // 7102(who, at): `who`'s record looks at `at` (+0x439 set, +0x438 the slot or 0xff); returns it.
    n.register(
        0x7102,
        call(|b, c| {
            let slot = own_slot(b, c);
            let at = c.stack.pop_int();
            let who = c.stack.pop_int();
            let first = |b: &Battle, t: i32| {
                let m = select(b, slot, t, false, true);
                (0..r::FULL_SLOTS).find(|&s| m >> s & 1 != 0).map_or(-1, |s| s as i32)
            };
            let who = first(b, who);
            let at = first(b, at);
            let rec = b.records.get_mut(who.max(0) as usize);
            rec.set_u8(0x439, 1);
            if at < 0 {
                rec.set_u8(0x438, 0xff);
                return Value::Int(0xff);
            }
            rec.set_u8(0x438, at as u8);
            Value::Int(at)
        }),
    );
    // 7110 / 7111(target) (7a3d30 / 7a3ff0): the first slot the target names starts / stops its mouth's auto talk
    // (Ch_MouthSetAutoTalk 834770, the body's +0x4d4); returns the slot.
    for (id, on) in [(0x7110u16, true), (0x7111, false)] {
        n.register(
            id,
            call(if on { |b, c| mouth_auto_talk(b, c, true) } else { |b, c| mouth_auto_talk(b, c, false) }),
        );
    }
    // 7067 (7a6a30): whether a sound stream or a system message runs (7b2be0). The system messages
    // (MsSystemMessageCheck 79d050, window 7) need a development switch: none is ever open.
    n.register(0x7067, call(|b, _| Value::Int(i32::from(b.globals.voice_stream))));
    // 7072(window, text): a battle message as a subtitle (TODrawAMES_EVJIMAKU).
    n.register(
        0x7072,
        call(|b, c| {
            let text = c.stack.pop_int().max(0) as usize;
            let window = message_window(c.stack.pop_int());
            b.message_calls.push(super::MessageCall::Subtitle { window, text, al_bhed: false });
            b.message_states[window] = 1;
            Value::Int(0)
        }),
    );
    // 7099(mode): the battle menu's targeting mode.
    n.register(
        0x7099,
        call(|b, c| {
            b.globals.menu_target_mode = (c.stack.pop_int() & 3) as u8;
            Value::Int(0)
        }),
    );
    // 70a9(window): wait until the window's text is read, or all of it is shown and no voice plays.
    n.register(
        0x70A9,
        Native {
            init: Some(|_, c| {
                c.scratch[0] = c.stack.pop_int();
            }),
            wait: Some(|b, c| {
                let window = message_window(c.scratch[0]);
                let state = b.message_states[window];
                if state != 0 {
                    if !message_read(b, window) && (b.globals.voice_stream || state != 3) {
                        return 0;
                    }
                    b.message_calls.push(super::MessageCall::Close(window));
                }
                aerugo_script::vm::WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
            }),
            result: None,
        },
    );
    // 00a9: a value from random stream 2 (its low word).
    n.register(0x00A9, call(|b, _| Value::Int(i32::from(b.random.next(2) as u16))));
    // 7022(who): who strikes first.
    n.register(
        0x7022,
        call(|b, c| {
            b.first_attack = c.stack.pop_int() as u8;
            Value::Int(0)
        }),
    );
    // 7024: the battle's label (area id << 16 | formation).
    n.register(
        0x7024,
        call(|b, _| {
            let area = b.area_id;
            Value::Int(i32::from(area) << 16 | i32::from(b.encounter.battle.formation_id))
        }),
    );
    // 7029(on): the record's +0x505.
    n.register(
        0x7029,
        call(|b, c| {
            let on = c.stack.pop_int() & 1;
            let slot = own_slot(b, c);
            if slot != 0xff {
                b.records.get_mut(usize::from(slot)).set_u8(r::CENTER_SET, on as u8);
            }
            Value::Int(0)
        }),
    );
    // 7028(x, y, z): the record's scale (the model's, 0082b560, is not set).
    n.register(
        0x7028,
        call(|b, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            let slot = own_slot(b, c);
            if slot != 0xff {
                let rec = b.records.get_mut(usize::from(slot));
                for (k, v) in [x, y, z].into_iter().enumerate() {
                    rec.set_f32(r::SCALE + 4 * k, v);
                }
                // Ch_SetScale(chr, 7, x, y, z): the body's +0x5c / +0x60 / +0x64.
                if let Some(body) = b.bodies.get_mut(usize::from(slot)) {
                    for (k, v) in [x, y, z].into_iter().enumerate() {
                        body.chr.set_f32(0x5c + 4 * k as u32, v);
                    }
                }
            }
            Value::Int(0)
        }),
    );
    // 7032(target, degrees): the targets face that way and return to it.
    n.register(
        0x7032,
        call(|b, c| {
            let degrees = c.stack.pop_float();
            let radians = (f64::from(degrees) * 3.141_592_741_012_573_2 / 180.0) as f32;
            let angle = near_angle(0.0, radians);
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let slots = select(b, slot, target, false, true);
            for s in (0..r::FULL_SLOTS).filter(|&s| slots >> s & 1 != 0) {
                let rec = b.records.get_mut(s);
                rec.set_u8(r::DIRECTION_SET, 1);
                rec.set_f32(r::DIRECTION, angle);
                rec.set_f32(r::HOME_DIRECTION, angle);
            }
            Value::Int(0)
        }),
    );
    // 7033(on): the model switch the weapons copy.
    n.register(
        0x7033,
        call(|b, c| {
            let on = c.stack.pop_int() & 1;
            let slot = own_slot(b, c);
            if slot != 0xff {
                b.records.get_mut(usize::from(slot)).set_u8(r::MAP_ID, on as u8);
            }
            Value::Int(0)
        }),
    );
    // 7055(on): body hit part 0 of the worker's record (msSetChrBodyHit).
    n.register(
        0x7055,
        call(|b, c| {
            let on = c.stack.pop_int() & 1;
            let slot = own_slot(b, c);
            if slot != 0xff {
                super::bodies::set_body_hit(b, usize::from(slot), 0, on);
            }
            Value::Int(0)
        }),
    );
    // 700b(target, command): the acting record's command, when it can act (MsAutoCommandStatusCheck).
    n.register(
        0x700B,
        call(|b, c| {
            let command = c.stack.pop_int() as u16;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Int(0);
            }
            let rec = b.records.get(usize::from(slot));
            let status = rec.u16_at(r::STATUS);
            let can_act = rec.u8_at(r::FALLING) == 0
                && status & 0x300 == 0
                && rec.u8_at(r::STATUS_COUNTERS) == 0
                && rec.u16_at(r::STATUS2) >> 8 & 1 == 0
                && (rec.u8_at(0x5cb) != 0 || status & 0x400 == 0)
                && status & 0x800 == 0;
            // (DAT a8fa, 707d's switch 3, stops it.)
            if !can_act || b.globals.script_switches[3] {
                return Value::Int(0);
            }
            let targets = select(b, slot, target, false, true);
            let (command, targets) = match b.chosen_for_monsters.iter().find(|c| c.0 == slot) {
                Some(&(_, command, on)) => (command, if on == 0 { targets } else { on }),
                None => (command, targets),
            };
            super::commands::script_command_with(b, slot, command, targets, false, -1);
            Value::Int(1)
        }),
    );
    // 703b(target, command, on): the command flag on every slot the target names; returns how many.
    n.register(
        0x703B,
        call(|b, c| {
            let on = c.stack.pop_int() != 0;
            let command = c.stack.pop_int() as u32;
            let target = c.stack.pop_int();
            let slot = own_slot(b, c);
            let slots = select(b, slot, target, false, true);
            let mut count = 0;
            for s in (0..r::FULL_SLOTS).filter(|&s| slots >> s & 1 != 0) {
                set_command_flag(b, s, command, on);
                count += 1;
            }
            Value::Int(count)
        }),
    );
    // 70ab(stat, value): a stat of the worker's own record.
    n.register(
        0x70AB,
        call(|b, c| {
            let value = c.stack.pop_int();
            let stat = c.stack.pop_int();
            let slot = own_slot(b, c);
            set_stat(b, slot, stat, target::SELF, value, &mut c.memory.global[0]);
            Value::Int(0)
        }),
    );
    // 70b2(stat, value): a float parameter of the worker's own record.
    n.register(
        0x70B2,
        call(|b, c| {
            let value = c.stack.pop_float();
            let stat = c.stack.pop_int();
            let slot = own_slot(b, c);
            if slot != 0xff {
                set_float_stat(b, slot, stat, value);
            }
            Value::Int(0)
        }),
    );
    // 70b8(on): use the records' second commands.
    n.register(
        0x70B8,
        call(|b, c| {
            b.globals.second_command_on = c.stack.pop_int() != 0;
            Value::Int(0)
        }),
    );
    // 7037(target, command): add a command to the overdrive menus of those the target picks, at the second
    // place (7ac840 with position 1).
    n.register(
        0x7037,
        call(|b, c| {
            let command = c.stack.pop_int();
            let target = c.stack.pop_int();
            let own = own_slot(b, c);
            super::command_lists::add_overdrive_command(b, own, command as u16, target, 1);
            Value::Int(0)
        }),
    );
    // 7038(target, command): take a command the scripts added out of those menus (MsActDelCom).
    n.register(
        0x7038,
        call(|b, c| {
            let command = c.stack.pop_int();
            let target = c.stack.pop_int();
            let own = own_slot(b, c);
            super::command_lists::remove_overdrive_command(b, own, command as u16, target);
            Value::Int(0)
        }),
    );
    // 70f1: empty the worker's own top menu.
    n.register(
        0x70F1,
        call(|b, c| {
            let own = own_slot(b, c);
            if own == 0xff {
                log::error!(
                    "GAP: 70f1 from a worker with no combatant writes past the lists in the original"
                );
            } else {
                let top = super::command_lists::TOP;
                for i in 0..top.len {
                    b.command_lists.set(usize::from(own), top, i, super::command_lists::EMPTY);
                }
            }
            Value::Int(0)
        }),
    );
    // 70f2(command): the command into the first empty entry of the worker's own top menu.
    n.register(
        0x70F2,
        call(|b, c| {
            let command = c.stack.pop_int() as u16;
            let own = own_slot(b, c);
            if own == 0xff {
                log::error!(
                    "GAP: 70f2 from a worker with no combatant writes past the lists in the original"
                );
            } else {
                let top = super::command_lists::TOP;
                let slot = usize::from(own);
                if let Some(i) =
                    (0..top.len).find(|&i| b.command_lists.get(slot, top, i) == super::command_lists::EMPTY)
                {
                    b.command_lists.set(slot, top, i, command);
                }
            }
            Value::Int(0)
        }),
    );
    // 7118(on): an aeon stays when its party falls.
    n.register(
        0x7118,
        call(|b, c| {
            b.globals.aeon_stays = c.stack.pop_int() as u8 != 0;
            Value::Int(0)
        }),
    );
    // 70a6(rule): the escape rule.
    n.register(
        0x70A6,
        call(|b, c| {
            b.globals.escape_rule = c.stack.pop_int() as u8;
            Value::Int(0)
        }),
    );
    // 7079: the worker's record's parameters from the save again (after an equipment change).
    n.register(
        0x7079,
        call(|b, c| {
            let slot = own_slot(b, c);
            if slot == 0xff {
                return Value::Int(0);
            }
            let special = b.special();
            let Some(tables) = b.tables.clone() else { return Value::Int(0) };
            let s = usize::from(slot);
            let save = c.memory.global[0].clone();
            let rec = b.records.get_mut(s);
            super::turn_status::reset_auto_status(rec);
            super::setup::reset_params(rec, &save, s, &tables);
            super::setup::weak_state(rec, special);
            super::setup::set_auto_status(rec);
            super::display::status_display(b, s);
            super::display::weapon_looks(b, slot);
            Value::Int(0)
        }),
    );
    // 7113 / 7114: the battle's kind.
    n.register(
        0x7113,
        call(|b, _| {
            b.globals.battle_kind = 1;
            Value::Int(0)
        }),
    );
    n.register(
        0x7114,
        call(|b, _| {
            b.globals.battle_kind = 2;
            Value::Int(0)
        }),
    );
}
/// One channel of the fog's colour.
fn fog_channel(b: &mut Battle, c: &mut NativeCall<'_>, k: usize) -> Value {
    let v = c.stack.pop_int();
    b.field_calls.push(super::FieldCall::FogChannel(k, v));
    Value::Int(0)
}
