//! A command's effect as the battle plays it (+0xdfb, MsEffectStart's states): MsEffectRead asks for the effect
//! file (state 1); state 1 runs the record's action entry 7 and motion entry 9 and its first effect motion
//! (+0xe00), state 2 waits for that motion's script (MsTerminateMotion → 3), state 3 waits for the targets to
//! stand and the file to be in, then opens an overdrive's input window (7afc90 → 0xc, MsEffectLimitSync waits for
//! it) or goes on (0xb); state 0xb starts the effect program (4), or without one its second motion (+0xe01,
//! 788f90) and ends (6). The program signals MsEffectReady (4 → 5: 788f90), state 5 steps the reflections
//! (789030) and raises the motion level the program waits on, and the program's end (btl_on_event_done) is 6.
//! MsMagicEffectEnd waits for 0 or 6 and frees the program (MsEffectFree).
//!
//! The programs run with the engine (the host): the battle queues the file loads and the programs' starts and
//! stops ([`ProgramCall`]), and the host runs them, then each program's run and draw (op_effect_run_after).

use super::Battle;
use super::places::Vec4;
use super::records::{self as r, Fields};
use super::scripts::BattleScripts;

/// A program call the battle made for the host: a program's start with its id (MsEffectStart's state 0xb), a
/// program's stop (MsEffectFree; the program is handed over).
#[derive(Debug, Clone)]
pub enum ProgramCall {
    Start(u8, u32),
    Stop(Box<crate::ppp::driver::Effect>),
    /// The event effect's program starts with its id (AtelCheckEventEffectStart).
    StartEvent(u32),
    /// The running effect's ET lists ended (op_ovl_effect_forced_free at a game over).
    EndLists,
    /// The event effect's own end asked for (the same for magic 0x29f).
    OwnEnd,
}

/// The effect loader's key for the event effect's file.
pub const EVENT_LOAD: u8 = 0xff;

/// 788c60(effect): with no event effect, the event effect `effect` (none with DAT a903) is read: state 1, the
/// magic file asked for (its program at the loader's next tick, 788d10 then state 3). Returns the state.
pub fn event_effect_load(b: &mut Battle, effect: u32) -> u8 {
    if b.globals.event_effect_state == 0 {
        b.effect_loads.push((EVENT_LOAD, effect));
        b.globals.event_effect_state = 1;
    }
    b.globals.event_effect_state
}

/// AtelCheckEventEffectStart(n): a read event effect (state 3) starts: its id (MsSetWeaponEffectAttribute with
/// the counter DAT 1133358, kind 0x80, `n`), state 4, its program started. Returns the state.
pub fn event_effect_start(b: &mut Battle, n: u8) -> u8 {
    if b.globals.event_effect_state == 3 {
        let id = effect_attribute(b.globals.event_effect_counter, 0x80, n);
        b.globals.event_effect_state = 4;
        b.event_effect_id = id;
        b.program_calls.push(ProgramCall::StartEvent(id));
        b.globals.event_effect_counter = b.globals.event_effect_counter.wrapping_add(1);
    }
    b.globals.event_effect_state
}

/// MsEventEffectProcess (788c00, each battle frame): an event effect that ended (6) is let go: its program
/// stopped, the effect cameras freed (MsEffectCameraEnd(1)), state 0.
pub fn event_effect_process(b: &mut Battle) {
    if b.globals.event_effect_state != 6 {
        return;
    }
    let Some(p) = b.event_program.take() else { return };
    b.program_calls.push(ProgramCall::Stop(p));
    let mut cam = std::mem::take(&mut b.cam);
    super::camera::effect_camera_end(b, &mut cam, true, true);
    b.cam = cam;
    b.globals.event_effect_state = 0;
}

/// MsEffectStart's states (+0xdfb).
pub mod state {
    pub const READ: u8 = 1;
    pub const MOTION: u8 = 2;
    pub const READY: u8 = 3;
    pub const PROGRAM: u8 = 4;
    pub const SIGNALLED: u8 = 5;
    pub const DONE: u8 = 6;
    pub const START: u8 = 0xb;
    pub const WINDOW: u8 = 0xc;
    pub const WINDOW_END: u8 = 0xd;
}

/// 79d2f0: the effect a command plays: its kernel record's first (+0x10) or, for a class 8–0x11 command (+0x19)
/// the character knows (save +0x6034 bits, unless the save's flags word bit 11), its second (+0x12); a class
/// outside that the formation's special flag picks; a summon by the field's variant (887d00), else the scripts'
/// overrides (MsComBufRegist).
pub fn effect_of(b: &Battle, save: &[u8], slot: usize, id: u32, cmd: &[u8]) -> u32 {
    let class = cmd.u8_at(0x19);
    let second = if !(8..=0x11).contains(&class) {
        usize::from(b.special())
    } else if save.u32_at(0x3d0c) & 0x800 == 0 && knows_command(save, slot, id) {
        1
    } else {
        0
    };
    // A summon (+0x58 0x24 / 0x34 / 0x44 / 0x54) plays the variant's pair (887d00: 0 / 2 0x2b9, 3 0x2b5, 4 0x2b3,
    // 5 0x2b7; the second one after), else its own.
    if matches!(cmd.u8_at(0x58), 0x24 | 0x34 | 0x44 | 0x54) {
        let pair = match b.summon_variant {
            0 | 2 => Some(0x2b9),
            3 => Some(0x2b5),
            4 => Some(0x2b3),
            5 => Some(0x2b7),
            _ => None,
        };
        return match pair {
            Some(first) => first + second as u32,
            None => u32::from(cmd.u16_at(0x10 + second * 2)),
        };
    }
    // The scripts' overrides (MsComBufRegist): the last entry for the command id gives the pair.
    let mut effect = u32::from(cmd.u16_at(0x10 + second * 2));
    for e in &b.globals.command_buf {
        if u32::from(e[0]) == id {
            effect = u32::from(e[1 + second]);
        }
    }
    effect
}

/// 785e00(slot, id, on): the character's bit for the command in save +0x6034 set or cleared (characters only,
/// 0x3nnn commands only).
pub fn set_knows_command(save: &mut [u8], slot: usize, id: u32, on: bool) {
    if id & 0xffff_f000 != 0x3000 || slot >= 0x12 {
        return;
    }
    let at = 0x6034 + (slot * 0x16 + ((id & 0xfff) as usize >> 4)) * 2;
    let bit = 1u16 << (id & 0xf);
    let v = save.u16_at(at);
    save.set_u16(at, if on { v | bit } else { v & !bit });
}

/// chr_knows_command: the character's bit for the command in save +0x6034 (0x2c bytes each).
pub(super) fn knows_command(save: &[u8], slot: usize, id: u32) -> bool {
    if id & 0xffff_f000 != 0x3000 || slot >= 0x12 {
        return false;
    }
    let at = 0x6034 + (slot * 0x16 + ((id & 0xfff) as usize >> 4)) * 2;
    save.u16_at(at) >> (id & 0xf) & 1 != 0
}

