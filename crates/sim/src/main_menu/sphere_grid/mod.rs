//! The Sphere Grid (main menu module 0x13, c5b…: update 8e26d0, draw 8e2720, open 8e27d0 → a54760, sleep 8e2790).
//! Traced in re/spec/sphere-grid.md.
//!
//! The grid's state ([2305834]) and its twelve windows ([1a86108]). Its first frame after the menu's reads sets
//! it up (RefreshAbmapItem a54b40); then each frame is eiAbmCalc (a53570): its own pad, the camera's turn and
//! zoom, then the mode (+0x115a8) while no window has the pad, else the window's list; then each window's step.
//! The modes: the free cursor (a45010), choosing where to move (a44ef0) or which node to activate (a452d0), and
//! the animations between them (the cursor gliding, a character walking, a node activating or changing, a
//! teleport).

pub mod calc;
pub mod effects;
pub mod hd;
pub mod labels;
pub mod layout;
pub mod pad;
pub mod rules;
pub mod side;
pub mod ui;
pub mod windows;

use aerugo_formats::KernelTable;
use aerugo_vfs::Vfs;

use self::layout::{Layout, NONE};
use self::pad::GridPad;
use self::rules::{Kernel, byte, panel, rec};
use self::windows::{EntryDraw, EntryHelp, Rect, Window};
use super::PartyList;

/// The files of /ffx_ps2/ffx/eiichi_abmap_data/ the grid reads (eiAbmDataInit a53de0, names at c85ef0; the file
/// system lowercases them).
pub const FILES: [&str; 0x46] = [
    "par/dna.pdt",
    "omd/light1.omd",
    "omd/cursor.omd",
    "omd/sph_hg.omd",
    "omd/sph_lg.omd",
    "omd/sph_getg.omd",
    "anm/maho00.an2",
    "anm/maho01.an2",
    "anm/maho02.an2",
    "anm/maho03.an2",
    "anm/maho04.an2",
    "anm/maho05.an2",
    "anm/maho06.an2",
    "anm/maho07.an2",
    "anm/back00.an2",
    "anm/tex_1.an2",
    "anm/hikari.an2",
    "anm/win_00.an2",
    "anm/win_01.an2",
    "anm/win_02.an2",
    "anm/win_03.an2",
    "anm/win_04.an2",
    "anm/win_05.an2",
    "anm/win_06.an2",
    "anm/win_07.an2",
    "anm/win_kaol.an2",
    "anm/win_kaor.an2",
    "anm/idou_l.an2",
    "anm/idou_m.an2",
    "anm/idou_s.an2",
    "anm/sphe000.an2",
    "anm/sphe001.an2",
    "anm/sphe002.an2",
    "anm/sphe003.an2",
    "anm/sphe004.an2",
    "anm/sphe005.an2",
    "anm/sphe006.an2",
    "anm/sphe007.an2",
    "anm/sphe008.an2",
    "anm/sphe009.an2",
    "anm/sphe010.an2",
    "anm/sphe011.an2",
    "anm/sphe012.an2",
    "anm/sphe013.an2",
    "anm/sphe014.an2",
    "anm/sphe015.an2",
    "anm/sphe016.an2",
    "anm/sphe017.an2",
    "anm/sphe018.an2",
    "anm/ussphe000.an2",
    "anm/ussphe001.an2",
    "anm/ussphe002.an2",
    "anm/ussphe003.an2",
    "anm/ussphe004.an2",
    "anm/ussphe005.an2",
    "anm/ussphe006.an2",
    "anm/ussphe007.an2",
    "anm/ussphe008.an2",
    "anm/ussphe009.an2",
    "anm/ussphe010.an2",
    "anm/ussphe011.an2",
    "anm/ussphe012.an2",
    "anm/ussphe013.an2",
    "anm/ussphe014.an2",
    "anm/ussphe015.an2",
    "anm/ussphe016.an2",
    "anm/ussphe017.an2",
    "anm/ussphe018.an2",
    "omd/grade00.omd",
    "omd/grade01.omd",
];

/// The first of the nodes' pictures among [`FILES`] (sphe000), of their pictures not activated (ussphe000), and
/// the small move mark (idou_s; idou_m and idou_l before it).
const PICTURES: usize = 30;
const USED_PICTURES: usize = 49;
const MARKS: usize = 29;

/// The cluster kinds' textures in the texture pack (DAT c86008).
const CLUSTER_TEXTURES: [u8; 8] = [0x10, 0x11, 0, 0x12, 0x13, 0x14, 1, 0x15];

/// The sounds the grid plays.
mod sound {
    pub const MOVE: u32 = 1;
    pub const BACK: u32 = 4;
    pub const ACTIVATE: u32 = 0x50;
    pub const CHOOSE_MOVE: u32 = 0x51;
    pub const MOVED: u32 = 0x52;
    pub const FILLED: u32 = 0x6d;
    pub const UNLOCKED: u32 = 0x6e;
    pub const TELEPORT: u32 = 0x70;
}

/// The grid's files.
#[derive(Debug, Clone, Default)]
pub struct Data {
    /// The layouts (set 0x25 files 9–11: abmap/dat01–03).
    pub layouts: [Option<Vec<u8>>; 3],
    /// The texture packs (set 0x25 file 8 / 0x14: abmap/dat00 / dat12).
    pub packs: [Option<Vec<u8>>; 2],
    /// [`FILES`].
    pub files: Vec<Option<Vec<u8>>>,
    /// The kernel's sphere.bin and panel.bin (eiAbmSetLang a54ab0).
    pub sphere: Option<KernelTable>,
    pub panel: Option<KernelTable>,
    /// The menu font (menu/base.ftc), for the names' widths.
    pub font: Option<aerugo_formats::ftc::Ftc>,
    /// The language type (graphicGetCurrentLanguageType's +4).
    pub language_type: u32,
    /// The pictures DrawProfileMenu has fixed (into the files as loaded, which stay for the run).
    pub fixed: std::sync::Arc<[std::sync::atomic::AtomicBool]>,
}

impl Data {
    pub fn load(vfs: &Vfs, lang: aerugo_vfs::Language) -> Data {
        let read = |p: &str| {
            let d = vfs.read(p).ok();
            if d.is_none() {
                log::error!("GAP: the sphere grid's {p} did not read");
            }
            d
        };
        let abmap = |n: u32| read(&format!("ffx_ps2/ffx/master/jppc/menu/abmap/dat{n:02}.dat"));
        let kernel = |name: &str| {
            let path = format!("ffx_ps2/ffx/master/jppc/battle/kernel/{name}.bin");
            let t = vfs.read_localized(&path, lang).ok().and_then(|d| KernelTable::parse(d).ok());
            if t.is_none() {
                log::error!("GAP: the sphere grid's {path} did not read");
            }
            t
        };
        Data {
            layouts: [abmap(1), abmap(2), abmap(3)],
            packs: [abmap(0), abmap(12)],
            files: FILES.iter().map(|f| read(&format!("ffx_ps2/ffx/eiichi_abmap_data/{f}"))).collect(),
            sphere: kernel("sphere"),
            panel: kernel("panel"),
            language_type: crate::field::language_type(lang).unwrap_or(0),
            font: {
                let code = lang.master_code();
                let f = [
                    format!("ffx_ps2/ffx/master/{code}pc/menu/base.ftc"),
                    format!("ffx_ps2/ffx/master/new_{code}pc/menu/base.ftc"),
                ]
                .iter()
                .find_map(|p| vfs.read(p).ok().and_then(|d| aerugo_formats::ftc::Ftc::parse(&d).ok()));
                if f.is_none() {
                    log::error!("GAP: the sphere grid's font (menu/base.ftc) did not read");
                }
                f
            },
            fixed: FILES.iter().map(|_| std::sync::atomic::AtomicBool::new(false)).collect(),
        }
    }

