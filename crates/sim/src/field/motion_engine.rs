//! The character engine's motion player, as the original runs it.
//!
//! A motion id is a character id (high 16 bits) and an entry number (low 16 bits). The engine keeps a list of
//! loaded motion groups; setting a motion finds the first entry with that number in the groups of that character
//! id (in list order) and points the character's sequence at the entry's bytecode. Each frame the sequence runs
//! until it waits:
//!
//! - 0: end (the character stops playing once its range is done);
//! - 1 record, plays, from, to: play a frame range of a motion record (`from`/`to` index the record's frame
//!   table; the range ends a frame later unless either `to` or `plays` is 1), `plays` times (0: for ever);
//! - 2: wait until the range is done;
//! - 3 n: wait n frames;
//! - 4 i: jump through the entry's jump table;
//! - 5: stop;
//! - 6 n: wait until the play count (native 5022) reaches n.
//!
//! The frame clock counts 1/256 frames and advances each frame by speed × motion speed × rate / 0x1E00. A range
//! loops by its length until its plays run out; the last play stops on its last whole frame. Channels with frame
//! values are decoded up to the frame after the clock (wrapping back to the start decodes from the start again,
//! keeping the old value as the previous one) and interpolated by the clock's fraction (rotations the short way
//! round within a turn). The character's joints then move towards those values by a 1/n share of the way, n
//! counting down from the motion's blend length (4 frames unless a script set another) to 1.

use crate::chr::{
    BLEND, BLEND_LEFT, BLENDED, Chr, EVENTS_SHOWN, FLAGS, MOTION, MOTION_CLOCK, MOTION_SHOWN, MOTION_SPEED,
    MOTION_STEP, MOTION_STOPPED, MOTION_WAIT, NEXT_BLEND, NEXT_PLAYS, PLAY_COUNT, PLAYS_FRAMES, RANGE_RUNS,
    RANGE_SPEED, SEQUENCE_HALTED,
};
use std::sync::Arc;

use aerugo_formats::motion::{Channel, MotionEvent, MotionGroup};

/// A motion file the engine has loaded: kind (0 a character's resident file, 1 an event's, 2 the shared party
/// file), resident number and character id.
pub type FileKey = (u8, u16, u16);

/// The engine's motion group slots (100). Adding a file puts each of its groups in the first free slot; motion
/// lookups go through the slots in order. The host carries the slots from event to event: every event change
/// removes all files but the shared party file, which keeps its slots.
#[derive(Debug, Clone, Default)]
pub struct Groups {
    slots: Vec<Option<(FileKey, Arc<MotionGroup>)>>,
    /// Files read before (in the game's file cache: they load without waiting).
    read_before: Vec<FileKey>,
    /// The shared party motion file was asked for (a game started) and lands with the next read that waits.
    pub party_pending: bool,
}

/// How many motion groups the engine holds at once.
const SLOTS: usize = 100;

impl Groups {
    /// Whether a file is loaded.
    pub fn has(&self, key: FileKey) -> bool {
        self.slots.iter().flatten().any(|(k, _)| *k == key)
    }

    /// Whether a file was read before (it loads without waiting).
    pub fn cached(&self, key: FileKey) -> bool {
        self.read_before.contains(&key)
    }

    /// Add a file's groups (in file order) to the first free slots.
    pub fn add(&mut self, key: FileKey, groups: Vec<MotionGroup>) {
        if !self.read_before.contains(&key) {
            self.read_before.push(key);
        }
        for g in groups {
            let g = Some((key, Arc::new(g)));
            match self.slots.iter().position(Option::is_none) {
                Some(i) => self.slots[i] = g,
                None if self.slots.len() < SLOTS => self.slots.push(g),
                None => log::warn!("motion groups: all {SLOTS} slots are taken"),
            }
        }
    }

    /// Remove a file's groups.
    pub fn remove(&mut self, key: FileKey) {
        for s in &mut self.slots {
            if s.as_ref().is_some_and(|(k, _)| *k == key) {
                *s = None;
            }
        }
    }

    /// Remove every file but the shared party file.
    pub fn remove_all_but_party(&mut self) {
        for s in &mut self.slots {
            if s.as_ref().is_some_and(|(k, _)| k.0 != 2) {
                *s = None;
            }
        }
    }

    /// The loaded files in slot order (each once).
    pub fn files(&self) -> Vec<FileKey> {
        let mut out = Vec::new();
        for (k, _) in self.slots.iter().flatten() {
            if !out.contains(k) {
                out.push(*k);
            }
        }
        out
    }

    /// The file, group and entry motion `id` names: the first entry with its number in the groups of its
    /// character id.
    pub fn find(&self, id: i32) -> Option<(FileKey, Arc<MotionGroup>, usize)> {
        let chr = ((id >> 16) & 0xFFFF) as u16;
        let number = (id & 0xFFFF) as u16;
        self.slots
            .iter()
            .flatten()
            .filter(|(_, g)| g.chr_id == chr)
            .find_map(|(k, g)| g.entries.iter().position(|&(n, _)| n == number).map(|e| (*k, g.clone(), e)))
    }
}