/// The ET data in the record's weapon file let go.
pub fn weapon_free(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    if rec.u32_at(0x4c) != 0 && rec.u8_at(0x35) != 0 {
        rec.set_u32(0x4c, 0);
        rec.set_u8(0x35, 0);
        b.et_calls.push(crate::et::status::EtCall::WeaponFree(slot as u8));
    }
}

/// MsEffectRead: with no effect running for the record (+0xdfb 0), the effect `effect` is asked for: MsAtelCamInit
/// (797500: the effect's own script forgotten, which MsEffectFree's [`super::scripts::magic_release`] already did
/// before the state went back to 0), +0xdfe / +0xe0d cleared, state 1, the magic file
/// read (+0xdfd 1 while it loads, at the loader's next tick: [`file_loaded`]). Nothing while an effect (or the
/// event effect) runs; while stones break (MsStoneEffectCheck) state 0xe instead.
pub fn read(b: &mut Battle, slot: usize, effect: u32) {
    if b.globals.event_effect_state != 0 || b.records.get(slot).u8_at(r::EFFECT_STATE) != 0 {
        log::trace!("battle: MsEffectRead for slot {slot:#x} while an effect runs: nothing");
        return;
    }
    // MsStoneEffectCheck (7a2670): stones still breaking (DAT ca0c + ca0b) put the effect off (state 0xe).
    if usize::from(b.globals.fall_looks) + b.globals.stone_queue.len() != 0 {
        b.records.get_mut(slot).set_u8(r::EFFECT_STATE, 0xe);
        return;
    }
    let rec = b.records.get_mut(slot);
    rec.set_u8(0xdfe, 0);
    rec.set_u8(0xe0d, 0);
    rec.set_u8(r::EFFECT_STATE, state::READ);
    let magic = if effect == 0x2c7 { 0x296 } else { effect };
    b.programs[slot] = None;
    b.magic_file = Some(magic as i32);
    // MagicFile_Load (9da430) first: magic 0x92 starts its camera count (DAT c494c8 = 0), any other ends it.
    b.magic_stop_count = if magic == 0x92 { 0 } else { -1 };
    // MagicFile_Load (9da430) takes the kept module back (the same id) or unloads it first.
    if b.magic_kept && b.magic_kept_file != Some(magic as i32) {
        magic_unloaded(b);
    }
    b.magic_kept = false;
    b.commands.effect_id = effect;
    b.commands.program_window = false;
    // A file the game does not have (magic_0000): MagicFile_Load (9da430) fails and returns 0, so the read
    // ends at once with no program (+0xdfd 0, +0xf8c 0) and the effect plays without one, as the original's.
    if b.missing_magic.contains(&(magic as u16)) {
        log::trace!(
            "battle: magic_{magic:04} is not in the game's files: its load fails, as the original's does"
        );
        b.records.get_mut(slot).set_u8(0xdfd, 0);
        // 788110's failure: MagicFile_Cleanup with none loaded leaves no magic id (c64ca0) and none kept
        // (c64cb0); Load already let the old one go.
        b.magic_file = None;
        b.magic_kept = false;
        return;
    }
    b.records.get_mut(slot).set_u8(0xdfd, 1);
    b.effect_loads.push((slot as u8, magic));
}

/// The loader's tick for a file asked for (788110): the record's program (+0xf8c) is the file's, when its
/// driver is ported (else a loud GAP: the effect plays as one with no program), and the read is done (+0xdfd 0).
pub fn file_loaded(b: &mut Battle, slot: u8, magic: u32, program: Option<Box<crate::ppp::driver::Effect>>) {
    if slot == EVENT_LOAD {
        // 788d10: the event effect's program is in (state 3); none keeps it at 1, as the original's does.
        if program.is_none() {
            log::error!("GAP: battle event effect {magic} (magic_{magic:04}): its program is not ported");
        } else if b.globals.event_effect_state == 1 {
            b.globals.event_effect_state = 3;
        }
        b.event_program = program;
        return;
    }
    let slot = usize::from(slot);
    if program.is_none() {
        log::error!(
            "GAP: battle effect {magic} (magic_{magic:04}): its program is not ported, so it plays without one"
        );
    }
    b.programs[slot] = program;
    b.records.get_mut(slot).set_u8(0xdfd, 0);
}

/// MagicFile_Unload's 645320 (ClassVFXRenderDataTable::ClearByType(0xb)): the effects' render data go, but those
/// made under VFX types 1, 2 and 8: op_zbuf_clear's, made outside an effect's entries (type 4), go.
pub fn magic_unloaded(b: &mut Battle) {
    b.depth_clears_made = 0;
    b.world_texture = None;
}

/// op_zbuf_clear (7ec7e0; effect API 0x4ec): the effects' depth cleared at this point of the frame's draws, to
/// 1 for 0, else (value − 16770000) / −16769999. It takes the next of its five render data: one not made yet
/// is only made (no clear is drawn); a made one draws. The depth when it draws. `in_entry`: called inside an
/// effect's run or draw entry (op_effect_run_after sets the VFX type 2 there, which an unload keeps: its life
/// past the battle is not kept here).
pub fn depth_clear(b: &mut Battle, value: i32, in_entry: bool) -> Option<f32> {
    if b.magic_file == Some(0x9a) {
        log::error!("GAP: op_zbuf_clear for magic 0x9a ends a part of the frame first (645840): not ported");
    }
    if in_entry {
        log::error!(
            "GAP: op_zbuf_clear inside an effect's entry: its render data are of VFX type 2, kept by an unload \
             until the title's scene release; here they go with the magic file"
        );
    }
    let depth =
        if value == 0 { 1.0 } else { (((value as f32) as f64 - 16_770_000.0) / -16_769_999.0) as f32 };
    let bit = 1u8 << (b.depth_clear_next - 1);
    let made = b.depth_clears_made & bit != 0;
    b.depth_clears_made |= bit;
    b.depth_clear_next = if b.depth_clear_next >= 5 { 1 } else { b.depth_clear_next + 1 };
    made.then_some(depth)
}

/// The record has a program (+0xf8c; one the host is running counts).
pub fn has_program(b: &Battle, slot: usize) -> bool {
    b.programs.get(slot).is_some_and(Option::is_some) || b.program_out == Some(slot)
}

/// MsSetWeaponEffectAttribute(count, kind, slot): an effect's id (count << 16 | kind << 8 | slot, 28 bits).
pub fn effect_attribute(count: u16, kind: u8, slot: u8) -> u32 {
    (u32::from(count) << 16 | u32::from(kind) << 8 | u32::from(slot)) & 0x0fff_ffff
}

/// The record an effect id names when it is a battle character's (kind 2).
fn effect_slot(id: u32) -> Option<usize> {
    let slot = (id & 0xff) as usize;
    (id >> 8 & 0xff == 2 && slot < r::FULL_SLOTS).then_some(slot)
}

