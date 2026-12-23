//! What the battle's screen shows: the parts of the menu, the status window, the turn list, the help line and the
//! numbers, taken from the battle after its frame for the host to draw.

use super::windows::{Window, WindowKind, WindowStep};
use super::{
    Battle, Fields, StatusWindow, TurnList, Use, command, command_bytes, command_kernel, command_use, r,
};
use crate::battle::{numbers, places};

/// An entry of a window.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryView {
    pub name: Vec<u8>,
    /// Cannot be used now (grey); not shown at all.
    pub refused: bool,
    pub hidden: bool,
    /// Its icon (commands and items).
    pub icon: Option<u8>,
    /// The MP it costs, or how many are held.
    pub count: i32,
    /// An equipped piece (its mark).
    pub equipped: bool,
    pub empty: bool,
    /// An equipment piece's ability slots: each its icon and name (none when empty).
    pub abilities: Vec<Option<(u8, Vec<u8>)>>,
    /// Who it is (the windows of characters).
    pub slot: Option<u8>,
}

/// How a list's entries' numbers are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Counts {
    #[default]
    None,
    /// The MP a command takes.
    Cost,
    /// How many are held.
    Held,
}

/// A window on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowView {
    pub kind: WindowKind,
    pub number: u16,
    /// Seconds it has been open.
    pub age: f32,
    pub columns: i16,
    pub rows: i16,
    pub top: i16,
    pub cursor: i16,
    pub entries: Vec<EntryView>,
    pub counts: Counts,
    /// The overdrive ways offered (see [`super::overdrive_bits`]).
    pub overdrive: u8,
    /// The overdrive it belongs to is the character's (their technique's name texture).
    pub slot: u8,
}

/// A character of the status window or a switch plate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharacterView {
    pub slot: u8,
    pub name: Vec<u8>,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub weak: u8,
    pub overdrive: i32,
    pub overdrive_max: i32,
}

/// The face a turn list row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// A character (Seymour and the others by their number), their second look.
    Character(u8),
    SecondLook,
    Aeon,
    /// A monster by a letter, a boss, one of several parts by a number, a special one, any other.
    Letter(u8),
    Boss,
    Number(u8),
    Special,
    Monster,
}

/// The sensor window as drawn: its x (the slide in: 893a30's k = the time shown / 0.2 in [0, 1], x = k · 564 −
/// 385 truncated; 179 when in), the fade-in's alpha (k · 128 rounded), the target's figures (+0x5d0, +0x594),
/// its element rows' bytes (+0x5dd, +0x5da, +0x5db, +0x5dc), the status shown (menu_txt's second text).
#[derive(Debug, Clone, PartialEq)]
pub struct SensorView {
    pub x: i32,
    pub alpha: u8,
    pub language: u32,
    pub figures: [u32; 2],
    pub rows: [u8; 4],
    pub status: Option<Vec<u8>>,
}

/// An overdrive window as drawn: Tidus's bar (its start and width, the zone's start and width, the cursor),
/// Auron's buttons still to press and their first x (the script's dum217), Lulu's spells, gauge width (d70e) and
/// stick read; the title (battle text 0x3010 / 0x3011 / 0x3012).
#[derive(Debug, Clone, PartialEq)]
pub struct LimitView {
    pub kind: crate::battle::limit_windows::Kind,
    pub bar_start: i16,
    pub bar_width: i16,
    pub zone_start: i16,
    pub zone_width: i16,
    pub cursor: i16,
    pub buttons: Vec<u16>,
    pub buttons_from: usize,
    pub buttons_x: i16,
    pub spells: u8,
    pub count_at: [i16; 2],
    /// Fury's gauge fill's colours (the script's dum210 at its left, mixing toward dum211 at a full gauge).
    pub fill: [u32; 2],
    pub gauge_unit: i16,
    pub analog: bool,
    pub title: Vec<u8>,
}

