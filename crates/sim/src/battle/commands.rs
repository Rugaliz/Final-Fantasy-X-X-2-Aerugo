//! Commands: the choice for the combatant at the head of the input cue (792a90), the command cue it fills
//! (MsSetBtlCommand), the action scripts every turn runs (MsActionRequest), the command run (MsBtlReadManage)
//! and the turn's end (MsDeleteInputCue: the next wait is the command's rank × the record's turn ticks).
//!
//! A command record is 0x48 bytes: +0 the slot, +1 the cue kind (0 or 1), +3 set (an action script filled it),
//! +4 the run state, +8 the command ids (u16), +0x10 + 0x10·n the targets of the n-th id.

use super::Battle;
use super::places;
use super::records::{self as r, Fields};
use super::scripts::{self, BattleScripts, Target};

pub const COMMAND_SIZE: usize = 0x48;
pub type CommandRecord = [u8; COMMAND_SIZE];

mod command {
    pub const SLOT: usize = 0;
    pub const KIND: usize = 1;
    /// Which of its commands runs (of SET).
    pub const INDEX: usize = 2;
    pub const SET: usize = 3;
    pub const STATE: usize = 4;
}

/// The command cue's size (DAT 112ac70, bde1 records).
const COMMAND_CUE_SIZE: usize = 0x3e;

/// The battle's command state.
#[derive(Debug, Clone)]
pub struct Commands {
    /// The command cue (DAT 112ac70).
    pub cue: Vec<CommandRecord>,
    /// The record the action scripts fill (DAT 1136a78).
    pub from_scripts: CommandRecord,
    /// A character waits for the player's command (the menu, 89bb10).
    pub awaiting_input: Option<u8>,
    /// The kind of the action request running (DAT 1136a68: 0 a command, 1 a counter, 2 others; none
    /// outside one): the scripts' command natives only fill the record while it is set.
    pub action_kind: Option<u8>,
    /// What 7928d0 last found: 0 the battle goes on, 1 the party is gone, 3 none of it on the field, 4 / 2 the
    /// monsters are gone.
    pub outcome: u8,
    /// The overdrive input window open (the slot, the technique's input kind, its +0x58), and the result the
    /// host gave (7b0470: the count, the gained and base values of the timed bonus).
    pub overdrive_window: Option<(u8, u8)>,
    pub overdrive_result: Option<(i32, f32, f32)>,
    /// The overdrive input window's own state while it is open (the battle menu's).
    pub limit_window: Option<super::limit_windows::Window>,
    /// Wakka's reel window (magic_0565's calls) and the reels' result waiting for the battle's next frame
    /// (MsSetReelResult: the slot, the stopped symbols, the time left and the total).
    pub reel_window: Option<super::limit_windows::ReelWindow>,
    pub reel_result: Option<(u8, [[u8; 3]; 4], f32, f32)>,
    /// The command whose effect plays (MsMagicEffectEnd waits for it).
    pub effect: Option<CommandRecord>,
    /// The effect the command plays (DAT c8ec, MsEffectRead), whether an effect program's own overdrive window
    /// has been stood in for, and the window's screen fade (DAT ca07).
    pub effect_id: u32,
    pub program_window: bool,
    pub window_fade: u8,
    /// What 7ac9c0 asked of the command record the scripts fill: a counter is inserted even when its attacker
    /// is not a counter's (DAT 1136a6c) and the inserted command's priority (DAT 1136a70; 0 unless asked).
    pub insert_always: bool,
    pub insert_priority: u8,
    /// Copycat failed for the command running (MsBtlReadManage's local_18: nothing to copy, or its items gone).
    pub copy_failed: bool,
    /// The head command held before MsInsertCommandCue (its cue state +1): 2 while targets still wait (792880 of
    /// the targets it asked for, DAT c8c8), 3 while a cover's moves run (7af8a0), 6 while the payment's motion
    /// runs (7afa60); with those targets.
    pub held: Option<(u8, u32)>,
}

impl Default for Commands {
    fn default() -> Self {
        Commands {
            cue: Vec::new(),
            from_scripts: [0; COMMAND_SIZE],
            awaiting_input: None,
            action_kind: None,
            outcome: 0,
            overdrive_window: None,
            overdrive_result: None,
            limit_window: None,
            reel_window: None,
            reel_result: None,
            copy_failed: false,
            held: None,
            insert_always: false,
            insert_priority: 0,
            effect: None,
            effect_id: 0,
            program_window: false,
            window_fade: 0,
        }
    }
}

/// Turn-entry numbers the action scripts run (MsActionRequest's third argument).
pub mod action {
    /// The command itself (a counter runs entry 3).
    pub const COMMAND: usize = 0;
    pub const TURN_START: usize = 1;
    pub const COUNTER: usize = 3;
    pub const TURN_END: usize = 6;
    /// Fallen (78c740).
    pub const FALLEN: usize = 4;
    /// Poison bit (MsPoisonProcess).
    pub const POISONED: usize = 8;
    /// An aeon's turn start.
    pub const AEON_TURN_START: usize = 0xc;
}

/// What the record steps leave for the scripts, in the order it came: the original asks for each at once, from inside
/// the hit; here they run as soon as the step that landed it is over ([`run_reactions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// MsActionRequest: a record's action entry, by whom, and the request's kind (0 a command, 1 a counter).
    Action { slot: u8, by: u8, entry: usize, kind: u8 },
    /// The record's turn ends at its command's last hit (78d980's MsDeleteInputCue, marking poison): after the counters of
    /// those it hit, which cut in behind its input and command while these are still in the cues.
    TurnEnd { slot: u8 },
}

/// The reactions the record steps left (MsSetDamage's, 78c740's falls, the turns' ends), in order; what one of them
/// brings comes before the rest.
pub fn run_reactions(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    super::moves::run_motion_requests(scripts, b, globals);
    while !b.reactions.is_empty() {
        let mut rest = std::mem::take(&mut b.reactions);
        match rest.remove(0) {
            Reaction::Action { slot, by, entry, kind } => {
                action_request(scripts, b, globals, slot, by, entry, false, Some(kind));
                request_tail(b, &mut globals[0], slot, by, kind);
            }
            Reaction::TurnEnd { slot } => {
                let at = usize::from(b.records.get(usize::from(slot)).u8_at(r::INPUT_INDEX));
                delete_input(b, Some(&mut globals[0]), slot, at, true, false);
            }
        }
        b.reactions.append(&mut rest);
    }
}

/// MsActionRequest's end for a request with no record to copy into: what the scripts filled joins the cue (kind
/// 0, 792d60) or, for a counter (kind 1), cuts in after its attacker (MsInsertBtlCommand with the priority the
/// scripts gave) when there is none, the scripts asked for it, or the attacker's own command is not a counter
/// and the record has no counter queued (MsCheckCommandCue).
fn request_tail(b: &mut Battle, save: &mut [u8], slot: u8, by: u8, kind: u8) {
    let filled = b.commands.from_scripts;
    if filled[command::SET] == 0 || kind > 1 {
        return;
    }
    if kind == 0 {
        queue_command(b, save, &filled, 0, 0);
        return;
    }
    let free = by == 0xff
        || b.commands.insert_always
        || (b.records.get(usize::from(by)).u8_at(r::CUE_KIND) == 0
            && !b.commands.cue.iter().any(|c| c[command::SLOT] == slot && c[command::KIND] == 1));
    if free {
        let priority = b.commands.insert_priority;
        super::party::insert_battle_command(b, save, &filled, priority, 1, by);
    }
}

/// The battle event entry each turn starts with (797bc0 space 0).
const TURN_EVENT: usize = 0x3e;

/// 7928d0: whether the battle goes on.
pub fn outcome(b: &Battle) -> u8 {
    let own = own_outcome(b);
    if b.globals.end_result != 0 { b.globals.end_result } else { own }
}

fn own_outcome(b: &Battle) -> u8 {
    let (mut standing, mut on_field) = (0, 0);
    for &slot in &b.front_line {
        if slot == 0xff {
            continue;
        }
        let rec = b.records.get(usize::from(slot));
        if rec.u8_at(r::COUNTS) != 0
            && rec.u8_at(r::COUNTS + 1) != 0
            && rec.i32_at(r::HP) > 0
            && rec.u8_at(r::DEATH_STATE) == 0
            && rec.u8_at(r::FALLING) == 0
        {
            standing += 1;
            if rec.u8_at(r::ACTIVE) != 0 {
                on_field += 1;
            }
        }
    }
    if standing == 0 {
        return 1;
    }
    if on_field == 0 {
        return 3;
    }
    let mut all_falling = true;
    for i in 0..r::MONSTERS {
        let rec = b.records.monster(i);
        if rec.u8_at(r::ACTIVE) != 0 && rec.u8_at(r::COUNTS) != 0 && rec.u8_at(r::DEATH_STATE) == 0 {
            all_falling &= rec.u8_at(r::FALLING) != 0;
        }
    }
    if all_falling {
        // Won once a monster has fallen, else they all left.
        if b.globals.monsters_fallen != 0 { 2 } else { 4 }
    } else {
        0
    }
}

/// MsActionRequest: run a combatant's action entry at once (a character's from the battle's script, space
/// slot + 0x29; an aeon with `aeon_space` from 0x25–0x28; a monster's from its own script, space 0x3d). Returns
/// whether a script ran it. What the scripts put in the command record is handled by the caller.
#[allow(clippy::too_many_arguments)]
pub fn action_request(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    by: u8,
    entry: usize,
    aeon_space: bool,
    kind: Option<u8>,
) -> bool {
    if by != 0xff {
        b.records.get_mut(usize::from(slot)).set_u8(r::LAST_ATTACKER, by);
    }
    // 7acb00: the command record starts over for this slot while the request runs.
    b.commands.action_kind = kind;
    if kind.is_some() {
        b.commands.from_scripts = [0; COMMAND_SIZE];
        b.commands.from_scripts[command::SLOT] = slot;
        b.commands.insert_priority = 0;
        b.commands.insert_always = false;
    }
    let worker = if r::is_monster_slot(usize::from(slot)) {
        let t = Target::Monster(usize::from(slot));
        scripts::request_exe(scripts, b, t, 0x3d, &[(t, 0x3d, entry)])
    } else {
        let aeon = match (aeon_space, slot) {
            (true, 0xe..=0x11) => Some(usize::from(slot) + 0x17),
            _ => None,
        };
        match aeon {
            None => {
                let space = usize::from(slot) + 0x29;
                scripts::request_exe(
                    scripts,
                    b,
                    Target::BattleScript(1),
                    space,
                    &[(Target::BattleScript(1), space, entry)],
                )
            }
            Some(space) => scripts::request_exe(
                scripts,
                b,
                Target::BattleScript(0),
                space,
                &[(Target::BattleScript(1), space, entry), (Target::BattleScript(0), space, entry)],
            ),
        }
    };
    let ran = match worker {
        Some(w) => {
            scripts::run_until_done(scripts, b, globals, w);
            true
        }
        None => false,
    };
    // MsActionRequest's end: the entries below 9 also run the record's motion entry (7a07b0).
    if entry < 9 {
        super::effects::motion_entry(scripts, b, globals, slot, entry);
    }
    b.commands.action_kind = None;
    ran
}

