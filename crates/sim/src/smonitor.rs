//! The help screens: the sphere monitor (the tutorial spheres' screens) and the monster arena's lists (who to
//! fight, what was captured): menu kind 0x400000, module 0xb with kind 3 or 2 (the "help"
//! engine of native group b, 770430 / 76f470 / 76f850). A project of pages of objects (texts, sprites, a cursor,
//! pictures), a table of variables, links from the current object by button (each with a check), the texts'
//! own little language (conditions, values, jumps, commands), and the exit that hands the event script a mode and
//! a value (natives 01fb / 01fa). This is its logic; [`SMonitor::draws`] lists what a frame shows. Trace:
//! re/spec/tutorials.md.

use aerugo_formats::KernelTable;
use aerugo_vfs::Vfs;

/// What the screens read of the game: the save image (its key items, story, battle records) and the monster
/// tables (monster1–3: the names the texts insert).
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub save: &'a [u8],
    pub monsters: &'a [KernelTable],
}

/// A character's record in the save (chr_record: 0x94 bytes at +0x55cc, 0x12 of them).
fn character_record(save: &[u8], n: i32, at: usize) -> i32 {
    let n = (n as u32 & 0xff) as usize;
    if n > 0x11 {
        log::error!("GAP: the sphere monitor reads character record {n} (chr_record has 0x12)");
        return 0;
    }
    rd32(save, crate::stats::RECORDS + n * crate::stats::RECORD_SIZE + at) as i32
}

/// kernel_monster_name: monster `n`'s name (monster1 below 0x65, monster2 to 0xb4, monster3 after; field 0).
fn monster_name(monsters: &[KernelTable], n: i32) -> Vec<u8> {
    let table = match n {
        ..0x65 => 0,
        0x65..=0xb4 => 1,
        _ => 2,
    };
    let Some(t) = monsters.get(table) else {
        log::error!("GAP: the sphere monitor wants monster {n}'s name and the monster tables are not loaded");
        return Vec::new();
    };
    crate::battle::kernel_record(t, n as u32)
        .and_then(|k| t.text(&k, 0).map(|b| b.iter().copied().take_while(|&c| c != 0).collect()))
        .unwrap_or_default()
}

/// Which project the screens show ([c416c0]: 0xb the sphere monitor's, 8 the arena's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Project {
    /// The tutorial spheres' screens (kind 3, s_monitor).
    SphereMonitor,
    /// The monster arena's lists: the fights with their prices, the fiends captured (kind 2, mon_boku).
    Arena,
}

impl Project {
    /// The project's and the texts' files (TKMallocAndReadSPS2: "/help/s_monitor/GNM/s_monitor_page.sps2" and
    /// "/help/s_monitor/s_monitor.sps2", or mon_boku's, under the language's new_<lang>pc).
    fn files(self) -> (&'static str, &'static str) {
        match self {
            Project::SphereMonitor => {
                ("help/s_monitor/gnm/s_monitor_page.sps2", "help/s_monitor/s_monitor.sps2")
            }
            Project::Arena => ("help/mon_boku/gnm/mon_boku_page.sps2", "help/mon_boku/mon_boku.sps2"),
        }
    }
}

/// The monsters' own help data (the help files' first: 0x1d8 bytes a monster; +0x194 the arena's price).
const MONSTER_FILE: &str = "ffx_ps2/ffx/master/jppc/help_inter/mon_data/mon_data.bin";
const MONSTER_SIZE: usize = 0x1d8;
const MONSTER_PRICE: usize = 0x194;
/// The fight whose price is not in the data (Nemesis, 0xf9), and its price.
const LAST_FIGHT: (i32, i32) = (0xf9, 8000);
/// The help events' bits in the save (AtelSetHelpEventFlag: +0x3dcc, native 0210 sets them).
const HELP_EVENTS: usize = 0x3dcc;
/// What the arena's lists put in a place's variable to send it out of the picture.
const AWAY: i32 = -400;

/// An object's size in the project.
const OBJECT: usize = 0x138;
/// The variables (0x400 bytes).
const VARIABLES: usize = 0x100;
/// The text output's room (0x4000; "mes buff over").
const TEXT_ROOM: usize = 0x4000;

/// The pad bits the engine reads (the PS2 pad word's).
pub mod pad {
    pub const L2: u16 = 0x1;
    pub const L1: u16 = 0x4;
    pub const R1: u16 = 0x8;
    pub const TRIANGLE: u16 = 0x10;
    pub const CONFIRM: u16 = 0x20;
    pub const CANCEL: u16 = 0x40;
    pub const SQUARE: u16 = 0x80;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
    pub const DIRECTIONS: u16 = 0xf000;
}

/// An object's fields (offsets in its 0x138 bytes).
mod field {
    pub const KIND: usize = 0;
    pub const FLAGS: usize = 1;
    pub const INPUT: usize = 2;
    pub const X: usize = 4;
    pub const Y: usize = 6;
    pub const W: usize = 8;
    pub const H: usize = 0xa;
    pub const DX: usize = 0xc;
    pub const DY: usize = 0xe;
    pub const SHOWN_X: usize = 0x10;
    pub const SHOWN_Y: usize = 0x12;
    pub const PICTURE_SET: usize = 0x14;
    pub const NUMBER: usize = 0x16;
    pub const NUMBER_VAR: usize = 0x18;
    pub const LAST_VALUE: usize = 0x1a;
    pub const ACTIONS: usize = 0x1c;
    pub const FIRST_ACTION: usize = 0x1e;
    pub const HIDE_CHECK: usize = 0x20;
    pub const HIDE_ARG: usize = 0x22;
    pub const TEXT_VAR: usize = 0x24;
    pub const X_VAR: usize = 0x26;
    pub const Y_VAR: usize = 0x28;
    pub const STATE: usize = 0x2a;
    pub const HIDE_WANT: usize = 0x2b;
    pub const RGBA: usize = 0x2c;
    /// The links: +0x30 + button · 0xc (check, its argument, the result wanted, the target).
    pub const LINKS: usize = 0x30;
    pub const SOUND_SAME_PAGE: usize = 0xf0;
    pub const SOUND_LEAVE: usize = 0xf2;
    pub const SOUND_LEAVE_CONFIRM: usize = 0xf4;
    pub const SOUND_OTHER_PAGE: usize = 0xf6;
    pub const SOUND_REFUSED: usize = 0xf8;
    pub const EXIT_MODE: usize = 0xfa;
    pub const EXIT_ON: usize = 0xfb;
    pub const EXIT_WANT: usize = 0xfc;
    pub const EXIT_VALUE_VAR: usize = 0xfe;
    pub const EXIT_CHECK: usize = 0x100;
    pub const EXIT_ARG: usize = 0x102;
    pub const CONTROL_FLAGS: usize = 0x104;
    pub const CONTROL_AXIS: usize = 0x105;
    pub const CONTROL_INPUT: usize = 0x106;
    pub const CONTROL_MIN: usize = 0x107;
    pub const CONTROL_MAX: usize = 0x109;
    pub const CONTROL_VAR: usize = 0x10b;
    pub const MOTION: usize = 0x110;
    pub const BLINK_WAIT: usize = 0x114;
    pub const BLINK: usize = 0x116;
    pub const SCROLL_X: usize = 0x118;
    pub const SCROLL_Y: usize = 0x11c;
    pub const BLINK_WAIT_START: usize = 0x120;
    pub const BLINK_START: usize = 0x122;
    pub const SCROLL_DX: usize = 0x124;
    pub const SCROLL_DY: usize = 0x128;
}

