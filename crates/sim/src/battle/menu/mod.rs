//! The battle menu: the stack of command windows a waiting character opens, their cursors, the target choice and
//! the command they add up to. It runs once a battle frame on the menu's pad and queues the finished command.
//!
//! Windows open into [`Window`]s: a list of commands (the character's own menus, an item list, who to switch in or
//! summon, a weapon…), the gil to pay, or the targets. What the parts show is in [`view`], their drawing in
//! [`draw`].

pub mod draw;
pub mod info_line;
pub mod libra;
pub mod sensor;
pub mod turn_list;
pub mod view;

mod memory;
pub mod status;
mod targets;
mod windows;

pub use status::{Gauge, StatusRow, StatusWindow};
pub use targets::Targets;
pub use turn_list::TurnList;
pub use windows::{Window, WindowKind, WindowStep};

use super::commands::{COMMAND_SIZE, CommandRecord};
use super::records::{self as r, Fields};
use super::{Battle, BattleTables, kernel_record};

/// Most windows one command goes through.
pub const WINDOWS: usize = 8;

/// The menu's pad bits.
pub mod pad {
    pub const SWITCH: u16 = 0x4;
    pub const DEFEND: u16 = 0x10;
    pub const CONFIRM: u16 = 0x20;
    pub const CANCEL: u16 = 0x40;
    pub const HELP: u16 = 0x100;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
}

/// Commands the menu treats on its own.
pub mod command {
    pub const ATTACK: u16 = 0x3000;
    pub const SWITCH: u16 = 0x3002;
    pub const SPARE_CHANGE: u16 = 0x3024;
    pub const DOUBLECAST: u16 = 0x3029;
    pub const BRIBE: u16 = 0x302a;
    pub const MAGUS_SISTERS: u16 = 0x30ff;
    /// The first target of a command that takes another after it.
    pub const NEXT_SPELL: u16 = 0x3115;
    pub const MIX: u16 = 0x311e;
    /// Not a command: the main window, the side window and the overdrive window.
    pub const MAIN: u16 = 0xfe;
    pub const SIDE: u16 = 0xfffe;
    pub const OVERDRIVE: u16 = 0xffff;
    pub const NONE: u16 = 0xff;
}

/// The menu's own sounds.
mod sound {
    pub const MOVE: u32 = 1;
    pub const OPEN: u32 = 2;
    pub const REFUSED: u32 = 3;
    pub const BACK: u32 = 4;
}

/// The words of the save's menu settings.
const MENU_SETTINGS: usize = 0x3d0c;
const REMEMBER_CURSOR: u32 = 2;
const HELP_SHOWN: u32 = 0x400;

/// How long a direction is held before it repeats, and what a repeat leaves on the clock.
const REPEAT_AFTER: f32 = 0.233_333_32;
const REPEAT_LEFT: f32 = 0.133_333_33;

/// The pad as the menu reads it: the buttons down, those that went down this frame and those that count as
/// pressed again while held.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuPad {
    pub held: u16,
    pub pressed: u16,
    pub repeat: u16,
    ages: [f32; 16],
}

impl MenuPad {
    /// A frame's buttons (`held` down, `pressed` gone down since the last frame), `seconds` after the last.
    pub fn read(&mut self, held: u16, pressed: u16, seconds: f32) {
        self.held = held | pressed;
        self.pressed = pressed;
        self.repeat = pressed;
        for (i, age) in self.ages.iter_mut().enumerate() {
            let bit = 1u16 << i;
            // (Select and the bit beside it never repeat.)
            if bit == 0x800 || bit == pad::HELP {
                self.repeat &= !bit;
                continue;
            }
            if self.held & bit == 0 {
                *age = 0.0;
                continue;
            }
            if pressed & bit == 0 {
                *age += seconds;
            }
            if *age > REPEAT_AFTER {
                self.repeat |= bit;
                *age = REPEAT_LEFT;
            }
        }
    }

    fn clear_presses(&mut self) {
        self.pressed = 0;
        self.repeat = 0;
    }
}

/// What the running command may be while its windows are open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Combined {
    #[default]
    Single,
    /// Two items mixed into one command.
    Mix,
    /// Two spells in one command.
    Doublecast,
}

/// The gil window: the digits, the one chosen, what the party holds, the most that can be paid and the amount.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GilInput {
    pub digits: i16,
    pub digit: i16,
    pub held: i32,
    pub most: i32,
    pub amount: i32,
}

