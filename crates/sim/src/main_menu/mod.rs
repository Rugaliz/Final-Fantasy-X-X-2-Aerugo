//! The main menu (menu mode 0, Triangle on the field): the menu's own loop with its modules, and the top menu. The
//! loop (8a9ca0) runs one frame of every active module's update, then their draws; it ends once no module is active.
//! Module 0 reads the menu's files and stays; module 1 is the top menu (c5b2b0: update 8e0350, draw 8e0ba0): the
//! party's rows, the commands, the time and gil, the place. The commands open the other modules (8e24c0); Formation
//! is the top menu's own.

pub mod abilities;
pub mod aeons;
pub mod config;
pub mod customize;
pub mod draw;
pub mod equip;
pub mod items;
pub mod name_entry;
pub mod overdrive;
pub mod shop;
pub mod sphere_grid;
pub mod status;
pub mod tables;
pub mod weapon_shop;
pub mod widgets;
pub mod world_map;

use aerugo_formats::KernelTable;

use crate::battle::menu::MenuPad;
use crate::battle::{BattleTables, kernel_record};

/// The full way of what slides or fades.
const FULL: i32 = 0x1000;

/// The pad bits the menu reads.
mod pad {
    pub const L2: u16 = 1;
    pub const R2: u16 = 2;
    pub const L1: u16 = 4;
    pub const R1: u16 = 8;
    pub const CONFIRM: u16 = 0x20;
    pub const CANCEL: u16 = 0x40;
    pub const SELECT: u16 = 0x100;
    pub const START: u16 = 0x800;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
}

/// The menu's sounds (sequence numbers).
mod sound {
    pub const MOVE: u32 = 1;
    pub const REFUSED: u32 = 3;
    pub const BACK: u32 = 4;
}

/// The save's words the menu reads.
mod save {
    pub const IN_PARTY: usize = 0x3d58;
    pub const OUT_OF_PARTY: usize = 0x3d5b;
    pub const RECORDS: usize = 0x55cc;
    pub const RECORD_SIZE: usize = 0x94;
    pub const NAMES: usize = 0x634c;
    pub const NAME_SLOT: usize = 0x14;
    pub const GIL: usize = 0x3d48;
    pub const PLAY_TIME: usize = 0xbc;
    pub const STORY: usize = 0xbec;
    pub const SETTINGS: usize = 0x3d0c;
    /// The place the save shows: its map (+0xe), or with +0xd6 set the place kept at +0xd4.
    pub const MAP: usize = 0xe;
    pub const KEPT_PLACE: usize = 0xd4;
    pub const PLACE_KEPT: usize = 0xd6;
}

/// A character record's fields.
mod record {
    pub const HP: usize = 0x1c;
    pub const MP: usize = 0x20;
    pub const MAX_HP: usize = 0x24;
    pub const MAX_MP: usize = 0x28;
    /// Bit 0 in the party, bit 4 has joined the game.
    pub const PARTY_FLAGS: usize = 0x2c;
    pub const SPHERE_LEVEL: usize = 0x3b;
}

/// The settings bit for the second text of each (its kana in Japanese).
const SECOND_TEXT: u32 = 8;

fn u8_at(save: &[u8], at: usize) -> u8 {
    save.get(at).copied().unwrap_or(0)
}

pub(super) fn u16_at(save: &[u8], at: usize) -> u16 {
    save.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub(super) fn u32_at(save: &[u8], at: usize) -> u32 {
    save.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(super) fn record_at(chr: u8) -> usize {
    save::RECORDS + usize::from(chr) * save::RECORD_SIZE
}

/// MsGetSavePlyJoin: the character is in the party.
fn in_party(save: &[u8], chr: u8) -> bool {
    u8_at(save, record_at(chr) + record::PARTY_FLAGS) & 1 != 0
}

/// MsGetSavePlyJoined: the character has joined the game.
fn has_joined(save: &[u8], chr: u8) -> bool {
    u8_at(save, record_at(chr) + record::PARTY_FLAGS) >> 4 & 1 != 0
}

/// MsGetSaveConfigHiragana: the menus show the second text of each.
/// [0x12, 0x30 + k] in a menu text: its variable k (8b84f0 / 8b8510 set them), its bytes in place.
pub(super) fn expand_vars(text: &[u8], vars: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == 0x12
            && let Some(&k) = text.get(i + 1)
            && let Some(v) = k.checked_sub(0x30).and_then(|k| vars.get(usize::from(k)))
        {
            out.extend_from_slice(v);
            i += 2;
            continue;
        }
        out.push(text[i]);
        i += 1;
    }
    out
}

pub(super) fn second_text(save: &[u8]) -> bool {
    u32_at(save, save::SETTINGS) & SECOND_TEXT != 0
}

/// MsMenuGetText / MsMenuGetHelp of a kernel text table: a record's name (field 0) or help (field 8), the second
/// text 4 on.
pub(super) fn table_text(table: Option<&KernelTable>, id: u32, help: bool, second: bool) -> Vec<u8> {
    let Some(t) = table else { return Vec::new() };
    let field = if help { 8 } else { 0 } + if second { 4 } else { 0 };
    kernel_record(t, id & 0xfff).and_then(|k| t.text(&k, field)).unwrap_or_default().to_vec()
}

/// What the help line shows (TkMenuRefreshSubCmdHelp keeps the text's place; a new one starts its fade over).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpRef {
    /// A top menu command's help (mmain_txt).
    Command(u8),
    /// An item_txt entry's help.
    ItemTextHelp(u8),
    /// An item's help (item.bin) and a key item's (important.bin).
    Item(u16),
    KeyItem(u16),
    /// A command's help (command.bin).
    CommandHelp(u16),
    /// A config_txt entry's help, and a LocKit line.
    ConfigHelp(u16),
    LocKit(usize),
    /// A menu_txt entry's help, a status_txt entry's help.
    MenuTextHelp(u16),
    StatusTextHelp(u16),
    /// A name_txt text (MsMenuGetText(10, …)).
    NameText(u16),
    /// A ply_rom record's first text (an aeon's, MsGetMenuChrInfo out of battle).
    PlyRom(u16),
    /// A summon_txt entry's help (MsMenuGetHelp(0xc, …)).
    SummonTextHelp(u16),
    /// An auto-ability's help (a_ability, 8c1960).
    AbilityHelp(u16),
}

/// The tables a frame of the menu reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct StepTables<'a> {
    pub items: Option<items::Tables<'a>>,
    pub battle: Option<&'a BattleTables>,
    pub menu: Option<&'a tables::MenuTables>,
    /// The shops' tables (their items, the prices).
    pub shops: Option<&'a crate::items::ItemTables>,
}

/// A character's name in the save (FUN_008ac850).
pub(super) fn character_name(save: &[u8], chr: u8) -> Vec<u8> {
    let name = save.get(save::NAMES + usize::from(chr) * save::NAME_SLOT..).unwrap_or_default();
    name[..name.iter().position(|&b| b == 0).unwrap_or(name.len()).min(save::NAME_SLOT)].to_vec()
}

/// The menu's party list (8a8f40): the party, then those out of it, then the others who joined (Seymour, 7, never);
/// the counts of each and the one the menu is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartyList {
    pub list: Vec<u8>,
    pub in_party: usize,
    pub with_reserve: usize,
    pub current: usize,
}

impl PartyList {
    /// 8a8f40(mode): for a mode whose kind bits are 0x10000 (the results) the list is empty.
    pub fn read_for(save: &[u8], mode: u32) -> PartyList {
        if mode & 0x3fff_0000 == 0x1_0000 { PartyList::default() } else { PartyList::read(save) }
    }

    pub fn read(save: &[u8]) -> PartyList {
        let mut out = PartyList::default();
        let listed = |c: u8| c != 0xff && c != 7;
        for &c in save.get(save::IN_PARTY..save::IN_PARTY + 3).unwrap_or_default() {
            if listed(c) {
                out.list.push(c);
            }
        }
        out.in_party = out.list.len();
        for &c in save.get(save::OUT_OF_PARTY..save::OUT_OF_PARTY + 0x11).unwrap_or_default() {
            if listed(c) {
                out.list.push(c);
            }
        }
        out.with_reserve = out.list.len();
        for c in 0..8u8 {
            if c != 7 && has_joined(save, c) && !out.list.contains(&c) {
                out.list.push(c);
            }
        }
        out
    }

    /// 8a9b00: the character of a row (the last one past the end).
    pub fn at(&self, i: i32) -> u8 {
        let last = self.list.len().saturating_sub(1);
        let i = if i < 0 { 0 } else { (i as usize).min(last) };
        self.list.get(i).copied().unwrap_or(0)
    }

    fn next(&mut self) {
        self.current = if self.current + 1 >= self.list.len() { 0 } else { self.current + 1 };
    }

