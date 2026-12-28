//! The game's files in formats other programs open, written where a mod would have them: a texture as PNG, a model with its
//! skeleton and motions as glTF (`.glb`), the sounds of a bank as WAV, a movie as it is (WebM), the battle tables and all
//! the monsters as spreadsheets (CSV). What [`aerugo_formats::change`] reads again.

use std::path::{Path, PathBuf};

use aerugo_formats::change::{model, picture, table};
use aerugo_formats::fsb::{Bank, Sample, wav_pcm16};
use aerugo_formats::mesh::texture_cluster_path;
use aerugo_formats::motion::{MotionGroup, motion_dir};
use aerugo_formats::phyre::Cluster;
use aerugo_formats::text::{self, Charset};
use aerugo_formats::texture::{decode_rgba8, read_textures};
use aerugo_formats::{Game, KernelTable};
use aerugo_vfs::{Language, Vfs};

/// How much of a file that is only copied is read at once.
const AT_ONCE: u64 = 8 << 20;

#[derive(Debug, Clone, Copy)]
pub struct Exporter<'a> {
    pub vfs: &'a Vfs,
    /// The language of the notes in the spreadsheets.
    pub language: Language,
    /// The folder to write into: what is in it afterwards can be put into a mod as it is.
    pub to: &'a Path,
}

impl Exporter<'_> {
    /// Write a file of the game: the files made.
    pub fn file(&self, path: &str) -> Result<Vec<PathBuf>, String> {
        if let Some(own) = path.strip_suffix(".dds.phyre") {
            return Ok(vec![self.write(&format!("{own}.png"), &self.picture(path)?)?]);
        }
        if let Some(own) = path.strip_suffix(".dae.phyre") {
            return Ok(vec![self.write(&format!("{own}.glb"), &self.model(path, None)?)?]);
        }
        if let Some(own) = path.strip_suffix(".mgrp") {
            let model = model_of(self.vfs, path).ok_or("no model is known for these motions")?;
            return Ok(vec![self.write(&format!("{own}.glb"), &self.model(&model, Some(path))?)?]);
        }
        if path.ends_with(".fsb") {
            let bank = Bank::open(self.vfs, path)?;
            return bank.samples.iter().map(|s| self.sample(path, &bank, s)).collect();
        }
        if table::monster_number(path).is_some() {
            return Ok(vec![self.monsters()?]);
        }
        if path.contains("/kernel/")
            && let Some(own) = path.strip_suffix(".bin")
            && let Ok(t) = KernelTable::parse(self.vfs.read(path).map_err(|e| e.to_string())?)
        {
            let name = own.rsplit('/').next().unwrap_or(own);
            let language = text::folder_language(path).unwrap_or(self.language);
            let charset = self.charset(crate::assets::game_of_tables(path), language);
            let sheet = table::sheet(name, &t, &|id| record_name(&t, id, charset.as_ref()));
            return Ok(vec![self.write(&format!("{own}.csv"), sheet.as_bytes())?]);
        }
        self.copy(path).map(|p| vec![p])
    }

    /// One sample of a bank.
    pub fn sample(&self, path: &str, bank: &Bank, sample: &Sample) -> Result<PathBuf, String> {
        let pcm = bank.read(self.vfs, path, sample)?;
        self.write(&format!("{path}/{}.wav", sample.name), &wav_pcm16(sample.rate, sample.channels, &pcm))
    }

    /// Every monster's stats and rewards in one spreadsheet.
    pub fn monsters(&self) -> Result<PathBuf, String> {
        let mut all: Vec<(u32, String, Vec<u8>)> = Vec::new();
        let tables = ["monster1", "monster2", "monster3"].map(|n| {
            let path = format!("ffx_ps2/ffx/master/jppc/battle/kernel/{n}.bin");
            KernelTable::parse(self.vfs.read_localized(&path, self.language).ok()?).ok()
        });
        let charset = self.charset(Game::Ffx, self.language);
        for (_, a) in self.vfs.archives() {
            for e in a.entries() {
                let Some(n) = table::monster_number(&e.path).filter(|_| e.path.starts_with("ffx_ps2/ffx/"))
                else {
                    continue;
                };
                let of = &tables[if n < 0x65 { 0 } else { usize::from(n >= 0xb5) + 1 }];
                let name = of.as_ref().map_or(String::new(), |t| record_name(t, n, charset.as_ref()));
                all.push((n, name, self.vfs.read(&e.path).map_err(|e| e.to_string())?));
            }
        }
        all.sort_by_key(|m| m.0);
        all.dedup_by_key(|m| m.0);
        self.write("monsters.csv", table::monster_sheet(&all).as_bytes())
    }

    fn picture(&self, path: &str) -> Result<Vec<u8>, String> {
        let c = Cluster::parse(self.vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let t = read_textures(&c).into_iter().next().ok_or("no texture")?.map_err(|e| e.to_string())?;
        if t.faces != 1 {
            return Err("a texture of six sides: it has no one picture".into());
        }
        let level = t.levels.first().and_then(|l| c.texture_data().get(l.clone())).ok_or("no pixels")?;
        let rgba = t.format.and_then(|f| decode_rgba8(f, t.width, t.height, level));
        picture::png(t.width, t.height, &rgba.ok_or(format!("a texture of format {}", t.format_name))?)
    }

    /// A model with the motions of one file, or with those of all its own.
    fn model(&self, path: &str, motions: Option<&str>) -> Result<Vec<u8>, String> {
        let c = Cluster::parse(self.vfs.read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut named = Vec::new();
        let files = motions.map_or_else(|| motion_files(self.vfs, path), |m| vec![m.to_owned()]);
        for file in files {
            let Ok(groups) = MotionGroup::parse_all(&self.vfs.read(&file).map_err(|e| e.to_string())?) else {
                continue;
            };
            let stem = file.rsplit('/').next().unwrap_or(&file).trim_end_matches(".mgrp");
            for (g, group) in groups.into_iter().enumerate() {
                for (n, m) in group.motions.into_iter().enumerate() {
                    let name = model::motion_name(g, n);
                    named.push((if motions.is_some() { name } else { format!("{stem}_{name}") }, m));
                }
            }
        }
        let picture = |asset: &str| {
            self.picture(&texture_cluster_path(path, asset)).map_err(|e| log::warn!("{asset}: {e}")).ok()
        };
        let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".dae.phyre");
        model::Export {
            name,
            cluster: &c,
            picture: &picture,
            motions: named,
            motion_scale: motion_scale(self.vfs, path),
        }
        .write()
    }

    fn copy(&self, path: &str) -> Result<PathBuf, String> {
        let size = self.vfs.size(path).ok_or("no such file")?;
        let to = self.place(path)?;
        let mut file = std::fs::File::create(&to).map_err(|e| e.to_string())?;
        let mut at = 0;
        while at < size {
            let part = self.vfs.read_range(path, at, AT_ONCE).map_err(|e| e.to_string())?;
            if part.is_empty() {
                return Err("the file ends early".into());
            }
            std::io::Write::write_all(&mut file, &part).map_err(|e| e.to_string())?;
            at += part.len() as u64;
        }
        Ok(to)
    }

    fn charset(&self, game: Game, language: Language) -> Option<Charset> {
        Charset::parse(&self.vfs.read(&text::charset_path(game, language)).ok()?).ok()
    }

    /// Where a file goes, its folders made.
    fn place(&self, path: &str) -> Result<PathBuf, String> {
        // (The archives' names are the game's own; a sample's name or a damaged archive's could still lead elsewhere.)
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        if parts.iter().any(|p| matches!(*p, "" | "." | "..") || p.contains(':')) {
            return Err(format!("{path} is no name for a file"));
        }
        let to = parts.iter().fold(self.to.to_owned(), |t, p| t.join(p));
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        Ok(to)
    }

    fn write(&self, path: &str, data: &[u8]) -> Result<PathBuf, String> {
        let to = self.place(path)?;
        std::fs::write(&to, data).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(to)
    }
}

