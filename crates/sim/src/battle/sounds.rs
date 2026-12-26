//! The battle's sounds: sequences played on a record's place and followed while they play (volume and pan by where
//! the place is from the camera), their fades, and the records' own sound lists (out of their data files).

use super::records::{self as r, Fields};
use super::{Battle, FieldCall};
use crate::chr::elements::{IDENTITY, Mat, apply4};

/// What the sound layer is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCall {
    Play {
        sound: i32,
        pan: i32,
        volume: i32,
    },
    /// The same, unless it plays already (SndIsSepPlay).
    PlayUnlessPlaying {
        sound: i32,
        pan: i32,
        volume: i32,
    },
    Stop(i32),
    Volume(i32, i32),
    Pan(i32, i32),
    /// A sequence's volume over frames.
    Fade {
        sound: i32,
        frames: i32,
        volume: i32,
    },
    /// The battle's stream: a sequence of its own started, and its volume and pan.
    Stream {
        sequence: i32,
        volume: i32,
        pan: i32,
    },
    StreamVolume(i32),
    StreamPan(i32),
    StreamStop,
    /// A sound-effect project loaded.
    Load(i32),
    /// A shout of the battle voices.
    Shout(u8),
    /// The music that plays, to a volume over frames.
    MusicVolume {
        volume: i32,
        frames: i32,
    },
}

/// Which point of a record a sound sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Place,
    Top,
    Center,
    Bottom,
}

/// A sound that plays (MsSEP3D's list).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// The point it follows (none: it stays).
    pub follow: Option<At>,
    pub slot: u8,
    /// Frames before its first look.
    pub wait: u8,
    /// A fade's frames (0: none) and the ones left.
    pub fade: i16,
    pub left: i16,
    pub id: u32,
    pub place: [f32; 4],
    /// The sound layer plays it (as it last said).
    pub playing: bool,
}

/// The battle's sounds.
#[derive(Debug, Clone, PartialEq)]
pub struct Sounds {
    pub list: Vec<Placed>,
    /// The camera's view as the frame's sounds are placed by.
    pub view: Mat,
    /// The records sound 9 was asked on (MsChrSEplay: each once a battle).
    once: Vec<usize>,
    /// The effect files' sequences cued, each with the masks that hold it (DAT 23c37a0).
    pub effect_banks: Vec<(i32, u32)>,
    /// The stream sequence cued last (−1 none) and the records of the two cued streams.
    pub stream_sequence: i32,
    pub streams: [u32; 2],
}

impl Default for Sounds {
    fn default() -> Self {
        Sounds {
            list: Vec::new(),
            view: IDENTITY,
            once: Vec::new(),
            effect_banks: Vec::new(),
            stream_sequence: -1,
            streams: [0; 2],
        }
    }
}

const LIST: usize = 16;

/// MsSEP3Dregist: the point of a record.
fn place(b: &Battle, at: At, slot: u8) -> [f32; 4] {
    let s = usize::from(slot);
    let mut p = super::places::chr_place(b, s);
    if s >= r::FULL_SLOTS {
        return p;
    }
    // (A record off the ground, or a special formation's, has its place at its middle.)
    let middle = b.records.get(s).u8_at(0x505) != 0 || b.formation_byte(3) != 0;
    let height = f64::from(super::natives::chr_height(b, s));
    let y = f64::from(p[1]);
    p[1] = match (at, middle) {
        (At::Place, _) | (At::Center, true) | (At::Bottom, false) => y,
        (At::Center, false) | (At::Top, true) => y - height * 0.5,
        (At::Top, false) => y - height,
        (At::Bottom, true) => y + height * 0.5,
    } as f32;
    p
}

/// op_3d_vol_pan_get: the volume (times `share` of 256) and the pan of a place in the camera's view.
pub fn volume_pan(view: &Mat, place: [f32; 4], share: i32) -> (i32, i32) {
    let p = apply4(view, place);
    let far = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    let volume = (far * -0.064_583_33 + 129.066_67).clamp(96.0, 127.0);
    let volume = ((volume as i32 * share) / 256).min(0x7f);
    let turn = f64::from((0.0 - p[2]).atan2(0.0 - p[0]));
    // (The original divides by its own shorter π.)
    let turn = f64::from((f64::from(turn as f32) * 2048.0 / f64::from(f32::from_bits(0x4049_0fd8))) as f32);
    let turn = ((-turn - 1024.0) as i64 as i32 & 0xfff) as f32;
    const K: f32 = 0.041_666_668;
    let side = if turn > 1024.0 && turn < 3072.0 {
        if turn < 2048.0 { (2048.0 - turn) * K } else { -((turn - 2048.0) * K) }
    } else if turn < 1024.0 {
        turn * K
    } else {
        -((4096.0 - turn) * K)
    };
    (volume, (side + 64.0).clamp(32.0, 96.0) as i32)
}

