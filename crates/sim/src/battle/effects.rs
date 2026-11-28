//! A command's effect as the battle plays it (+0xdfb, MsEffectStart's states): MsEffectRead asks for the effect
//! file (state 1); state 1 runs the record's action entry 7 and motion entry 9 and its first effect motion
//! (+0xe00), state 2 waits for that motion's script (MsTerminateMotion → 3), state 3 waits for the targets to
//! stand and the file to be in, then opens an overdrive's input window (7afc90 → 0xc, MsEffectLimitSync waits for
//! it) or goes on (0xb); state 0xb starts the effect program, or without one its second motion (+0xe01, 788f90)
//! and ends (6). MsMagicEffectEnd waits for 0 or 6.
//!
//! No effect program (magic_NNNN) is ported for battle: every effect plays as one whose file gave none, a loud GAP.

use super::Battle;
use super::records::{self as r, Fields};
use super::scripts::BattleScripts;

/// MsEffectStart's states (+0xdfb).
pub mod state {
    pub const READ: u8 = 1;
    pub const MOTION: u8 = 2;
    pub const READY: u8 = 3;
    pub const PROGRAM: u8 = 4;
    pub const DONE: u8 = 6;
    pub const START: u8 = 0xb;
    pub const WINDOW: u8 = 0xc;
    pub const WINDOW_END: u8 = 0xd;
}

/// 79d2f0: the effect a command plays: its kernel record's first (+0x10) or, for a class 8–0x11 command (+0x19)
/// the character knows (save +0x6034 bits, unless the save's flags word bit 11), its second (+0x12); a class
/// outside that the formation's special flag picks. Summons' variants (+0x58 0x24 / 0x34 / 0x44 / 0x54, 887d00)
/// and the scripts' overrides (MsComBufRegist) are not ported.
pub fn effect_of(b: &Battle, save: &[u8], slot: usize, id: u32, cmd: &[u8]) -> u32 {
    let class = cmd.u8_at(0x19);
    let second = if !(8..=0x11).contains(&class) {
        usize::from(b.special())
    } else if save.u32_at(0x3d0c) & 0x800 == 0 && knows_command(save, slot, id) {
        1
    } else {
        0
    };
    if matches!(cmd.u8_at(0x58), 0x24 | 0x34 | 0x44 | 0x54) {
        log::error!("GAP: battle a summon's effect variant (887d00) is not ported");
    }
    u32::from(cmd.u16_at(0x10 + second * 2))
}

/// chr_knows_command: the character's bit for the command in save +0x6034 (0x2c bytes each).
fn knows_command(save: &[u8], slot: usize, id: u32) -> bool {
    if id & 0xffff_f000 != 0x3000 || slot >= 0x12 {
        return false;
    }
    let at = 0x6034 + (slot * 0x16 + ((id & 0xfff) as usize >> 4)) * 2;
    save.u16_at(at) >> (id & 0xf) & 1 != 0
}

/// MsEffectRead: with no effect running for the record (+0xdfb 0), the effect `effect` is asked for: +0xdfe /
/// +0xe0d cleared, state 1, the file read. No battle effect program is ported, so the file gives none (+0xdfd
/// 0, no program), as a read that failed would.
pub fn read(b: &mut Battle, slot: usize, effect: u32) {
    let rec = b.records.get_mut(slot);
    if rec.u8_at(r::EFFECT_STATE) != 0 {
        return;
    }
    log::trace!("battle: the stone check (MsStoneEffectCheck) before an effect is not ported");
    rec.set_u8(0xdfe, 0);
    rec.set_u8(0xe0d, 0);
    rec.set_u8(r::EFFECT_STATE, state::READ);
    log::error!(
        "GAP: battle effect {effect} (magic_{effect:04}): its program is not ported, so it plays without one"
    );
    let rec = b.records.get_mut(slot);
    rec.set_u8(0xdfd, 0);
    b.magic_file = None;
    b.commands.effect_id = effect;
    b.commands.program_window = false;
}

/// 78d7f0 with level 0 given: the weak level kept (+0x63e), the weak state shown 0 (+0x63d).
fn weak_level_only(rec: &mut [u8]) {
    let level = super::setup::weak_level(rec.i32_at(r::HP), rec.i32_at(r::MAX_HP));
    rec.set_u8(0x63e, level);
    rec.set_u8(0x63d, 0);
}

