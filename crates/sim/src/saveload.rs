//! The remaster's save / load screen (its controller 0x6ee800–0x6f1d90 over the Iggy movie
//! [`crate::flash::saveload`]): the files ffx_000 (the autosave) … ffx_199 listed newest first, saving into a new
//! file or over one, loading one. The host gives the files ([`SaveFiles`]); the screen's states are 6f0950's.
//! Trace: re/spec/saveload.md.

use crate::flash::saveload::{ItemData, SaveLoadView};

/// The files the screen lists (200).
pub const FILES: usize = 200;
/// The bytes of a file the list reads (6f0c60).
pub const HEADER: usize = 0x40;
/// The frames a write or a read waits before going on (ce72e4 = 0x1e).
const WAIT: i32 = 0x1e;

/// The remaster's words (LocKit lines, ConvertGameCodeToUTF8).
mod text {
    pub const SAVING: usize = 0x1fb;
    pub const LOADING: usize = 0x1fc;
    pub const SELECT_DATA: usize = 0x1fd;
    pub const SELECT_AREA: usize = 0x1fe;
    pub const AUTOSAVE: usize = 0x200;
    pub const NEW_DATA: usize = 0x201;
    pub const OVERWRITE: usize = 0x203;
    pub const YES: usize = 0x204;
    pub const NO: usize = 0x205;
    pub const CORRUPT: usize = 0x208;
    pub const NAMES_RESET: usize = 0x209;
    pub const NO_DATA: usize = 0x20b;
    pub const SAVE_THE_GAME: usize = 0x389;
    pub const LOAD_THIS: usize = 0x38c;
}

/// Sounds (SndPlayClick, 886e80).
pub mod sound {
    pub const MOVE: u32 = 1;
    pub const BACK: u32 = 4;
    /// The save's end (0x8000006a).
    pub const SAVED: u32 = 0x6a;
}

/// A file's last write, as 6f0a70 keeps it: the date (year − 2000) · 10000 + month · 100 + day and the time of day
/// in seconds, local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileTime {
    pub date: i32,
    pub time: i32,
}

/// The host's files (the save folder).
pub trait SaveFiles {
    /// ffx_<n>'s last write, none when it is not there.
    fn time(&mut self, n: usize) -> Option<FileTime>;
    /// The first bytes of ffx_<n> (as many as there are, up to `len`).
    fn read(&mut self, n: usize, len: usize) -> Option<Vec<u8>>;
    fn write(&mut self, n: usize, data: &[u8]) -> bool;
}

/// What the screen opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A save sphere (6f07a0: state 1).
    Save,
    /// The menu's load (6f01d0: 0xb).
    Load,
    /// The Al Bhed mode (01c5 on worker 0x5045 → 648790 → 6f1d10 → 6efeb0: 0x15): a file's primers read, the
    /// file given is the live one ([1597f70]).
    AlbhedRead,
}

/// What the screen asks of the host.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveLoadAsk {
    Play(u32),
    /// Done: saved (or left), or a file loaded (its bytes; none when left without one).
    Closed {
        loaded: Option<Vec<u8>>,
    },
    /// The Al Bhed mode read a file (6efd10): the live file's primer word as it is now ([1325ac4], [1325b8c], the
    /// live file's +0x3d50).
    Primers(u32),
    /// The Al Bhed mode's end: 6efcd0 after a read (true), 6efde0 left (false).
    AlbhedEnded {
        read: bool,
    },
}

/// The pad as 6ef320 reads it: the buttons held and the left stick (y down).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pad {
    pub held: u16,
    pub stick: [f32; 2],
}

/// The words the screen shows (LocKit lines; the play time's word, 0x52, in the game's code, given decoded) and how
/// a place reads (its name and its picture's number).
pub struct Words<'a> {
    pub lockit: &'a dyn Fn(usize) -> String,
    pub play_time: String,
    /// A place's name (86c430 → 645f30) and its picture's class (6ef6f0: "m%d" or "m%d_1").
    pub place: &'a dyn Fn(u16) -> (String, String),
    /// A name in the game's code (the header's +0x20) as text.
    pub name: &'a dyn Fn(&[u8]) -> String,
}