/// MsSetBtlCommand: a command joins the command cue.
fn set_command(b: &mut Battle, save: &mut [u8], slot: u8, record: &CommandRecord, kind: u8) -> bool {
    if b.commands.cue.len() >= COMMAND_CUE_SIZE {
        return false;
    }
    let rec = b.records.get_mut(usize::from(slot));
    let n = rec.u8_at(r::IN_COMMAND_CUE).wrapping_add(1);
    rec.set_u8(r::IN_COMMAND_CUE, n);
    let mut c = *record;
    c[command::SLOT] = slot;
    c[command::KIND] = kind;
    c[2] = 0;
    c[command::STATE] = 0;
    c[5] = 0;
    c[6] = 0;
    c[7] = 0;
    b.commands.cue.push(c);
    // MsUseItem: the command's items leave the inventory now.
    super::inventory::use_items(b, save, slot, record, -1);
    true
}

/// 7b0a30: a command put into the cue right after `after`'s current one (else before the first not started),
/// with a priority (`priority` & 0xf0) after those of a priority not above it: +1 `kind`, +4 `state`, +6
/// `after_kind` (what its end does), +7 `priority`; its items leave the inventory (MsUseItem).
#[allow(clippy::too_many_arguments)]
pub fn insert_command(
    b: &mut Battle,
    save: &mut [u8],
    slot: u8,
    record: &CommandRecord,
    after_kind: u8,
    priority: u8,
    kind: u8,
    state: u8,
    after: u8,
) -> bool {
    let n = b.commands.cue.len();
    if n > 0x3d {
        return false;
    }
    let mut at = None;
    if usize::from(after) < r::FULL_SLOTS {
        let current = b.records.get(usize::from(after)).u8_at(r::COMMAND_INDEX);
        if current != 0xff
            && b.commands.cue.get(usize::from(current)).is_some_and(|c| c[command::SLOT] == after)
        {
            at = Some(usize::from(current) + 1);
        }
    }
    let mut at =
        at.unwrap_or_else(|| b.commands.cue.iter().position(|c| c[command::STATE] == 0).unwrap_or(0));
    if priority & 0xf0 != 0 {
        let mut k = at;
        while k < n {
            let p = b.commands.cue[k][7];
            if p & 0xf0 == 0 || priority < p {
                break;
            }
            k += 1;
        }
        at = k;
    }
    let at = at.min(n);
    let rec = b.records.get_mut(usize::from(slot));
    let c = rec.u8_at(r::IN_COMMAND_CUE).wrapping_add(1);
    rec.set_u8(r::IN_COMMAND_CUE, c);
    let mut c = *record;
    c[command::SLOT] = slot;
    c[command::KIND] = kind;
    c[2] = 0;
    c[command::STATE] = state;
    c[5] = 0;
    c[6] = after_kind;
    c[7] = priority;
    // The entries after it move down: a command index pointing past `at` follows.
    for s in 0..r::FULL_SLOTS {
        let rec = b.records.get_mut(s);
        let i = rec.u8_at(r::COMMAND_INDEX);
        if i != 0xff && usize::from(i) >= at {
            log::trace!(
                "battle: slot {s:#x}'s command index after an insertion is the original's (not moved)"
            );
        }
    }
    b.commands.cue.insert(at, c);
    super::inventory::use_items(b, save, slot, record, -1);
    true
}

/// 792d60: queue a command for its slot (or drop the slot's turn when the cue is full).
pub fn queue_command(b: &mut Battle, save: &mut [u8], record: &CommandRecord, gil: i32, kind: u8) {
    let slot = record[command::SLOT];
    b.globals.paid_gil = gil;
    if usize::from(slot) < r::FULL_SLOTS && kind <= 1 && !set_command(b, save, slot, record, kind) {
        end_turn(b, Some(save), slot, false);
    }
}

/// 792a90: the command choice for the head of the input cue.
pub fn choose(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    // 792a90 does nothing while the command running holds the choice (DAT ca05).
    if b.globals.choice_held {
        return;
    }
    choose_head(scripts, b, globals);
}

/// The battle events natives asked for (703c, 7981e0 from inside the machine): the battle's script runs them
/// on system_01's worker, asked for as the script frame ends.
pub fn pending_events(scripts: &mut BattleScripts, b: &mut Battle) {
    for (space, entry, own) in std::mem::take(&mut b.pending_events) {
        let asked = if own {
            // 7981e0: a late event (space 0x3f) with system_01's motion entries on (7986a0) is asked of
            // system_01's worker with system_01's script after the battle's (the request list, 797b70).
            if space == 0x3f && b.system_motions() {
                let targets =
                    [(Target::BattleScript(1), space, entry), (Target::BattleScript(0), space, entry)];
                scripts::request_exe(scripts, b, Target::BattleScript(0), space, &targets)
            } else {
                let targets = [(Target::BattleScript(1), space, entry)];
                scripts::request_exe(scripts, b, Target::BattleScript(1), space, &targets)
            }
        } else {
            // (The target help's own event, 0x84, shows nobody again.)
            if entry != 0x84 {
                super::natives::visibility_refresh(b);
            }
            scripts::request(scripts, b, space, None, entry)
        };
        if asked.is_none() {
            log::trace!("battle event {space:#x}/{entry:#x}: no script has it");
            if own {
                b.globals.event_running = 0;
            }
        }
    }
}

/// 792a90's choice for the head of the input cue.
fn choose_head(scripts: &mut BattleScripts, b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    loop {
        let Some(&head) = b.turns.input_cue.first() else { return };
        if head.started {
            return;
        }
        let slot = head.slot;
        // 7af770: with regeneration due, the head waits (792a90): 2 while the command cue has entries (DAT bde1), 1
        // while hit numbers of mode 1 show (DAT c9d3).
        match super::turn_status::regen_pending(b, usize::from(slot)) {
            2 if !b.commands.cue.is_empty() => return,
            1 if b.numbers.of_hits() => return,
            _ => {}
        }
        let mut random = std::mem::take(&mut b.random);
        super::turn_status::before_action(b, usize::from(slot), &mut random, &mut globals[0]);
        b.random = random;
        run_reactions(scripts, b, globals);
        b.commands.outcome = outcome(b);
        if b.records.get(usize::from(slot)).u8_at(r::DEATH_STATE) != 0 || b.commands.outcome != 0 {
            end_turn(b, Some(&mut globals[0]), slot, false);
            run_reactions(scripts, b, globals);
            continue;
        }
        b.menu.first_item = 0;
        b.globals.paid_gil = 0;
        b.globals.voice_id = 0;
        b.globals.chosen = slot;
        if scripts::request(scripts, b, 0, Some(usize::from(slot)), TURN_EVENT).is_none() {
            log::trace!("battle: no script has the turn event for slot {slot:#x}");
        }
        if b.records.get(usize::from(slot)).u8_at(r::TURN_STARTED) == 0 {
            b.records.get_mut(usize::from(slot)).set_u8(r::TURN_STARTED, 1);
            action_request(scripts, b, globals, slot, 0xff, action::TURN_START, false, Some(2));
            if is_aeon(b, slot) {
                action_request(scripts, b, globals, slot, 0xff, action::AEON_TURN_START, true, Some(2));
            }
        }
        if b.globals.event_running != 0 {
            return;
        }
        b.turns.input_cue[0].started = true;
        let rec = b.records.get_mut(usize::from(slot));
        rec.set_u8(r::INPUT_INDEX, 0);
        rec.set_u8(r::TURN_STARTED, 0);
        let mut record: CommandRecord = [0; COMMAND_SIZE];
        record[command::SLOT] = slot;
        let kind = head.kind;
        if auto_command(b, &mut globals[0], slot, kind) {
            return;
        }
        let rec = b.records.get(usize::from(slot));
        let (status, counter) = (rec.u16_at(r::STATUS), rec.u8_at(r::STATUS_COUNTERS));
        let empty = |b: &mut Battle, save: &mut [u8]| {
            // An empty command the record's scripts fill (792d60), +0x716 cleared.
            queue_command(b, save, &record, 0, kind);
            b.records.get_mut(usize::from(slot)).set_u8(r::AUTO_COMMAND_DONE, 0);
        };
        if counter != 0 {
            supercharge(b, slot);
            empty(b, &mut globals[0]);
            return;
        }
        if status & 0x400 != 0 {
            if command_info(b, &mut globals[0], slot, kind) != 0 {
                return;
            }
        } else if status & 0x300 != 0 {
            let side = if status & 0x200 != 0 { 0 } else { 1 };
            supercharge(b, slot);
            berserk_command(b, &mut globals[0], slot, kind, side);
            b.records.get_mut(usize::from(slot)).set_u8(r::AUTO_COMMAND_DONE, 0);
            return;
        }
        // 792120: the record's own scripts choose (+0xdf3, a formation monster), or slot 0xe now and then (a
        // draw of stream 0x11 below the save's counter / 4); unless DAT a8fa, else the menu (89bb10).
        if scripts_choose(b, &globals[0], slot) && !b.globals.script_switches[3] {
            empty(b, &mut globals[0]);
        } else {
            b.commands.awaiting_input = Some(slot);
            supercharge(b, slot);
        }
        return;
    }
}

/// MsCheatPlayerPowerup (784720: the remaster's Supercharge, at the turn's start before the command): a party
/// member (+0x591 0x11, status bit 0 clear) gets its HP and MP back to their maximums (each shown as a heal,
/// mode 0x81), its overdrive full (+0x5bc = +0x5bd), its weak state again (78d7f0), and damage motion 2 when it
/// may play one.
fn supercharge(b: &mut Battle, slot: u8) {
    if !b.globals.supercharge {
        return;
    }
    let s = usize::from(slot);
    let rec = b.records.get(s);
    if rec.u8_at(r::STATUS) & 1 != 0 || rec.u8_at(r::PARTY_FLAGS) != 0x11 {
        return;
    }
    let mp_gain = rec.i32_at(r::MAX_MP) - rec.i32_at(r::MP);
    let hp_gain = rec.i32_at(r::MAX_HP) - rec.i32_at(r::HP);
    if hp_gain > 0 {
        let rec = b.records.get_mut(s);
        let hp = rec.i32_at(r::HP) + hp_gain;
        rec.set_u32(r::HP, hp as u32);
        super::numbers::register(b, s, super::numbers::Of::Hp, -hp_gain, -mp_gain, 3, 0x81);
        let rec = b.records.get_mut(s);
        if rec.u32_at(r::MAX_HP) < rec.u32_at(r::HP) {
            let max = rec.u32_at(r::MAX_HP);
            rec.set_u32(r::HP, max);
        }
    }
    if mp_gain > 0 {
        let rec = b.records.get_mut(s);
        let mp = rec.i32_at(r::MP) + mp_gain;
        rec.set_u32(r::MP, mp as u32);
        super::numbers::register(b, s, super::numbers::Of::Mp, -mp_gain, -hp_gain, 3, 0x81);
        let rec = b.records.get_mut(s);
        if rec.u32_at(r::MAX_MP) < rec.u32_at(r::MP) {
            let max = rec.u32_at(r::MAX_MP);
            rec.set_u32(r::MP, max);
        }
    }
    let special = b.special();
    let rec = b.records.get_mut(s);
    let full = rec.u8_at(r::OVERDRIVE_MAX);
    rec.set_u8(r::OVERDRIVE, full);
    super::setup::weak_state(rec, special);
    if super::moves::check_set_motion(b.records.get(s), 2) {
        super::moves::queue_damage_motion(b, s, 2, 1);
    }
}

