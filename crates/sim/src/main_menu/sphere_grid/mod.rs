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
pub mod hd;
pub mod layout;
pub mod pad;
pub mod rules;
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

/// The first of the nodes' pictures among [`FILES`] (sphe000), and of their second pictures (ussphe000).
const PICTURES: usize = 30;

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

/// A node picture's size (a5b230: its an2 quad, in 1/16 units).
fn picture_size(d: Option<&[u8]>) -> (i16, i16) {
    let Some(d) = d else { return (0x10, 0x10) };
    let s = |at: usize| i32::from(d.get(at..at + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]])));
    (((s(0x2c) - s(0x20)) >> 4) as i16, ((s(0x2e) - s(0x22)) >> 4) as i16)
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
    /// +0x4e: the name's corner (a5a4b0).
    pub corner: u8,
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
fn levels(save: &[u8], chr: u8) -> u8 {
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
    /// +0x115c3 a choice under way, +0x115c4 the title in, +0x115c5 the pulse, +0x115c6 the brightness.
    pub choosing: bool,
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
    /// +0x115f8: the link the walk has just travelled.
    pub travelled_link: Option<usize>,
    /// +0x116a8 the node just changed (−1 a character changed, −2 none), +0x116ac changed, +0x116b0 the far
    /// view (2 near, −2 far).
    pub changed_node: i32,
    pub links_dirty: u8,
    pub far: i32,
    /// The effect under way ([1a8607e], dna.pdt's part): its kind.
    pub effect: Option<u8>,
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
            choosing: false,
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
            far: 0,
            effect: None,
            windows: Vec::new(),
            hd: hd::Buffers::new(0),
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
            self.panel_sizes = (0..0x82u32)
                .map(|id| {
                    let pic = usize::from(byte(rec(k.panel, id), panel::PICTURE));
                    picture_size(t.data.file_data(PICTURES + pic))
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
        self.setup_windows(save, t, texts, command_name);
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
    pub sin: f32,
    pub cos: f32,
    pub camera: [f32; 2],
    pub zoom: f32,
}

impl SphereGrid {
    pub fn view(&self) -> Option<GridView> {
        if self.state == 0 {
            return None;
        }
        let sine = crate::traced_tables::sine();
        let t = self.turn;
        Some(GridView {
            hd: self.hd.clone(),
            sin: sine[((t >> 4) & 0xfff) as usize],
            cos: sine[(((t + 0x4000) >> 4) & 0xfff) as usize],
            camera: [self.camera[0], self.camera[1]],
            zoom: self.zoom,
        })
    }

    /// The grid's draw (8e2720 → a54560): its first draw builds the picture (a54660), the others move what moves
    /// (a545a0); the jobs' rebuilds come first.
    pub fn draw_frame(&mut self, data: &Data) {
        if self.state == 0 || self.first_frame {
            return;
        }
        if self.first_draw {
            self.first_draw = false;
            // a47630 / a497b0 / a49f10 / a4b260.
            self.lattice = hd::lattice();
            self.cells = vec![true; hd::CELLS.0 * hd::CELLS.1];
            self.hd = hd::Buffers::new(self.texture_set);
            hd::backdrop(&mut self.hd, (1920.0, 1080.0));
            hd::ground(&mut self.hd, &self.lattice, &self.cells);
            // a4ce20: the clusters' pictures (maho00–07, files 6–13).
            let pictures: Vec<Option<hd::Picture>> =
                (0..8).map(|k| data.file_data(6 + k).and_then(hd::Picture::read)).collect();
            hd::clusters(&mut self.hd, &self.layout.clusters, &pictures);
            hd::wave(&mut self.hd, &self.lattice, &self.cells, self.frames);
            return;
        }
        hd::wave_frame(&mut self.hd, self.frames);
    }
}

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
