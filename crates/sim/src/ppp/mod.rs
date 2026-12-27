//! The particle program runtime the effects drive (the PS2 "ppp" engine), ported with the original's memory
//! layout: the effect's data and its work buffer are byte regions at the addresses the effect's driver gives
//! them, the work buffer is a block pool with the original's headers, and objects are pool blocks whose fields
//! and program slots sit at the original's offsets. Allocation order, reuse and failure therefore match.
//!
//! - [`Space`]: the effect's address space (its data section and its work buffer).
//! - [`Env`]: the environment (the pool and the group's lists) and [`Part`]: a running part (a timed list of
//!   sub-part definitions that spawn objects, each running its definition's programs).
//! - The programs are in [`programs`], by name; an effect's driver lists the ones its table holds.

pub mod actor_parts;
mod aeon_leaves;
pub mod aeon_returns;
mod aerospark;
pub mod angel_life;
mod anima_summon;
mod bahamut_summon;
pub mod balls;
pub mod battle_magic;
pub mod bit_parts;
pub mod blitz_ace;
pub mod breath;
pub mod bribe;
pub mod camera_rig;
mod camisade;
pub mod charge;
mod death_fury;
mod delta_attack;
pub mod diamond_dust;
mod double_reaper;
mod drain;
mod draws_sword;
pub mod driver;
pub mod eater_death;
pub mod echuilles;
pub mod ego;
mod ego_camera;
mod ego_events;
pub mod ego_files;
mod ego_foes;
pub mod ego_layouts;
mod ego_moves;
mod ego_threads;
mod ego_walk;
pub mod energy_ray;
pub mod et_layouts;
pub mod event_effects_bjyt;
pub mod event_effects_bsil;
pub mod event_effects_route;
mod event_parts;
pub mod event_toolkit;
mod extract;
pub mod final_aeon;
pub mod flux;
mod foe_commands;
mod foe_moves;
mod foe_spells;
pub mod foe_spray;
pub mod foe_waves;
pub mod geneaux;
mod giga_graviton;
mod heave;
pub mod heavenly_strike;
mod hellbiter;
mod hellfire;
mod holy;
pub mod ifrit_summon;
mod ixion_summon;
mod jecht_beam;
mod jecht_shot;
pub mod karma;
mod kilika;
mod kozuka;
pub mod lancet;
pub mod lunge;
mod machines;
mod magus_summon;
mod mega_death;
pub mod metamorphosis;
pub mod metamorphosis_first;
mod meteor;
pub mod meteor_strike;
pub mod mind_blast;
mod monster_moves;
mod omnis_death;
mod one_part;
pub mod overdrives;
mod own_commands;
mod pain;
pub mod particle_model;
pub mod party_skills;
mod passado;
mod photon_wings;
mod power_wave;
pub mod programs;
pub mod quake;
mod rain;
mod razzia;
pub mod rcef;
pub mod rcef_files;
pub mod rcef_layouts;
mod reaper;
pub mod reel_files;
pub mod reels;
pub mod relocate;
mod rolled_up;
pub mod scan;
pub mod sdk;
mod shell_end;
mod shiva_summon;
pub mod sigh;
pub mod sins_pull;
pub mod spare_change;
mod spiral_cut_water;
mod stone_body;
mod stone_breath;
mod summon_scene;
pub mod swallow;
pub mod textures;
pub mod thors_hammer;
pub mod throw;
pub mod thwack;
mod timeline;
mod total_annihilation;
mod triumphant_grasp;
pub mod tros_end;
pub mod ultima;
pub mod ultima_fury;
pub mod vfx;
mod voodoo;
mod wakizashi;
mod yojimbo_summon;
mod zanmato;

/// The magic whose parts show the texture video (pppRunPartStd 716c40's test of MagicFile_GetMagicId 9da3b0).
pub const TEXTURE_VIDEO_MAGIC: u32 = 0x296;
/// The sub-part count whose part shows the texture video (716c40's test of the part's +0x18).
pub const TEXTURE_VIDEO_SUB_PARTS: u32 = 0x33;

thread_local! {
    /// [ccb9cc] as the part runs set it (pppRunPartStd 716c40), for the field's texture video to take
    /// ([`take_texture_video_ask`]); the map's unload clears it (textureVideoUnload 670760).
    static TEXTURE_VIDEO_ASK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// pppRunPartStd 716c40's first test: a part of 0x33 sub-parts, or any part while magic 0x296 is loaded
/// (`magic`: the engine's magic number), sets [ccb9cc].
pub fn part_shows_texture_video(sub_parts: u32, magic: u32) -> bool {
    sub_parts == TEXTURE_VIDEO_SUB_PARTS || magic == TEXTURE_VIDEO_MAGIC
}

/// Whether a part run set [ccb9cc] since the last take (the latch is cleared).
pub fn take_texture_video_ask() -> bool {
    TEXTURE_VIDEO_ASK.with(|a| a.replace(false))
}

/// [ccb9cc] = 1.
pub fn ask_texture_video() {
    TEXTURE_VIDEO_ASK.with(|a| a.set(true));
}

/// A byte region at an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub base: u32,
    pub bytes: Vec<u8>,
}

/// The effect's address space. Reads and writes outside every region read 0 and are dropped, and are counted
/// (a port error, never a game behaviour).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Space {
    pub regions: Vec<Region>,
    pub faults: std::cell::Cell<u32>,
}

impl Space {
    fn find(&self, at: u32, n: u32) -> Option<(usize, usize)> {
        self.regions.iter().enumerate().find_map(|(i, r)| {
            let o = at.checked_sub(r.base)? as usize;
            (o + n as usize <= r.bytes.len()).then_some((i, o))
        })
    }

    /// An access outside every region: counted, the first of an effect's named in the log.
    #[cold]
    fn fault(&self, at: u32) {
        let n = self.faults.get();
        self.faults.set(n + 1);
        if n == 0 {
            log::error!(
                "GAP: an effect reads or writes {at:#x}, outside its memory (its first; more are only counted)"
            );
        }
    }

    pub fn u8(&self, at: u32) -> u8 {
        match self.find(at, 1) {
            Some((i, o)) => self.regions[i].bytes[o],
            None => {
                self.fault(at);
                0
            }
        }
    }

    pub fn u16(&self, at: u32) -> u16 {
        match self.find(at, 2) {
            Some((i, o)) => {
                let b = &self.regions[i].bytes;
                u16::from_le_bytes([b[o], b[o + 1]])
            }
            None => {
                self.fault(at);
                0
            }
        }
    }

    pub fn u32(&self, at: u32) -> u32 {
        match self.find(at, 4) {
            Some((i, o)) => {
                let b = &self.regions[i].bytes;
                u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
            }
            None => {
                self.fault(at);
                0
            }
        }
    }

    pub fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    pub fn set_u8(&mut self, at: u32, v: u8) {
        match self.find(at, 1) {
            Some((i, o)) => self.regions[i].bytes[o] = v,
            None => self.fault(at),
        }
    }

    pub fn set_u16(&mut self, at: u32, v: u16) {
        match self.find(at, 2) {
            Some((i, o)) => self.regions[i].bytes[o..o + 2].copy_from_slice(&v.to_le_bytes()),
            None => self.fault(at),
        }
    }