/// MsMusicVolume (7a0090): the music that plays to `volume` over `frames`.
pub fn music_volume(b: &mut Battle, volume: i32, frames: i32) {
    ask(b, SoundCall::MusicVolume { volume, frames });
}

pub(super) fn ask(b: &mut Battle, call: SoundCall) {
    b.field_calls.push(FieldCall::Sound(call));
}

/// 7a0a30(kind, slot, id, again): play a sound on a record's point; one that plays already goes on as it is with
/// `again`, else starts again. On no record (0xff) it plays in the middle at full volume.
pub fn play(b: &mut Battle, at: At, follows: bool, slot: u8, id: u32, again: bool) {
    if b.globals.sounds_off {
        return;
    }
    let found = b.sounds.list.iter().position(|s| s.id == id);
    if found.is_some() && again || found.is_none() && b.sounds.list.len() >= LIST {
        return;
    }
    let (mut pan, mut volume) = (0x3f, 0x7f);
    if slot != 0xff {
        let place = place(b, at, slot);
        (volume, pan) = volume_pan(&b.sounds.view, place, 0x100);
        let entry = Placed {
            follow: follows.then_some(at),
            slot,
            wait: 1,
            fade: 0,
            left: 0,
            id,
            place,
            playing: true,
        };
        match found {
            Some(i) => b.sounds.list[i] = entry,
            None => b.sounds.list.push(entry),
        }
    }
    ask(b, SoundCall::Play { sound: id as i32, pan, volume });
}

/// MsSEP3Dprocess: each sound goes once it has ended, else takes its fade, its place and its volume and pan.
pub fn frame(b: &mut Battle) {
    let mut list = std::mem::take(&mut b.sounds.list);
    let view = b.sounds.view;
    list.retain_mut(|s| {
        if s.wait != 0 {
            s.wait -= 1;
            return true;
        }
        if !s.playing {
            return false;
        }
        let mut share = 0x100;
        if s.fade != 0 {
            s.left -= 1;
            if s.left < 1 {
                share = 0;
                ask(b, SoundCall::Stop(s.id as i32));
            } else {
                share = (i32::from(s.left) << 8) / i32::from(s.fade);
            }
        }
        if let Some(at) = s.follow {
            s.place = place(b, at, s.slot);
        }
        let (volume, pan) = volume_pan(&view, s.place, share);
        ask(b, SoundCall::Volume(s.id as i32, volume));
        ask(b, SoundCall::Pan(s.id as i32, pan));
        true
    });
    b.sounds.list = list;
    b.globals.last_sound = 0;
    b.globals.last_shout = 0;
}

/// MsRegSEfade: a sound that plays and does not fade yet fades out over these frames.
pub fn fade(b: &mut Battle, id: u32, frames: i32) {
    if let Some(s) = b.sounds.list.iter_mut().find(|s| s.id == id && s.fade == 0) {
        (s.fade, s.left) = (frames as i16, frames as i16);
    }
}

/// 7a00d0: a registered sound's fade; whether there is a sound.
pub fn reg_fade(b: &mut Battle, sound: u32, frames: i32) -> bool {
    if sound != 0 {
        fade(b, sound | 0x8000_0000, frames);
    }
    sound != 0
}

/// 7a08e0: every sound that does not fade yet fades out over these frames.
pub fn fade_all(b: &mut Battle, frames: i32) {
    for s in b.sounds.list.iter_mut().filter(|s| s.fade == 0) {
        (s.fade, s.left) = (frames as i16, frames as i16);
    }
}

/// MsRegSEplay: a registered sound on a record's middle, not twice in a row; its id with bit 31 (0: none).
pub fn reg_play(b: &mut Battle, slot: u8, sound: u32) -> u32 {
    let id = sound | 0x8000_0000;
    if sound == 0 || b.globals.last_sound == id {
        return 0;
    }
    play(b, At::Center, false, slot, id, false);
    b.globals.last_sound = id;
    id
}