/// Object kinds.
pub mod kind {
    pub const TEXT: u8 = 0;
    pub const SPRITE: u8 = 1;
    pub const CURSOR: u8 = 2;
    pub const NUMBER: u8 = 3;
    pub const EXIT: u8 = 4;
    pub const PICTURE: u8 = 6;
    pub const LEFT_OUT: u8 = 7;
}

/// The buttons in the links' order (0 up, 1 down, 2 left, 3 right, 4 confirm, 5 square, 6 triangle, 7 cancel),
/// as 775530 / 776110 test them (the later ones win).
const LINK_BUTTONS: [(u16, usize); 8] = [
    (pad::UP, 0),
    (pad::DOWN, 1),
    (pad::RIGHT, 3),
    (pad::LEFT, 2),
    (pad::SQUARE, 5),
    (pad::TRIANGLE, 6),
    (pad::CANCEL, 7),
    (pad::CONFIRM, 4),
];

/// The three input words (8be410 held alone, TOMenuGetControlPadTrg, TOMenuGetControlPadRep).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Input {
    pub held: u16,
    pub trigger: u16,
    pub repeat: u16,
}

/// What the engine asks of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// A sound effect (886e80(n | 0x80000000)).
    Sound(i32),
    /// Gil paid (7859a0: nothing when there is not enough).
    Pay(i32),
    /// The screens close: TOMenuHelpSetExtMode(mode, value) (natives 01fb / 01fa read them).
    Exit { mode: i32, value: i32 },
}

/// The sphere monitor's state.
#[derive(Debug, Clone)]
pub struct SMonitor {
    pub shows: Project,
    /// The monsters' help data (the arena's prices).
    monsters: Vec<u8>,
    /// The object being run or drawn is the current one ([112a078]).
    on_current: bool,
    /// The project (its objects are written as they run) and the texts.
    project: Vec<u8>,
    texts: Vec<u8>,
    vars: Vec<i32>,
    /// The page and the current object (its offset in the project; [112a088], [112a084]).
    pub page: usize,
    pub current: Option<usize>,
    /// The page the text runs last saw ([112a098]).
    seen_page: Option<usize>,
    /// The input words as the step uses them ([112a090] held, [112a08c] trigger, [112a094] mixed).
    held: u16,
    trigger: u16,
    mixed: u16,
    /// A link's check passed this frame ([112a039]); leaving (0 no, 1 asked, 2 gone: [112a038]).
    link_passed: bool,
    pub leaving: u8,
    exit: (i32, i32),
    pub asks: Vec<Ask>,
    /// The game's seconds (641410: the cursor's bob).
    clock: f32,
    /// The last picture named ([112a4ac]: the pictures draw the last name asked for).
    picture: Option<String>,
    /// The language type (the pictures' folder).
    language_type: u32,
}

