//! The remaster's effect textures: the lists it loads them by (`TexList.txt` in a texture folder) and the lookup
//! of the texture a PS2 packet names (PhyreScene::isVFXTextureLoaded).
//!
//! An effect's texture is found when its render entry is made: first by the remaster's own table of maps,
//! magics and pages; then the first loaded one of the page and format (its size does not count), where some
//! magics pass over one or more of them by the texture variant the effect script has reached. What may be found
//! is the ET's own textures (unless the bodies' shadow switch is off) and, for the running magic's own draws, its
//! textures, for every other draw the map's. An entry whose texture is not found is not made.

use std::sync::Arc;

use aerugo_vfs::Vfs;

const ROOT: &str = "ffx_data/gamedata/ps3data";

/// A texture of a list: its page, format and size as its name gives them, and its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    page: Option<u32>,
    format: u16,
    width: u16,
    height: u16,
    file: Arc<str>,
}

impl Loaded {
    fn new(folder: &str, name: &str) -> Loaded {
        let name = name.to_ascii_lowercase();
        let stem = name.split('.').next().unwrap_or("");
        let number = |k: usize| stem.split('_').nth(k).and_then(|v| v.parse::<u32>().ok());
        Loaded {
            page: if name.contains("trxtex") { None } else { number(0) },
            format: number(1).unwrap_or(0) as u16,
            width: number(4).unwrap_or(0) as u16,
            height: number(5).unwrap_or(0) as u16,
            file: format!("{folder}/d3d11/{name}").into(),
        }
    }
}

/// A list of these names, as if read (for tests).
#[cfg(test)]
pub(super) fn loaded(folder: &str, names: &[&str]) -> Arc<[Loaded]> {
    names.iter().map(|n| Loaded::new(folder, n)).collect()
}

/// Textures by page: each page's file.
pub type Pages = Arc<[(u32, Arc<str>)]>;

/// The textures of a folder's list, in its order (up to the first that is not there, as the remaster's load
/// stops at it).
pub fn read_list(vfs: &Vfs, folder: &str) -> Vec<Loaded> {
    let Ok(list) = vfs.read(&format!("{folder}/texlist.txt")) else { return Vec::new() };
    let text = String::from_utf8_lossy(&list);
    let mut out = Vec::new();
    for name in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let loaded = Loaded::new(folder, name);
        if vfs.size(&loaded.file).is_none() {
            log::error!("the effect texture {} of its folder's list is not there", loaded.file);
            break;
        }
        out.push(loaded);
    }
    out
}

/// The texture folder of a magic, by the text's language (its type: 0 Japanese, 1 English, 2 French, 3 Spanish, 4
/// German, 5 Italian, 9 Korean, 10 Chinese).
pub fn magic_folder(magic: u32, language: Option<u32>) -> String {
    let code = match language {
        Some(1) => Some("us"),
        Some(2) => Some("fr"),
        Some(3) => Some("es"),
        Some(4) => Some("de"),
        Some(5) => Some("it"),
        _ => None,
    };
    let localised = matches!(magic, 7 | 8 | 0x20 | 0x28 | 0x2e | 0x30 | 0x32 | 0x195);
    match code.filter(|_| localised) {
        Some(code) => format!("{ROOT}/magic/magic_{magic:04}/tex_{code}"),
        None => format!("{ROOT}/magic/magic_{magic:04}/tex"),
    }
}

/// The effect texture folder of a map, beside its model (or its 2D layers').
pub fn map_folder(model: &str) -> Option<String> {
    let (root, _) = model.split_once("/mdl/")?;
    Some(format!("{}/fp/tex", root.strip_suffix("/2d").unwrap_or(root)))
}

