//! The event's sound sets and background sounds. A sound's record ("SeSep") carries the number of the sound-effect
//! project its sequence is in; an event's file has packs of them, loaded at its start (the first) and by 013d (the
//! others). At an event's end and a battle's start the sounds stop but the background ones that go on, which the next
//! start leaves alone; the others begin there.

use super::sound::SoundState;

fn word(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The projects of the records in a run of them, each once (SqsSeSeparateDataSend).
pub fn projects(mut records: &[u8]) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    while records.len() > 0x10 {
        let size = word(records, 0xc);
        if !records.starts_with(b"SeSep   ") || (size as i32) < 1 || size & 3 != 0 {
            break;
        }
        let Some(&[low, high]) = records.get(0x11..0x13) else { break };
        let project = i32::from(u16::from_le_bytes([low, high]));
        if !out.contains(&project) && out.len() < 0x100 {
            out.push(project);
        }
        records = records.get(size as usize..).unwrap_or_default();
    }
    out
}

/// The project of a wave bank (SqsBattleWaveDataSend).
pub fn wave_project(bank: &[u8]) -> Option<i32> {
    match bank {
        [b'W', b'D', low, high, ..] => Some(i32::from(i16::from_le_bytes([*low, *high]))),
        _ => None,
    }
}

/// The projects the game keeps from its start (DAT c54db0).
const KEPT: [i32; 3] = [0, 1, 2005];

/// One of the event's background sounds and its flags (the script header's table +0x2c, its list +0xc).
fn background(script: &[u8]) -> Vec<(i32, u32)> {
    let table = word(script, 0x2c) as usize;
    let list = if table == 0 { 0 } else { word(script, table + 0xc) as usize };
    if list == 0 {
        return Vec::new();
    }
    let n = (word(script, list) as i32).clamp(0, 0x1000) as usize;
    (0..n).map(|i| (word(script, list + 4 + 8 * i) as i32, word(script, list + 8 + 8 * i))).collect()
}

/// The music an event starts with (table +0x38, its top bit set): the music (0x100 and more: none) and the frames it
/// comes in over.
fn start_music(script: &[u8]) -> Option<(i32, i32)> {
    let table = word(script, 0x2c) as usize;
    let music = if table == 0 { 0 } else { word(script, table + 0x38) };
    (music >> 31 != 0).then_some(((music & 0xffff) as i32, (music >> 16 & 0x7fff) as i32))
}

impl SoundState {
    /// The sound system's start: the projects kept for the whole game.
    fn boot(&mut self) {
        for p in KEPT {
            self.cmd(0x30, [p, 1, 0, 0]);
        }
    }

    pub fn load_projects(&mut self, projects: &[i32]) {
        for &p in projects {
            self.cmd(0x30, [p, 0, 0, 0]);
        }
    }

    /// 871780: a group of the event's sound sets is loaded (its first one for −1).
    pub(super) fn load_group(&mut self, group: i32) {
        let pack = self.pack.clone();
        // (The first size has bit 30 set when there is a pack.)
        if word(&pack, 0) >> 30 == 1 {
            let size = |n: usize| (word(&pack, 4 * n) & if n == 0 { 0x3fff_ffff } else { !0 }) as usize;
            let n = group.max(0) as usize;
            let at = 0x20 + (0..n.min(8)).map(size).sum::<usize>();
            if n < 8 && size(n) != 0 {
                let end = (at + size(n)).min(pack.len());
                let found = projects(pack.get(at..end).unwrap_or_default());
                self.load_projects(&found);
            }
        }
        if group >= 0 {
            self.groups |= 1 << (group & 7);
        }
    }

    /// The groups 013d loaded (bit n: group n).
    pub(super) fn groups(&self) -> u8 {
        self.groups
    }

    /// SndSepClearMask: a background sound that goes on is noted: 0 noted, −1 it is already, 1 it is not.
    fn note_kept(&mut self, sound: i32, flags: u32) -> i32 {
        if self.kept.len() >= 8 {
            return 1;
        }
        if self.kept.iter().any(|&(s, _)| s == sound) {
            return -1;
        }
        let of_groups = if flags & 0x7e_0000 == 0 { flags | 0x1_0000 } else { flags };
        if of_groups & u32::from(self.groups | 1) << 16 == 0 {
            return 1;
        }
        self.kept.push((sound, flags | 0x8000));
        0
    }

