//! The Abilities screen (menu module 2, c5a320: update 8c60b0, draw 8c64a0, open 8c6520, sleep 8c66c0).
//!
//! The character's plate over the abilities it has learned from the status table's lists 0x40, 0x41, 0x44 and
//! 0x45 (CheckPlayerAbilityRecoverHPUseMP), two a row, each with its MP cost; those that may be used outside battle
//! with the MP for them may be chosen. L1 / R1 change the character (each keeps its place in the list). A healing
//! ability goes to the target window and heals there for its MP, again while the MP lasts.

use super::items::{ListEntryView, ListView, TargetRow, TargetView};
use super::tables::MenuTables;
use super::widgets::{ListWindow, TargetWindow, WindowAsk};
use super::{PartyList, pad, record_at, sound, u8_at, u32_at};
use crate::battle::menu::MenuPad;
use crate::battle::{BattleTables, kernel_record};

/// The status table's lists the screen shows (in the table's order).
const LISTS: [u8; 4] = [0x40, 0x41, 0x44, 0x45];

/// A command record's bytes (command.bin).
mod command {
    pub const ICON: usize = 0x14;
    pub const RANGE: usize = 0x1a;
    /// 0x80 aeons, 0x40 characters (usable outside battle).
    pub const TARGETS: usize = 0x22;
    pub const RESTORES: usize = 0x23;
    pub const MP_COST: usize = 0x25;
    pub const HEAL_KIND: usize = 0x28;
    pub const HEAL: usize = 0x2a;
}

/// The item healing the whole party reads (CheckPlayerItemRecoverUseNum: the game hands it the command's id).
const ITEM_HEAL_KIND: usize = 0x28;
const ITEM_HEAL: usize = 0x2a;

const HEALED: u32 = 0x62;

fn byte(r: &[u8], at: usize) -> u8 {
    r.get(at).copied().unwrap_or(0)
}

fn record(t: &aerugo_formats::KernelTable, id: u16) -> &[u8] {
    kernel_record(t, u32::from(id) & 0xfff).map_or(&[], |k| k.bytes)
}

/// An ability of the list: its command, whether it may be chosen now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ability {
    pub id: u16,
    pub enabled: bool,
}

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum AbilitiesAsk {
    Play(u32),
    Help(Option<super::HelpRef>),
    End,
}

/// The Abilities module.
#[derive(Debug, Clone, PartialEq)]
pub struct Abilities {
    state: u8,
    pub list: Option<ListWindow>,
    pub target: Option<TargetWindow>,
    /// The list (DAT 1597770 for kind 2) and the first that may be chosen (186a3b0).
    pub entries: Vec<Ability>,
    /// Each character's place in the list (186a3b4 cursor, 186a3c4 column, 186a3d4 top).
    places: [(i16, i32, i16); 8],
    /// The ability being used (186a3a8), what it restores, for one, whom it may be used on; the target windows'
    /// cursors.
    ability: u16,
    restores: u8,
    single: bool,
    usable: u32,
    remembered: [u8; 2],
}

/// CheckPlayerAbilityRecoverHPUseMP: the character's learned abilities of the lists; those usable outside battle
/// with MP enough enabled; the first enabled.
fn learned(menu: &MenuTables, t: &BattleTables, save: &[u8], chr: u8) -> (Vec<Ability>, Option<usize>) {
    let mp = u32_at(save, record_at(chr) + super::record::MP) as i32;
    let mut out = Vec::new();
    let mut first = None;
    for e in menu.status_lists.chunks_exact(4).take_while(|e| e[0] != 0xff) {
        if e[1] != 0 || !LISTS.contains(&e[0]) {
            continue;
        }
        let id = u16::from_le_bytes([e[2], e[3]]);
        if !crate::stats::has_command(save, usize::from(chr), u32::from(id)) {
            continue;
        }
        let r = record(&t.command, id);
        let enabled = byte(r, command::TARGETS) & 0x40 != 0 && mp >= i32::from(byte(r, command::MP_COST));
        if enabled && first.is_none() {
            first = Some(out.len());
        }
        out.push(Ability { id, enabled });
    }
    (out, first)
}

/// 8a9ad0: a row's character.
fn row(party: &PartyList, choosable: usize, i: usize) -> u8 {
    party.list.get(i.min(choosable.saturating_sub(1))).copied().unwrap_or(0)
}

fn current(party: &PartyList, choosable: usize) -> u8 {
    row(party, choosable, party.current)
}

