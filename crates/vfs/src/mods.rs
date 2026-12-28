//! Mods: files laid over the game's, which stay as they are. Each folder and each `.zip` file in a `mods` folder is a mod;
//! they apply in the order of their names (a later one wins), and one whose name starts with `_` or `.` is off.
//!
//! A file in a mod stands for the game file at the same path, `ffx_data/gamedata/ps3data/chr/pc/c001/…`. Folders around that
//! are passed over, and the folders before a name may be left out as long as one file of the game only fits. So mods made for
//! the original's file loader (`data/mods`) work as they are.
//!
//! A file in a common format stands for the game's of the same name with its own ending: `x.png` for `x.dds.phyre`, `x.glb`
//! for `x.dae.phyre`, `x.csv` for the table `x.bin`; `<bank>.fsb/<sample>.wav` for one sample of a sound bank. What those are
//! made into is not this crate's matter (see [`Convert`]). A table changes in every language the game has it in, unless the
//! language's folder stands before it; `monsters.csv` changes the files of all the monsters.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::vbf::{normalize_path, read_exact_at};

/// The folders all of the game's paths start with: below one of them a file may be new.
const ROOTS: [&str; 5] = ["ffx_data", "ffx-2_data", "ffx_ps2", "ffx-2_ps2", "metamenu"];
/// The endings of common formats and those of the game's files they stand for.
const STANDS_FOR: [(&str, &str); 5] =
    [("png", ".dds.phyre"), ("dds", ".dds.phyre"), ("glb", ".dae.phyre"), ("glb", ".mgrp"), ("csv", ".bin")];
const SOUNDS: [&str; 2] = ["wav", "ogg"];
const BANK: &str = ".fsb";
/// The table that stands for every monster's file, and what those have in their paths.
const MONSTERS: &str = "monsters.csv";
const MONSTER_FILES: &str = "/battle/mon/";

/// A file of a mod: on the disk or in a zip.
#[derive(Debug, Clone)]
pub enum Source {
    Disk(PathBuf),
    Zip { of: Arc<PathBuf>, archive: zip::ZipArchive<Shared>, index: usize, size: u64 },
}

/// A file several readers use at once, each at a place of its own.
#[derive(Debug, Clone)]
pub struct Shared {
    file: Arc<File>,
    len: u64,
    at: u64,
}

