//! The menu's windows: what each kind lists, how it is laid out, and what the pad does in it.

use super::{
    Battle, Combined, Fields, GilInput, back, command, command_use, pad, r, second_command, set_command,
    sound, targets,
};
use crate::battle::command_lists::{self as lists, SIDE_MENU};

/// Where a window stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowStep {
    #[default]
    None,
    /// Just made, or come back to.
    Opening,
    /// Its set-up runs.
    Starting,
    /// Its opening plays.
    Opened,
    /// It is worked with.
    Open,
    /// It goes away.
    Closing,
    Closed,
}

/// What a window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowKind {
    /// The character's main menu.
    #[default]
    Main,
    /// The overdrive menu (opened to the left).
    Overdrive,
    /// The side menu (to the right).
    Side,
    /// A list of commands or items in two columns.
    List,
    /// The aeons to call.
    Summon,
    /// Weapons or armour.
    Equipment,
    /// Who comes in for the character.
    Switch,
    /// The gil to pay.
    Gil,
}

/// A window of the menu.
#[derive(Debug, Clone, Default)]
pub struct Window {
    pub step: WindowStep,
    /// The window's number (what it lists).
    pub number: u16,
    pub kind: WindowKind,
    pub slot: u8,
    /// How many entries are to be chosen, and how many are.
    pub choices: usize,
    pub chosen: usize,
    /// The command it opened for.
    pub command: u16,
    pub cursors: [i16; 4],
    pub picks: [u16; 4],
    /// Its entries (trailing empty ones left out).
    pub entries: Vec<u16>,
    pub columns: i16,
    pub rows: i16,
    /// The first entry shown and the one in front.
    pub top: i16,
    pub cursor: i16,
    /// The targets window: its targets.
    pub targets: Option<u32>,
    pub target_side: i16,
    pub target_mode: i16,
    /// How many target choices the command takes, and how many are made.
    pub target_sets: (i16, i16),
    /// The menu's clock as it opened.
    pub opened: Option<f32>,
}

impl Window {
    fn entry(&self, i: i16) -> u16 {
        usize::try_from(i).ok().and_then(|i| self.entries.get(i)).copied().unwrap_or(command::NONE)
    }

    /// Seconds it has been open.
    pub fn age(&self, clock: f32) -> f32 {
        self.opened.map_or(0.0, |o| clock - o)
    }
}

fn on_field(b: &Battle, s: usize) -> bool {
    let rec = b.records.get(s);
    rec.u8_at(r::IN_BATTLE) != 0
        && rec.u8_at(r::ESCAPED) == 0
        && (rec.u8_at(r::ACTIVE) != 0 || rec.u8_at(r::COUNTS_AS_ACTIVE) != 0)
}

/// The party as the menus list it: the front line on the field, then the others there; with a check of their own.
fn party_where(b: &Battle, also: impl Fn(&Battle, usize) -> bool) -> Vec<u8> {
    let ok = |s: usize| on_field(b, s) && also(b, s);
    let mut list: Vec<u8> =
        b.front_line.iter().copied().filter(|&s| s != 0xff && ok(usize::from(s))).collect();
    for s in 0..r::PARTY_SLOTS {
        if ok(s) && !list.contains(&(s as u8)) {
            list.push(s as u8);
        }
    }
    list
}

pub(super) fn party_list(b: &Battle) -> Vec<u8> {
    party_where(b, |_, _| true)
}

/// Those whose rows the status window shows.
pub(super) fn status_list(b: &Battle) -> Vec<u8> {
    party_where(b, |b, s| b.records.get(s).u8_at(0xdd8) != 0)
}

pub(super) fn enemy_list(b: &Battle) -> Vec<u8> {
    (r::FIRST_MONSTER..r::FIRST_MONSTER + r::MONSTERS).filter(|&s| on_field(b, s)).map(|s| s as u8).collect()
}

