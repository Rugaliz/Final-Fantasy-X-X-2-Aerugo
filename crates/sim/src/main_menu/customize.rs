//! The Customize screen (menu module 9: update 8d5540, draw 8d55c0, open 8d55e0, sleep 8d5650).
//!
//! The equipment list (8d6d60: every record in its order, up to the last in use; update 8d5830, draw 8d6860) shows
//! the piece under the cursor's slots and its owner; a piece with a free last slot (8d5750) opens the list of what
//! it may be given (8d6ce0: 8c2390 mode 5 of kaizou, the recipes for weapons or armour); a recipe that fits asks
//! first (summon_txt 0x21) and then puts the ability in the first free slot, uses the items, names the piece again
//! (7993b0) and says so (0x1e, or 0x1f when the name changed).

use aerugo_formats::KernelTable;

use super::equip::YesNo;
use super::widgets::{FileList, WindowAsk};
use super::{FULL, HelpRef, sound};
use crate::items::EQUIPMENT_SIZE;

/// summon_txt's texts the screen shows.
mod text {
    pub const YES: u32 = 0xb;
    pub const NO: u32 = 0xc;
    pub const ASK: u32 = 0x21;
    pub const DONE: u32 = 0x1e;
    pub const RENAMED: u32 = 0x1f;
    pub const NO_SLOT: u32 = 0x1b;
    pub const CANNOT: u32 = 0x1a;
    pub const TOO_FEW: u32 = 6;
    pub const HAS_BETTER: u32 = 0x1d;
    pub const OTHER: u32 = 0x1c;
}

/// The recipes' kinds (8c2390 mode 5).
pub mod kind {
    pub const FITS: u8 = 0xb;
    pub const SAME: u8 = 0xc;
    pub const TOO_FEW: u8 = 0xe;
    pub const HAS_BETTER: u8 = 0xf;
    pub const NO_SLOT: u8 = 0x10;
    /// The rows of recipes whose items none are held (blank, at the end).
    pub const BLANK: u8 = 0x11;
}

/// The sound of a piece customized.
const DONE_SOUND: u32 = 0x63;
/// mmain_txt's Customize command (its help: TkMenuMainHelp(7)).
const COMMAND_HELP: u8 = 7;

/// An entry of the recipe list (1597770 by mode 5): the ability, its kind, its kaizou row (0xff blank).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Recipe {
    pub ability: u16,
    pub kind: u8,
    pub row: u8,
}