/// MsRegSEplay2: the same, left alone while it plays.
pub fn reg_play_on(b: &mut Battle, slot: u8, sound: u32) -> u32 {
    if sound == 0 {
        return 0;
    }
    play(b, At::Center, false, slot, sound | 0x8000_0000, true);
    sound | 0x8000_0000
}

/// MsChrSEplay3: the record's own sound `n` on its middle, not twice in a row; its id (0: none).
pub fn chr_play(b: &mut Battle, slot: usize, n: i32) -> u32 {
    if slot >= r::FULL_SLOTS {
        return 0;
    }
    let id = chr_sound(b, slot, n);
    if id == 0 || b.globals.last_shout == id {
        return 0;
    }
    play(b, At::Center, false, slot as u8, id, false);
    b.globals.last_shout = id;
    id
}

/// Ch_EffectOutWalk: a motion's sound of a record that is shown (and not faded out).
pub fn motion_play(b: &mut Battle, slot: usize, n: i32) {
    let Some(body) = b.bodies.get(slot) else { return };
    let owner = (body.chr.u32(0x18c) & 0xff) as usize;
    if owner >= r::FULL_SLOTS {
        return;
    }
    let rec = b.records.get(owner);
    if rec.u8_at(0x15) != 0 && rec.f32_at(0x40) != 0.0 {
        chr_play(b, owner, n);
    }
}

/// 79fda0: the same, left alone while it plays.
pub fn chr_play_on(b: &mut Battle, slot: usize, n: i32) -> u32 {
    let id = if slot < r::FULL_SLOTS { chr_sound(b, slot, n) } else { 0 };
    if id != 0 {
        play(b, At::Center, false, slot as u8, id, true);
    }
    id
}

/// MsChrSEfade: the record's own sound `n` fades out.
pub fn chr_fade(b: &mut Battle, slot: usize, n: i32, frames: i32) {
    let id = if slot < r::FULL_SLOTS { chr_sound(b, slot, n) } else { 0 };
    if id != 0 {
        fade(b, id, frames);
    }
}

/// MsChrSEplay: whether the record's sound 9 has not been asked yet (nine records at most).
pub fn once(b: &mut Battle, slot: usize) -> bool {
    if b.sounds.once.contains(&slot) || b.sounds.once.len() >= 9 {
        return false;
    }
    b.sounds.once.push(slot);
    true
}

/// MsChrSEplay2 (slot, n): the slot's sound `n` (0–0x20; 6 only for a record with its footsteps on that has not
/// fallen) from its table (CHR_SOUNDS: the party's below 8, slots 0x14–0x1b their own, else the others'): the
/// low byte plus a step of a four / two step counter (+0x410, flags 0x100 / 0x200) or of the formation's special
/// byte (bit 0 with 0x400, 8 with 0x800); kind 0x1000 the battle's common list (nothing fills it), 0x2000 the
/// number itself with bit 31, else the lead's own sound list.
pub fn chr_sound(b: &mut Battle, slot: usize, n: i32) -> u32 {
    let table = if slot < 8 {
        0
    } else if !(0x14..=0x1b).contains(&slot) {
        1
    } else {
        2
    };
    let rec = b.records.get(slot);
    if n == 6 {
        if rec.u8_at(0x40f) == 0 || rec.u8_at(r::DEATH_STATE) != 0 {
            return 0;
        }
    } else if !(0..=0x20).contains(&n) {
        return 0;
    }
    let v = crate::traced_tables::CHR_SOUNDS[table][n as usize];
    let mut step: u16 = 0;
    for (flag, count) in [(0x100, 4), (0x200, 2)] {
        if v & flag != 0 {
            let k = i32::from(b.records.get(slot).u8_at(0x410) as i8) % count;
            step = k as i16 as u16;
            b.records.get_mut(slot).set_u8(0x410, (k + 1) as u8);
        }
    }
    let special = b.formation_byte(3);
    if v & 0x400 != 0 {
        step = u16::from(special & 1);
    }
    if v & 0x800 != 0 && special != 0 {
        step = 8;
    }
    let k = (v & 0xff).wrapping_add(step);
    match v & 0xf000 {
        0x1000 => 0,
        0x2000 => u32::from(k) | 0x8000_0000,
        _ => {
            let lead = usize::from(b.records.get(slot).u8_at(0x14));
            let l = b.records.get(lead);
            if l.u8_at(0xf2c) != 0 && k < 0x20 { l.u32_at(0xeac + 4 * usize::from(k)) } else { 0 }
        }
    }
}

