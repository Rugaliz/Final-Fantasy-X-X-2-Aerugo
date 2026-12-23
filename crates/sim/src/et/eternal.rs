//! Instance 0, the "eternal" ET instance (mag_eternal): made at boot (Sg_MainInit → op_init_ffx), it runs
//! et_ffx.bin's main script and the bind effects the bodies' status table starts, every frame from the main
//! loop's op_effect_run_after (800610 in the run phase, 800670 in the draw phase), in the field and in the
//! battle. Its hooks are the engine's own (table c48d90), its particle parts bind to the engine's program
//! table (c3a508).
//!
//! Its address space keeps the original's places: the header at 0x22da070 (0x200 objects), the op heap at
//! 0x113fe10 (0x60000), the part records at 0x12ea070 (0x100 × 0x80; keys 0x12e9c70), the particle pool at
//! 0x2343520 (0x80000), the zero script at 0x12e9654; et_ffx.bin and et_tex.bin at Aerugo's own bases.

use super::{Hooks, Machine, PartMatrices, header};
use crate::ppp::{
    Env, Part, Pool, Program, Region, RenderCall, Run, SCRATCH_VECTOR, Scene, Space, VuRand, relocate,
};

pub const HEADER: u32 = 0x022d_a070;
const WORK_SIZE: u32 = 0x2_1200;
pub const HEAP: u32 = 0x0113_fe10;
const HEAP_SIZE: u32 = 0x6_0000;
pub const PARTS: u32 = 0x012e_a070;
const PART_COUNT: u32 = 0x100;
pub const POOL: u32 = 0x0234_3520;
const POOL_SIZE: u32 = 0x8_0000;
/// The script and file the instance is made with (zeros in the original's data, DAT 012e9654 / 012e9660).
const ZERO: u32 = 0x012e_9650;
pub const ET_FFX: u32 = 0x6100_0000;
pub const ET_TEX: u32 = 0x6200_0000;
/// The battle's ET file (MsEtEffectRead: CD set 0xd file 7, at most 0x50ff0 bytes; DAT 0119fe90).
pub const ET_BATTLE: u32 = 0x6300_0000;
/// The models' own ET data (one 1 MiB place each, as they are first used).
pub const CHR_FILES: u32 = 0x6800_0000;
/// Where the weapons' ET data go (by slot).
pub const WEAPON_FILES: u32 = 0x7800_0000;
/// The engine's particle program table (Aerugo's key for it, as the map effects use).
const ENGINE_TABLE: u32 = 0x6000_0000;
/// The instance's hook table (header +0x50: c48d90 in the original).
pub const HOOKS: u32 = 0x00c4_8d90;

/// Instance 0's state beside the machine's globals.
#[derive(Debug, Clone)]
pub struct Eternal {
    pub space: Space,
    pub env: Env,
    pub parts: Vec<Part>,
    /// DAT 012e9c70: the parts' keys (file slot << 16 | the object's +0x1a; 0 free).
    pub keys: Vec<u32>,
    pub table: Vec<Program>,
    pub missing: Vec<&'static str>,
    /// What its parts and objects asked the renderer for since the last draw (and what its frame finals asked),
    /// and the render entries of them.
    pub render: Vec<RenderCall>,
    pub render_finals: Vec<RenderCall>,
    pub shape_entries: crate::field::effects::ShapeEntries,
}

impl PartialEq for Eternal {
    fn eq(&self, o: &Eternal) -> bool {
        let names = |e: &Eternal| e.table.iter().map(|p| p.name).collect::<Vec<_>>();
        self.space == o.space
            && self.env == o.env
            && self.parts == o.parts
            && self.keys == o.keys
            && names(self) == names(o)
            && self.missing == o.missing
    }
}

