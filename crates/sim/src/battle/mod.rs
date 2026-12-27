//! Battles as the original runs them.
//!
//! A battle starts from the field (a script's 7002 or a walking roll) as an encounter: an area, one of its groups
//! and a formation. MsBattleExe picks the battle's file (battle file set 0xe: the area's first file, then the
//! formations of the groups before, then the formation's place in its group) and names the battle "<area>_<nn>"
//! from the area's name and the formation's number; the read steps then load that file, the party's records from
//! the save, each monster's file and texts, and run the battle's scripts.
//!
//! Files (numbered through the battle file table, sets 0xd / 0xe / 0x10):
//! - a battle file (`battle/btl/<name>/<name>.bin`) and a monster file (`battle/mon/_mNNN/mNNN.bin`) are chunk
//!   containers: u32 chunk count, then each chunk's offset (0: none); a chunk ends where the next present one
//!   starts.
//! - Battle file chunks: 0 the battle's script, 1 (its first byte kept by the set-up), 2 the formation (+1 a flag
//!   the music set-up reads, +2 the effect texture set, +3 a flag several set-up steps read (its role is not
//!   traced yet), +0xc eight monster ids: 0x1000 | monster number, 0xffff none), 3 the positions.
//! - Monster file chunks: 0 the monster's script, 1 (its first byte kept at +0xdf6), 2 the stats, 4 the
//!   rewards (0x118 bytes, copied to the slot's reward record), 5 its sound data, 6 (kept for the display).
//! - Kernel tables the battle reads (`battle/kernel/`, localized): command, ply_rom, a_ability, item, monmagic1,
//!   monmagic2, and monster1–3 (the monsters' names and texts: numbers below 0x65 in monster1, 0x65–0xb4 in
//!   monster2, the rest in monster3).
//!
//! The records: [`records`].

pub mod bodies;
pub mod camera;
pub mod command_lists;
pub mod commands;
pub mod damage;
pub mod display;
pub mod effects;
pub mod end;
pub mod end_flow;
pub mod hits;
pub mod inventory;
pub mod limit_windows;
pub mod menu;
pub mod moves;
pub mod natives;
pub mod notices;
pub mod numbers;
pub mod overdrive;
pub mod party;
pub mod places;
pub mod records;
pub mod reels;
pub mod script_calls;
pub mod scripts;
pub mod setup;
pub mod sounds;
pub mod special;
pub mod status;
pub mod turn_status;
pub mod turns;

use std::ops::Range;
use std::sync::Arc;

use aerugo_formats::KernelTable;
use aerugo_vfs::{Language, Vfs};

pub use records::Records;

/// The battle file sets of the file table.
pub const KERNEL_SET: usize = 0xd;
pub const BATTLE_SET: usize = 0xe;
pub const MONSTER_SET: usize = 0x10;

/// A chunk container (battle and monster files).
#[derive(Debug, Clone, Default)]
pub struct ChunkFile {
    pub bytes: Vec<u8>,
    chunks: Vec<Option<Range<usize>>>,
}

impl ChunkFile {
    pub fn parse(bytes: Vec<u8>) -> Option<ChunkFile> {
        let word =
            |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let count = word(0)?;
        if !(1..=32).contains(&count) {
            return None;
        }
        let offsets = (0..count).map(|i| word(4 + 4 * i)).collect::<Option<Vec<_>>>()?;
        let chunks = offsets
            .iter()
            .enumerate()
            .map(|(i, &start)| {
                if start == 0 || start > bytes.len() {
                    return None;
                }
                let end = offsets[i + 1..].iter().copied().find(|&o| o != 0).unwrap_or(bytes.len());
                Some(start..end.clamp(start, bytes.len()))
            })
            .collect();
        Some(ChunkFile { bytes, chunks })
    }

    /// A chunk's bytes (empty when the file has none).
    pub fn chunk(&self, index: usize) -> &[u8] {
        self.chunks.get(index).cloned().flatten().map_or(&[], |r| &self.bytes[r])
    }

