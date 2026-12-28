//! The virtual file system: an ordered stack of sources (the mods, a loose override folder, then archives),
//! looked up with case-insensitive, slash-normalized paths.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use thiserror::Error;

use crate::install::{ArchiveId, Install};
use crate::lang::{Language, localized_candidates};
use crate::mods::{Change, Convert, Mods, Names};
use crate::vbf::{VbfArchive, VbfError, normalize_path};

#[derive(Debug, Error)]
pub enum VfsError {
    #[error(transparent)]
    Archive(#[from] VbfError),
    #[error("I/O error on {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("file not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone)]
enum Source {
    /// A folder's files by their normalized path in it, listed when it is mounted (asking the disk for each path takes a
    /// look through every folder on the way).
    Loose(Arc<HashMap<String, PathBuf>>),
    Archive {
        id: Option<ArchiveId>,
        archive: Arc<VbfArchive>,
    },
}

/// Where a file was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Loose(PathBuf),
    Archive(Option<ArchiveId>),
}

/// Ordered set of file sources. Earlier sources win. Cloning shares the mounted archives.
#[derive(Debug, Default, Clone)]
pub struct Vfs {
    /// Looked into before the sources.
    mods: Arc<Mods>,
    convert: Option<Arc<dyn Convert>>,
    sources: Vec<Source>,
    kept: Arc<Kept>,
}

/// What was read lately is kept, for the game asks for the same files over and over (a sound bank for each of its sounds, a
/// shader for each model that has it), and several threads at once: whoever comes second waits for the first.
#[derive(Debug, Default)]
struct Kept {
    files: Mutex<Files>,
    read: Condvar,
}

#[derive(Debug, Default)]
struct Files {
    /// By path (and part): none while someone reads it.
    entries: HashMap<String, Option<File>>,
    /// The bytes kept, without and with those read ahead.
    lately: usize,
    ahead: usize,
    clock: u64,
}

#[derive(Debug)]
struct File {
    data: Arc<[u8]>,
    used: u64,
    /// Read before it was wanted: kept until [`Vfs::forget_ahead`].
    ahead: bool,
}

/// How much is kept at most of what was read lately and of what was read ahead; larger files are not kept.
const LATELY_BYTES: usize = 96 << 20;
const AHEAD_BYTES: usize = 96 << 20;
const LARGEST_KEPT: usize = 24 << 20;

impl Kept {
    /// The file `key`: kept, or read by `read` and kept from then on.
    fn get(&self, key: &str, read: impl FnOnce() -> Result<Vec<u8>, VfsError>) -> Result<Vec<u8>, VfsError> {
        let lock = || self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let mut files = lock();
        loop {
            files.clock += 1;
            let now = files.clock;
            match files.entries.get_mut(key) {
                Some(Some(f)) => {
                    f.used = now;
                    let data = f.data.clone();
                    drop(files);
                    return Ok(data.to_vec());
                }
                Some(None) => files = self.read.wait(files).unwrap_or_else(PoisonError::into_inner),
                None => break,
            }
        }
        files.entries.insert(key.to_owned(), None);
        drop(files);
        /// Takes the mark "being read" away again, also when the read fails or panics.
        struct Reading<'a>(&'a Kept, &'a str);
        impl Drop for Reading<'_> {
            fn drop(&mut self) {
                let mut files = self.0.files.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(None) = files.entries.get(self.1) {
                    files.entries.remove(self.1);
                }
                drop(files);
                self.0.read.notify_all();
            }
        }
        let _reading = Reading(self, key);
        let data = read()?;
        if data.len() <= LARGEST_KEPT {
            lock().keep(key, &data);
        }
        Ok(data)
    }
}

impl Files {
    fn keep(&mut self, key: &str, data: &[u8]) {
        let ahead = READING_AHEAD.get() && self.ahead + data.len() <= AHEAD_BYTES;
        if ahead {
            self.ahead += data.len();
        } else {
            self.lately += data.len();
        }
        let file = File { data: data.into(), used: self.clock, ahead };
        self.entries.insert(key.to_owned(), Some(file));
        self.trim();
    }

