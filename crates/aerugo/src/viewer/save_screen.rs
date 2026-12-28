//! The save / load screen on the game screen: the sim's [`SaveLoad`] over Aerugo's save folder, its words from
//! the game's tables, its movie drawn onto the 2D layer.

use std::path::PathBuf;
use std::sync::Arc;

use aerugo_sim::flash::Movie;
use aerugo_sim::flash::saveload::{PATH, SaveLoadView};
use aerugo_sim::saveload::{FileTime, Mode, Pad, SaveFiles, SaveLoad, SaveLoadAsk, Words};
use aerugo_vfs::Vfs;

/// The save folder's files ffx_000 … ffx_199.
struct Folder(PathBuf);

impl Folder {
    fn path(&self, n: usize) -> PathBuf {
        self.0.join(format!("ffx_{n:03}"))
    }
}

impl SaveFiles for Folder {
    fn time(&mut self, n: usize) -> Option<FileTime> {
        let t = std::fs::metadata(self.path(n)).ok()?.modified().ok()?;
        let l = aerugo_platform::local_time(t)?;
        Some(FileTime {
            date: ((l.year - 2000) * 100 + l.month) * 100 + l.day,
            time: (l.hour * 60 + l.minute) * 60 + l.second,
        })
    }

    fn read(&mut self, n: usize, len: usize) -> Option<Vec<u8>> {
        let d = std::fs::read(self.path(n)).ok()?;
        Some(d[..d.len().min(len)].to_vec())
    }

    fn write(&mut self, n: usize, data: &[u8]) -> bool {
        crate::savedir::before_write();
        let _ = std::fs::create_dir_all(&self.0);
        aerugo_sim::save::write_atomically(&self.path(n), data).is_ok()
    }
}

/// The autosave's write into ffx_000 (6f0510; its result is not looked at).
pub fn write_autosave(data: &[u8]) {
    if !Folder(aerugo_platform::saves_dir()).write(aerugo_sim::field::autosave::FILE, data) {
        log::error!("the autosave into ffx_000 did not write");
    }
}

/// The screen while it is up.
#[derive(Debug)]
pub struct SaveScreen {
    pub screen: SaveLoad,
}

/// How the screen ended.
#[derive(Debug)]
pub enum Ended {
    /// Saved or left.
    Closed,
    /// A file to load (its bytes).
    Load(Vec<u8>),
    /// The Al Bhed mode's end (the field was told).
    AlbhedEnded,
}

/// The words of the game's tables, for one call.
fn with_words<R>(event: &aerugo_sim::field::Event, f: impl FnOnce(&Words) -> R) -> R {
    let st = &event.state;
    let image = &event.vm.memory.global[0];
    let lockit_lines: Vec<Vec<u8>> = st.menu_tables.as_ref().map(|t| t.lockit.clone()).unwrap_or_default();
    let charset = st.charset.clone();
    let decode = move |bytes: &[u8]| -> String {
        let Some(cs) = &charset else { return String::new() };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        aerugo_formats::text::decode(&bytes[..end], cs)
            .iter()
            .filter_map(|t| match t {
                aerugo_formats::text::Token::Char(c) => Some(*c),
                _ => None,
            })
            .collect()
    };
    let lockit = |n: usize| -> String {
        lockit_lines.get(n).map(|l| String::from_utf8_lossy(l).into_owned()).unwrap_or_default()
    };
    // (The play time's word, LocKit 0x52, is in the game's code: 647f30 then 645f30.)
    let play_time = decode(lockit_lines.get(0x52).map(Vec::as_slice).unwrap_or_default());
    let macrodic = st.texts.macrodic.clone();
    let player = event.player_position().unwrap_or([0.0; 3]);
    let language = st.language_type.unwrap_or(1);
    let place = |p: u16| {
        let name = aerugo_sim::main_menu::place_name(macrodic.as_deref().unwrap_or_default(), p, image);
        (decode(&name), aerugo_sim::saveload::picture(p, player, language))
    };
    let name = |b: &[u8]| decode(b);
    let words = Words { lockit: &lockit, play_time, place: &place, name: &name };
    f(&words)
}