    pub fn set_u32(&mut self, at: u32, v: u32) {
        match self.find(at, 4) {
            Some((i, o)) => self.regions[i].bytes[o..o + 4].copy_from_slice(&v.to_le_bytes()),
            None => self.fault(at),
        }
    }

    pub fn set_f32(&mut self, at: u32, v: f32) {
        self.set_u32(at, v.to_bits())
    }
}

/// A block pool (the environment set-up and the pool's alloc and free): four words {cursor, first block, end marker, used}.
/// Blocks are {next, prev, in use, _} headers of 0x10 bytes before their space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pool {
    pub cursor: u32,
    pub first: u32,
    pub end: u32,
    pub used: u32,
}

impl Pool {
    /// A pool over `size` bytes at `work`: one free block up to the end marker.
    pub fn init(m: &mut Space, work: u32, size: u32) -> Pool {
        let end = work.wrapping_add(size).wrapping_sub(0x10);
        m.set_u32(work + 4, 0);
        m.set_u32(work, end);
        m.set_u32(work + 8, 0);
        m.set_u32(end + 4, work);
        m.set_u32(end, 0);
        m.set_u32(end + 8, 1);
        Pool { cursor: 0, first: work, end, used: 0 }
    }

    /// A block of `n` bytes (its space's address), carved from the top of the first free block that fits,
    /// searched backwards from the block after the cursor; 0 when none fits.
    pub fn alloc(&mut self, m: &mut Space, n: u32) -> u32 {
        let size = (n.wrapping_add(0xf) & !0xf).wrapping_add(0x10);
        let mut from = if self.cursor == 0 {
            self.cursor = self.first;
            m.u32(self.first)
        } else {
            m.u32(self.cursor)
        };
        loop {
            let mut b = m.u32(from + 4);
            while b != 0 {
                let next = m.u32(b);
                if m.u32(b + 8) == 0 && (size as i32) <= next.wrapping_sub(b) as i32 {
                    self.used = self.used.wrapping_add(size);
                    let nb = next.wrapping_sub(size);
                    if nb == b || nb.wrapping_sub(b) < 0x10 {
                        self.cursor = 0;
                        m.set_u32(b + 8, 1);
                        return b + 0x10;
                    }
                    self.cursor = b;
                    m.set_u32(nb + 4, b);
                    m.set_u32(nb, next);
                    m.set_u32(next + 4, nb);
                    m.set_u32(b, nb);
                    m.set_u32(nb + 8, 1);
                    return nb + 0x10;
                }
                b = m.u32(b + 4);
            }
            if self.cursor == 0 {
                return 0;
            }
            from = self.end;
            self.cursor = 0;
        }
    }

    /// Give block `p` back, merging it with free neighbours.
    pub fn free(&mut self, m: &mut Space, p: u32) {
        let mut b = p.wrapping_sub(0x10);
        m.set_u32(p.wrapping_sub(8), 0);
        self.cursor = b;
        let next = m.u32(b);
        self.used = b.wrapping_add(self.used.wrapping_sub(next));
        let prev = m.u32(p.wrapping_sub(0xc));
        if prev != 0 && m.u32(prev + 8) == 0 {
            m.set_u32(prev, next);
            m.set_u32(next + 4, prev);
            b = prev;
        }
        let n = m.u32(b);
        if m.u32(n + 8) == 0 {
            let nn = m.u32(n);
            m.set_u32(b, nn);
            m.set_u32(nn + 4, b);
        }
    }
}

/// The environment (the effect's state block): its pools and the group's three lists (header +0x14 / +0x18 /
/// +0x1c as addresses).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Env {
    pub pool: Pool,
    /// The second pool, used when the first is full (none is set up for the event effects seen).
    pub overflow_pool: Option<Pool>,
    pub lists: [u32; 3],
    /// The objects the pools could not hold.
    pub alloc_failed: bool,
    /// The engine's scratch offset (the draw stage sets it for a moment; the i16 inits add it, then clear it).
    pub scratch_offset: u32,
    /// What pppDrawMdl2 adds to its colour's bytes (0xe58, DAT cec1a0; its low byte), its model's own vertices then
    /// drawn: effect 0376 sets it around some parts' steps.
    pub model_tint: i32,
    /// The four lights the lit model draws share (their places 0230fda0 and colours 0230fd60).
    pub lights: ([[f32; 4]; 4], [[f32; 4]; 4]),
    /// The particle-simulated models (rcbgPSim's, in the engine's own memory), by the handle their program's
    /// work keeps.
    pub particle_models: std::collections::BTreeMap<u32, particle_model::ParticleModel>,
}

impl Env {
    /// The instance set-up: the group's lists, the pool over the work buffer.
    pub fn new(m: &mut Space, group: u32, group_lists: [u32; 3], work: u32, size: u32) -> Env {
        let _ = group;
        Env {
            pool: Pool::init(m, work, size),
            overflow_pool: None,
            lists: group_lists,
            alloc_failed: false,
            scratch_offset: 0,
            model_tint: 0,
            lights: ([[0.0; 4]; 4], [[0.0; 4]; 4]),
            particle_models: std::collections::BTreeMap::new(),
        }
    }

    /// The engine's allocation: the first pool, then the second; 0 (and the failure flag) when neither holds it.
    pub fn alloc(&mut self, m: &mut Space, n: u32) -> u32 {
        let p = self.pool.alloc(m, n);
        self.alloc_failed = false;
        if p != 0 {
            return p;
        }
        if let Some(p2) = &mut self.overflow_pool {
            let q = p2.alloc(m, n);
            if q != 0 {
                return q;
            }
        }
        self.alloc_failed = true;
        0
    }

    /// Free a block of whichever pool holds it (the second pool's blocks lie past the first's end).
    pub fn free(&mut self, m: &mut Space, p: u32) {
        match &mut self.overflow_pool {
            Some(p2) if p > self.pool.end => p2.free(m, p),
            _ => self.pool.free(m, p),
        }
    }
}

/// A program's part-level entry (slot, def, ref, index).
pub type GroupFn = fn(&mut Run, u32, u32, u32, u32);
/// A per-object entry (object, key, ref).
pub type ObjectFn = fn(&mut Run, u32, u32, u32);
/// A per-part entry.
pub type PartFn = fn(&mut Run, &mut Part);
/// An object set-up entry (object, ref).
pub type SetupFn = fn(&mut Run, u32, u32);

/// A program's entry points (the table's +4 .. +0x24); `None` where the table has none.
#[derive(Clone, Copy, Default)]
pub struct Program {
    pub name: &'static str,
    /// +4: run once for the slot instead of per object: (rt, slot, def, ref, index).
    pub group: Option<GroupFn>,
    /// +8 / +0xc: per object (rt, object, key, ref); +0xc is the draw stage.
    pub update: Option<ObjectFn>,
    pub second: Option<ObjectFn>,
    /// +0x14 / +0x18: per part, before / after (update flags 0x10 / 0x20).
    pub pre: Option<PartFn>,
    pub post: Option<PartFn>,
    /// +0x1c at creation, +0x20 at a restart, +0x24 at the free: (rt, object, ref).
    pub init: Option<SetupFn>,
    pub restart: Option<SetupFn>,
    pub free: Option<SetupFn>,
}

impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// The engine's vector-unit random generator: its seed word (shared by every effect and the engine's other
/// random users; 1.0's bits at boot) and its switch (on from the engine's start-up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VuRand {
    pub seed: u32,
    pub on: bool,
}

impl Default for VuRand {
    fn default() -> VuRand {
        VuRand { seed: 0x3f80_0000, on: true }
    }
}

impl VuRand {
    /// 0x3c4 (9dbb40): one draw in [0, 1): the seed flipped (its low 23 bits) and handed to the C runtime's srand, then
    /// stepped as a float in [1, 2) when the generator is on (1.0 when off), less 1.
    pub fn draw(&mut self, crt: &mut crate::field::face::CrtRand) -> f32 {
        let s = self.seed ^ 0x7f_ffff;
        self.seed = s;
        *crt = crate::field::face::CrtRand(s & 0x7f_ffff);
        let v = if self.on {
            let n = ((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1;
            self.seed = n;
            f32::from_bits(n)
        } else {
            1.0
        };
        v + -1.0
    }

    /// 0x650: one unit draw in [0, `p`).
    pub fn unit(&mut self, p: f32) -> f32 {
        let l = if self.on {
            let s = self.seed;
            f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
        } else {
            1.0
        };
        self.on = true;
        let l = f64::from(l);
        self.seed = ((l - 1.0) - 1.887_241_4).to_bits_f32();
        ((l - 1.0) * f64::from(p)) as f32
    }

    /// 0x4e8: one draw in [−`p`, `p`).
    pub fn sym(&mut self, p: f32) -> f32 {
        let l = if self.on {
            let s = self.seed;
            f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
        } else {
            1.0
        };
        self.on = true;
        let l = f64::from(l);
        self.seed = ((l + l) - 1.887_241_4).to_bits_f32();
        (((l + l) - 3.0) * f64::from(p)) as f32
    }
}

/// The address the programs' shared target vector has in an effect's space (the engine's scratch vector, for
/// keys that name no work offset). Aerugo's own place, outside every effect's data.
pub const SCRATCH_VECTOR: u32 = 0xf000_0000;

/// What the programs run against: the address space, the environment, the effect's program table (its
/// address in the effect's data, and its entries), the engine's pause switch and its random generators (the
/// vector-unit one, and the C runtime's, which each vector draw re-seeds).
#[derive(Debug)]
pub struct Run<'a> {
    pub m: &'a mut Space,
    pub env: &'a mut Env,
    pub table_va: u32,
    pub table: &'a [Program],
    pub paused: bool,
    pub vu: &'a mut VuRand,
    pub crt: &'a mut crate::field::face::CrtRand,
    /// The running part's object list head and its sub-part slots (what programs that spawn objects use), its
    /// scale (placement +0x60, four floats), its colour (four u16, 0x1000 = 1) and its draw word (+0x78).
    pub objects: u32,
    pub slots: u32,
    pub part_scale: [f32; 4],
    pub part_colour: [u16; 4],
    pub part_word: u32,
    /// The engine's two effect matrices the driver sets each frame: the view (for draw matrices) and the camera
    /// (for front-facing positions).
    pub view: crate::chr::elements::Mat,
    pub camera: crate::chr::elements::Mat,
    /// The engine's two further effect matrices the driver sets (the third mode of pppKeZCrct goes through the
    /// first, then the second).
    pub frame: crate::chr::elements::Mat,
    pub world: crate::chr::elements::Mat,
    /// The engine's screen matrix and the camera-space position the map effects' second draw-matrix kind
    /// keeps (the lens and thunder programs read them).
    pub screen: crate::chr::elements::Mat,
    pub camera_pos: [f32; 4],
    /// The index of the program reference running (with the object, the key of the remaster's render entry).
    pub ref_index: u32,
    /// The running part is draining (+0x1d; some programs stop spawning then).
    pub part_draining: bool,
    /// The remaster's map id (the sea and shape-field programs test it).
    pub map_id: u32,
    /// The remaster's slower vertex spawning in one scene (map 0xe6c, event 0xcc6, magic 0x207 loaded, one of
    /// workers 5–7 running): pppVertexAp's interval × 1.8. The host sets it.
    pub vertex_ap_slow: bool,
    /// The remaster's lifetime link for local vertex spawns (map 0x18cd or event 0x10e, with no magic loaded
    /// and the engine's link value set): a parent ending before its new child lives a frame longer. The host
    /// sets it.
    pub vertex_lc_extend: bool,
    /// The map's texture transfers.
    pub transfers: &'a [crate::field::pre_bg::TextureTransfer],
    /// The engine's current magic number (some programs leave effect 0x2a9 alone; the remaster's draw
    /// adjustments test it). `u32::MAX` when no magic file is loaded.
    pub magic: u32,
    /// The engine state the remaster's draw adjustments test (the host sets it).
    pub scene: Scene,
    /// What the running part's pppDrawHook draws (the engine's table of a file's own functions, DAT 230fd30).
    pub draw_hook: Option<DrawHook>,
    /// What the programs ask of the renderer this step, in order (the host's renderer acts on them).
    pub render: Vec<RenderCall>,
}

/// A part's own draw (its +0x108, a table of functions by the object's definition): every file that has one draws one of its
/// models there as it stands, white, with the alpha of the object's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawHook {
    /// The index of the object's definition.
    pub index: u8,
    pub model: u32,
    /// Where in the object its alpha lies (a half word, 128 to 1).
    pub alpha: u32,
}

/// The engine state the remaster's draw adjustments test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scene {
    /// The current event.
    pub event: u32,
    /// The running effect is the loaded magic file's own (set while the engine runs that file's update and
    /// draw).
    pub own_magic: bool,
    /// The index of the map effect part being run (none for every other effect), and the id of the last map
    /// effect part run (kept after).
    pub map_part: Option<u32>,
    pub map_part_id: u32,
}

/// A model draw: one object's model with its parameters, for the remaster's effect renderer, which keeps one
/// render entry per object (made on its first draw with `create`, updated on every later one).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelDraw {
    /// The object and the program reference index (its entry's key).
    pub object: u32,
    pub ref_index: u32,
    /// The image record (0x20 bytes of the group's +0x14 list) and its model (the record's +0x1c).
    pub record: u32,
    pub model: u32,
    /// The draw flags: 4 semi-transparent, 8 the model has no texture flag, 0x10 nor its second flag, 0x80,
    /// 0x100, 0x200 (key switches), 0x2000 facing the camera.
    pub flags: u32,
    /// The blend kind (0x41, 0x42, 0x44, 0x46, 0x48, 0x88) and the texture word (pppDrawMdl's key byte · 4).
    pub blend: u8,
    pub texture_word: u16,
    /// The two offsets pppDrawMdl passes (each · 0x10000); 0 for the others.
    pub offsets: (u32, u32),
    /// The object's colour times the part's, one byte each (r, g, b, a; the alpha is never 0 here).
    pub colour: [u8; 4],
    /// The object's draw matrix (+0x50).
    pub matrix: crate::chr::elements::Mat,
    /// The address of the matrix work the key names (0: none) and its 16 floats.
    pub work: u32,
    pub work_matrix: Option<crate::chr::elements::Mat>,
    /// The object's vertex and second buffers (+0x90 / +0x94; 0: the model's own).
    pub vertices: u32,
    pub second: u32,
    /// The part's draw word (+0x78).
    pub part_word: u32,
    /// The render state a new entry is made with.
    pub create: u32,
    /// The update: semi-transparent (flag 4) or solid; `finish` the extra pass pppDrawMdlSemi3 asks for.
    pub semi: bool,
    pub finish: bool,
    /// PppDrawMdl's fade parameters (the key's two words and the work's value).
    pub fade: Option<(u32, u32, f32)>,
    /// The lights of a lit draw (flag 0x40).
    pub lights: Option<Box<ModelLights>>,
}

