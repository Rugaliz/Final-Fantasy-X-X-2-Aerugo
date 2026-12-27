//! The engine's effect-script machine (opu, Yonishi's ET): instances over a work buffer, each a header and a
//! table of 0x100-byte objects run from index lists; every object has four script threads of 16-bit opcode
//! words (re/spec/et.md).
//!
//! The machine works on the effect's address space ([`Space`]): the scripts lie in the effect file's data, the
//! instances in the work buffers the drivers hand it, and the host's context frames (0x400 bytes each, the
//! engine's scratch stack) in a region of their own, so the handlers read the same offsets the original does.

mod breaking;
pub mod broken_screen;
mod chain;
pub mod draw;
pub mod encount;
pub mod eternal;
pub mod mdc;
pub mod ops;
pub mod own;
pub mod pieces;
pub mod plane;
pub mod radial_lines;
mod scene_ops;
pub mod status;
pub mod trail;
pub mod wave;

use crate::ppp::Space;
use crate::ppp::sdk::EffectApi;

use crate::chr::elements::{IDENTITY, Mat};

/// The matrices a particle part runs under (opu_part_run): the world (its parent's matrix, [0230ff60]), the
/// frame (the part's placement, pppSetMatrix, [0230ffa0]), the camera and the view (world · frame, [0230ff20] /
/// [0230fe20]) and the screen ([0230fe60]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartMatrices {
    pub world: Mat,
    pub frame: Mat,
    pub camera: Mat,
    pub view: Mat,
    pub screen: Mat,
}

/// The instance table's entries (header +0x50 → +0x40..): the overlay's own hooks, which tie the machine's
/// objects to the particle runtime.
pub trait Hooks {
    /// +0x40 (10001730): the object's particle group (+0xd0) bound to its program table, once per group.
    fn bind_group(&mut self, m: &mut Space, obj: u32);
    /// +0x44 (10001280): a particle part for the object (keyed by its file and +0x1a; +0xbc the part's record),
    /// started from the group's part list entry +0xd4.
    fn start_part(&mut self, m: &mut Space, obj: u32);
    /// +0x48 (100013b0): the object's part stepped under `mats`; a finished part is freed. True when finished.
    fn run_part(&mut self, m: &mut Space, obj: u32, mats: &PartMatrices) -> bool;
    /// +0x54 (10001560): the object's part freed (kind 3 with a part).
    fn kill_part(&mut self, m: &mut Space, obj: u32);
    /// The renderer's data of an object let go (opus_prog_off's InitVFXRenderDataShp calls): the call joins the
    /// instance's draws.
    fn release_render(&mut self, call: crate::ppp::RenderCall);
    /// +0x60 (10001630): the particle environment over the instance's pool (header +0xa0, size +0xa4), unless
    /// a group's lists are set.
    fn init_env(&mut self, m: &mut Space, header: u32);
    /// The engine's vector-unit random generator (the host's).
    fn vu(&mut self) -> &mut crate::ppp::VuRand;
    /// +0x7c: the instance has its own opcode table (the words with bit 0x100); instance 0's is none.
    fn own_ops(&self) -> bool {
        true
    }
}

/// No hooks (an instance without an overlay table): each call is a loud gap.
#[derive(Debug, Default)]
pub struct NoHooks {
    pub vu: crate::ppp::VuRand,
}

impl Hooks for NoHooks {
    fn bind_group(&mut self, _: &mut Space, _: u32) {
        log::error!("GAP: ET hook +0x40 (group bind) without an overlay");
    }
    fn start_part(&mut self, _: &mut Space, _: u32) {
        log::error!("GAP: ET hook +0x44 (part start) without an overlay");
    }
    fn run_part(&mut self, _: &mut Space, _: u32, _: &PartMatrices) -> bool {
        log::error!("GAP: ET hook +0x48 (part run) without an overlay");
        true
    }
    fn kill_part(&mut self, _: &mut Space, _: u32) {
        log::error!("GAP: ET hook +0x54 (part kill) without an overlay");
    }
    /// (An instance without an overlay has no draw list to say it in.)
    fn release_render(&mut self, _: crate::ppp::RenderCall) {}
    fn init_env(&mut self, _: &mut Space, _: u32) {
        log::error!("GAP: ET hook +0x60 (environment) without an overlay");
    }
    fn vu(&mut self) -> &mut crate::ppp::VuRand {
        &mut self.vu
    }
}

/// Where the context frames live in the effect's address space.
pub const FRAMES: u32 = 0x7f00_0000;
/// The frames' depth (the scratch stack the host and the handlers allocate from).
const FRAME_DEPTH: u32 = 4;
/// A context frame's size (op_spr_alloc(0x400)).
pub const FRAME: u32 = 0x400;

/// The instance header (the work buffer's first 0x100 bytes).
pub mod header {
    pub const SLOT: u32 = 0;
    pub const DATA: u32 = 4;
    pub const RUN_LIST: u32 = 0x10;
    pub const DRAW_LIST: u32 = 0x14;
    pub const LIST_C: u32 = 0x18;
    pub const LIST_D: u32 = 0x1c;
    pub const OBJECTS: u32 = 0x20;
    pub const SELF: u32 = 0x24;
    pub const COUNT: u32 = 0x34;
    pub const TABLE: u32 = 0x50;
    pub const FILES: u32 = 0x60;
}

