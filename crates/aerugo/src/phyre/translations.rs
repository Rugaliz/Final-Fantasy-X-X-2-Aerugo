//! The shaders translated so far, shared by the threads: a model's reader translates its materials' ahead of the frame that
//! first draws them. They are also kept in a file of the user's cache folder, for translating one takes as long as
//! drawing much of a picture: each is done once on a computer.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

use aerugo_dxbc::FloatControls;

use super::fnv;

/// By the code's hash (a pixel shader's with its vertex shader's: variants share their shaders).
type Key = (u64, u64);

static SPIRV: LazyLock<Mutex<HashMap<Key, Vec<u32>>>> = LazyLock::new(Default::default);
/// The device's float controls, and the effect passes programs were asked for (scene pass, shader, pass).
static FLOAT: OnceLock<FloatControls> = OnceLock::new();
static PASSES: LazyLock<Mutex<HashSet<(String, usize, usize)>>> = LazyLock::new(Default::default);
/// The file, when there is one: what it holds (deflated), and the file itself for what is new.
static STORE: LazyLock<Mutex<Option<Store>>> = LazyLock::new(Default::default);

#[derive(Debug)]
struct Store {
    float: u32,
    spirv: HashMap<Key, Vec<u8>>,
    file: std::fs::File,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The file's first bytes. The number goes up when the translation changes.
const MAGIC: &[u8; 12] = b"aerugo-spv\0\x01";
const PASS: u8 = 1;
const SHADER: u8 = 2;

/// Use the file `path` for the translations of a device with these float controls. One that is not ours, of another version
/// or for other controls is begun anew; one cut off in the middle goes on from its last whole entry.
pub fn open(path: &Path, float: &FloatControls) {
    let _ = FLOAT.set(*float);
    match open_store(path, float.bits()) {
        Ok((store, passes)) => {
            log::info!("shaders: {} translated before ({})", store.spirv.len(), path.display());
            locked(&PASSES).extend(passes);
            *locked(&STORE) = Some(store);
        }
        Err(e) => log::warn!("shaders are not kept: {}: {e}", path.display()),
    }
}

type Passes = Vec<(String, usize, usize)>;

fn open_store(path: &Path, float: u32) -> std::io::Result<(Store, Passes)> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut data = Vec::new();
    let mut file = std::fs::File::options().read(true).write(true).create(true).truncate(false).open(path)?;
    file.read_to_end(&mut data)?;
    let mut head = MAGIC.to_vec();
    head.extend(float.to_le_bytes());
    let (mut spirv, mut passes) = (HashMap::new(), Vec::new());
    let mut whole = head.len();
    if data.starts_with(&head) {
        while let Some((entry, end)) = entry(&data, whole) {
            match entry {
                Entry::Pass(p) => passes.push(p),
                Entry::Shader(k, d) => {
                    spirv.insert(k, d.to_vec());
                }
            }
            whole = end;
        }
    } else {
        file.set_len(0)?;
        std::io::Seek::rewind(&mut file)?;
        file.write_all(&head)?;
    }
    file.set_len(whole as u64)?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(whole as u64))?;
    Ok((Store { float, spirv, file }, passes))
}

enum Entry<'a> {
    Pass((String, usize, usize)),
    Shader(Key, &'a [u8]),
}

/// The entry at `at` and where the next begins: its kind, its length, a checksum of what follows, and that.
fn entry(data: &[u8], at: usize) -> Option<(Entry<'_>, usize)> {
    let u32_at = |a: usize| Some(u32::from_le_bytes(data.get(a..a + 4)?.try_into().ok()?));
    let u64_at = |d: &[u8], a: usize| Some(u64::from_le_bytes(d.get(a..a + 8)?.try_into().ok()?));
    let kind = *data.get(at)?;
    let len = u32_at(at + 1)? as usize;
    let sum = u64_at(data, at + 5)?;
    let body = data.get(at + 13..(at + 13).checked_add(len)?)?;
    if fnv(body) != sum {
        return None;
    }
    let entry = match kind {
        PASS => {
            let n = |a: usize| Some(u64_at(body, a)? as usize);
            Entry::Pass((String::from_utf8(body.get(16..)?.to_vec()).ok()?, n(0)?, n(8)?))
        }
        SHADER => Entry::Shader((u64_at(body, 0)?, u64_at(body, 8)?), body.get(16..)?),
        _ => return None,
    };
    Some((entry, at + 13 + len))
}