/// One joint channel: what the motion asks for (`target`) and where the joint is (`current`). Rotations are in
/// turns, translations and scales in 1/4096 of the file's units (×4096 makes them file values).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChannelState {
    pub target: f32,
    pub current: f32,
    rotation: bool,
    prev: i16,
    cur: i16,
}

/// Where a character's sequence is.
#[derive(Debug, Clone, PartialEq)]
enum Pc {
    /// In a group's data.
    Data(usize),
    /// In the engine's own sequence for frame ranges.
    Range(usize),
}

/// The engine's own sequence for frame ranges (the byte at c49789): over with its range.
const RANGE_SEQUENCE: [u8; 1] = [0];

/// A model's joint relation to another character's motions (`.chr` section 4): the motion's joint k drives the
/// model's joint `map[k]` (0xFFFF: none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub owner: u16,
    pub map: Vec<u16>,
}

/// The joint relations of a character's `.chr` data: section 4 (offset at 0x30, count at 0x34) lists records of
/// {owner character id, joint count, …, the joint map from +8}.
pub fn chr_relations(d: &[u8]) -> Vec<Relation> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let u16_at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (Some(at), Some(n)) = (u32_at(0x30), u32_at(0x34)) else { return Vec::new() };
    if at == 0 {
        return Vec::new();
    }
    let n = i32::from(n as i16).max(0) as usize;
    (0..n)
        .filter_map(|i| {
            let r = u32_at(at as usize + 4 * i)? as usize;
            let owner = u16_at(r)?;
            let count = usize::from(u16_at(r + 2)?);
            let map = (0..count).map(|k| u16_at(r + 8 + 2 * k)).collect::<Option<Vec<u16>>>()?;
            Some(Relation { owner, map })
        })
        .collect()
}

/// How setting a motion went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetMotion {
    Set,
    /// The motion is already set (and not stopped).
    Same,
    /// No loaded group has it.
    Missing,
}

/// A character's motion player: what a motion needs beside the body's record. The state the scripts, the effects and
/// the battle read and set too (the motion, its clock, speed, blend, the motion wait …) is in the record
/// ([`crate::chr`]) alone.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// The entry the sequence belongs to, and the file it came from.
    entry: Option<(Arc<MotionGroup>, usize)>,
    pub motion_file: Option<FileKey>,
    /// The joint relation a motion of another character's plays through.
    remap: Option<Arc<Relation>>,
    /// Joints any motion has set (the others keep the model's own pose).
    touched: usize,
    pc: Option<Pc>,
    /// The motion record playing.
    record: Option<(Arc<MotionGroup>, usize)>,
    start: i32,
    /// The range's last frame (its end − 1, in 1/256 frames).
    last_frame: i32,
    len: i32,
    loops: i16,
    wait: i16,
    decoded: i32,
    /// Once the clock runs past the record's own frames: each stream's values as far as it has been read on.
    read_on: Vec<Vec<i16>>,
    rate: i32,
    /// The channels the last frame moved (the motion step sets their dirty bytes: all of them while the blend runs, then
    /// the ones with frame values); the element pass writes only those into the elements.
    pub dirty: Vec<bool>,
    /// The motion step ran this frame: only then the joints take its values, or ease towards them (838e3a → 838f70).
    pub posed: bool,
    /// Model joints × 9 channels: rotation X/Y/Z, translation X/Y/Z, scale X/Y/Z.
    pub channels: Vec<ChannelState>,
    streams: Vec<usize>,
}

/// The sequences' numbers: two bytes, the low one sign-extended into the high bits.
fn seq_value(d: &[u8], at: usize) -> i16 {
    let lo = i32::from(d.get(at).copied().unwrap_or(0) as i8);
    let hi = i32::from(d.get(at + 1).copied().unwrap_or(0) as i8);
    ((hi << 8) | lo) as i16
}