fn rd16(d: &[u8], at: usize) -> i16 {
    d.get(at..at + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}

fn rd32(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn wr16(d: &mut [u8], at: usize, v: i16) {
    if let Some(b) = d.get_mut(at..at + 2) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

/// The language folder of the remaster's help files (TKMallocAndReadSPS2: the language type).
fn language_root(language_type: u32) -> &'static str {
    match language_type {
        0 => "ffx_ps2/ffx/master/new_jppc",
        2 => "ffx_ps2/ffx/master/new_frpc",
        3 => "ffx_ps2/ffx/master/new_sppc",
        4 => "ffx_ps2/ffx/master/new_depc",
        5 => "ffx_ps2/ffx/master/new_itpc",
        9 => "ffx_ps2/ffx/master/new_krpc",
        10 => "ffx_ps2/ffx/master/new_chpc",
        _ => "ffx_ps2/ffx/master/new_uspc",
    }
}

impl SMonitor {
    /// 770430: the project and the texts read, 776f00, 7767d0 (the sphere monitor's rows the PC leaves out),
    /// 775de0: the first object marked current on its page, with its actions.
    pub fn open(vfs: &Vfs, shows: Project, language_type: u32) -> Result<SMonitor, String> {
        let root = language_root(language_type);
        let read = |f: &str| vfs.read(&format!("{root}/{f}")).map_err(|e| format!("{root}/{f}: {e}"));
        let (pages, texts) = shows.files();
        let mut s = SMonitor::new(shows, read(pages)?, read(texts)?);
        s.language_type = language_type;
        if shows == Project::Arena {
            s.monsters = vfs.read(MONSTER_FILE).map_err(|e| format!("{MONSTER_FILE}: {e}"))?.to_vec();
        }
        Ok(s)
    }

    /// 775ce0 (opened with bit 0x8000): back to the object kept ([112a0a0]). The PC keeps the page less the
    /// project's address there (76f470, 776110) and adds the new project's back, which names no object: none is
    /// current, page 0 (reset) shows, as a fresh start without a marked object.
    pub fn resume(&mut self) {
        self.page = 0;
        self.current = None;
        self.reset_page();
    }

    pub fn new(shows: Project, project: Vec<u8>, texts: Vec<u8>) -> SMonitor {
        let mut s = SMonitor {
            shows,
            monsters: Vec::new(),
            on_current: false,
            project,
            texts,
            vars: vec![0; VARIABLES],
            page: 0,
            current: None,
            seen_page: None,
            held: 0,
            trigger: 0,
            mixed: 0,
            link_passed: false,
            leaving: 0,
            exit: (0, 0),
            asks: Vec::new(),
            clock: 0.0,
            picture: None,
            language_type: 1,
        };
        if shows == Project::SphereMonitor {
            s.leave_out_rows();
        }
        s.start();
        s
    }

    /// 7767d0 for the sphere monitor: two rows of page 13 and two of page 14 taken out of their lists (776910:
    /// the rows above and below linked past them), the rows left moved together.
    fn leave_out_rows(&mut self) {
        for (page, out, moved) in
            [(13, [7, 12], [(4, 0xb4), (8, 0xb8)]), (14, [5, 8], [(9, 0x88), (6, 0x84)])]
        {
            let objects = self.objects(page);
            for k in out {
                let Some(&o) = objects.get(k) else { continue };
                let link = |button: usize| field::LINKS + button * 0xc + 8;
                let (up, down) =
                    (rd32(&self.project, o + link(0)) as usize, rd32(&self.project, o + link(1)) as usize);
                for (at, to) in [(down + link(0), up), (up + link(1), down)] {
                    if let Some(b) = self.project.get_mut(at..at + 4) {
                        b.copy_from_slice(&(to as u32).to_le_bytes());
                    }
                }
                self.project[o + field::KIND] = kind::LEFT_OUT;
            }
            for (k, y) in moved {
                if let Some(&o) = objects.get(k) {
                    wr16(&mut self.project, o + field::Y, y);
                }
            }
        }
    }

    fn page_count(&self) -> usize {
        rd32(&self.project, 4) as usize
    }

    /// A page's first object and object count.
    fn page_objects(&self, page: usize) -> (usize, usize) {
        let table = rd32(&self.project, 8) as usize + page * 8;
        (rd32(&self.project, table) as usize, rd16(&self.project, table + 4).max(0) as usize)
    }

    /// The objects of a page (their offsets).
    fn objects(&self, page: usize) -> Vec<usize> {
        let (first, n) = self.page_objects(page);
        (0..n).map(|k| first + k * OBJECT).collect()
    }

    /// The page holding an object.
    fn page_of(&self, object: usize) -> Option<usize> {
        (0..self.page_count()).find(|&p| self.objects(p).contains(&object))
    }

    fn u8(&self, o: usize, f: usize) -> u8 {
        self.project.get(o + f).copied().unwrap_or(0)
    }

    fn i16(&self, o: usize, f: usize) -> i16 {
        rd16(&self.project, o + f)
    }

    fn var(&self, n: i16) -> i32 {
        usize::try_from(n).ok().and_then(|n| self.vars.get(n)).copied().unwrap_or(0)
    }

    /// A variable an object names, 0 when it names none (−1).
    fn var_of(&self, o: usize, f: usize) -> i32 {
        let n = self.i16(o, f);
        if n < 0 { 0 } else { self.var(n) }
    }

    /// An object's actions: variables set (8 bytes each in the action table).
    fn run_actions(&mut self, o: usize) {
        let n = self.i16(o, field::ACTIONS) as u16 as usize;
        let table = rd32(&self.project, 0x14) as usize;
        let first = self.i16(o, field::FIRST_ACTION) as usize;
        for k in 0..n {
            let at = table + (first + k) * 8;
            let (var, value) = (rd32(&self.project, at) as usize, rd32(&self.project, at + 4) as i32);
            if let Some(v) = self.vars.get_mut(var) {
                *v = value;
            }
        }
    }

    /// 774740: a page's objects begin again (their blink counts and scrolls).
    fn reset_page(&mut self) {
        for o in self.objects(self.page) {
            let p = &mut self.project;
            for f in [field::SCROLL_X, field::SCROLL_Y] {
                if let Some(b) = p.get_mut(o + f..o + f + 4) {
                    b.fill(0);
                }
            }
            let (wait, blink) = (rd16(p, o + field::BLINK_WAIT_START), rd16(p, o + field::BLINK_START));
            wr16(p, o + field::BLINK_WAIT, wait);
            wr16(p, o + field::BLINK, blink);
        }
    }

    /// 775de0: the first object flagged current (bit 0), its page reset, its actions.
    fn start(&mut self) {
        self.page = 0;
        for p in 0..self.page_count() {
            // 774740 runs on page [112a088], still 0 while 775de0 looks.
            self.reset_page();
            if let Some(o) = self.objects(p).into_iter().find(|&o| self.u8(o, field::FLAGS) & 1 != 0) {
                self.page = p;
                self.current = Some(o);
                self.run_actions(o);
                return;
            }
        }
        // No object marked: none is current (page 0's texts jump to one).
    }

    /// A monster's price in the arena.
    fn price(&self, monster: i32) -> i32 {
        rd32(&self.monsters, monster as usize * MONSTER_SIZE + MONSTER_PRICE) as i32
    }

    /// A check function (the table c416d0's: the ones the project uses).
    fn check(&self, f: i16, arg: i32, ctx: &Context) -> i32 {
        let save = ctx.save;
        match f {
            // atel_nb010_call_f / _call_i / atel_nb011_init: a character's battles, falls and kills (chr_record
            // +0x50 / +0x58 / +0x54, MsSaveAddInfoData's counts).
            2 => character_record(save, arg, 0x50),
            3 => character_record(save, arg, 0x58),
            4 => character_record(save, arg, 0x54),
            // MsImportantGet: the key item `arg` held.
            6 => i32::from(crate::items::has_key_item(save, arg as u16)),
            // 772550: the gil held.
            7 => crate::items::gil(save),
            // 772620: a help event's bit (AtelSetHelpEventFlag).
            9 => save
                .get(HELP_EVENTS + usize::try_from(arg >> 3).unwrap_or(0))
                .map_or(0, |b| i32::from(b >> (arg & 7) & 1)),
            // 772790 (790af0): how many of a fiend the arena holds.
            12 => crate::battle::end::captured(save, arg),
            // 7729d0: the object run is the current one.
            58 => i32::from(self.on_current),
            // 772dc0: a fight's price.
            251 if arg == LAST_FIGHT.0 => LAST_FIGHT.1,
            251 => self.price(arg),
            // 772e40: the gil left after paying it.
            252 => (crate::items::gil(save) - self.price(arg)).max(0),
            // 86c470: the story's progress; 86c4b0: the sphere's place (save +0xea, native 020d).
            10 => i32::from(rd16(save, 0xbec) as u16),
            11 => i32::from(rd16(save, 0xea) as u16),
            // Cancel / confirm pressed; a direction pressed while a link passed.
            103 => i32::from(self.trigger & pad::CANCEL != 0),
            284 => i32::from(self.trigger & pad::CONFIRM != 0),
            285 => i32::from(self.link_passed && (self.mixed | self.trigger) & pad::DIRECTIONS != 0),
            _ => {
                log::error!("GAP: the sphere monitor's check function {f} is not ported (it gives 0)");
                0
            }
        }
    }

    /// A command (the table c416dc's).
    fn command(&mut self, n: u16, v: i32) {
        match n {
            // 773990 (7859a0): gil paid.
            2 => self.asks.push(Ask::Pay(v)),
            // 7739c0: the screens leave with the fight chosen (mode 1).
            3 if self.leaving == 0 => {
                self.exit = (1, v);
                self.leaving = 1;
            }
            3 => {}
            // 773b10: a sound.
            8 => self.asks.push(Ask::Sound(v)),
            _ => log::error!("GAP: the sphere monitor's command {n} is not ported"),
        }
    }

    /// The input word an object reads (+2: 0 held, 1 trigger, 2 the mixed one).
    fn input_of(&self, how: u8) -> Option<u16> {
        match how {
            0 => Some(self.held),
            1 => Some(self.trigger),
            2 => Some(self.mixed),
            _ => None,
        }
    }

    /// The button pressed, the link index, as 775530 / 776110 pick it (the trigger takes the button alone).
    fn pressed_link(&mut self, word: u16) -> Option<usize> {
        let mut link = None;
        for (bit, k) in LINK_BUTTONS {
            if word & bit != 0 {
                link = Some(k);
                self.trigger = bit;
            }
        }
        link
    }

    /// Whether a link's check lets it through.
    fn link_passes(&self, o: usize, k: usize, ctx: &Context) -> Option<bool> {
        let at = field::LINKS + k * 0xc;
        let f = self.i16(o, at);
        if f < 0 {
            return None;
        }
        let r = self.check(f, i32::from(self.i16(o, at + 2)), ctx);
        Some(if self.u8(o, at + 4) == 0 { r != 0 } else { r == 0 })
    }

    fn link_target(&self, o: usize, k: usize) -> Option<usize> {
        let t = rd32(&self.project, o + field::LINKS + k * 0xc + 8) as usize;
        (t != 0).then_some(t)
    }

    /// 775530: the current object's link for the button pressed, its check ([112a039]: passed).
    fn check_links(&mut self, ctx: &Context) {
        self.link_passed = false;
        let Some(o) = self.current else { return };
        let Some(word) = self.input_of(self.u8(o, field::INPUT)) else { return };
        if word == 0 {
            return;
        }
        let Some(k) = self.pressed_link(word) else { return };
        if self.link_target(o, k).and_then(|t| self.page_of(t)).is_some() {
            self.link_passed = self.link_passes(o, k, ctx).unwrap_or(true);
        }
    }

    /// 76f470: a frame of the screens, `seconds` after the last.
    pub fn step(&mut self, input: Input, ctx: &Context, seconds: f32) {
        self.clock += seconds;
        self.held = input.held;
        self.trigger = input.trigger;
        self.mixed = input.repeat & 0xff0f | input.trigger & 0xf0;
        loop {
            self.on_current = false;
            // An object of kind 2 still blinking takes the input away.
            if self
                .objects(self.page)
                .into_iter()
                .any(|o| self.u8(o, field::KIND) == 2 && self.i16(o, field::BLINK) != 0)
            {
                self.held = 0;
                self.trigger = 0;
                self.mixed = 0;
            }
            self.check_links(ctx);
            if self.leaving == 0 && self.run_page_texts(ctx) {
                continue;
            }
            if self.leaving == 0 {
                self.step_controls();
            }
            match self.step_links(ctx) {
                1 => continue,
                _ => return,
            }
        }
    }

    /// The page's text objects run (a jump makes its object current: true, the step goes again); kind 6 objects
    /// start again on a new page.
    fn run_page_texts(&mut self, ctx: &Context) -> bool {
        let page_changed = self.seen_page != Some(self.page);
        self.seen_page = Some(self.page);
        for o in self.objects(self.page) {
            self.on_current = self.current == Some(o);
            match self.u8(o, field::KIND) {
                kind::TEXT => {
                    let n = self.i16(o, field::NUMBER) as i32 + self.var_of(o, field::NUMBER_VAR);
                    let b = self.var_of(o, field::TEXT_VAR);
                    let run = self.run_text(n, b, ctx, true);
                    if let Some(target) = run.jump {
                        self.go_to(target);
                        return true;
                    }
                }
                kind::PICTURE if page_changed => {
                    self.project[o + field::STATE] = 0;
                    self.project[o + field::LAST_VALUE] = 0xff;
                    self.project[o + field::LAST_VALUE + 1] = 0xff;
                }
                _ => {}
            }
        }
        false
    }

    /// A jump's object made current: its page (reset when another), its actions; the input taken.
    fn go_to(&mut self, target: usize) {
        self.current = Some(target);
        let Some(p) = self.page_of(target) else {
            log::error!("GAP: the sphere monitor jumps to an object of no page ({target:#x})");
            return;
        };
        let before = self.page;
        self.page = p;
        self.run_actions(target);
        if p != before {
            self.reset_page();
        }
        self.held = 0;
        self.trigger = 0;
        self.mixed = 0;
    }

    /// The variable controls of the page: their axis' buttons step their variable within its range.
    fn step_controls(&mut self) {
        for o in self.objects(self.page) {
            let flags = self.u8(o, field::CONTROL_FLAGS);
            if flags & 1 == 0 {
                continue;
            }
            // The controls read input 2 as the held word (76f470).
            let word = match self.u8(o, field::CONTROL_INPUT) {
                0 | 2 => self.held,
                1 => self.trigger,
                _ => continue,
            };
            if word == 0 {
                continue;
            }
            let var = self.i16(o, field::CONTROL_VAR);
            let Some(slot) = usize::try_from(var).ok().filter(|&v| v < VARIABLES) else { continue };
            let step = if flags & 4 != 0 { 1 } else { -1 };
            let mut v = self.vars[slot];
            // The axis: the button adding the step, the one taking it away (an unknown axis changes nothing but
            // the range still holds).
            let axis = match self.u8(o, field::CONTROL_AXIS) {
                0 => Some((pad::UP, pad::DOWN)),
                1 => Some((pad::LEFT, pad::RIGHT)),
                2 => Some((pad::L1, pad::R1)),
                3 => Some((pad::L2, pad::R1)),
                _ => None,
            };
            if let Some((add, take)) = axis {
                if word & add != 0 {
                    v += step;
                }
                if word & take != 0 {
                    v -= step;
                }
            }
            let (lo, hi) = (
                i32::from(self.i16(o, field::CONTROL_MIN) as u16),
                i32::from(self.i16(o, field::CONTROL_MAX) as u16),
            );
            v = if flags & 2 == 0 {
                if v < lo {
                    v = lo;
                }
                if hi < v { hi } else { v }
            } else if v < lo {
                hi
            } else if v > hi {
                lo
            } else {
                v
            };
            self.vars[slot] = v;
        }
    }

    /// 776110: leaving goes on; else the pressed button's link (its check, its sounds, its target), or the exit.
    /// 1: a link was followed (the step runs again).
    fn step_links(&mut self, ctx: &Context) -> u8 {
        match self.leaving {
            0 => {}
            n => {
                if n == 1 {
                    self.asks.push(Ask::Exit { mode: self.exit.0, value: self.exit.1 });
                }
                self.leaving = 2;
                self.held = 0;
                self.trigger = 0;
                self.mixed = 0;
                return 0;
            }
        }
        let Some(o) = self.current else { return 0 };
        let Some(word) = self.input_of(self.u8(o, field::INPUT)) else { return self.step_exit(o, ctx) };
        if word != 0
            && let Some(k) = self.pressed_link(word)
            && let Some(target) = self.link_target(o, k)
            && let Some(p) = self.page_of(target)
        {
            if self.link_passes(o, k, ctx).unwrap_or(true) {
                let other_page = p != self.page;
                let sound = if other_page { field::SOUND_OTHER_PAGE } else { field::SOUND_SAME_PAGE };
                let n = self.i16(o, sound);
                if n != 0 {
                    self.asks.push(Ask::Sound(i32::from(n)));
                }
                self.page = p;
                self.current = Some(target);
                if other_page {
                    self.reset_page();
                }
                self.run_actions(target);
                self.held = 0;
                self.trigger = 0;
                self.mixed = 0;
                return 1;
            }
            let n = self.i16(o, field::SOUND_REFUSED);
            if n != 0 {
                self.asks.push(Ask::Sound(i32::from(n)));
            }
        }
        self.step_exit(o, ctx)
    }

    /// The exit (+0xfb 1: on cancel, 2: on confirm): its check (refused: the refused sound), the mode and value
    /// kept, the leaving sound (+0xf2 / +0xf4); leaving begins (2 for the caller).
    fn step_exit(&mut self, o: usize, ctx: &Context) -> u8 {
        let (button, sound) = match self.u8(o, field::EXIT_ON) {
            1 => (pad::CANCEL, field::SOUND_LEAVE),
            2 => (pad::CONFIRM, field::SOUND_LEAVE_CONFIRM),
            _ => return 0,
        };
        if self.trigger & button == 0 {
            return 0;
        }
        let f = self.i16(o, field::EXIT_CHECK);
        if f >= 0 {
            let r = self.check(f, i32::from(self.i16(o, field::EXIT_ARG)), ctx);
            let passes = if self.u8(o, field::EXIT_WANT) == 0 { r != 0 } else { r == 0 };
            if !passes {
                let n = self.i16(o, field::SOUND_REFUSED);
                if n != 0 {
                    self.asks.push(Ask::Sound(i32::from(n)));
                }
                return 0;
            }
        }
        self.leave(o, sound);
        2
    }

    /// The exit's mode and value kept, the leaving sound, leaving.
    fn leave(&mut self, o: usize, sound: usize) {
        let mode = i32::from(self.u8(o, field::EXIT_MODE) as i8);
        let value = self.var_of(o, field::EXIT_VALUE_VAR);
        self.exit = (mode, value);
        let n = self.i16(o, sound);
        if n != 0 {
            self.asks.push(Ask::Sound(i32::from(n)));
        }
        self.leaving = 1;
    }

    /// Text `n`'s bytes (the text table at the texts' +0x10).
    fn text_at(&self, n: i32) -> usize {
        let table = rd32(&self.texts, 0x10) as usize;
        rd32(&self.texts, table + usize::try_from(n).unwrap_or(0) * 4) as usize
    }

    /// 776940: a text run: what it shows (codes 0x13 / 0x0b of a button kept, numbers inserted), its jump (only
    /// when `acting`: the step's run; the draw's runs do not jump, set or command).
    pub fn run_text(&mut self, n: i32, value: i32, ctx: &Context, acting: bool) -> TextRun {
        let mut out = Vec::new();
        let mut run = TextRun::default();
        let mut conds = vec![false];
        let t = self.texts.clone();
        let mut i = self.text_at(n);
        let operand = |s: &SMonitor, how: u8, f: u32, arg: u32| -> i32 {
            match how {
                0 => s.check(f as u16 as i16, arg as i32, ctx),
                1 => s.var(arg as u16 as i16),
                _ => 0,
            }
        };
        while i < t.len() {
            if out.len() >= TEXT_ROOM {
                log::error!("GAP: a sphere monitor text runs past its room");
                break;
            }
            let b = t[i];
            if b == 0 {
                break;
            }
            if b >= 0x30 || b == 3 {
                out.push(b);
                i += 1;
                continue;
            }
            let b2 = t.get(i + 1).copied().unwrap_or(0);
            match (b, b2) {
                (0x0b, 0xf9) => {
                    run.small_numbers = true;
                    i += 2;
                }
                (0x13, 0x30..=0x37) | (0x0b, 0x30..=0x49 | 0x60) => {
                    out.extend([b, b2]);
                    i += 2;
                }
                (0x0b, 0xf0) => {
                    // Each side: a function, a variable; the right one else the literal at +0xe, the left one 0.
                    let kinds = rd32(&t, i + 2);
                    let (a, c) = (rd32(&t, i + 6), rd32(&t, i + 10));
                    let left = operand(self, kinds as u8, a & 0xffff, a >> 16);
                    let right = match (kinds >> 16) as u8 {
                        k @ (0 | 1) => operand(self, k, c & 0xffff, c >> 16),
                        _ => rd32(&t, i + 0xe) as i32,
                    };
                    let r = match (kinds >> 8) as u8 {
                        1 => right != left,
                        2 => right <= left,
                        3 => left <= right,
                        4 => right < left,
                        5 => left < right,
                        6 => left & right != 0,
                        _ => right == left,
                    };
                    conds.push(r);
                    i += 0x12;
                }
                (0x0b, 0xf1) => {
                    i += 2;
                    if !conds.last().copied().unwrap_or(false) {
                        i = skip_branch(&t, i, true);
                    }
                }
                (0x0b, 0xf2) => {
                    if conds.len() > 1 {
                        conds.pop();
                    }
                    i += 2;
                }
                (0x0b, 0xf3) => {
                    i += 2;
                    if conds.last().copied().unwrap_or(false) {
                        i = skip_branch(&t, i, false);
                    }
                }
                (0x0b, 0xf4) => {
                    // 774860: a value inserted (its digits, the leading zeros blanks), or kept for a number drawn.
                    let (w, w2) = (rd32(&t, i + 2), rd32(&t, i + 6));
                    if (w >> 8) as u8 == 0 {
                        let v = operand(self, w as u8, w >> 16, w2 & 0xffff);
                        if (w2 >> 16) as u8 == 0 {
                            out.extend(insert_digits(v));
                        } else {
                            run.number = Some(((w2 >> 16) as u8, v));
                        }
                    } else if (w >> 8) as u8 == 1 {
                        // A function's text with the text's value added to its argument (atel_nb05d_call_f, 310:
                        // a monster's name).
                        let f = (w >> 16) as u16;
                        let arg = (w2 & 0xffff) as i32 + value;
                        match f {
                            310 => out.extend(monster_name(ctx.monsters, arg)),
                            _ => log::error!("GAP: a sphere monitor text inserts function {f}'s text"),
                        }
                    }
                    i += 10;
                }
                (0x0b, 0xf6) => {
                    if acting {
                        let w = rd32(&t, i + 2);
                        match w as u8 {
                            1 => {
                                let v = rd32(&t, i + 10) as i32;
                                if let Some(slot) = self.vars.get_mut((w >> 16) as usize) {
                                    *slot = v;
                                }
                            }
                            _ => log::error!("GAP: a sphere monitor text calls a setter (c416d4)"),
                        }
                    }
                    i += 0xe;
                }
                (0x0b, 0xf7) => {
                    if acting {
                        run.jump = Some(rd32(&t, i + 2) as usize);
                        return run;
                    }
                    i += 6;
                }
                (0x0b, 0xf8) => {
                    if acting {
                        let (w, w2) = (rd32(&t, i + 2), rd32(&t, i + 6));
                        let v = match (w >> 16) as u8 {
                            0 => Some(self.check(w2 as u16 as i16, (w2 >> 16) as i32, ctx)),
                            1 => Some(self.var((w2 >> 16) as u16 as i16)),
                            2 | 4 => Some(0),
                            3 => Some(rd32(&t, i + 10) as i32),
                            _ => None,
                        };
                        if let Some(v) = v {
                            self.command(w as u16, v);
                        }
                    }
                    i += 0xe;
                }
                (0x0b, 0xfa) => {
                    run.window = true;
                    i += 6;
                }
                _ => {
                    out.extend([b, b2]);
                    i += 2;
                }
            }
        }
        run.bytes = out;
        run
    }

    /// 774a50: an object hidden by its check (+0x20, its argument +0x22; +0x2b 0: hidden when it gives 0, 1:
    /// hidden when it does not).
    fn hidden(&self, o: usize, ctx: &Context) -> bool {
        let f = self.i16(o, field::HIDE_CHECK);
        if f < 0 {
            return false;
        }
        let r = self.check(f, i32::from(self.i16(o, field::HIDE_ARG)), ctx);
        match self.u8(o, field::HIDE_WANT) {
            0 => r == 0,
            1 => r != 0,
            _ => false,
        }
    }

    fn f32_at(&self, o: usize, f: usize) -> f32 {
        f32::from_bits(rd32(&self.project, o + f))
    }

    fn set_f32(&mut self, o: usize, f: usize, v: f32) {
        if let Some(b) = self.project.get_mut(o + f..o + f + 4) {
            b.copy_from_slice(&v.to_bits().to_le_bytes());
        }
    }

    /// The help picture `n`'s file (getSa_MenuTextureName: "help<n>" in the language's helpgra folder, GCM made
    /// D3D11 by fiosUnifyFilename); none for the language types 6–8, which the table leaves out.
    fn picture_name(&self, n: i32) -> Option<String> {
        let folder = match self.language_type {
            0 => "help",
            1 => "help_us",
            2 => "help_fr",
            3 => "help_es",
            4 => "help_de",
            5 => "help_it",
            9 => "help_kr",
            10 => "help_ch",
            _ => {
                log::error!("GAP: no help picture folder for language type {}", self.language_type);
                return None;
            }
        };
        Some(format!("ffx_data/gamedata/ps3data/{folder}/helpgra/d3d11/help{n}.dds.phyre"))
    }

    /// 775a20 (the arena's): the open list's window and its words moved to where the remaster's picture has them,
    /// by the language; the original looks at one object past the page's last.
    fn settle_arena_page(&mut self) {
        let narrow = matches!(self.language_type, 3 | 5);
        let (first, n) = self.page_objects(self.page);
        for o in (0..=n).map(|k| first + k * OBJECT) {
            let at = |s: &SMonitor| {
                [field::X, field::Y, field::W, field::H].map(|f| i32::from(s.i16(o, f) as u16))
            };
            let [x, y, w, h] = at(self);
            let place_var = self.i16(o, field::X_VAR);
            let (to, size) = match (x, y, w, h) {
                (0x236, 0xb3, ..) => ((0x23a, 0xaf), Some((0xa5, 0x2a))),
                (0x236, 0x8a, ..) => ((0x23a, 0x89), Some((0xa0, 0x8a))),
                (0x20e, 0xb3, 0xff, 0x37) => ((0x236, 0xb3), Some((0xaa, 0x24))),
                _ if place_var < 2 || self.var(place_var) != AWAY => continue,
                (0x23e, 0xc5, ..) if place_var > 8 => (self.arena_question_place(), None),
                _ if place_var > 8 => continue,
                (0x20e, 0x71, 0xff, _) if narrow => ((0x222, 0x80), Some((0xdc, 0xb1))),
                (0x20e, 0x71, 0xff, _) => ((0x236, 0x8a), Some((0xaa, 0x89))),
                (0x23e, 0x7e, ..) => (if narrow { (0x24d, 0x8c) } else { (0x261, 0x92) }, None),
                (0x27a, 0xae, ..) => (if narrow { (0x25c, 0xbd) } else { (0x270, 0xb3) }, None),
                (0x27a, 0xc6, ..) => (if narrow { (0x25c, 0xcb) } else { (0x270, 0xc1) }, None),
                (0x28c, 0x107, ..) => (if narrow { (0x28c, 0xff) } else { (0x282, 0xeb) }, None),
                (0x28c, 0x119, ..) => (if narrow { (0x28c, 0x111) } else { (0x282, 0xf9) }, None),
                _ => continue,
            };
            wr16(&mut self.project, o + field::X, to.0);
            wr16(&mut self.project, o + field::Y, to.1);
            if let Some((w, h)) = size {
                wr16(&mut self.project, o + field::W, w);
                wr16(&mut self.project, o + field::H, h);
            }
        }
    }

    /// Where the arena's question stands, by the language.
    fn arena_question_place(&self) -> (i16, i16) {
        let x = match self.language_type {
            2 | 3 => 0x25a,
            10 | 11 => 0x276,
            _ => 0x266,
        };
        (x, 0xbb)
    }

    /// 774680: the arena's cursor is not shown at its question.
    fn cursor_hidden(&self) -> bool {
        self.shows == Project::Arena
            && self.current.is_some_and(|o| {
                let var = self.i16(o, field::X_VAR);
                var > 8
                    && self.var(var) == AWAY
                    && (self.i16(o, field::X), self.i16(o, field::Y)) == self.arena_question_place()
            })
    }

    /// 76f850: what a frame shows of the page, each object at its place moved by its motion; the exit objects (kind 4) take cancel; the
    /// pictures (kind 6) find their file and size.
    pub fn draw(&mut self, ctx: &Context) -> Vec<Shown> {
        let mut shown = Vec::new();
        if self.shows == Project::Arena {
            self.settle_arena_page();
        }
        let cursor_hidden = self.cursor_hidden();
        for o in self.objects(self.page) {
            self.on_current = self.current == Some(o);
            let a = self.var_of(o, field::NUMBER_VAR);
            let b = self.var_of(o, field::TEXT_VAR);
            let dx = self.var_of(o, field::X_VAR);
            let dy = self.var_of(o, field::Y_VAR);
            let kind = self.u8(o, field::KIND);
            let o16 = |s: &SMonitor, f| i32::from(s.i16(o, f));
            let (mut x, mut y) = if kind == kind::CURSOR {
                match self.current {
                    Some(c) => (
                        o16(self, field::DX) + i32::from(rd16(&self.project, c + field::SHOWN_X)) + dx,
                        o16(self, field::DY) + i32::from(rd16(&self.project, c + field::SHOWN_Y)) + dy,
                    ),
                    None => (0, 0),
                }
            } else {
                let sx = self.f32_at(o, field::SCROLL_X).trunc() as i32;
                let sy = self.f32_at(o, field::SCROLL_Y).trunc() as i32;
                (
                    o16(self, field::X) + o16(self, field::DX) + dx + sx,
                    o16(self, field::Y) + o16(self, field::DY) + dy + sy,
                )
            };
            let (w, h) = (o16(self, field::W), o16(self, field::H));
            match self.u8(o, field::MOTION) {
                0 => {
                    self.set_f32(o, field::SCROLL_X, 0.0);
                    self.set_f32(o, field::SCROLL_Y, 0.0);
                }
                // Scrolling: the speed added each frame; what leaves one side comes in at the other (512 × 416).
                1 => {
                    let sx = self.f32_at(o, field::SCROLL_DX) + self.f32_at(o, field::SCROLL_X);
                    self.set_f32(o, field::SCROLL_X, sx);
                    let sy = self.f32_at(o, field::SCROLL_DY) + self.f32_at(o, field::SCROLL_Y);
                    self.set_f32(o, field::SCROLL_Y, sy);
                    if x < -w {
                        x += 0x200 + w;
                        self.set_f32(o, field::SCROLL_X, sx + (w as f32 + 512.0));
                    }
                    if x > 0x200 {
                        x -= 0x200 + w;
                        let now = self.f32_at(o, field::SCROLL_X);
                        self.set_f32(o, field::SCROLL_X, now - (w as f32 + 512.0));
                    }
                    if y < -h {
                        y += 0x1a0 + h;
                        self.set_f32(o, field::SCROLL_Y, sy + (h as f32 + 416.0));
                    }
                    if y > 0x1a0 {
                        y -= 0x1a0 + h;
                        let now = self.f32_at(o, field::SCROLL_Y);
                        self.set_f32(o, field::SCROLL_Y, now - (h as f32 + 416.0));
                    }
                }
                // Sliding in: the count's steps of the speed away, after the wait.
                2 => {
                    let n = self.i16(o, field::BLINK) as u16;
                    if n != 0 {
                        let n = f64::from(n);
                        x = (n * f64::from(self.f32_at(o, field::SCROLL_DX)) + f64::from(x)).trunc() as i32;
                        y = (n * f64::from(self.f32_at(o, field::SCROLL_DY)) + f64::from(y)).trunc() as i32;
                        let wait = self.i16(o, field::BLINK_WAIT);
                        if wait != 0 {
                            wr16(&mut self.project, o + field::BLINK_WAIT, wait - 1);
                        } else {
                            wr16(&mut self.project, o + field::BLINK, (n as i32 - 1) as i16);
                        }
                    }
                }
                _ => {}
            }
            wr16(&mut self.project, o + field::SHOWN_X, x as i16);
            wr16(&mut self.project, o + field::SHOWN_Y, y as i16);
            let at = [x as f32, y as f32];
            match kind {
                kind::TEXT if !self.hidden(o, ctx) => {
                    let n = i32::from(self.i16(o, field::NUMBER)) + a;
                    let run = self.run_text(n, b, ctx, false);
                    if run.bytes.first().is_some_and(|&c| c != 0) {
                        if run.window {
                            log::error!("GAP: a sphere monitor text asks for its window (775330)");
                        }
                        shown.push(self.shown_text(run.bytes, [x, y]));
                    }
                    let colour = if run.small_numbers { 0x25 } else { 0 };
                    match run.number {
                        Some((how @ (1 | 2), value)) if self.shows == Project::Arena => {
                            shown.push(self.arena_number(how, value, [x, y], colour));
                        }
                        Some((1, value)) => {
                            shown.push(Shown::Number { value, right: at[0] + 60.0, y: at[1], colour })
                        }
                        Some((how, _)) => {
                            log::error!("GAP: a sphere monitor text's number drawn by kind {how} (8f3390)")
                        }
                        None => {}
                    }
                }
                kind::SPRITE | kind::CURSOR
                    if (kind == kind::SPRITE || self.current.is_some() && !cursor_hidden)
                        && !self.hidden(o, ctx) =>
                {
                    shown.push(self.sprite(o, a, at));
                }
                kind::NUMBER if !self.hidden(o, ctx) => {
                    log::error!("GAP: a sphere monitor number object (8f30b0 / 8f2ff0) is not drawn");
                }
                kind::EXIT if self.trigger & pad::CANCEL != 0 && self.leaving == 0 => {
                    self.leave(o, field::SOUND_LEAVE);
                }
                kind::PICTURE => {
                    let last = &mut self.project[o + field::LAST_VALUE..o + field::LAST_VALUE + 2];
                    if i32::from(i16::from_le_bytes([last[0], last[1]])) != a {
                        last.copy_from_slice(&(a as i16).to_le_bytes());
                        self.project[o + field::STATE] = 0;
                    }
                    if self.hidden(o, ctx) {
                        continue;
                    }
                    let index = a - 0xe + i32::from(self.i16(o, field::NUMBER));
                    let state = self.project[o + field::STATE];
                    if state == 0 && self.i16(o, field::PICTURE_SET) == 0x30 {
                        self.picture = self.picture_name(index);
                    }
                    if state <= 1 {
                        if let Some((w, h)) = picture_size(self.page, index) {
                            wr16(&mut self.project, o + field::W, w);
                            wr16(&mut self.project, o + field::H, h);
                        }
                        self.project[o + field::STATE] = 2;
                    } else if state != 2 {
                        continue;
                    }
                    if let Some(path) = &self.picture {
                        let (w, h) = (f32::from(self.i16(o, field::W)), f32::from(self.i16(o, field::H)));
                        shown.push(Shown::Picture { rect: [at[0], at[1], w, h], path: path.clone() });
                    }
                }
                _ => {}
            }
        }
        shown
    }

    /// A text at its place. The arena's (8e4af0): in US English a line at y 355 loses a ".disp" it begins with,
    /// and the "Y…" at (214, 187) begins at 200.
    fn shown_text(&self, mut bytes: Vec<u8>, at: [i32; 2]) -> Shown {
        let mut x = at[0] as f32;
        if self.shows == Project::Arena && self.language_type == 1 {
            if at[1] == 0x163 && bytes.starts_with(&[0x48, 0x73, 0x78, 0x82, 0x7f]) {
                bytes.drain(..5);
            }
            if at == [0xd6, 0xbb] && bytes.first() == Some(&0x68) {
                x = 200.0;
            }
        }
        Shown::Text { bytes, at: [x, at[1] as f32], arena: self.shows == Project::Arena }
    }

    /// The arena's numbers: the counts (8f3300; those of the lists' rows, x 185, stand by their digits) and the
    /// smaller ones (8f3420), shadowed digits ending at the place.
    fn arena_number(&self, how: u8, value: i32, at: [i32; 2], colour: u8) -> Shown {
        let [mut x, y] = at;
        let language = self.language_type;
        let (dx, dy, scale) = if how == 1 {
            if x == 0xb9 && (y - 0x5e) % 0x26 == 0 {
                x = 0xb2
                    + match (value > 9, language) {
                        (false, _) => 0,
                        (true, 0) => 3,
                        (true, _) => 2,
                    };
            }
            (4.0, if matches!(language, 0 | 9..=11) { -3.0 } else { -2.0 }, 0.8)
        } else {
            match language {
                0 => (0.0, -5.5, 0.77),
                9 => (0.0, -6.0, 0.8),
                _ => (0.0, -5.0, 0.8),
            }
        };
        Shown::ArenaNumber { value, right: (x + 0x3c) as f32 + dx, y: y as f32 + dy, colour, scale }
    }

    /// 774cb0: a sprite of its sheet (the sphere monitor has one, texture 0x2f04; the arena four, 0x132f00…, by
    /// the cell's +8): its cell (+0x16 + a in the sprite table: u0, u1, v0, v1) over its place and size, in its
    /// colour; the cursor moves 2 · cos(8t) across.
    fn sprite(&self, o: usize, a: i32, at: [f32; 2]) -> Shown {
        let table = rd32(&self.project, 0xc) as usize;
        let cell = table + usize::try_from(i32::from(self.i16(o, field::NUMBER)) + a).unwrap_or(0) * 0xc;
        let sheet = match self.shows {
            Project::SphereMonitor => 0,
            Project::Arena => rd16(&self.project, cell + 8).clamp(0, 3) as u8,
        };
        // TOGetImageWH: the arena's last two sheets are 256 across.
        let size = if sheet >= 2 { 256.0 } else { 512.0 };
        let t = |k: usize| f32::from(rd16(&self.project, cell + k)) / size;
        let (w, h) = (f32::from(self.i16(o, field::W)), f32::from(self.i16(o, field::H)));
        let mut x = [at[0], at[0] + w];
        if self.u8(o, field::KIND) == kind::CURSOR {
            let bob = (self.clock * 8.0).cos() * 2.0;
            x[0] += bob;
            x[1] += bob;
        }
        let c = &self.project[o + field::RGBA..o + field::RGBA + 4];
        Shown::Sprite {
            corners: [x[0], at[1], x[1], at[1] + h],
            uv: [t(0), t(4), t(2), t(6)],
            rgba: [c[0], c[1], c[2], c[3]],
            sheet: (self.shows, sheet),
        }
    }

    /// The screens' value of a variable (for tests and logs).
    pub fn variable(&self, n: usize) -> i32 {
        self.vars.get(n).copied().unwrap_or(0)
    }
}

/// 774860's digits: six, the leading zeros blank (0x3a) but the last.
fn insert_digits(v: i32) -> Vec<u8> {
    let mut d = [0i32; 6];
    let mut x = v;
    for slot in &mut d {
        *slot = x % 10;
        x /= 10;
    }
    let mut out = Vec::new();
    let mut seen = false;
    for k in (1..6).rev() {
        if d[k] == 0 {
            out.push(if seen { 0x30 } else { 0x3a });
        } else {
            out.push((d[k] + 0x30) as u8);
            seen = true;
        }
    }
    out.push((d[0] + 0x30) as u8);
    out
}

/// A false branch skipped: on to its else (when `to_else`) or its end, nested conditions counted.
fn skip_branch(t: &[u8], mut i: usize, to_else: bool) -> usize {
    let mut depth = 0;
    while i < t.len() {
        let b = t[i];
        if b == 0 {
            return i;
        }
        if b >= 0x30 || b == 3 {
            i += 1;
            continue;
        }
        let b2 = t.get(i + 1).copied().unwrap_or(0);
        let len = if b == 0x0b {
            match b2 {
                0xf0 => 0x12,
                0xf4 => 10,
                0xf6 | 0xf8 => 0xe,
                0xf7 | 0xfa => 6,
                _ => 2,
            }
        } else {
            2
        };
        if b == 0x0b {
            match b2 {
                0xf0 => depth += 1,
                0xf2 if depth > 0 => depth -= 1,
                0xf2 => return i,
                0xf3 if depth == 0 && to_else => return i + 2,
                _ => {}
            }
        }
        i += len;
    }
    i
}

/// A text run's result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextRun {
    pub bytes: Vec<u8>,
    pub jump: Option<usize>,
    /// A number to draw after the text (how 1 / 2, the value), 0xf9 seen, a window asked for.
    pub number: Option<(u8, i32)>,
    pub small_numbers: bool,
    pub window: bool,
}

/// A sprite sheet's file (67cf39's by the language type; none for 6–8).
pub fn sheet_path((shows, sheet): (Project, u8), language_type: u32) -> Option<String> {
    let folder = match language_type {
        0 => "help",
        1 => "help_us",
        2 => "help_fr",
        3 => "help_es",
        4 => "help_de",
        5 => "help_it",
        9 => "help_kr",
        10 => "help_ch",
        _ => return None,
    };
    let project = match shows {
        Project::SphereMonitor => "s_monitor",
        Project::Arena => "mon_boku",
    };
    Some(format!("ffx_data/gamedata/ps3data/{folder}/{project}/d3d11/{sheet}.dds.phyre"))
}

/// 775820 (module 0xb): a help picture's size by the page and the picture (the others keep the object's own).
fn picture_size(page: usize, index: i32) -> Option<(i16, i16)> {
    Some(match (page, index) {
        (0x13, 5) | (0x14, 0x10) | (0x15, 0xf) => (0x200, 0x200),
        (0x1a, 10) => (0x1e0, 0x1e0),
        (0x1c, 0xb) | (0x16, 6) => (0x100, 0x100),
        (0x1d, 0xc) | (0x17, 7) => (0x80, 0x100),
        (0x19, 9) | (0x18, 8) => (0x100, 0x80),
        (0x1e, 0xe) => (0x80, 0x80),
        (0x1f, 0xd) => (0x80, 0x40),
        _ => return None,
    })
}

/// What a frame shows, in the order drawn (menu units, 512 × 416).
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// A text (8e52e0, the arena's 8e52b0: font 7, drop shadow) at its pen.
    Text { bytes: Vec<u8>, at: [f32; 2], arena: bool },
    /// A number right-aligned at `right` (TOAdpValueFontMClutRight; colour 0x25 after code 0xf9).
    Number { value: i32, right: f32, y: f32, colour: u8 },
    /// A number of the arena's lists ending at `right` (9055c0: shadowed digits).
    ArenaNumber { value: i32, right: f32, y: f32, colour: u8, scale: f32 },
    /// A cell of a sprite sheet: its corners (x0, y0, x1, y1) and UVs (u0, v0, u1, v1), the sheet.
    Sprite { corners: [f32; 4], uv: [f32; 4], rgba: [u8; 4], sheet: (Project, u8) },
    /// A help picture (774520: the whole file, 0x80 grey) at x, y, w, h.
    Picture { rect: [f32; 4], path: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> Option<SMonitor> {
        let inst = aerugo_vfs::install_from_env()?;
        let mut vfs = Vfs::new();
        vfs.mount_install(&inst).ok()?;
        SMonitor::open(&vfs, Project::SphereMonitor, 1).ok()
    }

    fn press(s: &mut SMonitor, ctx: &Context, button: u16) {
        s.step(Input { held: button, trigger: button, repeat: button }, ctx, 1.0 / 60.0);
        s.draw(ctx);
        s.step(Input::default(), ctx, 1.0 / 60.0);
        s.draw(ctx);
    }

    #[test]
    fn digits_blank_the_leading_zeros() {
        assert_eq!(insert_digits(42), vec![0x3a, 0x3a, 0x3a, 0x3a, 0x34, 0x32]);
        assert_eq!(insert_digits(0), vec![0x3a, 0x3a, 0x3a, 0x3a, 0x3a, 0x30]);
        assert_eq!(insert_digits(100_203), vec![0x31, 0x30, 0x30, 0x32, 0x30, 0x33]);
    }

    /// With an empty save page 0's texts jump to the menu (page 14); confirm on its first row opens the Sphere Grid
    /// lesson's page, whose confirm leaves with mode 0 and the lesson's number 1 (natives 01fb / 01fa).
    #[test]
    fn the_first_lesson_is_chosen() {
        let Some(mut s) = monitor() else { return };
        let save = vec![0u8; 0x68c0];
        let ctx = Context { save: &save, monsters: &[] };
        assert_eq!(s.current, None);
        press(&mut s, &ctx, 0);
        assert_eq!(s.page, 14);
        let menu = s.draw(&ctx);
        assert!(menu.iter().any(|d| matches!(d, Shown::Sprite { .. })));
        s.asks.clear();
        press(&mut s, &ctx, pad::CONFIRM);
        assert_eq!(s.page, 10);
        assert_eq!(s.asks, vec![Ask::Sound(1)]);
        s.asks.clear();
        press(&mut s, &ctx, pad::CONFIRM);
        assert_eq!(s.asks, vec![Ask::Exit { mode: 0, value: 1 }]);
        assert_eq!(s.leaving, 2);
    }

    fn arena() -> Option<SMonitor> {
        let mut vfs = Vfs::new();
        vfs.mount_install(&aerugo_vfs::install_from_env()?).ok()?;
        SMonitor::open(&vfs, Project::Arena, 1).ok()
    }

    /// The arena: Besaid's list, its second fiend, "You sure about that?" with Yes: the price is paid (18 gil in
    /// the data), the screens leave with mode 1 and the fight's number. Without the gil nothing is paid.
    #[test]
    fn a_fight_of_the_arena_is_bought() {
        for (gil, bought) in [(90_000, true), (10, false)] {
            let Some(mut s) = arena() else { return };
            let mut save = vec![0u8; 0x68c0];
            crate::items::add_gil(&mut save, gil);
            save[0x420c..0x420c + 0x8b].fill(10);
            save[HELP_EVENTS..HELP_EVENTS + 0x80].fill(0xff);
            let ctx = Context { save: &save, monsters: &[] };
            let wait = |s: &mut SMonitor| (0..40).for_each(|_| press(s, &ctx, 0));
            wait(&mut s);
            assert_eq!(s.page, 20);
            for button in [pad::CONFIRM, pad::DOWN, pad::CONFIRM] {
                press(&mut s, &ctx, button);
                wait(&mut s);
            }
            assert_eq!(s.page, 2);
            let numbers: Vec<i32> = s
                .draw(&ctx)
                .iter()
                .filter_map(|d| match d {
                    Shown::ArenaNumber { value, .. } => Some(*value),
                    _ => None,
                })
                .collect();
            assert!(numbers.contains(&10) && numbers.contains(&18) && numbers.contains(&gil), "{numbers:?}");
            s.asks.clear();
            press(&mut s, &ctx, pad::CONFIRM);
            wait(&mut s);
            assert_eq!(s.asks.contains(&Ask::Pay(18)), bought, "{:?}", s.asks);
            let left = s.asks.iter().find_map(|a| match a {
                Ask::Exit { mode, value } => Some((*mode, *value)),
                _ => None,
            });
            assert_eq!(left.map(|l| l.0), bought.then_some(1), "{:?}", s.asks);
        }
    }
}
