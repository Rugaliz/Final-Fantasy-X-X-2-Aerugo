//! The bodies' ET status table (DAT 012a22c0: 0xf0 entries of 0x20 bytes) and the bind effects it starts in
//! instance 0 (re/spec/et.md "The bodies' status table").
//!
//! An entry: +0 the body (its handle), +4 its id (the model, op_et_monster_init's second argument), +8 its own ET
//! file (the model block's +0x124; 0 none), +0xc flags (bit 0 bind effects on, bit 1, bit 4 the et_ffx bind
//! effect, bits 8 / 9 / 10 / 12 / 13 its states), +0xe its index in the body table (DAT 012a8100), +0x10 its
//! colour, +0x14 u16 0xffff, +0x16 its field mode, +0x17 its flags (bit 0 a palette made), +0x18 its second
//! colour, +0x1c 0. The bodies by index also have two mask bytes: DAT 012a84c0 (the parts' masks, bit 1 the
//! shadow switch, bit 2 hidden, bit 3, bit 7) and DAT 012a85b0 (the masks kept while held, bit 7 kept).

use super::Machine;

/// The table's entries and their size.
pub const ENTRIES: usize = 0xf0;
pub const ENTRY: usize = 0x20;

/// The bind ids the status entries' effects run under: the four bind effects (0x40000400 + 0x100·k), the
/// et_ffx effect (0x50001800) and the status-look objects (0x60004000), plus the entry's index.
pub const BIND_EFFECT: u32 = 0x4000_0400;
pub const FFX_EFFECT: u32 = 0x5000_1800;
pub const STATUS_LOOK: u32 = 0x6000_4000;

/// The table as the original lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusTable {
    pub bytes: Vec<u8>,
    /// DAT 012a85b0: the second mask bytes by body index.
    pub kept_masks: Vec<u8>,
}

impl Default for StatusTable {
    fn default() -> Self {
        let mut t = StatusTable { bytes: vec![0; ENTRIES * ENTRY], kept_masks: vec![0; ENTRIES] };
        for i in 0..ENTRIES {
            t.reset(i);
        }
        t
    }
}

impl StatusTable {
    fn at(i: usize, off: usize) -> usize {
        i * ENTRY + off
    }
    pub fn u32(&self, i: usize, off: usize) -> u32 {
        let a = Self::at(i, off);
        u32::from_le_bytes(self.bytes[a..a + 4].try_into().unwrap())
    }
    pub fn set_u32(&mut self, i: usize, off: usize, v: u32) {
        let a = Self::at(i, off);
        self.bytes[a..a + 4].copy_from_slice(&v.to_le_bytes());
    }
    pub fn u16(&self, i: usize, off: usize) -> u16 {
        let a = Self::at(i, off);
        u16::from_le_bytes([self.bytes[a], self.bytes[a + 1]])
    }
    pub fn set_u16(&mut self, i: usize, off: usize, v: u16) {
        let a = Self::at(i, off);
        self.bytes[a..a + 2].copy_from_slice(&v.to_le_bytes());
    }
    pub fn u8(&self, i: usize, off: usize) -> u8 {
        self.bytes[Self::at(i, off)]
    }
    pub fn set_u8(&mut self, i: usize, off: usize, v: u8) {
        self.bytes[Self::at(i, off)] = v;
    }

    pub fn chr(&self, i: usize) -> u32 {
        self.u32(i, 0)
    }
    pub fn id(&self, i: usize) -> u32 {
        self.u32(i, 4)
    }
    pub fn file(&self, i: usize) -> u32 {
        self.u32(i, 8)
    }
    pub fn flags(&self, i: usize) -> u16 {
        self.u16(i, 0xc)
    }
    pub fn set_flags(&mut self, i: usize, v: u16) {
        self.set_u16(i, 0xc, v);
    }
    /// The entry's body index (+0xe).
    pub fn index(&self, i: usize) -> u16 {
        self.u16(i, 0xe)
    }

    /// The entry an empty table entry gets (7feec0's fields).
    fn reset(&mut self, i: usize) {
        for off in [0, 4, 8, 0xc, 0x1c] {
            self.set_u32(i, off, 0);
        }
        self.set_u16(i, 0xe, 0xffff);
        self.set_u32(i, 0x14, 0xffff);
        self.set_u32(i, 0x10, 0x8080_8080);
        self.set_u32(i, 0x18, 0x8080_8080);
    }

    /// The entry of body `chr` (−1 none, or no body).
    pub fn find(&self, chr: u32) -> i32 {
        if chr == 0 {
            return -1;
        }
        (0..ENTRIES).find(|&i| self.chr(i) == chr).map_or(-1, |i| i as i32)
    }
}