/// MsEffectStart: each record's effect state steps (after MsMoveChr).
#[allow(clippy::too_many_arguments)]
pub fn step(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    percents: &[[u8; 4]],
) {
    for slot in 0..r::FULL_SLOTS {
        let s = slot as u8;
        let before = b.records.get(slot).u8_at(r::EFFECT_STATE);
        step_one(scripts, b, globals, random, percents, slot, s);
        let after = b.records.get(slot).u8_at(r::EFFECT_STATE);
        if after != before {
            log::trace!("battle: slot {slot:#x}'s effect state {before:#x} -> {after:#x}");
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_one(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    percents: &[[u8; 4]],
    slot: usize,
    s: u8,
) {
    {
        match b.records.get(slot).u8_at(r::EFFECT_STATE) {
            state::READ => first_state(scripts, b, globals, slot),
            state::READY => {
                let rec = b.records.get(slot);
                let waiting = (0..r::FULL_SLOTS).any(|t| {
                    rec.u32_at(r::TARGETS) >> t & 1 != 0 && {
                        let o = b.records.get(t);
                        (t != slot && o.u8_at(0x508) != 0) || o.u8_at(0x436) != 0
                    }
                });
                if rec.u8_at(0xdfd) == 0 && !waiting {
                    let next = window_or_start(b, slot);
                    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, next);
                    log::trace!(
                        "battle: the effect's camera script set-up (788ef0, MsAtelSetUp) has no file"
                    );
                    if next == state::START {
                        start(scripts, b, globals, slot);
                    }
                }
            }
            state::WINDOW => {
                // MsEffectLimitSync: while the window runs the screen fades down (DAT ca07 up to 6, Sg_FilterSub,
                // not shown); once it gave its result (MsMenuLimitSet) state 0xd.
                if b.commands.overdrive_window.is_some() {
                    if b.commands.window_fade < 6 {
                        b.commands.window_fade += 1;
                    }
                } else {
                    set_result(b, globals, random, percents, s);
                    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::WINDOW_END);
                }
            }
            state::WINDOW_END => {
                // The fade back up, one step a frame; then 82cc70 and the effect starts.
                if b.commands.window_fade > 0 {
                    b.commands.window_fade -= 1;
                } else {
                    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::START);
                }
            }
            state::START => start(scripts, b, globals, slot),
            0x5 | 0x7 | 0xe | 0xf => {
                let st = b.records.get(slot).u8_at(r::EFFECT_STATE);
                log::error!("GAP: battle effect state {st:#x} (MsEffectStart) is not ported");
            }
            _ => {}
        }
    }
}

/// State 1: an aeon's entrance swaps the party lists back (7ade10), a return marks DAT ca14; once the record is
/// home (+0x508) and free (+0x436, +0x435): action entry 7, motion entry 9, state 2, +0x3f2 none, the weak level
/// for a command on others (+0x413), then its first effect motion (+0xe00; none: state 3).
fn first_state(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    let s = slot as u8;
    match b.records.get(slot).u8_at(r::AFTER_COMMAND) {
        1 if b.globals.aeon_entering => {
            b.globals.aeon_entering = false;
            super::party::swap_party(b);
        }
        2 | 3 => log::trace!("battle: DAT ca14 (the return's wait) is not modelled"),
        8 => log::error!("GAP: battle the after-command 8 effect (7b1aa0) is not ported"),
        _ => {}
    }
    let rec = b.records.get(slot);
    if rec.u8_at(0x508) != 0 || rec.u8_at(0x436) != 0 || rec.u8_at(0x435) != 0 {
        return;
    }
    super::commands::action_request(scripts, b, globals, s, 0xff, 7, false, Some(2));
    motion_entry(scripts, b, globals, s, 9);
    log::trace!("battle: the effect's message timer (78fea0) is not set");
    let rec = b.records.get_mut(slot);
    rec.set_u8(r::EFFECT_STATE, state::MOTION);
    rec.set_u8(0x3f2, 0xff);
    let first = rec.u8_at(0xe00);
    if rec.u8_at(0x413) != 0 {
        weak_level_only(rec);
        if 1u32 << (slot & 0x1f) != rec.u32_at(r::TARGETS) {
            rec.set_u8(0x450, 1);
        }
    }
    if rec.u8_at(0xdfc) != 0 {
        rec.set_u8(0xdfc, 0);
        log::error!("GAP: battle the weapon's special motion (MsGetWeaponSpecial) is not ported");
    }
    if first == 0xff {
        b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::READY);
    } else {
        super::bodies::request_motion(scripts, b, globals, s, i32::from(first), true, 0, 1);
    }
}

