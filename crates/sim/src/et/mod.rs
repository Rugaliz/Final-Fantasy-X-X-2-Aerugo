//! The engine's effect-script machine (opu, Yonishi's ET): instances over a work buffer, each a header and a
//! table of 0x100-byte objects run from index lists; every object has four script threads of 16-bit opcode
//! words (re/spec/et.md).
//!
//! The machine works on the effect's address space ([`Space`]): the scripts lie in the effect file's data, the
//! instances in the work buffers the drivers hand it, and the host's context frames (0x400 bytes each, the
//! engine's scratch stack) in a region of their own, so the handlers read the same offsets the original does.

mod ops;

use crate::ppp::Space;
use crate::ppp::sdk::EffectApi;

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
    fn default() -> Self {
        Bind { id: u32::MAX, count: 0, active: 0, word_c: 0, targets: [0; 8], caster: 0, file: 0, byte_1d: 0 }
    }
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
    /// The current command's kind (DAT 112c8e8, read by 787bf0 for battle ids).
    pub command_kind: u32,
}

impl Default for Machine {
    fn default() -> Self {
        let mut binds = vec![Bind::default(); 256];
        binds[0].id = u32::MAX;
        Machine {
            instances: [0; 16],
            binds,
            bind_owners: vec![0; 256],
            depth: 0,
            debug: false,
            command_kind: 0,
        }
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
        let Some(i) = (1..256).find(|&i| self.binds[i].id == u32::MAX) else { return -1 };
        let b = &mut self.binds[i];
        *b = Bind { id, file, ..Bind::default() };
        let Some(api) = api else {
            log::error!("GAP: ET bind {id:#x} outside the battle (MsBattleGetStatus 0) is not ported");
            return i as i32;
        };
        if (id as i32) < 0 {
            b.count = 1;
            b.active = 1;
            b.targets[0] = 0;
            b.caster = 0;
            return i as i32;
        }
        if id & 0xf000_0000 != 0 {
            log::error!("GAP: ET bind {id:#x} of a body effect (DAT 012a22cc) is not ported");
            b.count = 1;
            b.active = 1;
            return i as i32;
        }
        let slot = id as u8;
        let kind = if (id >> 8) as u8 == 2 { self.command_kind } else { u32::MAX };
        if kind.wrapping_sub(0x88) < 8 {
            log::error!("GAP: ET bind {id:#x}: the random target list (MsGetTargetRandomList) is not ported");
        }
        let list = api.target_list(slot);
        b.count = list.len() as u8;
        for (k, &t) in list.iter().take(8).enumerate() {
            b.targets[k] = t;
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
    pub fn host(&mut self, m: &mut Space, slot: u16, phase: u8, mut api: Option<&mut (dyn EffectApi + '_)>) {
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
        log::trace!("ET: the view matrices (DAT 113fcd0 / 113fd10) of the context are not filled");
        m.set_u8(ctx + frame::PHASE, phase);
        let list = m.u32(ctx + frame::HEADER + header::RUN_LIST + u32::from(phase) * 4);
        m.set_u32(ctx + frame::LIST, list);
        if api.is_some() {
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
                    let next = if word & 0x100 == 0 {
                        ops::run(self, m, ctx, pc, word as u8, &mut api)
                    } else {
                        log::error!(
                            "GAP: ET opcode {:#x} of the instance's own table (header +0x50 → +0x7c) is not ported",
                            word & 0xff
                        );
                        None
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
                Self::motion(m, obj, held);
            }
            let p = m.u16(ctx + frame::POSITION);
            m.set_u16(ctx + frame::POSITION, p.wrapping_add(1));
        }
        self.depth -= 1;
    }

    /// The host's motion step of an object: its place takes its velocity, which takes its acceleration (unless
    /// +0xb2 bit 2, or the instance holds its objects, header +0xc0), its scaled place (unless bit 4) and its
    /// kind's step.
    fn motion(m: &mut Space, obj: u32, held: bool) {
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
        if flags & 4 == 0 {
            for k in 0..4 {
                m.set_f32(obj + object::SCALED + k as u32 * 4, 0.0625 * place[4 + k]);
            }
            let kind = m.u8(obj + object::KIND);
            if kind != 0 && kind < 0xc {
                log::error!("GAP: ET object kind {kind} (table c492c8) is not ported");
            }
        }
    }
}