/// A character model's own effect textures (at most two): their pages and files, as its asset header lists them.
pub fn body_textures(vfs: &Vfs, model: &str) -> Vec<(u32, Arc<str>)> {
    let Some((dir, _)) = model.rsplit_once("/mdl/") else { return Vec::new() };
    let Some(name) = dir.rsplit('/').next() else { return Vec::new() };
    let Ok(header) = vfs.read(&format!("{dir}/{name}.ahwin32")) else { return Vec::new() };
    let (files, _) = crate::field::texture_animation::asset_header(&String::from_utf8_lossy(&header), "");
    let page = |f: &str| f.rsplit('/').next()?.get(..5)?.parse::<u32>().ok();
    files
        .iter()
        .filter(|f| f.contains("/fp/"))
        .filter_map(|f| Some((page(f)?, Arc::from(f.as_str()))))
        .take(2)
        .collect()
}

/// The ET's own textures, loaded at the boot.
pub fn boot_folders() -> [String; 2] {
    [
        format!("{ROOT}/yonishi_data/dat_et/bat_eff/et_tex/tex"),
        format!("{ROOT}/yonishi_data/dat_et/et_ffx/tex"),
    ]
}

/// The lists kept as they are read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextureLists(std::collections::BTreeMap<String, Arc<[Loaded]>>);

impl TextureLists {
    pub fn get(&mut self, vfs: Option<&Vfs>, folder: &str) -> Arc<[Loaded]> {
        let Some(vfs) = vfs else { return Arc::from([]) };
        self.0.entry(folder.to_owned()).or_insert_with(|| read_list(vfs, folder).into()).clone()
    }
}

/// The texture a packet names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Query {
    pub page: u32,
    pub format: u32,
    pub width: u32,
    pub height: u32,
}

/// What the lookup reads of the scene, and the textures loaded.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lookup {
    pub boot: Arc<[Loaded]>,
    pub map: Arc<[Loaded]>,
    pub magic_list: Arc<[Loaded]>,
    pub map_id: u32,
    /// The magic file loaded, and whether its own draws ask.
    pub magic: Option<u32>,
    pub own: bool,
    /// The texture variant the magic's script has reached.
    pub variant: u32,
    /// The ET's own textures may not be found.
    pub boot_hidden: bool,
    /// The text is Japanese.
    pub japanese: bool,
    /// The bodies' own effect textures: where the body's ET data lies, its pages and their files.
    pub bodies: Vec<(std::ops::Range<u32>, Pages)>,
    /// The Sphere Grid is up (its manager, [ccc838], exists): the table's lines for its own textures hold.
    pub grid: bool,
    /// The page whose textures show the map drawn into a texture, while it is (the scene's +0xfc00, +0xfc64).
    pub world: Option<u32>,
}

/// A line of the remaster's table: where it holds, what is asked for (a size of 0: any) and the file given.
struct Fixed {
    at: At,
    page: u32,
    size: (u32, u32),
    file: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Map(u32),
    /// The map, for the magic's own draws.
    OwnOnMap(u32),
    /// The map, for its map effect of this index.
    MapEffect(u32, u32),
    Magic(u32),
    /// The Sphere Grid is up (its own textures, which its manager loads: found whether listed or not).
    Grid,
}

const fn fixed(at: At, page: u32, size: (u32, u32), file: &'static str) -> Fixed {
    Fixed { at, page, size, file }
}

const ANY: (u32, u32) = (0, 0);