/// An object's fields (0x100 bytes).
pub mod object {
    /// The four threads' pcs (0 none).
    pub const THREADS: u32 = 0;
    /// The threads' waits (bytes).
    pub const WAITS: u32 = 0x10;
    /// The bind slot (u16), the target it acts on (byte), the file slot (byte).
    pub const BIND: u32 = 0x14;
    pub const TARGET: u32 = 0x18;
    pub const FILE: u32 = 0x1e;
    /// Which threads ran in the second pass (bits 0..3).
    pub const RAN: u32 = 0x1f;
    /// The threads' loop marks.
    pub const MARKS: u32 = 0x20;
    /// Place, velocity and acceleration (two vectors each), the scaled place.
    pub const PLACE: u32 = 0x30;
    pub const VELOCITY: u32 = 0x50;
    pub const ACCELERATION: u32 = 0x70;
    pub const SCALED: u32 = 0x90;
    pub const MOTION_FLAGS: u32 = 0xb2;
    /// The counters (bytes, by the word's top nibble).
    pub const COUNTERS: u32 = 0xb4;
    pub const KIND: u32 = 0xba;
}

/// The context frame's fields.
pub mod frame {
    pub const YIELD: u32 = 0x210;
    pub const OBJECT_INDEX: u32 = 0x214;
    pub const THREAD: u32 = 0x216;
    pub const POSITION: u32 = 0x218;
    pub const WORD: u32 = 0x21a;
    pub const PHASE: u32 = 0x21c;
    pub const SECOND_PASS: u32 = 0x21d;
    pub const IN_BATTLE: u32 = 0x21e;
    pub const STOP: u32 = 0x21f;
    pub const OBJECT: u32 = 0x220;
    pub const LIST: u32 = 0x224;
    pub const VIEW: u32 = 0x280;
    pub const VIEW2: u32 = 0x2c0;
    /// The copy of the instance header.
    pub const HEADER: u32 = 0x300;
}

/// A bind entry (DAT 012a4100, 0x20 bytes): the id it serves, the target count and an "in use" byte, the
/// targets, the caster, the file slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bind {
    pub id: u32,
    pub count: u8,
    pub active: u8,
    pub word_c: u32,
    pub targets: [u8; 8],
    pub caster: u8,
    pub file: u8,
    pub byte_1d: u8,
}

impl Default for Bind {
    /// A free entry (7fef70 / 7fe920): id −1, one target (0) of its own, file slot 0xff.
    fn default() -> Self {
        Bind {
            id: u32::MAX,
            count: 1,
            active: 1,
            word_c: 0,
            targets: [0; 8],
            caster: 0,
            file: 0xff,
            byte_1d: 0,
        }
    }
}

/// A frame final (op_func_final_set).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Final {
    /// An instance's hook +0x74: its third list run (phase 2).
    Instance(u16),
    /// The battle transition's faces (instance 0).
    BrokenScreen { work: u32, pc: u32, face: broken_screen::Face },
    /// The wave transition's sheet (instance 0).
    Wave { work: u32 },
    /// A screen flash of an object's colour (`eternal`: of instance 0).
    Flash { eternal: bool, obj: u32, pc: u32 },
}

