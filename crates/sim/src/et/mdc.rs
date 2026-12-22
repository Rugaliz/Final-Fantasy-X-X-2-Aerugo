//! ET opcode 0x89 (opu_mdc 803c00): a copy of a body's model parts that the effect keeps, then drawn lit by up to four
//! of the effect's objects (the PS2 point-light draw; on PC the body's own HD model in the PS2Lighting pass), then let
//! go. Decompiles: work/decomp/opu_mdc (callees.c, draws.c, lighting.c); spec re/spec/chr-passes.md "PS2Lighting".
//!
//! The PS2 copy itself (803360 / 803220: each shown part's DMA packets and a pointer to its bone's base matrix) is
//! never drawn on PC: only its parts' bones are read again (op1_mdc_draw). The port keeps those, not the bytes.

use super::ops::{oef2_get, oef2_set, op_free, op_malloc};
use super::{Hooks, Machine, frame, object};
use crate::chr::elements::{Mat, mul, vu0_inverse};
use crate::ppp::Space;
use crate::ppp::rcef::vu0_normalize;
use crate::ppp::sdk::EffectApi;

/// A copy (op_oef2_a_set kind 4 of the effect's file, slot `slot`): its body, the copy kind (pc + 4: 2 adds the
/// edge lists of a69f10) and its parts' bones in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Copy {
    pub oef2: u32,
    pub slot: u16,
    pub body: u32,
    /// Its room on the effect's op heap.
    pub at: u32,
    pub kind: i16,
    pub bones: Vec<u16>,
}

/// The magics whose let-go (mode 1) leaves the body as it is (804150's first list); the nine whose body is hidden
/// from the battle and held (b587e0); any other's is hidden from the battle only.
const LEAVES_BODY: [u32; 4] = [0x280, 0x1e5, 0x2c6, 0x250];
const HIDES_AND_HOLDS: [u32; 9] = [0x158, 0xa0, 0xa1, 0xa7, 0x117, 0x12e, 0x144, 0x1b4, 0x204];

/// 804150: how mode 1 leaves the body (bit 0 hidden from the battle, bit 1 held).
fn let_go_kind(magic: u32) -> u32 {
    if LEAVES_BODY.contains(&magic) || magic.wrapping_sub(0x276) < 8 {
        0
    } else if HIDES_AND_HOLDS.contains(&magic) {
        3
    } else {
        1
    }
}

fn s16(m: &Space, pc: u32, off: u32) -> i16 {
    m.u16(pc + off) as i16
}

/// The status entry's copy byte: +0x15 for instance 1 (the header's slot), else +0x14.
fn copy_byte(m: &Space, ctx: u32) -> usize {
    if m.u16(ctx + frame::HEADER) == 1 { 0x15 } else { 0x14 }
}

/// 8037c0: a copy's size: a record a part and one more, then each shown part's packets, and with kind 2 its edge
/// lists (12 bytes for so many sixteenths of its vertices).
fn copy_size(parts: &[(u16, bool)], sizes: &[u32], kind: i16) -> u32 {
    let shown = parts.iter().zip(sizes).filter(|((_, hidden), _)| !hidden);
    let packets: u32 = shown
        .map(|(_, size)| {
            let size = (size + 0xf) & !0xf;
            let edges = if kind == 2 {
                ((((size - size / 7) >> 1) + size / 7) >> 4).wrapping_mul(0xc).wrapping_add(0xf) & !0xf
            } else {
                0
            };
            size + edges
        })
        .sum();
    (parts.len() as u32 + 1) * 0x10 + packets
}

/// opus_mdc_free (8061a0): the copy the body's status entry names let go (the byte 0xff, its texture records and
/// palettes back to their own: −1 / −1, then the copy freed and its OEF2 slot cleared).
fn free(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    oef2: u32,
    body: u32,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
) {
    if body == 0 {
        return;
    }
    let e = machine.status_entry(body, 0, 0, false);
    if e < 0 {
        return;
    }
    let at = copy_byte(m, ctx);
    let slot = machine.status.u8(e as usize, at);
    machine.status.set_u8(e as usize, at, 0xff);
    if let Some(a) = api.as_deref_mut() {
        a.set_texture_base(body, false, -1, -1);
        a.set_texture_base(body, true, -1, -1);
    }
    if slot != 0xff {
        machine.mdc.retain(|c| !(c.oef2 == oef2 && c.slot == u16::from(slot)));
        let at = oef2_get(m, oef2, 4, u32::from(slot));
        if at != 0 {
            let heap = m.u32(ctx + 0x3a8);
            op_free(m, heap, at);
            oef2_set(m, oef2, 4, i32::from(slot), 0);
        }
    }
}