/// The table, in its order (every line asks for format 0x13; one whose file is not loaded gives nothing).
#[rustfmt::skip]
const FIXED: &[Fixed] = &[
    fixed(At::Map(0x1b8a), 0x3f00, ANY, "chr/mon/m220/fp/tex/d3d11/16128_0_0_8_256_128"),
    fixed(At::Map(0x2416), 0x3ac0, ANY, "map/bsyt/bsyt01/fp/tex/d3d11/15040_19_0_0_256_64"),
    fixed(At::Map(0x1b68), 0x37c0, (0x80, 0x20), "map/hiku/hiku08/fp/tex/d3d11/14272_19_0_0_128_32"),
    fixed(At::Map(0x1f7), 0x3ac0, (0x80, 0x80), "map/sins/sins02/fp/tex/d3d11/15040_19_0_0_128_128"),
    fixed(At::Map(0x1b68), 0x37c0, (0x80, 0x40), "map/hiku/hiku08/fp/tex/d3d11/14272_19_0_0_128_64"),
    fixed(At::Magic(0x1e7), 0x3980, ANY, "magic/magic_0487/tex/d3d11/14720_19_0_0_128_128"),
    fixed(At::Magic(0x1e7), 0x3ac0, ANY, "magic/magic_0487/tex/d3d11/15040_19_0_0_128_256"),
    fixed(At::Magic(0x2c6), 0x3900, ANY, "magic/magic_0710/tex/d3d11/14592_19_0_0_128_128"),
    fixed(At::Map(0x18bd), 0x3ac0, ANY, "map/bsil/bsil00/fp/tex/d3d11/15040_19_0_0_128_256"),
    fixed(At::Magic(0x281), 0x3600, (0x200, 0x100), "magic/magic_0641/tex/d3d11/13824_19_0_0_512_256"),
    fixed(At::Map(0x18cd), 0x3340, (0x80, 0x40), "map/dome/dome06/fp/tex/d3d11/13120_19_0_0_128_64"),
    fixed(At::Map(0x18cd), 0x3360, (0x80, 0x40), "map/dome/dome06/fp/tex/d3d11/13152_19_0_0_128_64"),
    fixed(At::MapEffect(0x11d3, 8), 0x3700, (0x80, 0x80), "map/bika/bika00/fp/tex/d3d11/13920_19_0_0_128_128"),
    fixed(At::Magic(0x157), 0x3400, (0x100, 0x200), "magic/magic_0343/tex/d3d11/13312_19_0_0_256_512"),
    fixed(At::Magic(0x174), 0x3ac0, ANY, "magic/magic_0372/tex/d3d11/15040_19_0_0_128_128"),
    fixed(At::Magic(0x281), 0x3820, (0x200, 0x100), "magic/magic_0641/tex/d3d11/14368_19_0_0_512_256"),
    fixed(At::Map(0x25b0), 0x3ac0, (0x80, 0x80), "map/dome/dome07/fp/tex/d3d11/15040_19_0_0_128_128"),
    fixed(At::Magic(0x231), 0x3800, ANY, "magic/magic_0561/tex/d3d11/14336_19_0_0_128_64"),
    fixed(At::Magic(0x231), 0x3800, (0x80, 0x40), "magic/magic_0561/tex/d3d11/14368_19_0_0_128_64"),
    fixed(At::Magic(0x1f9), 0x3800, ANY, "magic/magic_0505/tex/d3d11/14336_19_0_0_128_256"),
    fixed(At::OwnOnMap(0x633), 0x3ac0, (0x80, 0x80), "magic/magic_0496/tex/d3d11/15040_19_0_0_128_128"),
    fixed(At::Map(0x125c), 0x3640, (0x80, 4), "map/luca/luca01/fp/tex/d3d11/13888_19_0_0_128_64"),
    fixed(At::Magic(0xa5), 0x3400, (0x80, 4), "magic/magic_0165/tex/d3d11/13312_19_0_0_128_64"),
    fixed(At::Magic(0xa5), 0x3420, (0x80, 4), "magic/magic_0165/tex/d3d11/13344_19_0_0_128_64"),
    fixed(At::Grid, 0x3960, (0x80, 0x80), "menu/abmap/dat00/tex/d3d11/14688_19"),
    fixed(At::Grid, 0x39a0, (0x80, 4), "menu/abmap/dat00/tex/d3d11/14752_19"),
    fixed(At::Grid, 0x39c0, (0x80, 4), "menu/abmap/dat00/tex/d3d11/14784_19"),
    fixed(At::Magic(0x1f1), 0x3ac0, (0x80, 0x100), "magic/magic_0497/tex/d3d11/15040_19_0_0_128_256"),
    fixed(At::Magic(0x1f9), 0x3980, (0x80, 0x40), "magic/magic_0505/tex/d3d11/14720_19_0_0_128_64"),
    fixed(At::Magic(0x1b0), 0x3ac0, ANY, "magic/magic_0432/tex/d3d11/15040_19_0_0_128_64"),
    fixed(At::Magic(0x1b6), 0x3ac0, (0x80, 4), "magic/magic_0438/tex/d3d11/15040_19_0_0_128_64"),
    fixed(At::Magic(0x1b5), 0x3ac0, (0x80, 4), "magic/magic_0437/tex/d3d11/15040_19_0_0_128_64"),
    fixed(At::Magic(0x171), 0x3480, (0x80, 4), "magic/magic_0369/tex/d3d11/13440_19_0_0_128_64"),
    fixed(At::Magic(0x171), 0x3480, (0x200, 0x100), "magic/magic_0369/tex/d3d11/13440_19_0_0_512_256"),
    fixed(At::Magic(0xbc), 0x3ac0, ANY, "magic/magic_0188/tex/d3d11/15040_19_0_0_128_64"),
];

