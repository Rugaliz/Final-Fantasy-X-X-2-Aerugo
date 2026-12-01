//! The battle frame's end side (790c10): when the frame is free to go on (791190), the falls each frame
//! (791760 → MsSetDeath), the stone queue's breaks (7a2690), and MsVoiceStanby, the battle's end by its phase
//! (DAT a8e0: 1 running, 2 the end checked, 0x17–0x21 the end's steps; 0x21 the battle is over).
//!
//! The music and the screen's fade are the field's ([`FieldCall`]). The streams' states read idle
//! but for the voice. The system message windows are never open.

use super::commands::{action_request, outcome};
use super::records::{self as r, Fields};
use super::scripts::{self, BattleScripts, Target};
use super::{Battle, FieldCall};

/// The phases MsVoiceStanby moves through (DAT a8e0).
pub mod phase {
    pub const STARTING: u8 = 0x16;
    pub const RUNNING: u8 = 1;
    pub const CHECK: u8 = 2;
    pub const WAIT_SOUNDS: u8 = 0x17;
    pub const END_EVENT: u8 = 0x18;
    pub const MUSIC_FADE: u8 = 0x19;
    pub const MUSIC_READ: u8 = 0x1a;
    pub const SETTLE: u8 = 0x1b;
    pub const MUSIC_SYNC: u8 = 0x1c;
    pub const RESULT: u8 = 0x1d;
    pub const RESULT_WAIT: u8 = 0x1e;
    pub const FADE: u8 = 0x1f;
    pub const EVENT_FREE: u8 = 0x20;
    pub const OVER: u8 = 0x21;
}

/// 791190: the frame may run the turn order and the end: no settle wait (DAT c9d0), no record holding its turn
/// for a regeneration (c9ea), no poisoned record's bite pending (c9e4), no notice up (c944), no battle
/// event running (a8e4), nothing learned to announce (c02b), no stone queued (ca0b) nor stone move (ca0d).
pub fn frame_free(b: &Battle) -> bool {
    let g = &b.globals;
    g.settle_frames == 0
        && !g.regen_hold
        && g.poisoned == 0xff
        && g.event_running == 0
        && !g.mode_learned
        && !b.notices.any()
        && g.stone_queue.is_empty()
        && g.stone_moves == 0
}

/// 7af2b0: a record on the field holds its turn (+0x433 with +0x612) (DAT c9ea).
pub fn regen_hold(b: &Battle) -> bool {
    (0..r::FULL_SLOTS).any(|s| {
        let rec = b.records.get(s);
        rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(0x433) != 0 && rec.u8_at(0x612) != 0
    })
}

/// 791760: every record that fell falls now when it may (MsSetDeath(slot, 1)).
pub fn deaths(b: &mut Battle) {
    for s in 0..r::FULL_SLOTS {
        super::hits::set_death(b, s, 1);
    }
}

/// 7a2690: between commands (DAT ca0a), the stone queue breaks in order while fewer than three such looks run
/// (DAT ca0c): each slot leaves it, is marked broken (DAT c90c) and shows look 7 (MsStoneProcess). Whether the
/// queue had any.
pub fn stone_breaks(b: &mut Battle) -> bool {
    if b.globals.stone_queue.is_empty() || !b.globals.between_commands {
        return false;
    }
    while !b.globals.stone_queue.is_empty() {
        if b.globals.fall_looks > 2 {
            return true;
        }
        let slot = b.globals.stone_queue.remove(0);
        b.globals.stones_broken |= 1 << (slot & 0x1f);
        if super::display::stone(b, slot, 7) {
            b.globals.fall_looks = b.globals.fall_looks.wrapping_add(1);
        }
    }
    true
}

/// The sound layer's idle tests (SndIsReadStatus, a stub of the original's that is 0; SndGetStreamState;
/// SndIsReadShoutVoiceStatus: a shout counts in the frame it starts) and MsSystemMessageCheck (the system's
/// messages need a development switch: none is ever open).
fn sounds_and_messages_idle(b: &mut Battle) -> bool {
    !b.globals.voice_stream
}