    fn previous(&mut self) {
        self.current = if self.current == 0 { self.list.len().saturating_sub(1) } else { self.current - 1 };
    }
}

/// MsExchangeSaveParty: the character may not change places (its party flags' bit 2).
fn held_in_place(save: &[u8], chr: u8) -> bool {
    u8_at(save, record_at(chr) + record::PARTY_FLAGS) >> 2 & 1 != 0
}

/// 784d00: a character to a place of the save's lists (0–2 the party's, 3– the reserve's); the one there takes its
/// old place. Not when either may not change places; a character not listed takes the reserve's first free place (or
/// the party's) as its old one when it is in the party, else nothing happens.
fn put_in_place(save: &mut [u8], chr: u8, to: usize) {
    let lists = save::IN_PARTY;
    for i in 3..0x14 {
        if u8_at(save, lists + i) != 0xff && u8_at(save, lists + i) > 7 {
            save[lists + i] = 0xff;
        }
    }
    let find = |save: &[u8], c: u8| {
        (3..0x14)
            .find(|&i| u8_at(save, lists + i) == c)
            .or_else(|| (0..3).find(|&i| u8_at(save, lists + i) == c))
    };
    let Some(from) = find(save, chr).or_else(|| in_party(save, chr).then(|| find(save, 0xff)).flatten())
    else {
        return;
    };
    let other = match u8_at(save, lists + to) {
        o if o > 7 => 0xff,
        o => o,
    };
    if held_in_place(save, chr) || (other != 0xff && held_in_place(save, other)) {
        return;
    }
    save[lists + from] = other;
    save[lists + to] = chr;
}

/// TkMenuExchangePlayerPos: rows `a` and `b` change places; in the save, `a`'s character goes to `b`'s place (a
/// place of the party's when `b` is one of its rows, else the reserve place of `b`'s character).
fn exchange(save: &mut [u8], list: &mut PartyList, a: usize, b: usize) {
    let (Some(&chr), Some(&other)) = (list.list.get(a), list.list.get(b)) else { return };
    let to = if b < list.in_party {
        Some(b)
    } else {
        (0..0x11).find(|&i| u8_at(save, save::OUT_OF_PARTY + i) == other).map(|i| i + 3)
    };
    let Some(to) = to else { return };
    put_in_place(save, chr, to);
    list.list.swap(a, b);
}

/// One of the top menu's commands: its number (its text in mmain_txt), whether it may be chosen, and what it needs
/// first (1 a character, 2 a character with the menu's frame moved).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub id: u8,
    pub enabled: bool,
    pub needs: u8,
}

/// The commands and their places in the list (DAT c5b2d4: a command's row by its number).
const COMMAND_ROW: [u8; 21] = [1, 2, 4, 0, 5, 6, 7, 8, 9, 10, 20, 21, 22, 23, 24, 3, 30, 31, 32, 33, 11];

pub mod command {
    pub const ITEMS: u8 = 0;
    pub const ABILITIES: u8 = 1;
    pub const EQUIP: u8 = 2;
    pub const SPHERE_GRID: u8 = 3;
    pub const STATUS: u8 = 4;
    pub const AEONS: u8 = 5;
    pub const FORMATION: u8 = 6;
    pub const CUSTOMIZE: u8 = 7;
    pub const CONFIG: u8 = 8;
    pub const HELP: u8 = 9;
    pub const OVERDRIVE: u8 = 0xf;
}

/// The commands the top menu shows (TkMenuAppearMainCmdWindow): the story gives Equip (before 0xd2 not yet),
/// the Sphere Grid (past 0x42), Customize (past 0x447) and Formation (past 0xd8, unless 018a turned it off, with two
/// or more characters), Aeons when one has joined (past 0xcf).
pub fn commands(save: &[u8], party: &PartyList, aeons: bool, commands_off: u32) -> Vec<Command> {
    let story = i32::from(u16_at(save, save::STORY));
    let any = story == 0;
    let mut mask: u32 = if any || story > 0xd1 { 0x15 } else { 0x11 };
    mask |= if any || story > 0x42 { 0x8008 } else { 0x8000 };
    if any || story > 0x447 {
        mask |= 0x80;
    }
    mask |= 0x302;
    if (any || story > 0xd8) && commands_off & 0x40 == 0 && party.list.len() > 1 {
        mask |= 0x40;
    }
    if aeons && (story > 0xcf || any) {
        mask |= 0x20;
    }
    let mut rows: Vec<(u8, Command)> = (0..COMMAND_ROW.len() as u8)
        .filter(|&id| mask & 1 << id != 0)
        .map(|id| {
            let needs = match id {
                1 => 1,
                2 | 3 | 4 | 0xf => 2,
                _ => 0,
            };
            (COMMAND_ROW[usize::from(id)], Command { id, enabled: true, needs })
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    rows.into_iter().map(|r| r.1).collect()
}

/// The aeons the menu lists (8a9090): the command list of the status table's fifth group, each that joined; whether
/// any did.
fn aeons_joined(save: &[u8]) -> bool {
    (8..0x11u8).any(|c| in_party(save, c))
}

/// What the top menu is doing (its update's states, 8e0350).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Start,
    Opening,
    Settle,
    Choose,
    ChooseCharacter,
    CharacterBack,
    /// Formation's first row: two frames, then the choice (0xc–0xe).
    FormationFirst(u8),
    FormationFirstChoose,
    FormationBack,
    /// Its second: a frame, then the choice (0x11–0x14).
    FormationSecond(u8),
    FormationSecondChoose,
    FormationSwap,
    FormationSecondBack,
    /// A module opened: the top menu waits for it to give the menu back.
    Module,
    ModuleBack,
    /// The Sphere Grid and Help open behind the shade.
    ShadeOut(u8),
    ShadeOpen(u8),
    ShadeBack,
    Leave,
    LeaveFade,
    Gone,
}

/// What the menu asks of the game this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Play(u32),
    /// Every character's stats again (786900: MsSetSaveParam for all).
    Recompute,
    /// The menu has ended.
    Close,
    /// The soundtrack chosen (Config's Music).
    Music {
        original: bool,
    },
}

/// The main menu.
#[derive(Debug, Clone, PartialEq)]
pub struct MainMenu {
    state: State,
    pad: MenuPad,
    pub party: PartyList,
    pub commands: Vec<Command>,
    /// 1871548 the command the cursor is on; 187154c the character chosen (−1 none); 187155c / 1871560 the rows
    /// Formation takes and puts (−1 none).
    pub cursor: usize,
    pub chosen: Option<u8>,
    pub formation: (Option<usize>, Option<usize>),
    /// 1840870: the menu's frame is moved (Equip, the Sphere Grid, Status, Overdrive): characters who joined but are
    /// out of the party and the reserve may be chosen too.
    all_characters: bool,
    /// 1871544 the menu's coming in, 1871558 the command window's (0–0x1000), 1871554 the top menu has the pad.
    open: i32,
    pub window: i32,
    active: bool,
    /// Each row's delay and way in (1871668 / 1871678), and whether all are in (1871564).
    delays: [i32; 8],
    pub ways: [i32; 8],
    all_in: bool,
    /// The help line: the text shown, the one before, the time since it changed (1841c00 / 1841c04 / 1841c08).
    pub help: Option<HelpRef>,
    pub help_before: Option<HelpRef>,
    pub help_time: i32,
    /// The shade over the menu (184087c, 0–0x80) and its step a frame (1840880).
    pub shade: i32,
    shade_step: i32,
    /// The menu's fade (1841c68) and its step (1841c64): it times the end (the HD draws nothing of it).
    fade: i32,
    fade_step: i32,
    /// The frames left of module 0's reads (the first read's end, 1340859, comes when none are left).
    reads_left: u32,
    /// The module a command opened that is not ported.
    pub missing: Option<u8>,
    pub clock: f32,
    /// The menu's frames (1840884; Formation's still hand blinks by its bit 1).
    frames: u32,
    /// Which way the last change of character went (1840886: −1 back, 1 on).
    turn: i8,
    /// Module 6, the Status screen, with its window (186a838) and its pages' windows (in the order they were
    /// made; they outlive the module while they close).
    pub status: Option<status::Status>,
    pub status_window: Option<status::SlideWindow>,
    pub status_pages: Vec<status::SlideWindow>,
    /// Module 3, the Items screen, with its windows.
    pub items: Option<Box<items::Items>>,
    /// Module 0x17, the world map over it.
    pub world_map: Option<Box<world_map::WorldMap>>,
    /// Module 2, the Abilities screen.
    pub abilities: Option<Box<abilities::Abilities>>,
    /// Module 4, the Equip screen.
    pub equip: Option<Box<equip::Equip>>,
    pub overdrive: Option<Box<overdrive::Overdrive>>,
    pub sphere_grid: Option<Box<sphere_grid::SphereGrid>>,
    /// Module 0xd, the Item Shop (a shop's menu has no other module).
    pub shop: Option<Box<shop::ItemShop>>,
    /// Module 0xc, the Weapon Shop (alone too).
    pub weapon_shop: Option<Box<weapon_shop::WeaponShop>>,
    /// Module 0xe's window, the name entry (alone too).
    pub name_entry: Option<Box<name_entry::NameEntry>>,
    /// The language type, and the Magus Sisters still to be named (1325ac8): the field's, lent each step.
    pub language: u32,
    pub sister_names_left: u8,
    /// The engine's state the field lends the menu for a step (the grid's effects run on it); none: no effects
    /// run.
    pub engine: Option<Box<sphere_grid::effects::Engine>>,
    /// The top menu's module closed (8aad70(1)): it, its help bar and the shade are not drawn.
    pub top_closed: bool,
    /// The left stick's bytes this frame (x, y; 0x80 at rest, y down) for the Sphere Grid's cursor.
    pub stick: [u8; 2],
    /// Module 10, the Config screen.
    pub config: Option<Box<config::Config>>,
    /// Module 7, the Aeons screen, and the aeons the menu lists (8a9090, read when first needed).
    pub aeons: Option<Box<aeons::Aeons>>,
    pub aeon_list: Option<aeons::AeonList>,
    /// Module 9, the Customize screen.
    pub customize: Option<Box<customize::Customize>>,
    /// A lesson's menu (kind 0x800000): no top menu, 8aa100(1) wakes save_apply (module 0x16) instead.
    pub lesson: bool,
    /// The dummy controller ([186a430] on): the word the pad reads this frame in place of the pad's (8be500:
    /// held, pressed and repeat alike, the sticks at rest).
    pub dummy: Option<u16>,
}