impl Eternal {
    /// The space with et_ffx.bin and et_tex.bin loaded (op_init_ffx's reads).
    fn new(ffx: &[u8], tex: &[u8]) -> Eternal {
        let mut space = Space::default();
        space.regions.push(Region { base: ET_FFX, bytes: ffx.to_vec() });
        space.regions.push(Region { base: ET_TEX, bytes: tex.to_vec() });
        space.regions.push(Region { base: HEADER, bytes: vec![0; WORK_SIZE as usize] });
        space.regions.push(Region { base: HEAP, bytes: vec![0; HEAP_SIZE as usize] });
        space.regions.push(Region { base: PARTS, bytes: vec![0; (PART_COUNT * 0x80) as usize] });
        space.regions.push(Region { base: POOL, bytes: vec![0; POOL_SIZE as usize] });
        space.regions.push(Region { base: ZERO, bytes: vec![0; 0x20] });
        space.regions.push(Region { base: SCRATCH_VECTOR, bytes: vec![0; 16] });
        let mut missing = Vec::new();
        let table = crate::traced_tables::ENGINE_PROGRAMS
            .iter()
            .map(|&n| {
                crate::ppp::programs::by_name(n).unwrap_or_else(|| {
                    missing.push(n);
                    Program { name: n, ..Program::default() }
                })
            })
            .collect();
        Eternal {
            space,
            env: Env::default(),
            parts: vec![Part::default(); PART_COUNT as usize],
            keys: vec![0; PART_COUNT as usize],
            table,
            missing,
            render: Vec::new(),
            render_finals: Vec::new(),
            shape_entries: crate::field::effects::ShapeEntries::default(),
        }
    }
}

/// The host's pieces the instance's hooks run particle parts with.
#[derive(Debug)]
pub struct EternalHost<'a> {
    pub paused: &'a mut bool,
    pub vu: &'a mut VuRand,
    pub crt: &'a mut crate::field::face::CrtRand,
    pub view: crate::chr::elements::Mat,
    pub screen: crate::chr::elements::Mat,
    pub map_id: u32,
    pub event: u32,
}

/// Instance 0's hooks (table c48d90 from +0x40): op_part_fp_init (the group bound to the engine's programs
/// unless its lists are addresses already), op_part_init (a part started: 0x100 records), op_part_run, +0x4c
/// nothing, +0x50 every part freed, +0x54 the object's part freed (8009c0), +0x60 none (a null entry).
struct EternalHooks<'e, 'h, 'a> {
    parts: &'e mut Vec<Part>,
    keys: &'e mut Vec<u32>,
    env: &'e mut Env,
    table: &'e [Program],
    host: &'h mut EternalHost<'a>,
    render: &'e mut Vec<RenderCall>,
}

impl EternalHooks<'_, '_, '_> {
    fn lists(&mut self, m: &Space, obj: u32) {
        let group = m.u32(obj + 0xd0);
        self.env.lists = [m.u32(group + 0x14), m.u32(group + 0x18), m.u32(group + 0x1c)];
    }

    fn with_part<T>(
        &mut self,
        m: &mut Space,
        i: usize,
        mats: Option<&PartMatrices>,
        f: impl FnOnce(&mut Run, &mut Part) -> T,
    ) -> T {
        let id = crate::chr::elements::IDENTITY;
        let (world, frame, camera, view, screen) = match mats {
            Some(x) => (x.world, x.frame, x.camera, x.view, x.screen),
            None => (self.host.view, id, id, id, self.host.screen),
        };
        let mut part = std::mem::take(&mut self.parts[i]);
        let mut r = Run {
            m,
            env: self.env,
            table_va: ENGINE_TABLE,
            table: self.table,
            paused: *self.host.paused,
            vu: self.host.vu,
            crt: self.host.crt,
            objects: 0,
            slots: 0,
            part_scale: [1.0; 4],
            part_colour: [0x1000; 4],
            part_word: 0,
            view,
            camera,
            frame,
            world,
            screen,
            camera_pos: [0.0; 4],
            ref_index: 0,
            part_draining: false,
            map_id: self.host.map_id,
            vertex_ap_slow: false,
            vertex_lc_extend: false,
            transfers: &[],
            draw_hook: None,
            magic: u32::MAX,
            scene: Scene { event: self.host.event, own_magic: false, map_part: None, map_part_id: 0 },
            render: Vec::new(),
        };
        let out = f(&mut r, &mut part);
        self.render.append(&mut r.render);
        self.parts[i] = part;
        out
    }
}