fn u16_of(r: &[u8], at: usize) -> u16 {
    r.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn record(save: &[u8], id: u16) -> Option<[u8; EQUIPMENT_SIZE]> {
    let at = crate::stats::equipment_at(u32::from(id))?;
    save.get(at..at + EQUIPMENT_SIZE)?.try_into().ok()
}

/// 8bf720: the piece's last slot is free.
fn last_slot_free(r: &[u8; EQUIPMENT_SIZE]) -> bool {
    let a = u16_of(r, 0xc + usize::from(r[0xb]) * 2);
    a == 0xff || a == 0
}

/// 8d5750: the piece may be customized (`any`: only in use and not hidden).
fn customizable(save: &[u8], id: u16, any: bool) -> bool {
    let Some(r) = record(save, id) else { return false };
    if r[2] == 0 || r[3] & 2 != 0 {
        return false;
    }
    if any {
        return true;
    }
    r[3] & 0xc == 0 && last_slot_free(&r)
}

/// An ability's group, level and kind in its group (a_ability +0x69 / +0x6a / +0x6b).
fn ability_group(t: &KernelTable, id: u16) -> (u8, u8, u8) {
    crate::battle::kernel_record(t, u32::from(id) & 0xfff).map_or((0, 0, 0), |k| {
        (
            k.bytes.get(0x69).copied().unwrap_or(0),
            k.bytes.get(0x6a).copied().unwrap_or(0),
            k.bytes.get(0x6b).copied().unwrap_or(0),
        )
    })
}

/// 8c2390 mode 5: the recipes for the piece (kaizou rows: +0 weapons 1 / armour 2, +2 the ability, +4 the item, +6
/// how many) with their kinds; the recipes of items none are held come last as blanks.
pub fn recipes(
    kaizou: &KernelTable,
    abilities: &KernelTable,
    save: &[u8],
    piece: &[u8; EQUIPMENT_SIZE],
) -> Vec<Recipe> {
    let bit = if piece[5] != 0 { 2 } else { 1 };
    let has: Vec<(u8, u8, u8)> = (0..4)
        .map(|k| u16_of(piece, 0xe + k * 2))
        .filter(|&a| a != 0 && a != 0xff)
        .map(|a| ability_group(abilities, a))
        .collect();
    let any_top = has.iter().any(|h| h.2 == 0xff);
    let mut out = Vec::new();
    let mut blanks = 0;
    for (i, r) in kaizou.records().map(|r| r.bytes).enumerate() {
        if r.first().copied().unwrap_or(0) & bit == 0 {
            continue;
        }
        let ability = u16_of(r, 2);
        let held = crate::items::item_count(save, u16_of(r, 4));
        if held == 0 {
            blanks += 1;
            continue;
        }
        let (group, level, sub) = ability_group(abilities, ability);
        let mut kind = kind::FITS;
        for h in &has {
            if h.0 == group {
                if level < h.1 {
                    kind = kind::HAS_BETTER;
                }
                if h.1 == level {
                    kind = if h.2 != sub { kind::HAS_BETTER } else { kind::SAME };
                }
            }
            if any_top && sub == 0xfe {
                kind = kind::HAS_BETTER;
            }
        }
        if kind == kind::FITS && held < r.get(6).copied().unwrap_or(0) {
            kind = kind::TOO_FEW;
        }
        if !last_slot_free(piece) {
            kind = kind::NO_SLOT;
        }
        out.push(Recipe { ability, kind, row: i as u8 });
    }
    out.extend((0..blanks).map(|_| Recipe { ability: 0, kind: kind::BLANK, row: 0xff }));
    if out.is_empty() {
        out.push(Recipe { ability: 0, kind: 0, row: 0xff });
    }
    out
}

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomizeAsk {
    Play(u32),
    Help(Option<HelpRef>),
    /// 786900: every character's stats again.
    Recompute,
    End,
}

/// The screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Customize {
    state: u8,
    /// The equipment list (186aa38: the ids; 186aa3c the rows, up to the last in use) and its window (186aa30).
    pub pieces: Vec<u16>,
    pub list: Option<FileList>,
    /// Its update's state (186aa68).
    list_state: u8,
    pub recipes: Vec<Recipe>,
    pub recipe_list: Option<FileList>,
    pub message: Option<Message>,
    /// The names before and after (186aa70 / 186aab0).
    pub names: (u16, u16),
    pub cover: i32,
    cover_step: i32,
}

/// The message window with its summon_txt text and whether it asks.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub window: YesNo,
    pub choices: bool,
    pub vars: Vec<Var>,
}

/// A text variable (8c2c60).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Var {
    /// 0x35: an ability's name.
    Ability(u16),
    /// 0: a piece's name (its name id and owner).
    PieceName(u16, u8),
    None,
}

/// The tables the screen reads.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub menu: &'a super::tables::MenuTables,
    pub battle: &'a crate::battle::BattleTables,
    pub items: Option<&'a crate::items::ItemTables>,
}

impl std::fmt::Debug for Tables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("customize::Tables")
    }
}

impl Customize {
    /// 8d55e0.
    pub fn open(save: &[u8]) -> Customize {
        let pieces = crate::stats::equipment_list(save, -1, -1, false);
        let mut n = pieces.len();
        while n > 1 && record(save, pieces[n - 1]).is_none_or(|r| r[2] == 0) {
            n -= 1;
        }
        let mut pieces = pieces;
        pieces.truncate(n);
        Customize {
            state: 0,
            pieces,
            list: None,
            list_state: 0,
            recipes: Vec::new(),
            recipe_list: None,
            message: None,
            names: (0, 0),
            cover: 0,
            cover_step: 0,
        }
    }

    fn piece(&self) -> u16 {
        self.list.as_ref().and_then(|w| self.pieces.get(w.cursor.max(0) as usize).copied()).unwrap_or(0xff)
    }

    fn message(&mut self, text: u32, choices: bool, vars: Vec<Var>) {
        let mut w = YesNo::new(text);
        w.sounds = !choices;
        self.message = Some(Message { window: w, choices, vars });
    }