    /// 866520: the event's sounds stop at its end, or at a battle's start; the background sounds whose flags say so go
    /// on. (`hold`: the projects are let go later.)
    pub(super) fn clear_sets(&mut self, script: &[u8], event_ends: bool, hold: bool) {
        self.kept.clear();
        let mut stay: Vec<i32> = Vec::new();
        for (sound, flags) in background(script) {
            let asks = if event_ends {
                flags & 1 != 0
            } else if flags & 2 != 0 {
                flags & 4 == 0
            } else {
                flags & 8 != 0
            };
            if asks && self.note_kept(sound, flags) != 1 && sound >= 0 && stay.len() < 15 {
                stay.push(sound);
            }
        }
        stay.truncate(8);
        self.kept_list = stay;
        self.cmd(0x37, [0; 4]);
        // (81e750: the projects go only when a sound stays.)
        if !self.kept_list.is_empty() && !hold {
            self.cmd(0x31, [0; 4]);
        }
        self.groups = 0;
    }

    /// SndSepClearAll(−1) with the event's sets forgotten (DAT 1325b78 and 1326bdc 0): no sequence sound stays.
    pub(super) fn forget_sets(&mut self) {
        self.kept.clear();
        self.kept_list.clear();
        self.cmd(0x37, [0; 4]);
        self.groups = 0;
    }

    /// TkSndUpdate2 and the start of 8658d0: the sounds that went on past the last event's end and are none of this
    /// one's fade out, over the frames their flags say.
    fn fade_others(&mut self, script: &[u8]) {
        let ours = background(script);
        let mut gone = Vec::new();
        for (sound, flags) in &mut self.kept {
            if *flags & 0x8000 == 0 || ours.iter().any(|(s, _)| s == sound) {
                continue;
            }
            *flags &= !0x8000;
            gone.push((
                *sound,
                match *flags {
                    f if f & 0x4000 != 0 => 0x168,
                    f if f & 0x2000 != 0 => 0x78,
                    _ => 0xf0,
                },
            ));
        }
        for (sound, frames) in gone {
            super::sound::sound_volume(self, sound, frames, 0);
        }
    }

    /// 8658d0: the event's background sounds start, at its start, or after a battle those with flag 4.
    pub(super) fn start_background(&mut self, script: &[u8], save28: u8, event_starts: bool) {
        for (sound, flags) in background(script) {
            let asks = if event_starts { flags & 0x80 == 0 } else { flags & 4 != 0 };
            if flags & 2 == 0 || flags & 0x300 != 0 || !asks {
                continue;
            }
            let volume = match (flags & 0x30, save28) {
                (0, 0) => 0x7f,
                (0, _) => 0x3f,
                _ => 0,
            };
            if self.kept.iter().any(|&(s, f)| s == sound && f & 0x8000 != 0) {
                continue;
            }
            let fades = flags & 0x1c00 != 0;
            self.play_simple(sound, 0x3f, if fades { 0 } else { volume });
            let frames = match flags {
                f if f & 0x1000 != 0 => 0x168,
                f if f & 0x800 != 0 => 0x78,
                f if f & 0x400 != 0 => 0xf0,
                _ => continue,
            };
            super::sound::sound_volume(self, sound, frames, volume);
        }
    }

    /// The event's end (872d20's sounds): sequence sounds off until the next one's start, the voice and the fanfare
    /// stopped, the event's sounds stopped (AtelEventRemoveSep).
    pub(super) fn event_ends(&mut self, script: &[u8]) {
        self.seq_off = true;
        self.cmd(0x0a, [0; 4]);
        self.stop_fanfare();
        (self.mask_a, self.mask_b) = (!0, !0);
        self.cmd(0x0a, [0; 4]);
        self.clear_sets(script, true, false);
    }

    /// The event's start (872ef0's sounds): its music read, its sound sets loaded (AtelEventSetUpSep), sequence sounds
    /// on, its background sounds and its music started. `first`: nothing played before it (the game's start).
    pub(super) fn event_starts(
        &mut self,
        voice: &mut super::voice::VoiceState,
        script: &[u8],
        save28: u8,
        first: bool,
    ) {
        if first {
            self.boot();
        }
        // 8734cb: the voice volume (and pan) back to their start.
        self.voice_volume = super::sound::VOICE_VOLUME;
        let music = start_music(script);
        if let Some((m, _)) = music {
            self.read_music(voice, m);
        }
        self.load_group(-1);
        self.seq_off = false;
        (self.mask_a, self.mask_b) = (!0, !0);
        self.fade_others(script);
        self.start_background(script, save28, true);
        // 865ac0.
        match music {
            Some((m, frames)) if m > 0xff => {
                if self.music_slot >= 0 {
                    self.fade_out(self.music_slot, frames);
                }
                self.music = -1;
            }
            Some((m, _)) if self.music_slot < 0 => {
                self.play_music(m);
                self.music = m;
            }
            Some((m, frames)) if self.music_slot != m => {
                self.event_play(m, frames);
                self.music = m;
            }
            _ => {}
        }
    }
}