/// The four lights of the two lit model draws: each one's place (w its strength) and colour, how much of them the model
/// takes (0x80: all), and the object's world matrix (+0x10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelLights {
    pub places: [[f32; 4]; 4],
    pub colours: [[f32; 4]; 4],
    pub taken: u8,
    pub matrix: crate::chr::elements::Mat,
}

/// A shape draw: one frame of a shape (the group's +0x18 list: frames of sprites) for one object.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeDraw {
    pub object: u32,
    pub ref_index: u32,
    /// The shape's entry in the list and the shape, and the frame drawn.
    pub entry: u32,
    pub shape: u32,
    pub frame: u32,
    /// The draw flags (0x80 always; 0x800, 0x400 from the key).
    pub flags: u16,
    /// The object's colour times the part's.
    pub colour: [u8; 4],
    /// The object's draw matrix and, when the key names one, a work matrix.
    pub matrix: crate::chr::elements::Mat,
    pub work_matrix: Option<crate::chr::elements::Mat>,
    /// The render state a new entry is made with (from the frame's blend); `None`: no new entry this frame.
    pub create: Option<u32>,
    /// Drawn through the remaster's third path (pppDrawShape) rather than the plain one (pppDrawShapeX).
    pub path3: bool,
    /// How old the thing drawn is, when it is one of a field's sprites (a younger one took its place).
    pub age: u32,
}

/// The effect a character's materials are swapped for while an effect file has it so (0xd5c = 63d810 → 6dfad0, its
/// modes 0 to 2): each material a new one of the cluster's effect with the parameters the two share, and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// The effect's id, as a model's material names its own (none: the model's own materials, with the textures below).
    pub effect: Option<&'static str>,
    /// The textures set on it by name (0xe28 = 63d8e0 → 6df950), as files.
    pub textures: Vec<(&'static str, std::sync::Arc<str>)>,
}

impl Surface {
    /// The three effects (6df3f0): 0 the character from its feet up, 1 magic 0249's, 2 magic 0297's.
    pub fn new(mode: u32) -> Option<Surface> {
        let effect = match mode {
            0 => "PS3Data/Shaders/CharacterBtmToTop.fx",
            1 => "PS3Data/Shaders/MagicFile249.fx",
            2 => "PS3Data/Shaders/MagicFile297.fx",
            _ => return None,
        };
        Some(Surface { effect: Some(effect), textures: Vec::new() })
    }
}

/// An effect's specular slot as it asks for it (0xe24 = 642e00 → 6c5b80 and the like): the body, the slot's mode,
/// its texture (the lookup's, 645450) and its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecularDraw {
    /// Drawn once every other effect is (668930 over the picture as it is then: magics 0578, 0581, 0649 and 0661 alone, which
    /// 6c56f0 gives no event of their own), not at its place among them.
    pub last: bool,
    pub body: usize,
    pub mode: u8,
    pub texture: vfx::Texture,
    pub parameters: SpecularParameters,
}

/// What a specular slot's setter puts on its body's materials: SpecularUvOffset, Specular_SpecialFloat1, Mat1,
/// Vector1 (the setter of the lit pass, 6c6c30, leaves the material's own) and Vector2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecularParameters {
    pub uv_offset: [f32; 2],
    pub float1: f32,
    pub matrix: crate::chr::elements::Mat,
    pub vector1: Option<[f32; 4]>,
    pub vector2: [f32; 4],
    /// What mode 5 sets on the body's materials besides.
    pub lit: Option<SpecularLit>,
}

/// The lights of a specular slot of mode 5 (0xe40: ffxLvMatrix, ffxLcMatrix) and the alpha its body's MaterialColour
/// has then (63b810).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecularLit {
    pub directions: crate::chr::elements::Mat,
    pub colours: crate::chr::elements::Mat,
    pub alpha: f32,
}

impl SpecularParameters {
    /// Modes 3 to 5's (6c5ec0): no offset and a first float of 1.
    pub fn still(matrix: crate::chr::elements::Mat, vector1: [f32; 4], vector2: [f32; 4]) -> Self {
        SpecularParameters {
            uv_offset: [0.0; 2],
            float1: 1.0,
            matrix,
            vector1: Some(vector1),
            vector2,
            lit: None,
        }
    }
}

/// A copy of a body's model as an effect asks for it (0xe8c = 644ca0 with flag 0, and the matrix and alpha its
/// draw callback sets for this draw: 0xd2c = 63c3e0, 0xd04 = 63b810): the body, which of the effect's things the
/// copy is, its world matrix (the model's size in it, × 1000 as 82ed50 hands a body's) and its alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyCopyDraw {
    pub body: usize,
    pub thing: u32,
    pub matrix: crate::chr::elements::Mat,
    pub alpha: f32,
    /// Only its depth is drawn (0xea8).
    pub depth_only: bool,
    /// Its rigid parts where their bones have them under that matrix (0xd28 for each part; else the whole body's
    /// matrix is every part's: 0xd2c).
    pub parts: bool,
    /// Cut (0xe8c with flag 1): only what lies on the positive side of this plane (0xe88 = 63d710; in the remaster's
    /// space, x and y the other way).
    pub cut: Option<[f32; 4]>,
}