    /// 8d5540, then the windows: the equipment list (8d5830), the recipe list (8d5810), the message.
    pub fn update(
        &mut self,
        t: Tables,
        save: &mut [u8],
        input: &super::MenuPad,
        out: &mut Vec<CustomizeAsk>,
    ) {
        match self.state {
            0 => {
                // 8d6d60.
                let mut w = FileList::new(self.pieces.len() as u16, 9, 1);
                w.enabled = Some(self.pieces.iter().map(|&id| customizable(save, id, true)).collect());
                self.list = Some(w);
                self.state = 1;
                self.list_update(t, save, input, out);
                if self.list.as_ref().is_some_and(|w| w.result < 0) {
                    self.state = 2;
                }
            }
            1 => {
                self.list_update(t, save, input, out);
                if self.list.as_ref().is_some_and(|w| w.result < 0) {
                    self.state = 2;
                }
            }
            2..=4 => {
                // 8aad70(9), 8aa100(1); the sleep (8d5650): 786900, the list closed, the weapons' models again.
                out.push(CustomizeAsk::Recompute);
                self.list = None;
                out.push(CustomizeAsk::End);
                self.state = 5;
            }
            _ => {}
        }
        self.windows(input, out);
    }

    /// The recipe list's and the message's own updates.
    fn windows(&mut self, input: &super::MenuPad, out: &mut Vec<CustomizeAsk>) {
        let mut asks = Vec::new();
        if let Some(w) = self.recipe_list.as_mut() {
            w.update(input, &mut asks);
            // 8d1a20: the recipe's ability's help.
            if w.result == 0 {
                let r = self.recipes.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
                out.push(CustomizeAsk::Help((r.ability != 0).then_some(HelpRef::AbilityHelp(r.ability))));
            }
        }
        if let Some(m) = self.message.as_mut() {
            if m.choices {
                m.window.update(input, &mut asks);
            } else {
                match m.window.state {
                    0 => {
                        m.window.result = 0;
                        m.window.state = 2;
                    }
                    2 if input.pressed != 0 => {
                        asks.push(WindowAsk::Play(sound::MOVE));
                        m.window.state = 4;
                    }
                    4 => {
                        m.window.result = 1;
                        m.window.chosen = m.window.cursor;
                        m.window.state = 5;
                    }
                    _ => {}
                }
            }
        }
        for a in asks {
            if let WindowAsk::Play(n) = a {
                out.push(CustomizeAsk::Play(n));
            }
        }
    }

