//! FMOD Designer event projects (`*.fev`, RIFF `FEV `). The games use only simple events: each event plays
//! one sound definition with one waveform, named like the event, from the project's banks
//! (`<project>_bankNN.fsb` beside the `.fev`). The sound-effect projects come with tables that give each sequence its
//! events.

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FevError {
    #[error("not an FMOD event project")]
    NotFev,
    #[error("file ends early ({0})")]
    Truncated(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Project {
    pub name: String,
    /// Event groups (e.g. `voice`, `music`, `loop`, `nonloop`).
    pub groups: Vec<String>,
    /// Event names in project order (index = sound definition number).
    pub events: Vec<String>,
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, FevError> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(FevError::Truncated("u32"))
}

/// Find a chunk by id inside RIFF data (descending into LIST chunks).
fn find_chunk<'a>(d: &'a [u8], mut p: usize, end: usize, id: &[u8; 4]) -> Option<&'a [u8]> {
    while p + 8 <= end {
        let cid = &d[p..p + 4];
        let size = u32_at(d, p + 4).ok()? as usize;
        if cid == b"LIST" {
            if let Some(found) = find_chunk(d, p + 12, (p + 8 + size).min(end), id) {
                return Some(found);
            }
        } else if cid == id {
            return d.get(p + 8..p + 8 + size);
        }
        p += 8 + size + (size & 1);
    }
    None
}

/// The string table (`STRR`).
fn read_strings(strr: &[u8]) -> Result<Vec<String>, FevError> {
    let count = u32_at(strr, 0)? as usize;
    if count > strr.len() / 4 {
        return Err(FevError::Truncated("string table"));
    }
    let base = 4 + 4 * count;
    (0..count)
        .map(|i| {
            let off = base + u32_at(strr, 4 + 4 * i)? as usize;
            let s = strr.get(off..).ok_or(FevError::Truncated("string"))?;
            let n = s.iter().position(|&b| b == 0).unwrap_or(s.len());
            Ok(String::from_utf8_lossy(&s[..n]).into_owned())
        })
        .collect()
}

impl Project {
    pub fn parse(d: &[u8]) -> Result<Project, FevError> {
        if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"FEV " {
            return Err(FevError::NotFev);
        }
        let end = d.len().min(u32_at(d, 4)? as usize + 8);
        let name = find_chunk(d, 12, end, b"PROP")
            .and_then(|p| {
                let len = u32_at(p, 0).ok()? as usize;
                let s = p.get(4..4 + len)?;
                Some(String::from_utf8_lossy(s.split(|&b| b == 0).next()?).into_owned())
            })
            .unwrap_or_default();
        let strr = find_chunk(d, 12, end, b"STRR").ok_or(FevError::Truncated("string table"))?;
        let strings = read_strings(strr)?;
        // Sound definitions name their event and number: /__simpleevent_sounddef__/<event>_<n>.
        let mut defs: Vec<(usize, String)> = strings
            .iter()
            .filter_map(|s| {
                let rest = s.strip_prefix("/__simpleevent_sounddef__/")?;
                let (event, n) = rest.rsplit_once('_')?;
                Some((n.parse().ok()?, event.to_owned()))
            })
            .collect();
        defs.sort_by_key(|(n, _)| *n);
        let events: Vec<String> = defs.into_iter().map(|(_, e)| e).collect();
        let first_event = strings.iter().position(|s| events.first() == Some(s)).unwrap_or(strings.len());
        let groups = strings[..first_event].iter().filter(|s| !s.is_empty()).cloned().collect();
        Ok(Project { name, groups, events })
    }
}

/// A simple event of a project: its name (its waveform's too), its group, whether its sound loops and its volume
/// (linear; the game's Event::setVolume scales it).
#[derive(Debug, Clone, PartialEq)]
pub struct SimpleEvent {
    pub name: String,
    pub group: String,
    pub looping: bool,
    pub volume: f32,
    /// Its priority (+0x10; fmod_event.dll's EventI +0x40).
    pub priority: u32,
    /// How many of it may play at once (+0x14, at least 1: the instances fmod_event.dll makes for it).
    pub max_playbacks: u32,
    /// What a start past them does (+0x60): [`Steal`].
    pub steal: Steal,
}