/// A record's name in the game's words.
fn record_name(t: &KernelTable, id: u32, charset: Option<&Charset>) -> String {
    let named = || {
        let r = t.record(id)?;
        let field = t.text_fields().into_iter().next()?;
        Some(text::decode_display(t.text(&r, field)?, charset?))
    };
    named().unwrap_or_default()
}

/// What the lengths in a model's motions are multiplied by (its `.chr` data's; without one, the block's default).
pub fn motion_scale(vfs: &Vfs, model: &str) -> f32 {
    aerugo_sim::field::chr_path_of_model(model)
        .and_then(|p| vfs.read(&p).ok())
        .and_then(|d| aerugo_sim::field::chr_motion_scale(&d))
        .unwrap_or(0.001)
}

/// The files with a character's own motions.
pub fn motion_files(vfs: &Vfs, model: &str) -> Vec<String> {
    let Some(dir) = motion_dir(model) else { return Vec::new() };
    let all = vfs.archives().flat_map(|(_, a)| a.entries());
    let own = all.filter(|e| e.path.starts_with(&dir) && e.path.ends_with(".mgrp") && e.size > 16);
    let mut paths: Vec<String> = own.map(|e| e.path.clone()).collect();
    paths.sort();
    paths.dedup();
    paths
}

/// The model a character's motion file is for.
fn model_of(vfs: &Vfs, motions: &str) -> Option<String> {
    let (_, chr) = motions.split_once("/chr/")?;
    let (own, _) = chr.split_once("/mot/")?;
    let name = own.rsplit('/').next()?;
    let data = if motions.starts_with("ffx_ps2/ffx2/") { "ffx-2_data" } else { "ffx_data" };
    let path = format!("{data}/gamedata/ps3data/chr/{own}/mdl/d3d11/{name}.dae.phyre");
    vfs.exists(&path).then_some(path)
}

/// The game's files whose paths hold all of these words.
pub fn matching(vfs: &Vfs, words: &str) -> Vec<String> {
    let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    let all = vfs.archives().flat_map(|(_, a)| a.entries());
    let mut found: Vec<String> =
        all.map(|e| e.path.clone()).filter(|p| words.iter().all(|w| p.contains(w.as_str()))).collect();
    found.sort();
    found.dedup();
    found
}

/// `--export WORDS --to FOLDER`: whether all of it was written.
pub fn run(vfs: &Vfs, language: Language, words: &str, to: &Path) -> bool {
    let found = matching(vfs, words);
    if found.is_empty() {
        eprintln!("no file of the game has all of {words:?} in its path");
        return false;
    }
    let exporter = Exporter { vfs, language, to };
    let (mut made, mut failed, mut monsters) = (0, 0, false);
    for path in &found {
        // (All the monsters make one spreadsheet.)
        if table::monster_number(path).is_some() && std::mem::replace(&mut monsters, true) {
            continue;
        }
        match exporter.file(path) {
            Ok(files) => {
                files.iter().for_each(|f| println!("{}", f.display()));
                made += files.len();
            }
            Err(e) => {
                eprintln!("{path}: {e}");
                failed += 1;
            }
        }
    }
    println!("{made} files written to {}, {failed} not", to.display());
    failed == 0
}