/// Who can come in: the reserve in its order, then the other characters, not on the field.
fn reserve_list(b: &Battle) -> Vec<u16> {
    let ok = |s: usize| {
        let rec = b.records.get(s);
        rec.u8_at(r::IN_BATTLE) != 0 && rec.u8_at(r::ACTIVE) == 0 && rec.u8_at(r::ESCAPED) == 0
    };
    let mut list: Vec<u16> = b
        .reserve_order
        .iter()
        .take(0x11)
        .filter(|&&s| s != 0xff && ok(usize::from(s)))
        .map(|&s| u16::from(s))
        .collect();
    for s in 0..8 {
        if ok(s) && !list.contains(&(s as u16)) {
            list.push(s as u16);
        }
    }
    list
}

/// The aeons that can be called (the three sisters as one entry).
fn aeon_list(b: &Battle) -> Vec<u16> {
    let mut list = Vec::new();
    let mut sisters = false;
    for s in 0..r::PARTY_SLOTS {
        let rec = b.records.get(s);
        let flags = rec.u8_at(r::ROM_FLAGS);
        if rec.u8_at(r::IN_BATTLE) == 0 || flags >> 2 & 1 == 0 {
            continue;
        }
        if flags >> 3 & 1 == 0 {
            list.push(s as u16);
        } else if !sisters {
            sisters = true;
            list.push(command::MAGUS_SISTERS);
        }
    }
    list
}

/// A window's entries. Trailing empty ones are left out, save of the item windows (which keep theirs) and the
/// equipment ones (which keep one).
pub(super) fn window_list(b: &Battle, save: &[u8], slot: usize, window: u8) -> Vec<u16> {
    let mut list = match window {
        5 => aeon_list(b),
        6 => return b.item_lists.item.clone(),
        0x11 => b.item_lists.usable.iter().copied().take(0x32).collect::<Vec<u16>>(),
        9 => party_list(b).into_iter().map(u16::from).collect(),
        10 => reserve_list(b),
        0xb => enemy_list(b).into_iter().map(u16::from).collect(),
        0x12 => status_list(b).into_iter().map(u16::from).collect(),
        0x14 => {
            return (0..crate::items::ITEM_SLOTS)
                .map(|i| save.u16_at(crate::items::offset::ITEM_IDS + 2 * i))
                .collect();
        }
        0x15 => vec![0x3121],
        0x16 => vec![0x3122],
        w => match lists::window_list(w) {
            Some(l) => b.command_lists.list(slot, l).to_vec(),
            None => {
                log::error!("GAP: the battle menu's window {w:#x} is not listed");
                Vec::new()
            }
        },
    };
    if window == 0x11 {
        return list;
    }
    while list.last() == Some(&command::NONE) {
        list.pop();
    }
    if list.is_empty() && matches!(window, 7 | 0xf) {
        list.push(command::NONE);
    }
    list
}

/// Set a list window up: its entries, its layout, its kind.
pub(super) fn set_up(b: &mut Battle, save: &[u8], index: usize, number: u8) {
    let slot = usize::from(b.menu.windows[index].slot);
    let entries = window_list(b, save, slot, number);
    let kind = match number {
        0 => WindowKind::Main,
        0xc => WindowKind::Overdrive,
        0xd => WindowKind::Side,
        5 => WindowKind::Summon,
        7 | 0xf => WindowKind::Equipment,
        10 => WindowKind::Switch,
        0x15 | 0x16 => WindowKind::Gil,
        _ => WindowKind::List,
    };
    if kind == WindowKind::Gil {
        let held = save.u32_at(crate::items::offset::GIL) as i32;
        // Spare Change pays a hundred thousand at most.
        let most =
            if b.menu.windows[index].command == command::SPARE_CHANGE { held.min(100_000) } else { held };
        let digits = most.to_string().len() as i16 - 1;
        b.menu.gil = GilInput { digits, digit: 0, held, most, amount: 0 };
        b.menu.paid_gil = 0;
    }
    let m = &mut b.menu;
    let w = &mut m.windows[index];
    w.number = u16::from(number);
    w.kind = kind;
    w.entries = entries;
    w.choices = 1;
    if w.command == command::MIX {
        m.combined = Combined::Mix;
        w.choices = 2;
    }
    if w.command == command::DOUBLECAST {
        m.combined = Combined::Doublecast;
        w.target_sets.0 = 2;
    }
    (w.columns, w.rows) = if kind == WindowKind::List { (2, 3) } else { (1, 3) };
    w.top = 0;
    w.cursor = 0;
}