/// 799cd0: a record under auto-command (status word 2 bit 14, +0x716 clear) counts its wait down (+0x5c8); at
/// 0 it queues command 0x3120 on itself. Whether it did.
fn auto_command(b: &mut Battle, save: &mut [u8], slot: u8, kind: u8) -> bool {
    let rec = b.records.get_mut(usize::from(slot));
    if rec.u16_at(r::STATUS2) & 0x4000 == 0 || rec.u8_at(r::AUTO_COMMAND_DONE) != 0 {
        return false;
    }
    let wait = rec.u8_at(0x5c8);
    if wait != 0 {
        rec.set_u8(0x5c8, wait - 1);
    }
    if rec.u8_at(0x5c8) != 0 {
        return false;
    }
    let mut record: CommandRecord = [0; COMMAND_SIZE];
    record[command::SLOT] = slot;
    record[command::SET] = 1;
    record.set_u32(8, 0x00ff_3120);
    record.set_u32(0x10, 1 << (slot & 0x1f));
    queue_command(b, save, &record, 0, kind);
    true
}

/// The command a status picked (MsGetComInfo, MsSetBerserkCommand): the record's +0x6c6 on `targets`, queued
/// (792d60); none (0xff, no targets) without a command or targets. −1, or −2 for none.
fn status_command(b: &mut Battle, save: &mut [u8], slot: u8, kind: u8, id: u16, targets: u32) -> i32 {
    let (id, targets, ret) = if id == 0 || (targets as i32) < 1 { (0xff, 0, -2) } else { (id, targets, -1) };
    let mut record: CommandRecord = [0; COMMAND_SIZE];
    record[command::SLOT] = slot;
    record[command::SET] = 1;
    record.set_u16(8, id);
    record.set_u16(10, 0xff);
    record.set_u32(0x10, targets);
    queue_command(b, save, &record, 0, kind);
    ret
}

/// MsGetComInfo (799d50): under status bit 10 the record acts on the one it is bound to (+0x5c4) with its
/// command (+0x6c6): when that one is gone (off the field, fallen or falling) the status ends (0); with +0x5cb
/// nothing (0); else the targets it can reach on that one's side that include it, cut by the command's target
/// kind (one: that one; a group: those of its group; all), queued.
fn command_info(b: &mut Battle, save: &mut [u8], slot: u8, kind: u8) -> i32 {
    let rec = b.records.get(usize::from(slot));
    let bound = rec.u8_at(0x5c4);
    let id = rec.u16_at(0x6c6);
    let t = b.records.get(usize::from(bound));
    if t.u8_at(r::ACTIVE) == 0 || t.u8_at(r::DEATH_STATE) != 0 || t.u8_at(r::FALLING) != 0 {
        let rec = b.records.get_mut(usize::from(slot));
        let v = rec.u16_at(r::STATUS) & 0xfbff;
        rec.set_u16(r::STATUS, v);
        return 0;
    }
    if rec.u8_at(0x5cb) != 0 {
        return 0;
    }
    let Some(cmd) = super::party::any_command(b, u32::from(id)) else {
        return status_command(b, save, slot, kind, id, 0);
    };
    let side = -0xe - i32::from(r::is_monster_slot(usize::from(bound)));
    let reach = super::hits::reachable(b, usize::from(slot), side, &cmd, u32::from(id));
    let bit = 1u32 << (bound & 0x1f);
    let targets = if reach & bit == 0 {
        0
    } else {
        match cmd.u16_at(0x1a) >> 2 & 3 {
            1 => {
                let g = super::party::chr_group(b, usize::from(bound));
                (0..r::FULL_SLOTS)
                    .filter(|&s| reach >> s & 1 != 0 && super::party::chr_group(b, s) == g)
                    .fold(0, |m, s| m | 1 << s)
            }
            2 => reach,
            _ => bit,
        }
    };
    status_command(b, save, slot, kind, id, targets)
}

/// MsSetBerserkCommand (799ac0): the record's command (+0x6c6) on new targets of `side` (7996d0: 0 the other
/// side, 1 its own), queued.
fn berserk_command(b: &mut Battle, save: &mut [u8], slot: u8, kind: u8, side: u8) {
    let id = b.records.get(usize::from(slot)).u16_at(0x6c6);
    let mut random = std::mem::take(&mut b.random);
    let targets = super::party::retarget(b, slot, u32::from(id), Some(side != 0), &mut random);
    b.random = random;
    status_command(b, save, slot, kind, id, targets);
}

/// 792120: whether the record's own scripts choose its command (+0xdf3), slot 0xe also when a draw of stream
/// 0x11 falls below a quarter of the save's battle counter (7b2b20).
fn scripts_choose(b: &mut Battle, save: &[u8], slot: u8) -> bool {
    let own = b.records.get(usize::from(slot)).u8_at(r::FORMATION_MONSTER) != 0;
    if slot == 0xe {
        let roll = (b.random.next(0x11) & 0xff) as i32;
        let counter = save.u32_at(crate::items::offset::BATTLE_COUNTER) as i32;
        if roll < (counter + (counter >> 31 & 3)) >> 2 {
            return true;
        }
    }
    own
}

fn is_aeon(b: &Battle, slot: u8) -> bool {
    b.records.get(usize::from(slot)).u8_at(r::ROM_FLAGS) >> 2 & 1 != 0
}

/// The player's command for the character waiting (what the menu returns): `command` with `targets`.
pub fn player_command(b: &mut Battle, save: &mut [u8], command: [u16; 2], targets: u32, gil: i32) {
    let Some(slot) = b.commands.awaiting_input.take() else { return };
    super::menu::close(b);
    let mut record: CommandRecord = [0; COMMAND_SIZE];
    record[command::SLOT] = slot;
    record.set_u16(8, command[0]);
    record.set_u16(10, command[1]);
    record.set_u32(0x10, targets);
    // One command in the record.
    record[command::SET] = 1;
    let kind = b.turns.input_cue.first().map_or(0, |e| e.kind);
    queue_command(b, save, &record, gil, kind);
}

/// The player's command as the menu made it (its record, and the gil it pays): queued as a turn's.
pub fn menu_command(b: &mut Battle, save: &mut [u8], record: &CommandRecord, gil: i32) {
    b.commands.awaiting_input = None;
    queue_command(b, save, record, gil, 0);
}