/// The battle's screen.
#[derive(Debug, Clone, Default)]
pub struct MenuView {
    /// The game's language type (thunk 6410e0), which some draws read.
    pub language: u32,
    /// The effects' 2D draws (the reels'), drawn over the rest.
    pub effect_ui: Vec<crate::ui2d::UiCommand>,
    /// The battle menu's scenes of layers 0 and 1 (TOSeqDraw from 89b360).
    pub scene_ui: [Vec<crate::ui2d::UiCommand>; 2],
    /// How dark the picture's top and foot are under the windows (TODrawAlphaBG; to 0x80).
    pub dim: u8,
    /// The menu's clock, in seconds.
    pub clock: f32,
    pub status_shown: bool,
    pub status: StatusWindow,
    /// The status each row of it shows (menu_txt's second text), in its list of statuses.
    pub status_texts: [Option<Vec<u8>>; 3],
    pub characters: Vec<CharacterView>,
    /// The character whose command is chosen, and their head's point.
    pub slot: Option<u8>,
    pub head: Option<[f32; 3]>,
    /// The turn of the marker over their head.
    pub marker_turn: f32,
    pub windows: Vec<WindowView>,
    pub choosing_targets: bool,
    /// The targets' cursor points (and whether each is an enemy).
    pub cursors: Vec<([f32; 3], bool)>,
    /// Slots marked as targets.
    pub targets: u32,
    pub turn_list: Option<TurnList>,
    /// The turn list's faces, by slot.
    pub faces: Vec<(u8, Face)>,
    pub help: Option<Vec<u8>>,
    pub help_shown: bool,
    /// The gil window.
    pub gil: super::GilInput,
    pub gil_texts: [Vec<u8>; 2],
    /// The gil window's least width, and an empty ability slot's text.
    pub gil_width: f32,
    pub empty_slot: Vec<u8>,
    /// The notice and the running command's title.
    pub notices: [Option<Vec<u8>>; 2],
    /// The open overdrive window's draw (TOBtlDraw{Tidus,Auron,Lulu}LimitWindow), while its state is 3 or 4.
    pub limit_window: Option<LimitView>,
    /// The sensor window as drawn (893a30).
    pub sensor: Option<SensorView>,
    pub libra: Option<LibraView>,
    /// The info line (895140) while it shows: its scissor's corners and its texts with their places.
    pub info_line: Option<([i16; 4], Vec<(Vec<u8>, [f32; 2])>)>,
    /// The help's text runs (8936d0, while the info line shows; unless Auto Battle): its x offset.
    pub help_run: Option<f32>,
    /// The time limit as drawn (8955e0): its place (the script's dum201, or the reel window's) and the time shown.
    pub limit_timer: Option<([i16; 2], f32)>,
    /// The numbers and each slot's number point.
    pub numbers: Vec<numbers::Shown>,
    pub number_points: Vec<(u8, [f32; 3])>,
    /// The colours and lengths the menu script gives.
    pub marker_colors: [u32; 2],
    pub overdrive_full: i32,
}

/// A record's name (the game's text).
pub(crate) fn record_name(b: &Battle, slot: usize) -> Vec<u8> {
    let rec = b.records.get(slot);
    let raw = rec.get(r::NAME..r::NAME + 0x28).unwrap_or_default();
    raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())].to_vec()
}

/// A command's name.
pub(crate) fn command_name(tables: &crate::battle::BattleTables, id: u16) -> Vec<u8> {
    command_kernel(tables, id)
        .and_then(|(t, n)| t.text(&crate::battle::kernel_record(t, n)?, 0).map(<[u8]>::to_vec))
        .unwrap_or_default()
}

/// An entry's name.
fn entry_name(b: &Battle, save: &[u8], id: u16) -> Vec<u8> {
    let Some(tables) = b.tables.as_ref() else { return Vec::new() };
    match id >> 12 {
        0 => record_name(b, usize::from(id & 0xfff)),
        5 => equipment(save, id).map_or_else(Vec::new, |e| {
            b.item_tables.as_ref().map_or_else(Vec::new, |t| {
                let variant = save.u8_at(crate::items::offset::TEXT_VARIANT) & 8 != 0;
                t.equipment_name_text(e.u16_at(0), e.u8_at(4), variant)
            })
        }),
        _ => command_name(tables, id),
    }
}

