//! Foes' commands on the Ego toolkit ([`super::ego`]) whose job is one file's own. 0272 Leaping Swing and Shinryudan: the
//! attacker goes to its target in a leap, the map under it is taken into a texture and breaks as it comes down.
//! Decompile: work/decomp/magic0272.

use super::ego::{Class, Ctx, W, mat};
use super::quake::rigid_inverse;
use super::vfx::WorldToTexture;

/// A task's state, and the frames since it began or the job counted anew.
const STATE: u32 = 0x18;
const COUNT: u32 = 0x2c;
const OVER: u32 = 10000;
/// The draw situation of the characters an EgoChrDraw draws.
const APART: u8 = 0xff;
/// A part's flags, and the bit it has once it is over.
const PART_FLAGS: u32 = 0xe8;
const PART_OVER: u32 = 4;

/// 0272's objects.
mod m0272 {
    pub const TASK: u32 = 0x1033_37a0;
    pub const JOB: u32 = 0x1000_6960;
    pub const CHARACTERS: u32 = 0x1033_3220;
    pub const DRAW: u32 = 0x1033_31e0;
    pub const PLACE: u32 = 0x1033_3dc0;
    pub const ANGLES: u32 = 0x1033_4160;
    pub const SOUND: u32 = 0x1033_3e40;
    /// The leap's part: place, scale, matrix, part.
    pub const LEAP: [u32; 4] = [0x1033_3178, 0x1033_314c, 0x1033_3fcc, 0x100b_2ed0];
    /// The landing's: scale, matrix, part.
    pub const LANDING: [u32; 3] = [0x1033_3120, 0x1033_3e80, 0x100b_2dd0];
    /// What is seen of the map (after the task's own values): its place and matrix.
    pub const GROUND: u32 = 0x34;
    pub const GROUND_PLACE: u32 = 0x48;
    pub const GROUND_MAT: u32 = 0xcc;
}

/// The task and the job of a file whose start adds them in a shape the layouts' scan does not know.
pub fn task_of(magic: u32) -> Option<(u32, u32)> {
    match magic {
        272 => Some((m0272::TASK, m0272::JOB)),
        _ => None,
    }
}

/// The files' jobs; false: `job` is none of them.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (272, m0272::JOB) => job_0272(c, task, d),
        _ => return false,
    }
    true
}

/// EgoChrDraw's run (10002c40 in 0272): its characters drawn at this point of the effects; at its end they are let go.
pub fn characters_draw(c: &mut Ctx, w: &mut W) {
    let n = w.node;
    if !c.children_first(w) {
        return;
    }
    let situation = c.u8(n + 0x20);
    if let Some(m) = c.h.et.as_deref_mut() {
        m.characters_apart(true);
    }
    c.e.render.push(super::RenderCall::Situation(situation));
    if c.u8(n + 0x24) & 1 != 0 {
        let characters = c.u32(n + 0x1c);
        c.unlink(n);
        for k in 0..c.u32(characters + 0x4dc) {
            let chr = characters + 0x1c + 0x98 * k;
            c.unlink(chr);
            c.chr_end(chr);
        }
        c.unlink(characters);
    }
}

impl Ctx<'_, '_, '_> {
    /// An EgoChrs (100032c0 in 0272): a character for each of the battle's list `kind`.
    fn characters_init(&mut self, n: u32, parent: u32, kind: u32) {
        self.node_init(n, Class::Chrs, parent);
        self.set_u32(n + 0x4e0, kind);
        let list = self.h.api.as_deref().map(|a| a.battle_list(kind)).unwrap_or_default();
        // (The node has room for as many as a list ever holds.)
        self.set_u32(n + 0x4dc, list.len() as u32);
        for (k, slot) in list.into_iter().enumerate() {
            self.chr_init(n + 0x1c + 0x98 * k as u32, n, u32::from(slot), 0);
        }
    }

    /// 100023f0: a character and its weapons drawn apart from the scene.
    fn draw_apart(&mut self, chr: u32) {
        let (slot, handle) = (self.u32(chr + 0x50) as u8, self.u32(chr + 0x54));
        let Some(api) = self.h.api.as_deref_mut() else { return };
        api.set_draw_situation(handle, APART);
        for k in 0..2 {
            let weapon = api.weapon_handle(slot, k);
            if weapon != 0 {
                api.set_draw_situation(weapon, APART);
            }
        }
        api.keep_part_masks(handle, false);
        let flags = self.u16(chr + 0x90) | 0x800;
        self.set_u16(chr + 0x90, flags);
    }

    /// The attacker plays its motion `n`; that one's frames.
    fn attacker_motion(&mut self, n: u32) -> i32 {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        self.h.api.as_deref_mut().map_or(1, |a| a.effect_motion(attacker, n))
    }

    /// 0x66c: the attacker's motion is over.
    fn attacker_done(&self) -> bool {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        self.h.api.as_deref().is_none_or(|a| a.motion_check(attacker) != 0)
    }

    /// The attacker goes over to its first target in `frames`, or back (0xaf4 with no lead, no reach).
    fn attacker_goes(&mut self, kind: u8, frames: i32) {
        let f = self.eg.layout.file;
        let (attacker, target) = (self.u32(f.attacker) as u8, self.u8(f.targets));
        if let Some(api) = self.h.api.as_deref_mut() {
            api.timed_move(attacker, kind, target, 0.0, frames, 0, 0, 0.0, 1.0, 0.0, 0.0);
        }
    }

    fn attacker_ends_motion(&mut self) {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.end_motion(attacker, 0);
        }
    }

    /// Every target's hits land (0x3bc with −5).
    fn all_hits_land(&mut self) {
        let attacker = self.u32(self.eg.layout.file.attacker) as u8;
        if let Some(api) = self.h.api.as_deref_mut() {
            api.set_damage_all(attacker, -5, 0);
        }
    }

    /// Part record `record` in a matrix of `place`, `angles` and a scale of its own (`size` its w).
    fn foe_part(&mut self, [scale, matrix, part]: [u32; 3], place: u32, angles: u32, size: f32, record: u32) {
        let f = self.eg.layout.file;
        self.vec_init(scale, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size]);
        self.std_mat_init(matrix, f.roots[0], f.parts_mat, place, angles, scale);
        self.set_u8(matrix + mat::ORDER, 1);
        let group = self.eg.group;
        self.part_init(part, f.roots[1], matrix, group, f.env, record);
    }
}