impl Hooks for EternalHooks<'_, '_, '_> {
    /// c48d90 +0x7c is null.
    fn own_ops(&self) -> bool {
        false
    }
    fn release_render(&mut self, call: RenderCall) {
        self.render.push(call);
    }
    fn bind_group(&mut self, m: &mut Space, obj: u32) {
        // op_part_fp_init (800700).
        let group = m.u32(obj + 0xd0);
        if m.u8(group) == 0 {
            return;
        }
        self.lists(m, obj);
        // op_part_init_check: lists already addresses (≥ 0x100000) are bound.
        if m.u32(group + 0x14) < 0x10_0000 {
            relocate::bind(m, group, ENGINE_TABLE);
        }
    }

    fn start_part(&mut self, m: &mut Space, obj: u32) {
        // op_part_init (800770).
        self.lists(m, obj);
        let key = u32::from(m.u8(obj + super::object::FILE)) << 16 | u32::from(m.u16(obj + 0x1a));
        let i = match self.keys.iter().position(|&k| k == key) {
            Some(i) => {
                self.with_part(m, i, None, |r, p| p.free(r));
                i
            }
            None => match self.keys.iter().position(|&k| k == 0) {
                Some(i) => i,
                None => {
                    log::error!(
                        "ET instance 0: every part is in use: the original frees and overwrites past the 0x100"
                    );
                    return;
                }
            },
        };
        self.keys[i] = key;
        let rec = PARTS + i as u32 * 0x80;
        m.set_u32(obj + 0xbc, rec);
        let group = m.u32(obj + 0xd0);
        if m.u8(group) == 0 {
            log::error!(
                "VIRTUOS WARNING: Skipping particle data in yonishi mag_eternal, possibly data is corrupt.."
            );
            return;
        }
        let record = m.u32(m.u32(group + 0x10) + u32::from(m.u8(obj + 0xd4)) * 4);
        let part = self.with_part(m, i, None, |r, _| Part::start(r, 0x1000, record));
        self.parts[i] = part;
        m.set_u32(rec + 0x70, 0x1000_1000);
        m.set_u32(rec + 0x74, 0x1000_1000);
        m.set_u32(rec + 0x78, 0);
    }

    fn run_part(&mut self, m: &mut Space, obj: u32, mats: &PartMatrices) -> bool {
        // op_part_run (8008b0): the part stepped (0x30); a finished one's key freed and the part with it.
        let rec = m.u32(obj + 0xbc);
        self.lists(m, obj);
        let group = m.u32(obj + 0xd0);
        if m.u8(group) == 0 {
            log::error!(
                "VIRTUOS WARNING: Skipping RUN particle data in yonishi mag_eternal, possibly data is corrupt.."
            );
            return false;
        }
        let i = usize::from(m.u16(rec + 0x1e));
        {
            let p = &mut self.parts[i];
            for k in 0..12 {
                p.place[k] = m.f32(rec + 0x40 + k as u32 * 4);
            }
            for k in 0..4 {
                p.colour[k] = m.u16(rec + 0x70 + k as u32 * 2);
            }
            p.word = m.u32(rec + 0x78);
        }
        let done = self.with_part(m, i, Some(mats), |r, p| p.update(r, 0x30));
        if done {
            self.keys[i] = 0;
            self.with_part(m, i, None, |r, p| p.free(r));
        }
        done
    }

    fn kill_part(&mut self, m: &mut Space, obj: u32) {
        // 8009c0: a kind-3 object's part freed, its key, kind and record cleared.
        let rec = m.u32(obj + 0xbc);
        if m.u8(obj + 0xbb) != 3 || rec == 0 {
            return;
        }
        let i = usize::from(m.u16(rec + 0x1e));
        self.with_part(m, i, None, |r, p| p.free(r));
        self.keys[i] = 0;
        m.set_u8(obj + 0xbb, 0);
        m.set_u32(obj + 0xbc, 0);
    }

    fn init_env(&mut self, _: &mut Space, _: u32) {
        log::error!("ET instance 0: hook +0x60 is a null entry (the original would crash)");
    }

    fn vu(&mut self) -> &mut VuRand {
        self.host.vu
    }
}