/// An entry's help text.
fn entry_help(b: &Battle, id: u16) -> Vec<u8> {
    let Some(tables) = b.tables.as_ref() else { return Vec::new() };
    command_kernel(tables, id)
        .and_then(|(t, n)| t.text(&crate::battle::kernel_record(t, n)?, 8).map(<[u8]>::to_vec))
        .unwrap_or_default()
}

/// An equipment entry's save record.
fn equipment(save: &[u8], id: u16) -> Option<&[u8]> {
    let at = crate::items::offset::EQUIPMENT + usize::from(id & 0xfff) * crate::items::EQUIPMENT_SIZE;
    save.get(at..at + crate::items::EQUIPMENT_SIZE)
}

/// A target's name, with the mark the turn list shows it by: a letter, the boss mark, a part's number.
fn target_name(b: &Battle, slot: usize) -> Vec<u8> {
    let name = record_name(b, slot);
    let Some(tables) = b.tables.as_ref().filter(|_| r::is_monster_slot(slot)) else { return name };
    let text = |id| tables.rom_text(&tables.menu_text, id);
    let rec = b.records.get(slot);
    let number = rec.u8_at(r::COPY_NUMBER);
    let mut out = match rec.u8_at(r::KERNEL_SLOT) {
        0x14 => vec![number.wrapping_add(0x50)],
        0x15 => text(0x1047),
        0x16 => {
            let mut digit = text(0x1048);
            if let Some(c) = digit.get_mut(1) {
                *c = c.wrapping_add(number);
            }
            [text(0x1047), digit].concat()
        }
        _ => return name,
    };
    out.extend(text(0x1049));
    out.extend(name);
    out
}

/// An equipment record's ability slots.
fn abilities(b: &Battle, e: &[u8]) -> Vec<Option<(u8, Vec<u8>)>> {
    let Some(tables) = b.tables.as_ref() else { return Vec::new() };
    (0..usize::from(e.u8_at(0xb)).min(4))
        .map(|i| {
            let id = e.u16_at(0xe + 2 * i);
            if id == command::NONE {
                return None;
            }
            let k = crate::battle::kernel_record(&tables.abilities, u32::from(id & 0xfff))?;
            Some((k.bytes.u8_at(0x34), tables.abilities.text(&k, 0).unwrap_or_default().to_vec()))
        })
        .collect()
}

/// The help line for what is in front.
pub(super) fn help_line(b: &Battle) -> Option<Vec<u8>> {
    let w = b.menu.window()?;
    if w.targets.is_some() {
        let t = &b.menu.targets;
        if w.command == 0x3056 && t.chosen & 0x3_8000 != 0 {
            return Some(entry_help(b, command::MAGUS_SISTERS));
        }
        if !matches!(t.mode, 0 | 3) {
            return None;
        }
        return t.front.map(|s| target_name(b, usize::from(s)));
    }
    let pick = w.entries.get(w.cursor.max(0) as usize).copied().unwrap_or(command::NONE);
    match w.command {
        command::SPARE_CHANGE | command::BRIBE | 0x3123 => {
            b.tables.as_ref().map(|t| t.rom_text(&t.battle_text, 0x3014))
        }
        command::SWITCH | 0x3117 | 0x3118 => {
            if pick == command::NONE {
                return None;
            }
            if pick == command::MAGUS_SISTERS {
                return Some(entry_help(b, pick));
            }
            Some(record_name(b, usize::from(pick)))
        }
        _ if pick == command::NONE => None,
        _ if pick >> 12 == 0 => Some(record_name(b, usize::from(pick))),
        _ => Some(entry_help(b, pick)),
    }
}