    /// File `i`'s an2 picture (as fixed, if it was).
    pub fn picture(&self, i: usize) -> Option<hd::Picture> {
        let p = self.file_data(i).and_then(hd::Picture::read)?;
        let fixed = self.fixed.get(i).is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed));
        Some(if fixed { p.fixed() } else { p })
    }

    /// File `i`'s picture fixed from now on.
    pub fn fix(&self, i: usize) {
        if let Some(f) = self.fixed.get(i) {
            f.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A file's data (its +0x10, a 16-bit word, is where the data starts).
    pub fn file_data(&self, i: usize) -> Option<&[u8]> {
        let f = self.files.get(i)?.as_deref()?;
        let at = f.get(0x10..0x12).map(|b| i16::from_le_bytes([b[0], b[1]]) as usize)?;
        f.get(at..)
    }

    /// 7e3810(pack, 2, n): a texture's record (32 bytes) in a pack, if it has data (+0x10).
    pub fn texture(pack: &[u8], n: u8) -> Option<&[u8]> {
        let table = pack.get(8..12).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)?;
        let r = pack.get(table + usize::from(n) * 32..table + usize::from(n) * 32 + 32)?;
        (r[0x10..0x14] != [0; 4]).then_some(r)
    }
}

/// The modes (+0x115a8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// a45010: the free cursor.
    Free,
    /// a44ef0: choosing where to move.
    ChooseMove,
    /// a452d0: choosing the node to activate.
    ChooseNode,
    /// a48280: waiting for the activation's effect.
    Activating,
    /// a47d50: a node changing its panel.
    PanelChange,
    /// a47f00: a teleport.
    Teleport,
    /// a59990: a character walking to the node chosen.
    Walk,
    /// a59e80: the cursor gliding to a node.
    Glide,
    /// a5a020: the cursor gliding, then the command window.
    GlideToMenu,
    /// a48230: the move's question.
    AskMove,
}

/// What draws over the grid while no window has the pad (+0x115ac).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// a45440 / a454a0 / a45500: the message, else the cursor node's help.
    NodeHelp,
    /// a51700: the message and the effect.
    Message,
    /// a4c430: the message and the effect at a teleport's start and end.
    TeleportMessage,
}

/// Who hears the choice of the window that has the pad (+0x2704).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// a56330: Use / Move.
    Command,
    /// a560d0: the sphere.
    Sphere,
    /// a56160: move here?
    Move,
    /// endMenuEndQues_2 (a56060): leave the grid?
    Leave,
}

/// A character's token on the grid (+0x11088, 0x50 bytes).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Token {
    pub pos: [f32; 4],
    /// +0x3c: the ring's radius (0: not on the grid).
    pub radius: f32,
    /// +0x40.
    pub size: f32,
    /// +0x44.
    pub node: u16,
    /// +0x4e: the name's corner (a5a4b0; 0–3 the sides, 4 on further out).
    pub corner: u8,
    /// +0x30 the name's width (8b70c0), +0x32 its height (16), +0x34 / +0x36 the tag's half height and height on
    /// the screen, +0x38 the tag's ends (18).
    pub name_w: i16,
    pub name_h: i16,
    pub box_half: i16,
    pub box_h: i16,
    pub ends: i16,
    /// +0x10 the tag's anchor (a58080).
    pub anchor: [f32; 4],
    /// +0x46 / +0x48 the tag's offset from the token (1/16 units), +0x4a, +0x4c the name's drop.
    pub off: [i16; 2],
    pub off_4a: i16,
    pub text_dy: i16,
}

/// The message line (+0x11654…): the head, two lines (or a name and a line), a value, its kind, its frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub head: Vec<u8>,
    pub first: Vec<u8>,
    pub second: Vec<u8>,
    pub value: u32,
    /// 0 a raise (a value), 1 a command learned, 2 a change.
    pub kind: u8,
    pub frames: i16,
}

/// The animation under way (+0x11620…).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Anim {
    pub t: f32,
    pub speed: f32,
    pub radius_from: f32,
    pub radius_to: f32,
    /// +0x11630 the walk's start, +0x11632 where it is, +0x11634 the target, +0x11636 the link's anchor.
    pub start: u16,
    pub at: u16,
    pub target: u16,
    pub anchor: u16,
    /// +0x11638.
    pub chr: u8,
    pub from: [f32; 4],
    /// +0x1164c the panel coming (a change) or the teleport's phase; +0x1164d its frames; +0x1164e the node;
    /// +0x11650 the change's frames.
    pub phase: u16,
    pub phase_frames: u8,
    pub node: u16,
    pub frames: u8,
}

/// What the grid asks of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridAsk {
    Play(u32),
    /// The characters' stats again (a54860 → 786900).
    Recompute,
    /// 8e27e0: the grid is left (sound 1; the module ends, the top menu wakes).
    End,
}

/// The tables the grid reads.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub data: &'a Data,
    pub battle: &'a crate::battle::BattleTables,
    pub menu: &'a super::tables::MenuTables,
}

impl<'a> Tables<'a> {
    fn kernel(&self) -> Option<Kernel<'a>> {
        Some(Kernel {
            panel: self.data.panel.as_ref()?,
            sphere: self.data.sphere.as_ref()?,
            items: &self.battle.items,
        })
    }
}

impl std::fmt::Debug for Tables<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("sphere_grid::Tables")
    }
}

/// The save's grid (MsGetSaveAbilityMap: +0x21ec): two bytes a node, the links' travellers at +0xa00, the
/// characters' nodes at +0xf00, the turn and zoom at +0xf18 / +0xf19.
const SAVE_GRID: usize = 0x21ec;

/// A character record's sphere levels (+0x3b) and the levels used (+0x3c).
pub(super) fn levels(save: &[u8], chr: u8) -> u8 {
    super::u8_at(save, super::record_at(chr) + 0x3b)
}