/// 7a07b0: the record's motion entry `entry` of space slot + 0x6d (the battle's, then system_01's with
/// 7986a0).
fn motion_entry(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    entry: usize,
) {
    use super::scripts::Target;
    let space = usize::from(slot) + 0x6d;
    let targets = [(Target::BattleScript(1), space, entry), (Target::BattleScript(0), space, entry)];
    if let Some(w) = super::scripts::request_exe(scripts, b, Target::BattleScript(0), space, &targets) {
        super::scripts::run_now(scripts, b, globals, w);
    }
}

/// 7afc90: an overdrive with an input window (+0x58 0x20, 0x25, 0x30, 0x40) opens it (TOBtlOpenLuluLimitWindow,
/// DAT ca07 0) and waits for it (0xc); the others start (0xb).
fn window_or_start(b: &mut Battle, slot: usize) -> u8 {
    let id = u32::from(b.records.get(slot).u16_at(r::COMMAND_ID));
    let kind = b
        .tables
        .as_ref()
        .and_then(|t| super::kernel_record(&t.command, id & 0xfff).map(|c| c.bytes.u8_at(0x58)))
        .filter(|_| id >> 12 == 3);
    match kind {
        Some(k @ (0x20 | 0x25 | 0x30 | 0x40)) => {
            b.commands.window_fade = 0;
            super::overdrive::open_window(b, slot as u8, k);
            state::WINDOW
        }
        _ => state::START,
    }
}

/// MsMenuLimitSet with the window's result.
fn set_result(
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    percents: &[[u8; 4]],
    slot: u8,
) {
    let (Some(result), Some(tables)) = (b.commands.overdrive_result.take(), b.tables.clone()) else { return };
    let mut ctx = super::hits::Context {
        tables: &tables,
        random,
        debug: Default::default(),
        guards_on: b.globals.guards_on,
        paid_gil: 0,
        percents,
        special: b.special(),
        language_type: b.language_type,
        save: &mut globals[0],
        drained: [0; 3],
        landed: 0,
        target_misses: 0,
    };
    super::overdrive::limit_set(&mut ctx, b, slot, result);
}

/// State 0xb without an effect program (788f90): 7ac600, the second effect motion (+0xe01; 0x33 for a command on
/// others with +0x413 0), 789030's reflect, +0x414 when +0x413 is clear, the command's camera again with +0xe14
/// (788f30), then state 6. An effect program whose own call opens an overdrive window (effect API 0x9d8, the
/// effects in WINDOW_EFFECTS) is stood for by opening it here, since the program does not run.
fn start(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    let s = slot as u8;
    if b.commands.overdrive_window.is_some() {
        return;
    }
    let effect = b.commands.effect_id;
    let id = u32::from(b.records.get(slot).u16_at(r::COMMAND_ID));
    if id >> 12 == 3
        && crate::traced_tables::WINDOW_EFFECTS.contains(&(effect as u16))
        && !b.commands.program_window
    {
        let kind = b
            .tables
            .as_ref()
            .and_then(|t| super::kernel_record(&t.command, id & 0xfff).map(|c| c.bytes.u8_at(0x58)))
            .unwrap_or(0);
        log::error!(
            "GAP: battle effect {effect}'s program would open the overdrive window (API 0x9d8): opened here"
        );
        b.commands.program_window = true;
        super::overdrive::open_window(b, s, kind);
        b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::WINDOW);
        return;
    }
    let rec = b.records.get_mut(slot);
    for i in 0..3 {
        let v = rec.u8_at(0x509 + i);
        rec.set_u8(0x4fc + i, v);
    }
    let own = rec.u8_at(0x413) != 0;
    let second = rec.u8_at(0xe01);
    rec.set_u8(0x405, 0);
    let motion = if own { (second != 0xff).then_some(second) } else { Some(0x33) };
    if let Some(m) = motion {
        super::bodies::request_motion(scripts, b, globals, s, i32::from(m), true, 0, 1);
    }
    log::trace!("battle: 789030's reflect step is not ported");
    let rec = b.records.get_mut(slot);
    if !own {
        rec.set_u8(0x414, 1);
    }
    if rec.u8_at(0xe14) != 0 {
        let (id, e06, e0a) = (rec.u16_at(r::COMMAND_ID), rec.u16_at(0xe06), rec.u16_at(0xe0a));
        super::camera::request_magic_camera(
            scripts,
            b,
            globals,
            0,
            s,
            u32::from(id),
            u32::from(e06),
            u32::from(e0a),
        );
    }
    log::trace!("battle: the effect's sound fade (7a00d0) is not played");
    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::DONE);
}