/// A window's frame.
pub(super) fn step(b: &mut Battle, save: &mut [u8], index: usize) {
    let clock = b.menu.clock;
    let Some(w) = b.menu.windows.get_mut(index) else { return };
    match w.step {
        WindowStep::None | WindowStep::Closed => {}
        WindowStep::Opening => w.step = WindowStep::Starting,
        WindowStep::Starting => {
            w.opened = Some(clock);
            if w.kind == WindowKind::Switch && w.targets.is_none() {
                w.cursor = 0;
                let slot = usize::from(w.slot);
                let entries = window_list(b, save, slot, 10);
                b.menu.windows[index].entries = entries;
            }
            b.menu.windows[index].step = WindowStep::Opened;
        }
        WindowStep::Opened => w.step = WindowStep::Open,
        WindowStep::Open => control(b, save, index),
        WindowStep::Closing => w.step = WindowStep::Closed,
    }
}

fn control(b: &mut Battle, save: &mut [u8], index: usize) {
    let clock = b.menu.clock;
    let w = &b.menu.windows[index];
    if w.targets.is_some() {
        targets::control(b, save, index);
        return;
    }
    let (kind, age) = (w.kind, w.age(clock));
    if kind == WindowKind::Main && std::mem::take(&mut b.menu.opening) {
        b.menu.click(sound::OPEN);
    }
    let wait = match kind {
        WindowKind::Switch | WindowKind::List => 0.3,
        WindowKind::Gil => 0.0,
        _ => 0.45,
    };
    if age < wait {
        return;
    }
    // Auto Battle presses for the player: the overdrive window is left to the right (8a22f0), the side window to
    // the left (8a2690), the others (lists, switch, gil) cancelled (89cde0, 89d610, 8a2160, 8a87d0); the main
    // window has its own (89c900: [`main`]).
    if b.globals.auto_battle {
        let forced = match kind {
            WindowKind::Main => None,
            WindowKind::Overdrive => Some(pad::RIGHT),
            WindowKind::Side => Some(pad::LEFT),
            // (8a87d0: Yojimbo, slot 0xe, is paid 1 gil; the other gil windows are left.)
            WindowKind::Gil if b.menu.windows[index].slot == 0xe => {
                b.menu.gil.amount = 1;
                Some(pad::CONFIRM)
            }
            _ => Some(pad::CANCEL),
        };
        if let Some(p) = forced {
            b.menu.pad.pressed = p;
            b.menu.pad.repeat = p;
        }
    }
    match kind {
        WindowKind::Main => main(b, save, index),
        WindowKind::Overdrive | WindowKind::Side => side(b, save, index, kind),
        WindowKind::Switch => switch(b, save, index),
        WindowKind::Gil => gil(b, save, index),
        WindowKind::List | WindowKind::Summon | WindowKind::Equipment => list(b, save, index),
    }
}

/// Keep the cursor on the entries after it moved by rows.
fn keep_in(w: &mut Window) {
    let total = w.entries.len() as i16;
    if w.cursor < 0 {
        w.cursor += w.columns;
    }
    if w.cursor >= total {
        if (total - 1) / w.columns < w.cursor / w.columns {
            w.cursor -= w.columns;
        } else {
            w.cursor = total - 1;
        }
    }
}

/// The front entry is the window's current choice.
fn note_choice(w: &mut Window) {
    let (entry, cursor) = (w.entry(w.cursor), w.cursor);
    if let Some(p) = w.picks.get_mut(w.chosen) {
        *p = entry;
    }
    if let Some(c) = w.cursors.get_mut(w.chosen) {
        *c = cursor;
    }
}