    pub fn has_chunk(&self, index: usize) -> bool {
        self.chunks.get(index).is_some_and(|c| c.is_some())
    }
}

/// The battle file's chunks.
pub mod battle_chunk {
    pub const SCRIPT: usize = 0;
    pub const HEAD: usize = 1;
    pub const FORMATION: usize = 2;
    pub const POSITIONS: usize = 3;
}

/// The monster file's chunks.
pub mod monster_chunk {
    pub const SCRIPT: usize = 0;
    pub const HEAD: usize = 1;
    pub const STATS: usize = 2;
    pub const REWARDS: usize = 4;
    pub const SOUNDS: usize = 5;
    pub const DISPLAY: usize = 6;
}

/// The formation chunk's fields.
pub mod formation {
    /// A flag the battle music set-up reads (0081ec20 gets whether it is 1).
    pub const MUSIC_FLAG: usize = 1;
    /// The battle effect texture set (MsEtEffectReadTex).
    pub const EFFECT_TEXTURES: usize = 2;
    /// A flag the record set-up reads (+0x20 of every record, and every character's command 0x3002).
    pub const SPECIAL: usize = 3;
    /// Eight monster ids (u16).
    pub const MONSTERS: usize = 0xc;
}

/// The kernel tables a battle reads.
#[derive(Debug, Clone)]
pub struct BattleTables {
    pub command: KernelTable,
    pub ply_rom: KernelTable,
    /// ply_save (battle set 0xd file 1): the starting party records; 0x12 / 0x13 the full command sets.
    pub ply_save: KernelTable,
    pub abilities: KernelTable,
    pub items: KernelTable,
    pub monster_magic1: KernelTable,
    pub monster_magic2: KernelTable,
    /// monster1–3.
    pub monsters: [KernelTable; 3],
    /// prepare (kernel file 0x20, the Mix table: by the larger item's number, a u16 result per smaller one).
    pub prepare: KernelTable,
    /// ctb_base (kernel file 0xb, not localized): by agility − 1, +0 the ticks of a turn, +1 the range of the
    /// first turn's random head start.
    pub ctb_base: KernelTable,
    /// The motion speed table (battle/mot/mot.bin, the battle file set's 0x1e; DAT 112a954): the blends between
    /// motions by model kind (MsSetMotBinAddress, MsMotionSpeedSetNormal).
    pub motion_speeds: Option<Vec<u8>>,
    /// The menus' texts: btl_txt (the battle's), menu_txt (the menus').
    pub battle_text: Option<KernelTable>,
    pub menu_text: Option<KernelTable>,
    /// The main menu's texts (mmain_txt: each command's name and help).
    pub main_menu_text: Option<KernelTable>,
    /// The battle menu's script file (its layout values and scenes).
    pub menu_script: Option<aerugo_formats::menu_script::MenuScript>,
    /// The language the tables were read in (the battle's own texts are read in it).
    pub language: Language,
    /// The remaster's own words (the LocKit's lines: LocalizationManager's, 6db1f0).
    pub lockit: Vec<Vec<u8>>,
    /// The menu font (menu/base.ftc), for the widths the battle menu's state turns on (the info line, the
    /// help's running text).
    pub font: Option<aerugo_formats::ftc::Ftc>,
}

impl BattleTables {
    /// A text of the battle's or the menus' (MsMenuGetText).
    pub fn rom_text(&self, table: &Option<KernelTable>, id: u32) -> Vec<u8> {
        let Some(t) = table else { return Vec::new() };
        kernel_record(t, id & 0xfff).and_then(|k| t.text(&k, 0)).unwrap_or_default().to_vec()
    }