/// MsEffectReady(id, n): a battle character's program at state 4 is ready: 788f90 (its second motion, with the
/// motion's wait when the command is on others, `n` for its own), the handle waited on (787740), state 5.
pub fn ready(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], id: u32, n: i32) {
    match id >> 8 & 0xff {
        2 => {
            let Some(slot) = effect_slot(id) else { return };
            if b.records.get(slot).u8_at(r::EFFECT_STATE) == state::PROGRAM {
                let own = b.records.get(slot).u8_at(0x413) == 0;
                second_motion(scripts, b, globals, slot, own, n, 0);
                b.waited_effect = id;
                b.effect_wait = false;
                b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::SIGNALLED);
            }
        }
        // The event effect waiting (4) is ready (5).
        0x80 if b.globals.event_effect_state == 4 => b.globals.event_effect_state = 5,
        _ => {}
    }
}

/// MsEffectMotionLevel(id): a character's (kinds 2, 4, 7) +0xe0d; 1 for an event effect.
pub fn motion_level(b: &Battle, id: u32) -> i32 {
    match id >> 8 & 0xff {
        2 | 4 | 7 => b.records.get((id & 0xff) as usize % r::FULL_SLOTS).u8_at(0xe0d) as i8 as i32,
        0x80 => 1,
        _ => 0,
    }
}

/// btl_on_event_done / MsEffectTerminate (788920)(id): an effect bound to `id` ended, by its kind: 2 a battle
/// character's effect at state 5 ends (6; at any other state MsBattleError), 4 a fall's look lets the record go
/// (+0x436, +0x3f7, both set), 7 / 8 a normal / hit look counted back (+0xe12 / +0xe13), 9 the reflection look
/// (+0xea4 when it is that one), 10 the encounter effect (DAT c024), 0xe a hit's status look (DAT c8f8), 0xf a
/// kind-0xf fall (DAT ca0c counted back, +0xe17 on, then as 4), 0x80 the event effect (state 6). The battle's
/// wait on an effect (DAT c9d7) ends when it waits on this one (a8f0).
pub fn done(b: &mut Battle, id: u32) {
    let slot = (id & 0xff) as usize;
    if slot >= r::FULL_SLOTS && matches!(id >> 8 & 0xff, 4 | 7 | 8 | 9 | 0xf) {
        log::error!("battle: MsEffectTerminate({id:#x}) names no record");
        return;
    }
    let let_go = |b: &mut Battle| {
        let rec = b.records.get(slot);
        if rec.u8_at(0x3f7) == 0 || rec.u8_at(0x436) == 0 {
            return false;
        }
        true
    };
    match id >> 8 & 0xff {
        2 => {
            let Some(slot) = effect_slot(id) else { return };
            let rec = b.records.get_mut(slot);
            if rec.u8_at(r::EFFECT_STATE) == state::SIGNALLED {
                rec.set_u8(r::EFFECT_STATE, state::DONE);
            } else {
                log::error!(
                    "battle: btl_on_event_done({id:#x}) at effect state {:#x} (MsBattleError)",
                    rec.u8_at(r::EFFECT_STATE)
                );
            }
        }
        4 => {
            if let_go(b) {
                let rec = b.records.get_mut(slot);
                rec.set_u8(0x436, 0);
                rec.set_u8(0x3f7, 0);
            }
        }
        7 | 8 => {
            let at = if id >> 8 & 0xff == 7 { 0xe12 } else { 0xe13 };
            let rec = b.records.get_mut(slot);
            let c = rec.u8_at(at);
            if c != 0 {
                rec.set_u8(at, c - 1);
            }
        }
        9 => {
            if b.records.get(slot).u32_at(0xea4) == id {
                b.records.get_mut(slot).set_u32(0xea4, 0);
            }
        }
        10 => b.globals.encounter_effect = 0,
        0xe => b.globals.hit_looks = b.globals.hit_looks.saturating_sub(1),
        0xf => {
            if let_go(b) {
                b.globals.fall_looks = b.globals.fall_looks.saturating_sub(1);
                let rec = b.records.get_mut(slot);
                rec.set_u8(0xe17, 1);
                rec.set_u8(0x436, 0);
                rec.set_u8(0x3f7, 0);
            }
        }
        0x80 => b.globals.event_effect_state = 6,
        _ => {}
    }
    if b.effect_wait && b.waited_effect == id {
        b.effect_wait = false;
    }
}

/// MsEffectFree(slot): an effect at state 6: the effect's slot and id forgotten (DAT c9e1, c8ec), its program
/// stopped and freed (the stop runs with the engine), state 0. Some when it freed one: whether a magic camera's
/// requests (+0xdfe 2) are to be cancelled (MsAtelRequestCancel(2, 0, 0..2), which the caller runs first).
pub fn free(b: &mut Battle, slot: usize) -> Option<bool> {
    if slot >= r::FULL_SLOTS || b.records.get(slot).u8_at(r::EFFECT_STATE) != state::DONE {
        return None;
    }
    let rec = b.records.get_mut(slot);
    let cancel = rec.u8_at(0xdfe) == 2;
    if cancel {
        rec.set_u8(0xdfe, 0);
    }
    if let Some(p) = b.programs[slot].take() {
        b.globals.effect_switch = b.globals.effect_switch_kept;
        super::sounds::stream_stop(b);
        b.program_calls.push(ProgramCall::Stop(p));
        // MagicFile_Stop: the module kept for deletion until the frame's end (MagicFile_Cleanup, 9dac60).
        b.magic_kept_file = b.magic_file.take();
        b.magic_kept = true;
    }
    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, 0);
    Some(cancel)
}

/// 7b1f10: a record's head target (+0x438) let go: +0x439 set while it stands, else cleared and its body's
/// head target and look reset (msResetHeadTarget, 834f60). Whether it had one.
pub(super) fn head_target_reset(b: &mut Battle, slot: usize) -> bool {
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x438) == 0xff {
        return false;
    }
    rec.set_u8(0x438, 0xff);
    if rec.u8_at(r::FALLING) == 0 {
        rec.set_u8(0x439, 1);
        return true;
    }
    rec.set_u8(0x439, 0);
    if let Some(body) = b.bodies.get_mut(slot) {
        // msResetHeadTarget(chr, 0, 0) (834ff0: fixed angles 0, 0 at +0x4c0 / +0x4c4, mode 4, look on), then
        // the look off (834f60(chr, 0)).
        let ch = &mut body.chr;
        ch.set_f32(0x4c0, 0.0);
        ch.set_u8(0x40d, 4);
        ch.set_f32(0x4c4, 0.0);
        crate::chr::elements::look_start(ch, true);
        crate::chr::elements::look_start(ch, false);
    }
    true
}

/// MsEffectResetMotionDisable: a record held in its effect motion (+0x3f3) lets it go (+0xf5e bit 1, +0x3f2 /
/// +0x3f3 none, +0xdf2) and its motion script ends. Whether it was held.
pub(super) fn reset_motion_disable(rec: &mut [u8]) -> bool {
    if rec.u8_at(0x3f3) == 0 {
        return false;
    }
    let f = rec.u8_at(r::DAMAGE_FLAGS) & 0xfd;
    rec.set_u8(r::DAMAGE_FLAGS, f);
    rec.set_u16(0x3f2, 0xff);
    rec.set_u8(0xdf2, 0);
    super::bodies::terminate_motion(rec);
    true
}