fn i16_at(d: &[u8], at: usize) -> i16 {
    d.get(at..at + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}

/// A channel value in turns (rotations) or 1/4096 units.
fn unit(v: i16) -> f32 {
    f32::from(v) * (1.0 / 4096.0)
}

/// The interpolation share of a clock fraction (1/256).
fn share(frac: i32) -> f32 {
    frac as f32 * (1.0 / 256.0)
}

/// A rotation between two frame values the short way round within a turn.
fn angle_lerp(prev: i16, cur: i16, frac: i32) -> f32 {
    let mut a = unit((i32::from(prev) & 0xFFF) as i16);
    let b = unit((i32::from(cur) & 0xFFF) as i16);
    let t = f64::from(share(frac));
    let mut d = b - a;
    if d >= 0.5 {
        a += 1.0;
        d = b - a;
    }
    if d <= -0.5 {
        return (f64::from(a) + t * (f64::from(b + 1.0) - f64::from(a))) as f32;
    }
    (f64::from(a) + t * f64::from(d)) as f32
}

/// A rotation's next blended value: within a turn, a 1/n share of the shorter way towards the target.
fn angle_approach(current: f32, target: f32, n: i32) -> f32 {
    let frac = |x: f64| -> f32 {
        let f = (x - x.trunc()) as f32;
        if f < 0.0 { f + 1.0 } else { f }
    };
    let a = frac(f64::from(current));
    let e = frac(f64::from(f64::from(a) as f32 - target) as f32 as f64);
    if e == 0.0 {
        return a;
    }
    let n = f64::from(n);
    if e < 0.5 {
        (f64::from(a) - f64::from(e) / n) as f32
    } else {
        (f64::from(a) + (1.0 - f64::from(e)) / n) as f32
    }
}

impl Player {
    /// A player for a model with `joints` joints, nothing playing.
    pub fn new(joints: usize) -> Player {
        Player {
            entry: None,
            motion_file: None,
            remap: None,
            touched: 0,
            pc: None,
            record: None,
            start: 0,
            last_frame: 0,
            len: 0,
            loops: 0,
            wait: 0,
            decoded: 0,
            read_on: Vec::new(),
            rate: 0,
            dirty: vec![false; joints * 9],
            posed: false,
            channels: vec![ChannelState::default(); joints * 9],
            streams: Vec::new(),
        }
    }

    /// Set a motion: point the sequence at its entry (the sequence starts it on the next frame). `chr` is the
    /// character's own id; a motion of another character's plays through the model's joint relation to that
    /// character (without one it does not play).
    pub fn set_motion(
        &mut self,
        ch: &mut Chr,
        groups: &Groups,
        chr: u16,
        relations: &[Arc<Relation>],
        id: i32,
    ) -> SetMotion {
        let missing = |ch: &mut Chr| {
            ch.set_u8(MOTION_WAIT, 0);
            ch.set_i16(RANGE_RUNS, 1);
            SetMotion::Missing
        };
        let owner = ((id >> 16) & 0xFFFF) as u16;
        self.remap = None;
        if owner != chr {
            self.remap = relations.iter().find(|r| r.owner == owner).cloned();
            if self.remap.is_none() {
                log::debug!("motion {id:#x} of character {owner:#x} set on {chr:#x}: no joint relation");
                return missing(ch);
            }
        }
        if ch.i32(MOTION) == id && ch.u32(MOTION_STOPPED) == 0 {
            return SetMotion::Same;
        }
        ch.set_u32(MOTION_STOPPED, 0);
        if chr & 0xF000 == 0 && ((ch.i32(MOTION) ^ id) as u32 & 0xFFFF_0000) != 0 {
            ch.set_i16(NEXT_BLEND, 1);
        }
        ch.set_i32(MOTION, id);
        let Some((file, group, entry)) = groups.find(id) else {
            log::debug!("motion {id:#x} is in no loaded group (files {:?})", groups.files());
            return missing(ch);
        };
        self.pc = Some(Pc::Data(group.entries[entry].1 as usize));
        self.entry = Some((group, entry));
        self.motion_file = Some(file);
        self.wait = 0;
        ch.set_i16(RANGE_RUNS, 0);
        ch.set_i16(NEXT_PLAYS, -1);
        ch.set_u8(PLAY_COUNT, 0xff);
        ch.set_u8(PLAYS_FRAMES, 0);
        ch.set_u8(MOTION_WAIT, 1);
        let next = ch.i16(NEXT_BLEND);
        ch.set_i16(BLEND, if next == 0 { 4 } else { next });
        ch.set_i16(NEXT_BLEND, 0);
        SetMotion::Set
    }

    /// The first motion record an entry's sequence plays.
    fn first_record(&self) -> Option<usize> {
        let (group, entry) = self.entry.as_ref()?;
        let d = &group.data;
        let mut at = group.entries[*entry].1 as usize;
        for _ in 0..64 {
            match *d.get(at)? {
                1 => return usize::try_from(seq_value(d, at + 1)).ok(),
                2 => at += 1,
                3 | 6 => at += 3,
                4 => {
                    let i = seq_value(d, at + 1);
                    let table = group.entry_jumps[*entry] as usize;
                    at = (group.entries[*entry].1 as i64 + i64::from(i16_at(d, table + 2 * i as usize)))
                        as usize;
                }
                _ => return None,
            }
        }
        None
    }

    /// Play a frame range of a motion (native 501a and its kin): `start` and `end` are frames (−1: the motion's
    /// end), or with `table` indices into the record's frame table; with `extend` the end takes one frame more
    /// unless `loops` is 1 or the end is not after frame 0.
    #[allow(clippy::too_many_arguments)]
    pub fn play_range(
        &mut self,
        ch: &mut Chr,
        groups: &Groups,
        chr: u16,
        relations: &[Arc<Relation>],
        id: i32,
        loops: i16,
        start: i32,
        end: i32,
        table: bool,
        extend: bool,
    ) -> bool {
        ch.stop_motion();
        if self.set_motion(ch, groups, chr, relations, id) != SetMotion::Set {
            return false;
        }
        let Some(record) = self.first_record() else { return false };
        let Some((group, _)) = self.entry.clone() else { return false };
        let (mut start, mut end) = (start, end);
        if table {
            // (837350 reads the table at the index as it comes: a negative one reads before the table.)
            let frames = group.record_frames.get(record).copied().unwrap_or(0) as i64;
            let entry = |i: i32| {
                let at = frames + 2 * i64::from(i);
                match usize::try_from(at).ok().filter(|&at| at + 2 <= group.data.len()) {
                    Some(at) => i32::from(i16_at(&group.data, at)),
                    None => {
                        log::error!(
                            "GAP: a motion range's frame table index {i} lies outside the motion's data"
                        );
                        0
                    }
                }
            };
            start = entry(start);
            end = entry(end);
        }
        if extend && loops != 1 && end > 0 {
            end += 1;
        }
        self.start_range(ch, &group, record, loops, start << 8, end << 8);
        ch.set_u8(MOTION_WAIT, 1);
        ch.set_u8(PLAYS_FRAMES, 1);
        self.pc = Some(Pc::Range(0));
        true
    }

    /// Start a frame range (1/256 frames; a negative end is the motion's end).
    fn start_range(
        &mut self,
        ch: &mut Chr,
        group: &Arc<MotionGroup>,
        record: usize,
        loops: i16,
        start: i32,
        end: i32,
    ) {
        self.rate = 0x1E00;
        self.setup(group, record);
        self.start = start;
        let frames = group.motions.get(record).map_or(0, |m| i32::from(m.frames as i16));
        let end = if end < 0 { frames << 8 } else { end };
        self.len = end - start;
        self.last_frame = end - 1;
        let given = ch.i16(NEXT_PLAYS);
        self.loops = if given == -1 { loops } else { given };
        ch.set_i16(NEXT_PLAYS, -1);
        ch.set_i16(RANGE_SPEED, 0x100);
        ch.set_i32(MOTION_CLOCK, self.start);
        let blend = ch.i16(BLEND);
        ch.set_i16(BLEND_LEFT, if blend == 0 { 1 } else { blend });
        ch.set_flag(BLENDED, false);
        ch.set_i16(RANGE_RUNS, 1);
    }

    /// Take a motion record: its rate and events, each channel's kind (values for still ones), the frame decoder
    /// at its first frame.
    fn setup(&mut self, group: &Arc<MotionGroup>, record: usize) {
        let Some(m) = group.motions.get(record) else { return };
        self.rate = i32::from(m.rate as i16);
        self.read_on.clear();
        self.record = Some((group.clone(), record));
        let joints = (self.channels.len() / 9).min(m.joints as usize);
        self.touched = self.touched.max(joints);
        self.streams.clear();
        for i in 0..joints * 9 {
            let c = &mut self.channels[i];
            match m.channels.get(i) {
                Some(Channel::Zero) | None => c.target = 0.0,
                Some(Channel::One) => c.target = 1.0,
                Some(Channel::Constant(v)) => c.target = unit(*v),
                Some(Channel::Frames(_)) => {
                    c.rotation = i % 9 < 3;
                    c.cur = 0;
                    self.streams.push(i);
                }
            }
        }
        self.decoded = 0;
        self.decode(1);
        for &i in &self.streams {
            self.channels[i].prev = self.channels[i].cur;
        }
        self.decoded = 1;
    }

    /// Decode `n` more frames of the channels with frame values.
    fn decode(&mut self, n: i32) {
        let Some((group, record)) = &self.record else { return };
        let Some(m) = group.motions.get(*record) else { return };
        // (The decoder knows no end: past the motion's frames it reads on through what follows in the file.)
        let want = (self.decoded + n).max(0) as usize;
        if want > usize::from(m.frames.max(1)) && self.read_on.first().is_none_or(|v| v.len() < want) {
            let frames = want.next_power_of_two();
            self.read_on = self.streams.iter().map(|&i| m.read_on(&group.data, i, frames)).collect();
        }
        for (k, &i) in self.streams.iter().enumerate() {
            let Some(Channel::Frames(v)) = m.channels.get(i) else { continue };
            let v = self.read_on.get(k).unwrap_or(v);
            let c = &mut self.channels[i];
            for step in 0..n.max(0) {
                c.prev = c.cur;
                let at = (self.decoded + step).max(0) as usize;
                c.cur = v.get(at.min(v.len().saturating_sub(1))).copied().unwrap_or(0);
            }
        }
    }

    /// Decode from the first frame again, keeping each value as the previous one.
    fn rewind(&mut self) {
        let saved: Vec<i16> = self.streams.iter().map(|&i| self.channels[i].cur).collect();
        for &i in &self.streams {
            self.channels[i].cur = 0;
        }
        self.decoded = 0;
        self.decode(1);
        for (k, &i) in self.streams.iter().enumerate() {
            self.channels[i].prev = saved[k];
        }
        self.decoded = 1;
    }

    /// One frame of the sequence.
    fn run_sequence(&mut self, ch: &mut Chr) -> i32 {
        let (data, at, range) = match (&self.pc, &self.entry) {
            (Some(Pc::Range(at)), _) => (Arc::<[u8]>::from(&RANGE_SEQUENCE[..]), *at, true),
            (Some(Pc::Data(at)), Some((g, _))) => (g.data.clone(), *at, false),
            _ => return -1,
        };
        let set_pc =
            |p: &mut Player, at: usize| p.pc = Some(if range { Pc::Range(at) } else { Pc::Data(at) });
        match data.get(at).copied().unwrap_or(0xFF) as i8 {
            0 => 2,
            1 => {
                let Some((group, _)) = self.entry.clone() else { return -1 };
                let record = seq_value(&data, at + 1);
                let frames = group.record_frames.get(record.max(0) as usize).copied().unwrap_or(0) as usize;
                let start = i32::from(i16_at(
                    &data,
                    frames.wrapping_add_signed(2 * isize::from(seq_value(&data, at + 5))),
                ));
                let to = seq_value(&data, at + 7);
                let mut end = i32::from(i16_at(&data, frames.wrapping_add_signed(2 * isize::from(to))));
                let loops = seq_value(&data, at + 3);
                if to != 1 && loops != 1 {
                    end += 1;
                }
                self.start_range(ch, &group, record.max(0) as usize, loops, start << 8, end << 8);
                set_pc(self, at + 9);
                0
            }
            2 => {
                if ch.i16(RANGE_RUNS) == 0 {
                    set_pc(self, at + 1);
                    0
                } else {
                    1
                }
            }
            3 => {
                if self.wait == 0 {
                    self.wait = seq_value(&data, at + 1);
                }
                self.wait = self.wait.wrapping_sub(1);
                if self.wait == 0 {
                    set_pc(self, at + 3);
                    0
                } else {
                    1
                }
            }
            4 => {
                let Some((group, entry)) = &self.entry else { return -1 };
                let i = seq_value(&data, at + 1);
                let table = group.entry_jumps[*entry] as usize;
                let base = i64::from(group.entries[*entry].1);
                let to = base + i64::from(i16_at(&group.data, table.wrapping_add(2 * i as isize as usize)));
                self.pc = Some(Pc::Data(to.max(0) as usize));
                0
            }
            5 => 3,
            6 => {
                if seq_value(&data, at + 1) <= i16::from(ch.i8(PLAY_COUNT)) {
                    set_pc(self, at + 3);
                    0
                } else {
                    1
                }
            }
            _ => {
                log::warn!("motion {:#x}: unknown sequence code at {at:#x}", ch.i32(MOTION));
                -1
            }
        }
    }

    /// The sequence for this frame: run it to its wait, then keep the range going.
    fn sequence_frame(&mut self, ch: &mut Chr) {
        let mut r = 0;
        for _ in 0..256 {
            r = self.run_sequence(ch);
            if r != 0 {
                break;
            }
        }
        match r {
            1 => {
                self.range_frame(ch);
            }
            // The sequence is over: the motion wait ends with its range.
            2 => {
                self.range_frame(ch);
                if ch.i16(RANGE_RUNS) == 0 {
                    ch.set_u8(MOTION_WAIT, 0);
                }
            }
            // The sequence stops here (nothing in the original reads the halted byte).
            3 => {
                ch.set_u8(SEQUENCE_HALTED, 1);
                ch.set_u8(MOTION_WAIT, 0);
            }
            _ => {}
        }
    }

    /// Loop the clock within the range, or end the range on its last play.
    fn range_frame(&mut self, ch: &mut Chr) -> i32 {
        let mut clock = ch.i32(MOTION_CLOCK).max(0);
        ch.set_i32(MOTION_CLOCK, clock);
        let last_frame = self.last_frame;
        if ((last_frame + 1) & !0xFF) < ((i32::from(ch.i16(MOTION_STEP)) + 0x1FF + clock) & !0xFF)
            && self.loops == 1
        {
            ch.set_i32(MOTION_CLOCK, last_frame & !0xFF);
            ch.set_i16(RANGE_RUNS, 0);
            return 1;
        }
        loop {
            if clock <= last_frame {
                return 0;
            }
            if self.loops == 0 {
                if self.len == 0 {
                    ch.set_i32(MOTION_CLOCK, self.start);
                    return 1;
                }
            } else {
                self.loops -= 1;
                if self.loops == 0 {
                    ch.set_i32(MOTION_CLOCK, last_frame & !0xFF);
                    ch.set_i16(RANGE_RUNS, 0);
                    ch.set_i16(RANGE_SPEED, 0);
                    return 1;
                }
            }
            clock -= self.len;
            ch.set_i32(MOTION_CLOCK, clock);
        }
    }

    /// The channel targets at the clock: decoded up to the next frame, interpolated by the fraction.
    fn interpolate(&mut self, ch: &mut Chr) {
        let clock = ch.i32(MOTION_CLOCK);
        ch.set_i32(MOTION_SHOWN, clock);
        let mut want = (clock + 0x1FF) >> 8;
        let last = (self.last_frame + 1) >> 8;
        if last < want {
            if self.loops == 1 {
                want = last;
            } else {
                want -= self.len >> 8;
            }
        }
        let mut more = want - self.decoded;
        if more < 0 {
            self.rewind();
            more = want - 1;
        }
        if self.decoded < want {
            self.decode(more);
            self.decoded += more;
        }
        let frac = clock & 0xFF;
        for &i in &self.streams {
            let c = &mut self.channels[i];
            c.target = if frac == 0 {
                unit(c.cur)
            } else if c.rotation {
                angle_lerp(c.prev, c.cur, frac)
            } else {
                let (a, b) = (unit(c.prev), unit(c.cur));
                (f64::from(share(frac)) * (f64::from(b) - f64::from(a)) + f64::from(a)) as f32
            };
        }
    }

    /// Move the joints a 1/n share of the way to the targets (all channels while a blend runs, then only those
    /// with frame values).
    fn blend_to_targets(&mut self, ch: &mut Chr) {
        let n = i32::from(ch.i16(BLEND_LEFT).max(1));
        let towards = |c: &mut ChannelState| {
            if c.rotation {
                c.current = angle_approach(c.current, c.target, n);
            } else if c.target - c.current != 0.0 {
                c.current = ((f64::from(c.target) - f64::from(c.current)) / f64::from(n)
                    + f64::from(c.current)) as f32;
            }
        };
        self.dirty.resize(self.channels.len(), false);
        if ch.u32(FLAGS) & 1 << BLENDED == 0 {
            for (i, c) in self.channels.iter_mut().enumerate() {
                c.rotation = i % 9 < 3;
                towards(c);
            }
            self.dirty.iter_mut().for_each(|d| *d = true);
            if n == 1 {
                ch.set_flag(BLENDED, true);
            }
        } else {
            for &i in &self.streams {
                towards(&mut self.channels[i]);
                if let Some(d) = self.dirty.get_mut(i) {
                    *d = true;
                }
            }
        }
    }

    /// One frame: the sequence, the pose at the clock, then the clock moves on. `alt_clock` is the frame-time
    /// scale (0x100 normal) when the alternative clock (native 4022) is on.
    pub fn frame(&mut self, ch: &mut Chr, alt_clock: Option<i32>) {
        self.dirty.iter_mut().for_each(|d| *d = false);
        self.posed = self.pc.is_some();
        if !self.posed {
            return;
        }
        let speed = i32::from(ch.i16(RANGE_SPEED)) * i32::from(ch.i16(MOTION_SPEED));
        let mut step = (speed >> 8) * self.rate / 0x1E00;
        if let Some(scale) = alt_clock {
            step = ((step as u32).wrapping_mul(scale as u32) >> 8) as i32;
        }
        ch.set_i16(MOTION_STEP, step as i16);
        self.sequence_frame(ch);
        self.interpolate(ch);
        self.blend_to_targets(ch);
        let left = ch.i16(BLEND_LEFT);
        if left > 1 {
            ch.set_i16(BLEND_LEFT, left - 1);
        }
        ch.set_i32(MOTION_CLOCK, ch.i32(MOTION_CLOCK).wrapping_add(step));
    }

    /// The motion's events the shown frame reached since the last call.
    pub fn events(&self, ch: &mut Chr, out: &mut Vec<MotionEvent>) {
        let Some((group, record)) = &self.record else { return };
        let Some(m) = group.motions.get(*record) else { return };
        if m.events.is_empty() {
            return;
        }
        let shown = ch.i32(MOTION_SHOWN);
        let frame = shown >> 8;
        let last = i32::from(ch.i16(EVENTS_SHOWN));
        if last < frame {
            for e in &m.events {
                if last < i32::from(e.end) && i32::from(e.start) <= frame {
                    out.push(*e);
                }
            }
        }
        ch.set_i16(EVENTS_SHOWN, ((shown as u32) >> 8) as i16);
    }

    /// The player's state in the oracle's log form (for comparisons).
    pub fn trace(&self, ch: &Chr) -> String {
        let j1: Vec<String> =
            (0..9).map(|k| format!("{:.4}", self.channels.get(9 + k).map_or(0.0, |c| c.current))).collect();
        format!(
            "m{:x} r{:x}/{:x}/{:x} l{} in{} p{} n{} b{} v{:x}/{:x} st{:x} a{:x} s{:x} rate{:x} j1[{}]",
            ch.i32(MOTION),
            self.start,
            self.last_frame,
            self.len,
            self.loops,
            ch.i16(RANGE_RUNS),
            u8::from(ch.motion_plays()),
            ch.i8(PLAY_COUNT),
            ch.i16(BLEND_LEFT),
            ch.i16(MOTION_SPEED),
            ch.i16(RANGE_SPEED),
            ch.i16(MOTION_STEP),
            ch.i32(MOTION_CLOCK),
            ch.i32(MOTION_SHOWN),
            self.rate,
            j1.join(",")
        )
    }

    /// The frames the sequence has left from where it is: each play of a range adds its length times its
    /// plays, each wait its frames; −1 without a sequence, for a range record that is not there or plays 0
    /// times, or an unknown code.
    pub fn sequence_length(&self, ch: &Chr) -> i32 {
        let (data, mut at) = match (&self.pc, &self.entry) {
            (Some(Pc::Range(at)), _) => (Arc::<[u8]>::from(&RANGE_SEQUENCE[..]), *at),
            (Some(Pc::Data(at)), Some((g, _))) => (g.data.clone(), *at),
            _ => return -1,
        };
        let mut total = 0i32;
        // The original walks until the sequence ends (a sequence that jumps back for ever would hang it).
        for _ in 0..0x10000 {
            match data.get(at).copied().unwrap_or(0xFF) as i8 {
                0 | 5 => return total,
                1 => {
                    let Some((group, _)) = &self.entry else { return -1 };
                    let record = seq_value(&data, at + 1);
                    let Some(&frames) = usize::try_from(record).ok().and_then(|r| group.record_frames.get(r))
                    else {
                        return -1;
                    };
                    let plays = i32::from(seq_value(&data, at + 3));
                    if plays == 0 {
                        return -1;
                    }
                    let frame = |k: i16| {
                        i32::from(i16_at(&data, (frames as usize).wrapping_add(2 * k as isize as usize)))
                    };
                    let (to, from) = (frame(seq_value(&data, at + 7)), frame(seq_value(&data, at + 5)));
                    total = total.wrapping_add((to - from).wrapping_mul(plays));
                    at += 9;
                }
                2 => at += 1,
                3 => {
                    total = total.wrapping_add(i32::from(seq_value(&data, at + 1)));
                    at += 3;
                }
                6 => at += 3,
                4 => {
                    let Some((group, entry)) = &self.entry else { return -1 };
                    let i = seq_value(&data, at + 1);
                    let table = group.entry_jumps[*entry] as usize;
                    let base = i64::from(group.entries[*entry].1);
                    at = (base + i64::from(i16_at(&group.data, table.wrapping_add(2 * i as isize as usize))))
                        .max(0) as usize;
                }
                _ => {
                    log::warn!("motion {:#x}: unknown sequence code at {at:#x}", ch.i32(MOTION));
                    return -1;
                }
            }
        }
        total
    }

    /// The pose with each channel's dirty mark, for the model joints (through the relation, as pose).
    pub fn pose_dirty(&self) -> Vec<Option<([f32; 9], [bool; 9])>> {
        let joints = self.channels.len() / 9;
        let mut out = vec![None; joints];
        for c in 0..self.touched.min(joints) {
            let j = match &self.remap {
                Some(r) => match r.map.get(c) {
                    Some(&0xFFFF) => continue,
                    Some(&j) => usize::from(j),
                    None => break,
                },
                None => c,
            };
            if let Some(slot) = out.get_mut(j) {
                let v: [f32; 9] = std::array::from_fn(|k| self.channels[c * 9 + k].current);
                let d: [bool; 9] =
                    std::array::from_fn(|k| self.dirty.get(c * 9 + k).copied().unwrap_or(false));
                *slot = Some((v, d));
            }
        }
        out
    }

    /// The joint relation the motion plays through (the character's +0x758), if any.
    pub fn relation(&self) -> Option<&Relation> {
        self.remap.as_deref()
    }

    /// The pose: for each model joint a motion has set, its nine current values (rotation X/Y/Z in turns,
    /// translation X/Y/Z and scale X/Y/Z in 1/4096 units). A motion of another character's sets the joints its
    /// relation maps to.
    pub fn pose(&self) -> Vec<Option<[f32; 9]>> {
        let joints = self.channels.len() / 9;
        let mut out = vec![None; joints];
        for c in 0..self.touched.min(joints) {
            let j = match &self.remap {
                Some(r) => match r.map.get(c) {
                    Some(&0xFFFF) => continue,
                    Some(&j) => usize::from(j),
                    None => break,
                },
                None => c,
            };
            if let Some(slot) = out.get_mut(j) {
                let v: [f32; 9] = std::array::from_fn(|k| self.channels[c * 9 + k].current);
                *slot = Some(v);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_numbers_sign_extend_the_low_byte() {
        assert_eq!(seq_value(&[0x05, 0x01], 0), 0x105);
        assert_eq!(seq_value(&[0x80, 0x01], 0), -128);
        assert_eq!(seq_value(&[0xFF, 0xFF], 0), -1);
    }

    #[test]
    fn rotations_take_the_short_way() {
        // 0.9 turn to 0.1 turn: half way is 1.0 (a whole turn).
        assert!((angle_lerp(3686, 410, 128) - 1.0).abs() < 1e-3);
        // Approach 0.1 from 0.9 over 2 frames: 1.0.
        assert!((angle_approach(0.9, 0.1, 2) - 1.0).abs() < 1e-6);
        assert!((angle_approach(0.2, 0.1, 2) - 0.15).abs() < 1e-6);
        assert_eq!(angle_approach(0.25, 0.25, 4), 0.25);
    }

    #[test]
    fn a_stopped_sequence_clears_the_motion_wait() {
        use aerugo_formats::motion::MotionGroup;
        let g = std::sync::Arc::new(MotionGroup {
            chr_id: 0,
            entries: vec![(0, 0)],
            entry_jumps: vec![0],
            record_frames: vec![],
            data: std::sync::Arc::from([5u8].as_slice()),
            motions: vec![],
            entry_motion: vec![None],
        });
        let mut p = Player::new(1);
        p.entry = Some((g, 0));
        p.pc = Some(Pc::Data(0));
        let mut ch = Chr::allocate(1, Default::default());
        ch.set_u8(MOTION_WAIT, 1);
        ch.set_i16(RANGE_RUNS, 1);
        p.frame(&mut ch, None);
        assert_eq!((ch.u8(SEQUENCE_HALTED), ch.u8(MOTION_WAIT)), (1, 0));
        let g = std::sync::Arc::new(MotionGroup {
            chr_id: 0,
            entries: vec![(0, 0)],
            entry_jumps: vec![0],
            record_frames: vec![],
            data: std::sync::Arc::from([0u8].as_slice()),
            motions: vec![],
            entry_motion: vec![None],
        });
        let mut p = Player::new(1);
        p.entry = Some((g, 0));
        p.pc = Some(Pc::Data(0));
        let mut ch = Chr::allocate(1, Default::default());
        ch.set_u8(MOTION_WAIT, 1);
        p.frame(&mut ch, None);
        assert_eq!((ch.u8(SEQUENCE_HALTED), ch.u8(MOTION_WAIT)), (0, 0));
    }

    /// Tidus's idle (resident0): the clock runs at the motion's rate, loops for ever, and the blend reaches the
    /// targets after four frames.
    #[test]
    fn plays_tidus_idle() {
        let Some(inst) = aerugo_vfs::install_from_env() else {
            eprintln!("skipped: set AERUGO_GAME_DIR");
            return;
        };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let d = vfs.read("ffx_ps2/ffx/master/jppc/chr/pc/c001/mot/resident0.mgrp").unwrap();
        let mut groups = Groups::default();
        groups.add((0, 0, 1), MotionGroup::parse_all(&d).unwrap());
        let mut p = Player::new(136);
        let mut ch = Chr::allocate(1, Default::default());
        assert_eq!(p.set_motion(&mut ch, &groups, 1, &[], 0x11040), SetMotion::Set);
        assert_eq!(p.set_motion(&mut ch, &groups, 1, &[], 0x11040), SetMotion::Same);
        for _ in 0..8 {
            p.frame(&mut ch, None);
        }
        assert!(ch.motion_plays() && ch.i16(RANGE_RUNS) == 1 && p.loops == 0);
        assert_eq!(p.rate, 0x1E00);
        // Eight frames: the first one's step is taken before its sequence starts the motion (no rate yet), so
        // the clock showed 6.0 last.
        assert_eq!(ch.i32(MOTION_SHOWN), 6 << 8);
        assert!(ch.u32(FLAGS) & 1 << BLENDED != 0);
        for &i in &p.streams {
            let c = p.channels[i];
            if c.rotation {
                // Rotations settle on the target within a turn.
                let d = (c.current - c.target).rem_euclid(1.0);
                assert!(!(1e-5..=1.0 - 1e-5).contains(&d), "channel {i}: {} vs {}", c.current, c.target);
            } else {
                assert_eq!(c.current.to_bits(), c.target.to_bits(), "channel {i}");
            }
        }
        assert!(ch.motion_plays(), "a looping motion does not clear the wait");
        let frames = i32::from(p.record.as_ref().map(|(g, r)| g.motions[*r].frames).unwrap());
        for _ in 0..frames * 2 {
            p.frame(&mut ch, None);
        }
        assert!(ch.i32(MOTION_SHOWN) >> 8 < frames, "loops within the motion");
    }
}