impl Abilities {
    /// 8c6520: the list, each character's place on its first ability that may be chosen.
    pub fn open(
        menu: &MenuTables,
        t: &BattleTables,
        save: &[u8],
        party: &PartyList,
        choosable: usize,
    ) -> Abilities {
        let mut list = ListWindow::new(2, 0);
        list.checked = true;
        list.again();
        let mut places = [(0i16, 0i32, 0i16); 8];
        let mut rows = [0u16; 8];
        let mut counts = [0i32; 8];
        for chr in 0..8u8 {
            let (entries, first) = learned(menu, t, save, chr);
            let first = first.unwrap_or(0) as i16;
            let n = entries.len() as i32;
            let total = ((n + 1) / 2) as i16;
            let mut top = first / 2 - (list.visible >> 1) as i16 + 1;
            if i32::from(total) - i32::from(list.visible) <= i32::from(top) {
                top = total - list.visible as i16;
            }
            places[usize::from(chr)] = (first / 2, i32::from(first & 1), top.max(0));
            rows[usize::from(chr)] = total as u16;
            counts[usize::from(chr)] = n;
        }
        let chr = usize::from(current(party, choosable));
        let (entries, _) = learned(menu, t, save, chr as u8);
        list.cursor = places[chr].0;
        list.columns[0] = places[chr].1;
        list.top = places[chr].2;
        list.next_top = list.top;
        list.rows = rows[chr];
        list.count = counts[chr];
        Abilities {
            state: 0,
            list: Some(list),
            target: None,
            entries,
            places,
            ability: 0,
            restores: 0,
            single: false,
            usable: 0,
            remembered: [0; 2],
        }
    }

    fn help(&self) -> Option<super::HelpRef> {
        let w = self.list.as_ref()?;
        let i = usize::try_from(w.entry()).ok()?;
        self.entries.get(i).map(|a| super::HelpRef::CommandHelp(a.id))
    }

    /// The list (update group 0) before the modules.
    pub fn windows_first(&mut self, input: &MenuPad, out: &mut Vec<AbilitiesAsk>) {
        let entries = self.entries.clone();
        let mut asks = Vec::new();
        if let Some(w) = self.list.as_mut() {
            w.update(input, &|i| entries.get(i as usize).is_some_and(|e| e.enabled), &mut asks);
        }
        let help = self.help();
        self.relay(asks, help, out);
    }

    /// The target window (update group 1) after them.
    pub fn windows_after(&mut self, input: &MenuPad, choosable: usize, out: &mut Vec<AbilitiesAsk>) {
        let mut asks = Vec::new();
        let (single, usable) = (self.single, self.usable);
        if let Some(w) = self.target.as_mut() {
            let count = if w.aeons { 0 } else { choosable as i32 };
            let slot = usize::from(w.aeons);
            w.update(input, (single, usable, count), &mut self.remembered[slot], &mut asks);
        }
        self.relay(asks, None, out);
    }

    fn relay(&self, asks: Vec<WindowAsk>, help: Option<super::HelpRef>, out: &mut Vec<AbilitiesAsk>) {
        for a in asks {
            match a {
                WindowAsk::Play(n) => out.push(AbilitiesAsk::Play(n)),
                WindowAsk::Help => out.push(AbilitiesAsk::Help(help)),
                WindowAsk::Turn(_) => {}
            }
        }
    }

    /// 8c6bc0: what the ability restores, for one or all, whom it may be used on; whether its targets are aeons.
    fn prepare(&mut self, t: &BattleTables, save: &[u8], party: &PartyList, choosable: usize) -> bool {
        let r = record(&t.command, self.ability);
        self.restores = match byte(r, command::RESTORES) {
            2 => 1,
            3 => 2,
            _ => 0,
        };
        let range = u16::from_le_bytes([byte(r, command::RANGE), byte(r, command::RANGE + 1)]) >> 2 & 3;
        self.single = !matches!(range, 1 | 2);
        let mut mask = 0u32;
        let aeons = byte(r, command::TARGETS) & 0x80 != 0;
        if byte(r, command::TARGETS) & 0x40 != 0 {
            for i in 0..choosable {
                if super::items::may_use(self.restores, save, row(party, choosable, i)) {
                    mask |= 1 << i;
                }
            }
            self.usable = mask;
            return false;
        }
        self.usable = mask;
        aeons
    }