/// What the walk does at a texture of the page and format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Take,
    /// Pass over it, the count of those passed set to 1 / raised / as it was.
    PassFirst,
    PassCounted,
    Pass,
}

/// How a magic's lookup goes past the textures of an earlier variant (`seen`: those passed).
fn step(magic: u32, v: u32, seen: u32, q: &Query, e: &Loaded) -> Step {
    let page = q.page;
    let first = seen == 0;
    let signed = v as i32;
    let other_size = q.width != u32::from(e.width) || q.height != u32::from(e.height);
    let is = |pages: &[u32]| pages.contains(&page);
    let one = |cond: bool| if cond { Step::PassFirst } else { Step::Take };
    if magic == 0x2a1 && v != 0 && first && page == 0x38c0 && q.format == 0x13 {
        return Step::PassFirst;
    }
    if magic == 0x296 && page == 0x3100 && q.format == 0x13 && other_size {
        return Step::Pass;
    }
    if magic == 0xfd
        && page == 0x3400
        && q.format == 0x13
        && (q.width, q.height) == (0x200, 0x100)
        && other_size
    {
        return Step::Pass;
    }
    match magic {
        0xa8 | 0x24b => {
            one(first && (signed >= 1 && is(&[0x3600, 0x3680]) || signed >= 2 && is(&[0x3700, 0x3500])))
        }
        0xaa | 0x25f => {
            if page == 0x3400 && q.format == 0x13 && other_size {
                Step::Pass
            } else if first && page == 0x3ac0 {
                Step::PassFirst
            } else {
                one(magic == 0xaa && v != 0 && first && page == 0x3880)
            }
        }
        0x9a if v == 0 => one(first && page == 0x3740 && q.format == 0x13),
        0x9a => one(first && is(&[0x3480, 0x3840, 0x3880, 0x3b00])),
        0xa2 | 0x24a => one(first && page == 0x3ac0),
        0x130 | 0x238 => one(first
            && (signed >= 1 && page == 0x3400
                || signed >= 2 && page == 0x39a0
                || signed >= 3 && page == 0x38a0)),
        0x94 | 0x239 | 0xd0 => one(first
            && (v & 1 != 0 && page == 0x3580
                || v & 2 != 0 && page == 0x34c0
                || v & 4 != 0 && page == 0x3500
                || v & 8 != 0 && page == 0x3540)),
        0x1ae | 0x24c => one(v != 0 && first && page == 0x3740),
        0x1ff | 0x24d => one(v == 1 && first && is(&[0x3540, 0x3640, 0x3840])),
        0x46 | 0x23a => one(v == 0 && first && page == 0x3400),
        0x133 | 0x233 => {
            let counted = if magic == 0x133 {
                signed >= 1 && first && page == 0x3a00
                    || signed >= 2 && first && page == 0x3800
                    || signed >= 4 && seen < 2 && page == 0x3800
                    || signed >= 2 && first && page == 0x3600
                    || signed >= 3 && seen < 2 && page == 0x3600
            } else {
                if v == 2 && !first && !(signed >= 1 && first && page == 0x3a00) {
                    return Step::Take;
                }
                signed >= 1 && first && page == 0x3a00
                    || v == 2 && page == 0x3800
                    || signed >= 2 && first && page == 0x3600
            };
            let last = signed >= 1 && first && page == 0x3400 || signed >= 4 && seen < 2 && page == 0x3400;
            if counted || last { Step::PassCounted } else { Step::Take }
        }
        0x203 | 0x29b => {
            let bit = |b: u32| v & b != 0;
            if first && (bit(1) && page == 0x3680 || bit(2) && page == 0x3980 || bit(4) && page == 0x36e0) {
                Step::PassFirst
            } else if bit(8) && seen < 2 && page == 0x36e0 {
                Step::PassCounted
            } else if bit(0x10) && first && page == 0x36c0 {
                Step::PassFirst
            } else if bit(0x20) && seen < 2 && page == 0x3980 {
                Step::PassCounted
            } else if bit(0x20) && first && page == 0x3a80 {
                Step::PassFirst
            } else if bit(0x40) && seen < 2 && page == 0x3a80 {
                Step::PassCounted
            } else {
                one(bit(0x40) && first && page == 0x3400)
            }
        }
        0x263 | 0x29c => {
            let bit = |b: u32| v & b != 0;
            if bit(1) && first && is(&[0x3680, 0x3980]) {
                Step::PassFirst
            } else if bit(1) && seen < 2 && page == 0x36e0 {
                Step::PassCounted
            } else if bit(1) && first && page == 0x36c0 {
                Step::PassFirst
            } else if bit(2) && seen < 2 && page == 0x3980 {
                Step::PassCounted
            } else if bit(2) && first && page == 0x3a80 {
                Step::PassFirst
            } else if bit(4) && seen < 2 && page == 0x3a80 {
                Step::PassCounted
            } else {
                one(bit(4) && first && page == 0x3400)
            }
        }
        0x18d | 0x15f | 0x246 => one(first && page == 0x3ac0),
        0x207 => {
            let bit = |b: u32| v & b != 0;
            let early = bit(1) && is(&[0x3400, 0x3500, 0x3520, 0x35a0, 0x3620, 0x3640])
                || bit(2) && is(&[0x36c0, 0x3700, 0x38a0, 0x38c0]);
            if first && early {
                Step::PassFirst
            } else if bit(4) && seen < 2 && page == 0x3400 {
                Step::PassCounted
            } else {
                one(bit(4) && first && page == 0x3800)
            }
        }
        0x280 => one(v != 0 && first && is(&[0x3440, 0x3980, 0x36e0])),
        0x241 => one(first && (v & 1 != 0 && is(&[0x3700, 0x3940]) || v & 2 != 0 && is(&[0x3400, 0x34c0]))),
        _ => Step::Take,
    }
}