#[derive(Debug, Clone, PartialEq)]
pub struct SphereGrid {
    /// The module's state (+0x1c): 0 waiting for the menu's reads, 1 the grid.
    pub state: u8,
    pub layout: Layout,
    /// The grid's type (settings >> 14 & 3) and the texture set (+0x116a4: 2 the Expert's dat12, 0 dat00).
    pub grid_type: u8,
    pub texture_set: u8,
    /// +0x115?? the narrow layout (language types 0, 9–11).
    pub narrow: bool,
    /// +0xf808: the clusters' sizes by kind; +0xf834: the panels' picture sizes.
    pub cluster_sizes: [(i16, i16); 8],
    pub panel_sizes: Vec<(i16, i16)>,
    /// panel.bin's +0x16 per panel: which sphe / ussphe picture.
    pub panel_pictures: Vec<u8>,
    /// +0xf838 the panels' dot scale (width · 7.8125e-5), +0xf83c their dot rings.
    pub panel_rings: Vec<Option<[[i16; 2]; 7]>>,
    pub tokens: [Token; 8],
    /// +0x112b8 the cursor, +0x112f4 its ring's radius, +0x112fc its node.
    pub cursor: [f32; 4],
    pub cursor_radius: f32,
    pub cursor_node: u16,
    /// +0x11308 where the camera heads, +0x11318 where it is.
    pub camera_target: [f32; 4],
    pub camera: [f32; 4],
    /// +0x11340 the turn (0x1000 a full turn), +0x11350 the zoom.
    pub turn: i32,
    pub zoom: f32,
    pub mode: Mode,
    pub overlay: Option<Overlay>,
    /// +0x115b0 / +0x115b4: the mode and overlay to come back to (none: none waiting; an overlay of none is
    /// the same as none, as in the game).
    pub next_mode: Option<Mode>,
    pub next_overlay: Option<Overlay>,
    /// +0x115b8 the opening's frames, +0x115b9 the words' alpha, +0x115ba the first frame, +0x115bb the first
    /// draw.
    pub opening: u8,
    pub alpha: u8,
    pub first_frame: bool,
    pub first_draw: bool,
    /// +0x115bc the character, +0x115bd the one before, +0x115be which way it changed.
    pub chr: u8,
    pub prev_chr: u8,
    pub chr_turn: u8,
    /// +0x115c0 the windows on the other side, +0x115c1 their slide's frame, +0x115c2 sliding.
    pub side: bool,
    pub side_frame: u8,
    pub side_sliding: bool,
    /// +0x115c3 a choice under way (1; 0 just ended, the marks to clear; 2 none), +0x115c4 the title in, +0x115c5 the pulse, +0x115c6 the brightness.
    pub choosing: u8,
    pub title_in: bool,
    pub pulse: u8,
    pub brightness: u8,
    /// +0x115c7 the names to lay out again.
    pub relayout: bool,
    /// +0x115c8 the page Triangle shows (0 the title … 5).
    pub page: u8,
    /// +0x115c9 the characters joined.
    pub joined: u8,
    /// +0x115ca the d-pad's frames alone, +0x115cd the free cursor (the stick).
    pub hold: u8,
    pub free: bool,
    /// +0x115cb / +0x115cc the turn's and the zoom's step (0–2); +0x115ce / +0x115d0 their frames left; from and
    /// to.
    pub turn_step: u8,
    pub zoom_step: u8,
    pub turn_frames: i16,
    pub zoom_frames: i16,
    pub turn_from: f32,
    pub turn_to: f32,
    pub zoom_from: f32,
    pub zoom_to: f32,
    /// +0x115e4 the stick's speed.
    pub speed: f32,
    /// +0x115e8 / +0x115f4 the opening's fades.
    pub fade: f32,
    pub fade_words: f32,
    /// +0x115fc the clusters' bounds, +0x1160c the cursor's.
    pub bounds: [f32; 4],
    pub cursor_bounds: [f32; 4],
    /// +0x1161c the moves the move takes (sphere levels).
    pub moves: i32,
    pub anim: Anim,
    pub message: Message,
    pub pad: GridPad,
    /// +0x11698 the frames, +0x1169c, +0x116a0 (to 100).
    pub frames: u32,
    pub frames_b: i32,
    pub frames_c: i32,
    /// The characters' names (+0x2c, 8ac850) and their widths as the text measures them (8b7130).
    pub names: [Vec<u8>; 7],
    pub name_text_widths: [i32; 7],
    /// The tags' names this frame (a4b790's text) and the other texts (the side panel's …).
    pub labels: Vec<labels::LabelText>,
    pub texts: Vec<side::GridText>,
    /// +0x115bf the portraits' slide frame; the character's sphere levels (7853e0) and whether Rikku's slot shows
    /// the second face (the save's +0xd1), as the last update read them.
    pub face_frame: u8,
    pub chr_levels: u8,
    pub second_face: bool,
    /// +0x116b4 the window cursor's sway, +0x116b8 its swing's step.
    pub cursor_sway: f32,
    pub cursor_swing: i32,
    /// +0x11520 the grid's four lights (place, strength; a5b030 lights only the first, over the character's token),
    /// +0x11560 their colours, +0x115a0 the glow's reach, +0x115a4 the pulse's sine (a47440).
    pub lights: [[f32; 4]; 4],
    pub light_colours: [[f32; 4]; 4],
    pub glow_reach: f32,
    pub pulse_sine: f32,
    /// The dots drawn (kind 7's count, 6390d0(2) / (3) by the far view).
    pub dots_shown: bool,
    /// +0x115f8: the link the walk has just travelled.
    pub travelled_link: Option<usize>,
    /// +0x116a8 the node just changed (−1 a character changed, −2 none), +0x116ac changed, +0x116b0 the far
    /// view (2 near, −2 far).
    pub changed_node: i32,
    pub links_dirty: u8,
    pub far: i32,
    /// The effect slot ([1a86060]: dna.pdt bound, its part, [1a8607e] running), made with the first effect.
    pub effects: Option<Box<effects::GridEffects>>,
    pub windows: Vec<Window>,
    /// The remaster's buffers ([ccc838]) and the lattice the ground is built on (+0x116c0) with its cells
    /// (+0x12e60).
    pub hd: hd::Buffers,
    /// The links' lines (the buffer at +0x11668, a5a800).
    pub lines: Vec<Vec<hd::LinePoint>>,
    pub lattice: Vec<[i32; 2]>,
    pub cells: Vec<bool>,
    /// +0x2700 the window that has the pad, +0x2704 who hears it.
    pub current: Option<usize>,
    pub answer: Answer,
}

impl SphereGrid {
    /// 8e27d0 (a54760): opened; the grid itself is set up once the menu's reads are done.
    pub fn open() -> SphereGrid {
        SphereGrid {
            state: 0,
            layout: Layout { clusters: Vec::new(), nodes: Vec::new(), links: Vec::new() },
            grid_type: 0,
            texture_set: 0,
            narrow: false,
            cluster_sizes: [(0, 0); 8],
            panel_sizes: Vec::new(),
            panel_pictures: Vec::new(),
            panel_rings: Vec::new(),
            tokens: [Token::default(); 8],
            cursor: [0.0; 4],
            cursor_radius: 0.0,
            cursor_node: 0,
            camera_target: [0.0; 4],
            camera: [0.0; 4],
            turn: 0,
            zoom: 1.0,
            mode: Mode::Free,
            overlay: Some(Overlay::NodeHelp),
            next_mode: None,
            next_overlay: None,
            opening: 0,
            alpha: 0,
            first_frame: true,
            first_draw: true,
            chr: 0,
            prev_chr: 0,
            chr_turn: 0,
            side: false,
            side_frame: 0,
            side_sliding: false,
            choosing: 0,
            title_in: false,
            pulse: 0,
            brightness: 0x80,
            relayout: false,
            page: 0,
            joined: 0,
            hold: 0,
            free: false,
            turn_step: 0,
            zoom_step: 0,
            turn_frames: 0,
            zoom_frames: 0,
            turn_from: 0.0,
            turn_to: 0.0,
            zoom_from: 0.0,
            zoom_to: 0.0,
            speed: 0.0,
            fade: 0.0,
            fade_words: 0.0,
            bounds: [0.0; 4],
            cursor_bounds: [0.0; 4],
            moves: 0,
            anim: Anim::default(),
            message: Message::default(),
            pad: GridPad::default(),
            frames: 0,
            frames_b: 0,
            frames_c: 0,
            changed_node: -2,
            links_dirty: 0,
            travelled_link: None,
            dots_shown: true,
            names: Default::default(),
            name_text_widths: [0; 7],
            labels: Vec::new(),
            texts: Vec::new(),
            face_frame: 0,
            chr_levels: 0,
            second_face: false,
            cursor_sway: 0.0,
            cursor_swing: 1,
            lights: [[0.0, 0.0, 0.0, 1.0]; 4],
            light_colours: [[0.0; 4]; 4],
            glow_reach: 0.0,
            pulse_sine: 0.0,
            far: 0,
            effects: None,
            windows: Vec::new(),
            hd: hd::Buffers::new(0, 0),
            lines: Vec::new(),
            lattice: Vec::new(),
            cells: Vec::new(),
            current: None,
            answer: Answer::Command,
        }
    }

    fn token_mut(&mut self, chr: u8) -> &mut Token {
        &mut self.tokens[usize::from(chr) & 7]
    }

    fn node_pos(&self, n: u16) -> [f32; 4] {
        self.layout
            .nodes
            .get(usize::from(n))
            .map_or([0.0, 0.0, 0.0, 1.0], |p| [f32::from(p.x), f32::from(p.y), 0.0, 1.0])
    }