    /// 8c6d00: the ability heals the one chosen (by the caster's numbers), or all (the game reads the item table
    /// with the command's id for them).
    #[allow(clippy::too_many_arguments)]
    fn heal(
        &self,
        t: &BattleTables,
        save: &mut [u8],
        party: &PartyList,
        choosable: usize,
        target: u8,
        caster: u8,
    ) {
        let r = record(&t.command, self.ability);
        let heal = |save: &mut [u8], chr: u8, amount: i32| {
            let rec = record_at(chr);
            let most = u32_at(save, rec + super::record::MAX_HP) as i32;
            let v = (u32_at(save, rec + super::record::HP) as i32 + amount).min(most);
            if let Some(b) = save.get_mut(rec + super::record::HP..rec + super::record::HP + 4) {
                b.copy_from_slice(&(v as u32).to_le_bytes());
            }
            if v != 0
                && let Some(b) = save.get_mut(rec + 0x3d)
            {
                *b = 0;
            }
        };
        if self.single {
            let amount = amount(byte(r, command::HEAL_KIND), byte(r, command::HEAL), save, caster);
            heal(save, target, amount);
            return;
        }
        let item = record(&t.items, self.ability);
        let (kind, value) = (byte(item, ITEM_HEAL_KIND), byte(item, ITEM_HEAL));
        if byte(r, command::TARGETS) & 0x40 != 0 {
            for i in 0..choosable {
                let chr = row(party, choosable, i);
                let a = amount(kind, value, save, chr);
                heal(save, chr, a);
            }
        }
    }

    /// A frame of the update (8c60b0).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        menu: &MenuTables,
        t: &BattleTables,
        save: &mut [u8],
        party: &mut PartyList,
        choosable: usize,
        input: &MenuPad,
        turn: &mut i8,
        out: &mut Vec<AbilitiesAsk>,
    ) {
        let (held, rep) = (input.held, input.repeat);
        loop {
            match self.state {
                0 => {
                    self.state = 1;
                    return;
                }
                1 => {
                    self.state = 2;
                    return;
                }
                2 | 3 => {
                    if self.state == 3
                        && let Some(w) = self.list.as_mut()
                    {
                        w.again();
                    }
                    self.state = 4;
                    return;
                }
                4 => {
                    let Some(w) = &self.list else { return };
                    if w.result > 0 {
                        self.state = 7;
                        return;
                    }
                    if w.result < 0 {
                        self.list = None;
                        self.state = 5;
                        return;
                    }
                    if choosable < 2 {
                        return;
                    }
                    let back = rep & pad::L1 != 0 && held == pad::L1;
                    let on = !back && rep & pad::R1 != 0 && held == pad::R1;
                    if !back && !on {
                        return;
                    }
                    out.push(AbilitiesAsk::Play(sound::BACK));
                    let chr = usize::from(current(party, choosable));
                    self.places[chr] = (w.cursor, w.columns[0], w.top);
                    if back {
                        party.current = if party.current == 0 { choosable - 1 } else { party.current - 1 };
                        *turn = -1;
                    } else {
                        party.current = if party.current + 1 >= choosable { 0 } else { party.current + 1 };
                        *turn = 1;
                    }
                    let chr = usize::from(current(party, choosable));
                    let (entries, _) = learned(menu, t, save, chr as u8);
                    self.entries = entries;
                    let n = self.entries.len() as i32;
                    if let Some(w) = self.list.as_mut() {
                        w.rows = ((n + 1) / 2) as u16;
                        w.count = n;
                        let (cursor, column, top) = self.places[chr];
                        if cursor >= 0 {
                            w.cursor = cursor;
                            w.columns[0] = column;
                            w.top = top;
                            w.next_top = top;
                        }
                    }
                    let help = self.help();
                    out.push(AbilitiesAsk::Help(help));
                    return;
                }
                5 => self.state = 6,
                6 => self.state = 0x10,
                7 => {
                    let Some(e) =
                        self.list.as_ref().and_then(|w| self.entries.get(w.entry().max(0) as usize))
                    else {
                        return;
                    };
                    self.ability = e.id;
                    let aeons = self.prepare(t, save, party, choosable);
                    let side = if self.list.as_ref().is_some_and(|w| w.columns[0] != 0) { 1 } else { 2 };
                    self.target = Some(TargetWindow::new(
                        aeons,
                        self.restores,
                        side,
                        self.remembered[usize::from(aeons)],
                    ));
                    self.state = 8;
                    return;
                }
                10 => {
                    if let Some(w) = self.target.as_mut() {
                        w.again();
                    }
                    self.state = 0xb;
                    return;
                }
                8 | 9 => {
                    self.state = 0xb;
                    return;
                }
                0xb => {
                    let Some(w) = &self.target else { return };
                    if w.result > 0 {
                        self.state = 0xc;
                        return;
                    }
                    if w.result < 0 {
                        self.state = 0xe;
                    }
                    return;
                }
                0xc | 0xd => {
                    let caster = current(party, choosable);
                    let rec = record_at(caster);
                    let cost = i32::from(byte(record(&t.command, self.ability), command::MP_COST));
                    let left = u32_at(save, rec + super::record::MP) as i32 - cost;
                    if let Some(b) = save.get_mut(rec + super::record::MP..rec + super::record::MP + 4) {
                        b.copy_from_slice(&(left as u32).to_le_bytes());
                    }
                    let target = self.target.as_ref().map_or(caster, |w| {
                        if w.aeons { 0 } else { row(party, choosable, w.cursor.max(0) as usize) }
                    });
                    if matches!(self.restores, 0 | 2) {
                        out.push(AbilitiesAsk::Play(HEALED));
                        self.heal(t, save, party, choosable, target, caster);
                    }
                    let (entries, _) = learned(menu, t, save, caster);
                    self.entries = entries;
                    if left < cost {
                        self.state = 0xe;
                    } else {
                        self.prepare(t, save, party, choosable);
                        self.state = 10;
                    }
                }
                0xe => {
                    self.target = None;
                    self.state = 0xf;
                    return;
                }
                0xf => {
                    self.state = 3;
                    return;
                }
                0x10..=0x12 => {
                    // switchD_008d9622::caseD_8aad70(2) (its sleep lets the windows go), the top menu wakes.
                    self.list = None;
                    self.target = None;
                    self.state = 0x13;
                    out.push(AbilitiesAsk::End);
                    return;
                }
                _ => return,
            }
        }
    }

    pub fn view(&self, t: &BattleTables, save: &[u8], party: &PartyList, choosable: usize) -> AbilitiesView {
        let chr = current(party, choosable);
        let list = self.list.as_ref().map(|w| ListView {
            kind: 2,
            entries: self
                .entries
                .iter()
                .map(|a| {
                    let k = kernel_record(&t.command, u32::from(a.id) & 0xfff);
                    let r = record(&t.command, a.id);
                    Some(ListEntryView {
                        icon: byte(r, command::ICON),
                        name: k.and_then(|k| t.command.text(&k, 0)).unwrap_or_default().to_vec(),
                        count: Some(byte(r, command::MP_COST)),
                        enabled: a.enabled,
                    })
                })
                .collect(),
            top: w.top,
            next_top: w.next_top,
            scroll: w.scroll,
            visible: w.visible,
            rows: w.rows,
            cursor: w.cursor,
            columns: w.columns,
            picked: w.picked,
            picks: w.picks,
            result: w.result,
            count: w.count,
            low: true,
        });
        let target = self.target.as_ref().map(|w| {
            let n = if w.aeons { 0 } else { choosable };
            TargetView {
                rows: (0..n)
                    .map(|i| {
                        let c = row(party, choosable, i);
                        let rec = record_at(c);
                        let (hp, max_hp) = (
                            u32_at(save, rec + super::record::HP) as i32,
                            u32_at(save, rec + super::record::MAX_HP) as i32,
                        );
                        let mp = w.restores == 1;
                        let value = if mp {
                            (
                                u32_at(save, rec + super::record::MP) as i32,
                                u32_at(save, rec + super::record::MAX_MP) as i32,
                            )
                        } else {
                            (hp, max_hp)
                        };
                        TargetRow {
                            name: super::character_name(save, c),
                            colour: if self.usable & 1 << i == 0 {
                                crate::menu_text::colour::GREY
                            } else {
                                super::name_colour(save, c, hp, max_hp)
                            },
                            value,
                        }
                    })
                    .collect(),
                mp: w.restores == 1,
                side: w.side,
                way: w.way,
                step: w.step,
                cursor: w.cursor,
                single: self.single,
                usable: self.usable,
                low: true,
            }
        });
        AbilitiesView { plate: super::status::player_plate(t, save, party, chr), list, target }
    }
}