/// Scroll so that the cursor is shown.
fn scroll(w: &mut Window) {
    let (total, columns, rows) = (w.entries.len() as i16, w.columns, w.rows);
    if w.cursor < w.top {
        w.top -= columns;
    }
    if w.top + columns * rows <= w.cursor {
        w.top += columns;
    }
    w.top = if columns * rows < total {
        let most = ((total + columns - 1) / columns - rows) * columns;
        if w.top <= most { w.top.max(0) } else { most }
    } else {
        0
    };
}

/// Take the front entry: the window's next choice, or the command goes on. Whether it could be taken.
fn choose(b: &mut Battle, save: &[u8], index: usize) -> bool {
    let w = &mut b.menu.windows[index];
    note_choice(w);
    w.chosen += 1;
    let (slot, entry) = (w.slot, w.entry(w.cursor));
    if w.chosen < w.choices {
        b.menu.first_item = w.picks[0];
        return true;
    }
    set_command(b, save, slot, entry)
}

/// Undo the window's last choice, if one of several is made.
fn unchoose(b: &mut Battle, index: usize) -> bool {
    let w = &mut b.menu.windows[index];
    if w.chosen == 0 {
        return false;
    }
    if let Some(p) = w.picks.get_mut(w.chosen) {
        *p = command::NONE;
    }
    if let Some(c) = w.cursors.get_mut(w.chosen) {
        *c = 0xff;
    }
    w.chosen -= 1;
    w.cursor = w.cursors[w.chosen];
    b.menu.first_item = 0;
    b.menu.click(sound::BACK);
    true
}

fn go_back(b: &mut Battle, n: u32) {
    if b.menu.current.is_some_and(|c| c > 0) {
        back(b);
        b.menu.click(n);
    }
}

/// The character cannot be switched out.
fn stays(b: &Battle, slot: u8) -> bool {
    b.tables
        .as_ref()
        .and_then(|t| crate::battle::kernel_record(&t.ply_rom, u32::from(slot)))
        .is_some_and(|k| k.bytes.u8_at(0x10) >> 2 & 1 != 0)
}

/// Defend, at once (true: taken).
fn defend(b: &mut Battle, slot: u8) -> bool {
    if second_command(b, slot) {
        b.menu.click(sound::MOVE);
        return true;
    }
    b.menu.click(sound::REFUSED);
    false
}

/// The switch window.
fn open_switch(b: &mut Battle, save: &[u8], slot: u8) {
    let opened = !stays(b, slot) && set_command(b, save, slot, command::SWITCH);
    b.menu.click(if opened { sound::MOVE } else { sound::REFUSED });
}

/// The side window, when it has entries.
fn open_side(b: &mut Battle, save: &[u8], slot: u8) {
    let any = b.command_lists.list(usize::from(slot), SIDE_MENU).iter().any(|&e| e != command::NONE);
    if any {
        set_command(b, save, slot, command::SIDE);
    }
    b.menu.click(if any { sound::MOVE } else { sound::REFUSED });
}

