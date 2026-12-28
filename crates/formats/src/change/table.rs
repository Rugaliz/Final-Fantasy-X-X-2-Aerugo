//! The game's numbers as spreadsheets: the battle tables (commands, items, prices, the party's first stats, …) and the
//! monsters' stats and rewards, as CSV files that change them.
//!
//! The first row names the columns, the first column (`id`) the rows: a number, a range (`0x10-0x13`) or `*` for all. A cell
//! holds a number, or a change of the number that is there: `x1.5`, `+10`, `-10`; an empty one changes nothing. A column whose
//! name starts with `#`, and a row that does, are notes. A field without a name here is `u8@0x5b`, `u16@0x10` or `u32@0x4`: its
//! width and its place in the record.

use crate::kernel::KernelTable;

/// A field of a record: its name, its place and how many bytes it has.
pub type Field = (&'static str, usize, usize);

const NO_FIELDS: &[Field] = &[];

/// What a command does: the party's, the items', the monsters'. The chances are in percent (254 always, whatever the target
/// resists); a status's turns 254 last until the battle's end.
const COMMAND: &[Field] = &[
    ("mp_cost", 0x25, 1),
    ("overdrive_cost", 0x26, 1),
    ("critical_bonus", 0x27, 1),
    ("formula", 0x28, 1),
    ("accuracy", 0x29, 1),
    ("power", 0x2a, 1),
    ("hits", 0x2b, 1),
    ("shatter_chance", 0x2c, 1),
    ("element", 0x2d, 1),
    ("death_chance", 0x2e, 1),
    ("zombie_chance", 0x2f, 1),
    ("petrify_chance", 0x30, 1),
    ("poison_chance", 0x31, 1),
    ("power_break_chance", 0x32, 1),
    ("magic_break_chance", 0x33, 1),
    ("armor_break_chance", 0x34, 1),
    ("mental_break_chance", 0x35, 1),
    ("confuse_chance", 0x36, 1),
    ("berserk_chance", 0x37, 1),
    ("provoke_chance", 0x38, 1),
    ("threaten_chance", 0x39, 1),
    ("sleep_chance", 0x3a, 1),
    ("silence_chance", 0x3b, 1),
    ("darkness_chance", 0x3c, 1),
    ("shell_chance", 0x3d, 1),
    ("protect_chance", 0x3e, 1),
    ("reflect_chance", 0x3f, 1),
    ("nultide_chance", 0x40, 1),
    ("nulblaze_chance", 0x41, 1),
    ("nulshock_chance", 0x42, 1),
    ("nulfrost_chance", 0x43, 1),
    ("regen_chance", 0x44, 1),
    ("haste_chance", 0x45, 1),
    ("slow_chance", 0x46, 1),
    ("sleep_turns", 0x47, 1),
    ("silence_turns", 0x48, 1),
    ("darkness_turns", 0x49, 1),
    ("shell_turns", 0x4a, 1),
    ("protect_turns", 0x4b, 1),
    ("reflect_turns", 0x4c, 1),
    ("nultide_turns", 0x4d, 1),
    ("nulblaze_turns", 0x4e, 1),
    ("nulshock_turns", 0x4f, 1),
    ("nulfrost_turns", 0x50, 1),
    ("regen_turns", 0x51, 1),
    ("haste_turns", 0x52, 1),
    ("slow_turns", 0x53, 1),
];

/// A character's or aeon's first stats (a new game's).
const PARTY: &[Field] = &[
    ("hp", 0x4, 4),
    ("mp", 0x8, 4),
    ("strength", 0xc, 1),
    ("defense", 0xd, 1),
    ("magic", 0xe, 1),
    ("magic_defense", 0xf, 1),
    ("agility", 0x10, 1),
    ("luck", 0x11, 1),
    ("evasion", 0x12, 1),
    ("accuracy", 0x13, 1),
];

const SHOP: &[Field] = &[
    ("entry1", 0x2, 2),
    ("entry2", 0x4, 2),
    ("entry3", 0x6, 2),
    ("entry4", 0x8, 2),
    ("entry5", 0xa, 2),
    ("entry6", 0xc, 2),
    ("entry7", 0xe, 2),
    ("entry8", 0x10, 2),
    ("entry9", 0x12, 2),
    ("entry10", 0x14, 2),
    ("entry11", 0x16, 2),
    ("entry12", 0x18, 2),
    ("entry13", 0x1a, 2),
    ("entry14", 0x1c, 2),
    ("entry15", 0x1e, 2),
    ("entry16", 0x20, 2),
];

/// A weapon or an armour: the party's first ones, and what the shops have. (A plain attack takes its strength from here, not
/// from the command.)
const EQUIPMENT: &[Field] = &[
    ("owner", 0x4, 1),
    ("armour", 0x5, 1),
    ("formula", 0x8, 1),
    ("power", 0x9, 1),
    ("critical", 0xa, 1),
    ("slots", 0xb, 1),
    ("ability1", 0xe, 2),
    ("ability2", 0x10, 2),
    ("ability3", 0x12, 2),
    ("ability4", 0x14, 2),
];

/// A monster's stats (its file's third part). A resistance is taken from a status's chance; 255 is immunity.
const MONSTER_STATS: &[Field] = &[
    ("hp", 0x14, 4),
    ("mp", 0x18, 4),
    ("overkill", 0x1c, 4),
    ("strength", 0x20, 1),
    ("defense", 0x21, 1),
    ("magic", 0x22, 1),
    ("magic_defense", 0x23, 1),
    ("agility", 0x24, 1),
    ("luck", 0x25, 1),
    ("evasion", 0x26, 1),
    ("accuracy", 0x27, 1),
    ("poison_damage", 0x2a, 1),
    ("absorbs", 0x2b, 1),
    ("immune_to", 0x2c, 1),
    ("resists", 0x2d, 1),
    ("weak_to", 0x2e, 1),
    ("resist_death", 0x2f, 1),
    ("resist_zombie", 0x30, 1),
    ("resist_petrify", 0x31, 1),
    ("resist_poison", 0x32, 1),
    ("resist_power_break", 0x33, 1),
    ("resist_magic_break", 0x34, 1),
    ("resist_armor_break", 0x35, 1),
    ("resist_mental_break", 0x36, 1),
    ("resist_confuse", 0x37, 1),
    ("resist_berserk", 0x38, 1),
    ("resist_provoke", 0x39, 1),
    ("resist_threaten", 0x3a, 1),
    ("resist_sleep", 0x3b, 1),
    ("resist_silence", 0x3c, 1),
    ("resist_darkness", 0x3d, 1),
    ("resist_shell", 0x3e, 1),
    ("resist_protect", 0x3f, 1),
    ("resist_reflect", 0x40, 1),
    ("resist_nultide", 0x41, 1),
    ("resist_nulblaze", 0x42, 1),
    ("resist_nulshock", 0x43, 1),
    ("resist_nulfrost", 0x44, 1),
    ("resist_regen", 0x45, 1),
    ("resist_haste", 0x46, 1),
    ("resist_slow", 0x47, 1),
];

/// What a monster leaves (its file's fifth part). The chances are out of 255.
const MONSTER_REWARDS: &[Field] = &[
    ("gil", 0x0, 2),
    ("ap", 0x2, 2),
    ("ap_overkill", 0x4, 2),
    ("drop1_chance", 0x8, 1),
    ("drop2_chance", 0x9, 1),
    ("steal_chance", 0xa, 1),
    ("equipment_chance", 0xb, 1),
    ("drop1_item", 0xc, 2),
    ("drop1_rare_item", 0xe, 2),
    ("drop2_item", 0x10, 2),
    ("drop2_rare_item", 0x12, 2),
    ("drop1_amount", 0x14, 1),
    ("drop1_rare_amount", 0x15, 1),
    ("drop2_amount", 0x16, 1),
    ("drop2_rare_amount", 0x17, 1),
    ("overkill1_item", 0x18, 2),
    ("overkill1_rare_item", 0x1a, 2),
    ("overkill2_item", 0x1c, 2),
    ("overkill2_rare_item", 0x1e, 2),
    ("overkill1_amount", 0x20, 1),
    ("overkill1_rare_amount", 0x21, 1),
    ("overkill2_amount", 0x22, 1),
    ("overkill2_rare_amount", 0x23, 1),
    ("steal_item", 0x24, 2),
    ("steal_rare_item", 0x26, 2),
    ("steal_amount", 0x28, 1),
    ("steal_rare_amount", 0x29, 1),
    ("bribe_item", 0x2a, 2),
    ("bribe_amount", 0x2c, 1),
    ("equipment_slots", 0x2d, 1),
    ("equipment_formula", 0x2e, 1),
    ("equipment_critical", 0x2f, 1),
    ("equipment_power", 0x30, 1),
    ("equipment_abilities", 0x31, 1),
];

/// The parts of a monster's file that the names speak of; a nameless field of the second is `reward_u8@0x5`.
const STATS_PART: usize = 2;
const REWARDS_PART: usize = 4;
const REWARD: &str = "reward_";

/// The named fields of a table by its file's name (without the ending).
pub fn fields(table: &str) -> &'static [Field] {
    match table {
        "command" | "item" | "monmagic1" | "monmagic2" => COMMAND,
        "ply_save" => PARTY,
        "weapon" | "shop_arms" => EQUIPMENT,
        "ctb_base" => &[("turn_ticks", 0, 1), ("first_turn_range", 1, 1)],
        "item_rate" | "arms_rate" => &[("price", 0, 4)],
        "item_shop" | "arms_shop" => SHOP,
        "takara" => &[("kind", 0, 1), ("amount", 1, 1), ("what", 2, 2)],
        "panel" => &[("raises", 0x10, 2), ("command", 0x12, 2), ("amount", 0x14, 2)],
        _ => NO_FIELDS,
    }
}