/// MsVoiceStart ("SNDREG", after a battle), a state a call: the groups loaded are loaded again one by one, with two
/// calls between, then the background sounds start. The state's low byte is the original's, the next the group.
pub(super) fn register_again(s: &mut SoundState, script: &[u8], save28: u8, state: &mut u32) -> bool {
    let group = *state >> 8;
    match *state & 0xff {
        0 | 1 => *state = 4,
        2 => *state += 1,
        3 => *state += 1,
        4 => match (group..7).find(|g| (s.groups() | 1) & 1 << g != 0) {
            Some(g) => {
                s.load_group(g as i32);
                *state = (g + 1) << 8 | 2;
            }
            None => *state = 5,
        },
        5 => *state = 6,
        _ => {
            s.start_background(script, save28, false);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(sequence: u32, project: u16) -> Vec<u8> {
        let mut r = b"SeSep   ".to_vec();
        r.extend(sequence.to_le_bytes());
        r.extend(20u32.to_le_bytes());
        r.push(1);
        r.extend(project.to_le_bytes());
        r.push(0);
        r
    }

    #[test]
    fn records_name_their_projects() {
        let run = [record(71001, 2000), record(71002, 2000), record(5, 0), vec![0; 20]].concat();
        assert_eq!(projects(&run), vec![2000, 0]);
        assert_eq!(wave_project(b"WD\x0a\x00"), Some(10));
        assert_eq!(wave_project(b"XX\x0a\x00"), None);
    }

    /// The header's table at 0x40: its list of background sounds at 0x80, its music word.
    fn script(sounds: &[(u32, u32)], music: u32) -> Vec<u8> {
        let mut d = vec![0u8; 0x100];
        let mut put = |at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0x2c, 0x40);
        put(0x40 + 0xc, 0x80);
        put(0x40 + 0x38, music);
        put(0x80, sounds.len() as u32);
        for (i, s) in sounds.iter().enumerate() {
            put(0x84 + 8 * i, s.0);
            put(0x88 + 8 * i, s.1);
        }
        d
    }

    #[test]
    fn background_sounds_start_and_stay() {
        let mut s = SoundState::default();
        let mut v = super::super::voice::VoiceState::default();
        s.pack = {
            let mut p = vec![0u8; 0x20];
            p[..4].copy_from_slice(&(0x4000_0000u32 | 20).to_le_bytes());
            p.extend(record(60001, 800));
            p.into()
        };
        // One that goes on at the event's end, one that fades in, one that does not start by itself.
        let d = script(&[(60001, 3), (60002, 2 | 0x400), (60003, 2 | 0x80)], 0x8000_0000 | 30 << 16 | 12);
        s.event_starts(&mut v, &d, 0, true);
        let ids: Vec<(u32, i32)> = s.cmds.iter().map(|c| (c.id, c.args[0])).collect();
        assert_eq!(
            ids,
            vec![
                (0x30, 0),
                (0x30, 1),
                (0x30, 2005),
                (0x28, 12),
                (0x30, 800),
                (0x33, 60001),
                (0x33, 60002),
                (0x3c, 60002),
                (0x27, 12),
                (0x23, 12)
            ]
        );
        assert_eq!((s.cmds[6].args[1], s.cmds[7].args), (0, [60002, 0x7f, 0xf0, 0]));
        s.cmds.clear();
        s.event_ends(&d);
        assert_eq!(s.kept_list, vec![60001]);
        assert!(s.seq_off && s.cmds.iter().any(|c| c.id == 0x31));
        s.cmds.clear();
        // The next event has it too: it plays on.
        s.event_starts(&mut v, &d, 0, false);
        assert!(!s.cmds.iter().any(|c| c.id == 0x33 && c.args[0] == 60001));
        assert!(s.cmds.iter().any(|c| c.id == 0x33 && c.args[0] == 60002));
    }

    /// The village's birds, then the temple: what the next event does not list fades out, once.
    #[test]
    fn a_sound_the_next_event_does_not_have_fades_out() {
        let mut v = super::super::voice::VoiceState::default();
        for (flags, frames) in [(3, 0xf0), (0x2003, 0x78), (0x4003, 0x168)] {
            let mut s = SoundState::default();
            let village = script(&[(60001, flags)], 0);
            s.event_starts(&mut v, &village, 0, false);
            s.event_ends(&village);
            s.cmds.clear();
            let temple = script(&[(60002, 3)], 0);
            s.event_starts(&mut v, &temple, 0, false);
            let fades: Vec<[i32; 4]> = s.cmds.iter().filter(|c| c.id == 0x3c).map(|c| c.args).collect();
            assert_eq!(fades, vec![[60001, 0, frames, 0]]);
            assert!(s.cmds.iter().any(|c| c.id == 0x33 && c.args[0] == 60002));
            // And it stops for good when the temple ends.
            s.event_ends(&temple);
            assert_eq!(s.kept_list, vec![60002]);
        }
    }
}