    /// a56f30: a node's ring radius (its picture's half width + 3).
    fn node_radius(&self, n: u16) -> f32 {
        let p = self.layout.nodes.get(usize::from(n)).map_or(NONE, |n| n.panel);
        let w = self.panel_sizes.get(usize::from(p)).map_or(0, |s| s.0);
        f32::from(w >> 1) + 3.0
    }

    /// a5b4c0: a node's picture's half width (whole units).
    fn line_radius(&self, n: u16) -> f32 {
        let p = self.layout.nodes.get(usize::from(n)).map_or(NONE, |n| n.panel);
        let w = self.panel_sizes.get(usize::from(p)).map_or(0, |s| s.0);
        (i32::from(w) / 2) as f32
    }

    /// The characters' nodes (abmap_get_chr_point).
    fn points(&self) -> [u16; 7] {
        std::array::from_fn(|c| if self.joined & (1 << c) != 0 { self.tokens[c].node } else { NONE })
    }

    /// Set the next mode (keeping the one now to come back to), as the game does when none is waiting.
    fn then(&mut self, m: Mode) {
        if self.next_mode.is_none() {
            self.next_mode = Some(self.mode);
            self.mode = m;
        }
    }

    fn then_overlay(&mut self, o: Overlay) {
        if self.next_overlay.is_none() {
            self.next_overlay = self.overlay;
            self.overlay = Some(o);
        }
    }

    /// The mode and overlay come back (a48280 and the others' ends).
    fn back(&mut self) {
        if let Some(m) = self.next_mode.take() {
            self.mode = m;
        }
        self.overlay = self.next_overlay.take();
    }

    /// The first frame after the reads (RefreshAbmapItem a54b40).
    #[allow(clippy::too_many_arguments)]
    pub fn setup(
        &mut self,
        t: Tables,
        save: &[u8],
        party: &PartyList,
        narrow: bool,
        texts: &dyn Fn(u8, u32) -> Vec<u8>,
        command_name: &dyn Fn(u32) -> Vec<u8>,
    ) {
        let settings = super::u32_at(save, super::save::SETTINGS);
        self.narrow = narrow;
        self.grid_type = (settings >> 14 & 3) as u8;
        // a572e0: the state cleared, the modes, the character.
        let mut g = SphereGrid::open();
        g.state = self.state;
        *self = g;
        self.narrow = narrow;
        self.grid_type = (settings >> 14 & 3) as u8;
        self.chr = party.at(party.current as i32);
        self.zoom = 1.0;
        // a57620: the texture pack and the clusters' and panels' sizes.
        self.texture_set = if settings & 0xc000 == 0x8000 { 2 } else { 0 };
        let pack = t.data.packs[usize::from(self.texture_set == 2)].as_deref();
        for (i, &n) in CLUSTER_TEXTURES.iter().enumerate() {
            match pack.and_then(|p| Data::texture(p, n)) {
                Some(r) => {
                    let s = |at: usize| i16::from_le_bytes([r[at], r[at + 1]]);
                    self.cluster_sizes[i] = (s(0xc), s(0xe));
                }
                None => log::error!("GAP: the sphere grid's texture {n:#x} (cluster kind {i}) is missing"),
            }
        }
        if let Some(k) = t.kernel() {
            self.panel_pictures = (0..0x82u32).map(|id| byte(rec(k.panel, id), panel::PICTURE)).collect();
            self.panel_sizes = self
                .panel_pictures
                .iter()
                .map(|&pic| t.data.picture(PICTURES + usize::from(pic)).map_or((0x10, 0x10), |p| p.size()))
                .collect();
            self.panel_rings = (0..0x82u32)
                .map(|id| {
                    hd::ring(self.panel_sizes[id as usize].0, rules::word(rec(k.panel, id), panel::RAISES))
                })
                .collect();
        }
        // a45570: the layout.
        let layout = t.data.layouts.get(usize::from(self.grid_type.min(2))).and_then(|d| d.as_deref());
        match layout.and_then(Layout::parse) {
            Some(l) => self.layout = l,
            None => log::error!("GAP: the sphere grid's layout (type {}) did not parse", self.grid_type),
        }
        self.bounds = self.layout.bounds(&self.cluster_sizes);
        self.cursor_bounds = self.bounds;
        // The characters joined and their tokens (a57f80).
        for c in 0..7u8 {
            if super::has_joined(save, c) {
                self.joined |= 1 << c;
                let tk = self.token_mut(c);
                tk.node = 0;
                tk.size = 2.0;
                tk.radius = 1.0;
                // a57f80: the name, its width (8b70c0, 32 at least) and height.
                let name = super::character_name(save, c);
                let (w, tw) = match t.data.font.as_ref() {
                    Some(font) => (
                        labels::name_width(&name, font),
                        crate::msgwin::measure(
                            &name,
                            font,
                            &crate::msgwin::Metrics::new(1920, 1080),
                            crate::msgwin::TextKind::from_flags(0),
                            0,
                            None,
                        )
                        .0,
                    ),
                    None => (0, 0),
                };
                let tk = self.token_mut(c);
                tk.name_w = w.max(32);
                tk.name_h = 0x10;
                self.names[usize::from(c)] = name;
                self.name_text_widths[usize::from(c)] = tw;
            }
        }
        self.read_save(save);
        for c in 0..8u8 {
            if self.tokens[usize::from(c)].radius > 0.0 {
                let n = self.tokens[usize::from(c)].node;
                let (pos, r) = (self.node_pos(n), self.node_radius(n));
                let tk = self.token_mut(c);
                tk.pos = pos;
                tk.radius = r;
            }
        }
        self.relayout = true;
        self.cursor_node = self.tokens[usize::from(self.chr) & 7].node;
        self.cursor = self.node_pos(self.cursor_node);
        self.cursor_radius = self.node_radius(self.cursor_node);
        self.camera_target = self.cursor;
        self.lines = hd::lines(&self.layout, &|n| self.line_radius(n));
        self.set_light();
        self.setup_windows(save, t, texts, command_name);
    }

    /// eiAbmIsRun: eiAbmCalc has run (it sets [1a85f70] each frame; the open clears it).
    pub fn running(&self) -> bool {
        self.state == 1
    }