/// MsBtlReadManage, then MsMagicEffectEnd: the head command runs its action scripts, is paid for, targets and
/// calculated, its own effect applied; an overdrive's input window holds it there (7afc90) until the host
/// gives the result (7b0470, MsMenuLimitSet); then its hits land and its turn ends.
pub fn run(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    percents: &[[u8; 4]],
) {
    // MsBtlReadManage: nothing while the head command runs (MsMagicEffectEnd's, earlier in the frame).
    if b.commands.effect.is_some() || b.numbers.awaited() || b.notices.any() {
        return;
    }
    if let Some((state, asked)) = b.commands.held {
        let Some(record) = b.commands.cue.first().copied() else { return };
        let slot = record[command::SLOT];
        let s = usize::from(slot);
        let release = match state {
            2 => targets_waiting(b, asked) == 0,
            3 => places::threat_moves_done(b),
            _ => b.records.get(s).u8_at(0x432) == 0,
        };
        if !release {
            return;
        }
        // The command goes on (state 1, +0xdf0 3): after a cover the moves are over (DAT c9fb 2) and the
        // record's targets are the entry's; after the payment +0x6e0 is cleared.
        b.commands.held = None;
        let index = usize::from(record[2]);
        match state {
            3 => {
                b.globals.threat = 2;
                b.records.get_mut(s).set_u32(r::TARGETS, record.u32_at(0x10 + index * 0x10));
            }
            6 => b.records.get_mut(s).set_u8(0x6e0, 0),
            _ => {}
        }
        b.records.get_mut(s).set_u8(r::COMMAND_RUNNING, 3);
        if let Some(tables) = b.tables.clone() {
            insert_command_cue(scripts, b, globals, random, &tables, &record, index);
        }
        b.commands.effect = Some(record);
        return;
    }
    let Some(head) = b.commands.cue.first().copied() else { return };
    let slot = head[command::SLOT];
    let rec = b.records.get(usize::from(slot));
    if rec.u8_at(r::APPEARING) != 0 || rec.u8_at(r::COMMAND_HELD) != 0 {
        return;
    }
    let mut head = head;
    // MsBtlReadManage's Mix states: 4 once the record is free (+0x508, +0x436) its motion and the Mix event
    // (0x46), then 5 the mix itself (7b0520).
    if head[command::STATE] == 4 {
        let rec = b.records.get_mut(usize::from(slot));
        if rec.u8_at(0x508) != 0 || rec.u8_at(0x436) != 0 {
            return;
        }
        rec.set_u32(r::TARGETS, 0);
        rec.set_u8(0x435, 1);
        super::bodies::request_motion(scripts, b, globals, slot, 0x1d, true, 0, 1);
        if scripts::request(scripts, b, 0, Some(usize::from(slot)), 0x46).is_none() {
            log::trace!("battle: no script has the Mix event (0x46) for slot {slot:#x}");
        }
        head[command::STATE] = 5;
        b.commands.cue[0] = head;
    }
    if head[command::STATE] == 5 {
        let waits = super::party::mix(b, &mut globals[0], slot, &mut head, random);
        b.commands.cue[0] = head;
        if waits {
            return;
        }
    } else if super::party::mix_begins(b, slot, &mut head) {
        b.commands.cue[0] = head;
        return;
    }
    // 791170: Lulu waits while +0x4b6 is set.
    if slot == 5 && b.records.get(5).u8_at(0x4b6) != 0 {
        return;
    }
    // MsSetChrMimic: Copycat.
    let mimic_failed = super::party::copycat(b, &mut globals[0], slot, &mut head, random);
    b.commands.copy_failed = mimic_failed;
    b.commands.cue[0] = head;
    b.commands.from_scripts = [0; COMMAND_SIZE];
    b.globals.actor = slot;
    b.globals.chosen = slot;
    b.globals.last_read = slot;
    // MsBtlReadManage: an end camera put off until the cue emptied is asked for now (797bc0(0, slot, 0x1c)).
    if b.globals.end_camera_deferred {
        super::natives::visibility_refresh(b);
        if scripts::request(scripts, b, 0, Some(usize::from(slot)), END_CAMERA).is_none() {
            log::trace!("battle: no script has the end camera event for slot {slot:#x}");
        }
        b.globals.end_camera_deferred = false;
    }
    // MsBtlReadManage: the head is the record's command now; its turn ends at its hits (+0xde9); +0xdf1 the
    // cue kind (1 a counter).
    let rec = b.records.get_mut(usize::from(slot));
    rec.set_u8(r::COMMAND_INDEX, 0);
    rec.set_u8(r::TURN_ENDS_AT_HITS, 1);
    b.globals.between_commands = false;
    let rec = b.records.get_mut(usize::from(slot));
    rec.set_u8(r::CUE_KIND, head[command::KIND]);
    rec.set_u8(r::COMMAND_RUNNING, 2);
    // The command's end owes its camera event (DAT c023).
    b.globals.camera_end_owed = true;
    super::effects::head_target_reset(b, usize::from(slot));
    super::turns::current_input(b, slot);
    // 793ef0: every record's motion signals clear.
    for t in 0..r::FULL_SLOTS {
        b.records.get_mut(t).set_u32(r::MOTION_SIGNALS, 0);
    }
    let mut record = head;
    // A record with +0x608 runs no script and has no targets.
    let able = b.records.get(usize::from(slot)).u8_at(r::STATUS_COUNTERS) == 0;
    if able {
        // (The scripts' natives draw from the battle's streams, which `random` holds here.)
        std::mem::swap(&mut b.random, random);
        ask_scripts(scripts, b, globals, &head);
        std::mem::swap(&mut b.random, random);
        let filled = b.commands.from_scripts;
        if filled[command::SET] != 0 {
            // MsActionRequest's copy: what the scripts chose replaces the queued command.
            let keep_state = record[command::STATE];
            record = filled;
            record[command::STATE] = keep_state;
            b.commands.cue[0] = record;
        }
    }
    let index = if able { usize::from(record[2]) } else { 0 };
    let mut targets = if able { record.u32_at(0x10 + index * 0x10) } else { 0 };
    if able {
        b.globals.command_targets = targets;
    }
    // A command of priority 0x30 whose record can no longer act has no targets.
    if record[7] == 0x30
        && !super::script_calls::auto_command_status(b.records.get(usize::from(slot)), true, true, true)
    {
        record.set_u32(0x10 + index * 0x10, 0);
        targets = 0;
    }
    // MsBtlReadManage: what the command's end does comes with it (+6).
    b.records.get_mut(usize::from(slot)).set_u8(r::AFTER_COMMAND, record[6]);
    // Whether the command happened (MsBtlReadManage's local_10): paid, its targets kept, and after the
    // calculation either no targets were asked for or some remain.
    let mut happened = false;
    let mut out_of_reach = 0;
    let mut hold = None;
    let mut held_targets = 0;
    if let Some(tables) = b.tables.clone()
        && !mimic_failed
        && record[command::SET] != 0
        && super::hits::can_pay(&tables, b, &record, index)
    {
        b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, targets);
        // MsActionTarget(targets, slot, 2, 1): each target takes the record as its last attacker and, with no
        // counter of its own queued (MsCheckCommandCue 1), runs its action entry 2 as a counter request
        // (MsActionRequest with its tail).
        for t in (0..r::FULL_SLOTS).filter(|&t| targets >> t & 1 != 0) {
            b.records.get_mut(t).set_u8(r::LAST_ATTACKER, slot);
            let t8 = t as u8;
            if b.commands.cue.iter().any(|c| c[command::SLOT] == t8 && c[command::KIND] == 1) {
                continue;
            }
            std::mem::swap(&mut b.random, random);
            action_request(scripts, b, globals, t8, slot, 2, false, Some(1));
            std::mem::swap(&mut b.random, random);
            request_tail(b, &mut globals[0], t8, slot, 1);
        }
        // MsParseCommand; a command with none in reach (or after battle 0x209/0's end struck during the one
        // counted command) gets no calculation (DAT 133d6ec).
        let parsed = super::hits::parse_targets(&tables, b, &mut record, index);
        out_of_reach = parsed.out_of_reach;
        for cover in parsed.covers {
            super::bodies::request_motion(scripts, b, globals, cover, 0x1c, false, 0, 1);
        }
        b.globals.command_dropped = !parsed.goes_on || (b.globals.end_struck && b.globals.end_rule == 1);
        if !b.globals.command_dropped {
            let kept = b.records.get(usize::from(slot)).u32_at(r::TARGETS);
            b.records.get_mut(usize::from(slot)).set_u32(r::OTHER_TARGETS, kept);
            let mut ctx = super::hits::Context {
                tables: &tables,
                random,
                debug: Default::default(),
                guards_on: b.globals.guards_on,
                paid_gil: b.globals.paid_gil,
                percents,
                special: b.special(),
                language_type: b.language_type,
                save: &mut globals[0],
                drained: [0; 3],
                landed: 0,
                target_misses: 0,
            };
            super::hits::calculate(&mut ctx, b, &mut record, index);
            happened = b.records.get(usize::from(slot)).u32_at(r::TARGETS) == 0
                || record.u32_at(0x10 + index * 0x10) != 0;
            if happened {
                b.records.get_mut(usize::from(slot)).set_u8(r::COMMAND_RUNNING, 3);
                // MsPayGIL: the gil paid comes off what is held (when there is that much).
                super::hits::pay_gil(&mut globals[0], b.globals.paid_gil);
                // Targets still in their own motions hold it (state 2); so does a cover (MsThreatProcess, 3).
                if targets_waiting(b, targets) != 0 {
                    b.records.get_mut(usize::from(slot)).set_u8(r::COMMAND_RUNNING, 4);
                    hold = Some(2);
                }
                if b.globals.threat != 0 {
                    places::threat_moves(b);
                    b.records.get_mut(usize::from(slot)).set_u8(r::COMMAND_RUNNING, 4);
                    hold = Some(3);
                }
            }
        }
        held_targets = targets;
    }
    b.globals.end_struck = false;
    if !happened {
        // The cue's entry is the record the calculation kept.
        b.commands.cue[0] = record;
        if not_done(scripts, b, globals, &record, mimic_failed, out_of_reach) {
            return;
        }
    }
    // MsPaymentProcessStart: a record with +0x6e0 has record +0x6d1 play its motion 0x4e and waits (state 6).
    let s = usize::from(slot);
    if b.records.get(s).u8_at(0x6e0) != 0 {
        let payer = b.records.get(s).u8_at(0x6d1);
        super::bodies::request_motion(scripts, b, globals, payer, 0x4e, true, 0, 1);
        b.records.get_mut(s).set_u8(r::COMMAND_RUNNING, 4);
        hold = Some(6);
    }
    // The cue's entry is the record the calculation kept (its targets).
    b.commands.cue[0] = record;
    if let Some(state) = hold {
        b.commands.held = Some((state, held_targets));
        return;
    }
    if happened && let Some(tables) = b.tables.clone() {
        insert_command_cue(scripts, b, globals, random, &tables, &record, index);
    }
    b.commands.effect = Some(record);
}

/// MsBtlReadManage's request of a command still to be chosen: 7b2980's own entries first (Yojimbo's 0x3057 / 0x3123 and
/// the Magus Sisters' 0x3124..0x312b: entries 10, 9 and 0xd on; the paid ones mark +0xdf4), else the command's entry (a
/// counter's 3) when the record names none (+3). One that does is not asked again (+0xdf4 cleared at its first).
fn ask_scripts(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    head: &CommandRecord,
) {
    b.commands.from_scripts = [0; COMMAND_SIZE];
    let (slot, kind) = (head[command::SLOT], head[command::KIND]);
    let s = usize::from(slot);
    let at = 8 + usize::from(head[2]) * 0x10;
    if kind == 0 {
        for id in [head.u16_at(at), head.u16_at(at + 2)] {
            let entry = match (slot, id) {
                (0xe, 0x3057) => {
                    action_request(scripts, b, globals, slot, 0xff, 10, true, Some(2));
                    b.commands.from_scripts = [0; COMMAND_SIZE];
                    return;
                }
                (0xe, 0x3123) => 9,
                (0xf..=0x11, 0x3124..=0x312b) => 0xd + usize::from(id - 0x3124),
                _ => continue,
            };
            b.records.get_mut(s).set_u8(r::CHOSEN_BY_SCRIPT, 1);
            action_request(scripts, b, globals, slot, 0xff, entry, true, Some(0));
            return;
        }
    }
    if head[command::SET] == 0 {
        b.records.get_mut(s).set_u8(r::CHOSEN_BY_SCRIPT, 1);
        let entry = if kind == 0 { action::COMMAND } else { action::COUNTER };
        action_request(scripts, b, globals, slot, 0xff, entry, true, Some(kind));
    } else if head[2] == 0 {
        b.records.get_mut(s).set_u8(r::CHOSEN_BY_SCRIPT, 0);
    }
}

/// MsBtlReadManage's end for a command that does not happen: Copycat with nothing to copy tells so (0x3016); else the
/// items come back (MsUseItem), a Mix that failed tells so and plays motion 0x22 (0x3017), and a command chosen whose
/// targets are all out of reach tells so (0x300e) and, in a turn, is chosen again: the input waits anew, the command
/// goes. Nothing is owed for it. Whether it is chosen again.
fn not_done(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    record: &CommandRecord,
    mimic_failed: bool,
    out_of_reach: u32,
) -> bool {
    let slot = record[command::SLOT];
    let s = usize::from(slot);
    let tell = |b: &mut Battle, text| {
        super::notices::cue(b, super::notices::Notice::About { slot, text }, 0x1b, 0x23);
    };
    let mut again = false;
    if mimic_failed {
        tell(b, 0x3016);
    } else {
        super::inventory::use_items(b, &mut globals[0], slot, record, 1);
        if out_of_reach == 0 || b.records.get(s).u8_at(r::CHOSEN_BY_SCRIPT) != 0 {
            if b.records.get(s).u8_at(0x717) != 0 {
                tell(b, 0x3017);
                super::bodies::request_motion(scripts, b, globals, slot, 0x22, true, 1, 1);
            }
        } else {
            tell(b, 0x300e);
            // 7b2060: its current input is a turn's; 7b2290: not started.
            let at = usize::from(b.records.get(s).u8_at(r::INPUT_INDEX));
            if let Some(e) = b.turns.input_cue.get_mut(at).filter(|e| e.slot == slot && e.turn != 0) {
                e.started = false;
                let rec = b.records.get_mut(s);
                rec.set_u8(r::COMMAND_RUNNING, 0);
                rec.set_u8(r::AUTO_COMMAND_DONE, 1);
                let current = usize::from(rec.u8_at(r::COMMAND_INDEX));
                drop_command(b, s, current);
                again = true;
            }
        }
    }
    let rec = b.records.get_mut(s);
    rec.set_u16(0x6cc, 0);
    rec.set_u8(r::COMMAND_MOTION, 0);
    again
}

/// 792880(targets): how many of the slots are in a motion that holds them (+0x40b and +0x40a).
fn targets_waiting(b: &Battle, targets: u32) -> i32 {
    (0..r::FULL_SLOTS)
        .filter(|&s| targets >> s & 1 != 0)
        .filter(|&s| b.records.get(s).u8_at(0x40b) != 0 && b.records.get(s).u8_at(0x40a) != 0)
        .count() as i32
}