/// 7982a0(entry): the battle's end event `entry` in exec space 0x6c of the battle's script, then in space 0x89
/// (system_01's too when 7986a0 says so), each run at once until it is done (7979d0).
fn both_spaces(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], entry: usize) {
    let one = (Target::BattleScript(1), 0x6c, entry);
    if let Some(w) = scripts::request_exe(scripts, b, Target::BattleScript(1), 0x6c, &[one]) {
        scripts::run_until_done(scripts, b, globals, w);
    }
    let targets = if b.system_motions() {
        vec![(Target::BattleScript(1), 0x89, entry), (Target::BattleScript(0), 0x89, entry)]
    } else {
        vec![(Target::BattleScript(1), 0x89, entry)]
    };
    let owner = if b.system_motions() { Target::BattleScript(0) } else { Target::BattleScript(1) };
    if let Some(w) = scripts::request_exe(scripts, b, owner, 0x89, &targets) {
        scripts::run_until_done(scripts, b, globals, w);
    }
}

/// Read step 0x16, done: the battle's start entry (5) in both spaces, then event 0x7c.
pub fn started(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    both_spaces(scripts, b, globals, 5);
    if scripts::request(scripts, b, 0, None, 0x7c).is_none() {
        log::trace!("battle entry 0x7c: no script has it");
    }
}

/// MsCheckDirectionFlag (791780): the record turned away (+0x41c with +0x41d), not in the command cue, at its
/// place (+0x508), no motion waiting (+0x432) and not the poisoned one.
fn turned_away(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    rec.u8_at(0x41c) != 0
        && rec.u8_at(r::IN_COMMAND_CUE) == 0
        && rec.u8_at(0x508) == 0
        && rec.u8_at(0x432) == 0
        && rec.u8_at(0x41d) != 0
        && usize::from(b.globals.poisoned) != slot
}

/// MsVoiceStanby (7917d0): the battle's end, one step a frame by its phase. Running (1), an outcome moves it to
/// 2; there, once the command cue is empty, an aeon out whose party fell returns (or is dismissed toward its
/// killer when it fell itself) and the battle goes on; no outcome goes back to 1; else 0x17. Once the sounds are
/// idle the outcome is kept (DAT c9f1) and end event 4 runs (7982a0); then (0x18) by the outcome: the party gone
/// without bit 9 of the return mode (DAT 1326b48) is a game over (music 0x8c, c9f4), the monsters gone without
/// bit 8 a victory (music 0x8a, c9f2), each after the music fades (0x19) and the new one reads (0x1a); then
/// (0x1b) every record turned away turns back (motion 0) and the end waits while a standing record is still away
/// or moving; with music it waits for it (0x1c). 0x1d: everyone faces back (msSetEndDir), the effects' sounds
/// are let go, the result's end event (0–3 by outcome, 7982a0) runs and without bit 16 of the return mode (or in
/// a game over) the result's battle event (0x42–0x45, 797bc0) is asked for, with bit 16 the end waits for the
/// motions; the victory charges (7b1540). 0x1e: the waits, the victory motions (0x2d), the fade's frames; 0x1f
/// once the fade is over, 0x21 (over), or 0x20 while a game over's event effect is let go.
pub fn voice_stanby(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    let mut state = b.globals.end_state;
    match state {
        phase::RUNNING => {
            if outcome(b) != 0 {
                b.globals.end_state = phase::CHECK;
            }
            return;
        }
        phase::CHECK => {
            // (Nor while any number still shows.)
            if !b.commands.cue.is_empty() || b.numbers.any() {
                return;
            }
            let o = outcome(b);
            if b.globals.called_aeon != 0 && !b.globals.aeon_stays && matches!(o, 1 | 3) {
                aeon_lost(scripts, b, globals);
                b.globals.end_state = phase::RUNNING;
                return;
            }
            if o == 0 {
                b.globals.end_state = phase::RUNNING;
                return;
            }
            b.globals.end_state = phase::WAIT_SOUNDS;
            state = phase::WAIT_SOUNDS;
        }
        _ => {}
    }
    match state {
        phase::WAIT_SOUNDS => {
            if !sounds_and_messages_idle(b) {
                return;
            }
            let o = outcome(b);
            b.globals.end_state = phase::END_EVENT;
            b.globals.end_result = o;
            both_spaces(scripts, b, globals, 4);
            end_event(b);
        }
        phase::END_EVENT => end_event(b),
        phase::MUSIC_FADE => {
            b.globals.end_frames = b.globals.end_fade_frames;
            b.globals.end_state = phase::MUSIC_READ;
            b.field_calls.push(FieldCall::MusicFade(i32::from(b.globals.end_fade_frames)));
        }
        phase::MUSIC_READ => {
            b.globals.end_frames = 10;
            b.field_calls.push(FieldCall::MusicRead(i32::from(b.globals.end_music)));
            b.globals.end_state = phase::SETTLE;
        }
        phase::SETTLE => settle(scripts, b, globals),
        phase::MUSIC_SYNC => {
            // MsMusicSync (the read is done at once).
            b.field_calls.push(FieldCall::MusicStart(i32::from(b.globals.end_music)));
            b.globals.end_state = phase::RESULT;
        }
        phase::RESULT => result(scripts, b, globals),
        phase::RESULT_WAIT => result_wait(b),
        phase::FADE => fade(b),
        phase::EVENT_FREE if b.globals.event_effect_state == 0 => b.globals.end_state = phase::OVER,
        _ => {}
    }
}