/// The machine's state beside the address space.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    /// DAT 012a40c0: the instances by slot (their work buffers).
    pub instances: [u32; 16],
    /// DAT 012a4100: the bind table; its owners (DAT 012a4104).
    pub binds: Vec<Bind>,
    pub bind_owners: Vec<u32>,
    /// The scratch stack's depth (DAT 2332ea1).
    pub depth: u32,
    /// The ET debug switch (DAT 2322790): off in the game.
    pub debug: bool,
    /// Print every opcode run (AERUGO_ET_TRACE, a development switch).
    pub trace: bool,
    /// DAT 012a8100: the bodies by index (0xf0); in the battle the first 0x20 are the battle's (7fe200:
    /// MsGetChrHandle of each slot), so those come from the battle; the rest are the field's actors (opcode 64).
    pub chrs: Vec<u32>,
    /// DAT 011a0061: opcode c0's latch (set 1, cleared 2, waited on 3).
    pub latch: u8,
    /// DAT 113fcd0 / 113fd10: the view and screen matrices the draw entry sets (7c0070 / 7bba50); every
    /// context frame starts with them (+0x280 / +0x2c0).
    pub view: Mat,
    pub screen: Mat,
    /// DAT 012a84c0: the bodies' part masks (a part whose object's +0xb3 shares a bit with its body's draws
    /// without colour).
    pub part_masks: Vec<u8>,
    /// DAT c48cc0: the place opcode 3d 2 marks.
    pub mark: [f32; 3],
    /// The texture cue (DAT 011a01a0.. ring of 0x40): the queued uploads' masks and sizes, oldest first; the
    /// draw entry's 7e4720 takes up to 1 MiB of them a frame.
    pub tex_queue: std::collections::VecDeque<(u32, u32)>,
    /// DAT ccb9d4: the remaster's texture variant the cue picks for some magics (the renderer reads it).
    pub texture_variant: u32,
    /// The magic file the machine runs (DAT c64ca0; −1 none).
    pub magic: u32,
    /// DAT 011a0084: the effect served by the last instance made in slot 1 (7fda80).
    pub instance_one_effect: u32,
    /// DAT 011a006e: the overlay's flags opcode 52 tests (cleared at the start, 7ff960).
    pub overlay_flags: u8,
    /// DAT 011a0063 (and its opposite DAT ccb9d0 the renderer reads): the bodies' shadow switch (7ff090; 1 at
    /// the start).
    pub shadow_switch: bool,
    /// DAT 011a006b: the flag opcode b0 9 waits for (cleared at the start).
    pub flag_6b: u8,
    /// The bodies' ET status table (DAT 012a22c0) and their kept masks (DAT 012a85b0).
    pub status: status::StatusTable,
    /// DAT 00ccb248: the remaster's flag word 7fb470 / 7fb4c0 change (bit 0).
    pub remaster_flags: u32,
    /// DAT 011a0080: the overlay's mode word (0x800 at the start; 7fb690 clears it).
    pub overlay_mode: u16,
    /// Instance 0 (op_init_ffx's), with its own address space; none before the boot.
    pub eternal: Option<Box<eternal::Eternal>>,
    /// DAT 0119fe98: et_ffx.bin's place in instance 0's space; DAT 0119fe90: the battle's ET file's.
    pub ffx: u32,
    pub battle_file: u32,
    /// DAT 012a12f8: the object 7fd7f0 made last; DAT c48d78: the bind id op_et_bindeff started last.
    pub last_unit: u32,
    pub last_bind_effect: u32,
    /// DAT 0119fed0: the bodies' own ET data loaded (eight); the models' data in instance 0's space.
    pub monster_files: [u32; 8],
    pub chr_files: Vec<(u16, u32)>,
    /// DAT 011a0065: every body's bind effects off (7fbc20 / 7fb940).
    pub bind_effects_off: bool,
    /// Instance 0 runs (its space lent to the host).
    pub inside_eternal: bool,
    /// Ch_SetOrgMatrix's links: a body (its handle) whose origin matrix (chr +0x10c) is an object's +0xc0 in an
    /// instance (slot, address); refreshed into the body after the instance's run.
    pub orgs: Vec<(u32, u16, u32)>,
    /// DAT 011a006c: the effect camera's limit (opcode 39 9: 0x1000 + its operand, 10 clears it).
    pub camera_limit: i16,
    /// DAT 0119fef8: the weapons' after-image counters (four).
    pub weapon_counters: [u8; 4],
    /// The texture places the bodies' own ET data took.
    pub monster_places: [u8; 8],
    /// The weapons' own ET data (instance 0's addresses), the slots that hold them, how far each glows.
    pub weapon_files: [u32; 4],
    pub weapon_slots: [u8; 4],
    pub weapon_glow: [i8; 4],
    /// The ET's frame finals (op_func_final_set lists 0 / 0x20 / 0x40 / 0x60 at DAT 011a0960 / 011a09e0, 32 each):
    /// the instance whose third list runs (hook +0x74: opu_main_host(slot, 2)) once after the draw.
    pub finals: [Vec<Final>; 4],
    /// The remaster's broken screen, its first block not let go yet, and the motion blur its step asked for.
    pub broken_screen: broken_screen::BrokenScreen,
    pub shards_start: bool,
    pub motion_blur: Option<i16>,
    /// DAT 012f20a4: the bodies in pieces (three at most).
    pub broken: [Option<Box<pieces::Broken>>; 3],
    /// ET opcode 0x89's copies of bodies' model parts (OEF2 kind 4 slots).
    pub mdc: Vec<mdc::Copy>,
    /// opp_dbg_draw_line's calls for magic 0x2c6 so far (022fb3f8: never taken back).
    pub specular_calls: i32,
    /// The screen fades and the radial blur the objects asked for this frame; the draw kinds met with no port.
    pub fades: Vec<([f32; 4], u32)>,
    /// The screen flashes asked for this frame, and whether by its finals.
    pub flashes: Vec<(crate::ppp::vfx::Flash, bool)>,
    pub radial_blur: draw::RadialBlur,
    /// The characters' cluster is in the scene's second world for this frame's draw (PhyreScene +0xfb44 == 0,
    /// by 65a550; 658f00 puts it back after each frame drawn while no draw situation waits).
    pub characters_apart: bool,
    /// The scene's depth is cleared after the post-process, before those characters and the effects (0xdb8 641e40:
    /// PhyreScene +3), until an effect turns it off.
    pub clears_depth: bool,
    /// The scene's focus switch as opcode a8 3 found it, until a8 4 puts it back (DAT 11a0068 / 69).
    pub focus_before: Option<bool>,
    /// The bodies opcode fe made, by their character number.
    pub own_bodies: Vec<(u16, u32)>,
    pub radial_lines: radial_lines::RadialLines,
    pub kinds_seen: Vec<u8>,
    /// The battle the transition waits for is ready (781650).
    pub battle_ready: bool,
    /// DAT 011a0067: op_wot_triger's packet reset (7ec470 rebuilds the packet lists when set).
    pub packet_reset: bool,
}