/// MsEffectEndMotion(slot, how): a record held in its effect motion is let go: its move flag off (unless `how`
/// is 3); 1 / 6 set +0x449 and clear +0x41c; 4 (+0x44f: 1 for an aeon, else 2) and 0 / 3 / 5 (+0x44f 3) end
/// in motion 0 — 8 while it falls (+0x436); +0x450 cleared and its weak state recomputed.
pub fn end_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: usize,
    how: i32,
) {
    if !reset_motion_disable(b.records.get_mut(slot)) {
        return;
    }
    let special = b.special();
    let rec = b.records.get_mut(slot);
    if how != 3 {
        rec.set_u8(0x412, 0);
    }
    let mut ends = match how {
        1 | 6 => {
            rec.set_u8(0x449, how as u8);
            rec.set_u8(0x41c, 0);
            false
        }
        4 => {
            // +0x44f: 1 for an aeon (MsGetRamChrSummon: +0x590 bit 2), else 2.
            let aeon = rec.u8_at(r::ROM_FLAGS) >> 2 & 1 != 0;
            rec.set_u8(0x44f, if aeon { 1 } else { 2 });
            true
        }
        0 | 3 => true,
        5 => {
            rec.set_u8(0x44f, 3);
            true
        }
        _ => false,
    };
    let mut motion = 0;
    if rec.u8_at(0x436) != 0 {
        ends = true;
        motion = 8;
    }
    rec.set_u8(0x450, 0);
    super::setup::weak_state(rec, special);
    if ends {
        super::bodies::request_motion(scripts, b, globals, slot as u8, motion, false, 0, 1);
    }
}

/// MsCommandReturnChrStatusAll(`full` −1, else 0): every record back as it was before a command — +0x30 set,
/// +0x28 none; with `full`, for the full records the head target dropped (7b1f10), its effect motion let go
/// (MsEffectEndMotion 0), +0x510 cleared, its body's origin matrix dropped (Ch_SetOrgMatrix 0), +0x719 / +0x40f
/// set, the move flags (+0x411 / +0x412), +0x425, +0x414 and +0x404 / +0x405 cleared, shown again (797080 kind
/// 2); either way a falling record not stone-still away from its place (no aeon out) makes a stone move.
pub fn return_status_all(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    full: bool,
) {
    for s in 0..r::SLOTS {
        let rec = b.records.get_mut(s);
        rec.set_u8(0x30, 1);
        rec.set_u8(0x28, 0xff);
        if s >= r::FULL_SLOTS {
            continue;
        }
        if full {
            return_status(scripts, b, globals, s);
        }
        let rec = b.records.get(s);
        if rec.u8_at(0xdce) != 0 && rec.u8_at(0xdcf) == 0 && !b.globals.aeon_out {
            let mode = rec.u8_at(r::GRAVITY_MODE);
            if super::moves::away_from_place(b, s, mode) {
                // MsStoneMove (7a2750): one more stone move (DAT ca0d) and its motion script 0x4f (7ab360 with the
                // wait, mode 1).
                b.globals.stone_moves = b.globals.stone_moves.wrapping_add(1);
                super::bodies::request_motion(scripts, b, globals, s as u8, 0x4f, true, 0, 1);
            }
        }
    }
}

/// MsCommandReturnChrStatusAll's part for one full record with its argument set.
fn return_status(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], s: usize) {
    head_target_reset(b, s);
    end_motion(scripts, b, globals, s, 0);
    let rec = b.records.get_mut(s);
    rec.set_u8(0x510, 0);
    let normals = i32::from(rec.u8_at(0x33) as i8);
    if let Some(body) = b.bodies.get_mut(s) {
        body.org = None;
        // Ch_SetCalcNorm(body, the record's +0x33).
        super::bodies::set_calc_norm(&mut body.chr, normals);
    }
    let rec = b.records.get_mut(s);
    rec.set_u8(0x719, 1);
    rec.set_u16(0x411, 0);
    rec.set_u8(0x40f, 1);
    rec.set_u8(0x425, 0);
    rec.set_u8(0x414, 0);
    rec.set_u16(0x404, 0);
    // (The bodies' specular set to 1 again: nothing the remaster draws reads it.)
    super::natives::set_visible(b, s, 2, 1);
}

/// 787c30: the effect's second motion for a battle character's id (+0xe01 unless none, with +0x41b held at 1
/// meanwhile; +0x405 cleared and its effect motion let go first).
pub fn effect_second_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    id: u32,
) {
    let Some(slot) = effect_slot(id) else { return };
    let rec = b.records.get_mut(slot);
    let second = rec.u8_at(0xe01);
    rec.set_u8(0x405, 0);
    reset_motion_disable(rec);
    if second != 0xff {
        let kept = b.records.get(slot).u8_at(0x41b);
        b.records.get_mut(slot).set_u8(0x41b, 1);
        super::bodies::request_motion(scripts, b, globals, slot as u8, i32::from(second), true, 0, 1);
        b.records.get_mut(slot).set_u8(0x41b, kept);
    }
}

/// MsGetDamageLimit(attacker, target): the byte +0x12 past the target's hit buffer (+0x777) that holds the
/// attacker's current command (0 when none does).
pub fn damage_limit(b: &Battle, attacker: u8, target: u8) -> i32 {
    let t = usize::from(target);
    if usize::from(attacker) >= r::FULL_SLOTS || t >= r::FULL_SLOTS {
        return 0;
    }
    let index = super::commands::chr_command(b, attacker)[2];
    let rec = b.records.get(t);
    for k in 0..2 {
        let at = 0x777 + k * 0x2d8;
        if rec.u8_at(at - 1) == attacker && rec.u8_at(at) == index {
            return i32::from(rec.u8_at(at + 0x12) as i8);
        }
    }
    0
}

/// TOBtlOpenLuluLimitWindow(id) as an effect program calls it: the record's technique window (by the command's
/// +0x58) opens.
pub fn open_limit_window(b: &mut Battle, id: u32) {
    let slot = (id & 0xff) as usize;
    if slot >= r::FULL_SLOTS {
        return;
    }
    let cid = u32::from(b.records.get(slot).u16_at(r::COMMAND_ID));
    let kind = b
        .tables
        .as_ref()
        .and_then(|t| super::kernel_record(&t.command, cid & 0xfff).map(|c| c.bytes.u8_at(0x58)))
        .unwrap_or(0);
    b.commands.program_window = true;
    super::overdrive::open_window(b, slot as u8, kind);
}