/// The battle menu.
#[derive(Debug, Clone)]
pub struct BattleMenu {
    /// The character whose menu is open.
    pub slot: Option<u8>,
    pub windows: Vec<Window>,
    /// The window in front.
    pub current: Option<usize>,
    pub combined: Combined,
    pub targets: Targets,
    /// The targets as they stood before a second target choice.
    targets_before: Targets,
    /// The MP the first spell of two takes.
    first_cost: i32,
    /// Who can be chosen as a target, in the menu's order: the party, the enemies.
    pub party: Vec<u8>,
    pub enemies: Vec<u8>,
    pub gil: GilInput,
    paid_gil: i32,
    /// The item picked first of two.
    pub(crate) first_item: u16,
    pub pad: MenuPad,
    /// Seconds of the menu's clock.
    pub clock: f32,
    /// The main window just opened (its sound plays with its first step).
    pub opening: bool,
    pub turn_list: TurnList,
    pub status: status::StatusWindow,
    /// The help line.
    pub help: Option<Vec<u8>>,
    /// The command as it stands (slot, sets and targets), which the turn order is worked out for.
    pub pending: CommandRecord,
    pub has_pending: bool,
    /// The front rows' remembered choices, by slot.
    memory: memory::Memory,
    /// What the menu asked to be played since the host last took it.
    pub sounds: Vec<u32>,
    /// SndPlayClick plays nothing while Auto Battle runs a battle (886ba0).
    silent: bool,
    /// The turn of the marker over the character's head.
    /// The sensor window (891480's state).
    pub sensor: sensor::Sensor,
    /// The Libra window (Scan's, DAT 133f6a8..).
    pub libra: libra::Libra,
    /// The info line beside the help window (891580's state) and the help's running text.
    pub info_line: info_line::InfoLine,
    pub marker_turn: f32,
    /// The target the battle was last told of.
    told_targets: Option<u32>,
    /// The finished command and the gil it pays, until the battle takes it.
    ready: Option<(CommandRecord, i32)>,
}

impl Default for BattleMenu {
    fn default() -> Self {
        BattleMenu {
            slot: None,
            windows: Vec::new(),
            current: None,
            combined: Combined::Single,
            targets: Targets::default(),
            targets_before: Targets::default(),
            first_cost: 0,
            party: Vec::new(),
            enemies: Vec::new(),
            gil: GilInput::default(),
            paid_gil: 0,
            first_item: 0,
            pad: MenuPad::default(),
            clock: 0.0,
            opening: false,
            turn_list: TurnList::default(),
            status: status::StatusWindow::default(),
            help: None,
            pending: [0; COMMAND_SIZE],
            has_pending: false,
            memory: memory::Memory::default(),
            sounds: Vec::new(),
            silent: false,
            sensor: Default::default(),
            libra: Default::default(),
            info_line: Default::default(),
            marker_turn: 0.0,
            told_targets: None,
            ready: None,
        }
    }
}

impl BattleMenu {
    pub(crate) fn click(&mut self, n: u32) {
        if !self.silent {
            self.sounds.push(n);
        }
    }

    fn window(&self) -> Option<&Window> {
        self.windows.get(self.current?)
    }

    /// The targets window is in front.
    pub fn choosing_targets(&self) -> bool {
        self.window().is_some_and(|w| w.targets.is_some())
    }

    /// The command a window opened for (0 without one).
    pub fn command(&self) -> u16 {
        self.window().map_or(0, |w| w.command)
    }
}

/// A command's kernel record and the table its texts are in.
pub(crate) fn command_kernel(tables: &BattleTables, id: u16) -> Option<(&aerugo_formats::KernelTable, u32)> {
    let table = match id >> 12 {
        2 => &tables.items,
        3 => &tables.command,
        4 => &tables.monster_magic1,
        6 => &tables.monster_magic2,
        _ => return None,
    };
    Some((table, u32::from(id & 0xfff)))
}

/// A command's kernel record.
pub(super) fn command_bytes(tables: &BattleTables, id: u16) -> Vec<u8> {
    command_kernel(tables, id)
        .and_then(|(t, n)| kernel_record(t, n))
        .map(|k| k.bytes.to_vec())
        .unwrap_or_default()
}

/// 7904b0: how many of an item there are to use: the first of two picked to be mixed counts as used.
pub(crate) fn held(b: &Battle, save: &[u8], id: u16) -> u8 {
    crate::items::item_count(save, id).saturating_sub(u8::from(id == b.menu.first_item))
}