/// What an effect draws of many small things in one entry (magic 0x246's: opus_0582_break_draw, opus_0582_dot_draw,
/// InitVFXRenderDataLine).
#[derive(Debug, Clone, PartialEq)]
pub struct SpecksDraw {
    /// Its render entry's object, and its instance.
    pub object: u32,
    pub ref_index: u32,
    pub kind: SpecksKind,
    pub blend: u8,
    pub matrix: crate::chr::elements::Mat,
    pub places: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpecksKind {
    Points,
    /// Two runs of lines, each with its own corners, colours and pairs of corners.
    Lines([LineRun; 2]),
    /// Triangles, three corners each, with their places on the texture (a page and its size; none: no texture), which write
    /// their depth.
    Pieces {
        uvs: Vec<[f32; 2]>,
        texture: Option<(u32, [u32; 2])>,
    },
}

/// Corners, their colours, and the corners of each line.
pub type LineRun = (Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u16>);

/// A texture over the whole picture at the frame's end (pppDrawFilter 756740, 756d20).
#[derive(Debug, Clone, PartialEq)]
pub struct VeilDraw {
    /// Its render entry's object.
    pub object: u32,
    pub page: u32,
    pub size: [u32; 2],
    pub blend: u8,
    pub colour: [u8; 4],
    /// Where on the texture the picture's lower left and upper right corners lie, in its widths and heights.
    pub start: [f32; 2],
    pub end: [f32; 2],
}

/// A layer over triangles in the world, each corner with its place on the texture and its strength (0xcf4 / 0xcf8 =
/// 712ec0, 712690: the sheen on Zanmato's blade).
#[derive(Debug, Clone, PartialEq)]
pub struct SheenDraw {
    /// Its render entry's object.
    pub object: u32,
    /// The page of its texture.
    pub page: u32,
    pub corners: Vec<([f32; 3], [f32; 2], f32)>,
}

/// The frame's picture over the whole screen, each point of a grid of 33 × 33 showing another place of it (0xd78 = 711750).
#[derive(Debug, Clone, PartialEq)]
pub struct RippleDraw {
    /// Its render entry's number.
    pub object: u32,
    /// Row by row, the first the lowest on the screen.
    pub points: Vec<[f32; 2]>,
    /// How light the picture is.
    pub light: f32,
}

impl RippleDraw {
    /// The entry of Yojimbo's.
    pub const YOJIMBO: u32 = 0x1ae;
}

/// The picture as it stood before the effects, a colour over it, and lines of it moved to the sides (0xd70 = 7116d0, filled by
/// 71dbd0).
#[derive(Debug, Clone, PartialEq)]
pub struct StripsDraw {
    /// Each line's left and right ends past the screen's, where it begins up the screen and how high it is.
    pub lines: Vec<[f32; 4]>,
    /// The colour over the picture; its strength is also the lines'.
    pub colour: [u8; 4],
}

impl StripsDraw {
    /// `count` lines at random, their ends up to `shift` 512ths past the screen's.
    pub fn new(
        crt: &mut crate::field::face::CrtRand,
        count: usize,
        shift: i32,
        colour: [u8; 4],
    ) -> StripsDraw {
        let lines = (0..count).map(|_| {
            let (left, right) = (crt.rand() % shift, crt.rand() % shift);
            crt.rand();
            let at = crt.rand() % 0x1a0;
            let high = crt.rand() & 0x7f;
            let past = |v: i32| v as f32 * 2.0 * 0.001_953_125 + 1.0;
            [-past(left), past(right), at as f32 * 2.0 / 416.0, high as f32 * 2.0 / 416.0]
        });
        StripsDraw { lines: lines.collect(), colour }
    }
}

/// A model drawn as its surroundings would show in it (0xcf0 = 7117c0, the remaster's fake environment): its own
/// texture, the frame as it stands and a fixed reflection over each other.
#[derive(Debug, Clone, PartialEq)]
pub struct EnvironmentDraw {
    /// The OEF2 model; its matrix (the view · its world).
    pub model: u32,
    pub matrix: crate::chr::elements::Mat,
    /// Where each corner of its triangles lies in the frame's picture.
    pub picture: std::sync::Arc<[[f32; 2]]>,
    /// The strength of its own texture and of the reflection (of 0x80 and of 0x100).
    pub own: f32,
    pub reflection: f32,
    /// How its normals are turned for the reflection.
    pub turn: crate::chr::elements::Mat,
}

/// A model drawn in three layers with what runs over it (0xd8c = a5bf50, the remaster's DrawModelScroll): its own texture,
/// one that scrolls and one that shows its surroundings.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollModelDraw {
    /// Whose it is, and its first layer's reference index (the others 1000 and 2000 on).
    pub object: u32,
    pub ref_index: u32,
    /// The OEF2 model, and the one of the same triangles whose texture points scroll.
    pub model: u32,
    pub scrolled: u32,
    /// The view · its world; how its normals are turned for the last layer.
    pub matrix: crate::chr::elements::Mat,
    pub turn: crate::chr::elements::Mat,
    /// The scrolling layer's texture and the surroundings'.
    pub textures: [vfx::Texture; 2],
    pub scroll: [f32; 2],
    /// The first layer's strength (of 0x80), the others' (of 0x200), the scrolling one's red (of 0x100).
    pub alpha: f32,
    pub strength: [f32; 2],
    pub red: f32,
}

/// A body drawn lit by an effect's point lights (ET opcode 0x89 → 642750 → graphicPS2LightingSetupEffect 6e5c90:
/// VFX draw event 3, drawn by hasDrawWithPS2Lighting 6e5a40): its meshes in the PS2Lighting pass with these eight
/// values on its materials, the body hidden from the scene's own draw (63c390 0), and its MaterialColour alpha
/// (63b810).
#[derive(Debug, Clone, PartialEq)]
pub struct Ps2LightDraw {
    pub body: usize,
    pub lv: crate::chr::elements::Mat,
    pub lc: crate::chr::elements::Mat,
    pub charlight: f32,
    pub ffx_lv: crate::chr::elements::Mat,
    pub ffx_lc: crate::chr::elements::Mat,
    pub ffx_charlight: f32,
    pub shade: [f32; 4],
    pub ambient: [f32; 4],
    pub alpha: f32,
}

/// A sprite a driver keeps and draws itself through the engine's shape entries (effect 688's rising sprites):
/// one frame of a shape, the entry keyed by the sprite's index in its pool and the shape, drawn with the
/// magic's own flag up.
#[derive(Debug, Clone, PartialEq)]
pub struct SpriteDraw {
    pub index: u32,
    pub shape: u32,
    /// The frame drawn (an index into the shape's frame list).
    pub frame: u16,
    /// The draw parameters the driver fills: its flags word (the script task sets bit 23 every frame) and the
    /// sprite's colour.
    pub param_flags: u32,
    pub colour: [u8; 4],
    /// The draw matrix (turned and scaled, at the sprite's camera-space position) and the work matrix (the
    /// same lifted on Y), when the sprite asks for one.
    pub matrix: crate::chr::elements::Mat,
    pub work_matrix: Option<crate::chr::elements::Mat>,
    /// The render state a new entry is made with: the frame's blend, | 1 with a work matrix.
    pub create: u32,
}

/// One live sprite of a shape field as the field's draw places it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSprite {
    /// The frame of the field's shape it shows.
    pub frame: u16,
    /// Its colour (the field's colour history at its age times the part's).
    pub colour: [u8; 4],
    /// Its draw matrix, and the work matrix the field's key asks for.
    pub matrix: crate::chr::elements::Mat,
    pub work_matrix: Option<crate::chr::elements::Mat>,
    /// Which of the field's sprites it is, and how old (a younger one took its place).
    pub slot: u32,
    pub age: u32,
}

/// A shape field's draw (pppDrawShapeField): every live sprite's frame of the field's shape, all in the one
/// entry of the object.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeFieldDraw {
    pub object: u32,
    pub ref_index: u32,
    pub shape: u32,
    /// The draw flags (0x800, 0x400 the depth fade, from the key).
    pub flags: u16,
    /// The render state a new entry is made with (the first frame's blend).
    pub create: u32,
    pub sprites: Vec<FieldSprite>,
}

/// A point of a drawn thread: its place and how rough (how much thinner) the ribbon is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadPoint {
    pub place: [f32; 4],
    pub roughness: f32,
}

/// A drawn thread: its points' two runs (the ring's end, then its start), and the points its colours and width
/// have stepped past (none for a thread drawn from its tip).
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadList {
    pub runs: [Vec<ThreadPoint>; 2],
    pub stepped: Option<f32>,
}