/// 8c6920 / CheckPlayerItemRecoverUseNum: how much it heals (6 by 50s, 7 by the magic of whom it reads, 8 by
/// sixteenths of the most HP).
fn amount(kind: u8, value: u8, save: &[u8], chr: u8) -> i32 {
    let v = i32::from(value);
    let rec = record_at(chr);
    match kind {
        6 => v * 50,
        7 => (i32::from(u8_at(save, rec + 0x31)) + v) / 2 * v,
        8 => u32_at(save, rec + super::record::MAX_HP) as i32 * v / 16,
        _ => 0,
    }
}

/// What the Abilities screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct AbilitiesView {
    pub plate: super::status::PlayerPlate,
    pub list: Option<ListView>,
    pub target: Option<TargetView>,
}

impl super::draw::Draw<'_, '_> {
    /// 8c64a0 (the ground, the character's plate), then the list (group 1) and the target window (group 2).
    pub(super) fn abilities(&mut self, v: &AbilitiesView) {
        use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};
        self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], 0x8080_8080, 0x8080_8080);
        self.player_plate(&v.plate, hx(210.0), hy(165.0));
        self.c.finish();
        if let Some(l) = &v.list {
            self.list_window(l, 2);
        }
        if let Some(t) = &v.target {
            self.targets(t);
        }
    }
}
