//! The overlay files' own opcodes (the words with bit 0x100: the overlay table's +0x7c array). Every file's array has
//! the same twelve entries, each a jump into the engine: 2 the breaking model (0xb64), 3 opu2_part (0xb6c), 4 0xb70,
//! 5 0xb84, 6 opu2_0119 (0xb78), 7 a body's specular slot (0xb80, opp_dbg_draw_line), 8 0xb88, 9 0xb8c, 10 opu2_0154
//! (0xb7c), 11 0xb90.

use super::{Hooks, Machine, frame, object, ops};
use crate::ppp::sdk::EffectApi;
use crate::ppp::vfx::Texture;
use crate::ppp::{RenderCall, Space, SpecularDraw, SpecularParameters};

/// The next pc (none: an opcode not ported, reported).
pub fn run(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) -> Option<u32> {
    match word as u8 {
        7 => specular_slot(machine, m, ctx, pc, word, api, hooks),
        0xb => break_0582(pc, word, api),
        k => {
            log::error!(
                "GAP: ET opcode {k:#x} of the instance's own table (header +0x50 → +0x7c) is not ported"
            );
            None
        }
    }
}

/// opu2_0582 (a70910): the last foe's body broken into pieces: 0 / 6 the lists of the glints and dots made, 4 the pieces
/// made of the body, 2 a glint joins its list, 1 / 5 / 7 the glints, the pieces and the dots drawn, 8 the screen out to
/// white. None of them waits: the script goes on, but what the others show is not ported (said once for each).
fn break_0582(pc: u32, word: u16, api: &mut Option<&mut (dyn EffectApi + '_)>) -> Option<u32> {
    static SAID: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let mode = word >> 12;
    let len = match mode {
        0 | 1 | 2 | 5 | 6 => 4,
        4 => 2,
        7 => 6,
        8 => {
            if let Some(a) = api.as_deref_mut() {
                a.screen_fade(1, false, true);
            }
            return Some(pc + 2);
        }
        _ => return Some(pc),
    };
    if SAID.fetch_or(1 << mode, std::sync::atomic::Ordering::Relaxed) >> mode & 1 == 0 {
        log::error!("GAP: ET own opcode b {mode} (opu2_0582, a70910): the breaking body is not drawn");
    }
    Some(pc + len)
}

/// The magics whose lit slot is as bright as the object's red says (c88c6c.., with 0x26e–0x27d and 0x245).
const BY_RED: [u32; 7] = [0x117, 0xa1, 0xa0, 0xa7, 0x144, 0x1b4, 0x204];

/// A place scrolled by `v` (whole texels, kept in the high half) over a texture `size` texels wide, as a share of it.
pub(crate) fn scroll(v: i32, size: u32) -> f32 {
    let size = size as i32;
    let at = (v % (size << 16)) >> 4;
    (f64::from((at / size) as f32) * 0.000_244_140_625) as f32
}

fn byte(v: f32) -> u8 {
    ops::ftol(v).clamp(0, 0xff) as u8
}

/// opp_dbg_draw_line (a6f4d0): a specular slot on a body, scrolled by the numbered object's place (u16 pc + 2), its
/// texture the file's (pc + 4), its matrix the body's size (256, or with bit 0x800 the numbered object's +0x3c)
/// turned by the numbered object's angles at this object's place. 1: the lit pass (6439b0) on this object's body
/// (after four light words; what it does to the copy pc + 6 is only the PS2 draw's); its strength the numbered
/// object's +0x4c / 128, or for some magics this object's red / 48. 2: the plain one (643770) on the copy's body, its
/// colour the two objects' together. Both have the size +0x3c · 16 / 4096.
fn specular_slot(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) -> Option<u32> {
    let lit = match word & 0xf000 {
        0x1000 => true,
        0x2000 => false,
        _ => return Some(pc),
    };
    let next = pc + if lit { 0x10 } else { 8 };
    let obj = m.u32(ctx + frame::OBJECT);
    let slot = m.u8(obj + object::TARGET);
    let body = machine.chr(slot, api);
    let oef2 = m.u32(ctx + 0x360 + 4 * u32::from(m.u8(obj + object::FILE)));
    let with = ops::no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
    let magic = machine.magic;
    let Some(a) = api.as_deref_mut() else { return Some(next) };
    if !lit && matches!(magic, 0x1b5 | 0x1b6) {
        log::error!("GAP: ET own opcode 7 2 for magic {magic:#x} (a68e10) is not ported");
        return Some(next);
    }
    let (place, second) = ([m.f32(with + 0x90), m.f32(with + 0x94)], m.f32(with + 0x4c));
    let offsets = place.map(|v| ops::ftol(v).wrapping_shl(16));
    let f = if word & 0x800 == 0 { 256.0 } else { m.f32(with + 0x3c) };
    let size = ops::chara_scale(a, body, slot, f, m.u8(ctx + frame::IN_BATTLE) != 0);
    let three = |at: u32| std::array::from_fn(|k| m.f32(at + 4 * k as u32));
    let matrix = ops::rt_m(&size, three(with + 0x30), three(obj + 0x90));
    if magic == 0x245 && lit {
        log::error!(
            "GAP: ET own opcode 7 1 for magic 0x245: the body's instance placed (642b10) is not ported"
        );
    }
    let id = m.u16(pc + 4);
    if id & 0x8000 != 0 {
        log::error!("GAP: ET own opcode 7: texture {id:#x} (the frame's own, op_texinfo_get) is not ported");
        return Some(next);
    }
    let info = ops::oef2_get(m, oef2, 2, u32::from(id));
    let mut texture = Texture::from_words(m.u32(info), m.u32(info + 4));
    if lit {
        texture.width = u32::from(m.u8(info + 0xa)) << 4;
        texture.height = u32::from(m.u8(info + 0xb)) << 4;
    }
    if texture.width == 0 || texture.height == 0 {
        log::error!("GAP: ET own opcode 7: texture {id:#x} has no size (the original divides by it)");
        return Some(next);
    }
    let (w, h) = (texture.width, texture.height);
    let uv_offset = [scroll(offsets[0], w), scroll(offsets[1], h)];
    let model_size = (f64::from(m.f32(obj + 0x3c)) * 16.0 * 0.000_244_140_625) as f32;
    let (owner, mode, float1, special, vector1) = if lit {
        let mut strength = (f64::from(byte(second)) * 0.007_812_5) as f32;
        if BY_RED.contains(&magic) || (0x26e..0x27e).contains(&magic) || magic == 0x245 {
            strength = (f64::from(m.u8(obj + 0xc8) as i8) / 48.0) as f32;
        }
        if magic == 0x245 {
            strength = (f64::from(strength) * 3.0) as f32;
        }
        let special = match magic {
            0x276 | 0x27a | 0x270 | 0xa1 | 0x26f => 1000.0,
            0x272 => 500.0,
            0x144 => 700.0,
            _ => 1.0,
        };
        if magic == 0x2c6 {
            machine.specular_calls = machine.specular_calls.wrapping_add(1);
            if machine.specular_calls < 0x27b {
                strength = 0.0;
            }
        }
        (body, 1, strength, special, None)
    } else {
        let copy_slot = m.u16(pc + 6);
        let Some(copy) = machine.mdc.iter().find(|c| c.oef2 == oef2 && c.slot == copy_slot) else {
            log::error!("GAP: ET own opcode 7 2 without its copy {copy_slot} (the original reads address 0)");
            return Some(next);
        };
        let mut other: [u8; 4] = std::array::from_fn(|k| m.u8(with + 0xc8 + k as u32));
        other[3] = byte(second);
        let colour = std::array::from_fn(|k| {
            let sum = f32::from(m.u8(obj + 0xc8 + k as u32)) + f32::from(other[k]);
            sum.clamp(0.0, 255.0) * 0.007_812_5
        });
        if magic == 0x158 {
            log::error!(
                "GAP: ET own opcode 7 2 for magic 0x158: the body gone after 0x7c calls is not ported"
            );
        }
        (copy.body, 0, 1.0, 1.0, Some(colour))
    };
    let Some(body) = a.body_key(owner) else { return Some(next) };
    hooks.release_render(RenderCall::Specular(Box::new(SpecularDraw {
        last: matches!(magic, 578 | 581 | 649 | 661),
        body,
        mode,
        texture,
        parameters: SpecularParameters {
            uv_offset,
            float1,
            matrix,
            vector1,
            vector2: [w as f32, h as f32, special, model_size],
            lit: None,
        },
    })));
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scroll_is_the_share_of_its_texture() {
        // 64 texels of 128: half.
        assert_eq!(scroll(64 << 16, 128), 0.5);
        assert_eq!(scroll((128 + 32) << 16, 128), 0.25);
        // (Backwards: the remainder keeps its sign.)
        assert_eq!(scroll(-(32 << 16), 128), -0.25);
    }
}