    /// 8d5830.
    fn list_update(
        &mut self,
        t: Tables,
        save: &mut [u8],
        input: &super::MenuPad,
        out: &mut Vec<CustomizeAsk>,
    ) {
        self.cover = (self.cover + self.cover_step).clamp(0, FULL);
        let Some(kaizou) = t.menu.kaizou.as_ref() else {
            log::error!("GAP: kaizou did not read: the Customize screen leaves");
            if let Some(w) = self.list.as_mut() {
                w.result = -1;
            }
            return;
        };
        loop {
            match self.list_state {
                0 => self.list_state = 2,
                1 => {
                    out.push(CustomizeAsk::Help(Some(HelpRef::Command(COMMAND_HELP))));
                    if let Some(w) = self.list.as_mut() {
                        w.result = 0;
                        w.state = 1;
                    }
                    self.cover_step = -0x155;
                    self.list_state = 2;
                }
                2 => {
                    let mut asks = Vec::new();
                    let Some(w) = self.list.as_mut() else { return };
                    w.update(input, &mut asks);
                    for a in asks {
                        if let WindowAsk::Play(n) = a {
                            out.push(CustomizeAsk::Play(n));
                        }
                    }
                    if w.result < 1 {
                        return;
                    }
                    let id = self.piece();
                    if !customizable(save, id, false) {
                        out.push(CustomizeAsk::Play(sound::REFUSED));
                        let flags = record(save, id).map_or(0, |r| r[3]);
                        self.message(
                            if flags & 0xc == 0 { text::NO_SLOT } else { text::CANNOT },
                            false,
                            Vec::new(),
                        );
                        self.list_state = 3;
                        continue;
                    }
                    out.push(CustomizeAsk::Play(sound::MOVE));
                    self.list_state = 5;
                }
                3 => {
                    self.list_state = 4;
                    return;
                }
                4 => {
                    if self.message.as_ref().is_some_and(|m| m.window.result != 0) {
                        self.message = None;
                        self.list_state = 1;
                    }
                    return;
                }
                5 | 6 => {
                    if self.list_state == 5 {
                        self.cover_step = 0x155;
                        let mut w = FileList::new(0, 9, 1);
                        w.state = 0;
                        self.recipe_list = Some(w);
                    } else if let Some(w) = self.recipe_list.as_mut() {
                        w.result = 0;
                        w.state = 1;
                    }
                    // 8d6dd0.
                    let piece = record(save, self.piece()).unwrap_or([0; EQUIPMENT_SIZE]);
                    self.recipes = recipes(kaizou, &t.battle.abilities, save, &piece);
                    if let Some(w) = self.recipe_list.as_mut() {
                        w.rows = self.recipes.len() as u16;
                        w.enabled = Some(self.recipes.iter().map(|r| r.row != 0xff).collect());
                    }
                    self.list_state = 7;
                    return;
                }
                7 => {
                    let Some(w) = self.recipe_list.as_ref() else { return };
                    if w.result < 0 {
                        self.list_state = 8;
                        return;
                    }
                    if w.result == 0 {
                        return;
                    }
                    let r = self.recipes.get(w.cursor.max(0) as usize).copied().unwrap_or_default();
                    let vars = vec![Var::None, Var::Ability(r.ability)];
                    if r.kind == kind::FITS {
                        out.push(CustomizeAsk::Play(sound::MOVE));
                        self.message(text::ASK, true, vars);
                        self.list_state = 0xc;
                        return;
                    }
                    let text = match r.kind {
                        kind::TOO_FEW => text::TOO_FEW,
                        kind::HAS_BETTER => text::HAS_BETTER,
                        kind::NO_SLOT => text::NO_SLOT,
                        _ => text::OTHER,
                    };
                    out.push(CustomizeAsk::Play(sound::REFUSED));
                    self.message(text, false, vars);
                    self.list_state = 9;
                    return;
                }
                8 => {
                    // (8c2c10("scene23") stops a scene nobody starts.) The recipe list closed, the cover off.
                    self.recipe_list = None;
                    self.cover = 0;
                    self.cover_step = 0;
                    self.list_state = 1;
                    return;
                }
                9 => {
                    self.list_state = 10;
                    return;
                }
                10 => {
                    if self.message.as_ref().is_some_and(|m| m.window.result != 0) {
                        self.message = None;
                        self.list_state = 6;
                    }
                    return;
                }
                0xc => {
                    let Some(m) = self.message.as_ref() else { return };
                    if m.window.result < 0 {
                        self.message = None;
                        self.list_state = 6;
                        return;
                    }
                    if m.window.result == 0 {
                        return;
                    }
                    let yes = m.window.chosen == 0;
                    self.message = None;
                    if !yes {
                        out.push(CustomizeAsk::Play(sound::MOVE));
                        self.list_state = 6;
                        return;
                    }
                    self.list_state = 0xd;
                }
                0xd => {
                    let r = self
                        .recipe_list
                        .as_ref()
                        .and_then(|w| self.recipes.get(w.cursor.max(0) as usize).copied())
                        .unwrap_or_default();
                    let id = self.piece();
                    let (Some(at), Some(mut piece)) =
                        (crate::stats::equipment_at(u32::from(id)), record(save, id))
                    else {
                        return;
                    };
                    let before = u16_of(&piece, 0);
                    // 8d5680: into the first free slot.
                    if let Some(k) = (0..usize::from(piece[0xb])).find(|&k| {
                        let a = u16_of(&piece, 0xe + k * 2);
                        a == 0 || a == 0xff
                    }) {
                        piece[0xe + k * 2..0x10 + k * 2].copy_from_slice(&r.ability.to_le_bytes());
                    }
                    // 7993b0: named again, its model the owner's.
                    let name = crate::items::equipment_name_id(&piece);
                    piece[0..2].copy_from_slice(&name.to_le_bytes());
                    match t.items {
                        Some(i) => {
                            let model = i.equipment_model(name, piece[4]);
                            piece[0xc..0xe].copy_from_slice(&model.to_le_bytes());
                        }
                        None => log::error!(
                            "GAP: the Customize screen without the item tables (equip_name's model)"
                        ),
                    }
                    save[at..at + EQUIPMENT_SIZE].copy_from_slice(&piece);
                    out.push(CustomizeAsk::Recompute);
                    if let Some(row) = kaizou.records().nth(usize::from(r.row)).map(|k| k.bytes) {
                        crate::items::add_item(
                            save,
                            u16_of(row, 4),
                            -i32::from(row.get(6).copied().unwrap_or(0)),
                        );
                    }
                    out.push(CustomizeAsk::Play(DONE_SOUND));
                    self.names = (before, name);
                    let owner = piece[4];
                    let text = if before == name { text::DONE } else { text::RENAMED };
                    self.message(
                        text,
                        false,
                        vec![
                            Var::PieceName(before, owner),
                            Var::Ability(r.ability),
                            Var::PieceName(name, owner),
                        ],
                    );
                    self.list_state = 10;
                    return;
                }
                _ => return,
            }
        }
    }
}

