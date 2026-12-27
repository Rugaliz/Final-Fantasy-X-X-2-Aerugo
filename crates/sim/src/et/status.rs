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

    /// The bodies the status table knows.
    pub fn status_bodies(&self) -> Vec<u32> {
        (0..ENTRIES).map(|i| self.status.chr(i)).filter(|&c| c != 0).collect()
    }

    /// A body let go: its bind effects, its two looks and its origin off, its own ET data out of instance 0 (with
    /// its objects and binds) while fewer than three bodies of its model are known, its status entry cleared.
    /// The mask of its data's sounds, when that went.
    pub fn body_dispose(&mut self, chr: u32) -> Option<u32> {
        let i = usize::try_from(self.status.find(chr)).ok()?;
        let n = i as u32;
        self.status_flags(chr, 0, 0xfffc);
        for k in [0x400, 0x500, 0x600, 0x700] {
            self.astatus_off(0x4000_0000 + k + n);
        }
        self.status_flags(chr, 0, 0xf8cf);
        self.astatus_off(0x5000_1800 + n);
        self.astatus_off(STATUS_LOOK + n);
        self.status.set_u32(i, 0x10, 0x8080_8080);
        self.status.set_u32(i, 0x18, 0x8080_8080);
        self.status.set_u8(i, 0x17, 0);
        self.orgs.retain(|o| o.0 != chr);
        let file = self.status.file(i);
        let id = self.status.id(i);
        let bodies = (0..ENTRIES).filter(|&k| self.status.id(k) == id).count();
        let mut sounds = None;
        if bodies < 3
            && file != 0
            && let Some(k) = self.monster_files.iter().position(|&f| f == file)
        {
            sounds = Some(0x1_0000u32.wrapping_shl(self.file_slot(file).unwrap_or(0xff)));
            self.unit_free(file);
            self.monster_files[k] = 0;
            self.monster_places[k] = 0;
        }
        self.status_free(i);
        sounds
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

    /// 7fc190: a body's part masks put by (with bit 7) and cleared while an effect holds it.
    pub fn status_hold(&mut self, chr: u32) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let body = usize::from(self.status.index(i));
        if body >= ENTRIES {
            log::error!("ET: status entry {i}'s body index {body:#x} is outside the body table");
            return;
        }
        self.status.kept_masks[body] = self.part_masks[body] | 0x80;
        self.part_masks[body] = 0;
    }

    /// 7fc130: the masks put by are the body's again.
    pub fn status_release(&mut self, chr: u32) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let body = usize::from(self.status.index(i));
        if body >= ENTRIES {
            log::error!("ET: status entry {i}'s body index {body:#x} is outside the body table");
            return;
        }
        self.part_masks[body] = self.status.kept_masks[body] & 0x7f;
        self.status.kept_masks[body] = 0;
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
    pub fn status_bind_flags(&mut self, chr: u32, flags: u16, reset: bool) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let Some(mut e) = self.eternal.take() else { return };
        let m = &mut e.space;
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
        self.eternal = Some(e);
    }

    /// 7fbef0 (opcode 52 5) on the space at hand (the bind effects' objects live in instance 0's).
    pub fn status_bind_flags_in(&mut self, m: &mut crate::ppp::Space, chr: u32, flags: u16, reset: bool) {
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

    /// 7fbb90: the entry's flags 0..1 off and its four bind effects ended (op_et_astatus_effect_off); with
    /// instance 0 running, on its space `m` and hooks.
    pub fn bind_effects_off_of(
        &mut self,
        chr: u32,
        inside: Option<(&mut crate::ppp::Space, &mut dyn super::Hooks)>,
    ) {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let f = self.status.flags(i);
        self.status.set_flags(i, f & 0xfffc);
        match inside {
            Some((m, hooks)) => {
                for k in 0..4 {
                    self.astatus_off_in(m, hooks, BIND_EFFECT + k * 0x100 + i as u32);
                }
            }
            None => {
                for k in 0..4 {
                    self.astatus_off(BIND_EFFECT + k * 0x100 + i as u32);
                }
            }
        }
    }

    /// 7ff090: the bodies' shadow switch (DAT 011a0063; DAT ccb9d0 its opposite): every body index's mask bit 1
    /// off (on) or on (off), for the first 0xd0 entries.
    pub fn shadow_switch_set(&mut self, on: bool) {
        self.shadow_switch = on;
        for i in 0..0xd0 {
            let index = usize::from(self.status.index(i));
            if self.status.chr(i) != 0 && index < ENTRIES {
                if on {
                    self.part_masks[index] &= 0xfd;
                } else {
                    self.part_masks[index] |= 2;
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

/// The calls the battle makes into the ET (queued by the battle code, done before the ET's frame with the engine
/// at hand).
#[derive(Debug, Clone, PartialEq)]
pub enum EtCall {
    /// Ch_Allocate → op_et_monster_init(chr, model): the slot's new body, with its model's own ET data.
    MonsterInit {
        slot: u8,
        model: u16,
        effect: Option<std::sync::Arc<Vec<u8>>>,
    },
    /// Ch_Dispose: the slot's body let go.
    Dispose(u8),
    /// MsEffectWeaponInit: the ET data in the slot's weapon file; let go.
    WeaponInit {
        slot: u8,
        data: std::sync::Arc<Vec<u8>>,
    },
    WeaponFree(u8),
    /// thunk 7fe200 (MsBtlChrRegist): the battle's bodies into the ET body table, the indices remapped.
    BattleBodies,
    /// 7fb290: the slot's body's four bind effects on.
    BindEffectsOn(u8),
    /// op_et_bindeff2 (MsBtlReadPlayerProcess, party slots): et_ffx.bin's bind effect on the slot's body.
    FfxBindEffect(u8),
    /// 788e60: the slot's body's bind effects reset (its effect level 0 first).
    ResetBindEffect(u8),
    /// 79e4f0 MsEffectSendSignal(slot's body, bits).
    Signal(u8, u32),
    /// MsPauseChrEffect(slot, on): its bind effects drawn (on) or not.
    Pause(u8, bool),
    /// op_et_bindeff(file, n, thread, id): a bind effect from the battle's ET file (DAT 0112a95c) or a slot's
    /// body's own ET data (its record's +0x4c).
    BindEffect {
        file: EtFile,
        n: u32,
        thread: u32,
        id: u32,
    },
    /// 7083 → op_et_weapon_afterimage: the slot's body's after-image (its id into the record's +0xea8).
    WeaponAfterImage(u8),
    /// The object owning the first bind of the id gets the flags on +0xb0: 0x4000 MsStatusEffectClear (7fc450,
    /// the look ends), 0x1000 7fc920 (op_et_prayeff_send_read_through: a magic start look lets go).
    BindFlags(u32, u16),
    /// 7faed0(the slot's body, look): its status-look object shows the look bits.
    StatusLook {
        slot: u8,
        look: u32,
    },
    /// 7fae90 → 7fb000(the slot's body): its status-look object off (op_et_astatus_effect_off), its status
    /// colours back to 0x80808080 (opus_chara_rgba_set, opus_chara_status_rgb_set) and its palette let go.
    StatusLookOff(u8),
}

/// Which ET file a battle bind effect comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtFile {
    Battle,
    Body(u8),
}

/// MsSetWeaponEffectAttribute (788df0): a battle bind effect's id: the counter, the kind and the slot
/// (counter << 16 | kind << 8 | slot, the top nibble off).
pub fn effect_attribute(counter: u16, kind: u8, slot: u8) -> u32 {
    (u32::from(counter) << 16 | u32::from(kind) << 8 | u32::from(slot)) & 0x0fff_ffff
}

impl Machine {
    /// 0xcd4 (639110 → 6c4a90): the remaster's radial blur on this frame, with blend `v`. (The remaster's screen
    /// effects live with the ET machine here: an effect's calls reach them through the machine its host lends.)
    pub fn blur_effect(&mut self, v: i32) {
        self.radial_blur.switch(v as u32);
    }

    /// 0xcd8 / 0xcdc / 0xce0: the radial blur's colour (components above 0 kept), scale, and centre (a screen
    /// place with w 0, else a point of the scene).
    pub fn blur_params(&mut self, colour: [f32; 4], scale: [f32; 2], centre: [f32; 4]) {
        let b = &mut self.radial_blur;
        b.set_colour(colour);
        b.scale = scale;
        b.set_centre(centre);
    }

    /// 0xd34 (63df50 → 65a550) / 0xd38 (639350 → 6578e0): the characters' cluster moved to the scene's second
    /// world (drawn apart from the scene: PhyreScene::render 668930's branches on +0xfb44) / back to its first.
    pub fn characters_apart(&mut self, apart: bool) {
        self.characters_apart = apart;
    }

    /// 0xe4c (639240): a screen fade (colour, alpha, the blend function as 712c30 gives it).
    pub fn screen_fade(&mut self, rgba: [f32; 4], blend: u32) {
        self.fades.push((rgba, blend));
    }

    /// 0x834 MsResetBindEffect: the body's bind effects reset.
    pub fn reset_bind_effect(&mut self, handle: u32) {
        self.status_bind_flags(handle, 0x4000, true);
    }

    /// MsResetAfterImage (7fca40): the bind serving the after-image `id` ends (its owner's +0xb0 bit 15).
    pub fn after_image_off(&mut self, id: u32) {
        self.bind_owner_flags(id, 0x8000);
    }

    /// op_et_weapon_afterimage (7fc9b0): an after-image of the body: from its weapon's ET data (DAT 0119fea0 by
    /// body index; none kept: the battle has no weapon models) else its own, id (0x300000 + the weapon's
    /// counter (DAT 0119fef8)) · 0x100 + the entry, thread 9 of its kind-1 entry 0. 0 without an entry.
    pub fn weapon_afterimage(&mut self, chr: u32) -> u32 {
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return 0 };
        let weapon = u8::try_from(self.status.index(i))
            .ok()
            .and_then(|s| self.weapon_index(s))
            .filter(|&k| self.weapon_files[k] != 0);
        let file = weapon.map_or_else(|| self.status.file(i), |k| self.weapon_files[k]);
        // (By the file's first place.)
        let k = weapon.and_then(|_| self.weapon_files.iter().position(|&f| f == file)).unwrap_or(0);
        let counter = &mut self.weapon_counters[k];
        let id = ((u32::from(*counter) + 0x30_0000) << 8) + i as u32;
        *counter = counter.wrapping_add(1);
        self.unit_from_file(file, 0, 9, id, None);
        id
    }
}

impl Machine {
    /// op_et_battle_effect_init: a battle's start: instance 0 waits for nothing.
    pub fn battle_effect_init(&mut self) {
        if let Some(e) = self.eternal.as_mut() {
            e.space.set_u8(super::eternal::HEADER + 0x3a, 0);
        }
        self.overlay_flags = 0;
    }

    /// A battle's end: the weapons' data and the battle's own file out of instance 0, the file's main script
    /// started again, every body's look off, the battle's bodies out of the first places of the body table. (The
    /// effects' sounds are the caller's.)
    pub fn battle_effect_free(&mut self) {
        for k in 0..self.weapon_files.len() {
            if self.weapon_files[k] != 0 {
                self.weapon_free(self.weapon_slots[k]);
            }
        }
        let file = self.battle_file;
        if file != 0 {
            self.unit_free(file);
            self.unit_from_file(file, 0, 0, u32::MAX, None);
        }
        for i in 0..ENTRIES {
            if self.status.chr(i) != 0 {
                self.astatus_off(STATUS_LOOK + i as u32);
                self.status.set_u32(i, 0x10, 0x8080_8080);
                self.status.set_u32(i, 0x18, 0x8080_8080);
                self.status.set_u8(i, 0x17, 0);
            }
        }
        self.battle_bodies_out();
    }

    /// The place of the weapon data slot `slot` holds.
    pub fn weapon_index(&self, slot: u8) -> Option<usize> {
        self.weapon_slots.iter().position(|&s| s == slot)
    }

    /// MsEffectWeaponInit → op_et_weapon_init (7fcb60): the ET data of slot `slot`'s weapon into the first free of
    /// four places (DAT 0119fea0: its counters, glow and slot), its main script started in instance 0. The data
    /// itself stays the record's (+0x4c, MsCDreadWeapon) with or without a place: the record's looks bind to it
    /// (MsSetChrEffect → op_et_bindeff → 7fd7f0 takes it into one of the instance's 16 file slots then), so it
    /// is kept in the space either way ([`Machine::record_file`]).
    pub fn weapon_init(&mut self, slot: u8, data: &[u8]) {
        let file = super::eternal::WEAPON_FILES + u32::from(slot) * 0x10_0000;
        if self.weapon_files.contains(&file) {
            return;
        }
        let Some(e) = self.eternal.as_mut() else { return };
        e.space.regions.retain(|r| r.base != file);
        e.space.regions.push(crate::ppp::Region { base: file, bytes: data.to_vec() });
        crate::ppp::relocate::oef2_set(&mut e.space, file);
        let Some(k) = self.weapon_files.iter().position(|&f| f == 0) else { return };
        self.weapon_files[k] = file;
        self.weapon_counters[k] = 0;
        self.weapon_glow[k] = 0;
        self.weapon_slots[k] = slot;
        self.unit_from_file(file, 0, 0, u32::MAX, None);
    }

    /// That data let go (with or without a place).
    pub fn weapon_free(&mut self, slot: u8) {
        let file = super::eternal::WEAPON_FILES + u32::from(slot) * 0x10_0000;
        let Some(k) = self.weapon_files.iter().position(|&f| f == file) else {
            if self.weapon_data(file) {
                self.unit_free(file);
                if let Some(e) = self.eternal.as_mut() {
                    e.space.regions.retain(|r| r.base != file);
                }
            }
            return;
        };
        self.unit_free(file);
        self.weapon_files[k] = 0;
        self.weapon_counters[k] = 0;
        self.weapon_glow[k] = 0;
        self.weapon_slots[k] = 0xff;
    }

    /// Whether a weapon's ET data is in the space (placed or not).
    fn weapon_data(&self, file: u32) -> bool {
        self.eternal.as_ref().is_some_and(|e| e.space.regions.iter().any(|r| r.base == file))
    }

    /// The ET data a record's bind effects come from (its +0x4c): its weapon's (placed among the four or not),
    /// else its body's own.
    pub fn record_file(&self, slot: u8, chr: u32) -> u32 {
        let file = super::eternal::WEAPON_FILES + u32::from(slot) * 0x10_0000;
        if self.weapon_files.contains(&file) || self.weapon_data(file) {
            return file;
        }
        usize::try_from(self.status.find(chr)).map_or(0, |i| self.status.file(i))
    }

    /// The address of a model's own ET data in instance 0's space (copied in on first use; the block's +0x124).
    pub fn chr_file(&mut self, model: u16, data: &[u8]) -> u32 {
        let found = self.chr_files.iter().find(|(m, _)| *m == model).map(|f| f.1);
        let used = |at| (0..ENTRIES).any(|i| self.status.chr(i) != 0 && self.status.file(i) == at);
        let held = found.is_some_and(used);
        let Some(e) = self.eternal.as_mut() else { return 0 };
        if let Some(at) = found {
            // Let go with the last body that had it: read anew.
            if !held
                && !self.monster_files.contains(&at)
                && let Some(r) = e.space.regions.iter_mut().find(|r| r.base == at)
            {
                r.bytes = data.to_vec();
            }
            return at;
        }
        let at = super::eternal::CHR_FILES + self.chr_files.len() as u32 * 0x10_0000;
        e.space.regions.push(crate::ppp::Region { base: at, bytes: data.to_vec() });
        self.chr_files.push((model, at));
        at
    }

    /// op_et_monster_init (7fc780): the body's status entry (unless it has one) and, when the table has an empty
    /// index left, the body's effect level 1; its own ET data, once among the eight loaded (DAT 0119fed0): its
    /// OEF2 set up and its main script started in instance 0. Returns whether the effect level is set.
    pub fn monster_init(&mut self, chr: u32, model: u32, file: u32) -> bool {
        if chr != 0 && self.status.find(chr) >= 0 {
            return false;
        }
        let e = self.status_entry(chr, model, file, true);
        let Ok(e) = usize::try_from(e) else { return false };
        if !(0..ENTRIES).any(|i| self.status.index(i) == 0xffff) {
            return false;
        }
        let file = self.status.file(e);
        if file != 0
            && !self.monster_files.contains(&file)
            && let Some(k) = self.monster_files.iter().position(|&f| f == 0)
        {
            self.monster_files[k] = file;
            if let Some(et) = self.eternal.as_mut() {
                crate::ppp::relocate::oef2_set(&mut et.space, file);
            }
            self.unit_from_file(file, 0, 0, u32::MAX, None);
        }
        true
    }

    /// 7fe450: the index map of the bodies the table knows (an entry's old index → the body's place in the body
    /// table now); how many moved.
    fn index_map(&self) -> (Vec<u16>, i32) {
        let mut map = vec![0xffffu16; ENTRIES];
        let mut moved = 0;
        for i in 0..ENTRIES {
            let chr = self.status.chr(i);
            if chr == 0 {
                continue;
            }
            if let Some(u) = self.chrs.iter().position(|&c| c == chr) {
                let old = self.status.index(i);
                if old != u as u16 {
                    moved += 1;
                }
                if let Some(slot) = map.get_mut(usize::from(old)) {
                    *slot = u as u16;
                } else {
                    log::error!(
                        "ET: status entry {i}'s index {old:#x} is outside the map (7fe450 writes past it)"
                    );
                }
            }
        }
        (map, moved)
    }

    /// thunk 7fe200: the body table's first 0x20 the battle's bodies (`handles`), those taken out of the rest;
    /// then the remaps.
    pub fn battle_bodies(&mut self, handles: &[u32; 0x20]) {
        self.chrs[..0x20].copy_from_slice(handles);
        for &h in handles.iter().filter(|&&h| h != 0) {
            if let Some(j) = (0x20..ENTRIES).find(|&j| self.chrs[j] == h) {
                self.chrs[j] = 0;
            }
        }
        self.remap_indices();
    }

    /// opus_change_chrhd_battle_to_ffx (7fe1a0): the battle's bodies back among the rest (each into the first free
    /// place from 0x20), then the remaps.
    pub fn battle_bodies_out(&mut self) {
        for k in 0..0x20 {
            let h = self.chrs[k];
            if h != 0 {
                self.chrs[k] = 0;
                if let Some(j) = (0x20..ENTRIES).find(|&j| self.chrs[j] == 0) {
                    self.chrs[j] = h;
                }
            }
        }
        self.remap_indices();
    }

    /// The remaps after the body table changed: 7fe340 (instance 0's objects' bodies), 7fe280 (the binds' targets
    /// and casters), 7fe0f0 (the masks by entry and the entries' indices), each by 7fe450's map.
    fn remap_indices(&mut self) {
        let (map, moved) = self.index_map();
        if moved != 0
            && let Some(e) = self.eternal.as_mut()
        {
            let m = &mut e.space;
            let head = super::eternal::HEADER;
            let objects = m.u32(head + super::header::OBJECTS);
            for list in [super::header::RUN_LIST, super::header::DRAW_LIST, super::header::LIST_C] {
                let l = m.u32(head + list);
                for k in 0..0x200u32 {
                    let i = m.u16(l + k * 2) as i16;
                    if i < 0 {
                        break;
                    }
                    let o = i as u32 * 0x100 + objects;
                    let b = m.u8(o + super::object::TARGET);
                    let v = map.get(usize::from(b)).copied().unwrap_or(0xffff).min(0xff);
                    m.set_u8(o + super::object::TARGET, v as u8);
                }
            }
        }
        let (map, moved) = self.index_map();
        if moved != 0 {
            let remap = |b: u8| map.get(usize::from(b)).map_or(0xff, |&v| v as u8);
            for b in self.binds.iter_mut().filter(|b| b.id != u32::MAX) {
                for t in b.targets.iter_mut().take(usize::from(b.count)) {
                    *t = remap(*t);
                }
                if b.active != 0 {
                    b.caster = remap(b.caster);
                }
            }
        }
        let (map, moved) = self.index_map();
        if moved != 0 {
            let kept = self.status.kept_masks.clone();
            let masks = self.part_masks.clone();
            for i in 0..ENTRIES {
                if self.status.chr(i) == 0 {
                    continue;
                }
                let old = usize::from(self.status.index(i));
                if let (Some(&m), Some(&k)) = (masks.get(old), kept.get(old)) {
                    self.part_masks[i] = m;
                    self.status.kept_masks[i] = k;
                }
                let new = map.get(old).copied().unwrap_or(0xffff);
                self.status.set_u16(i, 0xe, new);
            }
        }
    }

    /// 7fb290 (and 7fb940 for every body): unless the bind effects are all off (DAT 011a0065), the body's four
    /// bind effects (op_et_bindeff on its own ET data, entries 4..7 of its kind-1 entry 0) once its data is
    /// loaded; the entry's flags bit 0 on, bit 1 off.
    pub fn bind_effects_on(&mut self, chr: u32) {
        self.bind_effects_on_in(chr, None);
    }

    /// [`Machine::bind_effects_on`], on instance 0's space when it runs.
    pub fn bind_effects_on_in(&mut self, chr: u32, mut inside: Option<&mut crate::ppp::Space>) {
        if self.bind_effects_off || chr == 0 {
            return;
        }
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let file = self.status.file(i);
        if self.status.flags(i) & 1 != 0 || file == 0 || !self.monster_files.contains(&file) {
            return;
        }
        for k in 0..4u32 {
            let id = BIND_EFFECT + k * 0x100 + i as u32;
            match inside.as_deref_mut() {
                Some(m) => {
                    self.unit_from_file_in(m, file, 0, 4 + k, id, None);
                    self.last_bind_effect = id;
                }
                None => self.bind_effect(file, 0, 4 + k, id, None),
            }
        }
        let f = self.status.flags(i);
        self.status.set_flags(i, f & 0xfffd | 1);
    }

    /// op_et_bindeff (7fc2e0) with the debug switch off: 7fd7f0(file, n, thread, id); DAT c48d78 = id. A look of
    /// the battle's (an id without a top nibble) needs the battle at hand: its bind takes the record's targets from it, and a
    /// body's hit look plays on these.
    pub fn bind_effect(
        &mut self,
        file: u32,
        n: u32,
        thread: u32,
        id: u32,
        api: Option<&mut (dyn crate::ppp::sdk::EffectApi + '_)>,
    ) {
        if self.debug {
            log::error!("GAP: ET op_et_bindeff's debug-switch files (DAT 023215c0..) are not ported");
        }
        self.unit_from_file(file, n, thread, id, api);
        self.last_bind_effect = id;
    }

    /// MsStatusEffectClear (7fc450, 0x4000) / 7fc920 (0x1000): the object owning the first bind of `id` gets
    /// `flags` on +0xb0.
    pub fn bind_owner_flags(&mut self, id: u32, flags: u16) {
        let Some(k) = self.bind_index(id) else { return };
        let owner = self.bind_owners[k];
        let Some(mut e) = self.eternal.take() else { return };
        let v = e.space.u16(owner + 0xb0);
        e.space.set_u16(owner + 0xb0, v | flags);
        self.eternal = Some(e);
    }

    /// 7faed0(chr, look): the body's status-look object (bind 0x60004000 + its entry; made from the battle's ET
    /// file's thread 0x40 when none is bound): its flags (+0xb0) from the look bits (bit 0 → 2, 2 → 1, 5 → 4, 1 →
    /// 8) and, unless the look it would show is already on (+0xb0's low four bits, or bit 3 for the second), its
    /// threads restarted at the first (or with flag 8 the second) entry the thread's first two words point to.
    pub fn status_look(&mut self, chr: u32, look: u32) {
        if chr == 0 {
            return;
        }
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let id = STATUS_LOOK + i as u32;
        let obj = match self.bind_index(id) {
            Some(k) if k > 0 => self.bind_owners[k],
            _ => {
                // 7fd7f0 starts the battle effect file's thread 0x40. With no file it returns −1 and the last
                // object stays whatever it was: writing the look onto that object would paint the wrong one.
                if self.battle_file == 0 || self.unit_from_file(self.battle_file, 0, 0x40, id, None) < 0 {
                    log::error!(
                        "GAP: a status look starts with no battle effect file, so its overlay is not drawn"
                    );
                    return;
                }
                self.last_unit
            }
        };
        let mut flags = if look & 1 != 0 { 2u16 } else { 0 };
        if look & 4 != 0 {
            flags |= 1;
        }
        if look & 0x20 != 0 {
            flags |= 4;
        }
        if look & 2 != 0 {
            flags |= 8;
        }
        let file = self.battle_file;
        let Some(mut e) = self.eternal.take() else { return };
        let m = &mut e.space;
        // MsGetChrTop(file, 0, 0x40): the thread's code.
        let t = super::ops::oef2_get(m, file, 1, 0) + 0x40 * 4;
        let top = t.wrapping_add(m.u32(t));
        let held = m.u16(obj + 0xb0);
        let at = if flags & 8 == 0 {
            (held & 0xf == 0).then_some(top)
        } else {
            (held & 8 == 0).then_some(top + 2)
        };
        if let Some(at) = at {
            for k in 0..4 {
                m.set_u32(obj + 4 * k, 0);
            }
            // (DAT c8b500, an offset the original adds here and then clears, is 0.)
            m.set_u32(obj + 0x10, 0);
            let rel = m.u16(at) as i16 as i32;
            m.set_u32(obj, at.wrapping_add(rel as u32));
        }
        m.set_u16(obj + 0xb0, flags);
        self.eternal = Some(e);
    }

    /// op_et_bindeff2 (7fb360): unless the bind effects are all off, et_ffx.bin in instance 0's file slots and,
    /// once a bind of 0x50001800 + the body's entry is made, its thread 0x18 started; the entry's flag 0x10, then
    /// 7fb830 (0x100 off), 7fb470 (0x200 on), 7fb890.
    pub fn ffx_bind_effect(&mut self, chr: u32, model: u16) {
        if self.bind_effects_off || self.ffx == 0 || chr == 0 {
            return;
        }
        let Some(e) = self.eternal.as_mut() else { return };
        let head = super::eternal::HEADER;
        let at = |k: u32| head + super::header::FILES + k * 4;
        let ffx = self.ffx;
        let m = &mut e.space;
        let slot = match (0..16).find(|&k| m.u32(at(k)) == ffx) {
            Some(k) => k,
            None => match (0..16).find(|&k| m.u32(at(k)) == 0) {
                Some(k) => {
                    m.set_u32(at(k), ffx);
                    k
                }
                None => return,
            },
        };
        let Ok(i) = usize::try_from(self.status.find(chr)) else { return };
        let id = FFX_EFFECT + i as u32;
        if self.bind_index(id).is_some_and(|b| b > 0) {
            return;
        }
        let b = self.bind(id, slot as u8, true, None);
        if b > 0 {
            self.unit_from_file(ffx, 0, 0x18, id, None);
            let f = self.status.flags(i);
            self.status.set_flags(i, f | 0x10);
            self.status_set(chr, 0, 0xfeff);
            self.status_held(chr, model, true);
            self.status_set(chr, 0x1000, 0xffff);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Machine;

    #[test]
    fn a_status_look_without_a_battle_file_leaves_the_last_object() {
        let mut m = Machine::default();
        assert!(m.status_entry(1, 0, 0, true) >= 0);
        m.last_unit = 0x50;
        m.battle_file = 0;
        m.status_look(1, 1);
        assert_eq!(m.last_unit, 0x50);
    }
}