impl Lookup {
    fn loaded(&self, file: &str) -> bool {
        [&self.boot, &self.map, &self.magic_list].into_iter().flat_map(|l| l.iter()).any(|e| &*e.file == file)
    }

    /// The file of a packet's texture (said once when it is not loaded).
    /// A body's own texture of a page from 0x3f00 up, for a shape or packet at `at` in its ET data.
    pub fn body_file(&self, at: u32, page: u32) -> Option<Arc<str>> {
        if page < 0x3f00 {
            return None;
        }
        let (_, pages) = self.bodies.iter().find(|(r, _)| r.contains(&at))?;
        pages.iter().find(|(p, _)| *p == page).map(|(_, f)| f.clone())
    }

    pub fn file_of(&self, t: super::vfx::Texture, map_effect: Option<u32>) -> Option<Arc<str>> {
        let q = Query { page: t.page, format: t.format, width: t.width, height: t.height };
        let found = self.find(&q, map_effect);
        if found.is_none() {
            static SEEN: std::sync::Mutex<Vec<(Query, u32, Option<u32>)>> = std::sync::Mutex::new(Vec::new());
            let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let this = (q, self.map_id, self.magic);
            if !seen.contains(&this) {
                seen.push(this);
                log::info!(
                    "effect texture {}_{} ({} × {}) is not loaded (map {:#x}, magic {:?}): its entry is not made",
                    q.page,
                    q.format,
                    q.width,
                    q.height,
                    self.map_id,
                    self.magic
                );
            }
        }
        found
    }