impl Machine {
    /// 7fe970: the entry of body `chr`; with `add`, a free entry for it with `id` and its own ET file `file`
    /// (opus_get_chr_status_index), and its body index: the one it has, else (with a file) the first free from
    /// 0x20 up, else the last free from 0xef down (not below 0x20). −1 when none is found or free.
    pub fn status_entry(&mut self, chr: u32, id: u32, file: u32, add: bool) -> i32 {
        if chr == 0 {
            return -1;
        }
        let found = self.status.find(chr);
        if found >= 0 || !add {
            return found;
        }
        if self.debug {
            log::error!("GAP: ET status entry from the debug switch's file (DAT 023215c8) is not ported");
        }
        let Some(e) = (0..ENTRIES).find(|&i| self.status.chr(i) == 0) else { return -1 };
        let slot = match self.chrs.iter().position(|&c| c == chr) {
            Some(k) => k,
            None => {
                let free = if file == 0 {
                    (0x20..=0xef).rev().find(|&k| self.chrs[k] == 0)
                } else {
                    (0x20..=0xef).find(|&k| self.chrs[k] == 0)
                };
                let Some(k) = free else { return -1 };
                k
            }
        };
        self.chrs[slot] = chr;
        let t = &mut self.status;
        t.set_u32(e, 4, id);
        t.set_u32(e, 0, chr);
        t.set_u16(e, 0xc, 0);
        t.set_u16(e, 0xe, slot as u16);
        t.set_u32(e, 8, file);
        self.part_masks[slot] = 0;
        t.kept_masks[slot] = 0;
        e as i32
    }

    /// 7feec0: entry `i` cleared and its body out of the body table (its masks cleared).
    pub fn status_free(&mut self, i: usize) {
        if i > ENTRIES {
            return;
        }
        let Some(chr) = (i < ENTRIES).then(|| self.status.chr(i)) else { return };
        self.status.reset(i);
        if chr != 0 {
            for k in 0..ENTRIES {
                if self.chrs[k] == chr {
                    self.chrs[k] = 0;
                    self.part_masks[k] = 0;
                    self.status.kept_masks[k] = 0;
                }
            }
        }
    }

    /// 7fee10: every entry cleared.
    pub fn status_clear(&mut self) {
        for i in 0..ENTRIES {
            self.status_free(i);
        }
    }

    /// Entry `i`'s flags or'd / and'd (the setters 7fb470.. on a found body).
    fn status_flags(&mut self, chr: u32, or: u16, and: u16) -> Option<usize> {
        let i = usize::try_from(self.status.find(chr)).ok()?;
        let f = self.status.flags(i);
        self.status.set_flags(i, f & and | or);
        Some(i)
    }

    /// 7fb470 / 7fb4c0: flag 0x200 on / off (the remaster's ccb248 bit 0 off / on for models 1 and 0x65).
    pub fn status_held(&mut self, chr: u32, model: u16, on: bool) {
        let done = if on { self.status_flags(chr, 0x200, 0xffff) } else { self.status_flags(chr, 0, 0xfdff) };
        if done.is_some() && (model == 1 || model == 0x65) {
            if on {
                self.remaster_flags &= !1;
            } else {
                self.remaster_flags |= 1;
            }
        }
    }

    /// 7fb7f0 / 7fb830 (0x100), 7fb890 / 7fb8e0 (0x400..0x2000 set): the entry's state flags.
    pub fn status_set(&mut self, chr: u32, or: u16, and: u16) {
        self.status_flags(chr, or, and);
    }

    /// The body index's mask byte: the kept one (DAT 012a85b0) when it is set, else the parts' (012a84c0).
    fn mask_of(&mut self, index: usize) -> &mut u8 {
        if self.status.kept_masks[index] == 0 {
            &mut self.part_masks[index]
        } else {
            &mut self.status.kept_masks[index]
        }
    }