/// The frames module 0's states take before its reads are done (8a8c10: states 0, 1, 5, 6, 7, 8, 9, 0xb, 0xd, 0xf,
/// 0x11, 0x13, 0x16, 0x17, 0x18).
const READ_FRAMES: u32 = 15;

impl MainMenu {
    /// TkMenuStart(0): the party list, the commands, the top menu's set-up (8e1910, TkMenuAppearMainCmdWindow(0, 1)),
    /// opened (8e1950).
    pub fn open(save: &[u8], commands_off: u32) -> MainMenu {
        let party = PartyList::read(save);
        let commands = commands(save, &party, aeons_joined(save), commands_off);
        let mut m = MainMenu {
            state: State::Start,
            pad: MenuPad::default(),
            party,
            commands,
            cursor: 0,
            chosen: None,
            formation: (None, None),
            all_characters: false,
            open: 0,
            window: 0,
            active: true,
            delays: [0; 8],
            ways: [0; 8],
            all_in: false,
            help: None,
            help_before: None,
            help_time: 0,
            shade: 0,
            shade_step: 0,
            fade: 0x80,
            fade_step: 0,
            reads_left: READ_FRAMES,
            missing: None,
            clock: 0.0,
            frames: 1,
            turn: 0,
            status: None,
            status_window: None,
            status_pages: Vec::new(),
            items: None,
            world_map: None,
            abilities: None,
            equip: None,
            overdrive: None,
            sphere_grid: None,
            shop: None,
            weapon_shop: None,
            name_entry: None,
            language: 1,
            sister_names_left: 0,
            engine: None,
            top_closed: false,
            stick: [0x80, 0x80],
            config: None,
            aeons: None,
            aeon_list: None,
            customize: None,
            lesson: false,
            dummy: None,
        };
        for (i, d) in m.delays.iter_mut().enumerate() {
            *d = i as i32 * 4;
        }
        m.set_help();
        m
    }

    /// TkMenuStart(0x4008_00nn): 8aa780 starts the name entry of `n` alone (module 0xe; module 0 reads).
    pub fn open_name_entry(save: &[u8], n: i32, language: u32) -> MainMenu {
        let mut m = MainMenu::open(save, 0);
        m.state = State::Module;
        m.active = false;
        m.window = 0;
        m.help = None;
        m.name_entry = Some(Box::new(name_entry::NameEntry::open(n, language, save)));
        m
    }

    /// TkMenuStart(0x4080_00nn): the lesson's menu, save_apply (module 0x16) its only module at first; the menu
    /// comes out of black once it opens the lesson's module.
    pub fn open_lesson(save: &[u8]) -> MainMenu {
        let mut m = MainMenu::open(save, 0);
        m.state = State::Module;
        m.active = false;
        m.window = 0;
        m.help = None;
        m.top_closed = true;
        m.lesson = true;
        m
    }

    /// Module 0's reads are done (TOMenuGetFirstReadEndFlag).
    pub fn reads_done(&self) -> bool {
        self.reads_left == 0
    }

    /// 8ab260: the fade's step.
    pub fn set_fade_step(&mut self, step: i32) {
        self.fade_step = step;
    }

    /// TkMenuRefreshPartyList (8a8f40(0), 8a9090): the party list read again.
    pub fn refresh_party(&mut self, save: &[u8]) {
        self.party = PartyList::read(save);
        self.aeon_list = None;
    }