impl std::fmt::Debug for Words<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Words")
    }
}

/// The screen.
#[derive(Debug, Clone)]
pub struct SaveLoad {
    /// ce72e8.
    state: u8,
    pub mode: Mode,
    /// ce72e4: frames left of a wait.
    wait: i32,
    /// ce72ec / ce72f0: the window's first row and the place in it (0–4); the focus their sum.
    top: i32,
    place: i32,
    /// ce72f4 files, ce72f8 rows, ce72fc full (199 files besides the autosave).
    files: i32,
    rows: i32,
    full: bool,
    /// ce7300: the yes / no window on yes.
    yes: bool,
    /// ce7318…: each row's file number, date and time (−1 none).
    slots: Vec<(i32, i32, i32)>,
    /// ce7304 / ce7308: the save to write, or the file read.
    data: Vec<u8>,
    /// ce8184…: frames each input has been held (up, down, left, right, L2, R2, confirm, cancel).
    held: [u32; 8],
    /// 01133350: the file was saved in another language (the names go back to the defaults).
    rename: bool,
    pub view: SaveLoadView,
}

impl SaveLoad {
    /// 6f07a0 (save, `data` the whole file to write), 6f01d0 (load), 6efeb0 (the Al Bhed mode): the movie
    /// opened and cleared, "Loading…" shown.
    pub fn open(mode: Mode, data: Vec<u8>, mut view: SaveLoadView, words: &Words) -> SaveLoad {
        view.clear();
        view.show();
        view.popup(&crate::flash::line_breaks(&(words.lockit)(text::LOADING)));
        SaveLoad {
            state: match mode {
                Mode::Save => 1,
                Mode::Load => 0xb,
                Mode::AlbhedRead => 0x15,
            },
            mode,
            wait: 0,
            top: 0,
            place: 0,
            files: 0,
            rows: 0,
            full: false,
            yes: false,
            slots: vec![(-1, -1, -1); FILES],
            data,
            held: [0; 8],
            rename: false,
            view,
        }
    }

    /// 6ef320: the input of this frame (1 up, 2 down, 3 left, 4 right, 5 L2, 6 R2, 7 confirm, 8 cancel): each on
    /// its first frame, then every fifth past the tenth.
    fn input(&mut self, pad: Pad) -> u8 {
        let on = [
            pad.held & 0x1000 != 0 || pad.stick[1] < -0.3,
            pad.held & 0x4000 != 0 || pad.stick[1] > 0.3,
            pad.held & 0x8000 != 0 || pad.stick[0] < -0.3,
            pad.held & 0x2000 != 0 || pad.stick[0] > 0.3,
            pad.held & 1 != 0,
            pad.held & 2 != 0,
            pad.held & 0x20 != 0,
            pad.held & 0x40 != 0,
        ];
        for (h, on) in self.held.iter_mut().zip(on) {
            *h = if on { *h + 1 } else { 0 };
        }
        for (k, &h) in self.held.iter().enumerate() {
            if h == 1 || (h > 10 && h % 5 == 0) {
                return k as u8 + 1;
            }
        }
        0
    }

    fn focus(&self) -> i32 {
        self.top + self.place
    }

    fn show_focus(&mut self) {
        let f = self.focus();
        self.view.set_focus(&f.to_string());
    }

    /// 6f0290: a row down (the window moves once the place is the fifth).
    fn down(&mut self) {
        if self.place == 4 {
            if self.top + 4 != self.rows - 1 {
                self.top += 1;
                let f = self.top + 4;
                self.view.set_focus(&f.to_string());
                return;
            }
        } else if self.top + self.place != self.rows - 1 {
            self.place += 1;
        }
        self.show_focus();
    }