    /// The files not used for the longest go.
    fn trim(&mut self) {
        while self.lately > LATELY_BYTES {
            let of = |e: &Option<File>| e.as_ref().filter(|f| !f.ahead).map(|f| f.used);
            let oldest = self.entries.iter().filter_map(|(k, e)| Some((of(e)?, k))).min();
            let Some(key) = oldest.map(|(_, k)| k.clone()) else { break };
            if let Some(Some(f)) = self.entries.remove(&key) {
                self.lately -= f.data.len();
            }
        }
    }

    /// Those read ahead are like the others from now on.
    fn forget_ahead(&mut self) {
        for f in self.entries.values_mut().flatten() {
            f.ahead = false;
        }
        self.lately += std::mem::take(&mut self.ahead);
        self.trim();
    }
}

thread_local! {
    static READING_AHEAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Vfs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mount the archives of an installation that are present and valid, then its effect files (the
    /// `magicFiles` folder, as loose files: `FFX/magic_0662.dll`).
    pub fn mount_install(&mut self, install: &Install) -> Result<(), VfsError> {
        for id in ArchiveId::ALL {
            if matches!(install.archive_status(id), crate::install::ArchiveStatus::Ok { .. }) {
                let archive = VbfArchive::open(install.archive_path(id))?;
                self.sources.push(Source::Archive { id: Some(id), archive: Arc::new(archive) });
            }
        }
        let magic = install.root.join("magicFiles");
        if magic.is_dir() {
            self.sources.push(Source::Loose(Arc::new(list_loose(&magic))));
        }
        Ok(())
    }

    pub fn mount_archive(&mut self, archive: VbfArchive) {
        self.sources.push(Source::Archive { id: None, archive: Arc::new(archive) });
    }

    /// Put a loose-file folder in front of everything mounted so far (developer overrides).
    pub fn mount_loose_front(&mut self, dir: impl Into<PathBuf>) {
        // (What was read before may be another file now.)
        self.kept = Arc::default();
        self.sources.insert(0, Source::Loose(Arc::new(list_loose(&dir.into()))));
    }

    /// Lay the mods in these folders over everything mounted so far; `convert` makes the changed files.
    pub fn mount_mods(&mut self, folders: &[PathBuf], convert: Arc<dyn Convert>) {
        if folders.is_empty() {
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        for s in &self.sources {
            match s {
                Source::Loose(files) => paths.extend(files.keys().cloned()),
                Source::Archive { archive, .. } => {
                    paths.extend(archive.entries().iter().map(|e| normalize_path(&e.path)));
                }
            }
        }
        self.mods = Arc::new(Mods::scan(folders, &Names::new(paths.iter().map(String::as_str))));
        self.convert = Some(convert);
        self.kept = Arc::default();
    }

    pub fn mods(&self) -> &Mods {
        &self.mods
    }

    pub fn archives(&self) -> impl Iterator<Item = (Option<ArchiveId>, &Arc<VbfArchive>)> {
        self.sources.iter().filter_map(|s| match s {
            Source::Archive { id, archive } => Some((*id, archive)),
            Source::Loose(_) => None,
        })
    }

    /// Locate a file without reading it.
    pub fn locate(&self, path: &str) -> Option<Origin> {
        let norm = normalize_path(path);
        if let Some(m) = self.mods.file(&norm) {
            return Some(Origin::Loose(m.file().to_owned()));
        }
        for s in &self.sources {
            match s {
                Source::Loose(dir) => {
                    if let Some(p) = dir.get(&norm).cloned() {
                        return Some(Origin::Loose(p));
                    }
                }
                Source::Archive { id, archive } => {
                    if archive.find(&norm).is_some() {
                        return Some(Origin::Archive(*id));
                    }
                }
            }
        }
        None
    }

    pub fn exists(&self, path: &str) -> bool {
        self.locate(path).is_some()
    }

    /// Locate the best localized variant of `path` (see [`crate::lang`]); returns the path that matched.
    pub fn locate_localized(&self, path: &str, lang: Language) -> Option<(String, Origin)> {
        localized_candidates(path, lang).into_iter().find_map(|p| self.locate(&p).map(|o| (p, o)))
    }

    /// Read the best localized variant of `path`.
    pub fn read_localized(&self, path: &str, lang: Language) -> Result<Vec<u8>, VfsError> {
        match self.locate_localized(path, lang) {
            Some((found, _)) => self.read(&found),
            None => Err(VfsError::NotFound(path.to_owned())),
        }
    }

    /// Size of a file in bytes.
    pub fn size(&self, path: &str) -> Option<u64> {
        let norm = normalize_path(path);
        if self.converted(&norm).is_some() {
            return self.read(path).ok().map(|d| d.len() as u64);
        }
        if let Some(m) = self.mods.file(&norm) {
            return m.len();
        }
        for s in &self.sources {
            match s {
                Source::Loose(dir) => {
                    if let Some(p) = dir.get(&norm).cloned() {
                        return std::fs::metadata(&p).ok().map(|m| m.len());
                    }
                }
                Source::Archive { archive, .. } => {
                    if let Some(e) = archive.find(&norm) {
                        return Some(e.size);
                    }
                }
            }
        }
        None
    }

    /// Read part of a file (from archives, only the blocks that cover it are inflated).
    pub fn read_range(&self, path: &str, start: u64, len: u64) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_path(path);
        trace_read(&norm);
        if self.converted(&norm).is_some() {
            let all = self.read(path)?;
            let a = (start as usize).min(all.len());
            let b = (start.saturating_add(len) as usize).min(all.len());
            return Ok(all[a..b].to_vec());
        }
        if let Some(m) = self.mods.file(&norm) {
            let failed = |source| VfsError::Io { path: m.file().to_owned(), source };
            return m.read_range(start, len).map_err(failed);
        }
        for s in &self.sources {
            match s {
                Source::Loose(dir) => {
                    if let Some(p) = dir.get(&norm).cloned() {
                        let file = crate::mods::Source::Disk(p);
                        return file.read_range(start, len).map_err(|source| {
                            let path = file.file().to_owned();
                            VfsError::Io { path, source }
                        });
                    }
                }
                Source::Archive { archive, .. } => {
                    if let Some(e) = archive.find(&norm) {
                        return self.kept.get(&format!("{norm}#{start}+{len}"), || {
                            let started = std::time::Instant::now();
                            let data = archive.read_range(e, start, len)?;
                            trace_every(&norm, data.len(), started);
                            Ok(data)
                        });
                    }
                }
            }
        }
        self.read(path)
    }

    /// Run `f` with every file it reads (on this thread) kept, so that whoever reads it next has it at once: for work that
    /// must not hold up the picture and can be tried out beforehand.
    pub fn reading_ahead<T>(&self, f: impl FnOnce() -> T) -> T {
        let before = READING_AHEAD.replace(true);
        let out = f();
        READING_AHEAD.set(before);
        out
    }

    /// Let go of the files read ahead (when room is needed).
    pub fn forget_ahead(&self) {
        self.kept.files.lock().unwrap_or_else(PoisonError::into_inner).forget_ahead();
    }

    /// Read a whole file.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_path(path);
        trace_read(&norm);
        self.kept.get(&norm, || {
            let started = std::time::Instant::now();
            let data = self.read_source(path, &norm)?;
            trace_every(&norm, data.len(), started);
            Ok(data)
        })
    }

    /// The changes the mods make to a file, when it is one made anew from them (a sound bank's samples are looked up one by
    /// one instead: see [`Mods::changes`]).
    fn converted(&self, norm: &str) -> Option<(&[Change], &Arc<dyn Convert>)> {
        let changes = self.mods.changes(norm);
        (!changes.is_empty() && !norm.ends_with(".fsb")).then_some(changes).zip(self.convert.as_ref())
    }

    /// The file as the mods leave it. A change that cannot be made is reported, and the file is as it would be without.
    fn read_source(&self, path: &str, norm: &str) -> Result<Vec<u8>, VfsError> {
        let base = match self.mods.file(norm) {
            Some(m) => m.read().map_err(|source| VfsError::Io { path: m.file().to_owned(), source })?,
            None => self.read_game(path, norm)?,
        };
        let Some((changes, convert)) = self.converted(norm) else { return Ok(base) };
        let mut read = Vec::new();
        for c in changes {
            match c.source.read() {
                Ok(d) => read.push((c, d)),
                Err(e) => log::error!("mods: {}: {} does not read: {e}", c.from, c.name),
            }
        }
        match convert.convert(norm, &base, &read) {
            Ok(made) => Ok(made),
            Err(e) => {
                let names: Vec<String> =
                    changes.iter().map(|c| format!("{} of {}", c.name, c.from)).collect();
                log::error!("mods: {norm} stays as it is, for {} cannot be used: {e}", names.join(", "));
                Ok(base)
            }
        }
    }

    fn read_game(&self, path: &str, norm: &str) -> Result<Vec<u8>, VfsError> {
        for s in &self.sources {
            match s {
                Source::Loose(dir) => {
                    if let Some(p) = dir.get(norm).cloned() {
                        return std::fs::read(&p).map_err(|source| VfsError::Io { path: p, source });
                    }
                }
                Source::Archive { archive, .. } => {
                    if let Some(e) = archive.find(norm) {
                        return Ok(archive.read(e)?);
                    }
                }
            }
        }
        Err(VfsError::NotFound(path.to_owned()))
    }
}