/// Whether a command has left its window: an entry for a character who cannot come, the item just picked when
/// none of it is left, or a command its user's command flags hold back.
fn left_window(b: &Battle, save: &[u8], slot: usize, id: u16) -> bool {
    match id >> 12 {
        0 => character_away(b, usize::from(id & 0xfff)),
        2 => id == b.menu.first_item && held(b, save, id) == 0,
        3 => {
            let rec = b.records.get(slot);
            let word = rec.u16_at(r::COMMAND_FLAGS + usize::from((id & 0xfff) >> 4) * 2);
            let held_back = word & 1 << (id & 0xf) != 0;
            if id != command::MAGUS_SISTERS {
                return held_back;
            }
            held_back || (0xf..0x12).any(|s| character_away(b, s))
        }
        _ => false,
    }
}

/// Whether a character cannot be brought in: fallen, not to be switched, escaped or sent away.
fn character_away(b: &Battle, slot: usize) -> bool {
    let rec = b.records.get(slot);
    rec.i32_at(r::HP) < 1
        || rec.u8_at(r::COMMANDS_ON) == 0
        || rec.u8_at(r::ESCAPED) != 0
        || rec.u8_at(0x6d8) != 0
}

/// What choosing a command leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Not now (shown grey); with `hidden` not shown at all.
    No { hidden: bool },
    /// The main window.
    Main,
    /// A window of this kind.
    Window(u8),
    /// The targets.
    Targets,
    /// The command as it is.
    Run,
}

/// What choosing a command would do for a character.
pub fn command_use(b: &Battle, save: &[u8], slot: usize, id: u16) -> Use {
    if id == command::MAIN {
        return Use::Main;
    }
    let refused = Use::No { hidden: false };
    if id == command::NONE {
        return refused;
    }
    let Some(tables) = b.tables.as_ref() else { return refused };
    let cmd = command_bytes(tables, id);
    if left_window(b, save, slot, id) {
        return refused;
    }
    // (Entries that are no commands, characters and equipment, read as a record of zeros: nothing to check.)
    if super::hits::mp_check(b, slot, &cmd, b.menu.first_cost) == -1 {
        return refused;
    }
    let kind = cmd.u8_at(0x16) & 0xf8;
    if kind == 8 || kind == 0x10 {
        let window = cmd.u8_at(0x17);
        if windows::window_list(b, save, slot, window).is_empty() {
            return Use::No { hidden: kind == 8 };
        }
        return Use::Window(window);
    }
    if cmd.u8_at(0x1a) & 1 == 0 {
        return if b.menu.combined == Combined::Mix { Use::Targets } else { Use::Run };
    }
    Use::Targets
}

impl Use {
    pub fn refused(self) -> bool {
        matches!(self, Use::No { .. })
    }
}

/// How many ways a character's overdrive menu offers: bit 0 a command that is no overdrive, bit 1 an overdrive
/// with the gauge full.
pub fn overdrive_bits(b: &Battle, save: &[u8], slot: usize) -> u8 {
    let Some(tables) = b.tables.as_ref() else { return 0 };
    let rec = b.records.get(slot);
    let full = rec.u8_at(r::OVERDRIVE_MAX) <= rec.u8_at(r::OVERDRIVE);
    let mut bits = 0;
    for &id in b.command_lists.list(slot, super::command_lists::OVERDRIVE_MENU) {
        if id == command::NONE || left_window(b, save, slot, id) {
            continue;
        }
        if command_bytes(tables, id).u8_at(0x26) == 0 {
            bits |= 1;
        } else if full || b.globals.script_switches[5] {
            bits |= 2;
        }
    }
    bits
}

/// Open the menu for a character (when none is open).
pub fn open(b: &mut Battle, save: &[u8], slot: u8) {
    if b.menu.slot.is_some() {
        return;
    }
    let (memory, pad, clock) =
        (std::mem::take(&mut b.menu.memory), std::mem::take(&mut b.menu.pad), b.menu.clock);
    let sounds = std::mem::take(&mut b.menu.sounds);
    let status = std::mem::take(&mut b.menu.status);
    *b.menu = BattleMenu { memory, pad, clock, sounds, status, opening: true, ..BattleMenu::default() };
    b.menu.party = windows::party_list(b);
    b.menu.enemies = windows::enemy_list(b);
    b.menu.turn_list = TurnList::new(&turn_list::predict(b));
    b.menu.slot = Some(slot);
    set_command(b, save, slot, command::MAIN);
}