    /// 6ef630: the list's moves (up, down, five up, five down); true when the input was one.
    fn list_input(&mut self, i: u8) -> bool {
        let up = |s: &mut Self| {
            if s.place == 0 {
                if s.top != 0 {
                    s.top -= 1;
                }
            } else {
                s.place -= 1;
            }
            s.show_focus();
        };
        match i {
            1 => up(self),
            2 => self.down(),
            5 => (0..5).for_each(|_| up(self)),
            6 => (0..5).for_each(|_| self.down()),
            _ => return false,
        }
        true
    }

    /// 6f0a70: the files' times; then 6f0fb0 sorts rows 1… newest first.
    fn scan(&mut self, files: &mut dyn SaveFiles) {
        let mut count = 0;
        let mut autosave = 0;
        for n in 0..FILES {
            match files.time(n) {
                Some(t) => {
                    self.slots[n] = (n as i32, t.date, t.time);
                    count += 1;
                    if n == 0 {
                        autosave = 1;
                    }
                }
                None => self.slots[n] = (-1, -1, -1),
            }
        }
        self.files = count;
        self.rows = count - autosave;
        self.full = self.rows > 0xc6;
        if self.mode == Mode::Save {
            if !self.full {
                self.rows += 1;
            }
        } else {
            self.rows = count;
        }
        // 6f0fb0: rows 1… by date, then time, newest first (a selection sort as the original's).
        for i in 1..FILES {
            let mut best: Option<usize> = None;
            for j in i..FILES {
                let (_, d, t) = self.slots[j];
                if best.is_none_or(|b| {
                    let (_, bd, bt) = self.slots[b];
                    d > bd || (d == bd && t > bt)
                }) {
                    best = Some(j);
                }
            }
            if let Some(b) = best.filter(|&b| b > i && self.slots[b].1 >= 0) {
                self.slots.swap(i, b);
            }
        }
    }

    /// 6f0c60(0, 200): the rows (the save's first row "new data" unless full; the autosave's id "Autosave" when
    /// loading).
    fn list(&mut self, files: &mut dyn SaveFiles, words: &Words) {
        let mut shown = 0;
        let mut from = 0;
        if self.mode == Mode::Save {
            if !self.full {
                // 702be0.
                self.view.add_item(ItemData {
                    index: 0,
                    id: "0".into(),
                    add_new: (words.lockit)(text::NEW_DATA),
                    ..ItemData::default()
                });
                shown = 1;
            }
            from = 1;
        }
        for k in from..FILES {
            let (n, date, time) = self.slots[k];
            if n < 0 {
                continue;
            }
            let Some(h) = files.read(n as usize, HEADER).filter(|h| h.len() >= HEADER) else { continue };
            let place = u16::from_le_bytes([h[0x18], h[0x19]]);
            let (place_name, image) =
                if place == 0 { (String::new(), String::new()) } else { (words.place)(place) };
            let play = u32::from_le_bytes([h[0x10], h[0x11], h[0x12], h[0x13]]) as i32;
            let minutes = play / 60;
            let item = ItemData {
                index: shown,
                id: n.to_string(),
                place: place_name,
                save_time: format!(
                    "{}/{}/{}  {}:{:02}:{:02}",
                    date / 10000 + 2000,
                    date % 10000 / 100,
                    date % 100,
                    time / 3600,
                    time % 3600 / 60,
                    time % 60
                ),
                name: (words.name)(&h[0x20..0x40]),
                play_time: format!(
                    "{}  {:03}:{:02}:{:02}",
                    words.play_time,
                    minutes / 60,
                    minutes % 60,
                    play % 60
                ),
                characters: [5, 6, 7].map(|k| format!("_{}", i32::from(h[k] as i8) + 1)),
                image,
                autosave: if k == 0 && self.mode != Mode::Save {
                    (words.lockit)(text::AUTOSAVE)
                } else {
                    String::new()
                },
                add_new: String::new(),
            };
            self.view.add_item(item);
            shown += 1;
        }
    }