/// How an emitter's threads look: the colours of a ribbon's centre and edges and what each point adds to them,
/// its width and what each end adds to it, its inner edges' place across it, and how much a point's roughness
/// thins it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadStyle {
    pub centre: [u8; 4],
    pub edge: [u8; 4],
    pub centre_step: [i8; 4],
    pub edge_step: [i8; 4],
    pub width: f32,
    pub width_step: f32,
    pub inner: f32,
    pub thinning: f32,
}

/// A thread emitter's draw (pppKeTh): all its threads, in the one entry of the object.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadsDraw {
    pub object: u32,
    pub ref_index: u32,
    /// The render state a new entry is made with, and the threads it holds.
    pub create: u32,
    pub held: u32,
    /// The engine's screen matrix times the view; the ribbons' scale across the screen; the part's colour.
    pub clip: crate::chr::elements::Mat,
    pub scale: [f32; 2],
    pub colour: [f32; 4],
    pub style: ThreadStyle,
    pub threads: Vec<ThreadList>,
}

/// A frame-buffer distortion draw of a model (pppKeMdlDtt).
#[derive(Debug, Clone, PartialEq)]
pub struct DistortDraw {
    pub object: u32,
    pub ref_index: u32,
    pub model: u32,
    /// The colour (the part's u16 times the work's i16, · 2⁻²⁶).
    pub colour: [f32; 4],
    /// The part's scale times the work's value.
    pub scale: f32,
    /// The key's mode byte (+0x14: which frame it shows) and its second byte (+0x15: the shift is weighed by how
    /// far the surface turns from the camera).
    pub mode: u8,
    pub kind: u8,
    /// The engine's screen matrix.
    pub screen: crate::chr::elements::Mat,
    /// The work matrix (16 floats at the third work) and its address.
    pub work: u32,
    pub work_matrix: crate::chr::elements::Mat,
    /// The object's vertex buffer (+0x90; 0: the model's own).
    pub vertices: u32,
    /// For modes 4 and up, the pointer at the work's +8 and the word there: where the draw's triangles keep the texture
    /// coordinates they show (mode bit 8: they show the ones kept).
    pub pointer: Option<(u32, u32)>,
}

/// A frame-buffer distortion draw of an octagon facing the screen (pppKeShpDtt).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeDistortDraw {
    pub object: u32,
    pub ref_index: u32,
    /// Its middle (camera space), the engine's screen matrix, and how the frame behind it is moved.
    pub place: [f32; 4],
    pub screen: crate::chr::elements::Mat,
    pub shift: [f32; 4],
    /// Its size.
    pub size: [f32; 2],
    pub colour: [f32; 4],
    /// The rim keeps the middle's alpha (else it fades out).
    pub solid_rim: bool,
    /// Which frame it shows (the key's mode byte; none: as it was last set).
    pub mode: Option<u8>,
}

/// A value rounded to single and taken as its bits.
trait F32Bits {
    fn to_bits_f32(self) -> u32;
}

impl F32Bits for f64 {
    fn to_bits_f32(self) -> u32 {
        (self as f32).to_bits()
    }
}

/// A program's request to the renderer.
#[derive(Debug, Clone, PartialEq)]
pub enum RenderCall {
    /// The scene's accumulation setting (pppKeAcmCic: (0, 1)).
    Accumulation(u32, u32),
    /// The render data of instance (0, object) let go (InitVFXRenderDataShp 645280): what the renderer keeps for
    /// the sprites drawn under this object and for its entry 0.
    Release {
        object: u32,
    },
    /// op_zbuf_clear's draw: the depth cleared to this value at this point of the effects' draws.
    DepthClear(f32),
    /// Everything drawn so far, sorted or not, comes before what follows (0xe90).
    Sync,
    /// A colour over everything drawn so far (0x580, op_flash_path3).
    Flash(vfx::Flash),
    /// The frame copied at this point of the effects' draws, for their textures of it (0xec4).
    CopyFrame,
    /// The frame kept aside at this point of the effects' draws (0xe20 with 0, 2), and what is kept put where their textures of
    /// the frame are (2, 1).
    KeepFrame,
    ShowKeptFrame,
    Environment(Box<EnvironmentDraw>),
    ScrollModel(Box<ScrollModelDraw>),
    /// The drops of a rain.
    Rain(Box<rain::RainDraw>),
    Ripple(Box<RippleDraw>),
    /// The picture with lines of it moved to the sides.
    Strips(Box<StripsDraw>),
    /// The bodies of this draw situation drawn at this point of the effects' draws (6564a0: VFX draw event 0).
    Situation(u8),
    /// A body's specular slot set at this point of the effects' draws (its texture still to be found).
    Specular(Box<SpecularDraw>),
    /// A body's model drawn at this point of the effects' draws.
    BodyCopy(Box<BodyCopyDraw>),
    /// A body drawn lit by the effect's point lights at this point of the effects' draws.
    Ps2Light(Box<Ps2LightDraw>),
    Model(Box<ModelDraw>),
    Distort(Box<DistortDraw>),
    ShapeDistort(Box<ShapeDistortDraw>),
    Shape(Box<ShapeDraw>),
    Sprite(Box<SpriteDraw>),
    ShapeField(Box<ShapeFieldDraw>),
    Threads(Box<ThreadsDraw>),
    /// A broken body's pieces.
    Pieces(Box<crate::et::pieces::PiecesDraw>),
    /// A model's loose triangles (0348's).
    Triangles(Box<metamorphosis_first::TrianglesDraw>),
    /// Points, lines or triangles of an effect's own.
    Specks(Box<SpecksDraw>),
    /// A texture over the whole picture.
    Veil(Box<VeilDraw>),
    /// The sheen on a blade.
    Sheen(Box<SheenDraw>),
    /// A weapon's trail.
    Trail(Box<crate::et::trail::TrailDraw>),
    /// The wave transition's sheet.
    Wave(Box<crate::et::wave::WaveDraw>),
    /// A point light for the characters.
    PointLight(crate::field::point_lights::Request),
    /// What follows is the map effect's of this index.
    MapEffect(u32),
    /// A driver's sprite entry (keyed by the sprite's index and its shape) given back.
    SpriteRelease {
        index: u32,
        shape: u32,
    },
    /// The render entry of (object, reference index) destroyed.
    Destroy {
        object: u32,
        ref_index: u32,
    },
    /// The object starts its life again.
    Restart {
        object: u32,
    },
    /// Every texture of the model's render entry becomes the map's file of this name, if the entry is made and the map
    /// has it.
    Texture {
        object: u32,
        ref_index: u32,
        name: String,
    },
    /// The render entry of (object, reference index) made invisible this frame.
    Hide {
        object: u32,
        ref_index: u32,
    },
}