/// MsInsertCommandCue (before the effect plays and its hits land): the record's own copy of the command
/// (+0x72c), how its hits come, then the party's special commands' own effects and the command's motion.
fn insert_command_cue(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    tables: &super::BattleTables,
    record: &CommandRecord,
    index: usize,
) {
    let slot = record[command::SLOT];
    let at = index * 0x10;
    let ids = [record[8 + at], record[9 + at], record[10 + at], record[11 + at]];
    b.records.get_mut(usize::from(slot))[OWN_COMMAND..OWN_COMMAND + COMMAND_SIZE].copy_from_slice(record);
    if let Some((cmd, id)) = super::hits::command_record(tables, &ids) {
        command_start(b, &mut globals[0], slot, &cmd, id, record, index);
        // 785e00: the character knows the command now.
        super::effects::set_knows_command(&mut globals[0], usize::from(slot), id, true);
        overdrive_cost(tables, b, slot, &ids);
        let second = record.u16_at(10 + at);
        super::party::command_effect(b, &mut globals[0], usize::from(slot), id, second, random);
        std::mem::swap(&mut b.random, random);
        command_motion(scripts, b, globals, slot, &cmd, id, second);
        std::mem::swap(&mut b.random, random);
    }
}

/// MsMagicEffectEnd (7911e0, after the turn order in the battle's frame): the command running ends once its
/// effect is over.
pub fn effect_end_step(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
) {
    if b.commands.effect.is_some() {
        effect_end(scripts, b, globals, random);
    }
}

/// MsMagicEffectEnd (7911e0) for the command running. Until its motion is over (+0xdf2) and its effect is in
/// state 0 or 6 (+0xdfb) nothing happens. Then, unless the title holds it or an aeon's return waits, its hits
/// still held land (78d980 on every slot, letting the buffers go, until none is left; the last one ends the turn:
/// MsDeleteInputCue marking poison, entry 6) and, at the record's last command, the poison bites
/// (MsPoisonProcess). From then on (+0xdf0 5) only the command end's check (791690, [`command_done`]) runs each
/// frame; once it passes, its rest ([`finish`]).
fn effect_end(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
) {
    let Some(record) = b.commands.effect else { return };
    let slot = record[command::SLOT];
    let rec = b.records.get(usize::from(slot));
    if rec.u8_at(r::COMMAND_RUNNING) != 5 {
        let state = rec.u8_at(r::EFFECT_STATE);
        if rec.u8_at(r::COMMAND_MOTION) != 0 || (state != 0 && state != 6) {
            return;
        }
        // 791272: while the title (DAT c9d1 of c9d2) is in its first 0x14 frames, a motion is starting (+0x434)
        // and no magic module is loaded (c64cac) or kept for deletion (c64cb0, MagicFile_Cleanup 9da2d0, let go
        // at the frame's end by 9dac60), it waits.
        let title = b.notices.title_left();
        if title >= 1
            && title > b.notices.title_all() - 0x14
            && rec.u8_at(r::MOTION_STARTING) != 0
            && b.magic_file.is_none()
            && !b.magic_kept
        {
            return;
        }
        // An aeon's return (DAT ca14) waits while the front line's first three still fall (+0x436, 792ee0).
        if b.globals.return_wait {
            if b.front_line[..3].iter().any(|&s| s != 0xff && b.records.get(usize::from(s)).u8_at(0x436) != 0)
            {
                return;
            }
            b.globals.return_wait = false;
        }
        // The poisoned record (DAT c9e4) among its own targets (+0xdc0) waits while hit numbers are up (c9d3).
        let own_target =
            b.records.get(usize::from(slot)).u32_at(r::TARGETS) & 1u32.wrapping_shl(u32::from(slot)) != 0;
        if slot == b.globals.poisoned && own_target && b.numbers.of_hits() {
            return;
        }
        while super::hits::set_damage_all(
            b,
            slot,
            -5,
            super::hits::damage_flags::RELEASE,
            random,
            &mut globals[0],
        ) != 0
        {}
        std::mem::swap(&mut b.random, random);
        run_reactions(scripts, b, globals);
        std::mem::swap(&mut b.random, random);
        let command = chr_command(b, slot);
        if command[3] <= command[2].wrapping_add(1) {
            super::turn_status::poison(b, usize::from(slot), random, &mut globals[0]);
        }
    }
    if !command_done(b, usize::from(slot)) {
        return;
    }
    b.commands.effect = None;
    finish(scripts, b, globals, random, record);
}

/// Commands that end only once the title is gone (791690).
const ENDS_AFTER_TITLE: [u32; 14] = [
    0x3056, 0x3057, 0x312c, 0x604d, 0x60f1, 0x3022, 0x3055, 0x3105, 0x3107, 0x3108, 0x3106, 0x403c, 0x60bd,
    0x4086,
];

/// 791690: the command end's check. While hit numbers are up (DAT c9d3), the record's hit looks play (+0xe13) or
/// the hits' status looks do (c8f8), it waits (+0xdf0 5). Then the commands of [`ENDS_AFTER_TITLE`] wait until
/// the title (c9d1) is gone and 0x3103 until it has 0x2d frames left or fewer; the rest are done (+0xdf0 1).
fn command_done(b: &mut Battle, slot: usize) -> bool {
    if b.numbers.of_hits() || b.records.get(slot).u8_at(0xe13) != 0 || b.globals.hit_looks != 0 {
        b.records.get_mut(slot).set_u8(r::COMMAND_RUNNING, 5);
        return false;
    }
    // c9d1 is a signed byte.
    let title = b.notices.title_left() as i8;
    let id = b.globals.command_id;
    let done = if ENDS_AFTER_TITLE.contains(&id) {
        title <= 0
    } else if id == 0x3103 {
        title <= 0x2d
    } else {
        true
    };
    if done {
        b.records.get_mut(slot).set_u8(r::COMMAND_RUNNING, 1);
    }
    done
}

/// The command's rest once its effect played: its hits land (78d980), the items come back if it did not
/// happen, then MsMagicEffectEnd's end and the turn's end.
#[allow(clippy::too_many_arguments)]
fn finish(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    random: &mut crate::field::rng_streams::RngStreams,
    record: CommandRecord,
) {
    let slot = record[command::SLOT];
    // MsEffectFree, MsMessageCueRegist(0).
    super::notices::drop_title(b);
    if let Some(cancel) = super::effects::free(b, usize::from(slot)) {
        if cancel {
            for space in 0..3 {
                scripts::request_cancel(scripts, b, Target::BattleScript(0), space);
            }
        }
        scripts::magic_release(scripts, b);
    }
    // Nothing waits on the effect any more (787740(−1, 0)).
    b.effect_wait = false;
    // MsMagicEffectEnd's camera: the effect cameras freed (MsEffectCameraEnd(1)), every screen's focus reset
    // (MsScreenFocusResetAll; DAT a927 is a debug menu's switch, off).
    let mut cam = std::mem::take(&mut b.cam);
    super::camera::effect_camera_end(b, &mut cam, true, true);
    super::camera::screen_focus_reset_all(b, &mut cam);
    b.cam = cam;
    b.commands.outcome = outcome(b);
    // The record's own copy of the command is cleared; a turn of several commands goes on to its next one (its entry
    // stays in the cue, not begun), else the entry goes.
    b.records.get_mut(usize::from(slot))[OWN_COMMAND..OWN_COMMAND + COMMAND_SIZE].fill(0);
    let more = next_of_turn(b, slot);
    if !more {
        let current = usize::from(b.records.get(usize::from(slot)).u8_at(r::COMMAND_INDEX));
        drop_command(b, usize::from(slot), current);
    }
    // The hits' reactions (MsSetDamage's requests: each target's entry 3, by the attacker).
    std::mem::swap(&mut b.random, random);
    run_reactions(scripts, b, globals);
    std::mem::swap(&mut b.random, random);
    // MsMagicEffectEnd: what the command's end does (+0xdea).
    // A summon's return (+0xdea 2) lets the end camera run with the battle over (MsMagicEffectEnd's local_8).
    let summon_returned = b.records.get(usize::from(slot)).u8_at(r::AFTER_COMMAND) == 2;
    super::party::command_end(scripts, b, usize::from(slot));
    // 79e830: the record's magic start look lets go.
    super::display::magic_start_release(b, slot);
    super::effects::return_status_all(scripts, b, globals, true);
    // 79dd90: the special camera's pause as it was.
    super::camera::special_camera_resume(b);
    // 788e30: the record's after-image ends (MsResetAfterImage).
    let after_image = b.records.get(usize::from(slot)).u32_at(0xea8);
    if after_image != 0 {
        b.et_calls.push(crate::et::status::EtCall::BindFlags(after_image, 0x8000));
        b.records.get_mut(usize::from(slot)).set_u32(0xea8, 0);
    }
    b.globals.reflected = false;
    b.globals.target_display = false;
    b.globals.between_commands = true;
    // The music back up (MsMusicVolume 0x7f) and the command choice let go (DAT ca04 / ca05).
    if std::mem::take(&mut b.globals.music_lowered) {
        super::sounds::music_volume(b, 0x7f, 0x1e);
    }
    b.globals.choice_held = false;
    // MsMagicEffectEnd's end: with the turn's last command over (+0xdf0 0) +0x6d0, the count (DAT ca15) and +0x450 are
    // cleared and the weak state is found again (78d7f0); between two (+0xdf0 4) they stay.
    if more {
        b.records.get_mut(usize::from(slot)).set_u8(r::COMMAND_RUNNING, 4);
    } else {
        let special = b.special();
        let rec = b.records.get_mut(usize::from(slot));
        rec.set_u8(r::COMMAND_RUNNING, 0);
        rec.set_u8(0x6d0, 0);
        rec.set_u8(0x450, 0);
        super::setup::weak_state(rec, special);
        b.globals.end_rule = 0;
    }
    b.globals.effect_targets = 0;
    std::mem::swap(&mut b.random, random);
    run_reactions(scripts, b, globals);
    std::mem::swap(&mut b.random, random);
    end_camera(scripts, b, slot, summon_returned);
}

/// MsMagicEffectEnd: the slot's current cue entry goes on to its next command (+2, of +3), not begun (+4). Whether it
/// has one.
fn next_of_turn(b: &mut Battle, slot: u8) -> bool {
    let at = usize::from(b.records.get(usize::from(slot)).u8_at(r::COMMAND_INDEX));
    b.commands.cue.get_mut(at).filter(|c| c[command::SLOT] == slot).is_some_and(next_command)
}

fn next_command(entry: &mut CommandRecord) -> bool {
    entry[command::INDEX] = entry[command::INDEX].wrapping_add(1);
    let more = entry[command::INDEX] < entry[command::SET];
    if more {
        entry[command::STATE] = 0;
    }
    more
}

/// The battle event a command's end shows its camera with (797bc0 space 0).
pub(crate) const END_CAMERA: usize = 0x1c;

/// MsMagicEffectEnd's end camera: a command that owes one (DAT c023) gets it unless the battle is over with no
/// input waiting, no summon returning and none kept (ca13); the frame count starts over. While commands still wait
/// in the cue (and none is kept) it is put off to the next command's start (ca16).
fn end_camera(scripts: &mut BattleScripts, b: &mut Battle, slot: u8, summon_returned: bool) {
    let kept = b.globals.end_camera_kept;
    if b.globals.camera_end_owed
        && (outcome(b) == 0 || !b.turns.input_cue.is_empty() || summon_returned || kept)
    {
        b.globals.command_frames = 0;
        b.globals.camera_end_owed = false;
        if !b.commands.cue.is_empty() && !kept {
            b.globals.end_camera_deferred = true;
        } else {
            super::natives::visibility_refresh(b);
            if scripts::request(scripts, b, 0, Some(usize::from(slot)), END_CAMERA).is_none() {
                log::trace!("battle: no script has the end camera event for slot {slot:#x}");
            }
        }
    }
    b.globals.end_camera_kept = false;
}