fn main(b: &mut Battle, save: &[u8], index: usize) {
    let slot = b.menu.windows[index].slot;
    let auto = b.globals.auto_battle;
    // Auto Battle (89c900): Defend after a command that came to nothing (DAT 133d6ec), else (below) Attack.
    if auto && b.globals.command_dropped {
        b.menu.pad.pressed = pad::DEFEND;
    }
    let (mut pressed, repeat) = (b.menu.pad.pressed, b.menu.pad.repeat);
    if pressed & pad::DEFEND != 0 && defend(b, slot) {
        return;
    }
    if pressed & pad::SWITCH != 0 {
        open_switch(b, save, slot);
        return;
    }
    if pressed & pad::LEFT != 0 && super::overdrive_bits(b, save, usize::from(slot)) != 0 {
        set_command(b, save, slot, command::OVERDRIVE);
        b.menu.click(sound::MOVE);
        return;
    }
    if pressed & pad::RIGHT != 0 {
        open_side(b, save, slot);
        return;
    }
    let w = &mut b.menu.windows[index];
    let before = w.cursor;
    if repeat & pad::UP != 0 {
        w.cursor -= w.columns;
    }
    if repeat & pad::DOWN != 0 {
        w.cursor += w.columns;
    }
    keep_in(w);
    note_choice(w);
    if auto {
        // The cursor back on the first entry (Attack), refused → Auto Battle off (7871f0), confirmed.
        if w.cursor > 0 {
            w.cursor = 0;
            note_choice(w);
        }
        if command_use(b, save, usize::from(slot), command::ATTACK).refused() {
            b.globals.auto_battle_refused = true;
        }
        pressed = pad::CONFIRM;
    }
    let w = &mut b.menu.windows[index];
    if pressed & pad::CANCEL != 0 {
        if !unchoose(b, index) {
            go_back(b, sound::BACK);
        }
        return;
    }
    if pressed & pad::CONFIRM != 0 {
        let pick = w.picks[w.chosen.min(3)];
        let refused = command_use(b, save, usize::from(slot), pick).refused();
        let taken = !refused && choose(b, save, index);
        b.menu.click(if taken { sound::MOVE } else { sound::REFUSED });
        return;
    }
    scroll(w);
    if w.cursor != before {
        note_choice(w);
        b.menu.click(sound::MOVE);
    }
}

fn side(b: &mut Battle, save: &[u8], index: usize, kind: WindowKind) {
    let slot = b.menu.windows[index].slot;
    let (pressed, repeat) = (b.menu.pad.pressed, b.menu.pad.repeat);
    let leave = if kind == WindowKind::Overdrive { pad::RIGHT } else { pad::LEFT };
    if pressed & pad::CONFIRM != 0 {
        let w = &b.menu.windows[index];
        let pick = w.picks[w.chosen.min(3)];
        let refused = command_use(b, save, usize::from(slot), pick).refused();
        let taken = !refused && choose(b, save, index);
        b.menu.click(if taken { sound::MOVE } else { sound::REFUSED });
        return;
    }
    if pressed & pad::DEFEND != 0 && defend(b, slot) {
        return;
    }
    if pressed & pad::SWITCH != 0 {
        open_switch(b, save, slot);
        return;
    }
    if pressed & leave != 0 {
        if !unchoose(b, index) {
            go_back(b, sound::MOVE);
        }
        return;
    }
    let w = &mut b.menu.windows[index];
    let before = w.cursor;
    if repeat & pad::UP != 0 {
        w.cursor -= w.columns;
    }
    if repeat & pad::DOWN != 0 {
        w.cursor += w.columns;
    }
    keep_in(w);
    note_choice(w);
    scroll(w);
    if w.cursor != before {
        b.menu.click(sound::MOVE);
    }
}

fn list(b: &mut Battle, save: &[u8], index: usize) {
    let slot = b.menu.windows[index].slot;
    let (held, pressed, repeat) = (b.menu.pad.held, b.menu.pad.pressed, b.menu.pad.repeat);
    let first = b.menu.current == Some(0);
    if first && pressed & pad::DEFEND != 0 && defend(b, slot) {
        return;
    }
    if pressed & pad::SWITCH != 0 {
        if first {
            open_switch(b, save, slot);
        } else {
            b.menu.click(sound::REFUSED);
        }
        return;
    }
    if first {
        if pressed & pad::LEFT != 0 && super::overdrive_bits(b, save, usize::from(slot)) != 0 {
            set_command(b, save, slot, command::OVERDRIVE);
            b.menu.click(sound::MOVE);
            return;
        }
        if pressed & pad::RIGHT != 0 {
            open_side(b, save, slot);
            return;
        }
    }
    let w = &mut b.menu.windows[index];
    let before = w.cursor;
    let both = |d: u16| held & d == d;
    let diagonal = both(0x9000) || both(0x3000) || both(0xc000) || both(0x6000);
    if !diagonal {
        match repeat {
            pad::UP => w.cursor -= w.columns,
            pad::DOWN => w.cursor += w.columns,
            pad::LEFT => w.cursor -= 1,
            pad::RIGHT => w.cursor += 1,
            _ => {}
        }
        match repeat {
            pad::UP | pad::DOWN => keep_in(w),
            pad::LEFT | pad::RIGHT => w.cursor = w.cursor.max(0).min(w.entries.len() as i16 - 1),
            _ => {}
        }
    }
    note_choice(w);
    if pressed & pad::CANCEL != 0 {
        if !unchoose(b, index) {
            go_back(b, sound::BACK);
        }
        return;
    }
    if pressed & pad::CONFIRM != 0 {
        let pick = w.picks[w.chosen.min(3)];
        let refused = command_use(b, save, usize::from(slot), pick).refused();
        let taken = !refused && choose(b, save, index);
        b.menu.click(if taken { sound::MOVE } else { sound::REFUSED });
        return;
    }
    scroll(w);
    if w.cursor != before {
        note_choice(w);
        b.menu.click(sound::MOVE);
    }
}