/// The opcode by the word's top nibble: 0 a copy, 1 let go, 2 / 6 drawn, 4 the texture records and palettes back,
/// 5 the textures loaded again. Returns the next pc (none: a mode not ported, reported).
pub fn opu_mdc(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) -> Option<u32> {
    let obj = m.u32(ctx + frame::OBJECT);
    let body = machine.chr(m.u8(obj + object::TARGET), api);
    let oef2 = m.u32(ctx + 0x360 + 4 * u32::from(m.u8(obj + object::FILE)));
    Some(match word & 0xf000 {
        0 => {
            free(machine, m, ctx, oef2, body, api);
            let kind = s16(m, pc, 4);
            let Some(a) = api.as_deref_mut() else { return Some(pc + 6) };
            a.set_texture_base(body, false, -1, 0x3c00);
            a.set_texture_base(body, true, -1, 12000);
            // 8037c0's size: none without parts (the effect's copy is not made).
            let Some(parts) = a.model_parts(body) else {
                log::error!(
                    "GAP: ET opcode 89 0: body {body:#x} is one of the special models (80f630 / 80f580)"
                );
                return Some(pc + 6);
            };
            if parts.is_empty() {
                return Some(pc + 6);
            }
            // (832110(body, 1) makes the PS2 skinned vertices the copy takes: nothing of them is drawn on PC.)
            let Some(sizes) = a.part_packet_sizes(body) else {
                log::error!(
                    "GAP: ET opcode 89 0: body {body:#x}'s PS2 mesh is not read: its copy has no size"
                );
                return Some(pc + 6);
            };
            let heap = m.u32(ctx + 0x3a8);
            let at = op_malloc(m, heap, copy_size(&parts, &sizes, kind));
            let slot = s16(m, pc, 2) as u16;
            // 803220 (word bit 0x800) keeps every part, 803360 the shown ones.
            let all = word & 0x800 != 0;
            let bones = parts.iter().filter(|(_, hidden)| all || !hidden).map(|(b, _)| *b).collect();
            machine.mdc.retain(|c| !(c.oef2 == oef2 && c.slot == slot));
            oef2_set(m, oef2, 4, i32::from(slot as i16), at);
            machine.mdc.push(Copy { oef2, slot, body, at, kind, bones });
            if word & 0x400 == 0 {
                let e = machine.status_entry(body, 0, 0, false);
                if e < 0 {
                    log::error!(
                        "GAP: ET opcode 89 0: body {body:#x} has no status entry (the original writes before the table)"
                    );
                } else {
                    let at = copy_byte(m, ctx);
                    machine.status.set_u8(e as usize, at, slot as u8);
                }
            }
            pc + 6
        }
        0x1000 => {
            free(machine, m, ctx, oef2, body, api);
            let how = let_go_kind(machine.magic);
            if let Some(a) = api.as_deref_mut() {
                if how & 1 != 0 {
                    a.set_hide_battle(body, true);
                }
                if how & 2 != 0 {
                    if a.battle_label() == 0x0237_0000 {
                        log::error!(
                            "GAP: ET opcode 89 1: 82b2c0's rule for battle 0x02370000 (+0xfaf4 0x21e8) is not ported"
                        );
                    }
                    a.chr_hold(body, true);
                }
            }
            // (Then the render instance hidden for the frame: with bit 0 always set beside any other, the body's
            // battle hide keeps it hidden from then on.)
            pc + 4
        }
        0x4000 => {
            if let Some(a) = api.as_deref_mut() {
                a.set_texture_base(body, false, -1, -1);
                a.set_texture_base(body, true, -1, -1);
                a.clut_copy(body, false);
            }
            pc + 2
        }
        // 5: 831300 / 8311d0, the PS2 models' textures loaded again.
        0x5000 => pc + 2,
        0x2000 => {
            draw(machine, m, ctx, pc, obj, body, oef2, api, hooks);
            pc + 0xc
        }
        _ => {
            log::error!("GAP: ET opcode 89 {:x} (the copy drawn) is not ported", word >> 12);
            return None;
        }
    })
}