impl Store {
    fn add(&mut self, kind: u8, [a, b]: [u64; 2], rest: &[u8]) {
        let mut body = Vec::with_capacity(16 + rest.len());
        body.extend(a.to_le_bytes());
        body.extend(b.to_le_bytes());
        body.extend(rest);
        let mut out = vec![kind];
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(fnv(&body).to_le_bytes());
        out.extend(body);
        // (One write: a crash leaves at most one cut-off entry, which the next start takes off.)
        if let Err(e) = self.file.write_all(&out) {
            log::warn!("keeping a shader: {e}");
        }
    }
}

fn deflate(words: &[u32]) -> Vec<u8> {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&bytes).and_then(|()| e.finish()).unwrap_or_default()
}

fn inflate(data: &[u8]) -> Option<Vec<u32>> {
    let mut bytes = Vec::new();
    flate2::read::DeflateDecoder::new(data).read_to_end(&mut bytes).ok()?;
    let words = bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    (!bytes.is_empty() && bytes.len().is_multiple_of(4)).then(|| words.collect())
}

pub(super) fn seen(float: &FloatControls, (pass, shader, index): (&str, usize, usize)) {
    let _ = FLOAT.set(*float);
    if locked(&PASSES).insert((pass.to_owned(), shader, index))
        && let Some(s) = locked(&STORE).as_mut()
    {
        s.add(PASS, [shader as u64, index as u64], pass.as_bytes());
    }
}

/// The effect passes programs were asked for so far (scene pass, shader, pass), in this run or an earlier one.
pub(super) fn asked() -> Vec<(String, usize, usize)> {
    locked(&PASSES).iter().cloned().collect()
}

/// A shader's SPIR-V (a pixel shader's with its vertex shader `vertex`).
pub(super) fn get(code: &[u8], vertex: Option<&[u8]>, float: &FloatControls) -> Result<Vec<u32>, String> {
    let key = (fnv(code), vertex.map_or(0, fnv));
    if let Some(v) = locked(&SPIRV).get(&key) {
        return Ok(v.clone());
    }
    let kept =
        locked(&STORE).as_ref().filter(|s| s.float == float.bits()).and_then(|s| s.spirv.get(&key).cloned());
    if let Some(v) = kept.and_then(|d| inflate(&d)) {
        locked(&SPIRV).insert(key, v.clone());
        return Ok(v);
    }
    let v = aerugo_dxbc::to_spirv(code, vertex, float).map_err(|e| e.to_string())?;
    let new = locked(&SPIRV).insert(key, v.clone()).is_none();
    if new && locked(&STORE).as_ref().is_some_and(|s| s.float == float.bits()) {
        let data = deflate(&v);
        if let Some(s) = locked(&STORE).as_mut() {
            s.add(SHADER, [key.0, key.1], &data);
        }
    }
    Ok(v)
}

/// Translate an effect variant's shaders of the passes programs were asked for so far (any thread; one that does
/// not translate is reported by the program that wants it).
pub(super) fn ahead(effect: &aerugo_formats::effect::Effect) {
    let Some(float) = FLOAT.get() else { return };
    for (kind, shader, index) in asked() {
        let pass = effect.scene_passes.iter().find(|s| s.kind == kind);
        let pass = pass.and_then(|s| s.shaders.get(shader)).and_then(|s| s.get(index));
        if let Some((vs, ps)) = pass.and_then(|p| p.vertex.as_ref().zip(p.fragment.as_ref())) {
            let _ = get(vs, None, float);
            let _ = get(ps, Some(vs), float);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_keeps_whole_entries() {
        let path = std::env::temp_dir().join(format!("aerugo-shaders-{}", std::process::id()));
        let words: Vec<u32> = (0..5000).map(|k| k * k).collect();
        {
            let (mut s, passes) = open_store(&path, 5).unwrap();
            assert!(passes.is_empty() && s.spirv.is_empty());
            s.add(PASS, [3, 1], b"Opaque");
            s.add(SHADER, [7, 9], &deflate(&words));
            s.add(SHADER, [8, 9], &deflate(&words));
        }
        // Cut off in the middle of the last entry: the ones before it are there, and new ones go on after them.
        let len = std::fs::metadata(&path).unwrap().len();
        std::fs::File::options().write(true).open(&path).unwrap().set_len(len - 10).unwrap();
        {
            let (mut s, passes) = open_store(&path, 5).unwrap();
            assert_eq!(passes, [("Opaque".to_owned(), 3, 1)]);
            assert_eq!(s.spirv.len(), 1);
            assert_eq!(inflate(&s.spirv[&(7, 9)]).unwrap(), words);
            s.add(SHADER, [1, 0], &deflate(&words[..10]));
        }
        assert_eq!(open_store(&path, 5).unwrap().0.spirv.len(), 2);
        // Another device's float controls: begun anew.
        assert!(open_store(&path, 6).unwrap().0.spirv.is_empty());
        assert!(open_store(&path, 6).unwrap().1.is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