fn window_view(b: &Battle, save: &[u8], w: &Window) -> WindowView {
    let slot = usize::from(w.slot);
    let counts = match w.number {
        1 | 2 => Counts::Cost,
        3 | 4 | 0xe => Counts::Cost,
        6 | 0x11 | 0x14 => Counts::Held,
        _ => Counts::None,
    };
    let entries = w
        .entries
        .iter()
        .map(|&id| {
            if id == command::NONE {
                return EntryView {
                    name: Vec::new(),
                    refused: true,
                    hidden: true,
                    icon: None,
                    count: 0,
                    equipped: false,
                    empty: true,
                    abilities: Vec::new(),
                    slot: None,
                };
            }
            let u = command_use(b, save, slot, id);
            let cmd = b.tables.as_ref().map(|t| command_bytes(t, id)).unwrap_or_default();
            let gear = (id >> 12 == 5).then(|| equipment(save, id)).flatten();
            EntryView {
                name: entry_name(b, save, id),
                refused: u.refused(),
                hidden: u == Use::No { hidden: true },
                icon: match gear {
                    Some(e) => Some(e.u8_at(4).wrapping_mul(2).wrapping_add(1).wrapping_add(e.u8_at(5))),
                    None => matches!(id >> 12, 2 | 3).then(|| cmd.u8_at(0x14)),
                },
                count: match counts {
                    Counts::Cost => crate::battle::hits::mp_cost(b.records.get(slot), &cmd),
                    Counts::Held => i32::from(crate::items::item_count(save, id)),
                    Counts::None => 0,
                },
                equipped: gear.is_some_and(|e| e.u8_at(4) == e.u8_at(6)),
                empty: false,
                abilities: gear.map_or_else(Vec::new, |e| abilities(b, e)),
                slot: (id < 0x12).then_some(id as u8),
            }
        })
        .collect();
    WindowView {
        kind: w.kind,
        number: w.number,
        age: w.age(b.menu.clock),
        columns: w.columns,
        rows: w.rows,
        top: w.top,
        cursor: w.cursor,
        entries,
        counts,
        overdrive: super::overdrive_bits(b, save, slot),
        slot: w.slot,
    }
}

fn character(b: &Battle, slot: u8) -> CharacterView {
    let rec = b.records.get(usize::from(slot));
    let (hp, max_hp) = (rec.i32_at(r::HP), rec.i32_at(r::MAX_HP));
    CharacterView {
        slot,
        name: record_name(b, usize::from(slot)),
        hp,
        max_hp,
        mp: rec.i32_at(r::MP),
        max_mp: rec.i32_at(r::MAX_MP),
        weak: crate::battle::setup::weak_level(hp, max_hp),
        overdrive: i32::from(rec.u8_at(r::OVERDRIVE)),
        overdrive_max: i32::from(rec.u8_at(r::OVERDRIVE_MAX)),
    }
}

/// The face of a slot (`story` the save's story counter, by which Auron's looks change).
fn face(b: &Battle, slot: u8, story: u16) -> Face {
    match slot {
        6 if story < 0x434 => Face::SecondLook,
        0..8 => Face::Character(slot),
        8..0x12 => Face::Aeon,
        _ => {
            let rec = b.records.get(usize::from(slot));
            let number = rec.u8_at(r::COPY_NUMBER);
            match rec.u8_at(r::KERNEL_SLOT) {
                0x14 => Face::Letter(number),
                0x15 => Face::Boss,
                0x16 => Face::Number(number),
                0x17 => Face::Special,
                _ => Face::Monster,
            }
        }
    }
}

/// The point a record's numbers rise from.
fn number_point(b: &Battle, slot: usize) -> [f32; 3] {
    let rec = b.records.get(slot);
    let key = rec.u8_at(0x442);
    let p = if key == 0xff || b.bodies.get(slot).is_none() {
        places::chr_info(b, slot, 9, 0, 0.0).0
    } else {
        places::option_point(b, slot, usize::from(key))
    };
    [p[0], p[1] - rec.f32_at(0x4e8), p[2]]
}

/// The point a record's cursor points at.
fn cursor_point(b: &Battle, slot: usize) -> [f32; 3] {
    let p = if b.bodies.get(slot).is_some() {
        places::option_point(b, slot, usize::from(b.records.get(slot).u8_at(r::CURSOR_POINT)))
    } else {
        places::chr_info(b, slot, 9, 0, 0.0).0
    };
    [p[0], p[1], p[2]]
}