impl SaveScreen {
    /// The screen for a menu mode: a save sphere's (the game saved into a file of the remaster's form first) or the
    /// load's.
    pub fn open(vfs: &Vfs, event: &mut aerugo_sim::field::Event, save: bool) -> Option<SaveScreen> {
        let mode = if save { Mode::Save } else { Mode::Load };
        Self::open_mode(vfs, event, mode)
    }

    /// The screen for a menu mode or for 01c5's Al Bhed mode (the live file given: [1597f70]).
    pub fn open_mode(vfs: &Vfs, event: &mut aerugo_sim::field::Event, mode: Mode) -> Option<SaveScreen> {
        let save = mode == Mode::Save;
        let swf = match vfs
            .read(PATH)
            .map_err(|e| e.to_string())
            .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
        {
            Ok(s) => s,
            Err(e) => {
                log::error!("GAP: the save screen's movie {PATH} did not read: {e}");
                return None;
            }
        };
        let movie: Arc<Movie> = Movie::new(PATH, swf);
        let view = SaveLoadView::new(movie)?;
        let data = if save {
            event.saves_music();
            event.state.globals.save_counter = event.state.globals.save_counter.saturating_add(1);
            let counter = event.state.globals.save_counter;
            let lang = event.state.language_type.unwrap_or(0) as u8;
            event.save().export_steam(counter, lang, &event.state.globals.menu_party)
        } else if mode == Mode::AlbhedRead {
            event.state.globals.autosave.file.clone()
        } else {
            Vec::new()
        };
        let screen = with_words(event, |w| SaveLoad::open(mode, data, view, w));
        Some(SaveScreen { screen })
    }

    /// A game step of the screen; its sounds played through the field, its end.
    pub fn step(
        &mut self,
        event: &mut aerugo_sim::field::Event,
        (held, stick): (u16, [f32; 2]),
    ) -> Option<Ended> {
        let mut files = Folder(aerugo_platform::saves_dir());
        let language = event.state.language_type.unwrap_or(1) as u8;
        let check = |d: &[u8]| aerugo_sim::save::SaveGame::import_steam(aerugo_formats::Game::Ffx, d).is_ok();
        // isNeedRenamePlayer: a file of another language type.
        let rename = move |l: u8| l != language;
        let asks =
            with_words(event, |w| self.screen.step(Pad { held, stick }, &mut files, w, &check, &rename));
        let mut ended = None;
        for a in asks {
            match a {
                SaveLoadAsk::Play(n) => event.state.sound.play_simple_pub(n as i32 | i32::MIN, 0x3f, 0x7f),
                SaveLoadAsk::Closed { loaded } => {
                    ended = Some(loaded.map_or(Ended::Closed, Ended::Load));
                }
                // 6efd10: the live file's word, [1325ac4] (025d's letters) and [1325b8c] (0235's).
                SaveLoadAsk::Primers(w) => {
                    let file = &mut event.state.globals.autosave.file;
                    if let Some(b) = file.get_mut(aerugo_sim::field::albhed_read::FILE_PRIMERS..)
                        && b.len() >= 4
                    {
                        b[..4].copy_from_slice(&w.to_le_bytes());
                    }
                    event.state.workers.sys.al_bhed_letters = w as i32;
                    event.state.primers_loaded = Some(w as i32);
                }
                // 6efcd0 / 6efde0: 648540(3) (with no letters known, the live file's music and texture video),
                // the result, the end for the main loop.
                SaveLoadAsk::AlbhedEnded { read } => {
                    let image = event
                        .state
                        .globals
                        .autosave
                        .file
                        .get(aerugo_sim::save::STEAM_HEADER_SIZE..)
                        .map(<[u8]>::to_vec);
                    if let Some(image) = image {
                        event.loaded(&image);
                    }
                    event.state.globals.albhed_read.ended(read);
                    ended = Some(Ended::AlbhedEnded);
                }
            }
        }
        ended
    }
}