    /// 6f0800 / 6f0220 / 6eff00: the list again from the top.
    fn build(&mut self, files: &mut dyn SaveFiles, words: &Words, help: usize) {
        self.scan(files);
        self.list(files, words);
        self.view.set_help(&(words.lockit)(help), &format!("{}/200", self.files));
        self.top = 0;
        self.place = 0;
        self.view.set_focus("0");
        self.view.hide_popup();
    }

    fn yes_no(&mut self, words: &Words, t: usize, yes_first: bool) {
        self.yes = yes_first;
        let (yes, no) = ((words.lockit)(text::YES), (words.lockit)(text::NO));
        self.view.popup_with_buttons(&(words.lockit)(t), &yes, &no, false);
        if yes_first {
            self.view.change_selected_button();
        }
    }

    /// 6f05b0 / 6effa0 / 6efc50: yes / no (left and right swap); yes → `next` with `wait_text`; no → `back`.
    fn confirm(
        &mut self,
        i: u8,
        words: &Words,
        next: u8,
        wait_text: usize,
        back: u8,
        out: &mut Vec<SaveLoadAsk>,
    ) {
        match i {
            3 | 4 => {
                out.push(SaveLoadAsk::Play(sound::MOVE));
                self.yes = !self.yes;
                self.view.change_selected_button();
            }
            7 if self.yes => {
                out.push(SaveLoadAsk::Play(sound::MOVE));
                self.state = next;
                self.view.popup(&crate::flash::line_breaks(&(words.lockit)(wait_text)));
                self.view.hide_popup_with_buttons();
            }
            7 | 8 => {
                out.push(SaveLoadAsk::Play(sound::BACK));
                self.state = back;
                self.view.hide_popup_with_buttons();
            }
            _ => {}
        }
    }

    /// The file number of a row: saving, its table entry past the new row (one further when full: 6f0860);
    /// loading, one further when there is no autosave (6f0070 / 6efd10).
    fn file_of(&self, row: i32) -> usize {
        let k = match self.mode {
            Mode::Save => row + i32::from(self.full),
            _ => row + i32::from(self.slots[0].0 < 0),
        };
        self.slots.get(k.max(0) as usize).map_or(0, |s| s.0.max(0) as usize)
    }