/// The monster a file is of (`…/battle/mon/_m001/m001.bin`).
pub fn monster_number(path: &str) -> Option<u32> {
    let (folder, file) = path.rsplit_once('/')?;
    let number = file.strip_prefix('m')?.strip_suffix(".bin")?;
    (folder.contains("/battle/mon/") && folder.ends_with(file.strip_suffix(".bin")?))
        .then(|| number.parse().ok())
        .flatten()
}

/// Whether a file is one these spreadsheets change.
pub fn is_table(path: &str) -> bool {
    path.contains("/kernel/") && path.ends_with(".bin") || monster_number(path).is_some()
}

/// A change of a number.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cell {
    Set(i64),
    Add(i64),
    Times(f64),
}

fn number(s: &str) -> Option<i64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn cell(s: &str) -> Option<Cell> {
    // (Before the numbers: 0x10 is one, x10 is not.)
    if let Some(by) = s.strip_prefix(['x', 'X', '*']) {
        return by
            .trim()
            .replace(',', ".")
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .map(Cell::Times);
    }
    if s.starts_with(['+', '-']) {
        return number(s.trim_start_matches('+').trim()).map(Cell::Add);
    }
    number(s).map(Cell::Set)
}

/// The rows a first cell speaks of: from one number to another.
fn rows(s: &str) -> Option<(u32, u32)> {
    let of = |s: &str| number(s.trim()).and_then(|v| u32::try_from(v).ok());
    match s.split_once('-') {
        _ if s == "*" => Some((0, u32::MAX)),
        Some((a, b)) => of(a).zip(of(b)),
        None => of(s).map(|v| (v, v)),
    }
}