fn switch(b: &mut Battle, save: &[u8], index: usize) {
    let (held, pressed, repeat) = (b.menu.pad.held, b.menu.pad.pressed, b.menu.pad.repeat);
    let w = &mut b.menu.windows[index];
    let (before, total) = (w.cursor, w.entries.len() as i16);
    // (The shoulder buttons move too; both ways at once do nothing.)
    if held & 0x4004 == 0 || held & 0x1001 == 0 {
        if !(held & pad::DOWN != 0 && held & 4 != 0) && repeat & (pad::DOWN | 4) != 0 {
            w.cursor += 1;
        }
        if !(held & pad::UP != 0 && held & 1 != 0) && repeat & (pad::UP | 1) != 0 {
            w.cursor -= 1;
        }
    }
    if w.cursor >= total {
        w.cursor = 0;
    }
    if w.cursor < 0 {
        w.cursor = total - 1;
    }
    note_choice(w);
    if w.cursor != before {
        b.menu.click(sound::MOVE);
        return;
    }
    let (slot, pick) = (w.slot, w.picks[0]);
    if pressed & pad::CANCEL != 0 {
        go_back(b, sound::BACK);
    } else if pressed & pad::CONFIRM != 0 {
        if command_use(b, save, usize::from(slot), pick).refused() {
            b.menu.click(sound::REFUSED);
            return;
        }
        set_command(b, save, slot, pick);
        b.menu.click(sound::MOVE);
    }
}

fn gil(b: &mut Battle, save: &[u8], index: usize) {
    let keys = b.menu.pad.repeat;
    let g = &mut b.menu.gil;
    let mut moved = 0;
    if keys & pad::LEFT != 0 {
        g.digit += 1;
        moved += 1;
    }
    if keys & pad::RIGHT != 0 {
        g.digit -= 1;
        moved += 1;
    }
    if g.digit < 0 {
        g.digit = g.digits;
    } else if g.digit > g.digits {
        g.digit = 0;
    }
    let step = 10i32.pow(g.digit.clamp(0, 8) as u32);
    if keys & pad::UP != 0 {
        moved += i32::from(g.amount < g.most);
        g.amount += step;
    }
    if keys & pad::DOWN != 0 {
        moved += i32::from(g.amount > 0);
        g.amount -= step;
    }
    g.amount = g.amount.min(g.most).max(0);
    let amount = g.amount;
    for _ in 0..moved {
        b.menu.click(sound::MOVE);
    }
    if keys & pad::CONFIRM != 0 {
        let w = &b.menu.windows[index];
        let (slot, entry) = (w.slot, w.entry(0));
        if !set_command(b, save, slot, entry) {
            b.menu.click(sound::REFUSED);
            return;
        }
        b.menu.paid_gil = amount;
        b.menu.click(sound::MOVE);
    } else if keys & pad::CANCEL != 0 {
        b.menu.paid_gil = 0;
        go_back(b, sound::BACK);
    }
}
