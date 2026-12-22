//! What the field does around a battle: the wait of the battle's read for the field's task queue, the field's bodies
//! let go for it (AtelEventRemoveForBattle 865dc0) and handed back (7824e0 / MsBtlBridgeBtl2Event 7821f0), and
//! the tasks of the return that the queue (sound.rs `Callback`) runs a step of each frame: MAPREG 861650, CHRREG
//! 861850, DONE 861480. Trace: re/spec/battle-tasks.md.
//!
//! The frame (Sg_MainLoop 820ae0): first the battle's step (790c10: MsBattleExe and its read steps 783020, the
//! battle, its end), then the event's (88d3d0 → 872bd0 → 867740: the workers, then a step of the queue's head,
//! then the windows' status).
//!
//! Files read asynchronously there are in at once here: a read asked for in a step is in at the next one.

use super::*;
use crate::workers::{self, holds, p};

/// MsBattleExe's read steps (783020 on [112a8e0]) up to the battle's scripts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Read {
    #[default]
    None,
    /// 4: the read waits for the field's task queue to empty (875180).
    Queue,
    /// 6: the battle's file is read; its callback (782fe0) goes to 7.
    File,
    /// 9, then 0x22: the battle's own map is read, then its scene loads.
    Map,
    Scene,
    /// 10: everything the set-up needs is in.
    Ready,
}

/// CHRREG's place: the worker it is at and the state for it ([13270e8], the task's word).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodiesTask {
    worker: usize,
    step: u8,
    /// The character data and resident motion files read again so far (kind, number): what the cache has.
    read: Vec<(u8, u32)>,
}

/// The field's side of a battle, from its start to the return's last task.
#[derive(Debug, Clone, Default)]
pub struct AroundBattle {
    pub read: Read,
    /// The battle step's frames since the battle's start (783020's calls).
    pub frames: u16,
    /// [13270f0] (873e80 / 872b60): the return's tasks are not done (the results screen waits for them, and control
    /// stays away).
    pub returning: bool,
    /// The system block's +0x1ea: the frames the windows' status still counts before control may come back.
    pub control_wait: u8,
    /// [1325b88]: the return reads the field's map again (MAPREG).
    pub map_again: bool,
    /// The field's map is read but its scene is not loaded (loadPhyreFieldMap 908000's path).
    scene_due: bool,
    /// The battle's own map (graphicLevelGetNameHash), 0 without one.
    battle_level: u32,
    /// [1326b7c] (8623b0): the party's three places at the battle's end, a bit a character.
    party: u32,
    /// Each worker's body as the start kept it (Ch_WorkSwap 828b30, worker +0xa4).
    kept: Vec<Option<Box<(crate::chr::Chr, Actor)>>>,
    bodies: BodiesTask,
    /// The battle's windows wait for its texts.
    pub(super) texts_due: bool,
}

/// Bits of a worker's +0x33: its body for a battle.
mod body {
    /// The body goes / its resident motions go / it is read again.
    pub const GOES: u8 = 1;
    pub const MOTIONS_GO: u8 = 2;
    pub const AGAIN: u8 = 4;
    /// Its first and second held body go.
    pub const HELD_GO: [u8; 2] = [0x10, 0x20];
    /// The battle left it hidden.
    pub const HIDDEN: u8 = 0x40;
    /// It keeps its motion (01d0 / 01df).
    pub const KEEPS_MOTION: u8 = 0x80;
}

const BODY: u32 = 0x33;
/// The body's event hide bit when it was let go (+0xa0), and whether the body stands in its place again (+0xb10
/// bit 0).
const WAS_HIDDEN: u32 = 0xa0;
const PLACED: u32 = 0xb10;

/// Bits of a worker's +0x38 the return reads: its place and heading from the body (01ca / 01cb / 020b), its motion
/// kept (01d0 / 01df), shown only with its character in the party (020b), a held body dropped (0229 / 022a), the
/// body's hide bits left (0230 / 0231), shown (024c).
mod place {
    pub const FROM_BODY: u16 = 4;
    pub const KEEPS_MOTION: u16 = 8;
    pub const BY_PARTY: u16 = 0x100;
    pub const DROPS_HELD: [u16; 2] = [0x200, 0x400];
    pub const HIDE_LEFT: u16 = 0x800;
    pub const SHOWN: u16 = 0x1000;
}

/// graphicLevelGetNameHash of the maps the return has cases for.
mod level {
    pub const BVYT00: u32 = 0x1d58;
    pub const MACA00: u32 = 0x1cd6;
    pub const STBV01: u32 = 0x1ca;
    pub const DJYT02: u32 = 0xfdd;
    pub const SSBT02: u32 = 0x21e8;
}