    /// 8e26d0: a frame of the module: once the menu's reads are done the grid is set up (and runs the same
    /// frame); then eiAbmCalc.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        f: &mut calc::Frame,
        input: calc::Input,
        reads_done: bool,
        narrow: bool,
        texts: &dyn Fn(u8, u32) -> Vec<u8>,
        command_name: &dyn Fn(u32) -> Vec<u8>,
    ) {
        if self.state == 0 {
            if !reads_done {
                return;
            }
            let t = f.t;
            self.setup(t, f.save, f.party, narrow, texts, command_name);
            self.state = 1;
        }
        self.calc(f, input);
    }

    /// a49590: the save's grid into the nodes, the links and the tokens; the turn and zoom.
    fn read_save(&mut self, save: &[u8]) {
        let b = |at: usize| super::u8_at(save, SAVE_GRID + at);
        for (i, n) in self.layout.nodes.iter_mut().enumerate() {
            if n.panel != NONE {
                n.panel = if b(i * 2) == 0xff { NONE } else { u16::from(b(i * 2)) };
                n.activated = b(i * 2 + 1);
            }
        }
        for (i, l) in self.layout.links.iter_mut().enumerate() {
            l.travelled = b(0xa00 + i);
        }
        for c in 0..7 {
            self.tokens[c].node = super::u16_at(save, SAVE_GRID + 0xf00 + c * 2);
        }
        self.turn_step = b(0xf18);
        self.zoom_step = b(0xf19);
        self.turn = i32::from(self.zoom_step);
        self.zoom = zoom_of(self.zoom_step);
        self.far = if self.zoom > 0.375 { 2 } else { -2 };
    }

    /// a5bb70: the grid into the save.
    fn write_save(&self, save: &mut [u8]) {
        let mut put = |at: usize, v: u8| {
            if let Some(x) = save.get_mut(SAVE_GRID + at) {
                *x = v;
            }
        };
        for (i, n) in self.layout.nodes.iter().enumerate() {
            put(i * 2, n.panel as u8);
            put(i * 2 + 1, n.activated);
        }
        for (i, l) in self.layout.links.iter().enumerate() {
            put(0xa00 + i, l.travelled);
        }
        for c in 0..7 {
            let v = self.tokens[c].node.to_le_bytes();
            put(0xf00 + c * 2, v[0]);
            put(0xf01 + c * 2, v[1]);
        }
        put(0xf18, self.turn_step);
        put(0xf19, self.zoom_step);
    }

    /// The windows as the setup leaves them (a54b40's second half).
    fn setup_windows(
        &mut self,
        save: &[u8],
        t: Tables,
        texts: &dyn Fn(u8, u32) -> Vec<u8>,
        command_name: &dyn Fn(u32) -> Vec<u8>,
    ) {
        let narrow = self.narrow;
        let n = |wide: i16, narrow_v: i16| if narrow { narrow_v } else { wide };
        let mut w: Vec<Window> = Vec::with_capacity(12);
        // 0: unused by the screen.
        let mut w0 = Window::new(Rect::new(0x30, 0x23, 0x1a0, 0x14), 0x1a, 1, 0xf, 1, EntryDraw::Text);
        w0.shown = true;
        w0.help = Some(EntryHelp::MenuText);
        w.push(w0);
        // 1: the stats.
        let mut w1 = Window::new(
            Rect::new(n(0x88, 0xa0), 0x114, n(0xf0, 0xc0), 0x64),
            n(0xf, 0xc),
            5,
            0x20,
            2,
            EntryDraw::Stat,
        );
        for (i, id) in [0u32, 1, 7, 0xb, 8, 0xc, 9, 0xd, 0xa, 0xe].into_iter().enumerate() {
            w1.add(texts(0xb, id), i as u32);
        }
        w.push(w1);
        // 2–5: the abilities' lists (status lists 0x41, 0x40, 0x45, 0x44).
        let list = |wide: (Rect, i16, i16, u8), narrow_v: (Rect, i16, i16, u8), list: u8| {
            let (rect, cells, rows, columns) = if narrow { narrow_v } else { wide };
            let mut win = Window::new(rect, cells, rows, 0x20, columns, EntryDraw::Command);
            for cmd in commands_of(&t.menu.status_lists, list) {
                win.add(command_name(cmd), cmd.wrapping_sub(0x3000));
            }
            win
        };
        let narrow_rect = Rect::new(0x60, 0x100, 0x140, 0x78);
        let wide_rect = Rect::new(0x48, 0xd8, 0x170, 0xa0);
        let w2 = list((wide_rect, 0x17, 8, 3), (narrow_rect, 0x14, 6, 4), 0x41);
        let w3 = list((wide_rect, 0x17, 8, 3), (Rect::new(0x5f, 0xd8, 0x140, 0xa0), 0x14, 8, 3), 0x40);
        let w4 = list((Rect::new(0x40, 0x100, 0x180, 0x78), 0x18, 6, 4), (narrow_rect, 0x14, 6, 4), 0x45);
        let w5 = list(
            (Rect::new(0x40, 0x114, 0x180, 0x64), 0x18, 5, 4),
            (Rect::new(0x60, 0x114, 0x140, 0x64), 0x14, 5, 4),
            0x44,
        );
        w.push(w2);
        w.push(w3);
        w.push(w4);
        w.push(w5);
        // 6: the title.
        let mut w6 =
            Window::new(Rect::new(0x30, 0x164, n(0xb0, 0x80), 0x14), n(0xb, 8), 1, 0x14, 1, EntryDraw::Title);
        w6.add(texts(9, 0x23), 0x23);
        w.push(w6);
        // 7: Move / Use.
        let mut w7 = Window::new(
            Rect::new(0x30, 0xcd, 0x50, 0x28),
            5,
            2,
            if narrow { 0x12 } else { 0xa },
            1,
            EntryDraw::Text,
        );
        w7.add(texts(9, 0x1f), 0x1f);
        w7.add(texts(9, 0x1e), 0x1e);
        w7.help = Some(EntryHelp::MenuText);
        w.push(w7);
        // 8: the spheres held.
        let mut w8 =
            Window::new(Rect::new(0x30, 0xcd, n(0xb0, 0x90), 0x50), n(0xb, 9), 4, 8, 1, EntryDraw::Sphere);
        w8.help = Some(EntryHelp::Sphere);
        w.push(w8);
        // 9: move here?; 10: leave?; 11: yes / no.
        let mut w9 =
            Window::new(Rect::new(0x30, 0xcd, n(0x90, 0x60), 0x14), n(9, 6), 1, 0xa, 1, EntryDraw::Line);
        w9.add(texts(9, 0x2b), 0x2b);
        w.push(w9);
        let mut w10 =
            Window::new(Rect::new(0x30, 0xcd, n(0x90, 0x70), 0x14), n(9, 7), 1, 0xa, 1, EntryDraw::Line);
        w10.add(texts(9, 0x2e), 0x2e);
        w.push(w10);
        let mut w11 = Window::new(Rect::new(0x30, 0xf5, 0x50, 0x28), 5, 2, 0xf, 1, EntryDraw::Text);
        w11.add(texts(9, 0x2c), 0x2c);
        w11.add(texts(9, 0x2d), 0x2d);
        w.push(w11);
        self.windows = w;
        self.spheres_list(save, &t.battle.items);
    }

    /// a45fd0(8, 3): the spheres held into window 8 (TkMenuItemRefresh(6): the item slots in order, those held
    /// whose record names a sphere).
    fn spheres_list(&mut self, save: &[u8], items: &KernelTable) {
        let w = &mut self.windows[8];
        w.entries.clear();
        for i in 0..crate::items::ITEM_SLOTS {
            let id = super::u16_at(save, crate::items::offset::ITEM_IDS + i * 2);
            let count = super::u8_at(save, crate::items::offset::ITEM_COUNTS + i);
            if count != 0 && byte(rec(items, u32::from(id)), rules::ITEM_SPHERE) != 0xff {
                w.add(Vec::new(), u32::from(id));
            }
        }
    }
}

/// What the renderer draws of the grid: the buffers and the cameras' inputs (66ca60: the turn's sine and cosine,
/// the camera's place, the zoom).
#[derive(Debug, Clone, PartialEq)]
pub struct GridView {
    pub hd: hd::Buffers,
    /// The tags' names (drawn after kind 5, the font's layer 0xd) and the other texts (after kind 6, 0xe).
    pub labels: Vec<labels::LabelText>,
    pub texts: Vec<side::GridText>,
    pub sin: f32,
    pub cos: f32,
    pub camera: [f32; 2],
    pub zoom: f32,
    /// The effect's meshes (drawn into the grid's picture after its 3D objects, through the field's camera) and
    /// how the renderer orders them.
    pub effects: Vec<crate::ppp::vfx::Mesh>,
    pub effect_sort: crate::ppp::vfx::SortMode,
}

impl SphereGrid {
    pub fn view(&self) -> Option<GridView> {
        if self.state == 0 {
            return None;
        }
        let sine = crate::traced_tables::sine();
        let t = self.turn;
        let mut hd = self.hd.clone();
        if !self.dots_shown {
            hd.kinds[7].clear();
        }
        Some(GridView {
            hd,
            labels: self.labels.clone(),
            texts: self.texts.clone(),
            sin: sine[((t >> 4) & 0xfff) as usize],
            cos: sine[(((t + 0x4000) >> 4) & 0xfff) as usize],
            camera: [self.camera[0], self.camera[1]],
            zoom: self.zoom,
            effects: self.effects.as_ref().map(|e| e.meshes.clone()).unwrap_or_default(),
            effect_sort: self.effects.as_ref().map_or_else(Default::default, |e| e.sort),
        })
    }