/// The max playbacks behaviour (fmod_event.dll's event loader 100116a0 for version 0x450000: the word at +0x60;
/// 2..5 as below, anything else the oldest; EventI +0x70 bits 0x100 / 0x200 / 0x400 / 0x800 / 0x800000).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steal {
    Oldest,
    Newest,
    Quietest,
    Fail,
    FailIfQuietest,
}

impl Steal {
    fn of(v: u32) -> Steal {
        match v {
            2 => Steal::Newest,
            3 => Steal::Quietest,
            4 => Steal::Fail,
            5 => Steal::FailIfQuietest,
            _ => Steal::Oldest,
        }
    }
}

/// Reads the project chunk (`LGCY`) in order.
struct Reader<'a> {
    d: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self, n: usize) {
        self.at += n;
    }
    fn u32(&mut self) -> Result<u32, FevError> {
        let v = u32_at(self.d, self.at)?;
        self.at += 4;
        Ok(v)
    }
    /// A string with its length (its 0 counted) before it.
    fn skip_string(&mut self) -> Result<(), FevError> {
        let n = self.u32()? as usize;
        self.at += n;
        Ok(())
    }
    /// A category (name, volume, pitch, playbacks, mode) and the ones inside it.
    fn skip_category(&mut self, deep: usize) -> Result<(), FevError> {
        if deep > 16 {
            return Err(FevError::Truncated("categories"));
        }
        self.skip_string()?;
        self.skip(16);
        for _ in 0..self.u32()? {
            self.skip_category(deep + 1)?;
        }
        Ok(())
    }
}

/// The events of a project that has only simple events in groups without groups (the sound-effect projects).
pub fn simple_events(d: &[u8]) -> Result<Vec<SimpleEvent>, FevError> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"FEV " {
        return Err(FevError::NotFev);
    }
    let end = d.len().min(u32_at(d, 4)? as usize + 8);
    let strings = read_strings(find_chunk(d, 12, end, b"STRR").ok_or(FevError::Truncated("string table"))?)?;
    let string = |i: u32| strings.get(i as usize).cloned().ok_or(FevError::Truncated("event name"));
    let lgcy = find_chunk(d, 12, end, b"LGCY").ok_or(FevError::Truncated("project"))?;
    let mut r = Reader { d: lgcy, at: 8 };
    r.skip_string()?;
    for _ in 0..r.u32()? {
        // A bank: mode, streams, size, hash, a flag; its name.
        r.skip(24);
        r.skip_string()?;
    }
    r.skip_category(0)?;
    let mut events = Vec::new();
    for _ in 0..r.u32()? {
        let group = string(r.u32()?)?;
        if r.u32()? != 0 || r.u32()? != 0 {
            return Err(FevError::Truncated("a group's properties or groups"));
        }
        for _ in 0..r.u32()? {
            if r.u32()? != 0x10 {
                return Err(FevError::Truncated("an event that is not a simple one"));
            }
            let name = string(r.u32()?)?;
            // The GUID, then the event's properties (fmod_event.dll's loader 100116a0, version 0x450000): 0 its volume
            // (f32), 0x10 its priority, 0x14 its max playbacks, 0x60 their behaviour, 0x94 its index, 0xa2 the
            // sound's loop mode (0 loops, 1 plays once).
            r.skip(16);
            let mode = lgcy.get(r.at + 0xa2..r.at + 0xa4).ok_or(FevError::Truncated("event"))?;
            let volume = f32::from_bits(u32_at(lgcy, r.at)?);
            let priority = u32_at(lgcy, r.at + 0x10)?;
            let max_playbacks = u32_at(lgcy, r.at + 0x14)?.max(1);
            let steal = Steal::of(u32_at(lgcy, r.at + 0x60)?);
            events.push(SimpleEvent {
                name,
                group: group.clone(),
                looping: mode == [0, 0],
                volume,
                priority,
                max_playbacks,
                steal,
            });
            r.skip(206);
            for _ in 0..r.u32()? {
                r.skip_string()?;
            }
        }
    }
    Ok(events)
}

/// A sound-effect project's tables of sequences: `NNNN_common.txt` (sequence, index of its event in the group
/// `nonloop`) and `NNNN_loop.txt` (sequence, count, indices of its events in the group `loop`), binary in spite of their
/// names.
pub fn common_table(d: &[u8]) -> Vec<(i32, u32)> {
    words(d).chunks_exact(2).map(|w| (w[0] as i32, w[1])).collect()
}