    pub fn load(vfs: &Vfs, lang: Language) -> Option<Arc<BattleTables>> {
        let table = |name: &str| {
            let path = format!("ffx_ps2/ffx/master/jppc/battle/kernel/{name}.bin");
            KernelTable::parse(vfs.read_localized(&path, lang).ok()?).ok()
        };
        Some(Arc::new(BattleTables {
            command: table("command")?,
            ply_rom: table("ply_rom")?,
            ply_save: table("ply_save")?,
            abilities: table("a_ability")?,
            items: table("item")?,
            monster_magic1: table("monmagic1")?,
            monster_magic2: table("monmagic2")?,
            monsters: [table("monster1")?, table("monster2")?, table("monster3")?],
            prepare: KernelTable::parse(vfs.read("ffx_ps2/ffx/master/jppc/battle/kernel/prepare.bin").ok()?)
                .ok()?,
            ctb_base: KernelTable::parse(
                vfs.read("ffx_ps2/ffx/master/jppc/battle/kernel/ctb_base.bin").ok()?,
            )
            .ok()?,
            motion_speeds: vfs.read("ffx_ps2/ffx/master/jppc/battle/mot/mot.bin").ok(),
            battle_text: table("btl_txt"),
            menu_text: table("menu_txt"),
            main_menu_text: table("mmain_txt"),
            menu_script: vfs
                .read_localized("ffx_ps2/ffx/master/jppc/menu/battle_script.bin", lang)
                .ok()
                .and_then(|d| aerugo_formats::menu_script::MenuScript::parse(&d).ok()),
            language: lang,
            lockit: crate::main_menu::tables::lockit(vfs, lang),
            font: {
                let f = crate::menu_text::load_font(vfs, lang);
                if f.is_none() {
                    log::error!("GAP: the battle's menu font (menu/base.ftc) did not read");
                }
                f
            },
        }))
    }
}

/// kernel_rec: a table's record by id; an id no segment holds reads the first segment's first record.
pub fn kernel_record(t: &KernelTable, id: u32) -> Option<aerugo_formats::kernel::Record<'_>> {
    t.record(id).or_else(|| t.record(t.segments().first()?.first_id))
}

/// Where a battle comes from and what it is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encounter {
    pub battle: crate::encounter::Battle,
    /// The battle file's number in set 0xe.
    pub file: usize,
    /// "<area>_<nn>".
    pub name: String,
    /// The area's id.
    pub area_id: u16,
}

impl Encounter {
    pub fn new(
        table: &crate::encounter::EncounterTable,
        battle: crate::encounter::Battle,
    ) -> Option<Encounter> {
        let area = table.areas.get(battle.area)?;
        Some(Encounter {
            battle,
            file: table.battle_file(&battle)?,
            name: format!("{}_{:02}", area.name, battle.formation_id),
            area_id: area.id,
        })
    }
}

/// One combatant as the host shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combatant {
    pub slot: usize,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    /// Ticks before its turn.
    pub wait: u8,
}

/// A battle menu entry as the host shows it: the id, its name, and for an entry whose window has its own
/// list (MsGetSaveWindow), the window and that list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub id: u16,
    pub name: String,
    pub window: Option<u8>,
    /// The window's list is ported (so an empty `list` is an empty window).
    pub listed: bool,
    pub list: Vec<(u16, String)>,
}

