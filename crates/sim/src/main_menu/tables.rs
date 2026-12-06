//! What the main menu's modules read besides the battle's tables: the status table (st_number: the lists the
//! Status pages show), the status and aeon texts, the menu script (`menu_script.bin`, the layout values the
//! modules ask by name).

use std::sync::Arc;

use aerugo_formats::KernelTable;
use aerugo_formats::menu_script::MenuScript;
use aerugo_vfs::{Language, Vfs};

/// The face pictures: the characters' (`face_ply`, 0x2ed0) and the aeons' (`face_smn`, 0x2ed4).
pub const FACE_PLAYER: &str = "ffx_data/gamedata/ps3data/menu/d3d11/face_ply.dds.phyre";
pub const FACE_SUMMON: &str = "ffx_data/gamedata/ps3data/menu/d3d11/face_smn.dds.phyre";
/// The size the menu cuts both by, whatever the file's (TOGetImageWH(0x2ed0 / 0x2ed4)).
pub const FACE_SHEET: (f32, f32) = (512.0, 256.0);

#[derive(Debug, Clone)]
pub struct MenuTables {
    /// MsMenuStatusNum(0): kernel set 0xd file 0x1d's first record, entries of four bytes (a list, a second
    /// byte, a command or ability id) up to a first byte 0xff.
    pub status_lists: Vec<u8>,
    /// Kernel text tables 0xb (status_txt) and 0xc (summon_txt).
    pub status_text: Option<KernelTable>,
    pub summon_text: Option<KernelTable>,
    /// Kernel text table 8 (item_txt: the Items screen's commands).
    pub item_text: Option<KernelTable>,
    /// Kernel text table 5 (arms_txt: the Equip screen's warnings).
    pub arms_text: Option<KernelTable>,
    /// Kernel text table 7 (config_txt).
    pub config_text: Option<KernelTable>,
    /// Kernel text table 10 (name_txt: the name entry's).
    pub name_text: Option<KernelTable>,
    /// The remaster's own words (LocKit/FFX_LOC_KIT_PS3_<lang>.BIN: a line each, LocalizationManager_getText).
    pub lockit: Vec<Vec<u8>>,
    /// The menu script (TkMn2Seq*(1, …)).
    pub script: Option<MenuScript>,
    /// The Sphere Grid's files.
    pub sphere_grid: super::sphere_grid::Data,
    /// The language type is 0 or 9–11 (the Sphere Grid's narrow windows, [1a85f74]).
    pub narrow: bool,
    /// The aeons' learning and growth (sum_grow: [112a960], set 0x2f file 6) and the Customize recipes (kaizou:
    /// [112a964], file 5), read at the battle's start-up.
    pub sum_grow: Option<KernelTable>,
    pub kaizou: Option<KernelTable>,
}

/// readLocalizationKit: the language's line file.
pub fn lockit(vfs: &Vfs, lang: Language) -> Vec<Vec<u8>> {
    let suffix = match lang {
        Language::Japanese => "jp",
        Language::English => "us",
        Language::French => "fr",
        Language::Spanish => "sp",
        Language::German => "de",
        Language::Italian => "it",
        Language::Korean => "kr",
        Language::ChineseSimplified | Language::ChineseTraditional => "ch",
    };
    let path = format!("ffx_data/gamedata/ps3data/lockit/ffx_loc_kit_ps3_{suffix}.bin");
    let Ok(d) = vfs.read(&path) else {
        log::error!("GAP: the LocKit {path} did not read: the remaster's own words are missing");
        return Vec::new();
    };
    d.split(|&b| b == b'\n').map(|l| l.iter().copied().filter(|&b| b != b'\r').collect()).collect()
}

impl MenuTables {
    pub fn load(vfs: &Vfs, lang: Language) -> Option<Arc<MenuTables>> {
        let kernel = |name: &str| {
            let path = format!("ffx_ps2/ffx/master/jppc/battle/kernel/{name}.bin");
            KernelTable::parse(vfs.read_localized(&path, lang).ok()?).ok()
        };
        let numbers = kernel("st_number");
        let status_lists = numbers
            .as_ref()
            .and_then(|t| {
                // (kernel_rec gives the record's place; the menu reads on past the record.)
                let r = crate::battle::kernel_record(t, 0)?;
                let at = r.bytes.as_ptr() as usize - t.data().as_ptr() as usize;
                Some(t.data()[at..].to_vec())
            })
            .unwrap_or_default();
        if status_lists.is_empty() {
            log::error!("GAP: st_number.bin (the Status pages' lists) did not read");
        }
        Some(Arc::new(MenuTables {
            status_lists,
            status_text: kernel("status_txt"),
            summon_text: kernel("summon_txt"),
            item_text: kernel("item_txt"),
            arms_text: kernel("arms_txt"),
            config_text: kernel("config_txt"),
            name_text: kernel("name_txt"),
            sum_grow: kernel("sum_grow"),
            kaizou: kernel("kaizou"),
            lockit: lockit(vfs, lang),
            script: vfs
                .read_localized("ffx_ps2/ffx/master/jppc/menu/menu_script.bin", lang)
                .ok()
                .and_then(|d| MenuScript::parse(&d).ok()),
            sphere_grid: super::sphere_grid::Data::load(vfs, lang),
            narrow: crate::field::language_type(lang).is_some_and(|t| t == 0 || (9..0xc).contains(&t)),
        }))
    }

    /// TkMenuGetCommandMax / TkMenuGetCommandOffset: how many entries have the list (byte 0) and second byte
    /// (byte 1), read on from the first that has them; their ids.
    pub fn list(&self, list: u8, second: u8) -> Vec<u16> {
        let entries: Vec<&[u8]> = self.status_lists.chunks_exact(4).take_while(|e| e[0] != 0xff).collect();
        let count = entries.iter().filter(|e| e[0] == list && e[1] == second).count();
        let first = entries.iter().position(|e| e[0] == list && e[1] == second).unwrap_or(0);
        entries.iter().skip(first).take(count).map(|e| u16::from_le_bytes([e[2], e[3]])).collect()
    }
}
