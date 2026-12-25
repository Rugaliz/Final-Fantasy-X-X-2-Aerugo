//! An aeon dismissed, on the Ego toolkit ([`super::aeon_returns`] has the others): Anima (0310) goes down into the light
//! over thirty frames; Ixion (0159) gallops off along his facing, light bursting from him, and is gone. Decompiles:
//! work/magic/ego/own_310.c, own_159.c.

use super::battle_magic::element_point;
use super::ego::{Class, Ctx, mat, node};
use super::ego_walk::{HANDLE, part_over};

/// Any task's: its state, the frames in all, the frames since the state began.
const STATE: u32 = 0x18;
const FRAMES: u32 = 0x28;
const SINCE: u32 = 0x2c;
const OVER: u32 = 10000;
/// A character's: how its motion is ended with it; its flags.
const ENDS: u32 = 0x6c;

/// 0310: its task; the aeon, its middle, the light's size, matrix, part and sound.
pub mod anima {
    pub const TASK: u32 = 0x102b_93c0;
    pub const JOB: u32 = 0x1000_6570;
    pub(super) const AEON: u32 = 0x102b_9540;
    pub(super) const PLACE: u32 = 0x102b_9200;
    pub(super) const SIZE: u32 = 0x102b_922c;
    pub(super) const MATRIX: u32 = 0x102b_97c0;
    pub(super) const PART: u32 = 0x1003_8db0;
    pub(super) const SOUND: u32 = 0x102b_9780;
    /// The light's size (0.099) and the frames he fades over.
    pub(super) const LIGHT: u32 = 0x3dca_c084;
    pub(super) const FADES: i32 = 0x1e;
}

/// 0159: its task; the aeon; the matrix where he stands (place, angles) and the one on it that he runs in (way, size);
/// the burst's place, size, matrix, part and sound.
pub mod ixion {
    pub const TASK: u32 = 0x102c_c340;
    pub const JOB: u32 = 0x1000_6750;
    pub(super) const AEON: u32 = 0x102c_c4c0;
    pub(super) const STANDS: u32 = 0x102c_c230;
    pub(super) const ANGLES: u32 = 0x102c_c260;
    pub(super) const GROUND: u32 = 0x102c_c88c;
    pub(super) const WAY: u32 = 0x102c_c1d8;
    pub(super) const SIZE: u32 = 0x102c_c204;
    pub(super) const RUNS: u32 = 0x102c_c9d8;
    pub(super) const PLACE: u32 = 0x102c_c180;
    pub(super) const LIGHT: u32 = 0x102c_c1ac;
    pub(super) const MATRIX: u32 = 0x102c_c740;
    pub(super) const PART: u32 = 0x1004_bf30;
    pub(super) const SOUND: u32 = 0x102c_c700;
    /// The motion he goes in, the frames before the light and from it to his fade, the fade's, how far he goes a frame.
    pub(super) const MOTION: u32 = 0x98;
    pub(super) const TO_LIGHT: i32 = 14;
    pub(super) const TO_FADE: i32 = 4;
    pub(super) const FADES: i32 = 8;
    pub(super) const PACE: f32 = 5.0;
}

/// The two files' jobs; false: `job` is neither.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match (c.eg.layout.magic, job) {
        (310, anima::JOB) => anima_leaves(c, task, d),
        (159, ixion::JOB) => ixion_leaves(c, task, d),
        _ => return false,
    }
    true
}

fn counted(c: &mut Ctx, d: u32) {
    for at in [FRAMES, SINCE] {
        let n = c.u32(d + at).wrapping_add(1);
        c.set_u32(d + at, n);
    }
}

/// The aeon's middle (0x3b4, element 0), `up` over it.
fn middle(c: &mut Ctx, aeon: u32, up: f32) -> [f32; 4] {
    let handle = c.u32(aeon + HANDLE);
    let at = c.h.api.as_deref().and_then(|a| element_point(a, handle, 0, [0.0, 0.0, 0.0, 1.0]));
    let Some([x, y, z, w]) = at else {
        c.gap("0x3b4: the aeon's body has no matrices yet");
        return [0.0, 0.0, 0.0, 1.0];
    };
    [x, y - up, z, w]
}

/// The file's part and its sound in a matrix of the light's place and size.
fn light(c: &mut Ctx, place: u32, size: u32, matrix: u32, part: u32, sound: u32) {
    let f = c.eg.layout.file;
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, place, f.parts_angles, size);
    c.set_u8(matrix + mat::ORDER, 1);
    c.part_in(part, matrix, 0);
    c.se_init(sound, f.roots[0], matrix, f.parts_place, f.oef2, 0);
    c.sound_starts(sound);
}