/// A row of the equipment list (8d6760): the piece's icon and name, greyed when it cannot be given more.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceRow {
    pub piece: super::status::EquipmentView,
    pub grey: bool,
}

/// A row of the recipe list (8d5e60).
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeRow {
    pub icon: u8,
    pub name: Vec<u8>,
    pub grey: bool,
}

/// A list as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct ListShown<T> {
    pub rows: Vec<Option<T>>,
    pub cursor: i16,
    pub top: i16,
    pub next_top: i16,
    pub visible: u16,
    pub scroll: i32,
    pub result: i8,
}

/// The screen as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomizeView {
    pub pieces: Option<ListShown<PieceRow>>,
    /// The piece under the cursor: its slots, its name, its owner's plate.
    pub slots: Option<super::items::SlotsView>,
    pub piece_name: Vec<u8>,
    pub owner: Option<super::status::PlayerPlate>,
    pub recipes: Option<ListShown<RecipeRow>>,
    pub require: Option<super::aeons::RequireView>,
    pub message: Option<super::equip::YesNoView>,
    pub cover: i32,
}

impl Customize {
    pub fn view(
        &self,
        t: &super::status::ViewTables,
        save: &[u8],
        party: &super::PartyList,
    ) -> CustomizeView {
        let second = super::second_text(save);
        let summon = |id: u32| super::table_text(t.menu.summon_text.as_ref(), id, false, second);
        let shown = |w: &FileList| (w.cursor, w.top, w.next_top, w.visible, w.scroll, w.result);
        let pieces = self.list.as_ref().map(|w| {
            let (cursor, top, next_top, visible, scroll, result) = shown(w);
            ListShown {
                rows: self
                    .pieces
                    .iter()
                    .map(|&id| -> Option<PieceRow> {
                        let r = record(save, id)?;
                        if r[2] == 0 || r[3] & 2 != 0 {
                            return None;
                        }
                        Some(PieceRow {
                            piece: super::status::equipment_view(t, save, (id & 0xff) as u8, second)?,
                            grey: !customizable(save, id, false),
                        })
                    })
                    .collect(),
                cursor,
                top,
                next_top,
                visible,
                scroll,
                result,
            }
        });
        let id = self.piece();
        let piece = record(save, id);
        let slots = piece.filter(|r| r[2] != 0).map(|r| {
            let it = super::items::Tables {
                items: &t.battle.items,
                key_items: t.items.map(|i| &i.key_items),
                equipment_names: None,
                abilities: Some(&t.battle.abilities),
                status_text: None,
            };
            super::items::slots_of(it, save, &r)
        });
        let piece_name = piece
            .map(|r| t.items.map(|i| i.equipment_name_text(u16_of(&r, 0), r[4], second)).unwrap_or_default())
            .unwrap_or_default();
        let owner = piece
            .filter(|r| r[2] != 0 && r[4] < 0x12)
            .map(|r| super::status::player_plate(t.battle, save, party, r[4]));
        let recipes = self.recipe_list.as_ref().map(|w| {
            let (cursor, top, next_top, visible, scroll, result) = shown(w);
            ListShown {
                rows: self
                    .recipes
                    .iter()
                    .map(|r| {
                        (r.row != 0xff).then(|| {
                            let k = crate::battle::kernel_record(
                                &t.battle.abilities,
                                u32::from(r.ability) & 0xfff,
                            );
                            RecipeRow {
                                icon: k.and_then(|k| k.bytes.get(0x68).copied()).unwrap_or(0),
                                name: k
                                    .and_then(|k| t.battle.abilities.text(&k, 0))
                                    .unwrap_or_default()
                                    .to_vec(),
                                grey: r.kind != kind::FITS,
                            }
                        })
                    })
                    .collect(),
                cursor,
                top,
                next_top,
                visible,
                scroll,
                result,
            }
        });
        let require = self.recipe_list.as_ref().and_then(|w| {
            let r = self.recipes.get(w.cursor.max(0) as usize)?;
            let row = t.menu.kaizou.as_ref()?.records().nth(usize::from(r.row))?.bytes;
            let item = u16_of(row, 4);
            let (icon, name) = super::items::item_icon_name(&t.battle.items, item);
            Some(super::aeons::RequireView {
                icon,
                name,
                held: i32::from(crate::items::item_count(save, item)),
                needed: i32::from(row.get(6).copied().unwrap_or(0)),
                too_few: super::table_text(t.battle.main_menu_text.as_ref(), 0x15, false, second),
            })
        });
        let message = self.message.as_ref().map(|m| {
            let vars: Vec<Vec<u8>> = m
                .vars
                .iter()
                .map(|v| match *v {
                    Var::Ability(a) => {
                        crate::battle::kernel_record(&t.battle.abilities, u32::from(a) & 0xfff)
                            .and_then(|k| t.battle.abilities.text(&k, 0))
                            .unwrap_or_default()
                            .to_vec()
                    }
                    Var::PieceName(n, owner) => {
                        t.items.map(|i| i.equipment_name_text(n, owner, second)).unwrap_or_default()
                    }
                    Var::None => Vec::new(),
                })
                .collect();
            super::equip::YesNoView {
                text: super::expand_vars(&summon(m.window.text), &vars),
                yes: summon(text::YES),
                no: summon(text::NO),
                cursor: m.window.cursor,
                choices: m.choices,
                lower: 0.0,
            }
        });
        CustomizeView { pieces, slots, piece_name, owner, recipes, require, message, cover: self.cover }
    }
}