impl Read for Shared {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = (out.len() as u64).min(self.len.saturating_sub(self.at)) as usize;
        read_exact_at(&self.file, &mut out[..n], self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Shared {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = at.ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

impl Source {
    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        match self {
            Source::Disk(p) => std::fs::read(p),
            Source::Zip { archive, index, size, .. } => {
                let mut archive = archive.clone();
                let mut entry = archive.by_index(*index).map_err(std::io::Error::other)?;
                // (The size is the file's own word: no more than that is taken, and nothing is set aside for it.)
                let mut out = Vec::new();
                entry.by_ref().take(*size).read_to_end(&mut out)?;
                Ok(out)
            }
        }
    }

    /// Part of the file (of a compressed one in a zip, everything before it is read too).
    pub fn read_range(&self, start: u64, len: u64) -> std::io::Result<Vec<u8>> {
        let mut out = Vec::new();
        match self {
            Source::Disk(p) => {
                let mut f = File::open(p)?;
                f.seek(SeekFrom::Start(start))?;
                f.take(len).read_to_end(&mut out)?;
            }
            Source::Zip { archive, index, .. } => {
                let mut archive = archive.clone();
                if archive.by_index(*index).map_err(std::io::Error::other)?.compression()
                    == zip::CompressionMethod::Stored
                {
                    let mut f = archive.by_index_seek(*index).map_err(std::io::Error::other)?;
                    f.seek(SeekFrom::Start(start))?;
                    f.take(len).read_to_end(&mut out)?;
                } else {
                    let mut f = archive.by_index(*index).map_err(std::io::Error::other)?;
                    std::io::copy(&mut f.by_ref().take(start), &mut std::io::sink())?;
                    f.take(len).read_to_end(&mut out)?;
                }
            }
        }
        Ok(out)
    }

    pub fn len(&self) -> Option<u64> {
        match self {
            Source::Disk(p) => std::fs::metadata(p).ok().map(|m| m.len()),
            Source::Zip { size, .. } => Some(*size),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == Some(0)
    }

    /// The disk file it is, or is in.
    pub fn file(&self) -> &Path {
        match self {
            Source::Disk(p) => p,
            Source::Zip { of, .. } => of,
        }
    }
}

/// One mod found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mod {
    pub name: String,
    pub path: PathBuf,
    /// How many of its files stand for something in the game, and those that do not.
    pub used: usize,
    pub unused: Vec<String>,
}

/// A file in a common format that changes one of the game's.
#[derive(Debug, Clone)]
pub struct Change {
    /// Its name without folders, in lower case.
    pub name: String,
    /// The mod it comes from.
    pub from: Arc<str>,
    pub source: Source,
}

/// What the mods lay over the game.
#[derive(Debug, Default)]
pub struct Mods {
    /// In the order they apply.
    pub list: Vec<Mod>,
    files: HashMap<String, Source>,
    changes: HashMap<String, Vec<Change>>,
}

/// Makes a changed game file out of the game's own and the files that change it.
pub trait Convert: std::fmt::Debug + Send + Sync {
    /// `base` is the file as it would be without the changes; they are in the order the mods apply.
    fn convert(&self, path: &str, base: &[u8], changes: &[(&Change, Vec<u8>)]) -> Result<Vec<u8>, String>;
}

/// The game's files by name, to find which one a mod's stands for.
#[derive(Debug, Default)]
pub struct Names<'a> {
    paths: std::collections::HashSet<&'a str>,
    by_name: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Names<'a> {
    /// From normalized paths.
    pub fn new(paths: impl Iterator<Item = &'a str>) -> Names<'a> {
        let mut out = Names::default();
        for p in paths {
            if out.paths.insert(p) {
                out.by_name.entry(p.rsplit('/').next().unwrap_or(p)).or_default().push(p);
            }
        }
        out
    }

    /// The one path that ends as `parts` do, as many of them as any does (none: no file of the name; else how many fit). Of
    /// one in each of the two games, FFX's.
    fn ending(&self, parts: &[&str]) -> Option<Result<&'a str, usize>> {
        let all = self.by_name.get(parts.last()?)?;
        let fits = |p: &str| parts.iter().rev().zip(p.rsplit('/')).take_while(|(a, b)| *a == b).count();
        let best = all.iter().map(|p| fits(p)).max()?;
        let of: Vec<&str> = all.iter().copied().filter(|p| fits(p) == best).collect();
        let ffx: Vec<&str> = of
            .iter()
            .copied()
            .filter(|p| !p.starts_with("ffx-2_") && !p.starts_with("ffx_ps2/ffx2/"))
            .collect();
        match (&of[..], &ffx[..]) {
            ([one], _) | (_, [one]) => Some(Ok(one)),
            _ => Some(Err(of.len())),
        }
    }
}

impl Names<'_> {
    /// The paths that end as `parts` do and differ only in their language's folder.
    fn in_every_language(&self, parts: &[&str]) -> Option<Vec<String>> {
        let all = self.by_name.get(parts.last()?)?;
        let fits = |p: &str| parts.iter().rev().zip(p.rsplit('/')).take_while(|(a, b)| *a == b).count();
        let best = all.iter().map(|p| fits(p)).max()?;
        let is_language = |f: &str| f.trim_start_matches("new_").len() == 4 && f.ends_with("pc");
        let without = |p: &str| p.split('/').filter(|f| !is_language(f)).collect::<Vec<_>>().join("/");
        let mut of: Vec<&str> = all.iter().copied().filter(|p| fits(p) == best).collect();
        of.sort_unstable();
        // (The two games have tables of the same names: a name alone means FFX's.)
        if best == 1 {
            of.retain(|p| p.starts_with("ffx_ps2/ffx/"));
        }
        let first = without(of.first()?);
        of.iter().all(|p| without(p) == first).then(|| of.into_iter().map(str::to_owned).collect())
    }
}

/// Where a mod's file goes.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    /// It is this file of the game.
    File(String),
    /// It changes these files of the game.
    Change(Vec<String>),
    /// So many files of the game have the name.
    Unclear(usize),
    Nowhere,
}