/// MsGetBattleList(kind): 9 the party on the field (the front line's first, then the others in slot order, the
/// character who stepped back for an aeon too), 0xb the monsters on the field, 0x10 both. Present: in the battle
/// (+0x10), not escaped (+0xdcd), active or counted so (+0xdc8 / +0xdca); 5 the aeons in the battle, 8 the party in
/// it, 10 who can switch in, 0x13 the targetable monsters with a character; the other kinds nothing.
pub fn battle_list(b: &Battle, kind: u32) -> Vec<u8> {
    let present = |s: usize| {
        let rec = b.records.get(s);
        rec.u8_at(r::IN_BATTLE) != 0
            && rec.u8_at(r::ESCAPED) == 0
            && (rec.u8_at(r::ACTIVE) != 0 || rec.u8_at(r::COUNTS_AS_ACTIVE) != 0)
    };
    let mut list = Vec::new();
    if matches!(kind, 9 | 0x10) {
        for &f in &b.front_line {
            if f != 0xff && present(usize::from(f)) {
                list.push(f);
            }
        }
        for s in 0..0x12u8 {
            if (present(usize::from(s)) || b.globals.summoner == s) && !list.contains(&s) {
                list.push(s);
            }
        }
    }
    if matches!(kind, 0xb | 0x10) {
        for m in 0..8u8 {
            if present(usize::from(m) + 0x14) {
                list.push(m + 0x14);
            }
        }
    }
    match kind {
        9 | 0xb | 0x10 => {}
        // 8: every party slot in the battle.
        8 => list.extend((0..0x12u8).filter(|&s| b.records.get(usize::from(s)).u8_at(r::IN_BATTLE) != 0)),
        // 0x13: the monsters with a character (+0xe not −1) that can be targeted (+0xdd9).
        0x13 => list.extend((0..8u8).map(|m| m + 0x14).filter(|&s| {
            let rec = b.records.get(usize::from(s));
            rec.u16_at(r::CHARACTER) != 0xffff && rec.u8_at(r::TARGETABLE) != 0
        })),
        // 5: the aeons in the battle (MsGetRamChrSummon).
        5 => list.extend((0..0x12u8).filter(|&s| {
            let rec = b.records.get(usize::from(s));
            rec.u8_at(r::IN_BATTLE) != 0 && rec.u8_at(r::ROM_FLAGS) >> 2 & 1 != 0
        })),
        // 10: who the party can switch in.
        10 => list = super::command_lists::switch_list(b),
        // The other kinds list nothing (the original's default).
        _ => {}
    }
    list
}

/// 7b6f10(mode, a, b, p): the signed distance of `p` from the line through `a` and `b` on the ground (mode 0:
/// across a − b; else along it), 0 when the two are one point (x87: the sums wide, the line's length and the
/// constant term kept as floats).
fn line_distance(mode: i32, a: Vec4, b: Vec4, p: Vec4) -> f32 {
    let (u, v) = if mode != 0 { (a[2] - b[2], b[0] - a[0]) } else { (a[0] - b[0], a[2] - b[2]) };
    let d = f64::from;
    let len = (d(u) * d(u) + d(v) * d(v)).sqrt() as f32;
    if len == 0.0 {
        return 0.0;
    }
    let c = (d(a[2]) * d(u) - d(a[0]) * d(v)) as f32;
    (((d(v) * d(p[0]) - d(u) * d(p[2])) + d(c)) / d(len)) as f32
}

/// MsGetTargetSortList(slot, mode): the record's targets (MsGetTargetList) sorted by their distance (kept at
/// +0xf68) from the line through the centres of the two sides (795170 kind 1 of btl_select_chrs −14 and −15);
/// the nearest first (a selection sort, the earlier kept on a tie).
pub fn target_sort_list(b: &mut Battle, slot: u8, mode: i32) -> Vec<u8> {
    if !super::natives::has_record(usize::from(slot)) {
        return Vec::new();
    }
    let mut list = target_list(b, slot);
    let sides = |t: i32| super::natives::select(b, slot, t, false, true);
    let (a, _) = super::places::average_info(b, 1, sides(-14), 0);
    let (c, _) = super::places::average_info(b, 1, sides(-15), 0);
    for &t in &list {
        let p = super::places::chr_place(b, usize::from(t));
        let dist = line_distance(mode, a, c, p);
        b.records.get_mut(usize::from(t)).set_f32(0xf68, dist);
    }
    let n = list.len();
    for i in 0..n.saturating_sub(1) {
        let mut pick: Option<usize> = None;
        let mut least = 0.0f32;
        for (j, &t) in list.iter().enumerate().skip(i) {
            let v = b.records.get(usize::from(t)).f32_at(0xf68);
            if pick.is_none() || v < least {
                least = v;
                pick = Some(j);
            }
        }
        if let Some(j) = pick {
            list.swap(i, j);
        }
    }
    // The sort is done in MsGetTargetList's buffer (+0xd40).
    let rec = b.records.get_mut(usize::from(slot));
    for (i, &t) in list.iter().enumerate().take(0x1f) {
        rec.set_u8(0xd40 + i, t);
    }
    list
}

/// MsGetTargetList(slot): the record's targets (+0xdc0, or its changed command's) in the front line's order
/// first, then by slot; kept at +0xd40 (0xff after the last).
/// MsGetTargetLinkList (7b6fb0): the attacker's targets (kept at its +0xd60), then the slots linked to them that
/// are not targets, in slot order.
pub fn target_link_list(b: &mut Battle, slot: u8) -> Vec<u8> {
    if usize::from(slot) >= r::FULL_SLOTS {
        return Vec::new();
    }
    let mut list = target_list(b, slot);
    let (mut targets, mut linked) = (0u32, 0u32);
    for &t in &list {
        targets |= 1 << t;
        linked = link_mask(b, t, linked);
    }
    list.extend((0..0x1f).filter(|&i| targets >> i & 1 == 0 && linked >> i & 1 != 0));
    let rec = b.records.get_mut(usize::from(slot));
    for (i, &t) in list.iter().enumerate().take(0x1f) {
        rec.set_u8(0xd60 + i, t);
    }
    list
}

/// 7b7440: `mask` with `slot`, the slot it hangs on (+0x43f) and, for one with parts (+0x440), those that hang on
/// it, each with theirs.
fn link_mask(b: &Battle, slot: u8, mask: u32) -> u32 {
    if mask >> slot & 1 != 0 {
        return mask;
    }
    let rec = b.records.get(usize::from(slot));
    let mut out = mask | 1 << slot;
    let parent = rec.u8_at(0x43f);
    if parent != 0xff {
        out = link_mask(b, parent, out);
    }
    if rec.u8_at(0x440) != 0 {
        for i in 0..0x1f {
            if b.records.get(usize::from(i)).u8_at(0x43f) == slot {
                out = link_mask(b, i, out);
            }
        }
    }
    out
}

pub fn target_list(b: &mut Battle, slot: u8) -> Vec<u8> {
    let s = usize::from(slot);
    if s >= r::FULL_SLOTS {
        return Vec::new();
    }
    let at = b.records.get(s).u8_at(r::COMMAND_INDEX);
    let mask = if at == 0xff {
        b.records.get(s).u32_at(r::TARGETS)
    } else {
        let c = b.commands.cue.get(usize::from(at)).copied().unwrap_or([0; 0x48]);
        let i = (usize::from(c[2]) + 1) * 0x10;
        c.get(i..i + 4).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
    };
    let mut list = Vec::new();
    let mut seen = 0u32;
    for &f in &b.front_line {
        if f != 0xff && mask >> (f & 0x1f) & 1 != 0 {
            list.push(f);
            seen |= 1 << (f & 0x1f);
        }
    }
    for t in 0..r::FULL_SLOTS as u8 {
        if mask >> t & 1 != 0 && seen >> t & 1 == 0 {
            list.push(t);
        }
    }
    let rec = b.records.get_mut(s);
    for i in 0..0x1f {
        rec.set_u8(0xd40 + i, list.get(i).copied().unwrap_or(0xff));
    }
    list
}

