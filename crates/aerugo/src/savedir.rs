//! Where the saves of FINAL FANTASY X are: the original game's own folder, so that both play on from the same files, and
//! Aerugo's own only when that cannot be found or written, in a portable copy, or when the player asks for it.
//!
//! The original keeps them in the user's documents, `SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X`, as
//! `ffx_000` (the autosave) to `ffx_199`. Under Proton those documents are in the game's prefix
//! (`steamapps/compatdata/359870/pfx`) of the Steam library it is installed in.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use aerugo_vfs::install::{STEAM_APP_ID, steam_libraries, steam_roots};

/// The files there can be: the autosave and those of the save spheres.
pub const FILES: usize = 200;
/// The one with the autosave.
pub const AUTOSAVE: usize = 0;
/// The copy of the original's saves, made in Aerugo's folder before the first write among them.
const BACKUP: &str = "backup of the original's saves";

pub fn name(n: usize) -> String {
    format!("ffx_{n:03}")
}

/// The game's folder among some documents.
fn below(documents: &Path) -> PathBuf {
    ["SQUARE ENIX", "FINAL FANTASY X&X-2 HD Remaster", "FINAL FANTASY X"]
        .iter()
        .fold(documents.to_path_buf(), |p, r| p.join(r))
}

/// The documents folders the original may use, the likeliest first.
fn documents(game: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        out.extend(aerugo_platform::documents_dir());
        return out;
    }
    // Proton: the library the game is in, then every other (a game moved to another one can leave its prefix behind).
    let mut steamapps: Vec<PathBuf> = Vec::new();
    steamapps.extend(game.and_then(|g| g.parent()?.parent()).map(Path::to_path_buf));
    for root in steam_roots() {
        steamapps.extend(steam_libraries(&root).into_iter().map(|l| l.join("steamapps")));
    }
    for s in steamapps {
        let user = s.join(format!("compatdata/{STEAM_APP_ID}/pfx/drive_c/users/steamuser"));
        // (Prefixes of older Protons have the second.)
        out.extend([user.join("Documents"), user.join("My Documents")]);
    }
    // Wine without Proton has the user's own documents.
    out.extend(aerugo_platform::documents_dir());
    let mut seen = Vec::new();
    out.retain(|p| {
        let c = p.canonicalize();
        c.is_ok_and(|c| {
            !seen.contains(&c) && {
                seen.push(c);
                true
            }
        })
    });
    out
}

/// When the last save in a folder was written (none without a save).
fn last_save(dir: &Path) -> Option<SystemTime> {
    (0..FILES).filter_map(|n| std::fs::metadata(dir.join(name(n))).ok()?.modified().ok()).max()
}

/// The original's save folder among these documents: the one saved into last, else one that is there, else the place where
/// the original would make it.
fn choose(documents: &[PathBuf]) -> Option<PathBuf> {
    let folders: Vec<PathBuf> = documents.iter().map(|d| below(d)).collect();
    let used = folders.iter().filter_map(|f| Some((last_save(f)?, f))).max_by_key(|(t, _)| *t);
    if let Some((_, f)) = used {
        return Some(f.clone());
    }
    if let Some(f) = folders.iter().find(|f| f.is_dir()) {
        return Some(f.clone());
    }
    // (The user's own documents say nothing on Linux: only a prefix of the game does.)
    documents
        .iter()
        .position(|d| cfg!(windows) || d.components().any(|c| c.as_os_str() == "compatdata"))
        .map(|k| folders[k].clone())
}

/// The original's save folder for the game installed in `game`, whether it can be written or not.
pub fn original(game: Option<&Path>) -> Option<PathBuf> {
    choose(&documents(game))
}

/// Choose the folder the game saves into and loads from: the original's, unless `own` or the app is portable.
pub fn select(game: Option<&Path>, own: bool) {
    let dir = if own || aerugo_platform::portable() { None } else { original(game) };
    let dir = dir.filter(|d| match aerugo_platform::writable(d) {
        Ok(()) => true,
        Err(e) => {
            log::warn!(
                "the original's save folder {} cannot be written ({e}): Aerugo's own is used",
                d.display()
            );
            false
        }
    });
    aerugo_platform::set_saves_dir(dir);
    log::info!("saves: {}", aerugo_platform::saves_dir().display());
}

/// To be called before a save is written: the original's saves are copied into Aerugo's folder once, before the first
/// write among them.
pub fn before_write() {
    let (dir, own) = (aerugo_platform::saves_dir(), aerugo_platform::own_saves_dir());
    let backup = aerugo_platform::user_dir().join(BACKUP);
    if dir == own || backup.exists() {
        return;
    }
    match copy_all(&dir, &backup) {
        Ok(n) => log::info!("{n} saves of the original copied to {}", backup.display()),
        Err(e) => log::error!("the original's saves were not copied to {}: {e}", backup.display()),
    }
}