/// `rel`: the file's normalized path in the mod.
fn place(rel: &str, game: &Names<'_>) -> Place {
    let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
    let Some(&name) = parts.last() else { return Place::Nowhere };
    // Its whole path, whatever folders are around it.
    let whole =
        |parts: &[&str]| (0..parts.len()).map(|k| parts[k..].join("/")).find(|p| game.paths.contains(&**p));
    if let Some(p) = whole(&parts) {
        return Place::File(p);
    }
    let folders = &parts[..parts.len() - 1];
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut unclear = 0;
    let mut try_name = |parts: &[&str]| -> Option<String> {
        whole(parts).or_else(|| match game.ending(parts)? {
            Ok(p) => Some(p.to_owned()),
            Err(n) => {
                unclear = n;
                None
            }
        })
    };
    // A sound in a bank's folder.
    if SOUNDS.contains(&ending) {
        let bank = folders.last().map(|b| format!("{}{BANK}", b.trim_end_matches(BANK)));
        if let Some(bank) = bank {
            let mut path = folders.to_vec();
            path.pop();
            path.push(&bank);
            if let Some(p) = try_name(&path) {
                return Place::Change(vec![p]);
            }
        }
    }
    if name == MONSTERS {
        let own =
            |p: &&&str| p.contains(MONSTER_FILES) && p.ends_with(".bin") && p.starts_with("ffx_ps2/ffx/");
        let mut all: Vec<String> = game.paths.iter().filter(own).map(|p| (*p).to_owned()).collect();
        all.sort();
        return if all.is_empty() { Place::Nowhere } else { Place::Change(all) };
    }
    if ending == "csv" {
        let mut path = folders.to_vec();
        let named = format!("{stem}.bin");
        path.push(&named);
        if let Some(all) = whole(&path).map(|p| vec![p]).or_else(|| game.in_every_language(&path)) {
            return Place::Change(all);
        }
    }
    // A common format for the game's own.
    for (_, own) in STANDS_FOR.iter().filter(|(e, _)| *e == ending) {
        let named = format!("{}{own}", stem.trim_end_matches(".dds"));
        let mut path = folders.to_vec();
        path.push(&named);
        if let Some(p) = try_name(&path) {
            return Place::Change(vec![p]);
        }
    }
    // A file of the game by its last folders, or a new one below the game's.
    if let Some(p) = try_name(&parts) {
        return Place::File(p);
    }
    if let Some(k) = parts[..parts.len() - 1].iter().position(|p| ROOTS.contains(p)) {
        return Place::File(parts[k..].join("/"));
    }
    if unclear > 0 { Place::Unclear(unclear) } else { Place::Nowhere }
}

/// The folders called `mods` or `mod` (whatever their case) in `dir`, and the original file loader's in its `data`.
pub fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let named = |dir: &Path| -> Vec<PathBuf> {
        let is = |p: &PathBuf| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
            matches!(name.as_deref(), Some("mods" | "mod")) && p.is_dir()
        };
        let mut all: Vec<PathBuf> =
            std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(is).collect();
        all.sort();
        all
    };
    let mut out = named(&dir.join("data"));
    out.extend(named(dir));
    out
}

impl Mods {
    /// The mods in these folders. Of the original loader's folder, whose files lie in it without a mod's folder, the whole is
    /// one mod; so are the files lying loose in any other.
    pub fn scan(folders: &[PathBuf], game: &Names<'_>) -> Mods {
        let mut mods = Mods::default();
        for folder in folders {
            let mut entries: Vec<PathBuf> =
                std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            entries.sort_by_key(|p| (name(p).to_lowercase(), name(p)));
            entries.retain(|p| !name(p).starts_with(['_', '.']));
            let is_zip = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            let is_root = |p: &Path| ROOTS.contains(&name(p).to_ascii_lowercase().as_str());
            // What lies loose goes first: a mod's folder or zip wins over it.
            let (loose, apart): (Vec<_>, Vec<_>) =
                entries.into_iter().partition(|p| if p.is_dir() { is_root(p) } else { !is_zip(p) });
            let mut files = Vec::new();
            for p in loose {
                list(&p, &name(&p), &mut files);
            }
            if !files.is_empty() {
                mods.add(&format!("{} (loose files)", name(folder)), folder, files, game);
            }
            for p in apart {
                let mut files = Vec::new();
                if p.is_dir() {
                    list(&p, "", &mut files);
                } else if let Err(e) = list_zip(&p, &mut files) {
                    log::error!("mods: {} cannot be read: {e}", p.display());
                    continue;
                }
                mods.add(&name(&p), &p, files, game);
            }
        }
        for m in &mods.list {
            log::info!("mods: {}: {} files used, {} not", m.name, m.used, m.unused.len());
            for u in m.unused.iter().take(20) {
                log::info!("mods: {}: not used: {u}", m.name);
            }
        }
        mods
    }