/// MsVoiceStanby 2's aeon part: the front line's HP 0 and +0x6d8 one past +0x6d9 (78e0a0); aeon 0xe asks its
/// action 0xb (7b2ad0); an aeon that fell itself (+0x702 1) is dismissed toward its killer (7ae1a0 mode 2), else
/// it returns (MsReturnSummon(0)) and every record is put back (MsCommandReturnChrStatusAll(0)).
fn aeon_lost(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    let aeon = match b.globals.called_aeon {
        0x10 | 0x11 => 0xf,
        a => a,
    };
    for i in 0..7 {
        let f = b.front_line[i];
        if f != 0xff {
            let rec = b.records.get_mut(usize::from(f));
            rec.set_i32(r::HP, 0);
            let v = rec.u8_at(0x6d9).wrapping_add(1);
            rec.set_u8(0x6d8, v);
        }
    }
    if aeon == 0xe {
        action_request(scripts, b, globals, 0xe, 0xff, 0xb, true, Some(2));
    }
    if b.records.get(usize::from(aeon)).u8_at(0x702) == 1 {
        let killer = b.records.get(usize::from(aeon)).u8_at(0xdee);
        super::party::entrance(b, &mut globals[0], aeon, killer, 2);
    } else {
        super::party::return_summon(b, false);
        super::effects::return_status_all(scripts, b, globals, false);
    }
}

/// MsVoiceStanby 0x18: no battle event running and the sounds idle: the battle menu's windows close (8ab7b0,
/// the menu's), then the outcome picks what follows.
fn end_event(b: &mut Battle) {
    if b.globals.event_running != 0 || !sounds_and_messages_idle(b) {
        return;
    }
    super::natives::gap_once(b, "the battle menu's windows at the end (8ab7b0) are the menu's");
    let mode = b.globals.return_mode;
    let g = &mut b.globals;
    match g.end_result {
        1 if mode >> 9 & 1 == 0 => {
            g.end_frames = 0x1e;
            g.end_fade_frames = 0x14;
            g.end_music = 0x8c;
            g.game_over = true;
            g.end_state = phase::MUSIC_FADE;
            return;
        }
        2 if mode >> 8 & 1 == 0 => {
            g.end_frames = 10;
            g.end_fade_frames = 0xc;
            g.end_music = 0x8a;
            g.victory = true;
            g.end_state = phase::MUSIC_FADE;
            return;
        }
        4 => {
            g.end_frames = 0x1e;
            g.end_state = phase::SETTLE;
            return;
        }
        _ => {}
    }
    g.end_frames = 0;
    g.end_state = phase::SETTLE;
}