/// The magics whose model colour is set to grey before the draw (8041c0: DAT c48e44.., and 0x26e–0x275).
const GREY: [u32; 7] = [0x117, 0xa1, 0xa0, 0xa7, 0x144, 0x1b4, 0x204];

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// op_mul_m (7e83b0)(a, b): each of `b`'s rows through `a`, the rows 0–2 summed in one x87 chain in the order the
/// original takes them, row 3's first three products stored before its fourth is added.
pub fn op_mul_m(a: &Mat, b: &Mat) -> Mat {
    let (a, b) = (a.map(w), b.map(w));
    let s = |v: f64| v as f32;
    let mut o = [0.0f32; 16];
    o[0] = s(((b[2] * a[8] + b[1] * a[4]) + b[0] * a[0]) + a[12] * b[3]);
    o[1] = s(((a[9] * b[2] + a[5] * b[1]) + a[1] * b[0]) + b[3] * a[13]);
    o[2] = s(((a[14] * b[3] + a[10] * b[2]) + a[6] * b[1]) + a[2] * b[0]);
    o[3] = s(((b[1] * a[7] + b[0] * a[3]) + a[11] * b[2]) + a[15] * b[3]);
    o[4] = s(((b[7] * a[12] + b[6] * a[8]) + b[5] * a[4]) + b[4] * a[0]);
    o[5] = s(((b[6] * a[9] + b[5] * a[5]) + b[4] * a[1]) + b[7] * a[13]);
    o[6] = s(((a[14] * b[7] + b[6] * a[10]) + b[5] * a[6]) + b[4] * a[2]);
    o[7] = s(((b[7] * a[15] + b[6] * a[11]) + b[5] * a[7]) + b[4] * a[3]);
    o[8] = s(((b[11] * a[12] + b[10] * a[8]) + b[9] * a[4]) + b[8] * a[0]);
    o[9] = s(((b[10] * a[9] + b[9] * a[5]) + b[8] * a[1]) + b[11] * a[13]);
    o[10] = s(((a[14] * b[11] + b[10] * a[10]) + b[9] * a[6]) + b[8] * a[2]);
    o[11] = s(((b[11] * a[15] + b[10] * a[11]) + b[9] * a[7]) + b[8] * a[3]);
    let t = [
        s((b[12] * a[0] + b[13] * a[4]) + b[14] * a[8]),
        s((a[9] * b[14] + a[5] * b[13]) + a[1] * b[12]),
        s((a[10] * b[14] + a[6] * b[13]) + a[2] * b[12]),
        s((b[13] * a[7] + b[12] * a[3]) + a[11] * b[14]),
    ];
    o[12] = s(w(t[0]) + b[15] * a[12]);
    o[13] = s(w(t[1]) + b[15] * a[13]);
    o[14] = s(w(t[2]) + b[15] * a[14]);
    o[15] = s(a[15] * b[15] + w(t[3]));
    o
}

/// 80e900's half of a byte the object keeps as a float: truncated, halved toward zero, cut to 0..0x80.
fn light_byte(v: f32) -> u8 {
    let n = super::ops::ftol(v) / 2;
    if n >= 0x80 { 0x80 } else { n.max(0) as u8 }
}

/// op_ffxambient_to_omdambient (a68ff0): the scene's ambient (light 3) × 256, each rounded to a byte (above 255 or
/// not a number: 255; below 0: 0).
fn ambient_bytes(c: [f32; 4]) -> [u8; 4] {
    c.map(|v| {
        let x = w(v) * 256.0;
        if x <= 255.0 { if x >= 0.0 { x.round_ties_even() as u8 } else { 0 } } else { 0xff }
    })
}

/// a6cd80: the scene lights' directions (rows 0–2, w their weights) normalised and weighted, turned into each of the
/// part's axes (its rows 0–2 normalised, x and y as `part` holds them); row 3 the turned matrix's own.
fn lights_turned(dirs: &Mat, part: &Mat) -> Mat {
    let mut l = *dirs;
    for r in 0..4 {
        for c in 0..3 {
            l[r * 4 + c] = -l[r * 4 + c];
        }
    }
    for r in 0..4 {
        let weight = dirs[r * 4 + 3];
        let mut v = [l[r * 4], l[r * 4 + 1], l[r * 4 + 2], 0.0];
        v = vu0_normalize(v);
        // (FFXVu0ScaleVector 6ed8f0: each of the four by the weight.)
        v = v.map(|x| (w(weight) * w(x)) as f32);
        v[3] = 0.0;
        l[r * 4..r * 4 + 4].copy_from_slice(&v);
    }
    // (7063f0: transposed.)
    let t: Mat = std::array::from_fn(|k| l[(k % 4) * 4 + k / 4]);
    let mut axes = *part;
    for r in 0..3 {
        let v = vu0_normalize([axes[r * 4], axes[r * 4 + 1], axes[r * 4 + 2], 0.0]);
        axes[r * 4..r * 4 + 4].copy_from_slice(&[v[0], v[1], v[2], 0.0]);
    }
    let apply = |v: &[f32]| crate::chr::elements::apply4(&t, [v[0], v[1], v[2], v[3]]);
    let mut out = [0.0; 16];
    for r in 0..3 {
        out[r * 4..r * 4 + 4].copy_from_slice(&apply(&axes[r * 4..r * 4 + 4]));
    }
    out[12..16].copy_from_slice(&t[12..16]);
    out
}