/// The record's own copy of the command it runs (+0x72c: MsBtlReadManage copies it before MsInsertCommandCue,
/// MsMagicEffectEnd clears it).
const OWN_COMMAND: usize = 0x72c;

/// MsGetChrCommand: the record's current command in the cue (+0xde5), or its own copy when it has none.
pub fn chr_command(b: &Battle, slot: u8) -> CommandRecord {
    let rec = b.records.get(usize::from(slot));
    let at = rec.u8_at(r::COMMAND_INDEX);
    if at == 0xff {
        let mut own = [0; COMMAND_SIZE];
        own.copy_from_slice(&rec[OWN_COMMAND..OWN_COMMAND + COMMAND_SIZE]);
        return own;
    }
    b.commands.cue.get(usize::from(at)).copied().unwrap_or([0; COMMAND_SIZE])
}

/// A byte of the record's current command (in the cue, or its own copy).
pub fn set_chr_command_byte(b: &mut Battle, slot: u8, at: usize, v: u8) {
    let rec = b.records.get_mut(usize::from(slot));
    let i = rec.u8_at(r::COMMAND_INDEX);
    if i == 0xff {
        rec[OWN_COMMAND + at] = v;
    } else if let Some(c) = b.commands.cue.get_mut(usize::from(i)) {
        c[at] = v;
    }
}

/// How a command's hits come (+0x446, MsInsertCommandCue by the kernel record's motion kind +0x15): 1 at the
/// attacker's motion signals (MsCallChrSignal), 2 and 3 from its effect, 0 otherwise.
pub mod hit_mode {
    pub const NONE: u8 = 0;
    pub const MOTION: u8 = 1;
    pub const EFFECT: u8 = 2;
    pub const OWN_EFFECT: u8 = 3;
}

/// MsInsertCommandCue's motion part by the command's motion kind (+0x15): the action entry 7 and 7ac600 for the
/// kinds without an effect of their own, the costs paid at once (0078e5a0) for those that pay them now, the
/// command's motion (with its wait: 2 for an attack, 0x50 for kind 0x1e, 0x28 / 0x29 for 0xe / 0xf), then the
/// battle event 0x3d.
fn command_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    cmd: &[u8],
    id: u32,
    second: u16,
) {
    let s = usize::from(slot);
    let kind = cmd.u8_at(0x15);
    // The motions the command's own effect asked for (Flee's 0x12 for the front line).
    super::moves::run_motion_requests(scripts, b, globals);
    // 0x3025 / 0x3026 run the record's motion entry 0xe / 0xd first (7a07b0).
    match id {
        0x3025 => super::effects::motion_entry(scripts, b, globals, slot, 0xe),
        0x3026 => super::effects::motion_entry(scripts, b, globals, slot, 0xd),
        _ => {}
    }
    let effect = super::effects::effect_of(b, &globals[0], s, id, cmd);
    if effect_motions(b, s, kind) {
        super::effects::read(b, s, effect);
    }
    // (action entry 7, timer, pay now, motion, +0x3fa)
    let (action, timer, pay, mut motion, own_motion) = match kind {
        1 | 0x1e => {
            near_target(b, s);
            if b.records.get(s).u32_at(0x4ac) & 0x10 == 0 {
                (true, true, true, if kind == 0x1e { 0x50 } else { 2 }, u8::from(kind == 0x1e))
            } else {
                // The attack opens the title window when free (7ab500, state 0xf): its motion (+0xe00: 2, 0x50
                // for kind 0x1e), its camera entries (+0xe04: slot + 0x1d, + 0x7b past 0xe, 0x31 a monster's;
                // +0xe08 0x1a).
                let entry = if r::is_monster_slot(s) {
                    0x31
                } else if s > 0xe {
                    s as u16 + 0x7b
                } else {
                    s as u16 + 0x1d
                };
                let rec = b.records.get_mut(s);
                rec.set_u8(0xe00, if kind == 0x1e { 0x50 } else { 2 });
                rec.set_u16(0xe04, entry);
                rec.set_u16(0xe08, 0x1a);
                rec.set_u8(r::EFFECT_STATE, 0xf);
                (false, false, true, -1, u8::from(kind == 0x1e))
            }
        }
        0xe => (true, true, true, 0x28, 0),
        0xf => (true, true, true, 0x29, 0),
        2 | 0x1c => (false, false, true, -1, 0),
        3 | 4 | 9..=0xd | 0x10 | 0x11 | 0x16 | 0x19..=0x1b | 0x1d => (false, false, false, -1, 0),
        0x17 | 0x18 => {
            near_target(b, s);
            (false, false, false, -1, 0)
        }
        5..=8 | 0x12..=0x15 => {
            // The title window and the end (7ab520, state 7): the motion (+0xe00) and camera entry (+0xe04) by
            // the kind: 5–8 0x13.. / 0x37.., 0x12–0x15 0x17.. / 0x7e...
            let (motion, entry) = if kind <= 8 {
                (0x13 + kind - 5, 0x37 + u16::from(kind - 5))
            } else {
                (0x17 + kind - 0x12, 0x7e + u16::from(kind - 0x12))
            };
            let rec = b.records.get_mut(s);
            rec.set_u8(0xe00, motion);
            rec.set_u16(0xe04, entry);
            rec.set_u8(r::EFFECT_STATE, 7);
            (false, false, true, -1, 0)
        }
        _ => special_motion(scripts, b, globals, s, id, second),
    };
    let rec = b.records.get_mut(s);
    if rec.u8_at(r::HIT_MODE) == hit_mode::EFFECT && (rec.u8_at(r::SHOWN) == 0 || rec.u8_at(r::FALLING) != 0)
    {
        rec.set_u16(0xe00, 0xffff);
        motion = -1;
    }
    if action {
        action_request(scripts, b, globals, slot, 0xff, 7, false, Some(2));
        let rec = b.records.get_mut(s);
        for i in 0..3 {
            let v = rec.u8_at(0x509 + i);
            rec.set_u8(0x4fc + i, v);
        }
    }
    if pay {
        pay_costs(b, Some(&mut globals[0]), slot);
    }
    if timer {
        super::notices::open_title(b, id as u16, 0x3c);
    }
    b.records.get_mut(s).set_u8(0x3fa, own_motion);
    if motion >= 0 {
        b.records.get_mut(s).set_u8(r::MOTION_VARIANT, 0);
        super::moves::reset_chr_place(b, s);
        super::bodies::request_motion(scripts, b, globals, slot, motion, true, 1, 1);
    }
    b.records.get_mut(s).set_u8(0x3fa, 0);
    if scripts::request(scripts, b, 0, Some(s), 0x3d).is_none() {
        log::trace!("battle: no script has event 0x3d for slot {slot:#x}");
    }
    // The command's camera (local_14): the attack's entry by slot (0x1d +, aeons 0x7b +, monsters 0x31; with 0x1a),
    // 0x40 / 0x41 for kinds 0xe / 0xf, the special commands' own.
    let attack_entry = if r::is_monster_slot(s) {
        0x31
    } else if s > 0xe {
        s as u32 + 0x7b
    } else {
        s as u32 + 0x1d
    };
    let camera = match kind {
        1 | 0x1e if b.records.get(s).u32_at(0x4ac) & 0x10 == 0 => Some((attack_entry, 0x1a)),
        0xe => Some((0x40, 0xffff)),
        0xf => Some((0x41, 0xffff)),
        0 => match id {
            0x3002 => Some((0x36, 0xffff)),
            0x3003 | 0x3018 => Some((0x35, 0xffff)),
            0x3056 | 0x3057 | 0x30ff | 0x3117 | 0x3118 => Some((0xffff, 0xffff)),
            _ => None,
        },
        _ => None,
    };
    if let Some((entry, entry2)) = camera {
        let id = b.records.get(s).u16_at(r::COMMAND_ID);
        super::camera::request_magic_camera(scripts, b, globals, 0, slot, u32::from(id), entry, entry2);
    }
    // A character that ran a command (but a Switch) shares the AP (the spoils' +0x24).
    if id != 0x3002 && s < 8 {
        b.spoils.acted[s] = true;
    }
}

/// MsInsertCommandCue's effect motions by the motion kind (+0x15): the first and second motions (+0xe00 /
/// +0xe01, none 0xff) and the events (+0xe04 / +0xe06 / +0xe08 / +0xe0a, none 0xffff), from the record's kind of
/// numbers (a character's, an aeon's, a monster's; an aeon's entrance after the command's +0xe04 none, +0xe06
/// 0x89). Returns whether the kind reads its effect (MsEffectRead).
fn effect_motions(b: &mut Battle, s: usize, kind: u8) -> bool {
    let monster = r::is_monster_slot(s);
    let (mut l18, mut l1c, l34_2, l34_1, l40, l44): (u16, u16, u16, u16, u16, u16) = if monster {
        (0x2c, 0x2d, 0x85, 0x86, 0x2e, 0x2f)
    } else if is_aeon(b, s as u8) {
        (0x78, 0x79, 0x7a, 0x7b, 0x32, 0x33)
    } else {
        (0x1b, 0x34, 0x3b, 0x3c, 0x32, 0x33)
    };
    let rec = b.records.get_mut(s);
    if rec.u8_at(r::AFTER_COMMAND) == 1 {
        l18 = 0xffff;
        l1c = 0x89;
    }
    for i in 0..4 {
        rec.set_u8(0xe00 + i, 0xff);
        rec.set_u16(0xe04 + 2 * i, 0xffff);
    }
    let (first, second, e04, e06): (Option<u8>, Option<u8>, u16, Option<u16>) = match kind {
        2 => (Some(6), Some(7), l40, Some(l44)),
        3 => (Some(4), Some(5), l18, Some(l1c)),
        4 => (Some(0xa), Some(0xb), l34_2, Some(l34_1)),
        5..=8 => (Some(kind + 0xe), None, u16::from(kind) + 0x32, None),
        9..=0xd => (Some(kind + 0x14), Some(kind + 0x19), l18, Some(l1c)),
        0x10 => (Some(0x2a), Some(0x2b), l18, Some(l1c)),
        0x11 => (None, None, l18, Some(l1c)),
        0x12..=0x15 => (Some(kind + 5), None, u16::from(kind) + 0x6c, None),
        0x16 => {
            rec.set_u8(0xdfc, 1);
            (Some(0x4b), Some(0x2b), l18, Some(l1c))
        }
        0x17 => (Some(0x0a), Some(0x02), l34_2, Some(l34_1)),
        0x18 => (Some(0x0a), Some(0x42), l34_2, Some(l34_1)),
        0x19..=0x1b => (Some(kind + 0x2b), Some(kind + 0x2e), l18, Some(l1c)),
        0x1c => (None, Some(0x22), l40, Some(l44)),
        0x1d => (Some(0x4c), Some(0x4d), l18, Some(l1c)),
        _ => return false,
    };
    if let Some(m) = first {
        rec.set_u8(0xe00, m);
    }
    if let Some(m) = second {
        rec.set_u8(0xe01, m);
    }
    rec.set_u16(0xe04, e04);
    match e06 {
        Some(v) => {
            rec.set_u16(0xe06, v);
            true
        }
        None => false,
    }
}