/// A spreadsheet as it was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// The columns' names but the first's; none for those that are notes.
    columns: Vec<Option<String>>,
    rows: Vec<((u32, u32), Vec<Option<Cell>>)>,
}

impl Sheet {
    pub fn parse(data: &[u8]) -> Result<Sheet, String> {
        let text = String::from_utf8_lossy(data);
        let text = text.trim_start_matches('\u{feff}');
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
        let (_, head) = lines.next().ok_or("an empty table")?;
        // (Programs put what their language is used to between the cells.)
        let between = [';', '\t', ','].into_iter().max_by_key(|&c| head.matches(c).count()).unwrap_or(',');
        let mut names = split(head, between).into_iter();
        if names.next().is_none_or(|n| !n.eq_ignore_ascii_case("id")) {
            return Err("its first column is not called id".into());
        }
        let columns: Vec<Option<String>> =
            names.map(|n| (!n.is_empty() && !n.starts_with('#')).then(|| n.to_ascii_lowercase())).collect();
        let mut out = Vec::new();
        for (n, line) in lines {
            let cells = split(line, between);
            let id = cells.first().map_or("", String::as_str);
            let at = rows(id).ok_or_else(|| format!("line {}: {id:?} is no row's number", n + 1))?;
            let mut values = Vec::new();
            for (k, name) in columns.iter().enumerate() {
                let s = cells.get(k + 1).map_or("", String::as_str);
                values.push(match name {
                    Some(name) if !s.is_empty() => Some(
                        cell(s).ok_or_else(|| format!("line {}: {s:?} is no number for {name}", n + 1))?,
                    ),
                    _ => None,
                });
            }
            out.push((at, values));
        }
        Ok(Sheet { columns, rows: out })
    }