/// A field native the battle's scripts call on the stage's map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldCall {
    /// 800d(id, v): the map effects' flag 0x10 (v 0 sets it).
    MapEffectFlag(i32, i32),
    /// 8000(group, on): a map group shown or hidden.
    MapGroup(i32, i32),
    /// 8036(group, v): the same flag of a group's map effects. 800c(on): the map effects on or off.
    MapEffectGroup(i32, i32),
    MapEffectsOn(bool),
    /// 4019(_): the screen accumulation takes the current picture (Sg_AccSetCurrent); 401a(alpha, frames): its
    /// alpha ramp — the field's screen channels, as the field natives do them.
    AccumulationCurrent,
    Accumulation(i16, i16),
    /// 400a(v): the motion blur. 4034(v): the map's alpha byte.
    MotionBlur(i16),
    MapAlpha(u8),
    /// 8038, 803a, 803c, 803e: the fog's near and far distance, its limit and its colour.
    FogNear(f32),
    FogFar(f32),
    FogLimit(f32),
    FogColour([i32; 3]),
    /// 8037(near, far, limit): all three at once. 803f, 8040, 8041: one channel of the colour.
    Fog([f32; 3]),
    FogChannel(usize, i32),
    /// 802d: the map's first 2D layer shown, the remaster's hidden. 4043(a, b): the shadow pair.
    FirstLayer,
    ShadowPair([i32; 2]),
    /// A sound of the battle's.
    Sound(sounds::SoundCall),
    /// 0189(page): the walk mesh page switch.
    PageSwitch(i32),
    /// MsRegMotionRead: the registered motions (motion group (2, 0, 0)) read; their read's end sets DAT c9cf.
    RegMotionRead,
    /// 79cca0: the registered motions let go when the battle read them.
    RegMotionFree,
    /// 708a: the encounter weights of the label's area reset (MsInitBattleEncount).
    EncounterReset(u32),
    /// 708c: the label's formation's weight set.
    EncounterWeight(u32, u8),
    /// 4013(light, r, g, b, yaw, pitch): one of the lights characters are lit by; 403b(i, v): an effect by its id.
    Light {
        light: i32,
        rgb: [i32; 3],
        yaw: i32,
        pitch: i32,
    },
    IdEffect(i32, i32),
    /// MsAtelGetCameraID (90a750): a map object's turn and place. yiDisposeAnimDObj(object, −1) (9084b0): its
    /// keyframes stopped.
    MapObject {
        object: u16,
        rotation: [f32; 4],
        place: [f32; 4],
    },
    MapObjectStop(u16),
    /// Yn_PSimSetPos (919f10): an end of the map's simulated ropes. Yn_SeaSetPos (91ae80), Yn_SeaSetAng (91ae40) and
    /// yiSetRotTransDObj (91aea0): the place, the turn and the flow of the map's sea of model tiles.
    RopeEnd(usize, [f32; 3]),
    SeaPlace([f32; 3]),
    SeaTurn([f32; 3]),
    SeaFlow([f32; 2]),
    /// Yn_SeaSetMatrix (91ae60).
    SeaMatrix(crate::chr::elements::Mat),
    /// The current music fades out over these frames; it is stopped and another one read; that one starts.
    MusicFade(i32),
    MusicRead(i32),
    MusicStart(i32),
    /// The screen fades to black over these frames; the event's background sounds fade out over them.
    FadeOut(i16),
    BackgroundFade(i32),
}

/// What a battle's scripts ask of a message window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageCall {
    /// Open a window with a text of the battle's: a message at a place (its alignment, its corner).
    Message {
        window: usize,
        text: usize,
        align: i32,
        x: i32,
        y: i32,
    },
    /// The same as a subtitle at the foot of the screen.
    Subtitle {
        window: usize,
        text: usize,
        al_bhed: bool,
    },
    Close(usize),
    /// 8ab7b0: every window's frame and text that are on begin to close (the battle's end).
    CloseAll,
}

/// One read cue entry (7ad3f0's arguments: the kind, the slot, the other slot, the file, the process).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadCueEntry {
    pub kind: u8,
    pub slot: u8,
    pub other: u8,
    pub file: u16,
    pub process: u8,
}

impl ReadCueEntry {
    /// Not one of the original's kinds: MsBtlReadCueRegistWeapon(`slot`, the mask `other`) asked where the save
    /// was not at hand; the reader puts its entries in this one's place.
    pub const WEAPONS: u8 = 0x80;
}

