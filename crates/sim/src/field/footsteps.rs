//! The bodies' motion sounds: footsteps (by the body's sound set and the ground it stands on, out of the event's
//! tables) and, in a battle, the record's own sounds.

use super::sound::SoundState;
use crate::chr::Chr;

/// A body's sound set (its worker's slot), its ground (bits 15–16 of its ground flags) and its step counters.
const SOUND_SET: u32 = 0x184;
const GROUND: u32 = 0x828;
const STEPS: u32 = 0x82c;

/// The kinds of steps the tables hold: both feet, one foot, hands, jump (four sounds each by the ground), then the
/// same over again for the other set of tables (native 015c).
const KINDS: usize = 16;
const SETS: usize = 16;
const GROUNDS: usize = 4;
const OTHER_TABLES: usize = 8;

/// The event's step sounds.
#[derive(Debug, Clone, PartialEq)]
pub struct Footsteps {
    tables: Box<[[[u32; GROUNDS]; SETS]; KINDS]>,
    /// The event's list of sounds the motions name by number.
    named: Vec<u32>,
    /// The other set of tables is used (015c).
    pub other: bool,
}

impl Default for Footsteps {
    fn default() -> Self {
        Footsteps { tables: Box::new([[[0; GROUNDS]; SETS]; KINDS]), named: Vec::new(), other: false }
    }
}

/// The kinds kept by the ground too (the others have one sound a set).
fn by_ground(kind: usize) -> bool {
    matches!(kind, 0 | 1 | 5 | 8 | 9 | 0xd)
}

impl Footsteps {
    /// An event's tables (the script header's table of sounds: its lists by kind of step, each a set's offset).
    pub fn of(script: &[u8]) -> Footsteps {
        let word = |at: usize| {
            script.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) as usize
        };
        let half =
            |at: usize| script.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) as usize;
        let mut out = Footsteps::default();
        let table = word(0x2c);
        if table == 0 {
            return out;
        }
        // Each list: where it is in the table, and the kinds its entries' four sounds are for.
        for (at, kinds) in
            [(0x1c, [0, 1, 4, 5]), (0x20, [2, 3, 6, 7]), (0x30, [8, 9, 4, 0xd]), (0x34, [10, 11, 14, 15])]
        {
            let list = word(table + at);
            if list == 0 {
                continue;
            }
            for set in 0..SETS {
                let entry = half(list + 2 * set);
                if entry == 0 {
                    continue;
                }
                for ground in 0..word(list + entry).min(64) {
                    for (k, &kind) in kinds.iter().enumerate() {
                        if kind != 4 || ground == 0 {
                            let sound = word(list + entry + 4 + 16 * ground + 4 * k) as u32;
                            out.set(kind, set, ground, sound);
                        }
                    }
                }
            }
        }
        let named = word(table + 0x3c);
        if named != 0 {
            let list = word(named + 8);
            out.named = (0..word(list).min(0x400)).map(|i| word(list + 4 + 4 * i) as u32).collect();
        }
        out
    }

    fn set(&mut self, kind: usize, set: usize, ground: usize, sound: u32) {
        let ground = if by_ground(kind) { ground.min(GROUNDS - 1) } else { 0 };
        self.tables[kind][set][ground] = sound;
    }

    /// SndKickFoot: the sound of a step (0: none).
    fn step(&self, kind: usize, set: i8, ground: usize, step: u32) -> u32 {
        let Ok(set) = usize::try_from(set) else { return 0 };
        if set >= SETS {
            return 0;
        }
        let steps = if matches!(kind, 4 | 0xc) { 1 } else { 3 };
        let kind = if self.other { kind + OTHER_TABLES } else { kind };
        let ground = if by_ground(kind) { ground.min(GROUNDS - 1) } else { 0 };
        match self.tables[kind][set][ground] {
            0 => 0,
            sound => sound + step.min(steps),
        }
    }

    /// Ch_Sound: a motion's sound event on a body. The battle's record sound it asks for, when it asks for one.
    pub fn motion_sound(&self, sound: &mut SoundState, chr: &mut Chr, id: u16) -> Option<i32> {
        let n = i32::from(id & 0xff);
        match id >> 8 {
            0 => {
                let set = chr.u8(SOUND_SET) as i8;
                let ground = (chr.u32(GROUND) >> 15 & 3) as usize;
                let steps = chr.u32(STEPS);
                // (The counters: two bits for the feet, one for the hands, two for the jumps.)
                let (kind, step) = match n {
                    1 | 2 | 10 | 11 => {
                        chr.set_u32(STEPS, steps & !3 | steps.wrapping_add(1) & 3);
                        (usize::from(n == 1), steps & 3)
                    }
                    3 => {
                        chr.set_u32(STEPS, steps ^ 4);
                        (4, steps >> 2 & 1)
                    }
                    4 => {
                        chr.set_u32(STEPS, steps & !0x18 | steps.wrapping_add(8) & 0x18);
                        let wet = chr.u32(crate::chr::FLAGS) & 0x2000_0000 != 0;
                        (if wet { 3 } else { 2 }, steps >> 3 & 3)
                    }
                    5 => (5, 0),
                    0xc..=0x11 => {
                        let named = self.named.get((n - 0xc + 2) as usize).copied().unwrap_or(0);
                        if named != 0 {
                            sound.play_simple_pub(named as i32, 0x3f, 0x7f);
                        }
                        return None;
                    }
                    _ => return None,
                };
                // (A set's steps, or hands', can be off.)
                let mask = if kind == 4 { sound.mask_b } else { sound.mask_a };
                match self.step(kind, set, ground, step) {
                    0 => {}
                    _ if mask >> (set & 31) & 1 == 0 => {}
                    id => sound.play_simple_pub(id as i32, 0x3f, 0x7f),
                }
                None
            }
            1 => Some(n),
            _ => None,
        }
    }
}