    /// 8aa100(module, 0) for a lesson: the Sphere Grid (0x13) or the Overdrive screen (0x15) opens and runs its
    /// first frame. False for a module the menu does not have.
    pub fn open_lesson_module(&mut self, module: u8, save: &mut [u8], tables: StepTables) -> bool {
        let mut out = Vec::new();
        match module {
            0x13 => {
                self.sphere_grid = Some(Box::new(sphere_grid::SphereGrid::open()));
                self.sphere_grid_update(tables, save, &mut out);
            }
            9 => {
                self.customize = Some(Box::new(customize::Customize::open(save)));
                self.customize_update(tables, save, &mut out);
            }
            7 => {
                let Some(menu) = tables.menu else { return false };
                let list = self.aeon_list.get_or_insert_with(|| aeons::AeonList::read(menu, save));
                self.aeons = Some(Box::new(aeons::Aeons::open(save, list)));
                self.aeons_update(tables, save, &mut out);
            }
            0x15 => {
                let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return false };
                let t = overdrive::Tables { menu, battle };
                self.overdrive = Some(Box::new(overdrive::Overdrive::open(t, save, &self.party)));
                self.overdrive_update(tables, save, &mut out);
            }
            _ => {
                log::error!("GAP: the lesson's module {module:#x} is not ported");
                return false;
            }
        }
        true
    }

    /// The lesson's module still runs (8aa460's bit of it).
    pub fn lesson_module_running(&self) -> bool {
        self.sphere_grid.is_some()
            || self.overdrive.is_some()
            || self.aeons.is_some()
            || self.customize.is_some()
    }

    /// eiAbmIsRun ([1a85f70]): the Sphere Grid is set up and calculating.
    pub fn grid_running(&self) -> bool {
        self.sphere_grid.as_ref().is_some_and(|g| g.running())
    }

    /// TkMenuStart(0x4004_00nn): 8aa780 starts the Weapon Shop alone (module 0xc with the shop `n`).
    pub fn open_weapon_shop(save: &[u8], n: u16, rate: i32) -> MainMenu {
        let mut m = MainMenu::open(save, 0);
        m.state = State::Module;
        m.active = false;
        m.window = 0;
        m.help = None;
        m.weapon_shop = Some(Box::new(weapon_shop::WeaponShop::open(n, rate)));
        m
    }

    /// TkMenuStart(0x4002_00nn): 8aa780 starts the Item Shop alone (module 0xd with the shop `n`;
    /// TkMenuAppearMainCmdWindow(0, 0xd) gives the command list one entry, 0xc). `rate` the price rate.
    pub fn open_item_shop(save: &[u8], n: u16, rate: i32) -> MainMenu {
        let mut m = MainMenu::open(save, 0);
        m.state = State::Module;
        m.active = false;
        m.window = 0;
        m.help = None;
        m.shop = Some(Box::new(shop::ItemShop::open(n, rate)));
        m
    }

    /// The help of the command the cursor is on (TkMenuMainHelp → TkMenuRefreshSubCmdHelp).
    fn set_help(&mut self) {
        let id = self.commands.get(self.cursor).map(|c| HelpRef::Command(c.id));
        self.refresh_help(id);
    }

    /// TkMenuRefreshSubCmdHelp.
    fn refresh_help(&mut self, id: Option<HelpRef>) {
        if id != self.help {
            self.help_before = self.help;
            self.help = id;
            self.help_time = 0;
        }
    }

    fn command(&self) -> Option<Command> {
        self.commands.get(self.cursor).copied()
    }

    /// A frame of the menu: module 0's reads, the help's time, the top menu, the command window's way, the shade
    /// and the fade. `held` and `pressed` the pad's buttons.
    pub fn step(
        &mut self,
        save: &mut [u8],
        (held, pressed): (u16, u16),
        seconds: f32,
        tables: StepTables,
        recompute: &mut dyn FnMut(&mut [u8], u8),
    ) -> Vec<Ask> {
        let mut out = Vec::new();
        self.clock += seconds;
        self.frames = self.frames.wrapping_add(1);
        match self.dummy {
            Some(word) => {
                self.pad.held = word;
                self.pad.pressed = word;
                self.pad.repeat = word;
                self.stick = [0x80, 0x80];
            }
            None => self.pad.read(held, pressed, seconds),
        }
        self.reads_left = self.reads_left.saturating_sub(1);
        // The help window (8a91d0).
        self.help_time = (self.help_time + 0x555).min(FULL);
        self.command_window();
        if let Some(m) = self.world_map.as_mut() {
            m.window(tables.menu.and_then(|t| t.script.as_ref()), save);
        }
        // The windows of update group 0 (the Rename Card's name entry; the Items screen's lists and two-choice window).
        if self.items.is_some() && self.name_entry.is_some() {
            self.name_entry_update(tables, save, &mut out);
        }
        if let Some(m) = self.items.as_mut() {
            let mut asks = Vec::new();
            m.windows_first(&self.pad, &mut asks);
            self.items_asks(asks, save, &mut out);
        }
        if let Some(m) = self.abilities.as_mut() {
            let mut asks = Vec::new();
            m.windows_first(&self.pad, &mut asks);
            self.abilities_asks(asks, save, &mut out);
        }
        // The modules in their order: the top menu (1) while it is awake, then the Status screen (6) (one the top
        // menu opened this frame runs a second time here).
        if self.active {
            self.top(save, &mut out, tables);
        }
        if self.abilities.is_some() {
            self.abilities_update(tables, save, &mut out);
        }
        if self.equip.is_some() {
            self.equip_update(save, recompute, &mut out);
        }
        if self.config.is_some() {
            self.config_update(save, &mut out);
        }
        if self.items.is_some()
            && let Some(t) = tables.items
        {
            self.items_update(t, save, &mut out);
        }
        if self.status.is_some() {
            self.status_update(save, &mut out);
        }
        if self.overdrive.is_some() {
            self.overdrive_update(tables, save, &mut out);
        }
        if self.aeons.is_some() {
            self.aeons_update(tables, save, &mut out);
        }
        if self.customize.is_some() {
            self.customize_update(tables, save, &mut out);
        }
        if self.sphere_grid.is_some() {
            self.sphere_grid_update(tables, save, &mut out);
        }
        if self.shop.is_some() {
            self.shop_update(tables, save, &mut out);
        }
        if self.weapon_shop.is_some() {
            self.weapon_shop_update(tables, save, recompute, &mut out);
        }
        if self.items.is_none() && self.name_entry.is_some() {
            self.name_entry_update(tables, save, &mut out);
        }
        self.world_map_update(&mut out);
        if let Some(m) = self.items.as_mut() {
            let mut asks = Vec::new();
            let choosable = if self.all_characters { self.party.list.len() } else { self.party.with_reserve };
            m.windows_after(&self.pad, choosable, &mut asks);
            self.items_asks(asks, save, &mut out);
        }
        if let Some(m) = self.abilities.as_mut() {
            let mut asks = Vec::new();
            let choosable = if self.all_characters { self.party.list.len() } else { self.party.with_reserve };
            m.windows_after(&self.pad, choosable, &mut asks);
            self.abilities_asks(asks, save, &mut out);
        }
        if let Some(m) = self.equip.as_mut() {
            let mut asks = Vec::new();
            m.windows_after(&self.pad, &mut asks);
            self.equip_asks(asks, save, &mut out);
        }
        // The windows of update group 1 (the Status window and its pages): their ways, then those closing go.
        if let Some(w) = self.status_window.as_mut()
            && w.update()
        {
            self.status_window = None;
        }
        self.status_pages.retain_mut(|w| !w.update());
        // The Overdrive screen's bar (group 1) and list (group 2).
        if let Some(m) = self.overdrive.as_mut() {
            let choosable = if self.all_characters { self.party.list.len() } else { self.party.with_reserve };
            let mut asks = Vec::new();
            m.windows_after(&self.pad, &mut self.party, choosable, &mut self.turn, &mut asks);
            self.overdrive_asks(asks, save, &mut out);
        }
        self.shade = (self.shade + self.shade_step).clamp(0, 0x80);
        self.fade = (self.fade + self.fade_step).clamp(0, 0x80);
        if self.state == State::Gone {
            out.push(Ask::Close);
        }
        out
    }

    /// 8e2040: the command window comes in while the top menu has the pad and goes while it has not; the rows come in
    /// one after another.
    fn command_window(&mut self) {
        if !self.active {
            self.window = (self.window - 0x155).max(0);
            return;
        }
        self.window = (self.window + 0x155).min(FULL);
        let mut all = FULL;
        for (d, w) in self.delays.iter_mut().zip(self.ways.iter_mut()) {
            if *d == 0 {
                *w = (*w + 0xe3).min(FULL);
            } else {
                *d -= 1;
            }
            all &= *w;
        }
        self.all_in = all == FULL;
    }

    /// The top menu's update (8e0350).
    fn top(&mut self, save: &mut [u8], out: &mut Vec<Ask>, tables: StepTables) {
        if self.state == State::Gone {
            return;
        }
        let (repeat, trigger) = (self.pad.repeat, self.pad.pressed);
        self.open = (self.open + 0xaa).min(FULL);
        let play = |out: &mut Vec<Ask>, n| out.push(Ask::Play(n));
        loop {
            match self.state {
                State::Start => {
                    self.fade_step = -16;
                    self.state = State::Opening;
                }
                State::Opening => {
                    if self.open >= FULL && !self.all_in {
                        self.state = State::Settle;
                    }
                }
                State::Settle => {
                    self.all_characters = false;
                    self.state = State::Choose;
                }
                State::Choose => {
                    if trigger & pad::CONFIRM != 0 {
                        let Some(c) = self.command() else { return };
                        if !c.enabled {
                            play(out, sound::REFUSED);
                            return;
                        }
                        play(out, sound::MOVE);
                        if c.id == command::FORMATION {
                            self.formation.0 = Some(self.party.current);
                            self.state = State::FormationFirst(0);
                        } else if c.needs != 0 {
                            self.all_characters = c.needs == 2;
                            if !self.all_characters && self.party.current >= self.choosable() {
                                self.party.current = self.choosable().saturating_sub(1);
                            }
                            self.state = State::ChooseCharacter;
                            self.chosen = Some(self.party.at(self.party.current as i32));
                        } else {
                            self.open_module(c.id, save, out, tables);
                        }
                    } else if trigger & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = State::Leave;
                    } else if repeat & pad::UP != 0 {
                        play(out, sound::MOVE);
                        self.cursor =
                            if self.cursor == 0 { self.commands.len() - 1 } else { self.cursor - 1 };
                        self.set_help();
                    } else if repeat & pad::DOWN != 0 {
                        play(out, sound::MOVE);
                        self.cursor =
                            if self.cursor + 1 >= self.commands.len() { 0 } else { self.cursor + 1 };
                        self.set_help();
                    }
                }
                State::ChooseCharacter => {
                    if trigger & pad::CONFIRM != 0 {
                        if self.party.current >= self.choosable() {
                            play(out, sound::REFUSED);
                            return;
                        }
                        play(out, sound::MOVE);
                        if let Some(c) = self.command() {
                            self.open_module(c.id, save, out, tables);
                        }
                    } else if trigger & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = State::CharacterBack;
                    } else if self.party.list.len() >= 2 {
                        if repeat & pad::UP != 0 {
                            play(out, sound::MOVE);
                            self.party.previous();
                            self.turn = -1;
                            self.chosen = Some(self.party.at(self.party.current as i32));
                        } else if repeat & pad::DOWN != 0 {
                            play(out, sound::MOVE);
                            self.party.next();
                            self.turn = 1;
                            self.chosen = Some(self.party.at(self.party.current as i32));
                        }
                    }
                }
                State::CharacterBack => {
                    self.chosen = None;
                    self.state = State::Settle;
                    return;
                }
                State::FormationFirst(k) => {
                    self.formation.1 = None;
                    self.state =
                        if k < 1 { State::FormationFirst(k + 1) } else { State::FormationFirstChoose };
                    return;
                }
                State::FormationFirstChoose => {
                    let count = self.party.list.len();
                    let Some(at) = self.formation.0 else { return };
                    if trigger & pad::CONFIRM != 0 {
                        if in_party(save, self.party.at(at as i32)) {
                            play(out, sound::MOVE);
                            self.formation.1 = Some(at);
                            self.state = State::FormationSecond(0);
                        } else {
                            play(out, sound::REFUSED);
                        }
                    } else if trigger & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = State::FormationBack;
                    } else if repeat & pad::DOWN != 0 {
                        play(out, sound::MOVE);
                        self.formation.0 = Some(if at + 1 >= count { 0 } else { at + 1 });
                    } else if repeat & pad::UP != 0 {
                        play(out, sound::MOVE);
                        self.formation.0 = Some(if at == 0 { count - 1 } else { at - 1 });
                    }
                    return;
                }
                State::FormationBack => {
                    self.formation = (None, None);
                    out.push(Ask::Recompute);
                    self.state = State::Settle;
                    return;
                }
                State::FormationSecond(_) => {
                    self.state = State::FormationSecondChoose;
                    return;
                }
                State::FormationSecondChoose => {
                    let count = self.party.list.len();
                    let (Some(first), Some(at)) = self.formation else { return };
                    if trigger & pad::CONFIRM != 0 {
                        if first != at && in_party(save, self.party.at(at as i32)) {
                            play(out, sound::MOVE);
                            self.state = State::FormationSwap;
                        } else {
                            play(out, sound::REFUSED);
                        }
                    } else if trigger & pad::CANCEL != 0 {
                        play(out, sound::BACK);
                        self.state = State::FormationSecondBack;
                    } else if repeat & pad::UP != 0 {
                        play(out, sound::MOVE);
                        self.formation.1 = Some(if at == 0 { count - 1 } else { at - 1 });
                    } else if repeat & pad::DOWN != 0 {
                        play(out, sound::MOVE);
                        self.formation.1 = Some(if at + 1 >= count { 0 } else { at + 1 });
                    }
                    return;
                }
                State::FormationSwap => {
                    let (Some(a), Some(b)) = self.formation else { return };
                    exchange(save, &mut self.party, a, b);
                    // (TkMsSetSaveParamAll.)
                    out.push(Ask::Recompute);
                    self.formation = (Some(b), None);
                    self.state = State::FormationFirst(0);
                    return;
                }
                State::FormationSecondBack => {
                    self.formation.1 = None;
                    self.state = State::FormationFirst(0);
                    return;
                }
                State::Module => {
                    out.push(Ask::Recompute);
                    self.state = State::ModuleBack;
                    return;
                }
                State::ModuleBack => {
                    if !self.active {
                        return;
                    }
                    // 8aa410(0) / 8aa410(3): the windows the module left (the Status pages and window) go.
                    self.status_pages.clear();
                    self.status_window = None;
                    self.state = State::Settle;
                    return;
                }
                State::ShadeOut(module) => {
                    self.shade_step = 10;
                    self.state = State::ShadeOpen(module);
                    return;
                }
                State::ShadeOpen(module) => {
                    if self.shade < 0x80 {
                        return;
                    }
                    if module == 0x13 && tables.battle.is_some() && tables.menu.is_some() {
                        // 8aa100(0x13, 0) (8e2790: open, then its frame), then 8aad70(1): the top menu closed.
                        self.sphere_grid = Some(Box::new(sphere_grid::SphereGrid::open()));
                        self.active = false;
                        self.top_closed = true;
                        self.state = State::ShadeBack;
                        self.sphere_grid_update(tables, save, out);
                        return;
                    }
                    self.module_not_ported(module);
                    self.state = State::ShadeBack;
                    return;
                }
                State::ShadeBack => {
                    if !self.active {
                        return;
                    }
                    self.shade_step = -10;
                    if self.shade < 1 {
                        self.state = State::Settle;
                    }
                    return;
                }
                State::Leave => {
                    if self.reads_left > 0 {
                        return;
                    }
                    self.fade_step = 0x10;
                    self.state = State::LeaveFade;
                    return;
                }
                State::LeaveFade => {
                    if self.fade < 0x80 {
                        return;
                    }
                    self.state = State::Gone;
                    return;
                }
                State::Gone => return,
            }
            if !matches!(self.state, State::Opening | State::Settle | State::Choose | State::ChooseCharacter)
            {
                continue;
            }
            return;
        }
    }

    /// 8e24c0: the command's module opens (the top menu sleeps until it gives the menu back). The Sphere Grid and
    /// Help open behind the shade.
    fn open_module(&mut self, id: u8, save: &mut [u8], out: &mut Vec<Ask>, tables: StepTables) {
        self.chosen = None;
        match id {
            command::SPHERE_GRID => self.state = State::ShadeOut(0x13),
            command::HELP => self.state = State::ShadeOut(0xb),
            command::OVERDRIVE if tables.battle.is_some() && tables.menu.is_some() => {
                // 8aa100(0x15, 0).
                let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return };
                let t = overdrive::Tables { menu, battle };
                self.overdrive = Some(Box::new(overdrive::Overdrive::open(t, save, &self.party)));
                self.overdrive_update(tables, save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::CONFIG => {
                // 8aa100(10, 0).
                self.config = Some(Box::new(config::Config::open(save)));
                self.config_update(save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::EQUIP => {
                // 8aa100(4, 0) (its first frame waits for the window to come in).
                self.equip = Some(Box::new(equip::Equip::open(save, &self.party)));
                self.equip_update(save, &mut |_: &mut [u8], _| {}, out);
                self.active = false;
                self.state = State::Module;
            }
            command::ABILITIES if tables.battle.is_some() && tables.menu.is_some() => {
                // 8aa100(2, 0).
                let (Some(t), Some(menu)) = (tables.battle, tables.menu) else { return };
                let choosable = self.choosable();
                self.abilities =
                    Some(Box::new(abilities::Abilities::open(menu, t, save, &self.party, choosable)));
                self.abilities_update(tables, save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::ITEMS if tables.items.is_some() => {
                // 8aa100(3, 0): the module opens and runs a frame; the top menu sleeps.
                let Some(t) = tables.items else { return };
                let aeons = tables.menu.map_or(&[][..], |menu| {
                    let list = self.aeon_list.get_or_insert_with(|| aeons::AeonList::read(menu, save));
                    &list.list
                });
                self.items = Some(Box::new(items::Items::open(save, t, aeons)));
                self.items_update(t, save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::CUSTOMIZE if tables.battle.is_some() && tables.menu.is_some() => {
                // 8aa100(9, 0).
                self.customize = Some(Box::new(customize::Customize::open(save)));
                self.customize_update(tables, save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::AEONS if tables.battle.is_some() && tables.menu.is_some() => {
                // 8aa100(7, 0).
                let Some(menu) = tables.menu else { return };
                let list = self.aeon_list.get_or_insert_with(|| aeons::AeonList::read(menu, save));
                self.aeons = Some(Box::new(aeons::Aeons::open(save, list)));
                self.aeons_update(tables, save, out);
                self.active = false;
                self.state = State::Module;
            }
            command::STATUS => {
                // 8aa100(6, 0): the module opens and runs a frame; the top menu sleeps (8e19b0).
                self.status = Some(status::Status::open(&self.party, false));
                self.status_window = Some(status::SlideWindow::status());
                self.status_update_now(save, out);
                self.active = false;
                self.state = State::Module;
            }
            _ => {
                let module = match id {
                    command::ITEMS => 3,
                    command::ABILITIES => 2,
                    command::EQUIP => 4,
                    command::STATUS => 6,
                    command::AEONS => 7,
                    command::CUSTOMIZE => 9,
                    command::CONFIG => 10,
                    command::OVERDRIVE => 0x15,
                    _ => 0x14,
                };
                self.module_not_ported(module);
                self.state = State::Module;
                let _ = out;
            }
        }
    }

    /// Module 0x13's frame.
    fn sphere_grid_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return };
        let choosable = self.choosable();
        let reads_done = self.reads_left == 0;
        let Some(g) = self.sphere_grid.as_mut() else { return };
        let t = sphere_grid::Tables { data: &menu.sphere_grid, battle, menu };
        let second = second_text(save);
        let texts = |table: u8, id: u32| match table {
            9 => table_text(battle.main_menu_text.as_ref(), id, false, second),
            _ => table_text(menu.status_text.as_ref(), id, false, second),
        };
        let command_name = |id: u32| table_text(Some(&battle.command), id, false, second);
        let mut asks = Vec::new();
        let input = sphere_grid::calc::Input { held: self.pad.held, stick: self.stick };
        let mut f = sphere_grid::calc::Frame { t, save, party: &mut self.party, choosable, out: &mut asks };
        g.update(&mut f, input, reads_done, menu.narrow, &texts, &command_name);
        // 8e2720 (the module's draw, after the frame's updates): the grid's picture built or moved on.
        let dt = sphere_grid::ui::DrawTables {
            battle,
            panel: menu.sphere_grid.panel.as_ref(),
            sphere: menu.sphere_grid.sphere.as_ref(),
            save: &*save,
            second,
        };
        g.draw_frame(&menu.sphere_grid, &dt, self.engine.as_deref_mut());
        for a in asks {
            match a {
                sphere_grid::GridAsk::Play(n) => out.push(Ask::Play(n)),
                sphere_grid::GridAsk::Recompute => out.push(Ask::Recompute),
                sphere_grid::GridAsk::End => {
                    // 8e27e0: sound 1, the module closed (8e27b0), the top menu opened again and woken (8e1950).
                    out.push(Ask::Play(sound::MOVE));
                    self.sphere_grid = None;
                    self.top_closed = false;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 0xd's frame: its count window (group 0), the module, its bar, lists and message (group 1).
    fn shop_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let Some(t) = tables.shops else { return };
        let Some(m) = self.shop.as_mut() else { return };
        let mut asks = Vec::new();
        m.windows_first(&self.pad, save, &mut asks);
        m.update(t, save, &mut asks);
        m.windows_after(&self.pad, &mut asks);
        for a in asks {
            match a {
                shop::ShopAsk::Play(n) => out.push(Ask::Play(n)),
                shop::ShopAsk::Help(h) => self.refresh_help(h),
                shop::ShopAsk::End => {
                    // (The menu's loop ends with its only module.)
                    self.shop = None;
                    self.state = State::Gone;
                }
            }
        }
    }

    /// Module 0xe's frame: the name entry window (group 0, before the module, which ends once it is done) and its
    /// message (group 1).
    fn name_entry_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let Some(m) = self.name_entry.as_mut() else { return };
        let names = tables.menu.and_then(|t| t.name_text.as_ref());
        let second = second_text(save);
        let text = |id: u32| table_text(names, id & 0xfff, false, second);
        let mut asks = Vec::new();
        let reads_done = self.reads_left == 0;
        m.update(&self.pad, reads_done, self.fade, save, &text, &mut self.sister_names_left, &mut asks);
        m.windows_after(&self.pad, &mut asks);
        for a in asks {
            match a {
                name_entry::NameAsk::Play(n) => out.push(Ask::Play(n)),
                name_entry::NameAsk::Help(id) => self.refresh_help(Some(HelpRef::NameText(id as u16))),
                name_entry::NameAsk::Fade(step) => self.fade_step = step,
                name_entry::NameAsk::End => {
                    self.name_entry = None;
                    match self.items.as_mut() {
                        Some(i) => i.naming = false,
                        None => self.state = State::Gone,
                    }
                }
            }
        }
    }

    /// Module 0xc's frame: its confirm window (group 0), the module, its bar, lists and message (group 1).
    fn weapon_shop_update(
        &mut self,
        tables: StepTables,
        save: &mut [u8],
        recompute: &mut dyn FnMut(&mut [u8], u8),
        out: &mut Vec<Ask>,
    ) {
        let Some(t) = tables.shops else { return };
        let Some(m) = self.weapon_shop.as_mut() else { return };
        let mut asks = Vec::new();
        m.windows_first(save, &mut asks);
        m.update(t, save, recompute, &mut asks);
        m.windows_after(&self.pad, save, &mut asks);
        for a in asks {
            match a {
                weapon_shop::WeaponShopAsk::Play(n) => out.push(Ask::Play(n)),
                weapon_shop::WeaponShopAsk::Help(h) => self.refresh_help(h),
                weapon_shop::WeaponShopAsk::End => {
                    self.weapon_shop = None;
                    self.state = State::Gone;
                }
            }
        }
    }

    /// Module 0x15's frame.
    /// Module 9's frame.
    fn customize_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return };
        let t = customize::Tables { menu, battle, items: tables.shops };
        let Some(m) = self.customize.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(t, save, &self.pad, &mut asks);
        for a in asks {
            match a {
                customize::CustomizeAsk::Play(n) => out.push(Ask::Play(n)),
                customize::CustomizeAsk::Help(h) => self.refresh_help(h),
                customize::CustomizeAsk::Recompute => out.push(Ask::Recompute),
                customize::CustomizeAsk::End => {
                    self.customize = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 7's frame: its update, then its windows'.
    fn aeons_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return };
        let t = aeons::Tables { menu, battle };
        let list = self.aeon_list.get_or_insert_with(|| aeons::AeonList::read(menu, save));
        let Some(m) = self.aeons.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(t, save, list, &mut asks);
        m.windows(t, save, list, &self.pad, &mut self.turn, &mut asks);
        for a in asks {
            match a {
                aeons::AeonsAsk::Play(n) => out.push(Ask::Play(n)),
                aeons::AeonsAsk::Help(h) => self.refresh_help(h),
                aeons::AeonsAsk::Recompute(_) => out.push(Ask::Recompute),
                aeons::AeonsAsk::OpenPage(n) => status::open_aeon_page(&mut self.status_pages, n),
                aeons::AeonsAsk::ClosePage(n) => status::close_page(&mut self.status_pages, n),
                aeons::AeonsAsk::End => {
                    self.aeons = None;
                    self.status_pages.clear();
                    self.wake(save, out);
                }
            }
        }
    }

    fn overdrive_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let (Some(battle), Some(menu)) = (tables.battle, tables.menu) else { return };
        let choosable = self.choosable();
        let Some(m) = self.overdrive.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(
            overdrive::Tables { menu, battle },
            save,
            &mut self.party,
            choosable,
            &self.pad,
            &mut self.turn,
            &mut asks,
        );
        self.overdrive_asks(asks, save, out);
    }

    fn overdrive_asks(&mut self, asks: Vec<overdrive::OverdriveAsk>, save: &mut [u8], out: &mut Vec<Ask>) {
        for a in asks {
            match a {
                overdrive::OverdriveAsk::Play(n) => out.push(Ask::Play(n)),
                overdrive::OverdriveAsk::Help(h) => self.refresh_help(h),
                overdrive::OverdriveAsk::End => {
                    self.overdrive = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 10's frame.
    fn config_update(&mut self, save: &mut [u8], out: &mut Vec<Ask>) {
        let Some(m) = self.config.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(save, &self.pad, &mut asks);
        for a in asks {
            match a {
                config::ConfigAsk::Play(n) => out.push(Ask::Play(n)),
                config::ConfigAsk::Help(h) => self.refresh_help(h),
                config::ConfigAsk::Music { original } => out.push(Ask::Music { original }),
                config::ConfigAsk::End => {
                    self.config = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 4's frame.
    fn equip_update(
        &mut self,
        save: &mut [u8],
        recompute: &mut dyn FnMut(&mut [u8], u8),
        out: &mut Vec<Ask>,
    ) {
        let choosable = self.choosable();
        let Some(m) = self.equip.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(save, &mut self.party, choosable, &self.pad, &mut self.turn, recompute, &mut asks);
        self.equip_asks(asks, save, out);
    }

    fn equip_asks(&mut self, asks: Vec<equip::EquipAsk>, save: &mut [u8], out: &mut Vec<Ask>) {
        for a in asks {
            match a {
                equip::EquipAsk::Play(n) => out.push(Ask::Play(n)),
                equip::EquipAsk::CommandHelp => self.refresh_help(Some(HelpRef::Command(command::EQUIP))),
                equip::EquipAsk::End => {
                    // 786900 and TkMn2ArmsRefreshArms (the field's weapon models: the field reads the save's).
                    out.push(Ask::Recompute);
                    self.equip = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 2's frame.
    fn abilities_update(&mut self, tables: StepTables, save: &mut [u8], out: &mut Vec<Ask>) {
        let (Some(t), Some(menu)) = (tables.battle, tables.menu) else { return };
        let choosable = self.choosable();
        let Some(m) = self.abilities.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(menu, t, save, &mut self.party, choosable, &self.pad, &mut self.turn, &mut asks);
        self.abilities_asks(asks, save, out);
    }

    fn abilities_asks(&mut self, asks: Vec<abilities::AbilitiesAsk>, save: &mut [u8], out: &mut Vec<Ask>) {
        for a in asks {
            match a {
                abilities::AbilitiesAsk::Play(n) => out.push(Ask::Play(n)),
                abilities::AbilitiesAsk::Help(h) => self.refresh_help(h),
                abilities::AbilitiesAsk::End => {
                    self.abilities = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 3's frame.
    fn items_update(&mut self, t: items::Tables, save: &mut [u8], out: &mut Vec<Ask>) {
        let choosable = self.choosable();
        let Some(m) = self.items.as_mut() else { return };
        let mut asks = Vec::new();
        m.update(t, save, &self.party, choosable, &mut asks);
        self.items_asks(asks, save, out);
    }

    fn items_asks(&mut self, asks: Vec<items::ItemsAsk>, save: &mut [u8], out: &mut Vec<Ask>) {
        for a in asks {
            match a {
                items::ItemsAsk::Play(n) => out.push(Ask::Play(n)),
                items::ItemsAsk::Help(h) => self.refresh_help(h),
                // (Its first frame runs as it opens.)
                items::ItemsAsk::WorldMap => {
                    self.world_map = Some(Box::default());
                    self.world_map_update(out);
                }
                items::ItemsAsk::Rename(aeon) => {
                    let w = name_entry::NameEntry::open_in_menu(i32::from(aeon), self.language, save);
                    self.name_entry = Some(Box::new(w));
                }
                items::ItemsAsk::End => {
                    self.items = None;
                    self.wake(save, out);
                }
            }
        }
    }

    /// Module 0x17's frame.
    fn world_map_update(&mut self, out: &mut Vec<Ask>) {
        let Some(m) = self.world_map.as_mut() else { return };
        let (sound, over) = m.update(self.pad.pressed);
        out.extend(sound.map(Ask::Play));
        if over {
            self.world_map = None;
            if let Some(i) = self.items.as_mut() {
                i.map_open = false;
            }
        }
    }

    /// Module 6's frame.
    fn status_update(&mut self, save: &mut [u8], out: &mut Vec<Ask>) {
        self.status_update_now(save, out);
    }

    fn status_update_now(&mut self, save: &mut [u8], out: &mut Vec<Ask>) {
        let choosable = self.choosable();
        let reads_done = self.reads_left == 0;
        let input = (self.pad.held, self.pad.repeat, self.pad.pressed);
        let Some(s) = self.status.as_mut() else { return };
        let asks = s.update(&mut self.party, choosable, reads_done, input, &mut self.turn);
        for ask in asks {
            match ask {
                status::StatusAsk::Play(n) => out.push(Ask::Play(n)),
                status::StatusAsk::FreePages => self.status_pages.clear(),
                status::StatusAsk::OpenPage(n) => status::open_page(&mut self.status_pages, n),
                status::StatusAsk::ClosePage(n) => status::close_page(&mut self.status_pages, n),
                status::StatusAsk::End { wake_top } => {
                    // The sleep (8d1dd0) closes every page; the window is let go; the top menu wakes.
                    for n in 0..6 {
                        status::close_page(&mut self.status_pages, n);
                    }
                    if let Some(w) = self.status_window.as_mut() {
                        status::close_window(w);
                    }
                    self.status = None;
                    if wake_top {
                        self.wake(save, out);
                    }
                }
            }
        }
    }

    /// 8aa100(1, 0): the top menu opens again (8e1950: the help of the command it is on, the pad, no Formation
    /// rows, the menu's frame back) and runs a frame.
    fn wake(&mut self, save: &mut [u8], out: &mut Vec<Ask>) {
        if self.lesson {
            // (8aa100(1) in a lesson's menu wakes module 0x16, which is already running.)
            return;
        }
        self.set_help();
        self.active = true;
        self.formation = (None, None);
        self.all_characters = false;
        self.top(save, out, StepTables::default());
    }

    /// A module the menu does not have yet: said loudly, and the menu goes back to the top at once.
    fn module_not_ported(&mut self, module: u8) {
        log::error!("GAP: main menu module {module:#x} is not ported: the top menu stays");
        self.missing = Some(module);
        self.active = true;
    }

    /// The help line's text.
    fn help_text(
        &self,
        h: HelpRef,
        tables: Option<&BattleTables>,
        items: Option<&crate::items::ItemTables>,
        menu: Option<&tables::MenuTables>,
        save: &[u8],
    ) -> Vec<u8> {
        let second = second_text(save);
        match h {
            HelpRef::Command(id) => {
                table_text(tables.and_then(|t| t.main_menu_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::ItemTextHelp(id) => {
                table_text(menu.and_then(|m| m.item_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::Item(id) => table_text(tables.map(|t| &t.items), u32::from(id), true, second),
            HelpRef::KeyItem(id) => table_text(items.map(|i| &i.key_items), u32::from(id), true, second),
            HelpRef::CommandHelp(id) => table_text(tables.map(|t| &t.command), u32::from(id), true, second),
            HelpRef::ConfigHelp(id) => {
                table_text(menu.and_then(|m| m.config_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::LocKit(n) => menu.and_then(|m| m.lockit.get(n).cloned()).unwrap_or_default(),
            HelpRef::MenuTextHelp(id) => {
                table_text(tables.and_then(|t| t.menu_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::StatusTextHelp(id) => {
                table_text(menu.and_then(|m| m.status_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::PlyRom(id) => table_text(tables.map(|t| &t.ply_rom), u32::from(id), false, second),
            HelpRef::AbilityHelp(id) => table_text(tables.map(|t| &t.abilities), u32::from(id), true, second),
            HelpRef::SummonTextHelp(id) => {
                table_text(menu.and_then(|m| m.summon_text.as_ref()), u32::from(id), true, second)
            }
            HelpRef::NameText(id) => {
                table_text(menu.and_then(|m| m.name_text.as_ref()), u32::from(id) & 0xfff, false, second)
            }
        }
    }

    /// 8a9b30: how many rows may be chosen.
    fn choosable(&self) -> usize {
        if self.all_characters { self.party.list.len() } else { self.party.with_reserve }
    }

    /// What the menu shows.
    pub fn view(
        &self,
        tables: Option<&BattleTables>,
        items: Option<&crate::items::ItemTables>,
        menu: Option<&tables::MenuTables>,
        save: &[u8],
        place_name: Vec<u8>,
    ) -> MainMenuView {
        let status = (self.status_window.is_some()
            || (!self.status_pages.is_empty() && self.aeons.is_none()))
        .then_some(())
        .and_then(|_| {
            let (battle, menu) = (tables?, menu?);
            let t = status::ViewTables { battle, items, menu };
            Some(status::view(
                self.status.as_ref().map_or((status::Face::default(), 0), |s| (s.face, s.cover)),
                self.status_window.as_ref(),
                &self.status_pages,
                &self.party,
                self.choosable(),
                self.reads_left == 0,
                &t,
                save,
            ))
        });
        let text = |id: u8, help: bool| {
            table_text(tables.and_then(|t| t.main_menu_text.as_ref()), u32::from(id), help, second_text(save))
        };
        let rows = self
            .party
            .list
            .iter()
            .enumerate()
            .map(|(i, &chr)| {
                let rec = record_at(chr);
                let name = character_name(save, chr);
                let hp = u32_at(save, rec + record::HP) as i32;
                let max_hp = u32_at(save, rec + record::MAX_HP) as i32;
                RowView {
                    chr,
                    name,
                    hp,
                    max_hp,
                    mp: u32_at(save, rec + record::MP) as i32,
                    max_mp: u32_at(save, rec + record::MAX_MP) as i32,
                    level: i32::from(u8_at(save, rec + record::SPHERE_LEVEL)),
                    colour: name_colour(save, chr, hp, max_hp),
                    in_party: i < self.party.in_party,
                    way: self.ways.get(i).copied().unwrap_or(FULL),
                }
            })
            .collect();
        let formation_row = |r: Option<usize>| r.map(|r| self.party.at(r as i32));
        MainMenuView {
            rows,
            commands: self.commands.iter().map(|c| (text(c.id, false), c.enabled)).collect(),
            cursor: self.cursor,
            window: self.window,
            chosen: self.chosen,
            formation: (formation_row(self.formation.0), formation_row(self.formation.1)),
            help: self.help.map(|h| self.help_text(h, tables, items, menu, save)).unwrap_or_default(),
            gil: u32_at(save, save::GIL),
            play_time: u32_at(save, save::PLAY_TIME),
            place: place_name,
            shade: self.shade,
            clock: self.clock,
            blink: self.frames >> 1 & 1 != 0,
            top_drawn: self.active,
            status,
            frames: self.frames,
            config: self.config.as_ref().map(|m| {
                let lockit = |n: usize| menu.and_then(|m| m.lockit.get(n).cloned()).unwrap_or_default();
                m.view(menu.and_then(|m| m.config_text.as_ref()), &lockit, save)
            }),
            equip: self.equip.as_ref().and_then(|m| {
                let (battle, menu) = (tables?, menu?);
                let t = status::ViewTables { battle, items, menu };
                Some(m.view(&t, menu.arms_text.as_ref(), save, &self.party, self.choosable()))
            }),
            top_closed: self.top_closed,
            sphere_grid: self.sphere_grid.as_ref().and_then(|g| g.view()),
            shop: self.shop.as_ref().and_then(|m| {
                let (t, battle) = (items?, tables?);
                let text = |id: u32| table_text(battle.main_menu_text.as_ref(), id, false, second_text(save));
                Some(m.view(t, &battle.items, &text, save))
            }),
            name_entry: self.name_entry.as_ref().map(|m| {
                let names = menu.and_then(|t| t.name_text.as_ref());
                let second = second_text(save);
                // (TkMn2SeqGetNum("num_name1").)
                let cell_step = menu
                    .and_then(|t| t.script.as_ref())
                    .and_then(|s| s.value("num_name1"))
                    .and_then(|v| v.first().copied());
                if cell_step.is_none() {
                    log::error!("GAP: the menu script has no num_name1 (the name's centring)");
                }
                m.view(
                    &|id: u32| table_text(names, id & 0xfff, false, second),
                    save,
                    cell_step.unwrap_or(0) as i32,
                    menu.and_then(|t| t.script.as_ref())
                        .and_then(|s| s.numbers::<1>("num_face1"))
                        .map_or(0, |n| i32::from(n[0])),
                    self.clock,
                )
            }),
            weapon_shop: self.weapon_shop.as_ref().and_then(|m| {
                let (shops, battle) = (items?, tables?);
                let second = second_text(save);
                let text = |id: u32| table_text(battle.main_menu_text.as_ref(), id, false, second);
                let t = weapon_shop::ViewTables {
                    shops,
                    items: items::Tables {
                        items: &battle.items,
                        key_items: Some(&shops.key_items),
                        equipment_names: Some(shops),
                        abilities: Some(&battle.abilities),
                        status_text: menu.and_then(|m| m.status_text.as_ref()),
                    },
                    text: &text,
                    nothing: table_text(menu.and_then(|m| m.status_text.as_ref()), 0x17, false, second),
                };
                Some(m.view(&t, save, &self.party))
            }),
            customize: self.customize.as_ref().and_then(|m| {
                let (battle, menu) = (tables?, menu?);
                let t = status::ViewTables { battle, items, menu };
                Some(m.view(&t, save, &self.party))
            }),
            aeons: self.aeons.as_ref().and_then(|m| {
                let (battle, menu) = (tables?, menu?);
                let t = status::ViewTables { battle, items, menu };
                let list = self.aeon_list.clone().unwrap_or_else(|| aeons::AeonList::read(menu, save));
                Some(m.view(
                    &t,
                    save,
                    &list,
                    &self.party,
                    &self.status_pages,
                    self.reads_left == 0,
                    self.frames,
                ))
            }),
            overdrive: self.overdrive.as_ref().and_then(|m| {
                Some(m.view(overdrive::Tables { menu: menu?, battle: tables? }, &self.party, save))
            }),
            abilities: self
                .abilities
                .as_ref()
                .and_then(|m| Some(m.view(tables?, save, &self.party, self.choosable()))),
            world_map: self.world_map.as_ref().and_then(|m| m.view()),
            items: self.items.as_ref().and_then(|m| {
                let t = items::Tables {
                    items: &tables?.items,
                    key_items: items.map(|i| &i.key_items),
                    equipment_names: items,
                    abilities: tables.map(|b| &b.abilities),
                    status_text: menu.and_then(|m| m.status_text.as_ref()),
                };
                Some(m.view(t, menu.and_then(|m| m.item_text.as_ref()), save, &self.party, self.choosable()))
            }),
        }
    }
}

/// 86c430: a place's name out of the macro dictionary's table 11 (AtelGetSaveDicName: +0x2c): its entry for the
/// place (the first past the table's end), the second text with the settings' bit.
pub fn place_name(macrodic: &[u8], place: u16, save: &[u8]) -> Vec<u8> {
    let at =
        |d: &[u8], o: usize| d.get(o..o + 2).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let base = macrodic.get(0x2c..0x30).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if base < 1 {
        return Vec::new();
    }
    let table = macrodic.get(base as usize..).unwrap_or_default();
    let count = at(table, 0) >> 2;
    let n = if usize::from(place) < count { usize::from(place) } else { 0 };
    let entry = at(table, (n * 2 + usize::from(second_text(save))) * 2);
    let text = table.get(entry..).unwrap_or_default();
    text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())].to_vec()
}

/// The map a save shows (86c410).
pub fn place(save: &[u8]) -> u16 {
    if u8_at(save, save::PLACE_KEPT) == 0 { u16_at(save, save::MAP) } else { u16_at(save, save::KEPT_PLACE) }
}

/// TkMenuGetPlayerDamegedColor2: grey for one who joined but is out of the party, else yellow when weak.
fn name_colour(save: &[u8], chr: u8, hp: i32, max_hp: i32) -> u8 {
    if !in_party(save, chr) && has_joined(save, chr) {
        return crate::menu_text::colour::GREY;
    }
    if crate::battle::setup::weak_level(hp, max_hp) < 1 {
        crate::menu_text::colour::WHITE
    } else {
        crate::menu_text::colour::YELLOW
    }
}

/// A character's row as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub chr: u8,
    pub name: Vec<u8>,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub level: i32,
    pub colour: u8,
    pub in_party: bool,
    pub way: i32,
}

/// What the main menu shows.
#[derive(Debug, Clone, PartialEq)]
pub struct MainMenuView {
    pub rows: Vec<RowView>,
    pub commands: Vec<(Vec<u8>, bool)>,
    pub cursor: usize,
    pub window: i32,
    pub chosen: Option<u8>,
    pub formation: (Option<u8>, Option<u8>),
    pub help: Vec<u8>,
    pub gil: u32,
    pub play_time: u32,
    pub place: Vec<u8>,
    pub shade: i32,
    pub clock: f32,
    pub blink: bool,
    /// The top menu is drawn (module 1 awake).
    pub top_drawn: bool,
    pub status: Option<status::StatusView>,
    pub frames: u32,
    pub items: Option<items::ItemsView>,
    pub world_map: Option<world_map::WorldMapView>,
    pub abilities: Option<abilities::AbilitiesView>,
    pub equip: Option<equip::EquipView>,
    pub config: Option<config::ConfigView>,
    pub overdrive: Option<overdrive::OverdriveView>,
    pub aeons: Option<aeons::AeonsView>,
    pub customize: Option<customize::CustomizeView>,
    pub top_closed: bool,
    pub sphere_grid: Option<sphere_grid::GridView>,
    pub shop: Option<shop::ShopView>,
    pub weapon_shop: Option<weapon_shop::WeaponShopView>,
    pub name_entry: Option<name_entry::NameEntryView>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save_with(party: [u8; 3], reserve: &[u8], joined: &[u8]) -> Vec<u8> {
        let mut s = vec![0u8; 0x6a00];
        s[save::IN_PARTY..save::IN_PARTY + 3].copy_from_slice(&party);
        s[save::OUT_OF_PARTY..save::OUT_OF_PARTY + 0x11].fill(0xff);
        s[save::OUT_OF_PARTY..save::OUT_OF_PARTY + reserve.len()].copy_from_slice(reserve);
        for &c in party.iter().chain(reserve).filter(|&&c| c != 0xff) {
            s[record_at(c) + record::PARTY_FLAGS] |= 0x11;
        }
        for &c in joined {
            s[record_at(c) + record::PARTY_FLAGS] |= 0x10;
        }
        s
    }

    #[test]
    fn the_party_comes_first_then_the_reserve_then_who_joined() {
        let s = save_with([0, 2, 0xff], &[4], &[3, 7]);
        let p = PartyList::read(&s);
        assert_eq!((p.list.clone(), p.in_party, p.with_reserve), (vec![0, 2, 4, 3], 2, 3));
        assert_eq!((p.at(-1), p.at(9)), (0, 3));
    }

    #[test]
    fn commands_by_story() {
        let s = save_with([0, 0xff, 0xff], &[], &[]);
        let p = PartyList::read(&s);
        let ids = |story: u16| {
            let mut s = s.clone();
            s[save::STORY..save::STORY + 2].copy_from_slice(&story.to_le_bytes());
            commands(&s, &p, false, 0).iter().map(|c| c.id).collect::<Vec<_>>()
        };
        // Early on: Items, Abilities, Status, Config, Help and Overdrive.
        assert_eq!(ids(0x10), vec![0, 1, 0xf, 4, 8, 9]);
        // Past 0xd2: Equip and the Sphere Grid too, the Sphere Grid first.
        assert_eq!(ids(0xd3), vec![3, 0, 1, 0xf, 2, 4, 8, 9]);
    }

    #[test]
    fn formation_swaps_the_save_lists() {
        let mut s = save_with([0, 1, 2], &[4], &[]);
        let mut p = PartyList::read(&s);
        exchange(&mut s, &mut p, 0, 3);
        assert_eq!(&s[save::IN_PARTY..save::IN_PARTY + 4], &[4, 1, 2, 0]);
        assert_eq!(p.list, vec![4, 1, 2, 0]);
        // One who may not change places stays.
        s[record_at(1) + record::PARTY_FLAGS] |= 4;
        exchange(&mut s, &mut p, 1, 2);
        assert_eq!(&s[save::IN_PARTY..save::IN_PARTY + 3], &[4, 1, 2]);
    }
}