/// Mode 2: the copy drawn (803c00 0x2000 → 80e160 / 80e900 / 8041c0 / op1_mdc_draw → a6a3a0 →
/// op_vertex_normal_point44_ffx → 642750). The body's matrix (opus_rt_m_chara: its scale by +0x3c, turned by
/// (0, +0x34, +0x38), at +0x90); up to four of the effect's objects (u16 ids at pc + 4..) as point lights (their
/// place, w their +0x4c / 16; their colour × +0x3c / 32768, alpha / 256); the light bytes from +0x30 and +0x4c;
/// for the copy's first part (6e5c90 keeps an instance's first set-up of the frame), its world matrix (the body's ×
/// the part's bone, its translation × 1000), the PS2Lighting slot's eight values: LvMatrix the lights' places
/// through the part's inverse and then its world with x and y turned over, LcMatrix their colours, charlight,
/// ffxLvMatrix / ffxLcMatrix the scene's three lights turned into the part and their colours, ffxcharlight,
/// ffxshade (Ch_DrawCalcShade), ambientlt (the model colour and the scene's ambient mixed by the light byte, / 128);
/// the instance's alpha from +0xcb.
#[allow(clippy::too_many_arguments)]
fn draw(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    obj: u32,
    body: u32,
    oef2: u32,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) {
    let Some(a) = api.as_deref_mut() else { return };
    let slot = m.u8(obj + object::TARGET);
    let in_battle = m.u8(ctx + frame::IN_BATTLE) != 0;
    let size = super::ops::chara_scale(a, body, slot, m.f32(obj + 0x3c), in_battle);
    let world = super::ops::rt_m(
        &size,
        [0.0, m.f32(obj + 0x34), m.f32(obj + 0x38)],
        [0x90, 0x94, 0x98].map(|k| m.f32(obj + k)),
    );
    // 80e900: the four lights.
    let mut places = [0.0f32; 16];
    let mut colours = [0.0f32; 16];
    for k in 0..4u32 {
        let id = m.u16(pc + 4 + 2 * k);
        if id == 0 {
            continue;
        }
        let o = super::ops::no_get(machine, m, ctx + frame::HEADER, obj, id);
        let r = (k * 4) as usize;
        places[r] = m.f32(o + 0x90);
        places[r + 1] = m.f32(o + 0x94);
        places[r + 2] = m.f32(o + 0x98);
        places[r + 3] = (w(m.f32(o + 0x4c)) * 0.0625) as f32;
        let c = [0xc8, 0xc9, 0xca, 0xcb].map(|b| w(f32::from(m.u8(o + b))));
        let k30 = w(m.f32(o + 0x3c)) * 3.0517578125e-5;
        colours[r] = (c[0] * k30) as f32;
        colours[r + 1] = (k30 * c[1]) as f32;
        colours[r + 2] = (k30 * c[2]) as f32;
        colours[r + 3] = (c[3] * 0.00390625) as f32;
    }
    let ffx_light = light_byte(m.f32(obj + 0x30));
    let light = light_byte(m.f32(obj + 0x4c));
    // 80e160 / 8041c0: the model colour (its alpha byte 0), grey for some magics.
    let mut colour = [m.u8(obj + 0xc8), m.u8(obj + 0xc9), m.u8(obj + 0xca), 0];
    if GREY.contains(&machine.magic) || machine.magic.wrapping_sub(0x26e) < 8 {
        colour[..3].copy_from_slice(&[0x80; 3]);
    }
    let alpha = {
        let v = (w(f32::from(m.u8(obj + 0xcb))) * 0.0078125) as f32;
        if v < 0.0001 { 0.0001 } else { v }
    };
    let copy_slot = m.u16(pc + 2);
    let Some(copy) = machine.mdc.iter().find(|c| c.oef2 == oef2 && c.slot == copy_slot).cloned() else {
        return;
    };
    // op1_mdc_draw's first part (a later one finds the instance's slot taken).
    let Some(&bone) = copy.bones.first() else { return };
    let Some(mut part) = a.element_raw(copy.body, u32::from(bone)) else {
        log::error!("GAP: ET opcode 89 2: body {:#x} has no bone {bone} (before its first batch)", copy.body);
        return;
    };
    for t in &mut part[12..15] {
        *t = (w(*t) * 1000.0) as f32;
    }
    // (op1_mdc_draw then puts the bone's translation back × 0.001: its last bits may differ from before.)
    let part_world = op_mul_m(&world, &part);
    let mut turned = part_world;
    for r in 0..4 {
        turned[r * 4] = -turned[r * 4];
        turned[r * 4 + 1] = -turned[r * 4 + 1];
    }
    let lv = mul(&turned, &mul(&vu0_inverse(&part_world), &places));
    // a690c0: the scene's lights 0–2 (directions turned over, w 1; colours as they are), row 3 none.
    let mut dirs = [0.0f32; 16];
    let mut scene = [0.0f32; 16];
    for i in 0..3 {
        let d = a.light_dir(i as i32);
        dirs[i * 4..i * 4 + 4].copy_from_slice(&[-d[0], -d[1], -d[2], 1.0]);
        scene[i * 4..i * 4 + 4].copy_from_slice(&a.light_colour(i as i32));
    }
    let ffx_lv = lights_turned(&dirs, &turned);
    // a6a3a0: the ambient.
    let omd = ambient_bytes(a.light_colour(3));
    let f = w(f32::from(ffx_light)) * 0.0078125;
    let mix = |c: u8, o: u8| (w(f32::from(c)) * (1.0 - f) + w(f32::from(o)) * f) as f32;
    let ambient = [0, 1, 2, 3].map(|k| (w(mix(colour[k], omd[k])) * 0.0078125) as f32);
    let shade = a.calc_shade(copy.body);
    let Some(key) = a.body_key(copy.body) else { return };
    hooks.release_render(crate::ppp::RenderCall::Ps2Light(Box::new(crate::ppp::Ps2LightDraw {
        body: key,
        lv,
        lc: colours,
        charlight: f32::from(light),
        ffx_lv,
        ffx_lc: scene,
        ffx_charlight: f32::from(ffx_light),
        // (Its fourth value is a stack word Ch_DrawCalcShade leaves unset.)
        shade: [shade[0], shade[1], shade[2], 0.0],
        ambient,
        alpha,
    })));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// op_mul_m is a matrix product (rows of b through a): with whole numbers each order gives the same.
    #[test]
    fn op_mul_m_is_the_product() {
        let a: Mat = std::array::from_fn(|k| (k as f32) - 3.0);
        let b: Mat = std::array::from_fn(|k| (k % 5) as f32 + 1.0);
        let want: Mat = std::array::from_fn(|k| {
            let (row, col) = (k / 4, k % 4);
            (0..4).map(|j| b[row * 4 + j] * a[j * 4 + col]).sum()
        });
        assert_eq!(op_mul_m(&a, &b), want);
    }

    #[test]
    fn the_light_bytes_and_the_ambient() {
        assert_eq!(light_byte(124.9), 62);
        assert_eq!(light_byte(-3.0), 0);
        assert_eq!(light_byte(400.0), 0x80);
        assert_eq!(ambient_bytes([0.5, 1.0, -0.1, f32::NAN]), [128, 255, 0, 255]);
        // (Rounded to the nearest even: 0.501953125 × 256 = 128.5.)
        assert_eq!(ambient_bytes([0.501_953_1, 0.0, 0.0, 0.0])[0], 128);
    }

    #[test]
    fn a_copy_takes_its_shown_parts() {
        let parts = [(4, false), (2, true), (3, false)];
        assert_eq!(copy_size(&parts, &[0x6c, 0x100, 0x70], 0), 0x40 + 0x70 + 0x70);
        // 0x70: 0x10 + (0x60 >> 1) = 0x40, >> 4 = 4, × 12 + 15 = 0x3f → 0x30.
        assert_eq!(copy_size(&parts[..1], &[0x6c], 2), 0x20 + 0x70 + 0x30);
    }

    #[test]
    fn the_let_go_by_magic() {
        assert_eq!(let_go_kind(0x117), 3);
        assert_eq!(let_go_kind(0x97), 1);
        assert_eq!(let_go_kind(0x27a), 0);
        assert_eq!(let_go_kind(0x250), 0);
    }
}