pub fn copy_all(from: &Path, to: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut copied = 0;
    for n in 0..FILES {
        let file = from.join(name(n));
        if file.is_file() {
            copy(&file, &to.join(name(n)))?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// A file copied with its date (the load screen shows it).
pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::write(to, std::fs::read(from)?)?;
    let written = std::fs::metadata(from)?.modified()?;
    std::fs::File::options().write(true).open(to)?.set_modified(written)
}

/// The saves in Aerugo's own folder that the folder in use does not have.
pub fn left_behind() -> Vec<PathBuf> {
    missing(&aerugo_platform::own_saves_dir(), &aerugo_platform::saves_dir())
}

fn missing(own: &Path, dir: &Path) -> Vec<PathBuf> {
    if own == dir {
        return Vec::new();
    }
    let read = |d: &Path, n: usize| std::fs::read(d.join(name(n))).ok();
    let there: std::collections::HashSet<Vec<u8>> = (0..FILES).filter_map(|n| read(dir, n)).collect();
    (0..FILES)
        .filter(|&n| read(own, n).is_some_and(|d| !there.contains(&d)))
        .map(|n| own.join(name(n)))
        .collect()
}

/// What [`bring_over`] did: how many saves were copied, and how many found no free number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brought {
    pub copied: usize,
    pub no_room: usize,
}

/// Copy the saves of Aerugo's own folder into the one in use, each under its number or, where that is taken, the next free
/// one after the last: nothing there is written over, and Aerugo's own stay.
pub fn bring_over() -> std::io::Result<Brought> {
    before_write();
    bring(&aerugo_platform::own_saves_dir(), &aerugo_platform::saves_dir())
}

fn bring(own: &Path, dir: &Path) -> std::io::Result<Brought> {
    let mut out = Brought { copied: 0, no_room: 0 };
    let files = missing(own, dir);
    std::fs::create_dir_all(dir)?;
    let free = |n: usize| n != AUTOSAVE && !dir.join(name(n)).exists();
    let number = |f: &Path| f.file_name()?.to_str()?.strip_prefix("ffx_")?.parse::<usize>().ok();
    let mut later = Vec::new();
    for f in files {
        match number(&f).filter(|&n| free(n)) {
            Some(n) => {
                copy(&f, &dir.join(name(n)))?;
                out.copied += 1;
            }
            None => later.push(f),
        }
    }
    for f in later {
        let after = (1..FILES).rev().find(|&n| !free(n)).map_or(1, |n| n + 1);
        match (after..FILES).chain(1..after).find(|&n| free(n)) {
            Some(n) => {
                copy(&f, &dir.join(name(n)))?;
                out.copied += 1;
            }
            None => out.no_room += 1,
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aerugo-savedir-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_folder_saved_into_last_is_the_games() {
        let d = folder("choose");
        let (prefix, home) = (d.join("compatdata/359870/pfx/Documents"), d.join("home/Documents"));
        std::fs::create_dir_all(&prefix).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let all = [home.clone(), prefix.clone()];
        // Nothing saved yet: where the original would save.
        let expected = if cfg!(windows) { &home } else { &prefix };
        assert_eq!(choose(&all).as_ref(), Some(&below(expected)));
        assert_eq!(choose(&[]), None);
        // A folder that is there, then one with saves.
        std::fs::create_dir_all(below(&home)).unwrap();
        assert_eq!(choose(&all), Some(below(&home)));
        std::fs::create_dir_all(below(&prefix)).unwrap();
        std::fs::write(below(&prefix).join("ffx_004"), b"x").unwrap();
        assert_eq!(choose(&all), Some(below(&prefix)));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn saves_are_brought_over_without_writing_over_any() {
        let (own, dir) = (folder("own"), folder("dir"));
        for (n, text) in [(0, "own autosave"), (1, "both"), (2, "own 2"), (7, "own 7")] {
            std::fs::write(own.join(name(n)), text).unwrap();
        }
        for (n, text) in [(0, "autosave"), (1, "both"), (2, "original 2")] {
            std::fs::write(dir.join(name(n)), text).unwrap();
        }
        assert_eq!(missing(&own, &dir).len(), 3);
        assert_eq!(bring(&own, &dir).unwrap(), Brought { copied: 3, no_room: 0 });
        let read = |n| std::fs::read_to_string(dir.join(name(n))).unwrap();
        assert_eq!((read(0), read(1), read(2)), ("autosave".into(), "both".into(), "original 2".into()));
        assert_eq!((read(7), read(8), read(9)), ("own 7".into(), "own autosave".into(), "own 2".into()));
        // Once more: nothing is left to bring.
        assert_eq!(bring(&own, &dir).unwrap(), Brought { copied: 0, no_room: 0 });
        assert_eq!(copy_all(&dir, &own.join("backup")).unwrap(), 6);
        std::fs::remove_dir_all(own).ok();
        std::fs::remove_dir_all(dir).ok();
    }
}