    /// A frame (6f0950); `check` is 647d70 (the read file's checksum) and `rename` isNeedRenamePlayer on its
    /// language byte.
    pub fn step(
        &mut self,
        pad: Pad,
        files: &mut dyn SaveFiles,
        words: &Words,
        check: &dyn Fn(&[u8]) -> bool,
        rename: &dyn Fn(u8) -> bool,
    ) -> Vec<SaveLoadAsk> {
        let mut out = Vec::new();
        match self.state {
            1 => {
                self.build(files, words, text::SELECT_AREA);
                self.state = 2;
            }
            2 => {
                let i = self.input(pad);
                if self.list_input(i) {
                    out.push(SaveLoadAsk::Play(sound::MOVE));
                } else if i == 7 {
                    out.push(SaveLoadAsk::Play(sound::MOVE));
                    self.state = 3;
                    if self.focus() != 0 {
                        self.yes_no(words, text::OVERWRITE, false);
                    } else if !self.full {
                        self.yes_no(words, text::SAVE_THE_GAME, true);
                    } else {
                        self.yes_no(words, text::OVERWRITE, false);
                    }
                } else if i == 8 {
                    out.push(SaveLoadAsk::Play(sound::BACK));
                    self.state = 6;
                }
            }
            3 => {
                let i = self.input(pad);
                self.confirm(i, words, 4, text::SAVING, 2, &mut out);
            }
            4 => {
                // 6f0860: the new row the first free number from 1 (else 0), another row's file.
                let row = self.focus() + i32::from(self.full);
                let n = if row == 0 {
                    (1..FILES).find(|&n| files.time(n).is_none()).unwrap_or(0)
                } else {
                    self.file_of(self.focus())
                };
                if !files.write(n, &self.data) {
                    log::error!("GAP: the save into ffx_{n:03} did not write");
                }
                self.state = 5;
                self.wait = WAIT;
            }
            5 => {
                self.wait -= 1;
                if self.wait < 0 {
                    out.push(SaveLoadAsk::Play(sound::SAVED));
                    self.view.hide_popup();
                    self.view.clear();
                    self.view.popup(&crate::flash::line_breaks(&(words.lockit)(text::LOADING)));
                    self.state = 1;
                }
            }
            6 => {
                self.state = 0;
                out.push(SaveLoadAsk::Closed { loaded: None });
            }
            0xb | 0x15 => {
                self.build(files, words, text::SELECT_DATA);
                if self.files == 0 {
                    self.view.popup(&crate::flash::line_breaks(&(words.lockit)(text::NO_DATA)));
                }
                self.state = if self.state == 0xb { 0xc } else { 0x16 };
            }
            0xc | 0x16 => {
                let albhed = self.state == 0x16;
                let i = self.input(pad);
                if self.list_input(i) {
                    out.push(SaveLoadAsk::Play(sound::MOVE));
                } else if i == 7 {
                    out.push(SaveLoadAsk::Play(sound::MOVE));
                    if self.files == 0 {
                        self.view.hide_popup();
                        self.state = if albhed { 0x1b } else { 0x11 };
                    } else {
                        self.state = if albhed { 0x17 } else { 0xd };
                        self.yes_no(words, text::LOAD_THIS, true);
                    }
                } else if i == 8 {
                    out.push(SaveLoadAsk::Play(sound::BACK));
                    self.state = if albhed { 0x1b } else { 0x11 };
                }
            }
            0xd | 0x17 => {
                let albhed = self.state == 0x17;
                let i = self.input(pad);
                let (next, back) = if albhed { (0x18, 0x16) } else { (0xe, 0xc) };
                self.confirm(i, words, next, text::LOADING, back, &mut out);
            }
            0x18 => {
                // 6efd10: the chosen file read ([ce7304] bytes); its primer word (+0x3d50) ORed into the live
                // file's; then 0x1e frames.
                let n = self.file_of(self.focus());
                if let Some(d) = files.read(n, crate::save::STEAM_HEADER_SIZE + crate::save::FFX_IMAGE_SIZE) {
                    match crate::field::albhed_read::collect_primers(&mut self.data, &d) {
                        Some(w) => out.push(SaveLoadAsk::Primers(w)),
                        None => log::error!(
                            "GAP: ffx_{n:03} is shorter than its primer word (the original reads past it)"
                        ),
                    }
                }
                self.wait = WAIT;
                self.state = 0x19;
            }
            0xe => {
                // 6f0070: the file read whole.
                let n = self.file_of(self.focus());
                match files.read(n, usize::MAX) {
                    Some(d) => {
                        self.rename = d.get(0xc).is_some_and(|&l| rename(l));
                        self.data = d;
                    }
                    None => self.data.clear(),
                }
                self.wait = WAIT;
                self.state = 0xf;
            }
            0x19 => {
                // 6eff70: after the wait, 0x1a.
                self.wait -= 1;
                if self.wait < 0 {
                    self.view.hide_popup();
                    self.state = 0x1a;
                }
            }
            0x1a | 0x1b => {
                // 6efcd0 / 6efde0: closed; the manager's result 1 / 0 (647d50).
                let read = self.state == 0x1a;
                self.state = 0;
                out.push(SaveLoadAsk::AlbhedEnded { read });
            }
            0xf => {
                self.wait -= 1;
                if self.wait < 0 {
                    self.view.hide_popup();
                    if !check(&self.data) {
                        self.data.clear();
                        self.view.popup(&crate::flash::line_breaks(&(words.lockit)(text::CORRUPT)));
                        self.state = 0x10;
                    } else if self.rename {
                        self.view.popup(&crate::flash::line_breaks(&(words.lockit)(text::NAMES_RESET)));
                        self.state = 0x10;
                    } else {
                        self.state = 0x11;
                    }
                }
            }
            0x10 => {
                if self.input(pad) == 7 {
                    self.view.hide_popup();
                    self.state = 0x11;
                }
            }
            0x11 => {
                self.state = 0;
                let loaded = (!self.data.is_empty() && self.mode != Mode::Save)
                    .then(|| std::mem::take(&mut self.data));
                out.push(SaveLoadAsk::Closed { loaded });
            }
            _ => {}
        }
        self.view.advance();
        out
    }
}