/// MsGetTargetRandomList(slot, count, shuffle): the record's targets (MsGetTargetList), each once per hit it
/// takes (MsGetDamageInfo), up to 0x40 (more is MsBattleError), kept at +0xd80; with `shuffle` as many swaps as
/// entries (stream 0x10: one entry and another a draw of the rest further on).
pub fn target_random_list(
    b: &mut Battle,
    slot: u8,
    shuffle: Option<&mut crate::field::rng_streams::RngStreams>,
) -> Vec<u8> {
    if usize::from(slot) >= r::FULL_SLOTS {
        return Vec::new();
    }
    let mut out = Vec::new();
    for t in target_list(b, slot) {
        for _ in 0..damage_info(b, slot, t)[0].max(0) {
            if out.len() < 0x40 {
                out.push(t);
            } else {
                log::error!("battle: MsGetTargetRandomList over 0x40 entries (MsBattleError)");
            }
        }
    }
    if let Some(random) = shuffle {
        let n = out.len() as i32;
        for _ in 0..n {
            let a = random.next(0x10) as i32 % n;
            let skip = if n < 3 { 0 } else { random.next(0x10) as i32 % (n - 2) };
            let other = (skip + 1 + a) % n;
            out.swap(a as usize, other as usize);
        }
    }
    let rec = b.records.get_mut(usize::from(slot));
    for (i, &t) in out.iter().enumerate() {
        rec.set_u8(0xd80 + i, t);
    }
    out
}

/// 7b7280: the attacker's list [`target_random_list`] kept (+0xd80), as long as the last drain's.
pub fn drain_order(b: &Battle, attacker: u8) -> Vec<u8> {
    if usize::from(attacker) >= r::FULL_SLOTS {
        return Vec::new();
    }
    let rec = b.records.get(usize::from(attacker));
    (0..usize::from(b.globals.drain_returns)).map(|i| rec.u8_at(0xd80 + i)).collect()
}

/// MsGetDamageInfo(attacker, target): over the target's two hit buffers (+0x774, 0x2d8 each) that hold the
/// attacker's current command's hits, the number of hits and the sums of their +0x37 / +0x3b / +0x3f words.
pub fn damage_info(b: &Battle, attacker: u8, target: u8) -> [i32; 4] {
    let t = usize::from(target);
    if usize::from(attacker) >= r::FULL_SLOTS || t >= r::FULL_SLOTS {
        return [0; 4];
    }
    let index = super::commands::chr_command(b, attacker)[2];
    let rec = b.records.get(t);
    let mut out = [0i32; 4];
    for k in 0..2 {
        let at = 0x775 + k * 0x2d8;
        if rec.u8_at(at + 1) == attacker && rec.u8_at(at + 2) == index {
            let (from, to) = (usize::from(rec.u8_at(at - 1)), usize::from(rec.u8_at(at)));
            out[0] += to as i32 - from as i32;
            for e in from..to {
                let w = at + e * 0x2c + 0x3b;
                out[1] += rec.i32_at(w - 4);
                out[2] += rec.i32_at(w);
                out[3] += rec.i32_at(w + 4);
            }
        }
    }
    out
}

/// What 79aa50 reads of the attacker's queued hits on a target: the status bits (+0x606 / +0x616 words) and
/// status bytes (+0x608, 13) the hits change on and off, and whether they fell it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DamageStatus {
    pub words_on: [u32; 2],
    pub words_off: [u32; 2],
    pub bytes_on: u32,
    pub bytes_off: u32,
    /// Its HP (+0x5d0) less the hits' damage is under 1, or the last hit leaves status bit 0 (KO).
    pub falls: bool,
}

/// 79aa50(attacker, target, ..): over the target's two hit buffers that hold the attacker's command (its
/// slot +2, the command's index +3), each hit's damage summed and its status words and bytes against the
/// state before it (the record's, then the hit before's words; the bytes always the record's).
pub fn damage_status(b: &Battle, attacker: u8, target: u8) -> DamageStatus {
    let mut out = DamageStatus::default();
    let t = usize::from(target);
    if usize::from(attacker) >= r::FULL_SLOTS || t >= r::FULL_SLOTS {
        return out;
    }
    let index = super::commands::chr_command(b, attacker)[2];
    let rec = b.records.get(t);
    let mut word_a = rec.u16_at(0x606);
    let mut word_b = rec.u16_at(0x616);
    let mut damage = 0i32;
    for k in 0..2 {
        let at = 0x777 + k * 0x2d8;
        if rec.u8_at(at - 1) != attacker || rec.u8_at(at) != index {
            continue;
        }
        let (from, to) = (usize::from(rec.u8_at(at - 3)), usize::from(rec.u8_at(at - 2)));
        for e in from..to.max(from) {
            let h = at + e * 0x2c + 0x35;
            damage = damage.wrapping_add(rec.i32_at(h));
            let (a, bw) = (rec.u16_at(h - 0xc), rec.u16_at(h - 10));
            for bit in 0..16 {
                let m = 1u32 << bit;
                let (new_a, old_a) = (a >> bit & 1, word_a >> bit & 1);
                if new_a != old_a {
                    if new_a == 0 {
                        out.words_off[0] |= m;
                    } else {
                        out.words_on[0] |= m;
                    }
                }
                let (new_b, old_b) = (bw >> bit & 1, word_b >> bit & 1);
                if new_b != old_b {
                    if new_b == 0 {
                        out.words_off[1] |= m;
                    } else {
                        out.words_on[1] |= m;
                    }
                }
            }
            for i in 0..0xd {
                let v = rec.u8_at(h - 0x19 + i);
                if rec.u8_at(0x608 + i) != v {
                    if v == 0 {
                        out.bytes_off |= 1 << i;
                    } else {
                        out.bytes_on |= 1 << i;
                    }
                }
            }
            word_a = a;
            word_b = bw;
        }
    }
    out.falls = rec.i32_at(0x5d0).wrapping_sub(damage) < 1 || word_a & 1 != 0;
    out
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
                // The effect starts once read (+0xdfd), its targets wait for nothing (MsCheckStartEffect, which
                // notes the one waiting), the hold switch is off (DAT c9d6) and no sound read, stream or system
                // message is busy (none is modelled; the config screen's DAT a91c is never set); not while a
                // late battle event (8–0x17, DAT a8e5) runs.
                let targets = b.records.get(slot).u32_at(r::TARGETS);
                let free = b.records.get(slot).u8_at(0xdfd) == 0
                    && super::script_calls::check_start_effect(b, s, targets) == 0
                    && !b.globals.hold_switch;
                if free && !(b.globals.event_running != 0 && b.globals.event_late) {
                    let next = window_or_start(b, slot);
                    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, next);
                    super::scripts::magic_setup(scripts, b, slot);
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
            state::SIGNALLED => reflections(scripts, b, globals, slot),
            // 7 / 8: once free (787650) the title window opens: 7 ends the effect (state 0, +0x405), 8 goes on
            // to state 9.
            st @ (7 | 8) => {
                if title_free(b, slot) {
                    let rec = b.records.get_mut(slot);
                    if st == 7 {
                        rec.set_u8(r::EFFECT_STATE, 0);
                        rec.set_u8(0x405, 1);
                    } else {
                        rec.set_u8(r::EFFECT_STATE, 9);
                    }
                    open_title_window(scripts, b, globals, slot);
                }
            }
            // 9: the piece put away has faded out and the motion is over: the other is put on.
            9 => {
                let rec = b.records.get_mut(slot);
                let fade = rec.u8_at(0xf65);
                if fade != 0 {
                    rec.set_u8(0xf65, fade - 1);
                } else if rec.u8_at(0x432) == 0 {
                    super::party::equipment_change(b, &mut globals[0], slot);
                }
            }
            // 10: it is in: the command's second motion, and the effect is over.
            10 if b.records.get(slot).u8_at(0xdfd) == 0 => {
                second_motion(scripts, b, globals, slot, true, 1, 0);
                b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::DONE);
            }
            // 0xe: the effect is read again (MsEffectRead of DAT c8ec), state 0.
            0xe => {
                b.records.get_mut(slot).set_u8(r::EFFECT_STATE, 0);
                let effect = b.commands.effect_id;
                read(b, slot, effect);
            }
            // 0xf: once free the title window opens, state 0.
            0xf if title_free(b, slot) => {
                b.records.get_mut(slot).set_u8(r::EFFECT_STATE, 0);
                open_title_window(scripts, b, globals, slot);
            }
            _ => {}
        }
    }
}