/// MsVoiceStanby 0x1b: every record turned away turns back (7ab360 motion 0, mode 1); a standing record still
/// away (+0x508), moving (+0x42e, +0x415) or turning (+0x41c with +0x41d) holds the end (DAT ca08 / ca09 keep
/// which). Then 0x1c with music to wait for, else 0x1d at once.
fn settle(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    for s in 0..r::FULL_SLOTS {
        if turned_away(b, s) {
            super::bodies::request_motion(scripts, b, globals, s as u8, 0, false, 0, 1);
        }
        let rec = b.records.get(s);
        if rec.u8_at(r::FALLING) == 0
            && rec.u8_at(r::SHOWN) != 0
            && (rec.u8_at(0x508) != 0
                || rec.u8_at(0x42e) != 0
                || rec.u8_at(0x415) != 0
                || (rec.u8_at(0x41c) != 0 && rec.u8_at(0x41d) != 0))
        {
            b.globals.end_holder = s as u8;
            return;
        }
    }
    if b.globals.victory || b.globals.game_over {
        b.globals.end_state = phase::MUSIC_SYNC;
        return;
    }
    result(scripts, b, globals);
}

/// MsVoiceStanby 0x1d, then 0x1e at once.
fn result(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    b.globals.end_state = phase::RESULT_WAIT;
    b.globals.end_kind = b.globals.end_result;
    // 793290: everyone faces back (msSetEndDir).
    for s in 0..r::FULL_SLOTS {
        let rec = b.records.get_mut(s);
        let f = (f64::from(super::places::battle_facing(rec)) + f64::from(std::f32::consts::PI)) as f32;
        rec.set_f32(0x49c, f);
    }
    // MsEffectSepClearAll.
    super::sounds::effect_banks_free(b, 0xffff);
    let (event, entry, motions_frames, fade) = match b.globals.end_kind {
        1 => (Some(1), Some(0x43), 0x3c, 0x2d),
        2 => (Some(0), Some(0x42), 0x58, 10),
        3 | 5 => (Some(2), Some(0x44), 0, 10),
        4 => (Some(3), Some(0x45), 0, 10),
        _ => (None, None, 0, 10),
    };
    let mut wait = motions_frames;
    if let Some(e) = event {
        both_spaces(scripts, b, globals, e);
    }
    if b.globals.return_mode >> 16 & 1 != 0 && !b.globals.game_over {
        b.globals.end_motions_wait = true;
        if !(b.globals.end_kind == 2 && b.globals.victory) {
            wait = 0;
        }
    } else if let Some(entry) = entry {
        super::natives::visibility_refresh(b);
        if scripts::request(scripts, b, 0, None, entry).is_none() {
            log::trace!("battle: no script has the end's battle event {entry:#x}");
        }
    }
    b.globals.end_frames = 0;
    b.globals.end_fade = fade;
    b.globals.end_wait = wait;
    // 7b1540: the victory charges (overdrive mode 0xb).
    let mut save = std::mem::take(&mut globals[0]);
    super::overdrive::on_victory(b, &mut save);
    globals[0] = save;
    // A game over (with the battle config's DAT a900 off) waits on its event effect (c9ef), the pad held
    // (c908 −1) until it is let go.
    if b.globals.game_over && b.globals.battle_config_a900 == 0 {
        b.globals.end_event = 1;
        b.globals.pad_last = u32::MAX;
    }
    result_wait(b);
}