    /// The changes of a record, made to it by `set` (the column's name and its change).
    fn record(&self, id: u32, mut set: impl FnMut(&str, Cell) -> Result<(), String>) -> Result<(), String> {
        for ((from, to), cells) in &self.rows {
            if (*from..=*to).contains(&id) {
                for (name, c) in self.columns.iter().zip(cells) {
                    if let (Some(name), Some(c)) = (name, c) {
                        set(name, *c)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// A line's cells; one in quotes may hold what is between the others.
fn split(line: &str, between: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.len() - 1;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                out[last].push('"');
            }
            '"' => quoted = !quoted,
            c if c == between && !quoted => out.push(String::new()),
            c => out[last].push(c),
        }
    }
    out.iter().map(|s| s.trim().to_owned()).collect()
}

/// A column's field: a named one, or one by its width and place.
fn field(name: &str, known: &[Field]) -> Option<(usize, usize)> {
    if let Some(f) = known.iter().find(|f| f.0 == name) {
        return Some((f.1, f.2));
    }
    let (width, at) = name.split_once('@')?;
    let width = match width {
        "u8" => 1,
        "u16" => 2,
        "u32" => 4,
        _ => return None,
    };
    Some((usize::try_from(number(at)?).ok()?, width))
}

fn read(record: &[u8], (at, width): (usize, usize)) -> Option<i64> {
    let b = record.get(at..at + width)?;
    Some(b.iter().rev().fold(0, |v, &b| v << 8 | i64::from(b)))
}

/// Make the change, kept within what the field can hold.
fn write(record: &mut [u8], place: (usize, usize), c: Cell) -> Option<()> {
    let old = read(record, place)?;
    let new = match c {
        Cell::Set(v) => v,
        Cell::Add(v) => old.saturating_add(v),
        Cell::Times(v) => (old as f64 * v).round() as i64,
    };
    // (What stands for a signed number: the game keeps some amounts so.)
    let most = (1i64 << (8 * place.1)) - 1;
    let new = if let Cell::Set(v @ i64::MIN..0) = c { v & most } else { new.clamp(0, most) };
    record[place.0..place.0 + place.1].copy_from_slice(&new.to_le_bytes()[..place.1]);
    Some(())
}

fn unknown(name: &str, known: &[&[Field]]) -> String {
    let names: Vec<&str> = known.iter().flat_map(|k| k.iter().map(|f| f.0)).collect();
    format!("there is no field {name:?}; the names are {} (or u8@…, u16@…, u32@…)", names.join(", "))
}

/// A table or a monster's file with a spreadsheet's changes.
pub fn changed(path: &str, base: &[u8], sheet: &[u8]) -> Result<Vec<u8>, String> {
    let sheet = Sheet::parse(sheet)?;
    if let Some(n) = monster_number(path) {
        return changed_monster(n, base, &sheet);
    }
    let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".bin");
    let known = fields(name);
    let mut table = KernelTable::parse(base.to_vec()).map_err(|e| e.to_string())?;
    let ids: Vec<u32> = table.records().map(|r| r.id).collect();
    for id in ids {
        let record = table.record_bytes_mut(id).ok_or("a record that is not there")?;
        sheet.record(id, |name, c| {
            let place = field(name, known).ok_or_else(|| unknown(name, &[known]))?;
            write(record, place, c).ok_or_else(|| format!("{name} lies past the record's end"))
        })?;
    }
    Ok(table.data().to_vec())
}

/// Where a part of a monster's file lies.
fn part(file: &[u8], n: usize) -> Option<std::ops::Range<usize>> {
    let word = |at: usize| read(file, (at, 4)).and_then(|v| usize::try_from(v).ok());
    let count = word(0).filter(|c| (1..=32).contains(c) && n < *c)?;
    let start = word(4 + 4 * n).filter(|&s| s != 0 && s < file.len())?;
    let end = (n + 1..count).filter_map(|k| word(4 + 4 * k)).find(|&o| o != 0).unwrap_or(file.len());
    Some(start..end.clamp(start, file.len()))
}

fn changed_monster(n: u32, base: &[u8], sheet: &Sheet) -> Result<Vec<u8>, String> {
    let mut out = base.to_vec();
    sheet.record(n, |name, c| {
        let stats = field(name, MONSTER_STATS).map(|f| (STATS_PART, f));
        let rewards = || field(name, MONSTER_REWARDS).filter(|_| !name.contains('@'));
        let nameless = || name.strip_prefix(REWARD).and_then(|n| field(n, NO_FIELDS));
        let (which, place) = stats
            .or_else(|| rewards().or_else(nameless).map(|f| (REWARDS_PART, f)))
            .ok_or_else(|| unknown(name, &[MONSTER_STATS, MONSTER_REWARDS]))?;
        // (Some monsters have no such part: they never fight.)
        let Some(at) = part(&out, which).filter(|r| place.0 + place.1 <= r.len()) else { return Ok(()) };
        write(&mut out[at], place, c).ok_or_else(|| format!("{name} lies past the record's end"))
    })?;
    Ok(out)
}

/// A table as a spreadsheet: every record's named fields, or all of its bytes when none has a name; `note` gives a record's
/// name to read it by.
pub fn sheet(name: &str, table: &KernelTable, note: &dyn Fn(u32) -> String) -> String {
    let known = fields(name);
    let size = table.records().map(|r| r.bytes.len()).min().unwrap_or(0);
    let columns: Vec<(String, (usize, usize))> = match known.is_empty() {
        false => known.iter().map(|f| (f.0.to_owned(), (f.1, f.2))).collect(),
        true => (0..size / 2).map(|k| (format!("u16@{:#x}", 2 * k), (2 * k, 2))).collect(),
    };
    let records =
        table.records().map(|r| (r.id, note(r.id), columns.iter().map(|c| read(r.bytes, c.1)).collect()));
    written(columns.iter().map(|c| c.0.as_str()), records)
}

/// Monsters' files as one spreadsheet (`monsters.csv`).
pub fn monster_sheet(monsters: &[(u32, String, Vec<u8>)]) -> String {
    let columns = MONSTER_STATS
        .iter()
        .map(|f| (STATS_PART, f))
        .chain(MONSTER_REWARDS.iter().map(|f| (REWARDS_PART, f)));
    let columns: Vec<_> = columns.collect();
    let records = monsters.iter().map(|(id, name, file)| {
        let of = |&(p, f): &(usize, &Field)| read(&file[part(file, p)?], (f.1, f.2));
        (*id, name.clone(), columns.iter().map(of).collect())
    });
    written(columns.iter().map(|c| c.1.0), records)
}

fn written<'a>(
    names: impl Iterator<Item = &'a str>,
    records: impl Iterator<Item = (u32, String, Vec<Option<i64>>)>,
) -> String {
    let mut out = String::from("id,#name");
    for n in names {
        out.push(',');
        out.push_str(n);
    }
    for (id, name, values) in records {
        out.push_str(&format!("\n{id},\"{}\"", name.replace('"', "\"\"")));
        for v in values {
            out.push(',');
            out.extend(v.map(|v| v.to_string()));
        }
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of records of eight bytes, numbered from `first`.
    fn table(first: u16, records: &[[u8; 8]]) -> Vec<u8> {
        let mut d = vec![0u8; 0x14];
        let word = |v: u16| v.to_le_bytes();
        d[0..2].copy_from_slice(&word(1));
        d[8..10].copy_from_slice(&word(first));
        d[10..12].copy_from_slice(&word(first + records.len() as u16 - 1));
        d[12..14].copy_from_slice(&word(8));
        d[14..16].copy_from_slice(&word(8 * records.len() as u16));
        d[16..20].copy_from_slice(&0x14u32.to_le_bytes());
        d.extend(records.concat());
        d
    }

    #[test]
    fn cells_and_rows() {
        assert_eq!(cell("0x10"), Some(Cell::Set(16)));
        assert_eq!(cell("x1.5"), Some(Cell::Times(1.5)));
        assert_eq!(cell("*2,5"), Some(Cell::Times(2.5)));
        assert_eq!((cell("+7"), cell("-7")), (Some(Cell::Add(7)), Some(Cell::Add(-7))));
        assert_eq!((cell("seven"), cell("x")), (None, None));
        assert_eq!(
            (rows("5"), rows("0x10-0x12"), rows("*")),
            (Some((5, 5)), Some((16, 18)), Some((0, u32::MAX)))
        );
        assert_eq!(split("a, \"b,\"\"c\"\"\" ,", ','), ["a", "b,\"c\"", ""]);
    }

    #[test]
    fn a_tables_numbers_change() {
        let path = "ffx_ps2/ffx/master/new_uspc/battle/kernel/item_rate.bin";
        let base = table(4, &[[100, 0, 0, 0, 1, 2, 3, 4], [50, 1, 0, 0, 0, 0, 0, 0], [0; 8]]);
        let read = |sheet: &str| {
            let t = KernelTable::parse(changed(path, &base, sheet.as_bytes()).unwrap()).unwrap();
            t.records().map(|r| r.bytes.to_vec()).collect::<Vec<_>>()
        };
        let r = read("# cheaper\nid;#name;price;u8@0x4\n*;all;x0.5;\n5;;+1;9\n\n0x6;;70000;-300\n");
        assert_eq!(r[0], [50, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(r[1], [154, 0, 0, 0, 9, 0, 0, 0]);
        assert_eq!(r[2], [0x70, 0x11, 1, 0, 0, 0, 0, 0]);
        // What cannot be right is an error, with what would be.
        let e = |s: &str| changed(path, &base, s.as_bytes()).unwrap_err();
        assert!(e("id,cost\n4,1").contains("price"));
        assert!(e("id,u16@0x7\n4,1").contains("past"));
        assert!(e("name,price\n4,1").contains("id"));
        assert!(e("id,price\n4,cheap").contains("line 2"));
        // A table goes out as it comes in.
        let t = KernelTable::parse(base.clone()).unwrap();
        let out = sheet("item_rate", &t, &|id| format!("item \"{id}\""));
        assert!(out.starts_with("id,#name,price\n4,\"item \"\"4\"\"\",100\n"));
        assert_eq!(changed(path, &base, out.as_bytes()).unwrap(), base);
    }

    #[test]
    fn a_monsters_numbers_change() {
        let path = "ffx_ps2/ffx/master/jppc/battle/mon/_m012/m012.bin";
        assert_eq!(monster_number(path), Some(12));
        assert_eq!(monster_number("ffx_ps2/ffx/master/jppc/battle/btl/m012.bin"), None);
        let mut file = vec![0u8; 0x18 + 0x50 + 0x40];
        file[0] = 5;
        file[4 + 4 * STATS_PART] = 0x18;
        file[4 + 4 * REWARDS_PART] = 0x68;
        file[0x18 + 0x14] = 200;
        file[0x68 + 2] = 10;
        let sheet = "id,hp,ap,reward_u8@0x5,u8@0x28\n*,x2,x3,,\n12,+1,,7,8\n13,1,1,1,1";
        let out = changed(path, &file, sheet.as_bytes()).unwrap();
        assert_eq!(read(&out, (0x18 + 0x14, 4)), Some(401));
        assert_eq!((out[0x68 + 2], out[0x68 + 5], out[0x18 + 0x28]), (30, 7, 8));
        assert!(changed(path, &file, b"id,health\n*,1").is_err());
        let all = monster_sheet(&[(12, "Dinonix".into(), file)]);
        assert!(all.lines().nth(1).unwrap().starts_with("12,\"Dinonix\",200,0,"));
    }
}