/// What the battle's screen shows after a frame.
/// The Libra window as drawn (895390, states 2..6): its x (ToDrawLibraWin: 0x1c6, 0x18a for a language type not
/// 0, less the slide's frames left · 0x50), whether its page shows (states 3..6), the language type, the target's
/// name (MsGetComData), HP and MP (+0x5d0, +0x594), strength and magic (+0x5a8, +0x5aa), element rows (as the
/// sensor window's), its scan text (MsGetMenuChrInfo(target, 2)) and the status shown (menu_txt's second text).
#[derive(Debug, Clone, PartialEq)]
pub struct LibraView {
    pub x: i32,
    pub page: bool,
    pub language: u32,
    pub name: Vec<u8>,
    pub figures: [u32; 2],
    pub powers: [u8; 2],
    pub rows: [u8; 4],
    pub scan: Vec<u8>,
    pub status: Option<Vec<u8>>,
}

/// 895140's gate: unless Auto Battle runs, while the line shows and the help is on (the menu settings' bit 0x400);
/// the entries of a kind.
fn info_line_view(b: &Battle, save: &[u8]) -> Option<([i16; 4], Vec<(Vec<u8>, [f32; 2])>)> {
    let l = &b.menu.info_line;
    if b.globals.auto_battle || !l.shown || !super::help_shown(save) {
        return None;
    }
    let texts = l
        .entries
        .iter()
        .filter(|e| e.kind != super::info_line::kind::NONE)
        .map(|e| (e.text.clone(), [e.x, e.y]))
        .collect();
    Some((l.rect, texts))
}

/// MsMenuGetText(1, id, 1): a status' name (menu_txt's second text).
fn status_text(b: &Battle, id: u16) -> Option<Vec<u8>> {
    let texts = b.tables.as_ref()?.menu_text.as_ref()?;
    crate::battle::kernel_record(texts, u32::from(id) & 0xfff)
        .and_then(|k| texts.text(&k, 4))
        .map(<[u8]>::to_vec)
}

/// The game's language type as the draws read it (thunk 6410e0), set at the battle's start.
fn language_type(b: &Battle) -> u32 {
    b.language_type.unwrap_or_else(|| {
        log::error!("GAP: a battle window is drawn before the battle's language type is set");
        0
    })
}

/// The Libra window's view while it shows.
fn libra_view(b: &Battle) -> Option<LibraView> {
    let l = &b.menu.libra;
    if !(2..=6).contains(&l.state) {
        return None;
    }
    let language = language_type(b);
    let t = usize::from(l.target);
    let rec = b.records.get(t);
    let tables = b.tables.as_ref();
    let status = l.statuses.get(l.status_at).and_then(|&id| {
        let m = tables?.menu_text.as_ref()?;
        crate::battle::kernel_record(m, u32::from(id) & 0xfff).and_then(|k| m.text(&k, 4)).map(<[u8]>::to_vec)
    });
    let scan = super::libra::scan_text(b, l.target).unwrap_or_default();
    Some(LibraView {
        x: if language == 0 { 0x1c6 } else { 0x18a } - l.slide * 0x50,
        page: l.state >= 3,
        language,
        name: record_name(b, t),
        figures: [rec.u32_at(0x5d0), rec.u32_at(0x594)],
        powers: [rec.u8_at(0x5a8), rec.u8_at(0x5aa)],
        rows: [rec.u8_at(0x5dd), rec.u8_at(0x5da), rec.u8_at(0x5db), rec.u8_at(0x5dc)],
        scan,
        status,
    })
}