impl Default for Machine {
    fn default() -> Self {
        let mut binds = vec![Bind::default(); 0x200];
        binds[0].id = u32::MAX;
        Machine {
            instances: [0; 16],
            binds,
            bind_owners: vec![0; 0x200],
            depth: 0,
            debug: false,
            trace: std::env::var_os("AERUGO_ET_TRACE").is_some(),
            chrs: vec![0; 0xf0],
            latch: 0,
            broken: [None, None, None],
            mdc: Vec::new(),
            specular_calls: 0,
            view: IDENTITY,
            screen: IDENTITY,
            part_masks: vec![0; 0x100],
            mark: [0.0; 3],
            tex_queue: std::collections::VecDeque::new(),
            texture_variant: 0,
            magic: u32::MAX,
            instance_one_effect: 0,
            overlay_flags: 0,
            shadow_switch: true,
            flag_6b: 0,
            status: status::StatusTable::default(),
            remaster_flags: 0,
            overlay_mode: 0,
            eternal: None,
            ffx: 0,
            battle_file: 0,
            last_unit: 0,
            last_bind_effect: 0,
            monster_files: [0; 8],
            chr_files: Vec::new(),
            bind_effects_off: false,
            weapon_counters: [0; 4],
            monster_places: [0; 8],
            weapon_files: [0; 4],
            weapon_slots: [0xff; 4],
            weapon_glow: [0; 4],
            inside_eternal: false,
            camera_limit: 0,
            orgs: Vec::new(),
            finals: Default::default(),
            packet_reset: false,
            broken_screen: broken_screen::BrokenScreen::default(),
            shards_start: false,
            motion_blur: None,
            battle_ready: false,
            fades: Vec::new(),
            flashes: Vec::new(),
            radial_blur: draw::RadialBlur::default(),
            characters_apart: false,
            clears_depth: false,
            focus_before: None,
            own_bodies: Vec::new(),
            radial_lines: radial_lines::RadialLines::default(),
            kinds_seen: Vec::new(),
        }
    }
}

/// The ET machine lent to an effect host for a call: taken out of the state, a fresh stand-in left in its place.
/// Nothing may write to the stand-in (what does is lost when the machine comes back); [`give_back`] says so
/// loudly, naming what was written.
pub fn lend(slot: &mut Machine) -> Machine {
    std::mem::take(slot)
}

/// The lent machine back in its place; a GAP for each part of the stand-in something wrote to meanwhile.
pub fn give_back(slot: &mut Machine, machine: Machine, place: &str) {
    let stand_in = std::mem::replace(slot, machine);
    let fresh = Machine::default();
    if stand_in != fresh {
        let written = stand_in.written_fields(&fresh);
        log::error!(
            "GAP: {place}: written to the ET machine's stand-in while it was lent (lost): {written:?}"
        );
    }
}

impl Machine {
    /// The fields that differ from `fresh`.
    fn written_fields(&self, fresh: &Machine) -> Vec<&'static str> {
        [
            ("instances", self.instances != fresh.instances),
            ("binds", self.binds != fresh.binds),
            ("bind_owners", self.bind_owners != fresh.bind_owners),
            ("depth", self.depth != fresh.depth),
            ("debug", self.debug != fresh.debug),
            ("trace", self.trace != fresh.trace),
            ("chrs", self.chrs != fresh.chrs),
            ("latch", self.latch != fresh.latch),
            ("view", self.view != fresh.view),
            ("screen", self.screen != fresh.screen),
            ("part_masks", self.part_masks != fresh.part_masks),
            ("mark", self.mark != fresh.mark),
            ("tex_queue", self.tex_queue != fresh.tex_queue),
            ("texture_variant", self.texture_variant != fresh.texture_variant),
            ("magic", self.magic != fresh.magic),
            ("overlay_flags", self.overlay_flags != fresh.overlay_flags),
            ("shadow_switch", self.shadow_switch != fresh.shadow_switch),
            ("flag_6b", self.flag_6b != fresh.flag_6b),
            ("status", self.status != fresh.status),
            ("remaster_flags", self.remaster_flags != fresh.remaster_flags),
            ("overlay_mode", self.overlay_mode != fresh.overlay_mode),
            ("eternal", self.eternal != fresh.eternal),
            ("ffx", self.ffx != fresh.ffx),
            ("battle_file", self.battle_file != fresh.battle_file),
            ("last_unit", self.last_unit != fresh.last_unit),
            ("last_bind_effect", self.last_bind_effect != fresh.last_bind_effect),
            ("monster_files", self.monster_files != fresh.monster_files),
            ("chr_files", self.chr_files != fresh.chr_files),
            ("bind_effects_off", self.bind_effects_off != fresh.bind_effects_off),
            ("inside_eternal", self.inside_eternal != fresh.inside_eternal),
            ("orgs", self.orgs != fresh.orgs),
            ("camera_limit", self.camera_limit != fresh.camera_limit),
            ("weapon_counters", self.weapon_counters != fresh.weapon_counters),
            ("monster_places", self.monster_places != fresh.monster_places),
            ("weapon_files", self.weapon_files != fresh.weapon_files),
            ("weapon_slots", self.weapon_slots != fresh.weapon_slots),
            ("weapon_glow", self.weapon_glow != fresh.weapon_glow),
            ("finals", self.finals != fresh.finals),
            ("broken_screen", self.broken_screen != fresh.broken_screen),
            ("shards_start", self.shards_start != fresh.shards_start),
            ("motion_blur", self.motion_blur != fresh.motion_blur),
            ("fades", self.fades != fresh.fades),
            ("flashes", self.flashes != fresh.flashes),
            ("radial_blur", self.radial_blur != fresh.radial_blur),
            ("characters_apart", self.characters_apart != fresh.characters_apart),
            ("clears_depth", self.clears_depth != fresh.clears_depth),
            ("radial_lines", self.radial_lines != fresh.radial_lines),
            ("kinds_seen", self.kinds_seen != fresh.kinds_seen),
            ("battle_ready", self.battle_ready != fresh.battle_ready),
            ("packet_reset", self.packet_reset != fresh.packet_reset),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }
}