/// A battle.
#[derive(Debug, Clone)]
pub struct Battle {
    /// A scripted run's choice for monsters: slot, command, the slots it is used on (0: what the script chose).
    pub chosen_for_monsters: Vec<(u8, u16, u32)>,
    pub encounter: Encounter,
    pub file: ChunkFile,
    /// The monster files read, in read order (a record's [`records::MONSTER_FILE`] is an index here + 1).
    pub monster_files: Vec<ChunkFile>,
    pub records: Records,
    /// The party as the battle starts (three front-line slots, then the four after them; 0xff none).
    pub front_line: [u8; 7],
    /// The save's reserve order as the battle copied it (save +0x3d5b, 17 bytes).
    pub reserve_order: [u8; 0x11],
    /// Who strikes first (MsGetFirstAttack): 0 neither, 1 the party, 2 the monsters.
    pub first_attack: u8,
    /// The area's id (the area entry's first word).
    pub area_id: u16,
    /// The combatant each script worker stands for (worker +0xc0, 0xff none), by the machine's numbering.
    pub worker_slots: Vec<u8>,
    pub globals: natives::BattleGlobals,
    pub turns: turns::Turns,
    pub commands: commands::Commands,
    /// The kernel tables (the turn end reads ctb_base).
    pub tables: Option<Arc<BattleTables>>,
    pub spoils: end::Spoils,
    /// The battle is over (7928d0's result) and written back.
    pub finished: Option<u8>,
    /// What the scripts asked of the battle's message windows this frame, and how each window's text stands (0 not
    /// up, 1 coming in, 2 a page shown, 3 all of it).
    pub message_calls: Vec<MessageCall>,
    pub message_states: [u16; 8],
    /// Confirm goes down this frame (the message waits read it).
    pub message_confirm: bool,
    /// The game's language type (graphicGetCurrentLanguageType +4), which a few battle rules read.
    pub language_type: Option<u32>,
    /// The event the battle is fought in (DAT 12fbc40); none until the battle's set-up hands it in.
    pub event: Option<u16>,
    /// The battle's own texts (DAT a9b8 = 23112c4: TKMallocAndReadEventMessage(name), the language's
    /// new_<code>pc/battle/btl/<name>/<name>.bin; none when it has none): u16 offsets 4 apart, two per entry
    /// (by the save's text variant).
    pub texts: Option<Vec<u8>>,
    /// The save's text variant (MsGetSaveConfigHiragana) as the battle was set up.
    pub text_variant: bool,
    /// The item and equipment tables (an equipment drop's name and model).
    pub item_tables: Option<Arc<crate::items::ItemTables>>,
    /// The Item and Use lists (DAT c6b6 / c796).
    pub item_lists: inventory::ItemLists,
    /// The battle menu, and the numbers the hits show.
    pub menu: Box<menu::BattleMenu>,
    pub numbers: numbers::Numbers,
    /// The notices and the running command's title.
    pub notices: notices::Notices,
    /// The battle menus' lists (DAT 2310cd8).
    pub command_lists: command_lists::CommandLists,
    /// Battle events the natives asked for (space, entry, from the battle's own script: 703c; else 797bc0's
    /// order: 703f), requested when the frame next can.
    pub pending_events: Vec<(usize, usize, bool)>,
    /// The front line and reserve order as an aeon was called (DAT c89c / c8b4), put back when it returns.
    pub called_from: ([u8; 7], [u8; 0x11]),
    /// Slots whose save stats the field recomputes after the frame (MsSetSaveParam, after an equipment change).
    pub save_param_requests: Vec<usize>,
    /// Action requests the record steps make (the record, by whom, the action entry: MsSetDamage's 3, 78c740's
    /// 4, MsDeleteInputCue's 6; the request's kind) and the turns their last hits end, run as soon as the step is over.
    pub reactions: Vec<commands::Reaction>,
    /// Motion requests (7ab360: the record, the motion, wait, mode) the hits' damage motions make (78ca20), run
    /// when the frame next can.
    pub motion_requests: Vec<moves::Deferred>,
    /// The read cue (7ad3f0: DAT 112bea0, 0x20 entries of 0xc): what to read (0 the chr data, 2 the motion file,
    /// 3 the weapons), for which slot, its file, then the process its read ends with (MsBtlReadCueManage: 1
    /// 783b90, 2 / 6 / 8 / 10 MsBtlReadPlayerProcess, 3 / 7 MsBtlReadMonsterProcess, 4 / 5 the weapons). The
    /// field reads them at once after the frame.
    pub read_cue: Vec<ReadCueEntry>,
    /// The field's encounter table as the battle reads and changes it (708a–708c; the changes go back to the
    /// field's as field calls).
    pub encounters: Option<Arc<crate::encounter::EncounterTable>>,
    /// The hits applied so far (attacker, target, HP result), for the host's display.
    pub hit_log: Vec<(u8, u8, i32)>,
    /// The camera island while the battle's frame runs (the field's, swapped in), the machine workers' camera
    /// handles, the battle control's camera worker (system_01's header +0x18) and the magic file playing.
    pub cam: crate::event_camera::CamMem,
    pub cam_slots: Vec<u32>,
    /// The machine workers' bind kinds (worker +0xaa: 0002 sets 2, the only binding native the battle scripts
    /// call; its 019d(0) reads it back).
    pub worker_binds: Vec<u8>,
    /// Magic 0x92's camera count (DAT c494c8: MagicFile_Load 9da430 sets 0 for magic 0x92, else −1; the eye's
    /// second stop, 6016, sets the coin and ends it) and its coin (DAT 12fb7e0: 6080 takes it, 701e drops it in
    /// battles 0x235, 0x236 and 0x238). The game's globals: taken from the field's at the set-up, given back at
    /// the end.
    pub magic_stop_count: i32,
    pub magic_coin: bool,
    pub camera_worker: u16,
    pub magic_file: Option<i32>,
    /// A magic module stopped this frame and kept for deletion (DAT c64cb0: MagicFile_Cleanup 9da2d0); the main
    /// loop unloads it at the frame's end (9dac60).
    pub magic_kept: bool,
    /// The magic file that module is (DAT c64ca8): MagicFile_Load takes it back when asked for the same file.
    pub magic_kept_file: Option<i32>,
    /// op_zbuf_clear's five render data: the instance its next call takes ([c48c10], 1..5 in turn) and those
    /// made (bit instance − 1). A call whose instance is not made only makes it (711680); later calls draw the
    /// clear. MagicFile_Unload frees them (ClearByType(0xb): the VFX type outside an effect's entries is 4).
    pub depth_clear_next: u8,
    pub depth_clears_made: u8,
    /// The map drawn into a texture (PhyreScene +0xfc00 ..): on until the magic's module is unloaded.
    pub world_texture: Option<crate::ppp::vfx::WorldToTexture>,
    pub world_textures_asked: u32,
    /// The battle file's place table (chunk 3; MsBtlGetPos also writes it).
    pub places: Vec<u8>,
    /// The records' bodies and the motion groups they play from.
    pub bodies: bodies::Bodies,
    /// The numbers the monsters of the three counted kinds get as they are read (DAT ca84 / ca88 / ca8c, +0x5c3).
    pub monster_numbers: [u8; 3],
    /// The random streams while the battle's frame runs (the field's, swapped in; the natives draw from them).
    pub random: crate::field::rng_streams::RngStreams,
    /// The menu pad word's buttons newly down this frame (DAT 25d09d4's layout: 0x20 circle), for the effects'
    /// pad reads (0x4c0).
    pub pad_pressed: u32,
    /// The main loop's frame count ([23cbbf0], +1 each frame of 820ae0), for the effects' frame reads (their
    /// context's +0xbf0).
    pub loop_count: u32,
    /// The effects' 2D draws this frame (their frame-final callbacks'), for the battle screen's draw.
    pub effect_ui: Vec<crate::ui2d::UiCommand>,
    /// The battle script's scenes (menu file 2: the overdrive windows'), as they play.
    pub scenes: Option<crate::menu_seq::Player>,
    /// The battle menu's draw of the scenes of layers 0 and 1 (TOSeqDraw from 89b360) this frame.
    pub scene_ui: [Vec<crate::ui2d::UiCommand>; 2],
    /// The records' effect programs (+0xf8c), the effect files asked for (slot, magic file; loaded at the
    /// loader's next tick), and the program calls the battle made for the host to run with the engine.
    pub programs: Vec<Option<Box<crate::ppp::driver::Effect>>>,
    /// The event effect's program (DAT 1133360) and its id (DAT 113336c).
    pub event_program: Option<Box<crate::ppp::driver::Effect>>,
    pub event_effect_id: u32,
    pub effect_loads: Vec<(u8, u32)>,
    /// The magic files (0..0x400, 787a70's range) the game does not have (magic_0000): their loads fail.
    pub missing_magic: Vec<u16>,
    pub program_calls: Vec<effects::ProgramCall>,
    /// The slot whose program the host holds while it runs (it still counts as the record's).
    pub program_out: Option<usize>,
    /// DAT a8f0 / c9d7 (787740): the effect handle the battle waits on, and whether it waits.
    pub waited_effect: u32,
    pub effect_wait: bool,
    /// What natives need to make requests (set once the machine is made).
    pub request_tables: Option<scripts::RequestTables>,
    /// The field calls the battle's scripts made (the stage's map), done by the field after the scripts.
    pub field_calls: Vec<FieldCall>,
    pub sounds: sounds::Sounds,
    /// The sound events the bodies' motions reached this frame.
    pub motion_sounds: Vec<(usize, u16)>,
    /// The ET machine calls the battle made (its status table, bind effects), done before the ET's frame.
    pub et_calls: Vec<crate::et::status::EtCall>,
    /// DAT 12fbbbb: the effect pause an overdrive's window sets (the characters' animation holds, Ch_Anim).
    pub effect_pause: bool,
    /// The slots Zanmato is cutting (1133398).
    pub cut: Vec<u8>,
    /// The picture darkened at its top and foot under the windows (DAT c59f38: to 0x80; not above 0: not at all).
    pub menu_dim: i32,
    /// The summons' effect variant as the field left it (DAT 1330830, native c05d).
    pub summon_variant: i8,
    /// The remaster's id of the map the battle is on.
    pub map_id: u32,
    /// The remaster's own order in the Chocobo Eater's battle (its label, its map): a body told to go hides only
    /// when the camera next cuts. A 7018 on stat 0x54 or 0xed stands for the next body to go; the camera of the
    /// magic before the cut; the bodies waiting.
    pub late_hide: LateHide,
}