/// MsInsertCommandCue's special commands (motion kind 0) by id: (action entry 7, timer, pay now, motion, +0x3fa),
/// after their own effects (party::command_effect): Switch (0x3002) the newcomer's motion entry 0xb (7a07b0),
/// Escape's motion 0x11 when it works (+0xdea 4), else 0x37; Weapon / Armor (0x3004 / 0x3005) motions +0xe00
/// 0x2f2e and +0xe04 0x82; Flee (0x3018) its motion entry 0xf; 0x3021 / 0x3023 / 0x3054, 0x3022, 0x3055 the
/// motion +0xe00 0x35 / 0x3e / 0x4a, +0xe04 0x77 / 0x7d / 0x47 and the title window's state (7ab520: +0xdfb 7);
/// 0x3056 / 0x3057 the aeon's return with a raise (7ae1a0 mode 1; the Magus Sisters as 0xf, 7ada40); 0x30ff
/// summons 0xf (7adf90, no end camera owed); 0x30ff / 0x3117 / 0x3118 face back (msSetEndDir: +0x49c the battle
/// facing + π); 0x3129 puts in slot 0xf's 0x30ea after it (7ae2e0).
fn special_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: usize,
    id: u32,
    second: u16,
) -> (bool, bool, bool, i32, u8) {
    let end_dir = |b: &mut Battle| places::set_end_dir(b, slot);
    let title = |b: &mut Battle, motion: u8, entry: u16| {
        let rec = b.records.get_mut(slot);
        rec.set_u8(0xe00, motion);
        rec.set_u16(0xe04, entry);
        rec.set_u8(r::EFFECT_STATE, 7);
        (false, false, true, -1, 0)
    };
    match id {
        0x3002 => {
            super::effects::motion_entry(scripts, b, globals, second as u8, 0xb);
            (false, true, true, -1, 0)
        }
        0x3003 => {
            let works = b.records.get(slot).u8_at(r::AFTER_COMMAND) == super::party::after::ESCAPE;
            (true, true, true, if works { 0x11 } else { 0x37 }, 0)
        }
        0x3004 | 0x3005 => {
            let rec = b.records.get_mut(slot);
            rec.set_u16(0xe04, 0x82);
            rec.set_u16(0xe00, 0x2f2e);
            (false, false, true, -1, 0)
        }
        0x3018 => {
            super::effects::motion_entry(scripts, b, globals, slot as u8, 0xf);
            (false, true, true, -1, 0)
        }
        0x3021 | 0x3023 | 0x3054 => title(b, 0x35, 0x77),
        0x3022 => title(b, 0x3e, 0x7d),
        0x3055 => title(b, 0x4a, 0x47),
        0x3056 | 0x3057 => {
            let aeon = if slot == 0x10 || slot == 0x11 { 0xf } else { slot };
            super::party::entrance(b, &mut globals[0], aeon as u8, slot as u8, 1);
            (false, true, true, -1, 0)
        }
        0x30ff => {
            b.globals.camera_end_owed = false;
            super::party::summon(b, &mut globals[0], slot as u8, 0xf);
            end_dir(b);
            (false, true, false, -1, 0)
        }
        0x3117 | 0x3118 => {
            end_dir(b);
            (false, true, false, -1, 0)
        }
        0x3129 => {
            // 7ae2e0(0xf, slot, 0x30ea): slot 0xf's command 0x30ea on the kept targets (DAT c8d0), its input and
            // command right after the record's.
            b.records.get_mut(0xf).set_u8(0xdf2, 0);
            let mut record = [0u8; COMMAND_SIZE];
            record[3] = 1;
            record.set_u16(8, 0x30ea);
            record.set_u32(0x10, b.globals.kept_targets);
            super::turns::insert_input(b, 0xf, 0, 0, 0, slot as u8, true);
            insert_command(b, &mut globals[0], 0xf, &record, 8, 0, 0, 0, slot as u8);
            (true, true, true, -1, 0)
        }
        _ => (true, true, true, -1, 0),
    }
}

/// 7af230: how near the attack goes (+0x44a): +0x44b, else 7af0f0 over the record's targets.
fn near_target(b: &mut Battle, slot: usize) {
    let mut v = b.records.get(slot).u8_at(0x44b);
    if v == 0 {
        let targets = b.records.get(slot).u32_at(r::TARGETS);
        v = u8::from(reach_by_places(b, slot, targets));
    }
    b.records.get_mut(slot).set_u8(0x44a, v);
}

/// 7af0f0(slot, targets): for a record with +0x4ac bit 12 and more than one target, whether a target's battle
/// place lies within 12 of its own place (less both widths; itself only without +0x4b4; a target within takes
/// the place of its own for the next) and the point its move
/// to the targets goes for (7a9ac0 0xc, with +0x40d standing in for +0x40c) is within 0.2 of that place.
fn reach_by_places(b: &mut Battle, slot: usize, targets: u32) -> bool {
    if b.records.get(slot).u32_at(0x4ac) & 0x1000 == 0 {
        return false;
    }
    let mut here = places::chr_place(b, slot);
    let own_width = places::width(b, slot);
    let (mut count, mut near) = (0, false);
    for t in (0..r::FULL_SLOTS).filter(|&t| targets >> t & 1 != 0) {
        count += 1;
        if t == slot && b.records.get(slot).u8_at(0x4b4) != 0 {
            continue;
        }
        let there = places::battle_place(b, t);
        let d = places::ground_distance(here, there);
        if f64::from(d - own_width) - f64::from(places::width(b, t)) < 12.0 {
            // (The target's place stands in for the record's own from here on.)
            here = there;
            let rec = b.records.get_mut(slot);
            let kept = rec.u8_at(0x40c);
            rec.set_u8(0x40c, rec.u8_at(0x40d));
            let (point, _) = places::move_point(b, slot, 0xc);
            b.records.get_mut(slot).set_u8(0x40c, kept);
            if places::ground_distance(there, point) < 0.2 {
                near = true;
            }
        }
    }
    count > 1 && near
}

/// 7b03e0: each of the entry's two command ids with an overdrive cost (+0x26) sets the record's (+0x6cd); Grand
/// Summon (0x3118) marks DAT ca03. A record marked +0x6cf pays its whole charge (+0x5bd) instead, once.
fn overdrive_cost(tables: &super::BattleTables, b: &mut Battle, slot: u8, ids: &[u8; 4]) {
    let mut grand = false;
    for k in 0..2 {
        let one = [ids[2 * k], ids[2 * k + 1], 0, 0];
        let Some((cmd, id)) = super::hits::command_record(tables, &one) else { continue };
        let cost = cmd.u8_at(0x26);
        if cost != 0 {
            if id == 0x3118 {
                grand = true;
            }
            b.records.get_mut(usize::from(slot)).set_u8(0x6cd, cost);
        }
    }
    let rec = b.records.get_mut(usize::from(slot));
    if rec.u8_at(0x6cf) != 0 {
        rec.set_u8(0x6cf, 0);
        let all = rec.u8_at(r::OVERDRIVE_MAX);
        rec.set_u8(0x6cd, all);
    }
    b.globals.grand_summon = grand;
}

/// MsInsertCommandCue, the record's part (its motions, effect read and camera: [`command_motion`]; the special
/// commands: party::command_effect; the known command and overdrive cost: 785e00 / [`overdrive_cost`]): the command id (+0xf5c), +0xe1a / +0xe16 / +0xe19 (its sound and hit look at the
/// signals), the commands run (+0x6df), +0x44a, +0xe14 (flags +0x1a bit 14), falling at it (+0x6ca, flag bit
/// 22), +0xe0f kept with flag bit 26, then how its hits come (+0x446) and +0x413.
fn command_start(
    b: &mut Battle,
    save: &mut [u8],
    slot: u8,
    cmd: &[u8],
    id: u32,
    record: &CommandRecord,
    index: usize,
) {
    let flags = cmd.u32_at(0x1c);
    b.globals.command_id = id;
    b.globals.choice_held = flags >> 29 & 1 != 0;
    b.globals.music_lowered = flags >> 30 & 1 != 0;
    let rec = b.records.get_mut(usize::from(slot));
    rec.set_u16(r::HIT_SOUND, 0xffff);
    rec.set_u16(r::COMMAND_ID, id as u16);
    rec.set_u8(r::SHOWS_HIT_LOOK, 1);
    rec.set_u8(r::PLAYS_HIT_SOUND, 1);
    let n = r::clamp(i32::from(rec.u8_at(r::COMMANDS_RUN)) + 1, 1, 0xff);
    rec.set_u8(r::COMMANDS_RUN, n as u8);
    rec.set_u8(0x44a, 0);
    rec.set_u8(0xe14, (cmd.u16_at(0x1a) >> 14 & 1) as u8);
    // 7ae120: +0x451 0 for Wakka's or Kimahri's (slots 1 and 5) commands with flags bit 20, 2 with bit 21, else 1.
    let own_look = match (slot, flags & 0x10_0000 != 0, flags & 0x20_0000 != 0) {
        (1 | 5, true, _) => 0,
        (1 | 5, false, true) => 2,
        _ => 1,
    };
    rec.set_u8(0x451, own_look);
    // The gil paid with command 0x302a in all (its achievement past 99999 is the platform's).
    if id == 0x302a {
        let total = save.i32_at(crate::items::offset::GIL_PAID).wrapping_add(b.globals.paid_gil);
        save.set_i32(crate::items::offset::GIL_PAID, total);
    }
    // 7ae0f0: the first entry's command ids name 0x3029 (+0x6d0); each such command counts (DAT ca15).
    let rec = b.records.get_mut(usize::from(slot));
    if index == 0 {
        let names = record.u16_at(8) == 0x3029 || record.u16_at(10) == 0x3029;
        rec.set_u8(0x6d0, u8::from(names));
    }
    if rec.u8_at(0x6d0) != 0 {
        b.globals.end_rule = b.globals.end_rule.wrapping_add(1);
    }
    // 7968e0(−1): a record with +0x4ac bit 16 pushes nothing for the command (push weight −1).
    if b.records.get(usize::from(slot)).u32_at(0x4ac) & 0x1_0000 != 0 {
        super::bodies::set_push_weight(b, usize::from(slot), -1);
    }
    // MsGetWeaponSpecial: the weapon's own record takes the command's targets.
    if let Some(w) = super::effects::weapon_special(usize::from(slot)) {
        let t = b.records.get(usize::from(slot)).u32_at(r::TARGETS);
        b.records.get_mut(w).set_u32(r::TARGETS, t);
    }
    let rec = b.records.get(usize::from(slot));
    let targets = if rec.u8_at(r::AFTER_COMMAND) == 1 { 0 } else { rec.u32_at(r::TARGETS) };
    b.globals.effect_targets = rec.u32_at(r::TARGETS);
    if b.globals.music_lowered {
        super::sounds::music_volume(b, 0x65, 0x1e);
    }
    // 7969f0: the facings toward the command.
    super::places::face_command(b, usize::from(slot), targets);
    let rec = b.records.get_mut(usize::from(slot));
    if flags & 0x40_0000 != 0 {
        rec.set_u8(r::FALLS_AT_COMMAND, 1);
    }
    if flags & 0x400_0000 == 0 {
        rec.set_u8(0xe0f, 0);
    }
    let kind = cmd.u8_at(0x15);
    let (mode, own) = match kind {
        1 | 0xe | 0xf | 0x1e => (hit_mode::MOTION, true),
        2..=4 | 9..=0xd | 0x10 | 0x11 | 0x16 | 0x19..=0x1d => (hit_mode::EFFECT, true),
        0x17 | 0x18 => (hit_mode::OWN_EFFECT, false),
        _ => (hit_mode::NONE, true),
    };
    rec.set_u8(r::HIT_MODE, mode);
    rec.set_u8(0x413, u8::from(own));
}