    /// The grid's draw (8e2720 → a54560): its first draw builds the picture (a54660), the others run the jobs
    /// (a53510, a534c0, a53450, a534b0) and move what moves (a545a0).
    pub fn draw_frame(&mut self, data: &Data, t: &ui::DrawTables, mut e: Option<&mut effects::Engine>) {
        if let Some(fx) = self.effects.as_mut() {
            fx.meshes.clear();
        }
        if self.state == 0 || self.first_frame {
            return;
        }
        if !self.first_draw {
            for k in hd::PER_FRAME {
                self.hd.clear(k);
            }
        }
        if self.first_draw {
            self.first_draw = false;
            // a47630 / a497b0 / a4ce20 / a51340 / a4b4b0 / a49f10 / a505e0 (a4b260 the black ground).
            self.lattice = hd::lattice();
            self.cells = vec![true; hd::CELLS.0 * hd::CELLS.1];
            self.hd = hd::Buffers::new(self.texture_set, data.language_type);
            hd::backdrop(&mut self.hd, (1920.0, 1080.0));
            hd::ground(&mut self.hd, &self.lattice, &self.cells);
            let pictures: Vec<Option<hd::Picture>> = (0..8).map(|k| data.picture(6 + k)).collect();
            hd::clusters(&mut self.hd, &self.layout.clusters, &pictures);
            self.draw_pictures(data);
            self.draw_links();
            hd::wave(&mut self.hd, &self.lattice, &self.cells, self.frames);
            if let Some(m) = dot_model(data) {
                for n in 0..self.layout.nodes.len() {
                    self.draw_dots(&m, n);
                }
            }
            self.draw_grade(data);
            self.draw_glows(data);
            self.draw_rings(data);
            self.draw_fade();
            self.texts = self.draw_side(data.language_type);
            self.labels = self.draw_tags();
            self.draw_ui(t, true, e.as_deref_mut());
            return;
        }
        // a53510: the node changed (−1: all of them), then the move marks.
        if self.changed_node != -2 {
            if self.changed_node < 0 {
                self.hd.clear(3);
                self.draw_pictures(data);
            } else {
                self.draw_picture(data, self.changed_node as usize);
            }
        }
        match self.choosing {
            1 => self.draw_marks(data, true),
            0 => {
                self.draw_marks(data, false);
                self.choosing = 2;
            }
            _ => {}
        }
        // a534c0: the node's dots, the far view's, the pulse.
        let model = dot_model(data);
        if self.changed_node >= 0
            && let Some(m) = &model
        {
            self.draw_dots(m, self.changed_node as usize);
        }
        match self.far {
            -2 => self.dots_shown = false,
            2 => self.dots_shown = true,
            _ => {}
        }
        if self.far > 0
            && let Some(m) = &model
        {
            self.dots_pulse(m);
        }
        // a53450: the links again when they changed.
        if self.changed_node != -1 {
            match self.links_dirty {
                1 => {
                    self.hd.clear(9);
                    self.hd.clear(0xc);
                    self.draw_links();
                    self.links_dirty = 2;
                }
                3 => self.links_dirty = 0,
                0 => {}
                d => self.links_dirty = d + 1,
            }
        }
        // a534b0: the glows and the rings, each frame anew.
        self.draw_glows(data);
        self.draw_rings(data);
        // a4ac20.
        hd::wave_frame(&mut self.hd, self.frames);
        self.draw_fade();
        self.texts = self.draw_side(data.language_type);
        self.labels = self.draw_tags();
        self.draw_ui(t, false, e);
        self.changed_node = -2;
    }

    /// Where DrawProfileMenu puts node `n`'s pictures (a5ad30(node, 1) through the fixed projection).
    fn node_place(&self, n: usize) -> hd::Place {
        let node = &self.layout.nodes[n];
        hd::Place {
            center: hd::project_menu_z(f32::from(node.x), f32::from(node.y), f32::from(node.z)),
            scale: 1.0,
        }
    }

    /// A panel's pictures (+0xf828 / +0xf82c: sphe / ussphe by panel.bin's +0x16; +0xf830 the move mark idou_s /
    /// _m / _l by the picture's width, below 24 / 32 / beyond).
    fn panel_picture(&self, data: &Data, panel: u16, activated: bool) -> Option<hd::Picture> {
        let pic = usize::from(*self.panel_pictures.get(usize::from(panel))?);
        let file = match (activated, pic) {
            (true, 0..19) => PICTURES + pic,
            (true, 19) => 14,
            (false, 0..19) => USED_PICTURES + pic,
            _ => {
                log::error!("GAP: the sphere grid's picture {pic} (panel {panel:#x}) has no file");
                return None;
            }
        };
        data.picture(file)
    }

    fn mark_picture(&self, data: &Data, panel: u16) -> Option<hd::Picture> {
        let w = self.panel_sizes.get(usize::from(panel))?.0;
        data.picture(if w < 0x18 {
            MARKS
        } else if w < 0x20 {
            MARKS - 1
        } else {
            MARKS - 2
        })
    }

    /// DrawProfileMenu into kind 3's first sub-mesh: the picture fixed first if it is the one drawn 160 wide.
    fn sheet_sprite(
        &self,
        data: &Data,
        panel: u16,
        activated: bool,
        place: hd::Place,
    ) -> Option<[hd::Vertex; 4]> {
        let mut p = self.panel_picture(data, panel, activated)?;
        if p.needs_fix() {
            let pic = usize::from(self.panel_pictures[usize::from(panel)]);
            data.fix(if activated { PICTURES + pic } else { USED_PICTURES + pic });
            p = p.fixed();
        }
        Some(hd::sprite(&p, place, if activated { PICTURE_ON } else { PICTURE_OFF }, true))
    }

    /// a51340: every node's picture into kind 3 (activated by the character: sphe, grey; else ussphe, darker) and
    /// its move mark unseen; a node off the grid two quads with nothing in them.
    fn draw_pictures(&mut self, data: &Data) {
        for n in 0..self.layout.nodes.len() {
            let node = &self.layout.nodes[n];
            if node.panel == NONE {
                self.hd.append_quad(3, 0, None);
                self.hd.append_quad(3, 1, None);
                continue;
            }
            let place = self.node_place(n);
            let on = node.activated & (1 << (self.chr & 7)) != 0;
            let panel = node.panel;
            let picture = self.sheet_sprite(data, panel, on, place);
            self.hd.append_quad(3, 0, picture);
            let mark = self.mark_picture(data, panel).map(|m| hd::sprite(&m, place, [0; 4], false));
            self.hd.append_quad(3, 1, mark);
        }
    }

    /// a51560: node `n`'s picture again (activated by anyone: sphe; else ussphe).
    fn draw_picture(&mut self, data: &Data, n: usize) {
        let Some(node) = self.layout.nodes.get(n) else { return };
        if node.panel == NONE {
            log::error!("GAP: the sphere grid redraws node {n}, which is off the grid");
            return;
        }
        let place = self.node_place(n);
        if let Some(v) = self.sheet_sprite(data, node.panel, node.activated != 0, place) {
            self.hd.set_quad(3, 0, n, v);
        }
    }