impl Machine {
    /// The frames' region in the address space (added once).
    pub fn ensure_frames(m: &mut Space) {
        if !m.regions.iter().any(|r| r.base == FRAMES) {
            m.regions
                .push(crate::ppp::Region { base: FRAMES, bytes: vec![0; (FRAME * FRAME_DEPTH) as usize] });
        }
    }

    /// 7fe6c0: instance 1's lists ended (every entry −1), then, for bind `bind` owned by one of its objects, the
    /// binds of its id freed and its effect done (btl_on_event_done). With none named (−1), the first bind that an object at or
    /// past its own owns.
    pub fn end_lists(&mut self, m: &mut Space, bind: i32, api: &mut Option<&mut (dyn EffectApi + '_)>) {
        let inst = self.instances[1];
        if inst != 0 {
            let n = u32::from(m.u16(inst + header::COUNT) >> 3) * 8;
            for list in [header::RUN_LIST, header::DRAW_LIST, header::LIST_C, header::LIST_D] {
                let at = m.u32(inst + list);
                for k in 0..n {
                    m.set_u16(at + k * 2, 0xffff);
                }
            }
        }
        let objects = if inst != 0 { m.u32(inst + header::OBJECTS) } else { 0 };
        let bind = if bind < 0 {
            let owned = |(b, &o): (&Bind, &u32)| b.id != 0 && objects <= o;
            let Some(n) = self.binds.iter().zip(&self.bind_owners).position(owned) else { return };
            n as i32
        } else {
            bind
        };
        let Some(&owner) = self.bind_owners.get(bind as usize) else { return };
        if objects <= owner && owner <= objects.wrapping_add(0x4000_0000) && inst != 0 {
            let id = self.binds[bind as usize].id;
            self.free_binds(id);
            if let Some(a) = api.as_deref_mut() {
                a.effect_done(id);
            }
        }
    }

    /// 7e4720 (in 800670, before the effects' draws): the texture cue's uploads, oldest first, until 1 MiB is
    /// sent (the renderer loads the textures themselves).
    pub fn tex_step(&mut self) {
        let mut sent = 0u32;
        let mut n = 0;
        let count = self.tex_queue.len();
        while n < count {
            sent = sent.wrapping_add(self.tex_queue[n].1);
            n += 1;
            if sent >= 0x10_0000 {
                break;
            }
        }
        self.tex_queue.drain(..n);
    }

    /// op_oef2_tex_clut_cue_multi (7e46d0): a queued upload shares a bit with `mask`.
    pub fn tex_busy(&self, mask: u32) -> bool {
        self.tex_queue.iter().any(|&(k, _)| k & mask != 0)
    }

    /// op_func_final_set (7eb500) of an instance's hook +0x74 with a count of 1 into list `list` (32 entries).
    pub fn final_set(&mut self, list: u32, slot: u16) {
        self.final_call(list, Final::Instance(slot));
    }

    /// op_func_final_set (7eb500) with a count of 1.
    pub fn final_call(&mut self, list: u32, call: Final) {
        let l = &mut self.finals[(list >> 5) as usize & 3];
        if l.len() < 0x20 {
            l.push(call);
        } else {
            log::error!("ET: frame final list {list:#x} full (op_func_final_set gives −1)");
        }
    }

    /// 7ec470's ET part (after op_effect_run_after(1)): the finals of lists 0, 0x20, 0x40, 0x60 in order, each run
    /// once (its count of 1 used up).
    pub fn take_finals(&mut self) -> Vec<Final> {
        self.finals.iter_mut().flat_map(std::mem::take).collect()
    }

    /// A frame final's screen flash over instance 0's object.
    pub fn eternal_flash(&mut self, obj: u32, pc: u32) {
        if let Some(e) = &self.eternal {
            let f = ops::final_flash(&e.space, obj, pc, None);
            self.flashes.push((f, true));
        }
    }

    /// 7fe920: every bind of `id` freed (−1, no owner, one target of its own, flags and file cleared).
    pub fn free_binds(&mut self, id: u32) {
        if id == u32::MAX {
            return;
        }
        for (b, owner) in self.binds.iter_mut().zip(self.bind_owners.iter_mut()) {
            if b.id == id {
                *b = Bind { id: u32::MAX, count: 1, active: 1, file: 0xff, ..Bind::default() };
                *owner = 0;
            }
        }
    }

    /// DAT 012a8100[index]: the body there (a battle slot's handle in the battle).
    pub fn chr(&self, index: u8, api: &Option<&mut (dyn EffectApi + '_)>) -> u32 {
        match api {
            Some(api) if index < 0x20 && api.in_battle() => api.chr_handle(index),
            _ => self.chrs.get(usize::from(index)).copied().unwrap_or(0),
        }
    }

    /// 7feba0: the bind slot for `id`: the one serving it, else (with `add`) a free one set up from the battle
    /// (the targets — MsGetTargetRandomList for command kinds 0x88..0x8f — and the caster); 0 for id −1; −1 none.
    pub fn bind(&mut self, id: u32, file: u8, add: bool, api: Option<&mut (dyn EffectApi + '_)>) -> i32 {
        if let Some(i) = self.binds.iter().position(|b| b.id == id) {
            return i as i32;
        }
        if !add {
            return -1;
        }
        if id == u32::MAX {
            return 0;
        }
        let Some(i) = (1..0x200).find(|&i| self.binds[i].id == u32::MAX) else { return -1 };
        let status_target = |me: &Machine| -> u8 {
            let e = me.status_of_bind(id);
            match usize::try_from(e) {
                Ok(e) if e < status::ENTRIES => me.status.index(e) as u8,
                // (A battle's transition is bound to nobody.)
                _ if id >> 8 & 0xff == 10 => 0,
                _ => {
                    log::error!(
                        "ET: bind {id:#x} names no status entry: the original reads before the table"
                    );
                    0
                }
            }
        };
        let api = api.filter(|a| a.in_battle());
        let in_battle = api.is_some();
        let target = if in_battle && (id as i32) >= 0 && id & 0xf000_0000 != 0 || !in_battle {
            Some(status_target(self))
        } else {
            None
        };
        let b = &mut self.binds[i];
        *b = Bind { id, file, word_c: 0, byte_1d: 0, ..Bind::default() };
        let Some(api) = api else {
            // Outside the battle: one target, the status entry's body.
            let t = target.unwrap_or(0);
            b.count = 1;
            b.active = 1;
            b.targets[0] = t;
            b.caster = t;
            return i as i32;
        };
        if (id as i32) < 0 {
            b.count = 1;
            b.active = 1;
            b.targets[0] = 0;
            b.caster = 0;
            return i as i32;
        }
        if let Some(t) = target {
            b.count = 1;
            b.active = 1;
            b.targets[0] = t;
            b.caster = t;
            return i as i32;
        }
        let slot = id as u8;
        let kind = if (id >> 8) as u8 == 2 { api.effect_number() } else { u32::MAX };
        // MsGetTargetRandomList (no shuffle) for effect numbers 0x88..0x8f: each target as many times as its hits.
        let list =
            if kind.wrapping_sub(0x88) < 8 { api.target_random_list(slot) } else { api.target_list(slot) };
        b.count = list.len() as u8;
        for (k, &t) in list.iter().take(8).enumerate() {
            b.targets[k] = t;
        }
        // The copy runs on past the eight targets: over the caster (written after), the file slot and +0x1d.
        if let Some(&v) = list.get(12) {
            b.file = v;
        }
        if let Some(&v) = list.get(13) {
            b.byte_1d = v;
        }
        if list.len() > 16 {
            log::error!(
                "ET: bind {id:#x}: {} targets overrun the bind table's next entry (7feba0)",
                list.len()
            );
        }
        b.caster = slot;
        b.active = 1;
        i as i32
    }

    /// 7fda80 (effect API 0xb2c): instance `slot` over `work` for script `data` of `file`, `count` objects,
    /// serving `id`. Returns the header.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &mut self,
        m: &mut Space,
        slot: u16,
        data: u32,
        file: u32,
        work: u32,
        count: u16,
        id: u32,
        api: Option<&mut (dyn EffectApi + '_)>,
    ) -> u32 {
        self.instances[usize::from(slot) & 0xf] = work;
        if slot == 1 {
            self.instance_one_effect = id;
        }
        for k in 0..0x100 {
            m.set_u8(work + k, 0);
        }
        let n = u32::from(count);
        let run = work + 0x100;
        let draw = run + n * 2;
        let c = draw + n * 2;
        let d = c + n * 2;
        let objects = d + n * 2;
        for list in [run, draw, c, d] {
            for k in 0..n {
                m.set_u16(list + k * 2, 0xffff);
            }
        }
        m.set_u32(work + header::RUN_LIST, run);
        m.set_u32(work + header::DRAW_LIST, draw);
        m.set_u32(work + header::LIST_C, c);
        m.set_u32(work + header::LIST_D, d);
        m.set_u32(work + header::OBJECTS, objects);
        m.set_u16(work + 2, 0x8000);
        m.set_u16(work + header::COUNT, count);
        m.set_u16(work + 0x36, 1);
        m.set_u16(work + 0x38, 1);
        m.set_u32(work + header::SELF, work);
        m.set_u16(work + header::SLOT, slot);
        m.set_u32(work + header::DATA, data);
        let file_slot = if file == 0 {
            0xffu8
        } else {
            let at = |k: u32| work + header::FILES + k * 4;
            match (0..16).find(|&k| m.u32(at(k)) == file).or_else(|| (0..16).find(|&k| m.u32(at(k)) == 0)) {
                Some(k) => {
                    m.set_u32(at(k), file);
                    k as u8
                }
                None => 0xff,
            }
        };
        m.set_u16(run, 0);
        for k in 0..n {
            for w in 0..4 {
                m.set_u32(objects + k * 0x100 + w * 4, 0);
            }
        }
        // 801200: object 0 from the zero vector, +0xc8 grey.
        for w in 0..0x40 {
            m.set_u32(objects + w * 4, 0);
        }
        m.set_u32(objects + 0xc8, 0x8080_8080);
        m.set_u32(objects + object::THREADS, data);
        m.set_u16(objects + 0x1a, 0);
        m.set_u8(objects + object::FILE, file_slot);
        let bind = self.bind(id, file_slot, true, api);
        m.set_u16(objects + object::BIND, bind as u16);
        if let Ok(b) = usize::try_from(bind) {
            self.bind_owners[b] = objects;
            let e = self.binds[b];
            let first = if e.targets[0] == 0xff || e.count == 0 { e.caster } else { e.targets[0] };
            m.set_u8(objects + object::TARGET, first);
        }
        work
    }

    /// opu_main_host (80cc00, effect API 0xb30): instance `slot`'s objects of the run list (phase 0) or the draw
    /// list (phase 1) run their threads, then (first pass) their motion and kind.
    pub fn host(
        &mut self,
        m: &mut Space,
        slot: u16,
        phase: u8,
        mut api: Option<&mut (dyn EffectApi + '_)>,
        hooks: &mut dyn Hooks,
    ) {
        Self::ensure_frames(m);
        let inst = self.instances[usize::from(slot) & 0xf];
        if inst == 0 {
            return;
        }
        let ctx = FRAMES + self.depth * FRAME;
        self.depth += 1;
        for k in 0..FRAME {
            m.set_u8(ctx + k, 0);
        }
        for k in 0..0x100 {
            let v = m.u8(inst + k);
            m.set_u8(ctx + frame::HEADER + k, v);
        }
        for k in 0..16 {
            m.set_f32(ctx + frame::VIEW + k * 4, self.view[k as usize]);
            m.set_f32(ctx + frame::VIEW2 + k * 4, self.screen[k as usize]);
        }
        m.set_u8(ctx + frame::PHASE, phase);
        let list = m.u32(ctx + frame::HEADER + header::RUN_LIST + u32::from(phase) * 4);
        m.set_u32(ctx + frame::LIST, list);
        if api.as_deref().is_some_and(|a| a.in_battle()) {
            m.set_u8(ctx + frame::IN_BATTLE, 1);
        }
        let mut guard = 0u32;
        loop {
            guard += 1;
            if guard > 0x4000 {
                log::error!("GAP: ET host of instance {slot}: the object list does not end");
                break;
            }
            let pos = m.u16(ctx + frame::POSITION) as i16;
            let mut index = m.u16(list + (pos as i32 as u32).wrapping_mul(2)) as i16;
            if index == -1 {
                if m.u8(ctx + frame::SECOND_PASS) != 0 {
                    for k in 0..0x100 {
                        let v = m.u8(ctx + frame::HEADER + k);
                        m.set_u8(inst + k, v);
                    }
                    break;
                }
                m.set_u16(ctx + frame::POSITION, 0);
                m.set_u8(ctx + frame::SECOND_PASS, 0xff);
                index = m.u16(list) as i16;
                if index == -1 {
                    continue;
                }
            }
            let obj = (index as i32 as u32)
                .wrapping_mul(0x100)
                .wrapping_add(m.u32(ctx + frame::HEADER + header::OBJECTS));
            m.set_u16(ctx + frame::OBJECT_INDEX, index as u16);
            m.set_u32(ctx + frame::OBJECT, obj);
            let second = m.u8(ctx + frame::SECOND_PASS) != 0;
            let mut stopped = false;
            for t in 0..4u32 {
                m.set_u16(ctx + frame::THREAD, t as u16);
                if m.u8(ctx + frame::STOP) != 0 && !second {
                    stopped = true;
                    break;
                }
                let pc = m.u32(obj + t * 4);
                if pc == 0 {
                    continue;
                }
                let ran = m.u8(obj + object::RAN);
                let go = if !second {
                    ran & (1 << t) == 0
                } else if ran & (1 << t) != 0 {
                    m.set_u8(obj + object::RAN, !(1u8 << t) & ran & 0xf);
                    true
                } else {
                    false
                };
                if !go {
                    continue;
                }
                let wait = m.u8(obj + object::WAITS + t);
                if wait != 0 {
                    m.set_u8(obj + object::WAITS + t, wait.wrapping_sub(1));
                    continue;
                }
                let mut pc = pc;
                let mut steps = 0;
                loop {
                    steps += 1;
                    if steps > 0x1000 {
                        log::error!("GAP: ET thread {t} of object {index} runs on without yielding");
                        m.set_u8(ctx + frame::YIELD, 1);
                        break;
                    }
                    let word = if pc == 0 { 0 } else { m.u16(pc) };
                    m.set_u16(ctx + frame::WORD, word);
                    if self.trace {
                        eprintln!("ET {phase} obj {index} t{t} {pc:#010x}: {word:04x}");
                    }
                    let next = if word & 0x100 == 0 {
                        ops::run(self, m, ctx, pc, word as u8, &mut api, hooks)
                    } else if !hooks.own_ops() || {
                        // 80d56x: the instance table (header +0x50)'s own opcode array (+0x7c).
                        let table = m.u32(ctx + frame::HEADER + 0x50);
                        table == 0 || m.u32(table + 0x7c) == 0
                    } {
                        // 80d59a: no array: the remaster skips the call ("Virtuos: skipping overlay function ptr
                        // call") and the thread stays on the word this frame.
                        // The yield byte stays 0, so the wait below gains 0xff: 255 frames before it tries again.
                        log::trace!("ET: opcode word {word:#06x} with no instance table: skipped");
                        break;
                    } else {
                        own::run(self, m, ctx, pc, word, &mut api, hooks)
                    };
                    match next {
                        Some(n) => pc = n,
                        None => {
                            pc = 0;
                            break;
                        }
                    }
                    if m.u8(ctx + frame::YIELD) != 0 {
                        break;
                    }
                }
                let y = m.u8(ctx + frame::YIELD);
                let w = m.u8(obj + object::WAITS + t);
                m.set_u8(obj + object::WAITS + t, w.wrapping_add(y).wrapping_sub(1));
                m.set_u8(ctx + frame::YIELD, 0);
                if pc != 0 && second {
                    let r = m.u8(obj + object::RAN) | (1 << t);
                    m.set_u8(obj + object::RAN, r);
                }
                m.set_u32(obj + t * 4, pc);
            }
            if !second || stopped {
                let held = m.u32(ctx + frame::HEADER + 0xc0) != 0;
                if Self::motion(m, obj, held) {
                    let kind = m.u8(obj + object::KIND);
                    if kind != 0 && kind < 0xc {
                        ops::kind_step(self, m, ctx, obj, 0);
                    }
                }
            }
            let p = m.u16(ctx + frame::POSITION);
            m.set_u16(ctx + frame::POSITION, p.wrapping_add(1));
        }
        self.depth -= 1;
        // The bodies whose origin matrix lies in this instance read it as it now is (the original's pointer).
        if let Some(a) = api {
            for &(h, _, at) in self.orgs.iter().filter(|o| o.1 == slot) {
                let mat: crate::chr::elements::Mat = std::array::from_fn(|i| m.f32(at + 4 * i as u32));
                a.set_org(h, Some(mat));
            }
        }
    }

    /// Ch_SetOrgMatrix (82b3e0): the body's origin matrix the object's at `at` in instance `slot` (none: off), its
    /// value taken at once.
    pub fn set_org(
        &mut self,
        m: &Space,
        api: &mut Option<&mut (dyn EffectApi + '_)>,
        h: u32,
        link: Option<(u16, u32)>,
    ) {
        self.orgs.retain(|o| o.0 != h);
        let value = link.map(|(s, at)| {
            self.orgs.push((h, s, at));
            std::array::from_fn(|i| m.f32(at + 4 * i as u32))
        });
        if let Some(a) = api.as_deref_mut() {
            a.set_org(h, value);
        }
    }

    /// 805400's origin half: the body's origin matrix as it is now (read live when it lies in the instance
    /// running), none without one.
    pub fn org(
        &self,
        m: &Space,
        slot: u16,
        h: u32,
        a: &(dyn EffectApi + '_),
    ) -> Option<crate::chr::elements::Mat> {
        let &(_, s, at) = self.orgs.iter().find(|o| o.0 == h)?;
        if s == slot {
            return Some(std::array::from_fn(|i| m.f32(at + 4 * i as u32)));
        }
        a.chr_org(h)
    }

    /// The host's motion step of an object: its place takes its velocity, which takes its acceleration (unless
    /// +0xb2 bit 2, or the instance holds its objects, header +0xc0), then (unless bit 4) its scaled place; true
    /// when its kind's step follows.
    fn motion(m: &mut Space, obj: u32, held: bool) -> bool {
        let flags = m.u8(obj + object::MOTION_FLAGS);
        let mut place = [0f32; 8];
        for (k, v) in place.iter_mut().enumerate() {
            *v = m.f32(obj + object::PLACE + k as u32 * 4);
        }
        if flags & 2 == 0 && !held {
            let mut vel = [0f32; 8];
            for (k, v) in vel.iter_mut().enumerate() {
                *v = m.f32(obj + object::VELOCITY + k as u32 * 4)
                    + m.f32(obj + object::ACCELERATION + k as u32 * 4);
                m.set_f32(obj + object::VELOCITY + k as u32 * 4, *v);
            }
            for k in 0..8 {
                place[k] += vel[k];
                m.set_f32(obj + object::PLACE + k as u32 * 4, place[k]);
            }
        }
        if flags & 4 != 0 {
            return false;
        }
        for k in 0..4 {
            m.set_f32(obj + object::SCALED + k as u32 * 4, 0.0625 * place[4 + k]);
        }
        true
    }
}