/// MsVoiceStanby 0x1e: the waits before the end's fade: the motions (+0x432, +0x436) and the ET instance's own
/// hold (7fb240) while 0x1d asked for them; a victory's characters on the field that win (+0xdd2, +0x43b,
/// standing) play their victory motion 0x2d once (+0x43a); the sounds fade (DAT ca02, 7a08e0) once the wait is
/// over; a game over's event effect (c9ef) is waited on; then, idle, the fade (0x1f).
fn result_wait(b: &mut Battle) {
    if b.globals.end_motions_wait {
        let moving = (0..r::FULL_SLOTS).any(|s| {
            let rec = b.records.get(s);
            rec.u8_at(0x432) != 0 || rec.u8_at(0x436) != 0
        });
        if !moving {
            // 7fb240: the ET instance 0 header's +0x3a (its own hold) is the effect engine's.
            b.globals.end_motions_wait = b.globals.et_hold;
        }
    }
    if b.globals.end_kind == 2 && b.globals.victory {
        for s in 0..0x12 {
            let rec = b.records.get(s);
            if rec.u8_at(r::ACTIVE) != 0
                && rec.u8_at(0xdd2) != 0
                && rec.u8_at(0x43b) != 0
                && rec.u8_at(0x43a) == 0
                && rec.u8_at(r::FALLING) == 0
                && rec.u8_at(0x608) == 0
                && rec.u8_at(r::DEATH_STATE) == 0
            {
                b.records.get_mut(s).set_u8(0x43a, 1);
                let q = super::moves::MotionRequest {
                    slot: s as u8,
                    motion: 0x2d,
                    wait: false,
                    command_wait: 0,
                    mode: 1,
                };
                b.motion_requests.push(super::moves::Deferred::Motion(q));
            }
        }
    }
    if b.globals.end_wait == 0 {
        b.globals.sounds_off = true;
        super::sounds::fade_all(b, 10);
    }
    if b.globals.end_event == 0 {
        if b.globals.end_wait != 0 {
            return;
        }
    } else {
        // The game over's event effect (c9ef): read once all is idle (788c60 of the end's voice, DAT c94e;
        // none with DAT a902), started once read (0x3c frames' wait), then a fresh face button (c904 & 0xf0 with
        // none the frame before, c908) after the wait lets the end go on (c9ef −1).
        match b.globals.event_effect_state {
            0 => {
                if b.globals.event_running == 0
                    && sounds_and_messages_idle(b)
                    && usize::from(b.globals.fall_looks) + b.globals.stone_queue.len() == 0
                {
                    let effect =
                        if b.globals.battle_config_a902 != 0 { 0 } else { u32::from(b.globals.end_voice) };
                    super::effects::event_effect_load(b, effect);
                }
                return;
            }
            3 => {
                super::effects::event_effect_start(b, 0);
                b.globals.end_wait = 0x3c;
                return;
            }
            5 => {
                if b.globals.end_wait != 0 || b.globals.pad_last != 0 || b.globals.pad & 0xf0 == 0 {
                    return;
                }
                b.globals.end_event = -1;
            }
            _ => return,
        }
    }
    if b.globals.end_motions_wait
        || b.globals.event_running != 0
        || b.globals.mode_learned
        || !sounds_and_messages_idle(b)
        || usize::from(b.globals.fall_looks) + b.globals.stone_queue.len() != 0
    {
        return;
    }
    b.globals.end_state = phase::FADE;
    if !(b.globals.return_mode >> 16 & 1 != 0 && !b.globals.game_over) {
        // The screen fades out over the fade's frames (a game over's background and music too).
        let frames = b.globals.end_fade;
        b.globals.end_wait = frames;
        b.field_calls.push(FieldCall::FadeOut(i16::from(frames)));
        if b.globals.game_over {
            b.field_calls.push(FieldCall::BackgroundFade(i32::from(frames)));
            b.field_calls.push(FieldCall::MusicFade(i32::from(frames)));
        }
    }
    fade(b);
}

/// MsVoiceStanby 0x1f: once the fade's frames are over and no 3D sound plays (ca01), the battle is over (0x21),
/// or a game over's event effect is let go first (0x20).
fn fade(b: &mut Battle) {
    if b.globals.end_wait != 0 || !sounds_and_messages_idle(b) {
        return;
    }
    if b.globals.end_event != 0 {
        // op_ovl_effect_forced_free(c94e): 0x29f asks the program's own end (its vtable +0x20, the driver's);
        // the others let the ET go (7fe6c0(−1)) and free the program, which ends it (6, MsEventEffectProcess).
        if b.globals.end_voice == 0x29f {
            log::error!("GAP: battle op_ovl_effect_forced_free(0x29f): the program's own end (vtable +0x20)");
        } else {
            super::natives::gap_once(
                b,
                "the ET's release of everything at a game over (7fe6c0(-1)) is the ET's",
            );
        }
        b.globals.event_effect_state = 6;
        b.globals.end_state = phase::EVENT_FREE;
        return;
    }
    b.globals.end_state = phase::OVER;
}