/// 828620: a body takes back what the kept record has of the event's (its place, scale, colours, facing, modes, hide
/// bits, the flags the scripts set, its moving values, neck and eyes, what it hangs on).
fn take_back(ch: &mut crate::chr::Chr, kept: &crate::chr::Chr) {
    let ranges: [(u32, u32); 12] = [
        (0xc, 0x3c),
        (0x5c, 0x8c),
        (0xbc, 0xcc),
        (0x158, 0x178),
        (0x17c, 0x180),
        (0x1a0, 0x1bc),
        (0x330, 0x384),
        (0x408, 0x4e8),
        (0x4ec, 0x504),
        (0x6d8, 0x6dc),
        (0x75c, 0x7dc),
        (0x814, 0x820),
    ];
    for (from, to) in ranges {
        for at in (from..to).step_by(4) {
            ch.set_u32(at, kept.u32(at));
        }
    }
    for at in [0x180, 0x181, 0x182, 0x183, 0x185, 0x186, 0x187, 0x188] {
        ch.set_u8(at, kept.u8(at));
    }
    ch.set_u16(0x750, kept.u16(0x750));
    for (at, mask) in [(crate::chr::FLAGS, 0xe07c_09c7u32), (crate::chr::FLAGS2, 0x38e)] {
        ch.set_u32(at, ch.u32(at) & !mask | kept.u32(at) & mask);
    }
}

/// Whether the system block's holds say `kind` of battle's end (1 a random battle's, 2 a scripted one's).
fn end_kind(g: &FieldState) -> u8 {
    g.workers.sys.holds & holds::BATTLE_END
}

impl FieldState {
    /// Whether the scene leaves the world out of the picture (6662f0): after a scripted battle on its own map until
    /// the return's DONE (8729e0).
    pub fn world_undrawn(&self) -> bool {
        self.around_battle.map_again && end_kind(self) == 2
    }

    /// Whether the field's map is out and the battle's not set up yet: the picture has no map.
    pub fn map_away(&self) -> bool {
        matches!(self.around_battle.read, Read::Map | Read::Scene)
    }

    /// AtelEventSetUpForBattle (866240) for the workers: each one's engine flag bit 2 off; its body's field mode
    /// and gravity mode kept (+0xac, +0xb0) and the body's record; the map effects on bind id 0x5001's workers off.
    pub(super) fn bodies_kept_for_battle(&mut self) {
        let n = self.workers.list.len();
        self.around_battle.kept = vec![None; n];
        for w in 0..n {
            let wk = &mut self.workers.list[w];
            wk.set_u16(workers::FLAGS, wk.flags() & !4);
            if let Some(ch) = self.chrs.get(w).and_then(Option::as_ref).filter(|_| wk.chr_bound()) {
                wk.set_u8(0xac, ch.u8(crate::chr::MODE));
                wk.set_u8(0xb0, ch.u8(crate::chr::HEIGHT_MODE));
                let actor = self.actors.get(w).cloned().unwrap_or_default();
                self.around_battle.kept[w] = Some(Box::new((ch.clone(), actor)));
                if wk.u16(workers::PLACE) & place::KEEPS_MOTION != 0 {
                    wk.set_u8(BODY, wk.u8(BODY) | body::KEEPS_MOTION);
                }
            }
        }
        self.effects_of_0x5001(false);
    }

    /// The map effects bound to the workers of bind id 0x5001 drawn or not (pppFpIDdispOn / pppFpIDdispOff).
    fn effects_of_0x5001(&mut self, on: bool) {
        for w in 0..self.workers.list.len() {
            self.effects_of_0x5001_worker(w, on);
        }
    }

    fn effects_of_0x5001_worker(&mut self, w: usize, on: bool) {
        let wk = &self.workers.list[w];
        if wk.chr_bound() && wk.u16(workers::BIND_ID) == 0x5001 {
            for id in map_fx::bound_effects(wk) {
                map_fx::set_flag_10(self, i32::from(id), !on);
            }
        }
    }

    /// Event to battle (7824e0): which of the workers' bodies the battle takes over — the one of the worker's own
    /// character when it is in the battle with the same model, else the first slot's with the model — and which
    /// go. `slots`: each battle slot's model when it is in the battle.
    pub(super) fn bodies_to_battle(&mut self, slots: &[Option<u32>]) {
        let mut taken = vec![false; slots.len()];
        for w in 0..self.workers.list.len() {
            let wk = &mut self.workers.list[w];
            if !wk.chr_bound() {
                continue;
            }
            let model = u32::from(wk.u16(workers::BIND_ID));
            let free = |s: usize| !taken[s] && slots[s] == Some(model);
            let own = usize::try_from(wk.i32(0x40)).ok().filter(|&s| s <= 0x1b && s < slots.len() && free(s));
            let slot = own.or_else(|| (0..slots.len()).find(|&s| free(s)));
            let bits = match slot {
                // (Its held bodies go with it: the battle's weapons are made of them.)
                Some(s) => {
                    taken[s] = true;
                    body::MOTIONS_GO
                }
                None => body::GOES | body::MOTIONS_GO | body::HELD_GO[0] | body::HELD_GO[1],
            };
            wk.set_u8(BODY, wk.u8(BODY) | bits);
        }
    }