/// 7b1aa0 (after-command 8): the record's turn wait (+0x65c) 0; each other member of the front line takes its
/// targets (+0xdc0), +0x451, +0x5c0, its costs (+0x6cc / +0x6cd) and a wait of the command's rank (+0xde8,
/// 78d1d0).
fn share_command(b: &mut Battle, slot: usize) {
    b.records.get_mut(slot).set_u8(0x65c, 0);
    let rec = b.records.get(slot);
    let (targets, k451, k5c0, mp, od, rank) = (
        rec.u32_at(r::TARGETS),
        rec.u8_at(0x451),
        rec.u8_at(0x5c0),
        rec.u8_at(0x6cc),
        rec.u8_at(0x6cd),
        rec.u8_at(0xde8),
    );
    let Some(tables) = b.tables.clone() else { return };
    for k in 0..7 {
        let other = b.front_line[k];
        if other == 0xff || usize::from(other) == slot {
            continue;
        }
        let o = b.records.get_mut(usize::from(other));
        o.set_u32(r::TARGETS, targets);
        o.set_u8(0x451, k451);
        o.set_u8(0x5c0, k5c0);
        o.set_u8(0x6cc, mp);
        o.set_u8(0x6cd, od);
        let wait = super::setup::turn_wait(&tables, o, rank);
        b.records.get_mut(usize::from(other)).set_u8(0x65c, wait);
    }
}

/// 787650: the record is free for its title window: home (+0x508), not falling (+0x436) and its motion (+0x3f0)
/// none of 0xc, 0xd, 2–5 (as it plays them, ms_motion_trans).
fn title_free(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    if rec.u8_at(0x508) != 0 || rec.u8_at(0x436) != 0 {
        return false;
    }
    let last = i32::from(rec.u8_at(r::MOTION_NUMBER));
    ![0xc, 0xd, 2, 3, 4, 5].iter().any(|&n| super::bodies::motion_number(rec, n) == last)
}

/// MsMenuOpenTitleWindow (787d70): action entry 7, the motion's kept values back (7ac600), the title's message
/// timer (78fea0, the window's: not shown), +0x3f2 none, the first effect motion (+0xe00, with its wait, mode 1)
/// and the command's camera (MsAtelRequestMagicCamera with +0xf5c, +0xe04, +0xe08).
fn open_title_window(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    let s = slot as u8;
    super::commands::action_request(scripts, b, globals, s, 0xff, 7, false, Some(2));
    let rec = b.records.get_mut(slot);
    for i in 0..3 {
        let v = rec.u8_at(0x509 + i);
        rec.set_u8(0x4fc + i, v);
    }
    let id = b.globals.command_id as u16;
    super::notices::open_title(b, id, 0x3c);
    let rec = b.records.get_mut(slot);
    rec.set_u8(0x3f2, 0xff);
    let motion = i32::from(rec.u8_at(0xe00));
    super::bodies::request_motion(scripts, b, globals, s, motion, true, 1, 1);
    let rec = b.records.get(slot);
    let (command, entry, entry2) =
        (u32::from(rec.u16_at(0xf5c)), u32::from(rec.u16_at(0xe04)), u32::from(rec.u16_at(0xe08)));
    super::natives::visibility_refresh(b);
    super::camera::request_magic_camera(scripts, b, globals, 0, s, command, entry, entry2);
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
        2 | 3 => b.globals.return_wait = true,
        8 => share_command(b, slot),
        _ => {}
    }
    let rec = b.records.get(slot);
    if rec.u8_at(0x508) != 0 || rec.u8_at(0x436) != 0 || rec.u8_at(0x435) != 0 {
        return;
    }
    super::commands::action_request(scripts, b, globals, s, 0xff, 7, false, Some(2));
    motion_entry(scripts, b, globals, s, 9);
    let id = b.globals.command_id as u16;
    super::notices::open_title(b, id, 0x3c);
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
        // The weapon's own record (MsGetWeaponSpecial) plays its motion 8.
        rec.set_u8(0xdfc, 0);
        if let Some(w) = weapon_special(slot) {
            let id = b.records.get(w).u8_at(0xc);
            super::bodies::request_motion(scripts, b, globals, id, 8, true, 0, 1);
        }
    }
    if first == 0xff {
        b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::READY);
    } else {
        super::bodies::request_motion(scripts, b, globals, s, i32::from(first), true, 0, 1);
    }
}

/// MsGetWeaponSpecial(slot, 0): the record standing for the slot's weapon: 0x1c for slot 4, 0x1d for slot 5,
/// 0x1e for slot 0xe; none for the others.
pub(super) fn weapon_special(slot: usize) -> Option<usize> {
    match slot {
        4 => Some(0x1c),
        5 => Some(0x1d),
        0xe => Some(0x1e),
        _ => None,
    }
}