    /// a4fe40 (`pulse` false: every mark unseen) / a4ffd0 (the marks of the nodes that may be reached, in the
    /// character's colour pulsing: (sin + 1) · 24 + 128, faded in over the first 16 frames, halved).
    fn draw_marks(&mut self, data: &Data, pulse: bool) {
        let tint = if pulse {
            let sine = crate::traced_tables::sine();
            let i = ((self.frames_b.wrapping_shl(11).wrapping_sub(0x3ff1) >> 4) & 0xfff) as usize;
            let mut v = ((f64::from(sine[i]) + 1.0) * 24.0 + 128.0) as i32;
            if self.frames_c < 0x10 {
                v = v * self.frames_c / 16;
            }
            let v = (v & 0xff) as u32;
            let c = MARK_COLOURS[usize::from(self.chr).min(6)];
            Some(c.map(|b| (((u32::from(b) * v) >> 7) as u8) >> 1))
        } else {
            None
        };
        for n in 0..self.layout.nodes.len() {
            let node = &self.layout.nodes[n];
            if node.panel == NONE {
                continue;
            }
            let rgba = match tint {
                Some(t) if node.marks & 2 != 0 => t,
                _ => [0; 4],
            };
            let place = self.node_place(n);
            if let Some(m) = self.mark_picture(data, node.panel) {
                self.hd.set_quad(3, 1, n, hd::sprite(&m, place, rgba, false));
            }
        }
    }

    /// a4b4b0: every link into kinds 9 and 0xc: not travelled by the character plain, travelled in its colour
    /// (the link just walked brightening with the walk).
    fn draw_links(&mut self) {
        let chr = self.chr & 7;
        for (i, l) in self.layout.links.iter().enumerate() {
            let look = if l.travelled & (1 << chr) == 0 {
                hd::LinkLook::Plain
            } else {
                let cell = hd::LINK_CELLS[usize::from(chr).min(6)];
                let brightness = if self.travelled_link == Some(i) {
                    (f64::from(self.anim.t) * 128.0) as f32
                } else {
                    128.0
                };
                hd::LinkLook::Travelled { cell, brightness }
            };
            let Some(line) = self.lines.get(i) else { continue };
            hd::link(&mut self.hd, line, look, self.zoom);
        }
    }

    /// a505e0 (all, in order) / a50ed0: node `n`'s seven dots (kind 7, slots n · 7 + k): those the
    /// characters joined activated in their colour pulsing at depth 1, the others dim at 6; a node with no ring
    /// (or off the grid) seven unseen.
    fn draw_dots(&mut self, model: &hd::DotModel, n: usize) {
        let Some(node) = self.layout.nodes.get(n) else { return };
        let slot = n * hd::DOTS;
        let ring = if node.panel == NONE {
            None
        } else {
            self.panel_rings.get(usize::from(node.panel)).copied().flatten()
        };
        let Some(ring) = ring else {
            let unseen = hd::Dot { center: [0.0; 2], scale: 1.0, rgba: [0; 4], z: -1.0 };
            for k in 0..hd::DOTS {
                hd::dot(&mut self.hd, model, slot + k, &unseen);
            }
            return;
        };
        let mut on = self.joined & node.activated;
        let v = if on != 0 { u32::from(hd::dot_brightness(node.order, self.frames)) } else { 0 };
        for (k, r) in ring.iter().enumerate() {
            let (rgba, z) = if on & 1 != 0 { (dot_on(k, v), 1.0) } else { (hd::DOT_OFF[k], 6.0) };
            let d = hd::Dot {
                center: hd::project_menu(
                    f32::from(node.x) + f32::from(r[0]),
                    f32::from(node.y) + f32::from(r[1]),
                ),
                scale: DOT_SCALE,
                rgba,
                z,
            };
            hd::dot(&mut self.hd, model, slot + k, &d);
            on >>= 1;
        }
    }

    /// a50b50 (near view): the activated dots pulse, all in step with the first node.
    fn dots_pulse(&mut self, model: &hd::DotModel) {
        let Some(first) = self.layout.nodes.first() else { return };
        let v = u32::from(hd::dot_brightness(first.order, self.frames));
        let colours: [[u8; 4]; 7] = std::array::from_fn(|k| dot_on(k, v));
        for n in 0..self.layout.nodes.len() {
            let node = &self.layout.nodes[n];
            if node.panel == NONE {
                continue;
            }
            let Some(Some(ring)) = self.panel_rings.get(usize::from(node.panel)).copied() else { continue };
            let mut on = self.joined & node.activated;
            for (k, r) in ring.iter().enumerate() {
                if on & 1 != 0 {
                    let d = hd::Dot {
                        center: hd::project_menu(
                            f32::from(node.x) + f32::from(r[0]),
                            f32::from(node.y) + f32::from(r[1]),
                        ),
                        scale: DOT_SCALE,
                        rgba: colours[k],
                        z: 1.0,
                    };
                    hd::dot(&mut self.hd, model, n * hd::DOTS + k, &d);
                }
                on >>= 1;
            }
        }
    }
}

impl SphereGrid {
    /// a5b030: the light over the character's token (32 nearer the eye, 512 strong; the glow's reach 256) in the
    /// character's colour (DAT c86010); then a47440.
    pub(crate) fn set_light(&mut self) {
        self.glow_reach = 256.0;
        let c = usize::from(self.chr) & 7;
        let t = self.tokens[c].pos;
        self.lights[0] = [t[0], t[1], t[2] - 32.0, self.glow_reach + self.glow_reach];
        self.light_colours[0] = LIGHT_COLOURS[c.min(6)];
        self.pulse_frame();
    }

    /// The fade while the opening's fade (+0x115e8) is short of 1: a4c460(trunc((1 − fade) · 128)).
    fn draw_fade(&mut self) {
        if self.fade != 1.0 {
            let level = ((1.0 - f64::from(self.fade)) * 128.0) as i32;
            hd::fade(&mut self.hd, level, self.texture_set);
        }
    }

    /// a4c700: the grade under the grid (grade00, or grade01 for the Expert grid) into kind 8, flat at depth 7,
    /// a quarter bright.
    fn draw_grade(&mut self, data: &Data) {
        let file = if self.texture_set == 2 { 0x45 } else { 0x44 };
        let Some(d) = data.files.get(file).and_then(|f| f.as_deref()) else {
            log::error!("GAP: the sphere grid's grade model (file {file:#x}) did not read");
            return;
        };
        let draw = hd::ModelDraw {
            place: hd::Place { center: hd::project_menu(0.0, 0.0), scale: 1.0 },
            tint: [0x40; 4],
            z: 7.0,
            lit: None,
        };
        hd::model(&mut self.hd, 8, d, &draw);
    }

    /// a50290: the glow (SPH_HG, lit) round the nodes near the light (within its reach / √2; nearer than 16
    /// none), the nearer the brighter; 25 at most. Kind 4.
    fn draw_glows(&mut self, data: &Data) {
        let Some(d) = data.files.get(3).and_then(|f| f.as_deref()) else {
            log::error!("GAP: the sphere grid's glow model (sph_hg.omd) did not read");
            return;
        };
        let reach = self.glow_reach;
        let k = (65536.0 / f64::from(reach)) as f32;
        let near = (f64::from(reach * reach) * 0.5) as f32;
        let mut shown = 0;
        for n in 0..self.layout.nodes.len() {
            let node = &self.layout.nodes[n];
            if node.panel == NONE {
                continue;
            }
            let w = self.panel_sizes.get(usize::from(node.panel)).map_or(0, |s| s.0);
            let s = (f64::from(f32::from(w) * 7.8125e-5) * 1.299_999_952_316_284_2) as f32;
            let (x, y, z) = (f32::from(node.x), f32::from(node.y), f32::from(node.z));
            let l = self.lights[0];
            let (dy, dx, dz) = (l[1] - y, l[0] - x, l[2] - z);
            let d2 = (f64::from(dx) * f64::from(dx)
                + f64::from(dy) * f64::from(dy)
                + f64::from(dz) * f64::from(dz)) as f32;
            if near <= d2 {
                continue;
            }
            let dist = f64::from(d2.abs()).sqrt() as f32;
            let mut e = (dist * k) as i32;
            if e < 0x4000 {
                e = (0x5000 - e) * 4;
                if e >= 0x10000 {
                    continue;
                }
            }
            shown += 1;
            if shown > 0x19 {
                return;
            }
            let c = (((0x10000 - e) * 3) << 5 >> 16) as u8;
            let draw = hd::ModelDraw {
                place: hd::Place { center: hd::project_menu_z(x, y, z), scale: s },
                tint: [0x80, 0x80, 0x80, c >> 3],
                z: 5.0,
                lit: Some(hd::Lighting {
                    local: [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, x, y, z, 1.0],
                    lights: self.lights,
                    colours: self.light_colours,
                    strength: c.wrapping_add(c),
                }),
            };
            hd::model(&mut self.hd, 4, d, &draw);
        }
    }