/// 0272's job (10006960).
fn job_0272(c: &mut Ctx, task: u32, d: u32) {
    use m0272::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    // A state that says so goes on into the next in the same frame.
    loop {
        let state = c.u32(d + STATE);
        let next = match state {
            0 => {
                c.characters_init(CHARACTERS, root, 0x10);
                let characters = c.u32(CHARACTERS + 0x4dc);
                for k in 0..characters {
                    c.draw_apart(CHARACTERS + 0x1c + 0x98 * k);
                }
                c.node_init(DRAW, Class::ChrDraw, f.roots[1]);
                c.set_u32(DRAW + 0x1c, CHARACTERS);
                c.set_u32(DRAW + 0x20, u32::from(APART));
                c.set_u32(DRAW + 0x24, 0);
                let target = u32::from(c.u8(f.targets));
                let of = (0..characters).map(|k| CHARACTERS + 0x1c + 0x98 * k);
                let Some(chr) = of.into_iter().find(|&n| c.u32(n + 0x50) == target) else {
                    return c.gap("its first target is none of the battle's characters");
                };
                c.chr_pos2_init(PLACE, root, chr);
                c.set_u8(PLACE + 0x40, 0);
                let frame = c.u8(f.frame);
                c.run_node(PLACE, frame);
                let attacker = c.u32(f.attacker) as u8;
                c.chr_ang_init(ANGLES, root, attacker);
                c.se_init(SOUND, root, f.parts_mat, PLACE, f.oef2, 0);
                c.set_u32(d + STATE, 10);
                continue;
            }
            10 => {
                c.attacker_motion(0xb8);
                let flags = c.u32(SOUND + 0x2c) | 1;
                c.set_u32(SOUND + 0x2c, flags);
                c.set_u32(SOUND + 0x30, 0);
                11
            }
            11 if c.attacker_done() => {
                let frames = c.attacker_motion(0xb9);
                c.attacker_goes(2, frames);
                let attacker = c.u32(f.attacker) as u8;
                let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.home_place(attacker));
                let [place, rest @ ..] = LEAP;
                c.vec_init(place, Class::Vec, root, [at[0], at[1], at[2], 1.0]);
                c.foe_part(rest, place, f.parts_angles, 1.0, 1);
                12
            }
            12 if c.attacker_done() => {
                ground_seen(c, d + GROUND);
                c.set_u32(d + STATE, 0x14);
                continue;
            }
            0x14 => {
                c.attacker_motion(0xba);
                c.set_u32(d + COUNT, 0);
                0x15
            }
            0x15 if 4 < c.u32(d + COUNT) as i32 => {
                c.foe_part(LANDING, PLACE, ANGLES, 0.08, 0);
                c.all_hits_land();
                0x16
            }
            0x16 if c.attacker_done() => {
                c.set_u32(d + STATE, 0x1e);
                continue;
            }
            0x1e => {
                let frames = c.attacker_motion(0xbb);
                c.attacker_goes(1, frames);
                0x1f
            }
            0x1f if c.attacker_done() => {
                c.attacker_motion(0xbc);
                0x20
            }
            0x20 if c.attacker_done() => {
                c.attacker_ends_motion();
                c.set_u32(d + STATE, OVER);
                continue;
            }
            OVER if c.u32(LANDING[2] + PART_FLAGS) & PART_OVER != 0 => {
                let flags = c.u32(DRAW + 0x24) | 1;
                c.set_u32(DRAW + 0x24, flags);
                c.attacker_ends_motion();
                c.item_remove(task);
                state
            }
            _ => state,
        };
        c.set_u32(d + STATE, next);
        break;
    }
    let count = c.u32(d + COUNT).wrapping_add(1);
    c.set_u32(d + COUNT, count);
}

/// 100067a0: the map about the target taken into the parts' texture (0xd68, 0xd6c), as the attacker faces.
fn ground_seen(c: &mut Ctx, n: u32) {
    use m0272::*;
    const PAGE: u32 = 0x3800;
    const REACH: f32 = f32::from_bits(0x40c3_3333);
    let f = c.eg.layout.file;
    let (place, matrix) = (n + GROUND_PLACE, n + GROUND_MAT);
    let at = c.vec(PLACE + 0x1c).map(|v| v * 0.1);
    c.vec_init(place, Class::Vec, f.roots[0], [at[0], at[1], at[2], 1.0]);
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, place, ANGLES, f.parts_scale);
    let frame = c.u8(f.frame);
    c.run_node(matrix, frame);
    let seen = WorldToTexture {
        page: PAGE,
        matrix: rigid_inverse(&c.mat(matrix + mat::WORLD)),
        from: [-REACH, 0.0, -REACH, 1.0],
        to: [REACH, 0.0, REACH, 1.0],
        asked: 0,
    };
    if let Some(api) = c.h.api.as_deref_mut() {
        api.world_to_texture(seen);
    }
    c.set_u32(n + 0x18, 0);
}

#[cfg(test)]
mod tests {
    use crate::ppp::driver::Effect;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [272] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert!(super::task_of(magic).is_some());
        }
    }
}