/// MsRegistSEdata on a record: its sound list out of its data (the first part's entries: each a sequence, its number
/// at +8; the other parts' wave banks), their projects loaded, counted as transferred at once.
pub fn register_data(b: &mut Battle, slot: usize, data: &[u8]) {
    let word =
        |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) as usize;
    let parts = word(0);
    let mut any = false;
    let mut loads = Vec::new();
    for part in 0..parts.min(16) {
        let at = word(4 + 4 * part);
        if at == 0 {
            continue;
        }
        let count = word(at).min(0x400);
        let entries: Vec<usize> = (0..count).map(|i| word(at + 4 + 4 * i)).collect();
        let Some(&first) = entries.iter().find(|&&e| e != 0) else { continue };
        any = true;
        // (What is sent goes from the first entry to the word after the list.)
        let sent = data.get(first..word(at + 4 + 4 * count).min(data.len())).unwrap_or_default();
        if part == 0 {
            for (i, &entry) in entries.iter().enumerate().take(0x20) {
                if entry != 0 {
                    b.records.get_mut(slot).set_u32(0xeac + 4 * i, word(entry + 8) as u32);
                }
            }
            loads.extend(crate::field::sound_sets::projects(sent));
        } else if sent.len() < 0x3_0000 {
            loads.extend(crate::field::sound_sets::wave_project(sent));
        }
    }
    for project in loads {
        ask(b, SoundCall::Load(project));
    }
    if any {
        b.records.get_mut(slot).set_u8(0xf2c, 1);
    }
}

/// The shouts a party member (0–7) has (DAT c42510; 0xff none).
const SHOUTS: [[u8; 8]; 8] = [
    [1, 2, 3, 4, 5, 6, 7, 0xff],
    [8, 9, 0xff, 0xff, 0xff, 10, 11, 0xff],
    [12, 13, 14, 15, 16, 17, 18, 0xff],
    [19, 20, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    [21, 22, 23, 24, 25, 26, 27, 0xff],
    [28, 29, 30, 31, 32, 33, 34, 0xff],
    [35, 36, 37, 38, 39, 40, 41, 42],
    [43, 44, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
];

/// MsSoundStreamPlay: a member's shout, or shout `n` itself with none.
pub fn shout(b: &mut Battle, member: i32, n: i32) {
    // (Noted as a stream until the sound layer's next frame.)
    b.globals.voice_stream = true;
    if member < 0 {
        ask(b, SoundCall::Shout(n as u8));
    } else if let Some(&s) = SHOUTS.get(member as usize).and_then(|l| l.get(n as usize))
        && s != 0xff
    {
        ask(b, SoundCall::Shout(s));
    }
}

/// SndStopBattleStream, SndStopStream.
pub fn stream_stop(b: &mut Battle) {
    ask(b, SoundCall::StreamStop);
}

/// op_oef2_sep_free_all: the effect files' sounds cued under `mask` stopped and forgotten.
pub fn effect_banks_free(b: &mut Battle, mask: u32) {
    let mut stopped = Vec::new();
    b.sounds.effect_banks.retain_mut(|(sequence, held)| {
        if *held & mask == 0 {
            return true;
        }
        *held &= !mask;
        if *held == 0 {
            stopped.push(*sequence);
        }
        *held != 0
    });
    for s in stopped {
        ask(b, SoundCall::Stop(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place ahead is in the middle; beside it, to that side; far ones are quieter, never under 96.
    #[test]
    fn places_are_heard_where_they_are() {
        let (v, p) = volume_pan(&IDENTITY, [0.0, 0.0, 10.0, 1.0], 0x100);
        assert_eq!((v, p), (127, 64));
        let (far, _) = volume_pan(&IDENTITY, [0.0, 0.0, 5000.0, 1.0], 0x100);
        assert_eq!(far, 96);
        let side = |x: f32| volume_pan(&IDENTITY, [x, 0.0, 10.0, 1.0], 0x100).1;
        assert_eq!(side(5.0) + side(-5.0), 127);
        assert!(side(5.0) < side(-5.0) || side(5.0) > side(-5.0));
        assert_eq!(volume_pan(&IDENTITY, [0.0, 0.0, 10.0, 1.0], 0x80).0, 63);
    }
}