/// 7a07b0: the record's motion entry `entry` of space slot + 0x6d (the battle's, and system_01's with
/// 7986a0).
pub(super) fn motion_entry(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    entry: usize,
) {
    use super::scripts::Target;
    let space = usize::from(slot) + 0x6d;
    let mut targets = vec![(Target::BattleScript(1), space, entry)];
    if b.system_motions() {
        targets.push((Target::BattleScript(0), space, entry));
    }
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

/// MsSetReelResult with the reel effect's symbols (the hit calculation's context as MsMenuLimitSet's).
#[allow(clippy::too_many_arguments)]
pub fn reel_result(
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    percents: &[[u8; 4]],
    slot: u8,
    symbols: [[u8; 3]; 4],
    left: f32,
    total: f32,
) {
    let Some(tables) = b.tables.clone() else { return };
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
    super::reels::set_result(&mut ctx, b, slot, symbols, left, total);
}

/// MsMenuLimitSet with the window's result (7b0470 calls it as the window closes).
pub fn set_result(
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

/// State 0xb. With a program: state 4, the effect's slot kept (DAT c9e1), its id (MsSetWeaponEffectAttribute
/// with the record's count +0xe1c, kind 2), every record's +0x412 the command's +0x413 (788e90), the program
/// started with the id (op_ovl_effect's first entry, run by the host) and the effect running flag (DAT 12fbbb8).
/// Without one: 788f90 (the second motion, with the motion's own wait when the command is on others) and state
/// 6. An effect with no program whose program would open an overdrive window itself (effect API 0x9d8, the
/// effects in WINDOW_EFFECTS) is stood for by opening it here.
fn start(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    let s = slot as u8;
    if has_program(b, slot) {
        let rec = b.records.get_mut(slot);
        rec.set_u8(r::EFFECT_STATE, state::PROGRAM);
        // The effect switch (DAT a8fc) is kept (a8fd) and off while the program runs; MsEffectFree puts it back.
        b.globals.effect_switch_kept = b.globals.effect_switch;
        b.globals.effect_switch = 0;
        let count = rec.u16_at(0xe1c);
        let id = effect_attribute(count, 2, s);
        rec.set_u16(0xe1c, count.wrapping_add(1));
        let own = rec.u8_at(0x413);
        for t in 0..r::FULL_SLOTS {
            let o = b.records.get_mut(t);
            o.set_u8(0x412, own);
            o.set_u8(0x404, 0);
        }
        // The specular off (nothing the remaster draws reads it); with the move flag, body hit part 2 off.
        if own != 0 {
            for t in 0..r::FULL_SLOTS {
                super::bodies::set_body_hit(b, t, 2, 0);
            }
        }
        super::display::magic_start_release(b, s);
        b.program_calls.push(ProgramCall::Start(s, id));
        return;
    }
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
    let own = b.records.get(slot).u8_at(0x413) != 0;
    second_motion(scripts, b, globals, slot, false, i32::from(own), 0);
    b.records.get_mut(slot).set_u8(r::EFFECT_STATE, state::DONE);
}

/// 788f90(record, wait, own, +0x405): 7ac600 (the place indices back), +0x405, the second effect motion (+0xe01
/// when `own` is 1, unless none; else 0x33) with `wait` as the motion's command wait, the reflections step
/// (789030), +0x414 for a command on others, the command's camera again with +0xe14 (788f30), the effect's
/// sound fade (7a00d0).
fn second_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: usize,
    wait: bool,
    own: i32,
    flag: u8,
) {
    let s = slot as u8;
    let rec = b.records.get_mut(slot);
    for i in 0..3 {
        let v = rec.u8_at(0x509 + i);
        rec.set_u8(0x4fc + i, v);
    }
    let second = rec.u8_at(0xe01);
    rec.set_u8(0x405, flag);
    let motion = if own == 1 { (second != 0xff).then_some(second) } else { Some(0x33) };
    if let Some(m) = motion {
        super::bodies::request_motion(scripts, b, globals, s, i32::from(m), true, u8::from(wait), 1);
    }
    reflections(scripts, b, globals, slot);
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x413) == 0 {
        rec.set_u8(0x414, 1);
    }
    if rec.u8_at(0xe14) != 0 {
        effect_camera(scripts, b, globals, slot);
    }
    let sound = b.records.get(slot).u16_at(0xf76);
    super::sounds::reg_fade(b, u32::from(sound), 0x14);
}

/// 788f30: with a program, the command's camera with its second entries (+0xe06 / +0xe0a; +0xdfe its result);
/// then the battle waits on the effect (787740).
fn effect_camera(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    if has_program(b, slot) {
        let rec = b.records.get(slot);
        let (id, e06, e0a) = (rec.u16_at(r::COMMAND_ID), rec.u16_at(0xe06), rec.u16_at(0xe0a));
        super::natives::visibility_refresh(b);
        let asked = super::camera::request_magic_camera(
            scripts,
            b,
            globals,
            0,
            slot as u8,
            u32::from(id),
            u32::from(e06),
            u32::from(e0a),
        );
        // (0 the battle's own script's camera, 1 the monster's, 2 the effect's: MsEffectFree ends that one.)
        let from = asked.map_or(0xff, |t| match t {
            super::scripts::Target::BattleScript(_) => 0,
            super::scripts::Target::Monster(_) => 1,
            super::scripts::Target::Magic => 2,
        });
        b.records.get_mut(slot).set_u8(0xdfe, from);
    }
    b.effect_wait = true;
}

/// 789030: until the motion level is up (+0xe0d), once the command's motion lets it (+0x432 clear or +0x429
/// set): with no reflected targets (the current target entry's +0x14) the level goes up and, without +0xe14, the
/// command's camera comes (788f30); with some, the first pass reflects them (+5 of the command 1), the second
/// waits until none of them has a reflection effect (+0xea4) left (+5 2), then the level goes up the same way.
fn reflections(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2], slot: usize) {
    let rec = b.records.get(slot);
    if rec.u8_at(0xe0d) != 0 {
        return;
    }
    if rec.u8_at(0x432) != 0 && rec.u8_at(0x429) == 0 {
        return;
    }
    let command = super::commands::chr_command(b, slot as u8);
    let i = usize::from(command[2]) * 0x10 + 0x14;
    let reflected = command.get(i..i + 4).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let level_up = |scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]| {
        b.records.get_mut(slot).set_u8(0xe0d, 1);
        if b.records.get(slot).u8_at(0xe14) == 0 {
            effect_camera(scripts, b, globals, slot);
        }
    };
    if reflected == 0 {
        level_up(scripts, b, globals);
        return;
    }
    match command[5] {
        0 => {
            // Each reflected target: its head target let go (7b1f10), the reflection's overdrive modes
            // (MsLimitTypeStatusCheck(…, 0, 2)), its reflection look (MsStatusEffectReflect) and sound 0x3b
            // (MsRegSEplay2).
            for t in (0..r::FULL_SLOTS).filter(|&t| reflected >> t & 1 != 0) {
                head_target_reset(b, t);
                super::overdrive::on_status(b, &mut globals[0], slot, t, 0, 2);
                super::display::reflect(b, t as u8);
                super::sounds::reg_play_on(b, t as u8, 0x3b);
            }
            super::commands::set_chr_command_byte(b, slot as u8, 5, 1);
        }
        1 => {
            let left = (0..r::FULL_SLOTS)
                .filter(|&t| reflected >> t & 1 != 0 && b.records.get(t).u32_at(0xea4) != 0)
                .count();
            if left == 0 {
                super::commands::set_chr_command_byte(b, slot as u8, 5, 2);
                level_up(scripts, b, globals);
            }
        }
        _ => {}
    }
}