/// The sensor window's view while it shows.
fn sensor_view(b: &Battle) -> Option<SensorView> {
    // (Not while Auto Battle runs: DAT 133d6e0.)
    if b.globals.auto_battle {
        return None;
    }
    let s = &b.menu.sensor;
    let target = s.target.filter(|_| s.shown)?;
    let (x, alpha) = super::sensor::slide(b.menu.clock - s.since);
    let rec = b.records.get(usize::from(target));
    let status = s.statuses.get(s.status_at).and_then(|&id| {
        let tables = b.tables.as_ref()?;
        let t = tables.menu_text.as_ref()?;
        crate::battle::kernel_record(t, u32::from(id) & 0xfff).and_then(|k| t.text(&k, 4)).map(<[u8]>::to_vec)
    });
    Some(SensorView {
        x,
        alpha,
        language: language_type(b),
        figures: [rec.u32_at(0x5d0), rec.u32_at(0x594)],
        rows: [rec.u8_at(0x5dd), rec.u8_at(0x5da), rec.u8_at(0x5db), rec.u8_at(0x5dc)],
        status,
    })
}

/// 8955e0's time limit: shown while the shared timer is on (mode not 0): an overdrive window's at the script's
/// dum201 (NkzGetLuluLimitTime), the reel window's at its place (its y 350 of 1080 while the window shows).
fn timer_view(b: &Battle) -> Option<([i16; 2], f32)> {
    if let Some(w) = b.commands.limit_window.as_ref().filter(|w| w.timer.mode != 0) {
        let script = b.tables.as_ref().and_then(|t| t.menu_script.as_ref());
        let at = script.and_then(|s| s.numbers::<2>("dum201")).unwrap_or([0, 0]);
        return Some((at, w.timer.shown));
    }
    let r = b.commands.reel_window.as_ref().filter(|r| r.timer.mode != 0)?;
    let mut at = [r.place.0, r.place.1];
    if r.shown {
        at[1] = (416.0 * 350.0 / 1080.0) as i16;
    }
    Some((at, r.timer.shown))
}

/// The open overdrive window's view while it is drawn (its state 3 or 4).
fn limit_view(b: &Battle) -> Option<LimitView> {
    use crate::battle::limit_windows::Kind;
    let w = b.commands.limit_window.as_ref()?;
    if !matches!(w.state, 3 | 4) {
        return None;
    }
    let tables = b.tables.as_ref()?;
    let script = tables.menu_script.as_ref();
    // Lulu's without a stick (c58ef0 0) is the LocKit's line 0x2e8 (TODrawCrossBoxXYWHC2FW).
    let title = if w.kind == Kind::Lulu && !w.analog {
        tables.lockit.get(0x2e8).cloned().unwrap_or_default()
    } else {
        tables.rom_text(
            &tables.battle_text,
            match w.kind {
                Kind::Tidus => 0x3010,
                Kind::Auron => 0x3011,
                Kind::Lulu => 0x3012,
            },
        )
    };
    Some(LimitView {
        kind: w.kind,
        bar_start: w.bar_start,
        bar_width: w.bar_width,
        zone_start: w.zone.0,
        zone_width: w.zone_width,
        cursor: w.cursor,
        buttons: w.sequence.get(w.entered..).unwrap_or(&[]).to_vec(),
        buttons_from: w.entered,
        buttons_x: script.and_then(|s| s.numbers::<2>("dum217")).map_or(0, |p| p[0]),
        spells: w.spells,
        count_at: script.and_then(|s| s.numbers::<2>("dum212")).unwrap_or([0, 0]),
        fill: [
            script.and_then(|s| s.color("dum210")).unwrap_or(0),
            script.and_then(|s| s.color("dum211")).unwrap_or(0),
        ],
        gauge_unit: w.gauge_unit,
        analog: w.analog,
        title,
    })
}