/// 6ef6f0 with 6f0c60's naming: a place's picture class: "m<n>", or "m<n>_1" for the places with two pictures
/// when the player (the position taken as the screen opens, ccb9a8) stands nearer the second's point; place 0
/// (none) is "m0", or "m999" on the Japanese language type (787390).
pub fn picture(place: u16, player: [f32; 3], language_type: u32) -> String {
    let p = u32::from(place);
    let n = picture_number(p, player);
    match n {
        0 if language_type == 0 => "m999".into(),
        0 => "m0".into(),
        n if n >= 1000 => format!("m{}_1", n - 1000),
        n => format!("m{n}"),
    }
}

fn picture_number(p: u32, [x, y, z]: [f32; 3]) -> u32 {
    if p.wrapping_sub(1) > 0x15b {
        return 0;
    }
    const SHIFTED: [u32; 26] = [
        2, 0x2e, 0x32, 0x39, 0x54, 0x72, 0x97, 0x9b, 0xa1, 0xae, 0xb8, 0xc2, 0xe5, 0xe7, 0xee, 0xf0, 0xff,
        0x108, 0x110, 0x11a, 0x125, 0x132, 0x134, 0x13b, 0x144, 0x152,
    ];
    if SHIFTED.contains(&p) {
        return p - 1;
    }
    match p {
        3 => return 1,
        7 => return 0x120,
        0x13 => return 0x11,
        0x59 | 0x147 | 0x148 | 0x149 | 0x14a | 0x14e | 0x14f => return 0,
        0xaf..=0xb1 => return 0xad,
        0xe8 | 0xe9 => return 0xe6,
        0x100 => return 0xfe,
        _ => {}
    }
    // (The second picture's point a, the first's b: x, y, z.)
    let (a, b) = match p {
        0xd8 => ([-443.1343, 159.49263, 658.2275], [-10.619673, 13.392015, 241.56535]),
        0x1f => ([63.74967, -117.392845, -130.3653], [1.930263, -155.28192, -34.798706]),
        0x101 => ([-13.926668, -0.832457, 156.05356], [13.856412, -0.0, 1058.9248]),
        0x11c => ([-63.354095, -459.7242, 105.54404], [153.2597, -75.88822, -972.11884]),
        0x81 | 0x15c => ([-41.590237, -0.998832, -132.01018], [3.713135, -20.883787, -743.0342]),
        0xf4 | 0xf5 => ([1301.0, -84.99994, -1365.0], [1620.0029, -84.99994, -1707.5]),
        0xf6 | 0xf7 => ([32.04952, 95.34048, 1249.6632], [34.696724, 8.866397, 261.21558]),
        _ => return p,
    };
    let d = |q: [f32; 3]| (q[2] - z) * (q[2] - z) + (q[1] - y) * (q[1] - y) + (q[0] - x) * (q[0] - x);
    if d(a) < d(b) { p + 1000 } else { p }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_by_place() {
        assert_eq!(picture(2, [0.0; 3], 1), "m1");
        assert_eq!(picture(3, [0.0; 3], 1), "m1");
        assert_eq!(picture(0, [0.0; 3], 1), "m0");
        assert_eq!(picture(0, [0.0; 3], 0), "m999");
        assert_eq!(picture(0x60, [0.0; 3], 1), "m96");
        // Nearer the second point: the second picture.
        assert_eq!(picture(0xf4, [1301.0, -85.0, -1365.0], 1), "m244_1");
        assert_eq!(picture(0xf4, [1620.0, -85.0, -1707.5], 1), "m244");
    }
}