/// 0078e5a0: the command's MP (+0x6cc) and overdrive (+0x6cd) are paid; an overdrive paid gives an aeon its
/// own charge back from the call (MsUseChrMpLimit) and counts Tidus's techniques (MsLimitTidusLearn).
pub fn pay_costs(b: &mut Battle, save: Option<&mut [u8]>, slot: u8) {
    let rec = b.records.get_mut(usize::from(slot));
    let mp = r::clamp(rec.i32_at(r::MP) - i32::from(rec.u8_at(0x6cc)), 0, 9999);
    rec.set_i32(r::MP, mp);
    let od = r::clamp(
        i32::from(rec.u8_at(r::OVERDRIVE)) - i32::from(rec.u8_at(0x6cd)),
        0,
        i32::from(rec.u8_at(r::OVERDRIVE_MAX)),
    );
    rec.set_u8(r::OVERDRIVE, od as u8);
    let paid_overdrive = rec.u8_at(0x6cd) != 0;
    if paid_overdrive && rec.u8_at(0x5bf) != 0 {
        rec.set_u8(0x5bf, 0);
        let v = rec.u8_at(0x5be);
        rec.set_u8(r::OVERDRIVE, v);
    }
    rec.set_u16(0x6cc, 0);
    if paid_overdrive {
        match save {
            Some(save) => super::overdrive::tidus_learn(b, save, slot),
            // Paid where the save is not at hand (an input dropped by a fall or an exchange): counted as soon as
            // it is (the queued requests' turn).
            None if slot == 0 => b.globals.tidus_learn_pending = true,
            None => {}
        }
    }
}

/// MsDeleteInputCue for the slot's turn: its first input-cue entry (see [`delete_input`]).
pub fn end_turn(b: &mut Battle, save: Option<&mut [u8]>, slot: u8, poison_mark: bool) {
    let Some(at) = b.turns.input_cue.iter().position(|e| e.slot == slot) else { return };
    delete_input(b, save, slot, at, poison_mark, false);
}

/// 7b20b0: a record's input-cue entries go, from the last (with `keep_current`, all but its current one).
pub fn drop_inputs(b: &mut Battle, slot: u8, keep_current: bool) {
    for at in (0..b.turns.input_cue.len()).rev() {
        delete_input(b, None, slot, at, false, keep_current);
    }
}

/// 7b0830 / 7b0860: a fallen record's command-cue entries go, from the last, all but its current one; each
/// clears +0x6de, +0x717 and +0x446.
pub fn drop_commands(b: &mut Battle, slot: u8) {
    for at in (0..b.commands.cue.len()).rev() {
        if b.commands.cue[at][command::SLOT] != slot {
            continue;
        }
        if usize::from(b.records.get(usize::from(slot)).u8_at(r::COMMAND_INDEX)) == at {
            continue;
        }
        drop_command(b, usize::from(slot), at);
    }
}

/// 7b0860 (its last argument 0): the record's command-cue entry `at` goes, its current one too.
fn drop_command(b: &mut Battle, slot: usize, at: usize) {
    if b.commands.cue.get(at).is_none_or(|c| usize::from(c[command::SLOT]) != slot) {
        return;
    }
    let rec = b.records.get_mut(slot);
    if usize::from(rec.u8_at(r::COMMAND_INDEX)) == at {
        rec.set_u8(r::COMMAND_INDEX, 0xff);
    }
    let n = rec.u8_at(r::IN_COMMAND_CUE).wrapping_sub(1);
    rec.set_u8(r::IN_COMMAND_CUE, n);
    rec.set_u8(0x6de, 0);
    rec.set_u8(0x717, 0);
    rec.set_u8(r::HIT_MODE, 0);
    b.commands.cue.remove(at);
}

/// MsDeleteInputCue: the input-cue entry `at` if it is the slot's (with `keep_current`, not its current one,
/// +0xde4): out of the cue, the statuses after an input, and for a turn (kind 0) its next wait (the command's
/// rank, +0xde8, × its turn ticks, halved and doubled by its status counters), the statuses after its action,
/// the command's MP and overdrive paid, and with `poison_mark` a poisoned record marked. Then its turn-end
/// action (entry 6) is asked for.
pub fn delete_input(
    b: &mut Battle,
    save: Option<&mut [u8]>,
    slot: u8,
    at: usize,
    poison_mark: bool,
    keep_current: bool,
) -> bool {
    if b.turns.input_cue.get(at).is_none_or(|e| e.slot != slot) {
        return false;
    }
    if keep_current && usize::from(b.records.get(usize::from(slot)).u8_at(r::INPUT_INDEX)) == at {
        return false;
    }
    let entry = b.turns.input_cue.remove(at);
    b.globals.paid_gil = 0;
    // 7af800 (the cover's places let go), MsCheckStatusAfterInput, 7afb60.
    places::threat_end(b);
    super::turn_status::after_input(b);
    super::turn_status::turn_gains(b.records.get_mut(usize::from(slot)));
    let ticks = {
        let agility = b.records.get(usize::from(slot)).u8_at(r::AGILITY);
        let index = r::clamp(i32::from(agility), 1, 0xff) - 1;
        b.tables
            .as_ref()
            .and_then(|t| super::kernel_record(&t.ctb_base, index as u32))
            .map_or(0, |k| k.bytes.u8_at(0))
    };
    let rec = b.records.get_mut(usize::from(slot));
    let n = rec.u8_at(r::IN_CUE).saturating_sub(1);
    rec.set_u8(r::IN_CUE, n);
    if usize::from(rec.u8_at(r::INPUT_INDEX)) == at {
        rec.set_u8(r::INPUT_INDEX, 0xff);
    }
    if entry.kind == 0 {
        let rank = i32::from(rec.u8_at(r::TURN_MARK)).max(1);
        let mut wait = i32::from(ticks) * rank;
        if rec.u8_at(r::HALVES_WAIT) != 0 {
            wait /= 2;
        }
        if rec.u8_at(r::DOUBLES_WAIT) != 0 {
            wait *= 2;
        }
        let cost = r::clamp(wait, 0, 0xff) as u8;
        let v = rec.u8_at(r::CTB).wrapping_add(cost);
        rec.set_u8(r::CTB, v);
        super::turn_status::after_action(b, usize::from(slot));
        pay_costs(b, save, slot);
        let rec = b.records.get_mut(usize::from(slot));
        // A poisoned record on the field, standing, is marked to take its poison as its command ends.
        if poison_mark
            && rec.u16_at(r::STATUS) & 8 != 0
            && rec.u8_at(r::DEATH_STATE) == 0
            && rec.u8_at(r::ACTIVE) != 0
            && rec.u8_at(0xdf8) == 0
        {
            b.globals.poisoned = slot;
        }
    }
    true
}

/// 7ac9c0: an action script names the command (`id`) and its targets: the targets standing (or fallen, with
/// the command's +0x1a bit 6) are kept; with any, the command is added to the record and the record's targets
/// set (btl_set_targets).
pub fn script_command(b: &mut Battle, slot: u8, id: u16, targets: u32) -> bool {
    script_command_with(b, slot, id, targets, false, -1)
}

/// 7ac9c0 with its last two arguments: with a command found, a priority not negative becomes the inserted
/// command's (DAT 1136a70), and once targets are kept `always` is kept for the counter's insert (DAT 1136a6c).
pub fn script_command_with(
    b: &mut Battle,
    slot: u8,
    id: u16,
    targets: u32,
    always: bool,
    priority: i32,
) -> bool {
    let Some(tables) = b.tables.clone() else { return false };
    let record = &mut b.commands.from_scripts;
    if b.commands.action_kind.is_none() || record[command::SLOT] != slot || record[command::SET] >= 4 {
        return false;
    }
    let n = usize::from(record[command::SET]);
    record.set_u16(8 + n * 0x10, id);
    record.set_u16(10 + n * 0x10, 0);
    let ids = [id as u8, (id >> 8) as u8, 0, 0];
    let Some((cmd, _)) = super::hits::command_record(&tables, &ids) else { return false };
    if priority >= 0 {
        b.commands.insert_priority = priority as u8;
    }
    let any_state = cmd.u16_at(0x1a) >> 6 & 1 != 0;
    let mut kept = 0u32;
    for s in 0..r::FULL_SLOTS {
        if targets >> s & 1 == 0 {
            continue;
        }
        let rec = b.records.get(s);
        if (rec.u8_at(r::DEATH_STATE) == 0 && rec.u8_at(r::ACTIVE) != 0)
            || (rec.u8_at(r::DEATH_STATE) != 0 && any_state)
        {
            kept |= 1 << s;
        }
    }
    let record = &mut b.commands.from_scripts;
    record.set_u32(0x10 + n * 0x10, kept);
    if kept == 0 {
        return false;
    }
    b.records.get_mut(usize::from(slot)).set_u32(r::TARGETS, kept);
    b.commands.from_scripts[command::SET] += 1;
    b.commands.insert_always = always;
    true
}

/// The battle is over (phase 0x21): it is written back (the results screen pays the spoils).
pub fn end_over(b: &mut Battle, globals: &mut [Vec<u8>; 2]) {
    if b.finished.is_some() || b.globals.end_state != super::end_flow::phase::OVER {
        return;
    }
    b.commands.outcome = outcome(b);
    let result = super::end::finish(b, &mut globals[0]);
    b.finished = Some(result);
}

/// 7981e0 for 703c: request the battle event entry `n` from the battle's script (space 0x3e below 8, 0x3f for
/// 8–0x17; the latter from system_01 too when 7986a0 says so: [`pending_events`]). The request is queued in the
/// machine (the scripts' battle events run on their own levels); returns whether a script has it.
pub fn battle_event(b: &mut Battle, n: i32) -> bool {
    if !(0..0x18).contains(&n) {
        return false;
    }
    let space = if n < 8 { 0x3e } else { 0x3f };
    b.globals.event_late = n >= 8;
    b.pending_events.push((space, n as usize, true));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_of_three_commands_plays_three() {
        let mut entry: CommandRecord = [0; COMMAND_SIZE];
        entry[command::SET] = 3;
        entry[command::STATE] = 1;
        assert!(next_command(&mut entry));
        assert_eq!((entry[command::INDEX], entry[command::STATE]), (1, 0));
        assert!(next_command(&mut entry));
        assert!(!next_command(&mut entry));
        // One command, as most turns have.
        let mut entry: CommandRecord = [0; COMMAND_SIZE];
        entry[command::SET] = 1;
        assert!(!next_command(&mut entry));
    }
}