    /// AtelEventRemoveForBattle (865dc0): the guide map off with its page and camera distance kept, the map's groups
    /// and its effects' state kept, the voice stream stopped; each body stopped, its hide bit kept and (unless 0230
    /// / 0231 left it) cleared, the effects stuck to it let go, its motions, held bodies and itself gone as
    /// [`FieldState::bodies_to_battle`] marked them (a worker with +0x36 bit 6 keeps all).
    pub(super) fn event_removed_for_battle(&mut self) {
        self.sound.cmd(0x0a, [0; 4]);
        guide_map::battle_start(self);
        self.keep_map_for_battle();
        for w in 0..self.workers.list.len() {
            let wk = &mut self.workers.list[w];
            wk.set_u16(workers::FLAGS, wk.flags() & !4);
            if wk.bind() != 1 {
                continue;
            }
            let stays = wk.flags2() & 0x40 != 0;
            let model = wk.u16(workers::BIND_ID);
            wk.set_u8(BODY, wk.u8(BODY) & !body::AGAIN);
            wk.set_u32(PLACED, wk.u32(PLACED) & !1);
            wk.set_u16(workers::FLAGS2, wk.flags2() & 0x9fff);
            wk.set_u32(WAS_HIDDEN, 0);
            let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut) else { continue };
            if !stays {
                ch.set_f32(crate::chr::SPEED, 0.0);
            }
            for (group, bit) in [(0u16, 0x2000u16), (2, 0x4000)] {
                if self.motion_groups.has((0, group, model)) {
                    wk.set_u16(workers::FLAGS2, wk.flags2() | bit);
                }
            }
            let flags = wk.u16(workers::PLACE);
            if flags & place::SHOWN == 0 {
                wk.set_u32(WAS_HIDDEN, u32::from(ch.u8(0x180) & 1));
            }
            if flags & place::HIDE_LEFT == 0 {
                // (Ch_SetResHide.)
                ch.set_u8(0x180, 0);
            }
            wk.set_u16(workers::PLACE, flags & !place::HIDE_LEFT);
            let bits = wk.u8(BODY);
            wk.set_u8(BODY, bits & !(body::MOTIONS_GO | body::HELD_GO[0] | body::HELD_GO[1]));
            map_fx::unstick(self, w);
            if stays {
                continue;
            }
            for k in 0..2 {
                if bits & (body::GOES | body::HELD_GO[k]) != 0 {
                    self.held_gone(w, k);
                }
            }
            if bits & body::GOES != 0 {
                let wk = &mut self.workers.list[w];
                wk.set_u8(BODY, wk.u8(BODY) & !body::GOES);
                self.body_gone(w);
            }
        }
    }

    fn held_gone(&mut self, w: usize, k: usize) {
        if let Some(held) = self.attachments.get_mut(w) {
            held[k] = None;
        }
        self.workers.list[w].set_u32(0xaf4 + 4 * k as u32, 0);
    }

    /// The worker's body gone (Ch_Dispose; its binding stays).
    fn body_gone(&mut self, w: usize) {
        self.chrs[w] = None;
        self.cloth_gone(w);
        let a = self.actor(w);
        (a.model, a.player) = (None, None);
        self.workers.list[w].set_u32(workers::CHR, 0);
    }

    /// Battle to event (7821f0), as the battle is let go (781590): each worker whose body the battle took gets the
    /// slot's of its character or its model back, as the battle left it, with the weapons the slot holds when it
    /// held any (none: that held body is gone for good); hidden when it was hidden before and the slot's record does
    /// not show it (+0x1c, 70f0 …), when the record says so (+0x1b clear, 70d9), or, by 020b, unless its character
    /// fights. A body the battle has no more is read again.
    pub(super) fn bodies_from_battle(&mut self) {
        use crate::battle::records::{self as r, Fields};
        let Some(battle) = self.battle_state.take() else { return };
        for w in 0..self.workers.list.len() {
            let wk = &self.workers.list[w];
            if !wk.chr_bound() || self.chrs.get(w).is_none_or(Option::is_none) {
                continue;
            }
            let model = u32::from(wk.u16(workers::BIND_ID));
            let has = |s: usize| {
                battle.bodies.get(s).is_some_and(|b| u32::from(b.model) == model)
                    && battle.records.get(s).u32_at(r::MODEL) == model
            };
            let own = usize::try_from(wk.i32(0x40)).ok().filter(|&s| s <= 0x1b && has(s));
            let Some(slot) = own.or_else(|| (0..r::FULL_SLOTS).find(|&s| has(s))) else {
                let wk = &mut self.workers.list[w];
                wk.set_u8(BODY, wk.u8(BODY) | body::AGAIN);
                continue;
            };
            let rec = battle.records.get(slot);
            let by_party = wk.u16(workers::PLACE) & place::BY_PARTY != 0;
            let was_hidden = match by_party {
                // ([112c895]: the front line.)
                true => !battle.front_line[..3].contains(&rec.u8_at(0xc)),
                false => wk.u32(WAS_HIDDEN) != 0,
            };
            let hidden = rec.u8_at(0x1b) == 0 || rec.u8_at(0x1c) == 0 && was_hidden;
            for k in 0..2 {
                if self.workers.list[w].u16(0xb14) & 1 << k == 0 {
                    continue;
                }
                let weapon = crate::battle::bodies::weapon_slot(slot, k);
                match battle.bodies.get(weapon) {
                    Some(held) if held.model != 0 => {
                        let mount = i32::from(battle.records.get(weapon).u8_at(0xd));
                        sys_natives::hold_body(self, w, k, held.model, mount);
                        if let Some(Some(a)) = self.attachments.get_mut(w).map(|s| &mut s[k]) {
                            a.hidden = hidden;
                        }
                    }
                    _ => {
                        self.held_gone(w, k);
                        let wk = &mut self.workers.list[w];
                        wk.set_i32(0xafc + 4 * k as u32, 0);
                        wk.set_u16(0xb04 + 2 * k as u32, 0);
                        wk.set_u16(0xb14, wk.u16(0xb14) & !(1 << k));
                    }
                }
            }
            let Some(from) = battle.bodies.get(slot) else { continue };
            let mut ch = from.chr.clone();
            ch.set_i32(0x190, i32::from(self.workers.list[w].id()));
            // (In battle 0x02370000 on ssbt02 one left shown hides too, until CHRREG.)
            let hides = hidden || battle_id(self) == 0x0237_0000 && self.map_id == level::SSBT02;
            set_hidden(&mut ch, hides);
            let a = &mut self.actors[w];
            a.player = Some(from.player.clone());
            a.parts_hidden = from.part_hidden.clone();
            a.pos = ch.pos();
            a.yaw = ch.f32(crate::chr::FACING);
            ch.set_f32(crate::chr::SPEED, 0.0);
            self.chrs[w] = Some(ch);
            // (The same body: its cloth goes on as the battle left it.)
            self.cloth_gone(w);
            let cloth_id = self.model_cloth.get(&from.model).and_then(|c| c.as_ref()).map(|c| c.id);
            if let (Some(id), Some(state), Some(cloth)) = (cloth_id, &from.cloth, self.cloth.get_mut(w)) {
                *cloth = Some((id, state.clone()));
            }
            if hidden {
                let wk = &mut self.workers.list[w];
                wk.set_u8(BODY, wk.u8(BODY) | body::HIDDEN);
            }
        }
        self.battle_state = Some(battle);
    }

    /// 8623b0: the party's three places as the battle leaves them (save +0x3d58).
    pub(super) fn party_after_battle(&mut self, save: &[u8]) {
        let slots = save.get(0x3d58..0x3d5b).unwrap_or_default();
        self.around_battle.party =
            slots.iter().filter(|&&c| c != 0xff).fold(0, |m, &c| m | 1u32 << (c & 0x1f));
    }

    /// MAPREG (861650), a state a step: 0 → 2 (its cache flush does nothing); 2 the battle's map unloaded and the
    /// field's read (yiFieldObjReadNB 908630 → yiReset 909a20); 3 the read is in (render status bit 0x20: the next
    /// step here): its scene loads (loadPhyreFieldMap), unless it waits for CHRREG's end (872a00: after a random
    /// battle or on bvyt00); 4 the render state, the guide map, the effects, the pages and the groups back, done.
    pub(super) fn map_back_step(&mut self, state: &mut u32, save: &[u8]) -> bool {
        match *state {
            0 => *state = 2,
            2 => {
                let field = self.map_before_battle.as_mut().and_then(|kept| kept.map.take());
                if let Some(map) = field {
                    self.put_map(*map);
                    // yiFieldObjReadNB (908630) reads the field's map by the save's number (+4) again.
                    if let Some(b) = save.get(4..6) {
                        self.globals.map_package_number = u32::from(u16::from_le_bytes([b[0], b[1]]));
                    }
                    // AtelSetMapIdPage: the walk mesh page the save image named (map_after_battle stored it
                    // as the alone page), then the page last switched with the guide.
                    let (_, with_guide, alone) = self.page_switch;
                    self.walk_mesh_page(with_guide);
                    self.walk_mesh_page(alone);
                }
                self.battle_map = None;
                self.battle_map_number = None;
                self.globals.chr_light.reset();
                let package = self.map_package.clone();
                guide_map::map_set_up(self, package.as_deref());
                self.map_setup();
                self.around_battle.scene_due = true;
                *state = 3;
            }
            3 => {
                if !self.scene_waits() {
                    self.load_field_scene();
                }
                *state = 4;
            }
            _ => {
                self.map_state_back();
                // AtelRecoverPreBgPage 873cc0: the pages the scripts last switched to, again.
                self.pages_again();
                return true;
            }
        }
        false
    }

    /// 872a00: the field map's scene loads at CHRREG's end (the level before the battle's own was bvyt00, or the
    /// battle was a random one).
    fn scene_waits(&self) -> bool {
        self.map_id == level::BVYT00 || end_kind(self) == 1
    }

    /// loadPhyreFieldMap (908000) and, once its files are in, fieldMapInitialize at the scene's next render: at
    /// once here, so it comes between this frame's workers and the next one's as it does there (the main loop holds
    /// the event while the files load: 81fcd0).
    fn load_field_scene(&mut self) {
        if std::mem::take(&mut self.around_battle.scene_due) {
            self.map_setup();
        }
    }

    /// CHRREG (861850): each worker's body read again when it went, put back in its place, what is stuck to it stuck
    /// again; then every worker runs again (+0x34 bit 2), control comes back after three frames, and the field
    /// map's scene loads if it waited. A step goes on until it waits for a read.
    pub(super) fn bodies_back_step(&mut self, state: &mut u32, save: &[u8]) -> bool {
        if *state == 0 {
            self.around_battle.bodies = BodiesTask { step: 1, ..Default::default() };
            *state = 1;
        }
        while self.around_battle.bodies.worker < self.workers.list.len() {
            if self.body_back(save) {
                return false;
            }
        }
        for wk in &mut self.workers.list {
            wk.set_u16(workers::FLAGS, wk.flags() | 4);
        }
        self.workers.sys.keep_parts_after_battle = 0;
        self.around_battle.control_wait = 3;
        self.around_battle.kept = Vec::new();
        if self.scene_waits() {
            self.load_field_scene();
        }
        true
    }

    /// A read asked for by CHRREG: whether it has to be waited for (one the cache has is there).
    fn read_again(&mut self, kind: u8, number: u32) -> bool {
        let read = &mut self.around_battle.bodies.read;
        let new = !read.contains(&(kind, number));
        if new {
            read.push((kind, number));
        }
        new
    }

    /// CHRREG's states for its worker, from the one it is at; whether it waits for a read.
    fn body_back(&mut self, save: &[u8]) -> bool {
        let BodiesTask { worker: w, step, .. } = self.around_battle.bodies;
        let wk = &self.workers.list[w];
        let model = wk.u16(workers::BIND_ID);
        let at = |g: &mut FieldState, step| g.around_battle.bodies.step = step;
        match step {
            1 if wk.bind() != 1 => {
                map_fx::stick_again(self, w);
                at(self, 0xe);
            }
            1 => at(self, 2),
            // The body's data, when it went.
            2 => {
                let gone = wk.u32(workers::CHR) == 0 || wk.u8(BODY) & body::AGAIN != 0;
                at(self, 4);
                return gone && self.read_again(1, u32::from(model));
            }
            // The held bodies 0229 / 022a drop, and the others' data.
            4 | 6 => {
                let k = usize::from(step / 2 - 2);
                if wk.u16(workers::PLACE) & place::DROPS_HELD[k] != 0 {
                    sys_natives::detach(self, w, k);
                    let wk = &mut self.workers.list[w];
                    wk.set_u16(workers::PLACE, wk.u16(workers::PLACE) & !place::DROPS_HELD[k]);
                }
                let wk = &self.workers.list[w];
                let held = wk.u16(0xb04 + 2 * k as u32);
                let gone = wk.u32(0xaf4 + 4 * k as u32) == 0 && wk.u16(0xb14) & 1 << k != 0;
                at(self, step + 2);
                return gone && (k == 0 || held != 0) && self.read_again(1, u32::from(held));
            }
            // Its resident motions; the second group's read leaves the step once more when it is in (861e32).
            8 => {
                let again = wk.flags2() & 0x2000 != 0;
                at(self, 0xa);
                return again && self.read_again(2, u32::from(model));
            }
            0xa => {
                let again = wk.flags2() & 0x4000 != 0;
                let waits = again && self.read_again(2, 2 << 16 | u32::from(model));
                at(self, if waits { 0xb } else { 0xc });
                return again;
            }
            0xb => {
                at(self, 0xc);
                return true;
            }
            0xc => {
                self.body_made_again(w, save);
                at(self, 0xe);
            }
            _ => {
                self.around_battle.bodies.worker += 1;
                at(self, 1);
            }
        }
        false
    }

    /// CHRREG's state 0xc (861b9f): a body that went made again, its held bodies made of the equipment the
    /// character wears now, and the body in its place.
    fn body_made_again(&mut self, w: usize, save: &[u8]) {
        let wk = &self.workers.list[w];
        let model = wk.u16(workers::BIND_ID);
        if wk.u32(workers::CHR) == 0 || wk.u8(BODY) & body::AGAIN != 0 {
            self.cloth_gone(w);
            let mut ch = self.allocate_body(model);
            let wk = &mut self.workers.list[w];
            ch.set_i32(0x190, i32::from(wk.id()));
            // (TkChSetBattleChrNum.)
            let character = wk.i32(0x40);
            ch.set_i32(0x18c, if character == -1 { 0xff } else { character });
            wk.set_u32(workers::CHR, 1);
            if self.chrs.len() <= w {
                self.chrs.resize(w + 1, None);
            }
            self.chrs[w] = Some(ch);
            self.bind_motions(w, model);
            let a = self.actor(w);
            a.model = Some(model);
            a.motion = None;
            // (TkCh_Allocate 872210's parts.)
            a.parts_hidden = match model {
                3 => vec![false, true, false],
                7 => vec![false, false],
                _ => Vec::new(),
            };
        }
        let wk = &mut self.workers.list[w];
        wk.set_u8(BODY, wk.u8(BODY) & !body::AGAIN);
        let character = wk.i32(0x40);
        for k in 0..2 {
            let wk = &self.workers.list[w];
            if wk.u32(0xaf4 + 4 * k as u32) != 0 || wk.u16(0xb14) & 1 << k == 0 {
                continue;
            }
            // (The save record's weapon +0x2d or armour +0x2e, by the worker's character: −1 reads before the
            // first record as the game does.)
            let at = 0x55cc + i64::from(character) * 0x94 + 0x2d + k as i64;
            let worn = usize::try_from(at).ok().and_then(|at| save.get(at)).copied().unwrap_or(0xff);
            let held = crate::battle::bodies::equipment_model(save, worn);
            let mount = wk.i32(0xafc + 4 * k as u32);
            self.workers.list[w].set_u16(0xb04 + 2 * k as u32, held);
            if held != 0 {
                sys_natives::hold_body(self, w, k, held, mount);
            }
        }
        let wk = &self.workers.list[w];
        if wk.flags2() & 0x40 == 0 && wk.u32(workers::CHR) != 0 && wk.u32(PLACED) & 1 == 0 {
            self.body_in_place(w, save);
        }
    }

    /// Whether the level or the one before it has the name hash: the field's map or the battle's own.
    fn level_is(&self, level: u32) -> bool {
        self.map_id == level || self.around_battle.map_again && self.around_battle.battle_level == level
    }

    /// 862d70(worker, 1) with 86e5b0: the body takes the event's state back and stands at its worker's place (0.1
    /// higher), or the worker at the body's (01ca / 01cb); a body the battle left hidden hides; its motion stops
    /// unless it keeps it, and a few bodies start one of theirs. Not for the character an event effect after the
    /// battle (return modes 3 and 4) plays on.
    fn body_in_place(&mut self, w: usize, save: &[u8]) {
        let story = save.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let wk = &mut self.workers.list[w];
        let flags = wk.u16(workers::PLACE);
        wk.set_u16(workers::PLACE, flags & !(place::FROM_BODY | place::KEEPS_MOTION | place::BY_PARTY));
        let actor = self.workers.sys.battle_return_params[2];
        if matches!(self.battle_mode_copy & 0xff, 3 | 4) && self.workers.list[w].i32(0x40) == actor {
            return;
        }
        if flags & place::FROM_BODY != 0
            && let Some(ch) = self.chrs[w].as_ref()
        {
            let wk = &mut self.workers.list[w];
            wk.set_position(ch.pos());
            let heading = ch.f32(crate::chr::HEADING);
            wk.set_pf(p::DIR_YAW, heading);
            wk.set_pf(p::YAW, heading);
        }
        self.body_taken_back(w, flags);
        let wk = &mut self.workers.list[w];
        wk.set_u8(BODY, wk.u8(BODY) & !body::KEEPS_MOTION);
        let model = wk.u16(workers::BIND_ID);
        let (mut pos, dir, yaw) = (wk.position(), wk.pf(p::DIR_YAW), wk.pf(p::YAW));
        if !(model == 0x20e5 && self.level_is(level::MACA00) && (0x5be..0x5ce).contains(&story)) {
            pos[1] = (f64::from(pos[1]) - 0.1) as f32;
        }
        let slot = self.workers.list[w].u8(0xaf);
        if let Some(ch) = self.chrs[w].as_mut() {
            ch.set_pos(pos);
            let f = ch.u32(crate::chr::FLAGS);
            if f & 1 == 0 {
                ch.set_u32(crate::chr::FLAGS, f | 0x10);
            }
            // (82b1b0: the facing and the heading of travel; then 82b520 the facing.)
            ch.set_f32(crate::chr::HEADING, dir);
            ch.set_f32(crate::chr::FACING, yaw);
            ch.set_u8(0x184, slot);
        }
        if self.cloth_reset.len() <= w {
            self.cloth_reset.resize(w + 1, false);
        }
        self.cloth_reset[w] = true;
        if slot < 16 {
            self.workers.sys.body_slots[usize::from(slot)] = i32::from(self.workers.list[w].id());
        }
        let a = self.actor(w);
        (a.pos, a.yaw) = (pos, yaw);
        map_fx::stick_again(self, w);
        let holds = self.workers.list[w].u16(0xb14) & 1 != 0;
        let keep_parts = self.workers.sys.keep_parts_after_battle != 0;
        let mut part = |n: usize, hidden: bool| {
            let parts = &mut self.actors[w].parts_hidden;
            if parts.len() <= n {
                parts.resize(n + 1, false);
            }
            parts[n] = hidden;
        };
        match model {
            3 if !keep_parts => {
                part(1, true);
                part(2, false);
            }
            7 => part(1, holds),
            _ => {}
        }
        self.effects_of_0x5001_worker(w, true);
        // (Ch_MotionSetLow2 8373e0.)
        let motion = match model {
            0x107e if story != 0x8e8 => Some((0x107e_1001, -1)),
            0x107f if story != 0x8e8 => Some((0x107f_1001, -1)),
            4 if self.level_is(level::STBV01) && (0x8d9..=0x8f1).contains(&story) && story != 0x8e8 => {
                Some((0x0004_1006, -1))
            }
            0x20d9 if story < 0x3f2 && self.level_is(level::DJYT02) => Some((0x6004_100a, 1)),
            _ => None,
        };
        if let Some((motion, end)) = motion {
            sys_natives::play_frames(self, w, motion, 0, 0, end);
        }
        let wk = &mut self.workers.list[w];
        wk.set_u32(PLACED, wk.u32(PLACED) | 1);
        wk.set_u16(workers::PLACE, wk.u16(workers::PLACE) | 1);
    }

    /// 86e5b0: the body's own state back (828620), then hidden or shown with its held bodies, its motion stopped.
    fn body_taken_back(&mut self, w: usize, flags: u16) {
        let Some(mut ch) = self.chrs[w].take() else { return };
        let parent = |g: &FieldState, tag: i32| {
            g.workers.list.iter().position(|wk| i32::from(wk.id()) == tag).map_or(0, |p| p as u32 + 1)
        };
        if let Some(kept) = self.around_battle.kept.get_mut(w).and_then(Option::take) {
            let (kept_chr, kept) = *kept;
            take_back(&mut ch, &kept_chr);
            let tag = ch.i32(0x1b8);
            let hung = if tag == -1 { 0 } else { parent(self, tag) };
            ch.set_u32(crate::chr::PARENT, hung);
            let a = &mut self.actors[w];
            // (What the record's fields are here.)
            a.draw_offset = kept.draw_offset;
            a.pitch = kept.pitch;
            a.shade = kept.shade;
            (a.org, a.hsv_pass, a.hsv_scale) = (None, false, None);
            a.chr_textures = ChrTextures::default();
            (a.face, a.face_layers) = (None, Vec::new());
        }
        let wk = &mut self.workers.list[w];
        let mut hide = (wk.u8(BODY) & body::HIDDEN != 0).then_some(true);
        wk.set_u8(BODY, wk.u8(BODY) & !body::HIDDEN);
        if wk.u16(workers::PLACE) & place::SHOWN != 0 {
            hide = Some(false);
            wk.set_u16(workers::PLACE, wk.u16(workers::PLACE) & !place::SHOWN);
        }
        let character = wk.i32(0x40);
        if flags & place::BY_PARTY != 0 && character < 8 {
            hide = Some(self.around_battle.party & 1 << (character & 0x1f) == 0);
        }
        if let Some(hide) = hide {
            set_hidden(&mut ch, hide);
            // MsSetChrShadowMode 872380: the held bodies too.
            let held = self.workers.list[w].u16(0xb14);
            if let Some(slots) = self.attachments.get_mut(w) {
                for (k, a) in slots.iter_mut().enumerate() {
                    if held & 1 << k != 0
                        && let Some(a) = a
                    {
                        a.hidden = hide;
                    }
                }
            }
        }
        // (MagicFile_GetMagicId: the event effect's file while one is loaded. Those of sins07 keep the motions.)
        let magic = if self.effects.state != 0 { self.effects.id } else { -1 };
        if flags & place::KEEPS_MOTION == 0 && !(0x26e..=0x275).contains(&magic) {
            ch.stop_motion();
        }
        self.chrs[w] = Some(ch);
    }

    /// DONE (861480): the workers run and the world is drawn again, the player's last place is where the player
    /// is (no distance counts), the return is over.
    pub(super) fn return_done(&mut self) {
        let s = &mut self.workers.sys;
        s.holds &= !holds::BATTLE_END;
        s.player_prev = s.player_pos;
        self.around_battle.returning = false;
    }

    /// The windows' status' countdown (871fc7): after the return's DONE, with no menu and no battle, control may come
    /// back once it runs out; whether it just did.
    pub(super) fn control_wait_step(&mut self) -> bool {
        let around = &mut self.around_battle;
        if around.control_wait == 0 || around.returning || self.menu.is_some() || self.battle.is_some() {
            return false;
        }
        around.control_wait -= 1;
        if around.control_wait != 0 {
            return false;
        }
        self.workers.sys.holds &= !holds::BATTLE_MUSIC;
        true
    }
}