    fn add(&mut self, name: &str, path: &Path, files: Vec<(String, Source)>, game: &Names<'_>) {
        let from: Arc<str> = name.into();
        let mut m = Mod { name: name.to_owned(), path: path.to_owned(), used: 0, unused: Vec::new() };
        let mut placed: Vec<(Place, String, Source)> =
            files.into_iter().map(|(rel, s)| (place(&normalize_path(&rel), game), rel, s)).collect();
        placed.sort_by(|a, b| a.1.cmp(&b.1));
        // Whole files first: the same mod's changes are made to them, and what earlier mods changed is gone with theirs.
        for (to, _, source) in &placed {
            if let Place::File(p) = to {
                self.changes.remove(p);
                self.files.insert(p.clone(), source.clone());
                m.used += 1;
            }
        }
        for (to, rel, source) in placed {
            match to {
                Place::File(_) => {}
                Place::Change(paths) => {
                    let name = rel.rsplit(['/', '\\']).next().unwrap_or(&rel).to_lowercase();
                    let change = Change { name, from: from.clone(), source };
                    for p in paths {
                        self.changes.entry(p).or_default().push(change.clone());
                    }
                    m.used += 1;
                }
                Place::Unclear(n) => {
                    m.unused.push(format!(
                        "{rel} ({n} files of the game have this name: put its folder before it)"
                    ));
                }
                Place::Nowhere => m.unused.push(rel),
            }
        }
        self.list.push(m);
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.changes.is_empty()
    }

    /// The file a mod has at a normalized path.
    pub fn file(&self, norm: &str) -> Option<&Source> {
        self.files.get(norm)
    }

    /// The files that change the one at a normalized path, in the order the mods apply.
    pub fn changes(&self, norm: &str) -> &[Change] {
        self.changes.get(norm).map_or(&[], Vec::as_slice)
    }

    /// The normalized paths of the files the mods have whole.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }
}

/// The files of `at` (a file, or a folder and those in it) by their path in the mod, which starts with `rel`.
fn list(at: &Path, rel: &str, out: &mut Vec<(String, Source)>) {
    if !at.is_dir() {
        out.push((rel.to_owned(), Source::Disk(at.to_owned())));
        return;
    }
    let entries = match std::fs::read_dir(at) {
        Ok(e) => e,
        Err(e) => return log::error!("mods: {}: {e}", at.display()),
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        list(&e.path(), &if rel.is_empty() { name } else { format!("{rel}/{name}") }, out);
    }
}