/// The files in a folder and the folders in it, by their normalized path.
fn list_loose(dir: &Path) -> HashMap<String, PathBuf> {
    let mut files = HashMap::new();
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(e) => e,
            Err(e) => {
                log::warn!("{}: {e}", folder.display());
                continue;
            }
        };
        for entry in entries.flatten() {
            let name = normalize_path(&format!("{prefix}{}", entry.file_name().to_string_lossy()));
            let path = entry.path();
            if path.is_dir() {
                folders.push((path, format!("{name}/")));
            } else {
                files.insert(name, path);
            }
        }
    }
    files
}

/// With `AERUGO_TRACE_READS=all`, log every read there is: its bytes, its time, whether it held up the main thread.
fn trace_every(norm: &str, bytes: usize, started: std::time::Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var("AERUGO_TRACE_READS").is_ok_and(|v| v == "all")) {
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let on = if std::thread::current().name() == Some("main") { "main" } else { "worker" };
        log::info!("disk read {bytes} {ms:.2} {on} {norm}");
    }
}

/// With `AERUGO_TRACE_READS` set, log each file the first time it is read (the scene asset audit compares this
/// list with what the remaster's asset headers load).
fn trace_read(norm: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("AERUGO_TRACE_READS").is_some()) {
        return;
    }
    static SEEN: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);
    if let Ok(mut seen) = SEEN.lock()
        && seen.get_or_insert_with(Default::default).insert(norm.to_owned())
    {
        log::info!("vfs read {norm}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is read once however many ask for it at the same time, and again only when it had to make room.
    #[test]
    fn files_read_lately_are_kept() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let (kept, reads) = (Kept::default(), AtomicU32::new(0));
        let read = |size: usize| {
            reads.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(20));
            Ok(vec![7u8; size])
        };
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| assert_eq!(kept.get("a", || read(10)).unwrap().len(), 10));
            }
        });
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        // A failed read leaves nothing behind; the next one tries again.
        assert!(kept.get("b", || Err(VfsError::NotFound("b".into()))).is_err());
        assert_eq!(kept.get("b", || read(1)).unwrap().len(), 1);
        // Read ahead, a file stays while others come and go, until it is let go of.
        READING_AHEAD.set(true);
        kept.get("ahead", || read(1 << 20)).unwrap();
        READING_AHEAD.set(false);
        for k in 0..8 {
            kept.get(&format!("large {k}"), || read(20 << 20)).unwrap();
        }
        let there = |k: &str| kept.files.lock().unwrap().entries.contains_key(k);
        assert!(there("ahead") && there("large 7") && !there("large 0") && !there("a"));
        assert!(kept.files.lock().unwrap().lately <= LATELY_BYTES);
        kept.files.lock().unwrap().forget_ahead();
        kept.get("large 8", || read(20 << 20)).unwrap();
        assert!(!there("ahead"));
    }

    #[test]
    fn loose_files_override_archives() {
        let dir = std::env::temp_dir().join(format!("aerugo-vfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("loose/Data/Sub")).unwrap();
        std::fs::write(dir.join("loose/Data/Sub/File.TXT"), b"loose").unwrap();
        let archive_path = dir.join("a.vbf");
        std::fs::write(
            &archive_path,
            crate::vbf::test_archive::build(&[
                ("data/sub/file.txt", b"archived".to_vec()),
                ("only", b"x".to_vec()),
            ]),
        )
        .unwrap();

        let mut vfs = Vfs::new();
        vfs.mount_archive(VbfArchive::open(&archive_path).unwrap());
        assert_eq!(vfs.read("/DATA/sub/file.txt").unwrap(), b"archived");
        vfs.mount_loose_front(dir.join("loose"));
        assert_eq!(vfs.read("data/SUB/file.txt").unwrap(), b"loose");
        assert!(matches!(vfs.locate("data/sub/file.txt"), Some(Origin::Loose(_))));
        assert_eq!(vfs.read("only").unwrap(), b"x");
        assert!(matches!(vfs.read("nothing"), Err(VfsError::NotFound(_))));
        std::fs::remove_dir_all(dir).ok();
    }

    /// Whole files and changed ones, each as the mods leave it; what cannot be made leaves the game's file.
    #[test]
    fn mods_are_laid_over_the_game() {
        #[derive(Debug)]
        struct Join;
        impl Convert for Join {
            fn convert(
                &self,
                _: &str,
                base: &[u8],
                changes: &[(&Change, Vec<u8>)],
            ) -> Result<Vec<u8>, String> {
                let all: Vec<u8> =
                    changes.iter().fold(base.to_vec(), |all, (_, d)| [&all[..], b"+", d].concat());
                if all.ends_with(b"bad") { Err("bad".into()) } else { Ok(all) }
            }
        }
        let dir = std::env::temp_dir().join(format!("aerugo-vfs-mods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (p, d) in [
            ("mods/a/ffx_data/movie.webm", "a's movie"),
            ("mods/a/kernel/command.csv", "a"),
            ("mods/b/kernel/command.csv", "b"),
            ("mods/b/item.csv", "bad"),
        ] {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, d).unwrap();
        }
        let archive_path = dir.join("m.vbf");
        let files = [
            ("ffx_ps2/kernel/command.bin", b"game".to_vec()),
            ("ffx_ps2/kernel/item.bin", b"items".to_vec()),
        ];
        std::fs::write(&archive_path, crate::vbf::test_archive::build(&files)).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount_archive(VbfArchive::open(&archive_path).unwrap());
        vfs.mount_mods(&crate::mods::folders_in(&dir), Arc::new(Join));
        assert_eq!(vfs.read("FFX_PS2/kernel/command.bin").unwrap(), b"game+a+b");
        assert_eq!(vfs.size("ffx_ps2/kernel/command.bin"), Some(8));
        assert_eq!(vfs.read_range("ffx_ps2/kernel/command.bin", 5, 100).unwrap(), b"a+b");
        assert_eq!(vfs.read("ffx_ps2/kernel/item.bin").unwrap(), b"items");
        assert_eq!(vfs.read_range("ffx_data/movie.webm", 4, 5).unwrap(), b"movie");
        assert!(matches!(vfs.locate("ffx_data/movie.webm"), Some(Origin::Loose(_))));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn localized_reads_prefer_the_language_overlay() {
        let dir = std::env::temp_dir().join(format!("aerugo-vfs-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive_path = dir.join("l.vbf");
        std::fs::write(
            &archive_path,
            crate::vbf::test_archive::build(&[
                ("g/master/jppc/menu/a.bin", b"base".to_vec()),
                ("g/master/new_frpc/menu/a.bin", b"french".to_vec()),
                ("g/master/jppc/menu/b.bin", b"base only".to_vec()),
                ("g/ui_us/t.dds", b"english ui".to_vec()),
            ]),
        )
        .unwrap();
        let mut vfs = Vfs::new();
        vfs.mount_archive(VbfArchive::open(&archive_path).unwrap());
        assert_eq!(vfs.read_localized("g/master/jppc/menu/a.bin", Language::French).unwrap(), b"french");
        assert_eq!(vfs.read_localized("g/master/jppc/menu/a.bin", Language::German).unwrap(), b"base");
        assert_eq!(vfs.read_localized("g/master/jppc/menu/b.bin", Language::French).unwrap(), b"base only");
        assert_eq!(vfs.read_localized("g/ui_{lang}/t.dds", Language::Korean).unwrap(), b"english ui");
        assert!(vfs.read_localized("g/ui_{lang}/none.dds", Language::Korean).is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