    /// A mask bit of the body's index set (`on`) or cleared; the entry must have flag `needs` (0: none needed).
    /// Returns the bit's earlier absence (the original's ~old & bit). 7fb530 / 7fb5a0 / 7fb610 (bit 3, flag
    /// 0x10), op_et_bindeff_draw_off / on, 7fbb20 (bit 2, flag 1), 7fc000 / 7fc060 / 7fc0c0 (bit 0).
    pub fn status_mask(&mut self, chr: u32, bit: u8, needs: u16, on: bool) -> u8 {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return 0 };
        if needs != 0 && self.status.flags(i) & needs == 0 {
            return 0;
        }
        let index = usize::from(self.status.index(i));
        if index >= ENTRIES {
            log::error!("ET: status entry {i}'s body index {index:#x} is outside the body table");
            return 0;
        }
        let m = self.mask_of(index);
        let old = *m;
        *m = if on { old | bit } else { old & !bit };
        !old & bit
    }

    /// 7fc130 / 7fc190 / 7fc200: the masks of the body's index restored from the kept byte (its bit 7 off), or
    /// kept (with bit 7) and cleared. Returns the kept byte before.
    pub fn status_keep(&mut self, chr: u32, keep: bool) -> u8 {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return 0 };
        let index = usize::from(self.status.index(i));
        if index >= ENTRIES {
            log::error!(
                "ET: status entry {i}'s body index {index:#x} is outside the body table (rangecheck)"
            );
            return 0;
        }
        let old = self.status.kept_masks[index];
        if keep {
            self.status.kept_masks[index] = self.part_masks[index] | 0x80;
            self.part_masks[index] = 0;
        } else {
            self.part_masks[index] = old & 0x7f;
            self.status.kept_masks[index] = 0;
        }
        old
    }

    /// op_get_chr_status_stone (7fcc80): the entry's +0x17 bit 0 (entry −1 reads the byte before the table: 0).
    pub fn status_stone(&self, chr: u32) -> u8 {
        match usize::try_from(self.status.find(chr)) {
            Ok(i) => self.status.u8(i, 0x17) & 1,
            Err(_) => {
                log::trace!("ET: op_get_chr_status_stone of a body not in the table reads before it");
                0
            }
        }
    }

    /// 7feb20: how many entries share the body's id.
    pub fn status_same_id(&self, chr: u32) -> i32 {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return 0 };
        let id = self.status.id(i);
        (0..ENTRIES).filter(|&k| self.status.id(k) == id).count() as i32
    }

    /// 7fcd10: the body of the first entry with `id` among the first 0xd0.
    pub fn status_body_of(&self, id: u32) -> u32 {
        (0..0xd0).find(|&i| self.status.id(i) == id).map_or(0, |i| self.status.chr(i))
    }

    /// opus_get_chr_status_index_by_chrno (7feaa0): the entry of the body with id `id` (−1 none).
    pub fn status_by_id(&self, id: u32) -> i32 {
        (0..0xd0).find(|&i| self.status.id(i) == id).map_or(-1, |i| i as i32)
    }

    /// 7fead0: a bind id's entry: an id with the top nibble names it (its low byte); else the entry whose body
    /// index is the id's low byte, else the first entry in use (−1 none).
    pub fn status_of_bind(&self, id: u32) -> i32 {
        if id & 0xf000_0000 != 0 {
            return (id & 0xff) as i32;
        }
        (0..ENTRIES)
            .find(|&i| self.status.index(i) == (id & 0xff) as u16)
            .or_else(|| (0..ENTRIES).find(|&i| self.status.chr(i) != 0))
            .map_or(-1, |i| i as i32)
    }

    /// 7fb690: every body's field mode into its entry (+0x16), the overlay's flag 0x800 off.
    pub fn status_field_modes(&mut self, mode_of: impl Fn(u32) -> u8) {
        self.overlay_mode &= 0xf7ff;
        for i in 0..0xd0 {
            let chr = self.status.chr(i);
            if chr != 0 {
                self.status.set_u8(i, 0x16, mode_of(chr));
            }
        }
    }

    /// 7fe810: the entry's flag 0x400 when it has 0x10 (7fe890 over every entry).
    pub fn status_mark(&mut self, chr: u32) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let f = self.status.flags(i);
        if f & 0x10 != 0 {
            self.status.set_flags(i, f | 0x400);
        }
    }

    /// The first bind whose id is `id` (the original's search; index 0 counts as none for some callers).
    pub fn bind_index(&self, id: u32) -> Option<usize> {
        self.binds.iter().position(|b| b.id == id)
    }

    /// MsResetBindEffect (7fbcd0) / 7fbef0: the entry's flags 0..1 off (reset only) and the objects owning
    /// its four bind effects' binds or'd with `flags` on +0xb0 (0x4000 for the reset).
    pub fn status_bind_flags(&mut self, m: &mut crate::ppp::Space, chr: u32, flags: u16, reset: bool) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        if reset {
            let f = self.status.flags(i);
            self.status.set_flags(i, f & 0xfffc);
        }
        for k in 0..4 {
            if let Some(b) = self.bind_index(BIND_EFFECT + k * 0x100 + i as u32) {
                let owner = self.bind_owners[b];
                if owner != 0 {
                    let v = m.u16(owner + 0xb0);
                    m.set_u16(owner + 0xb0, v | flags);
                }
            }
        }
    }

    /// MsEffectSendSignal (7fbdf0): the four bind effects' binds' flag words or'd with `bits`.
    pub fn status_signal(&mut self, chr: u32, bits: u32) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        for k in 0..4 {
            if let Some(b) = self.bind_index(BIND_EFFECT + k * 0x100 + i as u32) {
                self.binds[b].word_c |= bits;
            }
        }
    }
}