/// See [`Battle::late_hide`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LateHide {
    pub asked: bool,
    pub before_cut: bool,
    pub bodies: Vec<usize>,
}

impl Battle {
    /// The battle's label (MsDamageCheckDeath, 7024): the area id << 16 | the formation.
    pub fn label(&self) -> u32 {
        u32::from(self.area_id) << 16 | u32::from(self.encounter.battle.formation_id)
    }

    /// The battle and map [`Battle::late_hide`] is for.
    pub fn hides_late(&self) -> bool {
        self.label() == 0xd4_0000 && self.map_id == 0x200f
    }

    /// The formation chunk's flag the record set-up reads.
    pub fn special(&self) -> bool {
        self.file.chunk(battle_chunk::FORMATION).get(formation::SPECIAL).is_some_and(|&b| b != 0)
    }

    /// A monster's file (by the record's [`records::MONSTER_FILE`]).
    /// A byte of the formation chunk (DAT a9c0; 0 past it).
    pub fn formation_byte(&self, i: usize) -> u8 {
        self.file.chunk(battle_chunk::FORMATION).get(i).copied().unwrap_or(0)
    }

    /// 7986a0: system_01's motion entries run too (the formation's first byte, outside a special formation).
    pub fn system_motions(&self) -> bool {
        self.formation_byte(0) != 0 && !self.special()
    }

    pub fn monster_file(&self, slot: usize) -> Option<&ChunkFile> {
        use records::Fields;
        let index = self.records.get(slot).u32_at(records::MONSTER_FILE) as usize;
        index.checked_sub(1).and_then(|i| self.monster_files.get(i))
    }
}