impl Machine {
    /// op_init_ffx (7ff360) at boot: the instance over its static work (opu_unit_free_by_id: 0x200 objects, the
    /// op heap, the packets, object 0 off), its hooks and parts (op_effect_init: the pool over 0x80000), then
    /// et_ffx.bin's OEF2 set up and its main script started (7fc620 → 7fd7f0(file, 0, 0, −1)).
    pub fn eternal_boot(&mut self, ffx: &[u8], tex: &[u8]) {
        if self.eternal.is_some() {
            return;
        }
        let mut e = Box::new(Eternal::new(ffx, tex));
        let m = &mut e.space;
        Machine::ensure_frames(m);
        // 7ff960's start values.
        self.overlay_mode = self.overlay_mode & 0xcbff | 0x800;
        self.shadow_switch = true;
        // opu_unit_free_by_id.
        let head = self.create(m, 0, ZERO + 4, ZERO + 0x10, HEADER, 0x200, u32::MAX, None);
        let heap_end = super::ops::op_heap(m, HEAP, HEAP_SIZE);
        m.set_u32(head + 0xa8, heap_end);
        m.set_u32(head + 0x58, 0);
        m.set_u32(head + 0x28, 0x1f0_0000);
        m.set_u32(head + 0x2c, 0x1f0_0000);
        super::ops::prog_off(m, &mut super::NoHooks::default(), head, 0);
        let run = m.u32(head + header::RUN_LIST);
        m.set_u32(run, 0);
        m.set_u16(head + 0x38, 0);
        // op_effect_init.
        m.set_u32(head + header::TABLE, HOOKS);
        for i in 0..PART_COUNT {
            m.set_u16(PARTS + i * 0x80 + 0x1e, i as u16);
        }
        e.env.pool = Pool::init(&mut e.space, POOL, POOL_SIZE);
        // 7fc620 on et_ffx.bin.
        relocate::oef2_set(&mut e.space, ET_FFX);
        self.ffx = ET_FFX;
        self.eternal = Some(e);
        self.unit_from_file(ET_FFX, 0, 0, u32::MAX, None);
        log::trace!("ET: et_tex.bin is loaded at {ET_TEX:#x} (its textures are the renderer's)");
    }

    /// MsEtEffectRead (79e6a0, at boot after op_init_ffx) → op_et_battle_init (7fb250): the battle's ET file
    /// into instance 0's space, its OEF2 set up and its main script started (7fd7f0(file, 0, 0, −1)).
    pub fn eternal_battle_file(&mut self, data: &[u8]) {
        if data.len() > 0x5_0ff0 {
            log::error!("ET: the battle's ET file is over 0x50ff0 bytes (MsBattleError)");
        }
        let Some(e) = self.eternal.as_mut() else { return };
        if e.space.regions.iter().any(|r| r.base == ET_BATTLE) {
            return;
        }
        let mut bytes = data.to_vec();
        bytes.resize(0x5_0ff0.max(data.len()), 0);
        e.space.regions.push(Region { base: ET_BATTLE, bytes });
        relocate::oef2_set(&mut e.space, ET_BATTLE);
        self.battle_file = ET_BATTLE;
        self.unit_from_file(ET_BATTLE, 0, 0, u32::MAX, None);
    }