/// Put the menu away.
pub fn close(b: &mut Battle) {
    let m = &mut b.menu;
    m.slot = None;
    m.windows.clear();
    m.current = None;
    m.help = None;
    m.has_pending = false;
    m.turn_list = TurnList::default();
}

/// A command chosen in the front window: its next window opens (false when it cannot be used), or the finished
/// command is ready to go.
fn set_command(b: &mut Battle, save: &[u8], slot: u8, chosen: u16) -> bool {
    let mut id = chosen;
    if let Some(i) = b.menu.current
        && let Some(w) = b.menu.windows.get(i)
        && w.targets.is_some()
    {
        if w.target_sets.0 <= w.target_sets.1 {
            run_command(b, save);
            return true;
        }
        id = command::NEXT_SPELL;
        b.menu.targets_before = b.menu.targets.clone();
        if b.menu.combined == Combined::Doublecast {
            let (who, spell) = (usize::from(w.slot), w.command);
            let cost = b
                .tables
                .as_ref()
                .map_or(0, |t| super::hits::mp_cost(b.records.get(who), &command_bytes(t, spell)));
            b.menu.first_cost = cost;
        }
    }
    let next = match id {
        command::SIDE => Use::Window(0xd),
        command::OVERDRIVE => Use::Window(0xc),
        _ => match command_use(b, save, usize::from(slot), id) {
            Use::No { .. } => return false,
            Use::Run => {
                // (The command is the front window's choice.)
                run_command(b, save);
                return true;
            }
            u => u,
        },
    };
    let mut sets = (1, 0);
    let index = match b.menu.current {
        Some(i) => {
            let w = &mut b.menu.windows[i];
            w.step = WindowStep::Closing;
            if let Some(p) = w.picks.get_mut(w.chosen) {
                *p = id;
            }
            sets = w.target_sets;
            i + 1
        }
        None => 0,
    };
    if index >= WINDOWS {
        log::error!("GAP: a battle command of more than {WINDOWS} windows");
        return false;
    }
    let mut w = Window { slot, command: id, target_sets: sets, ..Window::default() };
    w.picks[0] = command::NONE;
    w.step = WindowStep::Opening;
    b.menu.windows.truncate(index);
    b.menu.windows.push(w);
    b.menu.current = Some(index);
    match next {
        Use::Main => windows::set_up(b, save, index, 0),
        Use::Window(kind) => windows::set_up(b, save, index, kind),
        Use::Targets => targets::open(b, index, slot, id),
        Use::No { .. } | Use::Run => {}
    }
    if save.u32_at(MENU_SETTINGS) & REMEMBER_CURSOR != 0 && slot < r::PARTY_SLOTS as u8 {
        memory::recall(b, slot);
    }
    targets::prefer_fallen(b, index);
    true
}

/// Back to the window before the front one.
fn back(b: &mut Battle) -> bool {
    let Some(i) = b.menu.current.filter(|&i| i > 0) else { return false };
    let slot = b.menu.slot.unwrap_or(0);
    let m = &mut b.menu;
    let w = &mut m.windows[i];
    w.step = WindowStep::Closing;
    w.slot = slot;
    w.picks[0] = command::NONE;
    if matches!(w.command, command::DOUBLECAST | command::MIX) {
        m.combined = Combined::Single;
    }
    if w.targets.is_some()
        && let Some(before) = i.checked_sub(1).and_then(|k| m.windows.get(k)).map(|p| p.target_sets)
    {
        m.windows[i].target_sets.1 = before.1;
    }
    m.current = Some(i - 1);
    let w = &mut m.windows[i - 1];
    w.step = WindowStep::Starting;
    if w.chosen >= w.choices && w.chosen > 0 {
        w.chosen -= 1;
    }
    if w.targets.is_some() {
        m.targets = m.targets_before.clone();
        m.first_cost = 0;
    }
    true
}