pub fn view(b: &Battle, save: &[u8]) -> MenuView {
    use crate::battle::end_flow::phase;
    let m = &b.menu;
    let in_battle = matches!(b.globals.end_state, phase::RUNNING | phase::CHECK);
    let open = in_battle && m.slot.is_some();
    let numbers = b.numbers.shown();
    let mut points: Vec<(u8, [f32; 3])> = Vec::new();
    for n in &numbers {
        if !points.iter().any(|p| p.0 == n.slot) {
            points.push((n.slot, number_point(b, usize::from(n.slot))));
        }
    }
    let mut faces: Vec<(u8, Face)> = Vec::new();
    if open {
        let story = save.u16_at(0xbec);
        for row in m.turn_list.rows.iter().flatten() {
            if !faces.iter().any(|f| f.0 == row.slot) {
                faces.push((row.slot, face(b, row.slot, story)));
            }
        }
    }
    let mut characters: Vec<CharacterView> = Vec::new();
    for slot in m.status.rows.iter().flatten().map(|row| row.slot) {
        characters.push(character(b, slot));
    }
    // Auto Battle leaves the command windows (8a49b0, 8a7520, the gil window 8a32b0), the marker over the
    // character (892590 from 89b360), the turn list (8a0590), the help (8936d0) and the target markers (89c870)
    // undrawn while it presses for the player. (8975a0 keeps the marker's slot then: the marker is drawn only with
    // a menu open, which sets it again.)
    let auto = b.globals.auto_battle;
    let windows: Vec<WindowView> = if open && !auto {
        m.windows
            .iter()
            .filter(|w| {
                w.targets.is_none()
                    && matches!(w.step, WindowStep::Opened | WindowStep::Open | WindowStep::Closing)
            })
            .map(|w| window_view(b, save, w))
            .collect()
    } else {
        Vec::new()
    };
    for w in &windows {
        // (The three sisters' entry stands for them all.)
        let sisters = (w.kind == WindowKind::Summon).then_some(0xf..0x12u8).into_iter().flatten();
        for s in w.entries.iter().filter_map(|e| e.slot).chain(sisters) {
            if !characters.iter().any(|c| c.slot == s) {
                characters.push(character(b, s));
            }
        }
    }
    let choosing = open && !auto && m.choosing_targets();
    let script = b.tables.as_ref().and_then(|t| t.menu_script.as_ref());
    MenuView {
        effect_ui: b.effect_ui.clone(),
        scene_ui: b.scene_ui.clone(),
        dim: b.menu_dim.max(0) as u8,
        clock: m.clock,
        status_shown: in_battle && b.globals.menu_on,
        status: m.status.clone(),
        status_texts: std::array::from_fn(|i| {
            let row = m.status.rows[i].as_ref()?;
            status_text(b, *row.statuses.get(row.status_at)?)
        }),
        characters,
        slot: m.slot.filter(|_| open),
        head: m.slot.filter(|_| open && !auto).map(|s| {
            let p = places::option_point(b, usize::from(s), 1);
            [p[0], p[1] - 2.0, p[2]]
        }),
        marker_turn: m.marker_turn,
        windows,
        choosing_targets: choosing,
        cursors: (0..0x1cu32)
            .filter(|&s| choosing && m.targets.chosen >> s & 1 != 0)
            .map(|s| (cursor_point(b, s as usize), s >= 0x14))
            .collect(),
        targets: if choosing { m.targets.chosen } else { 0 },
        turn_list: (open && !auto).then(|| m.turn_list.clone()),
        faces,
        help: m.help.clone().filter(|_| open && !auto),
        help_shown: super::help_shown(save),
        gil: m.gil,
        gil_texts: [0x3014, 0x3015]
            .map(|id| b.tables.as_ref().map(|t| t.rom_text(&t.battle_text, id)).unwrap_or_default()),
        gil_width: script.and_then(|s| s.numbers::<1>("dumm79")).map_or(0.0, |v| f32::from(v[0])),
        empty_slot: b.tables.as_ref().map(|t| t.rom_text(&t.menu_text, 0x1005)).unwrap_or_default(),
        notices: [b.notices.line.clone(), b.notices.title.clone()],
        limit_window: limit_view(b),
        language: language_type(b),
        sensor: sensor_view(b),
        info_line: info_line_view(b, save),
        help_run: (b.menu.info_line.shown && !b.globals.auto_battle).then_some(b.menu.info_line.help_run),
        libra: libra_view(b),
        limit_timer: timer_view(b),
        numbers,
        number_points: points,
        marker_colors: [
            script.and_then(|s| s.color("dum75")).unwrap_or(0),
            script.and_then(|s| s.color("dum76")).unwrap_or(0),
        ],
        overdrive_full: super::status::overdrive_full(b),
    }
}