/// chr_set_hide_bits (82ba30) with mask 1.
fn set_hidden(ch: &mut crate::chr::Chr, hidden: bool) {
    let b = ch.u8(0x180);
    if hidden {
        ch.set_u8(0x180, b | 1);
    } else {
        ch.set_u32(0x820, ch.u32(0x820) | 4);
        ch.set_u8(0x180, b & !1);
    }
}

impl Event {
    /// MsBattleExe (781020) and the read steps after it (783020), as the frame's battle step: whether the battle's
    /// set-up is due this frame. The battle's first step keeps the field and starts its transition; the battle's
    /// file is read once the task queue is empty; as it comes in the event is let go, and the battle's own map read
    /// in the place of the field's.
    pub(super) fn battle_read_step(&mut self) -> bool {
        self.state.around_battle.frames = self.state.around_battle.frames.saturating_add(1);
        match self.state.around_battle.read {
            Read::None => {
                self.state.around_battle =
                    AroundBattle { read: Read::Queue, frames: 1, ..Default::default() };
                self.state.battle_scripted = self.state.battle.is_some_and(|(b, _)| b.scripted);
                effects::freed_for_battle(&mut self.state);
                self.state.enter_battle_messages();
                self.state.battle_start_field_side(&self.vm.memory.global[0]);
                self.battle_transition();
            }
            Read::Queue if self.state.callbacks.is_empty() => self.state.around_battle.read = Read::File,
            Read::Queue => {}
            // (Aerugo's: a breaking screen first takes its picture of the field. There the reads that follow are
            // long enough for it.)
            Read::File if self.state.transition_hold > 0 => {}
            Read::File => {
                self.state.around_battle.read = Read::Ready;
                if let Err(e) = self.battle_file_in() {
                    log::error!("GAP: battle set-up failed: {e}");
                }
            }
            // 9: the map's read is in, its scene loads; 0x22: the scene is in.
            Read::Map => self.state.around_battle.read = Read::Scene,
            Read::Scene => self.state.around_battle.read = Read::Ready,
            Read::Ready => {}
        }
        self.state.around_battle.read == Read::Ready
    }

    /// Read step 7 (783e20): the battle's records made, the event let go for it; step 8 when the battle has its own
    /// map (908600 / 9083a0 → yiReset: the field's unloaded).
    fn battle_file_in(&mut self) -> Result<(), String> {
        let vfs = self.state.vfs.clone().ok_or("no archive")?;
        self.battle_records(&vfs)?;
        if self.state.load_battle_map() {
            self.state.around_battle.battle_level = self.state.map_id;
            self.state.around_battle.read = Read::Map;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