/// The command the windows add up to: the command records' sets, each two commands and its targets.
fn gather(b: &mut Battle) {
    let m = &mut b.menu;
    let mut record = [0; COMMAND_SIZE];
    let mut sets = [([command::NONE; 2], 0u32); 4];
    let (mut set, mut n) = (0usize, 0usize);
    for w in m.windows.iter().take(m.current.map_or(0, |c| c + 1)) {
        let pick = w.picks[0];
        if pick == 0xffff || pick == 0xfffe {
            continue;
        }
        let Some(s) = sets.get_mut(set) else { break };
        match w.targets {
            None => {
                if n > 1 {
                    s.0[0] = s.0[1];
                    n -= 1;
                }
                s.0[n] = pick;
                n += 1;
            }
            Some(t) => {
                s.1 = t;
                set += 1;
                n = 0;
            }
        }
    }
    if m.combined == Combined::Mix {
        let picks = m.windows.get(2).map_or([command::NONE; 4], |w| w.picks);
        sets[0].0 = [command::MIX, picks[0]];
        sets[1].0[0] = picks[1];
        set = 2;
    }
    record[0] = m.windows.first().map_or(0, |w| w.slot);
    record[3] = set.max(1) as u8;
    for (k, (ids, targets)) in sets.iter().enumerate() {
        let at = 8 + k * 0x10;
        record.set_u16(at, ids[0]);
        record.set_u16(at + 2, ids[1]);
        record.set_u32(at + 8, *targets);
    }
    m.pending = record;
    m.has_pending = true;
    // The turn list for what is in front: the front command, on its targets (or its user).
    let targets = if m.choosing_targets() {
        m.targets.chosen
    } else {
        1 << (u32::from(m.window().map_or(0, |w| w.slot)) & 31)
    };
    let order = turn_list::predict(b);
    b.menu.turn_list.set(&order, targets);
}

/// The finished command goes to the battle; the menu closes.
fn run_command(b: &mut Battle, save: &[u8]) {
    gather(b);
    if save.u32_at(MENU_SETTINGS) & REMEMBER_CURSOR != 0 && b.menu.pending[0] < r::PARTY_SLOTS as u8 {
        memory::keep(b);
    }
    b.menu.finished(b.menu.paid_gil);
    close(b);
}

/// A character's own second command (Defend), taken at once.
fn second_command(b: &mut Battle, slot: u8) -> bool {
    let id = if b.globals.second_command_on {
        b.records.get(usize::from(slot)).u16_at(r::SECOND_COMMAND)
    } else {
        0
    };
    if id == 0 {
        return false;
    }
    let mut record = [0; COMMAND_SIZE];
    record[0] = slot;
    record[3] = 1;
    record.set_u16(8, id);
    record.set_u16(10, command::NONE);
    record.set_u32(0x10, 1 << slot);
    b.menu.pending = record;
    b.menu.finished(0);
    close(b);
    b.menu.slot = None;
    true
}

impl BattleMenu {
    fn finished(&mut self, gil: i32) {
        self.ready = Some((self.pending, gil));
    }
}

/// A battle frame of the menu: the open windows' steps on the pad, then what the help and the turn list show.
pub fn frame(b: &mut Battle, save: &mut [u8], held: u16, pressed: u16, seconds: f32) {
    b.menu.pad.read(held, pressed, seconds);
    b.menu.silent = b.globals.auto_battle;
    b.menu.clock += seconds;
    status::step(b);
    // 891a30 (the Libra window's state, after 891220 in 89ae20).
    libra::frame(b);
    if b.menu.slot.is_none() || b.globals.end_state != super::end_flow::phase::RUNNING {
        return;
    }
    b.menu.marker_turn += 0.104_719_76;
    if b.menu.marker_turn > std::f32::consts::PI {
        b.menu.marker_turn -= std::f32::consts::TAU;
    }
    // (A window opened by one before it takes its first step in the same frame.)
    let mut i = 0;
    while i < b.menu.windows.len() && b.menu.slot.is_some() {
        windows::step(b, save, i);
        i += 1;
    }
    if b.menu.slot.is_some() {
        if b.menu.pad.pressed & pad::HELP != 0 {
            let v = save.u32_at(MENU_SETTINGS) ^ HELP_SHOWN;
            save.set_u32(MENU_SETTINGS, v);
        }
        b.menu.help = view::help_line(b);
        gather(b);
        b.menu.turn_list.step();
    }
    // 891480 (after the help window's control in 89ae20).
    let now = b.menu.clock;
    sensor::frame(b, now);
    // 891580 (the info line, after the sensor window's).
    info_line::frame(b);
    b.menu.pad.clear_presses();
}

/// The finished command (its record and the gil it pays), once.
pub fn take_command(b: &mut Battle) -> Option<(CommandRecord, i32)> {
    b.menu.ready.take()
}

/// Whether the save's settings show the help line.
pub fn help_shown(save: &[u8]) -> bool {
    save.u32_at(MENU_SETTINGS) & HELP_SHOWN != 0
}