/// The aeon let go, its motion ended the summoned's way (2), and the task over.
fn gone(c: &mut Ctx, aeon: u32, task: u32, hidden: bool) {
    let handle = c.u32(aeon + HANDLE);
    if let Some(m) = c.h.et.as_deref_mut() {
        m.bind_effects_off_of(handle, None);
    }
    c.set_u32(aeon + ENDS, 2);
    if hidden {
        let slot = c.u32(c.eg.layout.file.attacker) as u8;
        if let Some(api) = c.h.api.as_deref_mut() {
            api.set_visible(slot, 2, 0);
        }
    }
    c.unlink(aeon);
    c.chr_end(aeon);
    c.item_remove(task);
}

/// 0310's job (10006570).
fn anima_leaves(c: &mut Ctx, task: u32, d: u32) {
    use anima::*;
    let root = c.eg.layout.file.roots[0];
    match c.u32(d + STATE) {
        0 | 10 => {
            let slot = c.u32(c.eg.layout.file.attacker);
            c.chr_init(AEON, root, slot, 0);
            let at = middle(c, AEON, 0.0);
            c.vec_init(PLACE, Class::Vec, root, at);
            c.vec_init(SIZE, Class::Vec, root, [1.0, 1.0, 1.0, f32::from_bits(LIGHT)]);
            light(c, PLACE, SIZE, MATRIX, PART, SOUND);
            c.chr_fade(AEON, 0.0, FADES);
            c.set_u32(d + SINCE, 0);
            c.set_u32(d + STATE, OVER);
        }
        OVER if part_over(c, PART) => gone(c, AEON, task, false),
        _ => {}
    }
    counted(c, d);
}

/// 0159's job (10006750).
fn ixion_leaves(c: &mut Ctx, task: u32, d: u32) {
    use ixion::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let state = c.u32(d + STATE);
    let since = c.u32(d + SINCE) as i32;
    match state {
        0 | 10 => {
            ixion_starts(c);
            c.set_u32(d + STATE, 11);
            c.set_u32(d + SINCE, 0);
        }
        11 if TO_LIGHT < since => {
            let at = middle(c, AEON, 0.2);
            c.vec_init(PLACE, Class::Vec, root, at);
            c.vec_init(LIGHT, Class::Vec, root, [1.0; 4]);
            light(c, PLACE, LIGHT, MATRIX, PART, SOUND);
            c.set_u32(d + STATE, 12);
            c.set_u32(d + SINCE, 0);
        }
        12 | 13 => {
            if state == 12 && TO_FADE < since {
                c.chr_fade(AEON, 0.0, FADES);
                c.set_u32(d + STATE, 13);
            }
            let far = c.f32(WAY + node::VALUE + 8) + PACE;
            c.set_f32(WAY + node::VALUE + 8, far);
            let slot = c.u32(f.attacker) as u8;
            if c.h.api.as_deref().is_none_or(|a| a.motion_check(slot) != 0) {
                c.set_u32(d + STATE, OVER);
            }
        }
        OVER => gone(c, AEON, task, true),
        _ => {}
    }
    counted(c, d);
}

/// Its start: Ixion on the ground where he stands, held by a matrix of the file's that will run along his facing.
fn ixion_starts(c: &mut Ctx) {
    use ixion::*;
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let slot = c.u32(f.attacker);
    c.chr_init(AEON, root, slot, 0);
    let handle = c.u32(AEON + HANDLE);
    let (at, ground, size) = c.h.api.as_deref().map_or(([0.0; 3], 0.0, 1.0), |a| {
        (a.chr_position(handle), a.chr_ground(handle), a.data_scale(handle))
    });
    c.vec_init(STANDS, Class::Vec, root, [at[0], ground, at[2], 1.0]);
    c.node_init(ANGLES, Class::IVec, root);
    c.facing_angles(AEON, ANGLES + node::VALUE);
    c.std_mat_init(GROUND, root, f.parts_mat, STANDS, ANGLES, f.parts_scale);
    let frame = c.u8(f.frame);
    c.run_node(GROUND, frame);
    c.vec_init(WAY, Class::Vec, root, [0.0, 0.0, 0.0, 1.0]);
    c.vec_init(SIZE, Class::Vec, root, [1.0, 1.0, 1.0, size * 0.001]);
    c.std_mat_init(RUNS, root, GROUND, WAY, f.parts_angles, SIZE);
    c.chr_hold_by(AEON, RUNS);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.effect_motion(slot as u8, MOTION);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [310, 159] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
        }
    }
}