pub fn loop_table(d: &[u8]) -> Vec<(i32, Vec<u32>)> {
    let words = words(d);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&[sequence, count]) = words.get(at..at + 2) {
        let Some(events) = words.get(at + 2..at + 2 + count as usize) else { break };
        out.push((sequence as i32, events.to_vec()));
        at += 2 + count as usize;
    }
    out
}

fn words(d: &[u8]) -> Vec<u32> {
    d.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// Folder of a project's banks and the bank file prefix (`…/voice/us/ffx_us_voice01.fev` →
/// `…/voice/us/ffx_us_voice01_bank`).
pub fn bank_prefix(fev_path: &str) -> String {
    format!("{}_bank", fev_path.trim_end_matches(".fev"))
}

/// The same project in the other voice language or music set: swaps `/voice/us/` ↔ `/voice/jp/` (and the
/// `_us_`/`_jp_` in the file name) or `/music/` ↔ `/music_ps2/`.
pub fn variant_path(fev_path: &str, japanese_voices: bool, original_music: bool) -> String {
    let mut p = fev_path.to_owned();
    if p.contains("/voice/") || p.contains("/sfx/") {
        let (from, to) = if japanese_voices { ("us", "jp") } else { ("jp", "us") };
        p = p
            .replace(&format!("/{from}/"), &format!("/{to}/"))
            .replace(&format!("_{from}_"), &format!("_{to}_"));
    }
    if original_music {
        if p.contains("/music/") {
            p = p.replace("/music/", "/music_ps2/").replace("_music.fev", "_music_ps2.fev");
        }
    } else if p.contains("/music_ps2/") {
        p = p.replace("/music_ps2/", "/music/").replace("_music_ps2.fev", "_music.fev");
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fev(strings: &[&str]) -> Vec<u8> {
        let mut strr = Vec::new();
        strr.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        let mut pool = Vec::new();
        for s in strings {
            strr.extend_from_slice(&(pool.len() as u32).to_le_bytes());
            pool.extend_from_slice(s.as_bytes());
            pool.push(0);
        }
        strr.extend(pool);
        let mut body = Vec::new();
        body.extend_from_slice(b"STRR");
        body.extend_from_slice(&(strr.len() as u32).to_le_bytes());
        body.extend(&strr);
        if strr.len() % 2 == 1 {
            body.push(0);
        }
        let mut d = Vec::new();
        d.extend_from_slice(b"RIFF");
        d.extend_from_slice(&(4 + body.len() as u32).to_le_bytes());
        d.extend_from_slice(b"FEV ");
        d.extend(body);
        d
    }

    #[test]
    fn events_follow_their_sound_definitions() {
        let d = fev(&[
            "",
            "loop",
            "nonloop",
            "b",
            "a",
            "/__simpleevent_sounddef__/b_0",
            "/__simpleevent_sounddef__/a_1",
        ]);
        let p = Project::parse(&d).unwrap();
        assert_eq!(p.events, vec!["b", "a"]);
        assert_eq!(p.groups, vec!["loop", "nonloop"]);
        assert_eq!(Project::parse(b"RIFF\0\0\0\0WAVE").unwrap_err(), FevError::NotFev);
    }

    #[test]
    fn sequence_tables() {
        let bytes = |w: &[u32]| w.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        assert_eq!(common_table(&bytes(&[1010, 0, 1011, 1])), vec![(1010, 0), (1011, 1)]);
        assert_eq!(
            loop_table(&bytes(&[50005, 2, 0, 1, 50006, 1, 2])),
            vec![(50005, vec![0, 1]), (50006, vec![2])]
        );
    }

    #[test]
    fn variants() {
        let v = "ffx_data/gamedata/ps3data/sound_pc/voice/us/ffx_us_voice01.fev";
        assert_eq!(
            variant_path(v, true, false),
            "ffx_data/gamedata/ps3data/sound_pc/voice/jp/ffx_jp_voice01.fev"
        );
        let m = "ffx_data/gamedata/ps3data/sound_pc/music/ffx_music.fev";
        assert_eq!(
            variant_path(m, false, true),
            "ffx_data/gamedata/ps3data/sound_pc/music_ps2/ffx_music_ps2.fev"
        );
        assert_eq!(variant_path(&variant_path(m, false, true), false, false), m);
        assert_eq!(bank_prefix(v), "ffx_data/gamedata/ps3data/sound_pc/voice/us/ffx_us_voice01_bank");
    }
}