impl Run<'_> {
    /// One vector-unit draw in [0, 1) ([`VuRand::draw`]).
    pub fn vu_draw(&mut self) -> f32 {
        self.vu.draw(self.crt)
    }

    /// The step of the vector-unit seed the engine's other two draws share: the float of the seed's LFSR step
    /// (1.0 while the generator is off, which these turn on).
    fn vu_step(&mut self) -> f32 {
        let l = if self.vu.on {
            let s = self.vu.seed;
            f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
        } else {
            1.0
        };
        self.vu.on = true;
        l
    }

    /// The symmetric draw: (2l − 3) · `p` in (−p, p); the seed becomes 2l − 1.8872414.
    pub fn vu_sym(&mut self, p: f32) -> f64 {
        let l = f64::from(self.vu_step());
        self.vu.seed = ((l + l) - 1.887_241_4).to_bits_f32();
        ((l + l) - 3.0) * f64::from(p)
    }

    /// The unit draw: (l − 1) · `p` in [0, p); the seed becomes l − 1 − 1.8872414.
    pub fn vu_unit(&mut self, p: f32) -> f64 {
        let l = f64::from(self.vu_step());
        self.vu.seed = ((l - 1.0) - 1.887_241_4).to_bits_f32();
        (l - 1.0) * f64::from(p)
    }

    /// The vector-unit integer draw (two draws; the second's value · 32768, truncated).
    pub fn vu_int(&mut self) -> i32 {
        self.vu_draw();
        (f64::from(self.vu_draw()) * 32768.0).trunc() as i32
    }

    /// The program a bound reference (or list entry) at `at` points to (table entries are 0x28 bytes).
    pub fn program(&mut self, at: u32) -> Option<Program> {
        let p = self.m.u32(at).checked_sub(self.table_va)?;
        (p % 0x28 == 0).then(|| self.table.get((p / 0x28) as usize).copied()).flatten()
    }
}

/// A running part (the part state the part start fills).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Part {
    /// 0, or 0xfffff000 when its sub-part slots could not be allocated.
    pub status: u32,
    pub length: u32,
    /// The part's time, the time before the last step, and the step (0x1000 a frame).
    pub time: i32,
    pub prev: i32,
    pub step: i32,
    /// The program list (count, address of the list) and the sub-part list (count, address of the list).
    pub programs: (u32, u32),
    pub subs: (u32, u32),
    pub until_empty: bool,
    pub drained: bool,
    /// The objects of the part (its list head: an object address or 0), and its sub-part slots (16 bytes each:
    /// +0 definition, +4 object list, +8 start time, +0xc u16 count, +0xe index).
    pub objects: u32,
    pub slots: u32,
    /// The part's placement as the effect's driver sets it (+0x40 position, +0x50, +0x60 scale; four floats
    /// each).
    pub place: [f32; 12],
    /// The part's colour (four u16, 0x1000 each at the start) and its draw word (0 at the start).
    pub colour: [u16; 4],
    pub word: u32,
}

impl Part {
    /// The part start (part, step, record): the record's length, flags and lists; one slot per definition.
    pub fn start(r: &mut Run, step: i32, record: u32) -> Part {
        let m = &mut *r.m;
        let mut p = Part {
            length: m.u32(record),
            until_empty: m.u8(record + 4) != 0,
            step,
            colour: [0x1000; 4],
            ..Part::default()
        };
        let (l1, l2) = (record.wrapping_add(m.u32(record + 8)), record.wrapping_add(m.u32(record + 0xc)));
        p.programs = (m.u32(l1), l1 + 4);
        p.subs = (m.u32(l2), l2 + 4);
        if p.subs.0 != 0 {
            p.slots = r.env.alloc(m, p.subs.0 << 4);
            if p.slots == 0 {
                p.status = 0xffff_f000;
                return p;
            }
        }
        // One slot per definition of the (bound) chain from +0x10.
        let mut def = record + 0x10;
        let mut i = 0u32;
        while def != 0 && i < p.subs.0 {
            let s = p.slots + i * 0x10;
            m.set_u32(s, def);
            m.set_u32(s + 8, m.u32(def + 0x10));
            m.set_u32(s + 4, 0);
            m.set_u16(s + 0xc, 0);
            m.set_u8(s + 0xe, i as u8);
            i += 1;
            def = m.u32(def);
        }
        p
    }

    /// One step (the update with `flags`): spawns, the programs over every object, the time; true when done.
    pub fn update(&mut self, r: &mut Run, flags: u8) -> bool {
        r.objects = self.objects;
        r.slots = self.slots;
        r.part_scale = [self.place[8], self.place[9], self.place[10], self.place[11]];
        r.part_colour = self.colour;
        r.part_word = self.word;
        r.part_draining = self.drained;
        let done = self.step(r, flags);
        self.objects = r.objects;
        done
    }

    /// The map effects' step (the update with `flags`): as [`Part::update`], but a pool that runs out while the
    /// part spawns or runs its programs ends the step there and the part with it (true).
    pub fn update_map(&mut self, r: &mut Run, flags: u8) -> bool {
        r.objects = self.objects;
        r.slots = self.slots;
        r.part_scale = [self.place[8], self.place[9], self.place[10], self.place[11]];
        r.part_colour = self.colour;
        r.part_word = self.word;
        r.part_draining = self.drained;
        if flags & 0x10 != 0 {
            self.each_program(r, |pg| pg.pre);
        }
        r.env.alloc_failed = false;
        self.spawn(r);
        if !r.env.alloc_failed {
            self.run(r, true);
            if !r.env.alloc_failed {
                if flags & 0x20 != 0 {
                    self.each_program(r, |pg| pg.post);
                }
                self.objects = r.objects;
                return self.advance(r);
            }
        }
        if flags & 0x20 != 0 {
            self.each_program(r, |pg| pg.post);
        }
        self.objects = r.objects;
        true
    }

    fn step(&mut self, r: &mut Run, flags: u8) -> bool {
        if flags & 0x10 != 0 {
            self.each_program(r, |pg| pg.pre);
        }
        self.spawn(r);
        // (pppRunPartStd 716c40; the map effects' pppRunPartFp 717010 has no such test.)
        if part_shows_texture_video(self.subs.0, r.magic) {
            ask_texture_video();
        }
        self.run(r, false);
        if flags & 0x20 != 0 {
            self.each_program(r, |pg| pg.post);
        }
        self.advance(r)
    }

    /// The time step after the run (unless paused) and whether the part is done.
    fn advance(&mut self, r: &mut Run) -> bool {
        if r.paused {
            return false;
        }
        self.prev = self.time;
        self.time = self.time.wrapping_add(self.step);
        if !self.until_empty {
            return self.length as i32 <= self.time;
        }
        if self.drained {
            return r.objects == 0;
        }
        if self.time > 0x6fff_ffff {
            self.prev = 0x7000_0000 - self.step;
            self.time = 0x7000_0000;
        }
        false
    }

    fn each_program(&mut self, r: &mut Run, pick: fn(&Program) -> Option<PartFn>) {
        for i in 0..self.programs.0 {
            if let Some(f) = r.program(self.programs.1 + 4 * i).as_ref().and_then(pick) {
                f(r, self);
            }
        }
    }

    /// Each slot whose start time has come gets one object (and its start time is spent).
    fn spawn(&mut self, r: &mut Run) {
        for i in 0..self.subs.0 {
            let s = self.slots + i * 0x10;
            if self.slots != 0 && (r.m.u32(s + 8) as i32) <= self.time {
                r.m.set_u32(s + 8, 0x7fff_ffff);
                if create(r, s) == 0 {
                    return;
                }
            }
        }
    }
}