    /// The map's own file of this name (645400 and 661c80, for the names the remaster makes itself).
    pub fn map_file(&self, name: &str) -> Option<Arc<str>> {
        self.map
            .iter()
            .find(|l| l.file.rsplit('/').next().is_some_and(|f| f.split('.').next() == Some(name)))
            .map(|l| l.file.clone())
    }

    /// The file of the texture `q` names for a draw of the map effect `map_effect` (its index; none for others):
    /// none when it is not loaded.
    pub fn find(&self, q: &Query, map_effect: Option<u32>) -> Option<Arc<str>> {
        if self.world == Some(q.page) {
            return Some(super::vfx::WORLD_TEXTURE.into());
        }
        let magic = self.magic.unwrap_or(u32::MAX);
        // (6604d0: 0539 past its first variant takes another page of its list in that map.)
        let other = self.map_id == 0x1bfe && magic == 0x21b && self.variant == 1 && q.page == 0x3600;
        let q = &Query { page: if other { 0x3601 } else { q.page }, ..*q };
        for f in FIXED.iter().filter(|f| f.page == q.page && q.format == 0x13) {
            let holds = match f.at {
                At::Map(m) => self.map_id == m,
                At::OwnOnMap(m) => self.own && self.map_id == m,
                At::MapEffect(m, e) => self.map_id == m && map_effect == Some(e),
                At::Magic(m) => magic == m,
                At::Grid => self.grid,
            };
            if holds && (f.size == ANY || f.size == (q.width, q.height)) {
                let file = format!("{ROOT}/{}.dds.phyre", f.file);
                return (f.at == At::Grid || self.loaded(&file)).then(|| file.into());
            }
        }
        let boot = if self.boot_hidden { &[][..] } else { &self.boot[..] };
        let rest = if self.own { &self.magic_list } else { &self.map };
        // A magic's own picture covers the ET's of the same page, as on the PS2, where a magic loads its pictures into video
        // memory over what was there. The remaster takes the ET's (loaded first) unless its table or a rule below names the
        // magic; it does so for some of them only, and the others show the ET's light veins: petals of the Magus Sisters'
        // summoning (0511), and some thirty more with a picture of page 0x3ac0.
        let of_page = |e: &Loaded| e.page == Some(q.page) && u32::from(e.format) == q.format;
        let covered = self.own && self.magic_list.iter().any(of_page);
        let mut seen = 0;
        for (i, e) in boot.iter().chain(rest.iter()).enumerate() {
            if !of_page(e) {
                continue;
            }
            let Some(magic) = self.magic else { return Some(e.file.clone()) };
            // (The 0x296 effect's title page is a file of its own in Japanese text.)
            if magic == 0x296 && q.page == 0x2e00 && self.japanese {
                let file = format!("{ROOT}/magic/magic_0662/tex/d3d11/11776_19_0_0_512_512_jp.dds.phyre");
                return Some(file.into());
            }
            match step(magic, self.variant, seen, q, e) {
                Step::Take if covered && i < boot.len() => {}
                Step::Take => return Some(e.file.clone()),
                Step::PassFirst => seen = 1,
                Step::PassCounted => seen += 1,
                Step::Pass => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::loaded as list;
    use super::*;

    fn ask(page: u32, width: u32, height: u32) -> Query {
        Query { page, format: 0x13, width, height }
    }

    /// (The PS2's file of the Sisters' summoning loads two petals at 0x3ac0; the remaster shows the ET's texture for them.)
    #[test]
    fn a_magics_own_picture_covers_the_ets() {
        let own = "magic/15040_19_0_0_128_64.dds.phyre";
        let l = |magic, own| Lookup {
            boot: list("boot", &["15040_19_0_0_128_128.dds.phyre"]),
            magic_list: list("magic", &["15040_19_0_0_128_64.dds.phyre"]),
            magic: Some(magic),
            own,
            ..Lookup::default()
        };
        let name = |f: Option<Arc<str>>| f.map(|f| f.replace("/d3d11", ""));
        for magic in [511, 589, 602, 0xa2] {
            assert_eq!(name(l(magic, true).find(&ask(0x3ac0, 128, 64), None)).as_deref(), Some(own));
        }
        // Others' draws meanwhile, and a magic without one, still find the ET's.
        let et = Some("boot/15040_19_0_0_128_128.dds.phyre");
        assert_eq!(name(l(511, false).find(&ask(0x3ac0, 128, 128), None)).as_deref(), et);
        let without =
            Lookup { magic_list: list("magic", &["13312_19_0_0_128_64.dds.phyre"]), ..l(511, true) };
        assert_eq!(name(without.find(&ask(0x3ac0, 128, 128), None)).as_deref(), et);
    }

    #[test]
    fn the_first_of_the_page_whatever_its_size() {
        let l = Lookup {
            boot: list("boot", &["15040_19_0_0_128_128.dds.phyre"]),
            map: list(
                "map",
                &["14272_19_0_0_128_32.dds.phyre", "14272_19_0_0_128_64.dds.phyre", "trxtex_0_1_1.dds.phyre"],
            ),
            magic_list: list("magic", &["13312_19_0_0_128_128.dds.phyre"]),
            ..Lookup::default()
        };
        assert_eq!(
            l.find(&ask(14272, 128, 64), None).as_deref(),
            Some("map/d3d11/14272_19_0_0_128_32.dds.phyre")
        );
        assert_eq!(
            l.find(&ask(15040, 256, 64), None).as_deref(),
            Some("boot/d3d11/15040_19_0_0_128_128.dds.phyre")
        );
        assert_eq!(l.find(&ask(13312, 128, 128), None), None);
        let own = Lookup { own: true, magic: Some(102), boot_hidden: true, ..l };
        assert!(own.find(&ask(13312, 128, 128), None).is_some());
        assert_eq!(own.find(&ask(15040, 128, 128), None), None);
        assert_eq!(own.find(&ask(14272, 128, 64), None), None);
    }

    #[test]
    fn variants_pass_over() {
        let names = ["13312_19_0_0_128_128.dds.phyre", "13312_19_0_0_128_128_1.dds.phyre"];
        let l = Lookup { magic_list: list("m", &names), magic: Some(0x46), own: true, ..Lookup::default() };
        assert!(l.find(&ask(0x3400, 128, 128), None).is_some_and(|f| f.contains("_1.dds")));
        let later = Lookup { variant: 1, ..l };
        assert!(later.find(&ask(0x3400, 128, 128), None).is_some_and(|f| !f.contains("_1.dds")));
    }

    #[test]
    fn a_fixed_file_must_be_loaded() {
        let folder = "ffx_data/gamedata/ps3data/map/luca/luca01/fp/tex";
        let l = Lookup { map_id: 0x125c, ..Lookup::default() };
        assert_eq!(l.find(&ask(0x3640, 128, 4), None), None);
        let loaded = Lookup { map: list(folder, &["13888_19_0_0_128_64.dds.phyre"]), ..l };
        assert!(loaded.find(&ask(0x3640, 128, 4), None).is_some());
        assert_eq!(map_folder("map/znkd/znkd10/mdl/d3d11/a").as_deref(), Some("map/znkd/znkd10/fp/tex"));
        assert_eq!(map_folder("map/znkd/znkd13/2d/mdl/d3d11/a").as_deref(), Some("map/znkd/znkd13/fp/tex"));
        assert_eq!(magic_folder(7, Some(1)), "ffx_data/gamedata/ps3data/magic/magic_0007/tex_us");
        assert_eq!(magic_folder(102, Some(1)), "ffx_data/gamedata/ps3data/magic/magic_0102/tex");
    }
}