    /// 7fd7f0: an object of instance 0 from kind-1 entry `n` of `file`'s OEF2 (thread 0 at its `thread`th
    /// offset), the file in the instance's file slots, bound to `id`, on the bind's first target (or caster),
    /// +0xb3 0x7f for the status ids; its +0x1a the header's counter (id −1) or the first free of thread·0x100 +
    /// 0x10 + 0x10·k. Returns slot << 16 | +0x1a, −1 none. (Instance 0's space is lent out while it runs: then the
    /// space at hand is given.)
    pub fn unit_from_file(
        &mut self,
        file: u32,
        n: u32,
        thread: u32,
        id: u32,
        api: Option<&mut (dyn crate::ppp::sdk::EffectApi + '_)>,
    ) -> i32 {
        let Some(mut e) = self.eternal.take() else {
            log::error!(
                "ET: an instance-0 object while instance 0 is not at hand (before op_init_ffx, or running)"
            );
            return -1;
        };
        let out = self.unit_from_file_in(&mut e.space, file, n, thread, id, api);
        self.eternal = Some(e);
        out
    }

    /// [`Machine::unit_from_file`] on instance 0's space `m`.
    pub fn unit_from_file_in(
        &mut self,
        m: &mut Space,
        file: u32,
        n: u32,
        thread: u32,
        id: u32,
        api: Option<&mut (dyn crate::ppp::sdk::EffectApi + '_)>,
    ) -> i32 {
        if file == 0 {
            return -1;
        }
        let head = HEADER;
        let at = |k: u32| head + header::FILES + k * 4;
        let Some(slot) =
            (0..16).find(|&k| m.u32(at(k)) == file).or_else(|| (0..16).find(|&k| m.u32(at(k)) == 0))
        else {
            return -1;
        };
        m.set_u32(at(slot), file);
        let index = super::ops::new_object(m, head, 0);
        let obj = (index as i32 as u32).wrapping_mul(0x100).wrapping_add(m.u32(head + header::OBJECTS));
        super::ops::clear_object(m, obj);
        self.last_unit = obj;
        m.set_u8(obj + super::object::FILE, slot as u8);
        let entry = super::ops::oef2_get(m, file, 1, n);
        let t = entry + thread * 4;
        m.set_u32(obj + super::object::THREADS, t.wrapping_add(m.u32(t)));
        let b = self.bind(id, slot as u8, true, api);
        m.set_u16(obj + super::object::BIND, b as u16);
        if let Ok(bi) = usize::try_from(b) {
            self.bind_owners[bi] = obj;
            let bind = self.binds[bi];
            if id & 0x7000_0000 != 0 || id & 0xff00 == 0x300 {
                m.set_u8(obj + 0xb3, 0x7f);
            }
            let first = if bind.targets[0] == 0xff { bind.caster } else { bind.targets[0] };
            m.set_u8(obj + super::object::TARGET, first);
        }
        if (id as i32) < 0 {
            // 800df0: the header's counter up (past −0x11 back to −0x8000).
            let c = (m.u16(head + 2) as i16).wrapping_add(1);
            let c = if c > -0x11 { i16::MIN } else { c };
            m.set_u16(head + 2, c as u16);
            m.set_u16(obj + 0x1a, c as u16);
            return (slot << 16 | u32::from(c as u16)) as i32;
        }
        let mut v = (thread * 0x100 + 0x10) as u16;
        let objects = m.u32(head + header::OBJECTS);
        let taken = |m: &Space, list: u32, v: u16| -> bool {
            let l = m.u32(head + list);
            (0..0x200u32).map(|k| m.u16(l + k * 2) as i16).take_while(|&i| i >= 0).any(|i| {
                let o = i as u32 * 0x100 + objects;
                m.u16(o + 0x1a) == v && u32::from(m.u8(o + super::object::FILE)) == slot
            })
        };
        while taken(m, header::RUN_LIST, v) || taken(m, header::DRAW_LIST, v) {
            v = v.wrapping_add(0x10);
        }
        m.set_u16(obj + 0x1a, v);
        (slot << 16 | u32::from(v)) as i32
    }

    /// op_et_astatus_effect_off (7fde30): the binds of `id` freed and instance 0's objects on that bind (the
    /// first bind of the id) taken out of the run, draw and third lists.
    pub fn astatus_off(&mut self, id: u32) {
        let Some(mut e) = self.eternal.take() else {
            log::error!("ET: op_et_astatus_effect_off while instance 0 is not at hand");
            return;
        };
        let Eternal { space, parts, keys, env, table, render, .. } = &mut *e;
        let mut paused = false;
        let mut vu = VuRand::default();
        let mut crt = crate::field::face::CrtRand::default();
        let mut host = EternalHost {
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            view: self.view,
            screen: self.screen,
            map_id: 0,
            event: 0,
        };
        let mut hooks = EternalHooks { parts, keys, env, table, host: &mut host, render };
        self.astatus_off_in(space, &mut hooks, id);
        self.eternal = Some(e);
    }

    /// [`Machine::astatus_off`] on instance 0's space `m` with its hooks.
    pub fn astatus_off_in(&mut self, m: &mut Space, hooks: &mut dyn Hooks, id: u32) {
        let Some(b) = self.bind_index(id) else { return };
        self.free_binds(id);
        let objects = m.u32(HEADER + header::OBJECTS);
        for list in [header::RUN_LIST, header::DRAW_LIST, header::LIST_C] {
            let mut k = 0u32;
            loop {
                let l = m.u32(HEADER + list);
                let i = m.u16(l + k * 2) as i16;
                if i < 0 {
                    break;
                }
                let o = i as u32 * 0x100 + objects;
                if usize::from(m.u16(o + super::object::BIND)) == b {
                    super::ops::prog_off(m, hooks, HEADER, i as u16);
                    super::ops::draw_off(m, HEADER, i as u16);
                    // (yonExtMapDeleteId 807830 after them: an empty function in the remaster.)
                    continue;
                }
                k += 1;
            }
        }
    }

    /// The place of an OEF2 among instance 0's files.
    pub fn file_slot(&self, file: u32) -> Option<u32> {
        let e = self.eternal.as_ref()?;
        (0..16).find(|k| e.space.u32(HEADER + header::FILES + k * 4) == file)
    }

    /// opu_unit_free_by_oef2 on instance 0: the binds of `file`, its place among the files and its objects.
    pub fn unit_free(&mut self, file: u32) {
        let Some(slot) = self.file_slot(file) else { return };
        let ids: Vec<u32> = self.binds.iter().filter(|b| u32::from(b.file) == slot).map(|b| b.id).collect();
        for id in ids {
            self.free_binds(id);
        }
        let Some(mut e) = self.eternal.take() else { return };
        let Eternal { space: m, parts, keys, env, table, render, .. } = &mut *e;
        let mut paused = false;
        let mut vu = VuRand::default();
        let mut crt = crate::field::face::CrtRand::default();
        let mut host = EternalHost {
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            view: self.view,
            screen: self.screen,
            map_id: 0,
            event: 0,
        };
        let mut hooks = EternalHooks { parts, keys, env, table, host: &mut host, render };
        for k in 0..16 {
            if m.u32(HEADER + header::FILES + k * 4) == file {
                m.set_u32(HEADER + header::FILES + k * 4, 0);
            }
        }
        let objects = m.u32(HEADER + header::OBJECTS);
        for list in [header::RUN_LIST, header::DRAW_LIST, header::LIST_C] {
            let mut k = 0u32;
            loop {
                let i = m.u16(m.u32(HEADER + list) + k * 2) as i16;
                if i < 0 {
                    break;
                }
                let o = i as u32 * 0x100 + objects;
                if u32::from(m.u8(o + super::object::FILE)) == slot {
                    super::ops::prog_off(m, &mut hooks, HEADER, i as u16);
                    super::ops::draw_off(m, HEADER, i as u16);
                    continue;
                }
                k += 1;
            }
        }
        self.eternal = Some(e);
    }

    /// Instance 0's frame final (hook +0x74, 800a30): its third list (opu_main_host(0, 2)).
    pub fn eternal_final(
        &mut self,
        host: &mut EternalHost,
        api: Option<&mut (dyn crate::ppp::sdk::EffectApi + '_)>,
    ) {
        let Some(mut e) = self.eternal.take() else { return };
        {
            let Eternal { space, parts, keys, env, table, render_finals, .. } = &mut *e;
            let mut hooks = EternalHooks { parts, keys, env, table, host, render: render_finals };
            self.inside_eternal = true;
            self.host(space, 0, 2, api, &mut hooks);
            self.inside_eternal = false;
        }
        self.eternal = Some(e);
    }

    /// A frame final of instance 0's battle transition.
    pub fn eternal_broken_screen(&mut self, work: u32, pc: u32, face: super::broken_screen::Face) {
        let Some(mut e) = self.eternal.take() else { return };
        self.inside_eternal = true;
        self.broken_screen_final(&mut e.space, work, pc, face);
        self.inside_eternal = false;
        self.eternal = Some(e);
    }

    /// op_effect_run_after's instance-0 step: the run phase (800610: opu_main_host(0, 0)) or the draw phase
    /// (800670: the texture cue's uploads, the sound cue (800170), the view and screen matrices, opu_main_host(0,
    /// 1), opp_main(0)).
    pub fn eternal_frame(
        &mut self,
        draw: bool,
        host: &mut EternalHost,
        mut api: Option<&mut (dyn crate::ppp::sdk::EffectApi + '_)>,
    ) {
        let Some(mut e) = self.eternal.take() else { return };
        if !draw {
            self.fades.clear();
        }
        if draw {
            // The frame drawn last let the broken screen go, unless it is kept.
            self.broken_screen.active &= self.broken_screen.keep_frame;
            self.tex_step();
            // (800170, the sound cue's take: the effects' sound projects load when cued (7ffeb0, the engines'
            // sounds_cue) and a cued stream's sequence is taken at its cue (sound_stream). 7e4e80, the overlay
            // pages' texture reloads: the renderer reads an effect's textures when it draws them.)
            self.view = host.view;
            self.screen = host.screen;
        }
        {
            let Eternal { space, parts, keys, env, table, render, .. } = &mut *e;
            let packets = space.u32(HEADER + 0x58);
            if packets != 0 {
                space.set_u32(HEADER + 0x54, packets);
            }
            let mut hooks = EternalHooks { parts, keys, env, table, host, render };
            self.inside_eternal = true;
            self.host(space, 0, u8::from(draw), api.as_deref_mut(), &mut hooks);
            if draw {
                self.draw_main(space, 0, api, host.vu, render);
            }
            self.inside_eternal = false;
        }
        self.eternal = Some(e);
    }
}