    /// a4c8d0: the light's ring (LIGHT1 at the light, breathing with the pulse, in the character's colour) and
    /// each token's ring (CURSOR, its radius, pulsing; the others on the character's node left out; the eighth
    /// the cursor's).
    fn draw_rings(&mut self, data: &Data) {
        let chr = usize::from(self.chr) & 7;
        if let Some(d) = data.files.get(1).and_then(|f| f.as_deref()) {
            let s = ((f64::from(self.pulse_sine) * 3.0 + 125.0) * 0.000_781_250_011_641_532_2) as f32;
            let c = RING_COLOURS[chr];
            let draw = hd::ModelDraw {
                place: hd::Place { center: hd::project_menu(self.lights[0][0], self.lights[0][1]), scale: s },
                tint: [c[0], c[1], c[2], self.pulse / 3],
                z: 4.0,
                lit: None,
            };
            hd::model(&mut self.hd, 4, d, &draw);
        } else {
            log::error!("GAP: the sphere grid's light model (light1.omd) did not read");
        }
        let Some(d) = data.files.get(2).and_then(|f| f.as_deref()) else {
            log::error!("GAP: the sphere grid's cursor model (cursor.omd) did not read");
            return;
        };
        let at = self.tokens[chr].node;
        let sine = crate::traced_tables::sine();
        let frames = u32::from((self.frames as u16) << 11);
        for u in 0..8usize {
            // (The eighth record is the cursor's: +0x112b8 its place, +0x112f4 its radius, +0x112fc its node.)
            let mut t = self.tokens[u];
            if u == 7 {
                t.pos = self.cursor;
                t.radius = self.cursor_radius;
                t.node = self.cursor_node;
            }
            if t.radius <= 0.0 || (t.node == at && u != chr && u != 7) {
                continue;
            }
            let s = sine[((((u as u32) << 13).wrapping_add(frames) as i32 >> 4) & 0xfff) as usize];
            let mut a = (((f64::from(s) + 1.0) * 16.0) as i32 as u8).wrapping_add(0x60);
            if self.fade_words < 1.0 {
                a = (f64::from(self.fade_words) * f64::from(a)) as i32 as u8;
            }
            let c = CURSOR_COLOURS[u];
            let draw = hd::ModelDraw {
                place: hd::Place {
                    center: hd::project_menu(t.pos[0], t.pos[1]),
                    scale: (0.001_249_999_972_060_322_8 * f64::from(t.radius)) as f32,
                },
                tint: [c[0], c[1], c[2], a],
                z: if u == 7 { 2.0 } else { 3.0 },
                lit: None,
            };
            hd::model(&mut self.hd, 4, d, &draw);
        }
    }
}

/// The light's colours by character (DAT c86010: r, g, b, 1).
const LIGHT_COLOURS: [[f32; 4]; 7] = [
    [0.398_437_5, 0.796_875, 1.0, 1.0],
    [0.820_312_5, 0.820_312_5, 1.0, 1.0],
    [1.0, 0.398_437_5, 0.195_312_5, 1.0],
    [0.398_437_5, 0.398_437_5, 1.0, 1.0],
    [1.0, 0.796_875, 0.398_437_5, 1.0],
    [0.796_875, 0.398_437_5, 1.0, 1.0],
    [0.398_437_5, 1.0, 0.398_437_5, 1.0],
];

/// The light's ring colours (DAT c86580) and the tokens' rings' (c86660), by character (the eighth the cursor's).
const RING_COLOURS: [[u8; 3]; 8] = [
    [0x50, 0x70, 0x80],
    [0x70, 0x70, 0x80],
    [0x80, 0x50, 0x40],
    [0x50, 0x50, 0x80],
    [0x80, 0x70, 0x50],
    [0x70, 0x50, 0x80],
    [0x50, 0x80, 0x50],
    [0x30, 0x90, 0xc0],
];
const CURSOR_COLOURS: [[u8; 3]; 8] = [
    [0x30, 0x90, 0xc0],
    [0x90, 0x90, 0xc0],
    [0xc0, 0x30, 0x00],
    [0x30, 0x30, 0xc0],
    [0xc0, 0x90, 0x30],
    [0x90, 0x30, 0xc0],
    [0x30, 0xc0, 0x30],
    [0xc0, 0xc0, 0xc0],
];

/// The dots' model (SPH_GETG.omd, file 5).
fn dot_model(data: &Data) -> Option<hd::DotModel> {
    let m = data.files.get(5).and_then(|f| f.as_deref()).and_then(hd::DotModel::read);
    if m.is_none() {
        log::error!("GAP: the sphere grid's dot model (sph_getg.omd) did not read");
    }
    m
}

/// An activated dot's colour: the character's (DAT c8659c) times the pulse / 128, alpha 0x80.
fn dot_on(k: usize, v: u32) -> [u8; 4] {
    let c = hd::DOT_ON[k];
    [0, 1, 2, 3].map(|i| if i == 3 { 0x80 } else { ((u32::from(c[i]) * v) >> 7) as u8 })
}

/// The dots' scale (a5a360's 0x3a51b717).
const DOT_SCALE: f32 = f32::from_bits(0x3a51_b717);

/// The pictures' tints: activated (0x80454545) and not (0x80121212).
const PICTURE_ON: [u8; 4] = [0x45, 0x45, 0x45, 0x80];
const PICTURE_OFF: [u8; 4] = [0x12, 0x12, 0x12, 0x80];

/// The move marks' colours by character (DAT c865bc, 0x14 apart).
const MARK_COLOURS: [[u8; 4]; 7] = [
    [0x20, 0x60, 0x80, 0x80],
    [0x60, 0x60, 0x80, 0x80],
    [0x80, 0x20, 0x00, 0x80],
    [0x20, 0x20, 0x80, 0x80],
    [0x80, 0x60, 0x20, 0x80],
    [0x60, 0x20, 0x80, 0x80],
    [0x20, 0x80, 0x20, 0x80],
];

/// TkMenuItemRefresh(6)'s count: the spheres held.
fn spheres_held(save: &[u8], items: &KernelTable) -> usize {
    (0..crate::items::ITEM_SLOTS)
        .filter(|&i| {
            let id = super::u16_at(save, crate::items::offset::ITEM_IDS + i * 2);
            super::u8_at(save, crate::items::offset::ITEM_COUNTS + i) != 0
                && byte(rec(items, u32::from(id)), rules::ITEM_SPHERE) != 0xff
        })
        .count()
}

/// TkMenuFlushSummonCommand's walk of MsMenuStatusNum: the commands of the status entries whose first byte is
/// `list`, in the table's order.
fn commands_of(status_lists: &[u8], list: u8) -> Vec<u32> {
    status_lists
        .chunks_exact(4)
        .take_while(|e| e[0] != 0xff)
        .filter(|e| e[0] == list)
        .map(|e| u32::from(u16::from_le_bytes([e[2], e[3]])))
        .collect()
}

/// a56820: the zoom of a step.
fn zoom_of(step: u8) -> f32 {
    match step {
        1 => 0.5,
        2 => 0.25,
        3 => 0.125,
        _ => 1.0,
    }
}