/// The object creation: a pool block for the slot's definition, linked into the slot's list and into the running
/// part's list by priority (def u16 +0x24), then each program slot set and each program's +0x1c run; 0 when
/// the pools are full.
pub fn create(r: &mut Run, slot: u32) -> u32 {
    let o = {
        let m = &mut *r.m;
        let def = m.u32(slot);
        let n = m.u32(def + 0x20).wrapping_add((m.u16(def + 0x26) as i16 as i32 as u32).wrapping_mul(4));
        let o = r.env.alloc(m, n);
        if o == 0 {
            return 0;
        }
        m.set_u32(o + 0xc, 0);
        m.set_u32(o + 0x90, 0);
        m.set_u32(o + 0x94, 0);
        m.set_u32(o + 8, slot);
        let first = m.u32(slot + 4);
        if r.objects != 0 && first != 0 {
            // After the slot's newest object.
            m.set_u32(o, m.u32(first));
            m.set_u32(first, o);
        } else {
            // Into the part list before the first object of a priority at least this one's.
            let pri = m.u16(def + 0x24) as i16;
            let mut link: Option<u32> = None;
            let mut cur = r.objects;
            let mut placed = false;
            while cur != 0 {
                let cdef = m.u32(m.u32(cur + 8));
                if pri <= m.u16(cdef + 0x24) as i16 {
                    m.set_u32(slot + 4, o);
                    match link {
                        Some(l) => m.set_u32(l, o),
                        None => r.objects = o,
                    }
                    m.set_u32(o, cur);
                    placed = true;
                    break;
                }
                link = Some(cur);
                cur = m.u32(cur);
            }
            if !placed {
                m.set_u32(slot + 4, o);
                match link {
                    Some(l) => m.set_u32(l, o),
                    None => r.objects = o,
                }
                m.set_u32(o, 0);
            }
        }
        let c = m.u16(slot + 0xc);
        m.set_u16(slot + 0xc, c.wrapping_add(1));
        o
    };
    init_slots(r, o, |pg| pg.init);
    o
}

/// Each program slot of the object set to its reference's track, then the init (or restart)
/// entry of its program.
fn init_slots(r: &mut Run, o: u32, pick: fn(&Program) -> Option<SetupFn>) {
    {
        let def = r.m.u32(r.m.u32(o + 8));
        let mut at = o.wrapping_add(r.m.u32(def + 0x20));
        let count = r.m.u16(def + 0x26) as i16;
        for k in 0..count.max(0) as u32 {
            let rf = def + 0x28 + k * 0x10;
            let track = r.m.u32(rf + 8);
            r.m.set_u32(at, track);
            at += 4;
            if let Some(f) = r.program(rf).as_ref().and_then(pick) {
                f(r, o, rf);
            }
        }
    }
}

/// The object free: each program's +0x24, the slot's count down (its list moves on when this was its head),
/// the block back to its pool. (The caller unlinks it from the part's list.)
pub fn free_object(r: &mut Run, o: u32) {
    let slot = r.m.u32(o + 8);
    let def = r.m.u32(slot);
    let refs = r.m.u16(def + 0x26) as i16;
    for k in 0..refs.max(0) as u32 {
        let rf = def + 0x28 + k * 0x10;
        if r.m.u32(rf) == 0 {
            continue;
        }
        if let Some(f) = r.program(rf).and_then(|p| p.free) {
            f(r, o, rf);
        }
        r.render.push(RenderCall::Destroy { object: o, ref_index: k });
    }
    let c = r.m.u16(slot + 0xc).wrapping_sub(1);
    r.m.set_u16(slot + 0xc, c);
    if c == 0 {
        r.m.set_u32(slot + 4, 0);
    } else if r.m.u32(slot + 4) == o {
        let n = r.m.u32(o);
        r.m.set_u32(slot + 4, n);
    }
    r.env.free(r.m, o);
}

impl Part {
    /// The part run: each slot's objects through its definition's programs (keys advanced on their time),
    /// their ages stepped; then objects past their definition's times restart or go.
    /// The part run over every slot; `abortable` (the map effects' run) stops at the first program call after
    /// which a pool has run out.
    fn run(&mut self, r: &mut Run, abortable: bool) {
        for i in 0..self.subs.0 {
            let s = self.slots + i * 0x10;
            if self.slots == 0 {
                break;
            }
            let def = r.m.u32(s);
            let count = r.m.u16(s + 0xc);
            if def == 0 || count == 0 {
                continue;
            }
            let refs = r.m.u16(def + 0x26) as i16;
            for k in 0..refs.max(0) as u32 {
                let rf = def + 0x28 + k * 0x10;
                let Some(pg) = r.program(rf) else { continue };
                r.ref_index = k;
                if let Some(g) = pg.group {
                    g(r, s, def, rf, k);
                    if abortable && r.env.alloc_failed {
                        return;
                    }
                    continue;
                }
                let skip_second = r.m.u32(def + 0xc) & 1 != 0;
                let stride = u32::from(r.m.u16(rf + 4));
                let mut o = r.m.u32(s + 4);
                for _ in 0..count {
                    let slot_at = o.wrapping_add(r.m.u32(def + 0x20)).wrapping_add(k * 4);
                    let mut key = r.m.u32(slot_at);
                    let next = key.wrapping_add(stride);
                    if r.m.u32(next) == r.m.u32(o + 0xc) {
                        r.m.set_u32(slot_at, next);
                        key = next;
                    }
                    let after = r.m.u32(o);
                    if let Some(f) = pg.update {
                        f(r, o, key, rf);
                        if abortable && r.env.alloc_failed {
                            return;
                        }
                    }
                    if !skip_second && let Some(f) = pg.second {
                        f(r, o, key, rf);
                        if abortable && r.env.alloc_failed {
                            return;
                        }
                    }
                    o = after;
                }
            }
            if !r.paused {
                let mut o = r.m.u32(s + 4);
                for _ in 0..count {
                    let age = r.m.u32(o + 0xc);
                    r.m.set_u32(o + 0xc, age.wrapping_add(0x1000));
                    o = r.m.u32(o);
                }
            }
        }
        if r.paused {
            return;
        }
        let mut ends: u32 = 0;
        let mut link: Option<u32> = None;
        let mut o = r.objects;
        while o != 0 {
            let def = r.m.u32(r.m.u32(o + 8));
            let next = r.m.u32(o);
            let age = r.m.u32(o + 0xc);
            if !self.drained && (r.m.u32(def + 0x1c) as i32) <= age as i32 {
                r.m.set_u32(o + 0xc, r.m.u32(def + 0x18));
                init_slots(r, o, |pg| pg.restart);
                r.render.push(RenderCall::Restart { object: o });
                link = Some(o);
            } else {
                let end = r.m.u32(def + 0x14);
                ends |= end;
                if age < end {
                    link = Some(o);
                } else {
                    match link {
                        Some(l) => r.m.set_u32(l, next),
                        None => r.objects = next,
                    }
                    free_object(r, o);
                }
            }
            o = next;
        }
        if self.drained && ends == 0x7000_0000 {
            let mut o = r.objects;
            while o != 0 {
                let next = r.m.u32(o);
                free_object(r, o);
                o = next;
            }
            r.objects = 0;
        }
    }

    /// Every object freed, the slots back to the pool.
    pub fn free(&mut self, r: &mut Run) {
        r.objects = self.objects;
        let mut o = r.objects;
        while o != 0 {
            let next = r.m.u32(o);
            free_object(r, o);
            o = next;
        }
        r.objects = 0;
        self.objects = 0;
        if self.slots != 0 {
            r.env.free(r.m, self.slots);
            self.slots = 0;
        }
    }
}