mod paint {
    use super::super::draw::Draw;
    use super::{CustomizeView, ListShown};
    use crate::menu_text::colour;
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;

    impl Draw<'_, '_> {
        /// 8d6860 (with 8d55c0), then the recipe list (8d5f60) and the message.
        pub(in super::super) fn customize_screen(&mut self, v: &CustomizeView) {
            self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
            self.c.finish();
            if let Some(l) = &v.pieces {
                self.rules(3);
                self.c.finish();
                self.rows_clipped(l, hx(209.0), |d, r: &super::PieceRow, x, y| {
                    d.plate(5, [x, y, hx(740.0), hy(60.0)]);
                    d.equipment_name_grey(&r.piece, x, y, r.grey);
                });
                self.cmd_hand(
                    hx(389.0).trunc(),
                    (hy(75.0) * f32::from(l.cursor - l.top) + hy(327.0)).trunc(),
                    l.result != 0,
                );
                self.scroll_bar(
                    [hx(955.0), hy(319.0), hx(8.0), hy(675.0)],
                    l.top,
                    l.visible,
                    l.rows.len() as u16,
                );
                self.plate(2, [hx(209.0), hy(252.0), hx(740.0), hy(60.0)]);
                self.title_picture(6, [hx(364.0), hy(264.0), hx(430.0), hy(36.0)]);
                self.plate(2, [hx(970.0), hy(659.0), hx(740.0), hy(60.0)]);
                self.title_picture(7, [hx(1125.0), hy(671.0), hx(430.0), hy(36.0)]);
                self.c.finish();
                // 8d6340: the ground over the lower half while the recipes are up.
                self.cover_from(v.cover, 0.0);
                if let Some(s) = &v.slots {
                    self.slot_plates(hx(970.0), hy(735.0), s);
                }
                if let Some(o) = &v.owner {
                    self.player_plate(o, hx(210.0), hy(165.0));
                }
            }
            if let Some(l) = &v.recipes {
                if let Some(r) = &v.require {
                    self.require_window(r, hx(970.0).trunc(), hy(319.0).trunc());
                    self.plate(2, [hx(970.0), hy(252.0), hx(740.0), hy(60.0)]);
                    self.title_picture(0x10, [hx(1125.0), hy(264.0), hx(430.0), hy(36.0)]);
                }
                self.plate(2, [hx(211.0), hy(252.0), hx(740.0), hy(60.0)]);
                self.title_picture(7, [hx(366.0), hy(264.0), hx(430.0), hy(36.0)]);
                self.c.finish();
                self.rows_clipped(l, hx(209.0), |d, r: &super::RecipeRow, x, y| {
                    d.plate(7, [x, y, hx(740.0), hy(60.0)]);
                    let y = y - hy(2.0);
                    d.icon(r.icon, [x + hx(170.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                    d.c.finish();
                    let col = if r.grey { colour::GREY } else { colour::WHITE };
                    d.f.text_shadowed(d.c, &r.name, [x + hx(236.0), y + hy(10.0)], col, 0.78);
                });
                self.cmd_hand(
                    hx(389.0).trunc(),
                    (hy(75.0) * f32::from(l.cursor - l.top) + hy(325.0)).trunc(),
                    l.result != 0,
                );
                self.scroll_bar(
                    [hx(955.0), hy(319.0), hx(8.0), hy(675.0)],
                    l.top,
                    l.visible,
                    l.rows.len() as u16,
                );
                // 8d6660: the piece's name.
                self.plate(5, [hx(970.0), hy(659.0), hx(740.0), hy(60.0)]);
                let w = self.f.width(&v.piece_name, 0.78);
                self.f.text(
                    self.c,
                    &v.piece_name,
                    [hx(970.0) + hx(370.0) - w * 0.5, hy(667.0)],
                    colour::WHITE,
                    0.78,
                );
                self.c.finish();
            }
            if let Some(m) = &v.message {
                self.yes_no(m);
            }
        }

        /// 8d5d50 / 8d6560 in their clip (TkMn2DrawMenuWindowScissor 315, 680): eleven rows from 244 every 75.
        fn rows_clipped<T>(&mut self, l: &ListShown<T>, x: f32, row: impl Fn(&mut Self, &T, f32, f32)) {
            let y = hy(315.0).trunc() as i32;
            let h = hy(680.0).trunc() as i32;
            let draw = |d: &mut Self, top: i16, dy: f32, still: bool| {
                let mut yy = hy(244.0) + dy;
                if still {
                    yy -= hy(75.0) * l.scroll as f32 / 4096.0;
                }
                for k in -1..10 {
                    let i = i32::from(top) + k;
                    if let Some(Some(r)) = (i >= 0).then(|| l.rows.get(i as usize)).flatten() {
                        row(d, r, x, yy);
                    }
                    yy += hy(75.0);
                }
            };
            if l.top == l.next_top {
                self.c.finish();
                self.c.set_scissor(0.0, y as f32, 512.0, h as f32);
                draw(self, l.top, 0.0, true);
            } else {
                self.list_clip(y, h, 1, l.scroll);
                draw(self, l.top, 0.0, false);
                self.list_clip(y, h, 2, l.scroll);
                draw(self, l.next_top, hy(675.0).trunc(), false);
            }
            self.c.finish();
            self.c.set_window_scissor();
        }

        /// DrawCrossMenuIconWeaponName with its grey.
        fn equipment_name_grey(
            &mut self,
            e: &super::super::status::EquipmentView,
            x: f32,
            y: f32,
            grey: bool,
        ) {
            let at = [x + hx(180.0), y + hy(7.0), hx(38.0), hy(46.0)];
            self.icon(e.icon, at, PLAIN);
            self.c.finish();
            let col = if grey { colour::GREY } else { colour::WHITE };
            self.f.text_shadowed(self.c, &e.name, [x + hx(240.0), y + hy(8.0)], col, 0.78);
            if e.others {
                self.icon(0x31, at, PLAIN);
            }
            self.c.finish();
        }
    }
}