fn list_zip(path: &Path, out: &mut Vec<(String, Source)>) -> std::io::Result<()> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let archive =
        zip::ZipArchive::new(Shared { file: Arc::new(file), len, at: 0 }).map_err(std::io::Error::other)?;
    let of = Arc::new(path.to_owned());
    let mut read = archive.clone();
    for index in 0..archive.len() {
        let entry = read.by_index_raw(index).map_err(std::io::Error::other)?;
        if entry.is_file() {
            let source = Source::Zip { of: of.clone(), archive: archive.clone(), index, size: entry.size() };
            let name = entry.name().map_err(std::io::Error::other)?.into_owned();
            out.push((name, source));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const GAME: [&str; 10] = [
        "ffx_data/gamedata/ps3data/chr/pc/c001/tex/d3d11/body.dds.phyre",
        "ffx_data/gamedata/ps3data/chr/pc/c002/tex/d3d11/body.dds.phyre",
        "ffx_data/gamedata/ps3data/chr/pc/c001/mdl/d3d11/c001.dae.phyre",
        "ffx_data/gamedata/ps3data/sound_pc/sfx/us/0001.fsb",
        "ffx_ps2/ffx/master/new_uspc/battle/kernel/command.bin",
        "ffx_data/gamedata/ps3data/savedataicons/185.png",
        "ffx_ps2/ffx/master/jppc/battle/kernel/command.bin",
        "ffx_ps2/ffx2/master/jppc/battle/kernel/command.bin",
        "ffx_ps2/ffx/master/jppc/battle/mon/_m001/m001.bin",
        "ffx_ps2/ffx/master/jppc/battle/mon/_m002/m002.bin",
    ];

    #[test]
    fn where_files_go() {
        let game = Names::new(GAME.into_iter());
        let at = |rel: &str| place(rel, &game);
        let file = |p: &str| Place::File(p.into());
        let change = |p: &str| Place::Change(vec![p.into()]);
        // The original loader's shape, with folders around it too; a new file below the game's folders.
        assert_eq!(at(GAME[0]), file(GAME[0]));
        assert_eq!(at(&format!("pack/data/mods/{}", GAME[3])), file(GAME[3]));
        assert_eq!(at("ffx_data/gamedata/new.webm"), file("ffx_data/gamedata/new.webm"));
        // Common formats.
        assert_eq!(at(&GAME[0].replace(".dds.phyre", ".png")), change(GAME[0]));
        assert_eq!(at(&GAME[0].replace(".phyre", "")), change(GAME[0]));
        assert_eq!(at("c001.glb"), change(GAME[2]));
        // A table in every language, or in one; all the monsters.
        assert_eq!(at("balance/command.csv"), Place::Change(vec![GAME[6].into(), GAME[4].into()]));
        assert_eq!(at("new_uspc/battle/kernel/command.csv"), change(GAME[4]));
        assert_eq!(at("monsters.csv"), Place::Change(vec![GAME[8].into(), GAME[9].into()]));
        assert_eq!(at("0001.fsb/voice_1.wav"), change(GAME[3]));
        assert_eq!(at("0001/voice_1.wav"), change(GAME[3]));
        // The game's own pictures in a common format are files of their own.
        assert_eq!(at(GAME[5]), file(GAME[5]));
        // A short name fits one file only, or its folders say which.
        assert_eq!(at("body.png"), Place::Unclear(2));
        assert_eq!(at("c002/tex/d3d11/body.png"), change(GAME[1]));
        assert_eq!(at("c001.dae.phyre"), file(GAME[2]));
        // Of one in each game, FFX's.
        let both = Names::new(["ffx-2_data/x/a.dds.phyre", "ffx_data/x/a.dds.phyre"].into_iter());
        assert_eq!(place("a.png", &both), change("ffx_data/x/a.dds.phyre"));
        assert_eq!(place("ffx-2_data/x/a.png", &both), change("ffx-2_data/x/a.dds.phyre"));
        assert_eq!(at("readme.txt"), Place::Nowhere);
    }

    #[test]
    fn folders_and_zips_in_the_order_of_their_names() {
        let dir = std::env::temp_dir().join(format!("aerugo-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |p: &str, d: &[u8]| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, d).unwrap();
        };
        put("MODS/10-first/new_uspc/battle/kernel/command.bin", b"first");
        put("MODS/10-first/c001/tex/d3d11/body.png", b"first picture");
        put("MODS/_off/new_uspc/battle/kernel/command.bin", b"off");
        put("MODS/0001/a.wav", b"loose sound's folder is a mod");
        put(&format!("data/mods/{}", GAME[0]), b"the original loader's");
        let mut z = zip::ZipWriter::new(File::create(dir.join("MODS/20-second.ZIP")).unwrap());
        let how = zip::write::SimpleFileOptions::default();
        for (n, m, d) in [
            ("new_uspc/battle/kernel/command.bin", zip::CompressionMethod::Stored, &b"second, stored"[..]),
            ("c001/tex/d3d11/body.png", zip::CompressionMethod::Deflated, b"second picture"),
        ] {
            z.start_file(n, how.compression_method(m)).unwrap();
            z.write_all(d).unwrap();
        }
        z.finish().unwrap();

        let folders = folders_in(&dir);
        assert_eq!(folders, [dir.join("data/mods"), dir.join("MODS")]);
        let mods = Mods::scan(&folders, &Names::new(GAME.into_iter()));
        let names: Vec<&str> = mods.list.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["mods (loose files)", "0001", "10-first", "20-second.ZIP"]);
        let command = mods.file(GAME[4]).unwrap();
        assert_eq!(command.read().unwrap(), b"second, stored");
        assert_eq!(command.read_range(8, 3).unwrap(), b"sto");
        assert_eq!(mods.file(GAME[0]).unwrap().read().unwrap(), b"the original loader's");
        let pictures: Vec<Vec<u8>> = mods.changes(GAME[0]).iter().map(|c| c.source.read().unwrap()).collect();
        assert_eq!(pictures, [&b"first picture"[..], b"second picture"]);
        assert_eq!(mods.changes(GAME[0])[1].source.read_range(7, 100).unwrap(), b"picture");
        std::fs::remove_dir_all(dir).ok();
    }
}
